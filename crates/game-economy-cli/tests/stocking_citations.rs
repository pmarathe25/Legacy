use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_language::{Meaning, Word, citation};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn opening(reverse: bool, frame: &str, reaction: i32, value: i64) -> CoreHostSnapshot {
    let text = format!(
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

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[dynamics.social]
participants = [{{ person = 1, willing = true }}, {{ person = 2, willing = true }}, {{ person = 3, willing = true }}]
[dynamics.social.rules]
interval = 1
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10

[opinions.rules]
minimum = -10
maximum = 10
initial = 0
fulfilled_gain = 0
default_loss = 0
[[opinions.sensitivities]]
person = 3
trust_report_discrepancy = {reaction}

[language.rules]
sounds = ["a", "k", "m", "i"]
word_length = 1
capacity = 8
[[language.minds]]
person = 1
initiative = 1000
learn = false
[[language.minds]]
person = 2
initiative = 1000
learn = false
syntax = {{ report = {{ frame = {{ placement = "first", marker = 3 }} }} }}
[[language.minds]]
person = 3
speak = false
learn = false
syntax = {{ report = {{ frame = {{ placement = "{frame}", marker = 3 }} }} }}

[[language_topic_profiles]]
person = 1
preferences = [{{ stocking = {{ store = 1, good = "grain", support = true }}, enabled = true, value = 10 }}]
[[language_topic_profiles]]
person = 2
preferences = []
[[language_topic_profiles]]
person = 3
preferences = []

[[local_transport.stores]]
id = 1
region = 1
name = "Local cache"
capacity = 10
[[local_transport.stocking_interests]]
person = 2
store = 1
good = "grain"
retain_millis = 500
support_at_least = 1
citation = {{ relay = {{ value = {value}, reverse = {reverse} }} }}
[[local_transport.stocking_interests]]
person = 3
store = 1
good = "grain"
retain_millis = 500
support_at_least = 1
citation = {{ listen = true }}
"#
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let file = std::env::temp_dir().join(format!(
        "legacy-quotes-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&file, text).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&file, &content);
    std::fs::remove_file(file).unwrap();
    let mut state = host.unwrap().snapshot();
    let good = state
        .core
        .physical
        .goods
        .iter()
        .find(|row| row.name == "grain")
        .unwrap()
        .id;
    for mind in &mut state
        .social
        .as_mut()
        .unwrap()
        .language
        .as_mut()
        .unwrap()
        .minds
    {
        mind.words = vec![
            Word {
                meaning: Meaning::Person(1),
                sounds: vec![0],
            },
            Word {
                meaning: Meaning::Stocking {
                    store: 1,
                    good,
                    support: true,
                },
                sounds: vec![1],
            },
            Word {
                meaning: Meaning::Stocking {
                    store: 1,
                    good,
                    support: false,
                },
                sounds: vec![2],
            },
        ];
        mind.words.sort_unstable_by_key(|word| word.meaning);
    }
    state
}

fn step(host: &mut CoreHost, blocked: u64, sliced: bool) -> Vec<CoreRunEvent> {
    let parts: &[u64] = if sliced { &[11, 3, 86] } else { &[100] };
    let mut events = Vec::new();
    for &elapsed in parts {
        let run = host.advance_continuous(elapsed, &[blocked]).unwrap();
        assert_eq!(run.failure, None);
        events.extend(run.events);
        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
        *host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
    }
    let actual = events.iter().find_map(|event| match event {
        CoreRunEvent::ElapsedEncounters { meetings, .. } => {
            meetings.first().map(|row| (row.a, row.b))
        }
        _ => None,
    });
    let expected: Vec<_> = (1..=3).filter(|person| *person != blocked).collect();
    assert_eq!(actual, Some((expected[0], expected[1])));
    events
}

fn quotes(events: &[CoreRunEvent]) -> &[citation::Event] {
    events
        .iter()
        .find_map(|event| match event {
            CoreRunEvent::StockingCitations { quotes, .. } => Some(quotes.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn a_quote_and_a_later_independent_statement_stay_distinct() {
    for (reverse, frame, reaction, value) in [
        (true, "first", -3, 10),
        (true, "first", 2, 10),
        (false, "first", -3, 10),
        (true, "last", -3, 10),
        (true, "first", -3, -1),
    ] {
        let state = opening(reverse, frame, reaction, value);
        let mut expected = None;
        for workers in [1, 6] {
            let actual = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(state.clone()).unwrap();
                    let step = |host: &mut CoreHost, blocked| step(host, blocked, workers > 1);
                    assert!(quotes(&step(&mut host, 3)).is_empty());
                    let repeated = step(&mut host, 1);
                    assert_eq!(quotes(&repeated).len(), usize::from(value > 0));
                    if let Some(received) = quotes(&repeated).first() {
                        assert_eq!((received.speaker, received.listener), (2, 3));
                        assert_eq!(
                            received
                                .interpreted
                                .map(|claim| (claim.attributed_to, claim.support)),
                            (frame == "first").then_some((1, !reverse))
                        );
                    }
                    let recalled = host.snapshot();
                    let discussion = recalled
                        .local_transport
                        .as_ref()
                        .unwrap()
                        .discussion
                        .as_ref()
                        .unwrap();
                    let listener = discussion
                        .interests
                        .iter()
                        .find(|row| row.person == 3)
                        .unwrap();
                    assert!(listener.heard.is_empty());
                    let memory =
                        serde_json::to_value(discussion.citations.as_ref().unwrap()).unwrap();
                    let remembered = value > 0 && frame == "first";
                    assert_eq!(
                        memory[1]["pending"].as_array().map_or(0, Vec::len),
                        usize::from(remembered)
                    );
                    assert_eq!(recalled.opinions.unwrap().index().trust(3, 2), 0);

                    let utterances = step(&mut host, 2);
                    assert!(quotes(&utterances).is_empty());
                    let after = host.snapshot();
                    let change = if remembered && reverse { reaction } else { 0 };
                    assert_eq!(after.opinions.as_ref().unwrap().index().trust(3, 2), change);
                    assert_eq!(after.opinions.as_ref().unwrap().index().trust(3, 1), 0);
                    step(&mut host, 2);
                    assert_eq!(
                        host.snapshot().opinions.as_ref().unwrap().index().trust(3, 2),
                        change
                    );
                    serde_json::to_vec(&host.snapshot()).unwrap()
                });
            if let Some(expected) = &expected {
                assert_eq!(expected, &actual);
            } else {
                expected = Some(actual);
            }
        }
    }
}
