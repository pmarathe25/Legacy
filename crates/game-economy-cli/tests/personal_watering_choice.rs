use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_lots::Place;
use std::path::Path;

#[test]
fn an_empty_water_store_leaves_people_free_to_eat_and_live_crops_are_a_personal_choice() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-personal-watering-choice.toml");
    let run = |workers, quantum, opening: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut saved = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                saved.core.physical.tick_millis = quantum;
                let field = &mut saved.agriculture.as_mut().unwrap().fields[0];
                field.phase = game_economy_agriculture::Phase::Growing;
                field.remaining = 10;
                let water = saved.irrigation.as_ref().unwrap().water;
                let mut host = CoreHost::resume(saved).unwrap();
                let mut watered = Vec::new();
                for &advance in opening {
                    let result = host.advance_continuous(advance, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::ElapsedWatering { at_millis, events } = event {
                            watered.extend(
                                events
                                    .into_iter()
                                    .map(|row| (at_millis, row.person, row.accepted)),
                            );
                        }
                    }
                }
                let snapshot = host.snapshot();
                assert_eq!(
                    (
                        snapshot.core.people[0].hunger,
                        snapshot.core.people[1].hunger
                    ),
                    (0, 60)
                );
                assert_eq!(snapshot.irrigation.as_ref().unwrap().moisture[0].amount, 1);
                assert_eq!(watered, [(0, 2, true)]);
                let source = Place::Stock {
                    region: 1,
                    good: water,
                };
                let stock = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == source)
                    .unwrap();
                assert!(stock.lots.is_empty());
                host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                let next = host.advance_continuous(83, &[]).unwrap();
                assert_eq!(next.failure, None);
                assert!(
                    next.events
                        .iter()
                        .all(|event| !matches!(event, CoreRunEvent::ElapsedWatering { .. }))
                );
                assert_eq!(host.snapshot().core.people[1].hunger, 0);
                watered
            })
    };
    assert_eq!(run(1, 37, &[17]), run(6, 119, &[4, 13]));
}
