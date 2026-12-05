use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn people_respond_differently_to_an_actual_failed_sowing() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-adaptive-seed-choice.toml");
    let run = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let mut host = CoreHost::resume(state).unwrap();
                let mut events = Vec::new();
                for &step in steps {
                    let result = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::PersonalChoices(rows) = event {
                            events.extend(rows.into_iter().filter_map(|row| {
                                (row.key?.domain == 11).then_some((
                                    row.tick * quantum + row.offset_millis,
                                    row.actor,
                                    row.outcome,
                                ))
                            }));
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(
                    events,
                    [
                        (0, 1, CoreChoiceOutcome::Denied),
                        (0, 2, CoreChoiceOutcome::Denied),
                        (50, 1, CoreChoiceOutcome::Accepted),
                        (50, 2, CoreChoiceOutcome::Denied),
                    ]
                );
                let owner = host.snapshot().agriculture.unwrap().provenance.unwrap();
                let [planting] = owner.plantings.as_slice() else {
                    panic!("expected a single planting");
                };
                assert_eq!(planting.planter, Some(1));
                assert_eq!(planting.planted_at_millis, Some(50));
                assert_eq!(planting.seeds[0].batch, Some(11));
                let value = |index: usize| {
                    owner.profiles[index]
                        .preferences
                        .iter()
                        .find(|row| row.batch == 12)
                        .unwrap()
                        .value
                };
                assert_eq!((value(0), value(1)), (1, 14));
                events
            })
    };
    assert_eq!(run(1, 37, &[55]), run(6, 119, &[11, 29, 12, 3]));
}
