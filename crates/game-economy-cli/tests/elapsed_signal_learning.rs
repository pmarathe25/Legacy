use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, DirectGivingEvent};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn opening(window: u64, funded: bool) -> CoreHostSnapshot {
    let custody = if funded { "goods = { bread = 1 }" } else { "" };
    let authored = format!(
        r#"
seed = 19
tick_millis = 37
decision_period_millis = 83
social_period_millis = 29
stock_capacity = 100
food_relief_divisor = 1

[rules]
hunger_rate = {{ units = 1, per_millis = 100 }}
meal_threshold = 5
starvation_threshold = 100
max_health = 100
carrying_capacity = 20
max_work_hunger = 100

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
{custody}

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[dynamics.social]
participants = [{{ person = 1, willing = false }}, {{ person = 2, willing = false }}]
[dynamics.social.rules]
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10

[signals]
catalog = "signals/basic.toml"
[[signals.minds]]
person = 1
idle = 0
attention = 0
expressions = [{{ form = 1, intended = 1, recipient = 2, enabled = true, value = 10 }}]
[[signals.minds]]
person = 2
idle = 0
attention = 1000
remember = true
capacity = 6

[[signals.learning]]
person = 2
good = "bread"
meaning = "comfort"
enabled = true
value = 10
memory_millis = {window}

[giving]
elapsed_giving_unit_millis = 1
[[giving.policies]]
person = 1
recipient = 2
good = "bread"
quantity = 1
recipient_hunger_at_least = 1
willing = true
"#
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let file = std::env::temp_dir().join(format!(
        "legacy-elapsed-signal-inference-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&file, authored).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&file, &content);
    std::fs::remove_file(file).unwrap();
    host.unwrap().snapshot()
}

#[test]
fn elapsed_gift_learning_uses_private_signals_and_only_transferred_goods() {
    for (window, funded, should_learn) in [(40, true, true), (5, true, false), (40, false, false)] {
        let opening = opening(window, funded);
        let mut expected = None;
        for (workers, durations) in [(1, vec![200]), (4, vec![70, 91, 39])] {
            let actual = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(opening.clone()).unwrap();
                    let mut observed = Vec::new();
                    for duration in durations {
                        let run = host.advance_continuous(duration, &[]).unwrap();
                        assert_eq!(run.failure, None);
                        observed.extend(
                            run.events
                                .into_iter()
                                .filter_map(|event| match event {
                                    CoreRunEvent::ElapsedDirectGiving { events, .. } => {
                                        Some(events)
                                    }
                                    _ => None,
                                })
                                .flatten(),
                        );
                        let data = serde_json::to_vec(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_slice(&data).unwrap()).unwrap();
                    }

                    assert_eq!(
                        observed
                            .iter()
                            .filter(|event| matches!(event, DirectGivingEvent::Gift { .. }))
                            .count(),
                        usize::from(funded)
                    );
                    let learned: Vec<_> = observed
                        .iter()
                        .filter_map(|event| match event {
                            DirectGivingEvent::SignalLearned { inference } => Some(inference),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(learned.len(), usize::from(should_learn));
                    if let Some(learned) = learned.first() {
                        assert_eq!(
                            (
                                learned.actor,
                                learned.observer,
                                learned.form,
                                learned.meaning
                            ),
                            (1, 2, 1, 2)
                        );
                        assert_eq!(learned.previous, None);
                    }

                    (observed, serde_json::to_vec(&host.snapshot()).unwrap())
                });
            if let Some(prior) = &expected {
                assert_eq!(prior, &actual);
            }
            expected = Some(actual);
        }
    }
}
