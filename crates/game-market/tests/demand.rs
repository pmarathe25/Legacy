use game_market::{
    Offer,
    demand::{Demand, Preference},
};
use game_production_model::Amount;
use std::{num::NonZeroU64, time::Instant};

fn preference(person: u64) -> Preference {
    Preference {
        person,
        retain_millis: NonZeroU64::new(2_000).unwrap(),
        resale_weight: 12,
    }
}

fn trade(id: u64, proposer: u64, recipient: u64) -> Offer {
    Offer {
        id,
        proposer,
        recipient,
        proposed_at: 0,
        give: [Amount {
            good: 1,
            quantity: 3,
        }]
        .into_iter()
        .collect(),
        receive: [Amount {
            good: 2,
            quantity: 2,
        }]
        .into_iter()
        .collect(),
    }
}

#[test]
fn named_counterparties_decay_and_portable_durable_goods_retain_more_value() {
    let mut owner = Demand::new(vec![preference(1)]);
    for partner in 2..=65 {
        owner.observe(&[&trade(partner, 1, partner)], u128::from(partner));
    }
    owner.observe(&[&trade(66, 1, 66)], 66);
    assert_eq!(owner.records_for(1).len(), 64);
    assert_eq!(owner.records_for(1)[0].counterparty, 3);
    assert!(owner.records_for(66).is_empty());
    let previous = owner.clone();
    owner.observe(&[&trade(66, 1, 66), &trade(2, 1, 2)], 2);
    assert_eq!(previous, owner);
    let fresh = owner.value(1, 1, 66, 1, None);
    assert_eq!(owner.value(1, 1, 66, 3, None), fresh / 3);
    assert_eq!(owner.value(1, 1, 66, 1, Some(1000)), fresh / 2);
    assert!(owner.value(1, 1, 1066, 1, None) < fresh);
    assert_eq!(owner.value(1, 1, 2066, 1, None), 0);
}

#[test]
#[ignore = "parallel scaling fixture with thousands of observed trades"]
fn independent_traders_publish_demand_without_a_global_ledger_scan() {
    const PAIRS: u64 = 32_768;
    let offers: Vec<_> = (1..=PAIRS)
        .map(|index| trade(index, 2 * index - 1, 2 * index))
        .collect();
    let accepted: Vec<_> = offers.iter().collect();
    let opening = Demand::new((1..=2 * PAIRS).map(preference).collect());
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let (elapsed, demand) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut owner = opening.clone();
                let start = Instant::now();
                owner.observe(&accepted, 300);
                (start.elapsed(), owner)
            });
        assert_eq!(
            (1..=2 * PAIRS)
                .map(|person| demand.records_for(person).len())
                .sum::<usize>(),
            (2 * PAIRS) as usize
        );
        if let Some(previous) = reference.as_ref() {
            assert_eq!(previous, &demand);
        } else {
            reference = Some(demand);
        }
        println!(
            "workers={workers} milliseconds={:.2}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
