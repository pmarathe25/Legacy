use game_economy::core_interval::{CoreHost, CoreRunEvent, DirectGivingEvent};
use std::path::Path;

#[test]
fn food_requests_expire_at_the_elapsed_deadline_and_gifts_require_real_stock() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-direct-giving.toml");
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
                let mut observed = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::ElapsedDirectGiving { at_millis, events } = event {
                            observed.extend(events.into_iter().map(|event| (at_millis, event)));
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let state = host.snapshot();
                let giving = state.giving.as_ref().unwrap();
                assert!(giving.requests.is_empty());
                assert_eq!(giving.asking[1].next_review, 116);
                assert_eq!(giving.learning[0].last_helper, Some(2));
                assert_eq!(giving.learning[0].last_help_at, Some(83));
                let observed: Vec<_> = observed
                    .into_iter()
                    .map(|(time, event)| match event {
                        DirectGivingEvent::Asked { request } => {
                            (time, "asked", request.requester, request.target)
                        }
                        DirectGivingEvent::Expired { request } => {
                            (time, "expired", request.requester, request.target)
                        }
                        DirectGivingEvent::Gift { gift } => {
                            (time, "gift", gift.giver, gift.recipient)
                        }
                        DirectGivingEvent::SignalLearned { inference } => {
                            (time, "signal learned", inference.actor, inference.observer)
                        }
                    })
                    .collect();
                assert_eq!(
                    observed,
                    [
                        (0, "asked", 1, 2),
                        (0, "asked", 3, 4),
                        (0, "gift", 2, 1),
                        (55, "expired", 3, 4),
                        (83, "asked", 3, 2),
                        (83, "gift", 2, 3),
                    ]
                );
                observed
            })
    };
    assert_eq!(run(1, 37, &[90]), run(6, 119, &[47, 8, 7, 28]));
}
