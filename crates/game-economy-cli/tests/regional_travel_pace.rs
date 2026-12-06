use game_economy::{
    Departure,
    core_interval::{CoreHost, CoreHostSnapshot},
};
use std::path::Path;

const SCENE: &str = r#"
seed = 47
tick_millis = 73
decision_period_millis = 500
travel_unit_millis = 100
stock_capacity = 100
food_relief_divisor = 20
good_footprints = { timber = 1 }

[travel_pace]
full_load_additional_per_thousand = 1000
full_injury_additional_per_thousand = 1000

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

[[regions]]
id = 2
stock = {}

[[routes]]
source = 1
destination = 2
ticks = 2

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
health = 50
hunger = 0
willing_to_work = false
seek_meals = false
goods = { timber = 8 }
"#;

fn loaded(quantum: u64, workers: usize) -> CoreHost {
    let path = std::env::temp_dir().join(format!(
        "legacy-regional-pace-{}-{quantum}-{workers}.toml",
        std::process::id()
    ));
    std::fs::write(
        &path,
        SCENE.replace("tick_millis = 73", &format!("tick_millis = {quantum}")),
    )
    .unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let result = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    result.unwrap()
}

fn replay(workers: usize, quantum: u64, opening: &[u64], rest: &[u64]) -> CoreHostSnapshot {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = loaded(quantum, workers);
            let chosen = [
                Departure {
                    person: 1,
                    destination: 2,
                },
                Departure {
                    person: 2,
                    destination: 2,
                },
            ];
            assert!(
                host.depart(&chosen, &[])
                    .unwrap()
                    .iter()
                    .all(|row| row.departed)
            );
            let saved = host.snapshot();
            let travel = saved.core.travel.as_ref().unwrap();
            assert_eq!(travel.journeys[0].arrival_after(100).unwrap(), 200);
            assert_eq!(travel.journeys[1].arrival_after(100).unwrap(), 460);
            let mut elapsed = 0;
            for &step in opening.iter().chain(rest) {
                let run = host.advance_continuous(step, &[]).unwrap();
                assert_eq!(run.failure, None);
                elapsed += step;
                let saved = host.snapshot();
                if elapsed == 300 {
                    assert_eq!(saved.core.people[0].region, Some(2));
                    assert_eq!(saved.core.people[1].region, None);
                    let journey = &saved.core.travel.as_ref().unwrap().journeys[0];
                    assert_eq!(journey.arrival_after(100).unwrap(), 160);
                }
                host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap(),
                )
                .unwrap();
            }
            assert_eq!(elapsed, 460);
            let saved = host.snapshot();
            assert!(saved.core.people.iter().all(|row| row.region == Some(2)));
            assert!(saved.core.travel.as_ref().unwrap().journeys.is_empty());
            saved
        })
}

#[test]
fn actual_load_and_injury_change_travel_time_across_reload_and_worker_counts() {
    assert_eq!(
        replay(1, 73, &[300], &[160]),
        replay(6, 73, &[44, 183, 73], &[7, 153])
    );
    replay(6, 91, &[11, 289], &[157, 3]);
}
