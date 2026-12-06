use game_economy::core_interval::{CoreHost, CoreHostSnapshot};
use std::path::Path;

const SCENE: &str = r#"
seed = 21
tick_millis = 37
decision_period_millis = 250
fatigue_rate_period_millis = 100
elapsed_fatigue = true
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_rate = { units = 0, per_millis = 1000 }
meal_threshold = 5
starvation_threshold = 50
max_health = 100
carrying_capacity = 10
max_work_hunger = 20

[[regions]]
id = 1
stock = {}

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

[fatigue.rules]
capacity = 25
baseline_gain = 0
work_gain = 1
idle_recovery = 1
rest_recovery = 5
rest_at = 15
resume_at = 5
exhaustion_at = 25
exhaustion_damage = 1

[environment]
exposure_period_millis = 100

[[environment.regions]]
region = 1
damage = 0
shelter = 1
shelter_reduction = 0

[environment.thermal]
neutral_celsius = 20
coupling_millicelsius_per_degree = 100
approach_millicelsius = 2000
tolerance_millicelsius = 2000
injury_step_millicelsius = 1000
clothing_millicelsius_per_unit = 100
wet_cooling_millicelsius = 100
drying_per_sample = 0
climates = [{ region = 1, ambient_celsius = 10, shelter_buffer_celsius = 10 }]
shelter_choices = [{ person = 2, protection_weight = 1 }]
strain = { comfortable_offset_millicelsius = 200, millicelsius_per_fatigue_unit = 200 }
"#;

fn run(workers: usize, quantum: u64, frames: &[u64]) -> CoreHostSnapshot {
    let make = || {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = std::env::temp_dir().join(format!(
            "legacy-thermal-strain-{}-{workers}-{quantum}.toml",
            std::process::id()
        ));
        std::fs::write(
            &path,
            SCENE.replace("tick_millis = 37", &format!("tick_millis = {quantum}")),
        )
        .unwrap();
        let result = game_economy_cli::core_scenario(&path, &root.join("content"));
        std::fs::remove_file(path).unwrap();
        result.unwrap()
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = make();
            for &step in frames {
                let run = host.advance_continuous(step, &[]).unwrap();
                assert_eq!(run.failure, None);
                host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap()).unwrap(),
                )
                .unwrap();
            }
            host.snapshot()
        })
}

#[test]
fn discomfort_causes_elapsed_fatigue_before_it_can_injure_a_person() {
    let first = run(1, 37, &[99]);
    assert!(first.fatigue.unwrap().fatigue.people.is_empty());
    let later = run(1, 37, &[225]);
    let split = run(6, 71, &[21, 79, 49, 76]);
    for state in [later, split] {
        let thermal = state.environment.unwrap().thermal.unwrap();
        assert_eq!(thermal.body(1).unwrap().offset_millicelsius, -1000);
        assert_eq!(thermal.body(2).unwrap().offset_millicelsius, 0);
        assert!(state.core.people.iter().all(|person| person.health == 100));
        let fatigue = state.fatigue.unwrap();
        assert_eq!(fatigue.fatigue.people.len(), 1);
        assert_eq!(
            (
                fatigue.fatigue.people[0].id,
                fatigue.fatigue.people[0].fatigue
            ),
            (1, 3)
        );
        assert_eq!(fatigue.remainders, [(1, 75)]);
    }
}
