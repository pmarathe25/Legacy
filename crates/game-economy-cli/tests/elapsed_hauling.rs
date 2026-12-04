use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn haulers_choose_whether_to_help_and_requests_expire_between_decisions() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-hauling.toml");
    let run =
        |workers, quantum, opening: &[u64], closing: &[u64]| {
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
                    for &step in opening {
                        assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                    }
                    let waiting = host.snapshot();
                    let hauling = waiting.hauling.as_ref().unwrap();
                    assert_eq!(waiting.core.people[0].region, Some(2));
                    assert_eq!(waiting.core.people[2].region, Some(1));
                    assert_eq!(hauling.policies[0].retry_at, 132);
                    assert_eq!(hauling.policies[1].retry_at, 0);
                    assert_eq!(hauling.asking[0].next_review, 385);
                    assert_eq!(hauling.requests[0].expires_at, 242);
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&waiting).unwrap()).unwrap(),
                    )
                    .unwrap();

                    let mut expiry = Vec::new();
                    for &step in closing {
                        let advancement = host.advance_continuous(step, &[]).unwrap();
                        assert_eq!(advancement.failure, None);
                        for event in advancement.events {
                            if let CoreRunEvent::HaulingRequestExpiry {
                                at_millis,
                                requests,
                            } = event
                            {
                                expiry.extend(requests.into_iter().map(|request| {
                                    (at_millis, request.requester, request.carrier)
                                }));
                            }
                        }
                    }
                    let final_state = host.snapshot();
                    assert_eq!(final_state.core.people[0].region, Some(1));
                    assert_eq!(final_state.core.people[2].region, Some(1));
                    assert!(final_state.hauling.unwrap().requests.is_empty());
                    assert_eq!(expiry, [(242, 2, 1), (242, 4, 3)]);
                    expiry
                })
        };
    assert_eq!(
        run(1, 37, &[150], &[93]),
        run(6, 119, &[7, 62, 81], &[91, 1, 1])
    );
}
