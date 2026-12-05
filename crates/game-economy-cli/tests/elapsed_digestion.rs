use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn a_shared_meal_can_feel_different_and_fullness_clears_with_elapsed_time() {
    let scenario = r#"
seed = 7
tick_millis = 1000
decision_period_millis = 100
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

[digestion]
capacity = 4
clearing_units = 1
clearing_millis = 25
discomfort = 40
individual_capacity = { "2" = 8 }

[[regions]]
id = 1
stock = {}

[[people]]
id = 1
region = 1
health = 100
hunger = 8
willing_to_work = false
seek_meals = true
controlled = true
goods = { bread = 8 }

[[people]]
id = 2
region = 1
health = 100
hunger = 8
willing_to_work = false
seek_meals = true
controlled = true
goods = { bread = 8 }

[[personal_choices]]
id = 1
idle = 0
preferences = [{ domain = 7, enabled = true, bias = 0 }]

[[personal_choices]]
id = 2
idle = 0
preferences = [{ domain = 7, enabled = true, bias = 0 }]
"#;
    let path = std::env::temp_dir().join(format!("legacy-digestion-{}.toml", std::process::id()));
    std::fs::write(&path, scenario).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let loaded = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let mut host = loaded.unwrap();
    let opening = host.snapshot();
    let good = |name| {
        opening
            .core
            .physical
            .goods
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .id
    };
    let bread = good("bread");
    assert!(!host.eat_controlled(1, good("grain")).unwrap());
    assert_eq!(host.core().stomach_fullness_per_mille(1), Some(0));
    assert!(host.eat_controlled(1, bread).unwrap());
    assert!(host.eat_controlled(2, bread).unwrap());
    assert_eq!(host.core().stomach_fullness_per_mille(1), Some(1_000));
    let mut state = host.snapshot();
    for person in &mut state.core.people {
        person.controlled = false;
        person.hunger = 8;
    }

    let run = |workers, elapsed: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(state.clone()).unwrap();
                let (choices, _) = host.preview_personal_choices(&[]).unwrap();
                assert_eq!(choices.iter().map(|row| row.actor).collect::<Vec<_>>(), [2]);
                let mut meals = Vec::new();
                for &millis in elapsed {
                    let run = host.advance_continuous(millis, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::Meals(rows) = event {
                            meals.extend(rows);
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(meals, [(2, bread), (1, bread)]);
                assert_eq!(host.core().stomach_fullness_per_mille(1), Some(490));
                assert_eq!(host.core().stomach_fullness_per_mille(2), Some(245));
                host.snapshot()
            })
    };
    assert_eq!(run(1, &[151]), run(6, &[1, 49, 51, 50]));
}
