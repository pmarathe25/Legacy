use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_economy_agriculture::{Phase, requests::Outcome};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

fn world(quantum: u64, help_value: i64) -> CoreHost {
    static NEXT_SCENARIO: AtomicU64 = AtomicU64::new(0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scene = r#"
seed = 7
tick_millis = QUANTUM
decision_period_millis = 70
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 50
starvation_damage = 1
max_health = 100
carrying_capacity = 10
max_work_hunger = 20

[[regions]]
id = 1
stock = { grain-seed = 20 }

[[regions]]
id = 2
stock = { grain-seed = 20 }

[[regions]]
id = 3
stock = { grain-seed = 20 }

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
region = 2
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[[people]]
id = 4
region = 3
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[cultivation]
max_hunger = 20
growth_unit_millis = 1000
action_clock = { period_millis = 70, request_unit_millis = 10 }
policies = [{ person = 3, willing = true }, { person = 4, willing = false }]

[[cultivation.fields]]
id = 1
region = 1
crop = "grain"

[[cultivation.fields]]
id = 2
region = 2
crop = "grain"

[[cultivation.fields]]
id = 3
region = 3
crop = "grain"

[cultivation.requests]
next_id = 1
askers = [{ person = 1, worker = 2, field = 1, interval = 11, lifetime = 15 }]
preferences = [{ person = 2, help_value = HELP, effort = 1 }]
"#
    .replace("QUANTUM", &quantum.to_string())
    .replace("HELP", &help_value.to_string());
    let scenario_id = NEXT_SCENARIO.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "legacy-elapsed-field-requests-{}-{scenario_id}.toml",
        std::process::id()
    ));
    std::fs::write(&path, scene).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    loaded.unwrap()
}

#[test]
fn ordinary_farming_and_requests_reconsider_on_their_elapsed_clock() {
    let run = |workers, quantum, help_value, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = world(quantum, help_value);
                let mut receipts = Vec::new();
                let mut record = |run: game_economy::core_interval::CoreRun| {
                    assert_eq!(run.failure, None);
                    receipts.extend(run.events.into_iter().filter_map(|event| match event {
                        CoreRunEvent::FarmReview { at_millis, review } => Some((at_millis, review)),
                        _ => None,
                    }));
                };
                record(host.advance_continuous(1, &[]).unwrap());
                let farm = host.snapshot().agriculture.unwrap();
                let opening = farm.requests.unwrap().pending;
                assert_eq!((opening[0].created_at, opening[0].expires), (0, 150));
                assert_eq!(farm.fields[0].phase, Phase::Fallow);
                assert_eq!(farm.fields[1].phase, Phase::Growing);
                assert_eq!(farm.fields[2].phase, Phase::Fallow);
                for &millis in steps {
                    record(host.advance_continuous(millis, &[]).unwrap());
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let farm = host.snapshot().agriculture.unwrap();
                assert_eq!(
                    farm.action_clock.unwrap().last_review_millis,
                    Some(70),
                    "physical quantum {quantum} and help value {help_value}"
                );
                let phases: Vec<_> = farm.fields.into_iter().map(|field| field.phase).collect();
                (phases, farm.requests.unwrap().events, receipts)
            })
    };
    let willing = run(1, 1000, 4, &[70]);
    assert_eq!(willing, run(6, 37, 4, &[25, 11, 12, 22]));
    assert_eq!(willing.0, [Phase::Growing, Phase::Growing, Phase::Fallow]);
    assert_eq!(willing.1[0].outcome, Outcome::Fulfilled);
    assert_eq!((willing.2[0].0, willing.2[0].1.work[0].person), (0, 3));
    assert_eq!((willing.2[1].0, willing.2[1].1.work[0].person), (70, 2));
    let unwilling = run(6, 37, -4, &[70]);
    assert_eq!(unwilling.0, [Phase::Fallow, Phase::Growing, Phase::Fallow]);
    assert_eq!(unwilling.1[0].outcome, Outcome::Refused);
    assert!(unwilling.2[1].1.work.is_empty());
}

#[test]
fn a_pending_cultivation_request_expires_between_decisions() {
    let run = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = world(quantum, 4);
                let opening = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(opening.failure, None);
                let snapshot = host.snapshot();
                let requests = snapshot.agriculture.unwrap().requests.unwrap();
                assert_eq!(
                    (requests.pending[0].created_at, requests.pending[0].expires),
                    (0, 150)
                );
                let mut expiries = Vec::new();
                for &millis in steps {
                    let result = host.advance_continuous(millis, &[2]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::FarmReview { at_millis, review } = event {
                            expiries.extend(review.requests.into_iter().filter_map(|row| {
                                (row.outcome == Outcome::Expired)
                                    .then_some((at_millis, row.request))
                            }));
                        }
                    }
                    let snapshot = host.snapshot();
                    let owner = snapshot.agriculture.as_ref().unwrap();
                    let pending = &owner.requests.as_ref().unwrap().pending;
                    let now = host.core().simulated_millis();
                    if now < 150 {
                        assert_eq!(pending[0].expires, 150);
                    } else {
                        assert!(pending.is_empty());
                        assert_eq!(owner.action_clock.unwrap().last_review_millis, Some(140));
                    }
                    let saved = serde_json::to_vec(&snapshot).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                expiries
            })
    };
    assert_eq!(run(1, 1000, &[149]), [(150, 1)]);
    assert_eq!(run(4, 37, &[72, 76, 1]), [(150, 1)]);
    assert_eq!(run(6, 150, &[28, 120, 1]), [(150, 1)]);
}
