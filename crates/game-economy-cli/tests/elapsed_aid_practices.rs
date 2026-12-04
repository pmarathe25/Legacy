use game_agreements::{Decision, Delivery, Proposal};
use game_economy::core_interval::{AidTransition, CoreHost, CoreRunEvent};
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Constraint {
    None,
    FullRecipient,
    DishonestGiver,
}

#[test]
fn conditional_aid_uses_distinct_real_gifts_and_independent_personal_choices() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scene = content.join("scenarios/economy-elapsed-aid-practices.toml");
    let run = |workers, quantum, steps: &[u64], constraint| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scene, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let barley = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "barley")
                    .unwrap()
                    .id;
                if constraint == Constraint::FullRecipient {
                    let recipient = state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter_mut()
                        .find(|row| row.place == game_lots::Place::Person(1))
                        .unwrap();
                    recipient.capacity = 2;
                }
                if constraint == Constraint::DishonestGiver {
                    let practices = state.giving.as_mut().unwrap().practices.as_mut().unwrap();
                    practices.minds[1].reporting = game_practices::Reporting::Lie;
                }
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(5, &[]).unwrap().failure, None);
                let offer = Proposal {
                    debtor: 2,
                    creditor: 1,
                    good: barley,
                    quantity: 1,
                    due: 20,
                };
                let sent = host.propose_agreements(&[offer.clone(), offer]).unwrap();
                for &contract in &sent {
                    host.decide_agreements(&[Decision {
                        contract,
                        actor: 1,
                        accept: true,
                    }])
                    .unwrap();
                }
                let deliveries: Vec<_> = sent
                    .into_iter()
                    .map(|contract| Delivery {
                        contract,
                        actor: 2,
                        quantity: 1,
                    })
                    .collect();
                let receipts = host.deliver_agreements(&deliveries).unwrap();
                assert_eq!(receipts.iter().filter(|row| row.accepted).count(), 2);
                let pending = host.snapshot().practice_work_evidence.aid_gifts;
                assert_eq!(pending.len(), 2);
                assert_eq!((pending[0].at_millis, pending[1].at_millis), (5, 5));
                assert_eq!((pending[0].sequence, pending[1].sequence), (1, 2));
                if constraint == Constraint::DishonestGiver {
                    let transfer = host
                        .transfer_goods(&[Transaction {
                            id: 1,
                            creations: vec![],
                            movements: vec![Movement {
                                id: 1,
                                from: Place::Person(2),
                                to: Some(Place::Stock {
                                    region: 1,
                                    good: barley,
                                }),
                                good: barley,
                                quantity: 12,
                                batch: None,
                                item: None,
                            }],
                        }])
                        .unwrap();
                    assert!(transfer.transactions[0].accepted);
                }
                let mut transitions = Vec::new();
                for &step in steps {
                    let bytes = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&bytes).unwrap()).unwrap();
                    let advancement = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(advancement.failure, None);
                    for event in advancement.events {
                        if let CoreRunEvent::ElapsedAid { at_millis, events } = event {
                            transitions.extend(events.into_iter().map(|row| (at_millis, row)));
                        }
                    }
                }
                let saved = host.snapshot();
                let mind = &saved
                    .giving
                    .as_ref()
                    .unwrap()
                    .practices
                    .as_ref()
                    .unwrap()
                    .minds[0];
                assert_eq!(
                    mind.cases
                        .iter()
                        .filter(|case| {
                            matches!(
                                case,
                                game_practices::Case::Received {
                                    tick: 5,
                                    helper: 2,
                                    quantity: 1,
                                    ..
                                }
                            )
                        })
                        .count(),
                    2
                );
                assert_eq!(mind.next_review, 133);
                assert!(transitions.iter().any(|(time, row)| *time == 34
                    && matches!(
                        row,
                        AidTransition::Proposed {
                            actor: 1,
                            other: 2,
                            expires_at_millis: 122,
                            ..
                        }
                    )));
                assert!(transitions.iter().any(|(time, row)| *time == 51
                    && matches!(
                        row,
                        AidTransition::Responded {
                            actor: 2,
                            approved: true,
                            ..
                        }
                    )));
                let gifts: Vec<_> = transitions
                    .iter()
                    .filter_map(|(time, row)| match row {
                        AidTransition::Gift { gift } => {
                            Some((*time, gift.giver, gift.recipient, gift.quantity))
                        }
                        _ => None,
                    })
                    .collect();
                if constraint == Constraint::DishonestGiver {
                    assert!(transitions.iter().any(|(_, row)| matches!(
                        row,
                        AidTransition::Readiness {
                            actor: 2,
                            other: 1,
                            claimed_ready: true,
                            ..
                        }
                    )));
                }
                if constraint != Constraint::None {
                    assert!(gifts.is_empty());
                    assert_eq!(saved.practice_work_evidence.aid_sequence, 2);
                } else {
                    assert_eq!(gifts, [(68, 2, 1, 1)]);
                    assert_eq!(saved.practice_work_evidence.aid_sequence, 3);
                }
                transitions
            })
    };
    assert_eq!(
        run(1, 37, &[64], Constraint::None),
        run(6, 159, &[7, 23, 34], Constraint::None)
    );
    run(4, 68, &[64], Constraint::FullRecipient);
    run(4, 68, &[92], Constraint::DishonestGiver);
}
