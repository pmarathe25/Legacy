use game_agreements::{Decision, Proposal, related::RelatedDelivery};
use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_lots::Place;
use std::path::Path;

fn held(state: &CoreHostSnapshot, person: u64, good: u32) -> u64 {
    state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Person(person))
        .unwrap()
        .lots
        .iter()
        .filter(|row| row.good == good)
        .map(|row| row.quantity)
        .sum()
}

#[test]
fn a_received_transfer_can_change_whether_someone_honors_a_separate_promise() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut host = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-related-promises.toml"),
        &content,
    )
    .unwrap();
    let initial = host.snapshot();
    let good = |name| {
        initial
            .core
            .physical
            .goods
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .id
    };
    let timber = good("timber");
    let grain = good("grain");
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);

    let ids = host
        .propose_agreements(&[
            Proposal {
                debtor: 2,
                creditor: 1,
                good: grain,
                quantity: 2,
                due: 1000,
            },
            Proposal {
                debtor: 1,
                creditor: 3,
                good: timber,
                quantity: 2,
                due: 1200,
            },
        ])
        .unwrap();
    host.decide_agreements(&[
        Decision {
            contract: ids[0],
            actor: 1,
            accept: true,
        },
        Decision {
            contract: ids[1],
            actor: 3,
            accept: true,
        },
    ])
    .unwrap();
    let opening = host.snapshot();
    assert_eq!(held(&opening, 1, grain), 0);
    assert_eq!(held(&opening, 3, timber), 0);

    let run = |workers, source_honors: bool, already_wants_to_pay: bool, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut saved = opening.clone();
                let owner = saved.agreements.as_mut().unwrap();
                owner
                    .policies
                    .iter_mut()
                    .find(|row| row.person == 2)
                    .unwrap()
                    .honor = source_honors;
                owner.related_deliveries.push(RelatedDelivery {
                    delivery: ids[1],
                    anticipated_receipt: ids[0],
                    amount_received: 2,
                    value_before_receipt: if already_wants_to_pay { 10 } else { 0 },
                    value_after_receipt: 10,
                    idle: 0,
                });
                let mut host = CoreHost::resume(saved).unwrap();
                let mut transfers = Vec::new();
                for &duration in parts {
                    let report = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(report.failure, None);
                    transfers.extend(report.events.into_iter().filter_map(|event| {
                        if let CoreRunEvent::PromiseTransfers {
                            at_millis,
                            transfers,
                        } = event
                        {
                            Some((at_millis, transfers))
                        } else {
                            None
                        }
                    }));
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let state = host.snapshot();
                assert_eq!(held(&state, 1, grain), if source_honors { 2 } else { 0 });
                assert_eq!(
                    held(&state, 3, timber),
                    if source_honors || already_wants_to_pay {
                        2
                    } else {
                        0
                    }
                );
                let instants: Vec<_> = transfers.iter().map(|(at_millis, _)| *at_millis).collect();
                let expected = match (source_honors, already_wants_to_pay) {
                    (true, false) => vec![100, 200],
                    (false, false) => vec![],
                    _ => vec![100],
                };
                assert_eq!(instants, expected);
                (format!("{transfers:?}"), state)
            })
    };

    assert_eq!(
        run(1, true, false, &[250]),
        run(6, true, false, &[117, 3, 130])
    );
    run(4, false, false, &[250]);
    run(4, false, true, &[250]);
}
