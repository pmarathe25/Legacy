use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_economy::stock_questions::{Event, Outcome};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn scenario(willing: bool, decline: bool, use_words: bool) -> CoreHostSnapshot {
    let language = if use_words {
        r#"
[language.rules]
sounds = ["a", "k"]
word_length = 1
capacity = 4
[[language.minds]]
person = 1
words = [{ meaning = { kind = "place", id = 2 }, sounds = [0] }]
[[language.minds]]
person = 2
words = [{ meaning = { kind = "place", id = 1 }, sounds = [0] }]
"#
    } else {
        ""
    };
    let content = format!(
        r#"
seed = 7
tick_millis = 1000
social_period_millis = 100
decision_period_millis = 250
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 50
starvation_damage = 1
max_health = 100
carrying_capacity = 20
max_work_hunger = 20

[[regions]]
id = 1
stock = {{}}

[[regions]]
id = 2
stock = {{ bread = 7 }}

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[dynamics.social]
participants = [{{ person = 1, willing = true }}, {{ person = 2, willing = true }}]
[dynamics.social.rules]
interval = 1
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10

[knowledge]
max_records = 4
[[knowledge.minds]]
person = 1
[[knowledge.minds]]
person = 2
records = [{{ region = 2, food = 12, observed_at = 0, witness = 2 }}]
misreport = {{ target = 1, food_delta = 3 }}

[[stock_questions]]
person = 1
seeking = {{ region = 2, lifetime_millis = 500, retry_millis = 250, stop_when_remembering = 1 }}

[[stock_questions]]
person = 2
answering = {{ willing = {willing}, explicitly_decline = {decline} }}

{language}
"#
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let file = std::env::temp_dir().join(format!(
        "legacy-stock-questions-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&file, content).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&file, &content);
    std::fs::remove_file(file).unwrap();
    host.unwrap().snapshot()
}

fn step(host: &mut CoreHost, parts: &[u64]) -> Vec<Event> {
    let mut events = Vec::new();
    for &elapsed in parts {
        let run = host.advance_continuous(elapsed, &[]).unwrap();
        assert_eq!(run.failure, None);
        events.extend(
            run.events
                .into_iter()
                .filter_map(|event| match event {
                    CoreRunEvent::StockQuestions(rows) => Some(rows),
                    _ => None,
                })
                .flatten(),
        );
        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
        *host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
    }
    events
}

#[test]
fn questions_wait_for_a_real_independent_reply() {
    for (willing, decline, words) in [
        (true, false, false),
        (false, true, false),
        (false, false, false),
        (true, false, true),
    ] {
        let opening = scenario(willing, decline, words);
        let mut expected = None;
        for (workers, parts) in [(1, vec![100]), (6, vec![17, 63, 20])] {
            let replay = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(opening.clone()).unwrap();
                    let asked = step(&mut host, &parts);
                    assert_eq!(asked.len(), usize::from(!words));
                    assert!(asked.iter().all(|event| event.outcome == Outcome::Asked));
                    let heard = |host: &CoreHost| {
                        host.snapshot().knowledge.unwrap().minds[0]
                            .records
                            .iter()
                            .find(|row| row.region == 2)
                            .cloned()
                    };
                    assert!(heard(&host).is_none());
                    let reply = step(&mut host, &parts);
                    if words || (!willing && !decline) {
                        assert!(reply.is_empty());
                        assert!(heard(&host).is_none());
                    } else if willing {
                        let recorded = heard(&host).unwrap();
                        assert_eq!(
                            (recorded.food, recorded.witness, recorded.learned_from),
                            (15, 2, Some(2))
                        );
                        assert_eq!(recorded.observed_at, 0);
                        assert_eq!(reply[0].outcome, Outcome::Answered(recorded));
                    } else {
                        assert_eq!(reply[0].outcome, Outcome::Declined);
                        assert!(heard(&host).is_none());
                    }
                    (serde_json::to_vec(&host.snapshot()).unwrap(), asked, reply)
                });
            if let Some(expected) = &expected {
                assert_eq!(expected, &replay);
            } else {
                expected = Some(replay);
            }
        }
    }
}

#[test]
fn the_integrated_minute_world_runs_voluntary_food_inquiries() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-history-integrated-minute.toml"),
        &content,
    )
    .unwrap()
    .snapshot();

    let run = |workers, advances: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let events = step(&mut host, advances);
                assert!(events.iter().any(|event| {
                    event.asker == 48
                        && event.request.respondent == 46
                        && event.outcome == Outcome::Asked
                }));
                assert!(events.iter().any(|event| {
                    event.asker == 48
                        && event.request.respondent == 46
                        && matches!(&event.outcome, Outcome::Answered(record)
                            if record.region == 2
                                && record.witness == 46
                                && record.observed_at == 0)
                }));
                (events, serde_json::to_vec(&host.snapshot()).unwrap())
            })
    };
    assert_eq!(
        run(1, &[172_800_000]),
        run(4, &[13_040_000, 56_000_000, 103_760_000])
    );
}
