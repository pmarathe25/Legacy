use game_economy::core_interval::CoreHost;
use game_lots::Place;
use std::path::Path;

#[test]
fn people_can_eat_existing_food_or_deliberately_build_reserves() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-personal-food-reserves.toml");
    let execute = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let good = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == "barley")
                    .unwrap()
                    .id;
                let mut host = CoreHost::resume(state).unwrap();
                for &step in steps {
                    let result = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    let save = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&save).unwrap()).unwrap();
                }
                let state = host.snapshot();
                let quantity = |place| {
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == place)
                        .unwrap()
                        .lots
                        .iter()
                        .filter(|lot| lot.good == good)
                        .map(|lot| lot.quantity)
                        .sum::<u64>()
                };
                let outcome = (
                    state.core.people[0].hunger,
                    quantity(Place::Person(1)),
                    state.core.people[1].hunger,
                    quantity(Place::Person(2)),
                    quantity(Place::Stock { region: 1, good }),
                );
                assert_eq!(outcome, (0, 0, 60, 20, 40));
                outcome
            })
    };
    assert_eq!(execute(1, 37, &[55]), execute(6, 119, &[1, 14, 40]));
}
