use game_market::{
    Offer,
    conventions::{Conventions, Preference},
};
use game_production_model::Amount;
use std::{num::NonZeroU64, time::Instant};

#[test]
#[ignore = "parallel scaling fixture with thousands of observed trades"]
fn repeated_trade_quantities_publish_independent_personal_records() {
    const PAIRS: u64 = 16_384;
    let record = [Amount {
        good: 1,
        quantity: 3,
    }];
    let payment = [Amount {
        good: 2,
        quantity: 2,
    }];
    let offers: Vec<_> = (0..2 * PAIRS)
        .map(|index| Offer {
            id: index + 1,
            proposer: 1 + 2 * (index / 2),
            recipient: 2 + 2 * (index / 2),
            give: record.iter().cloned().collect(),
            receive: payment.iter().cloned().collect(),
            proposed_at: 0,
        })
        .collect();
    let accepted: Vec<_> = offers.iter().collect();
    let opening = Conventions {
        preferences: (1..=2 * PAIRS)
            .map(|person| Preference {
                person,
                adopt_after: NonZeroU64::new(2),
                min_teacher_trust: None,
                share: false,
                adapt_by: 0,
            })
            .collect(),
        units: Vec::new(),
    };
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let (elapsed, units, changes) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut owner = opening.clone();
                let tick = Instant::now();
                let delta = owner.observe_exchanges(&accepted, 300, |_| false);
                owner.publish(delta.edits);
                (tick.elapsed(), owner.units, delta.changes)
            });
        assert_eq!(units.len(), 4 * PAIRS as usize);
        assert_eq!(changes.len(), units.len());
        if let Some(previous) = reference.as_ref() {
            assert_eq!(previous, &(units, changes));
        } else {
            reference = Some((units, changes));
        }
        println!(
            "workers={workers} milliseconds={:.2}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
