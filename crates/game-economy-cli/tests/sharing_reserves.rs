use game_economy::core_interval::{CoreHost, CoreRunEvent, DirectGivingEvent};
use std::path::Path;

#[test]
fn donors_can_keep_different_reserves_or_choose_to_yield_under_pressure() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-sharing-reserves.toml");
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
                let barley = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == "barley")
                    .unwrap()
                    .id;
                let grain = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == "grain")
                    .unwrap()
                    .id;
                let mut host = CoreHost::resume(state).unwrap();
                let mut gifts = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::ElapsedDirectGiving { at_millis, events } = event {
                            gifts.extend(events.into_iter().filter_map(|event| match event {
                                DirectGivingEvent::Gift { gift } => Some((
                                    at_millis,
                                    gift.giver,
                                    gift.recipient,
                                    gift.good,
                                    gift.quantity,
                                )),
                                _ => None,
                            }));
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(gifts, [(0, 2, 1, barley, 10), (0, 6, 5, grain, 10)]);
                assert!(host.snapshot().giving.unwrap().requests.is_empty());
                gifts
            })
    };
    assert_eq!(run(1, 37, &[60]), run(6, 119, &[13, 31, 16]));
}
