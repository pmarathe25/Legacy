use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_lots::{Container, Place};
use std::path::Path;

#[test]
fn observed_trade_ties_require_a_committed_reciprocal_exchange() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-history-integrated-minute.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let offer = opening
        .market
        .as_ref()
        .unwrap()
        .offers
        .iter()
        .find(|offer| offer.proposer == 57 && offer.recipient == 58)
        .unwrap();
    let (offer, supplied_good) = (offer.id, offer.give[0].good);

    let run = |opening: CoreHostSnapshot, workers, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening).unwrap();
                let observed = host
                    .observe_continuously(&[], |stepper| {
                        let mut settled = Vec::new();
                        for &elapsed in parts {
                            let result = stepper.advance(elapsed)?;
                            assert_eq!(result.failure, None);
                            settled.extend(result.events.into_iter().filter_map(
                                |event| match event {
                                    CoreRunEvent::SettledTrades { at_millis, trades } => {
                                        Some((at_millis, trades))
                                    }
                                    _ => None,
                                },
                            ));
                        }
                        Ok::<_, String>(settled)
                    })
                    .unwrap();
                (observed, serde_json::to_vec(&host.snapshot()).unwrap())
            })
    };

    let (observed, state) = run(opening.clone(), 1, &[3_600_000]);
    assert!(observed.iter().any(|(_, trades)| {
        trades
            .iter()
            .any(|row| (row.offer, row.proposer, row.recipient) == (offer, 57, 58))
    }));
    assert_eq!(
        (observed, state),
        run(opening.clone(), 4, &[940_001, 2_659_999])
    );

    let mut unfunded = opening;
    let custody = &mut unfunded.core.physical.custody;
    let source = custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Person(57))
        .unwrap();
    let other_lots = std::mem::take(&mut source.lots)
        .into_iter()
        .filter(|lot| lot.good != supplied_good)
        .collect();
    *source = Container::with_footprints(
        source.place,
        source.capacity,
        other_lots,
        &custody.footprints,
    )
    .unwrap();
    let (observed, _) = run(unfunded, 4, &[3_600_000]);
    assert!(
        observed
            .iter()
            .flat_map(|(_, trades)| trades)
            .all(|row| row.offer != offer)
    );
}
