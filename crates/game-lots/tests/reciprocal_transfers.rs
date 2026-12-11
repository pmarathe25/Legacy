use game_lots::{
    Container, Footprint, Footprints, Lot, Movement, Place, State, Store, Transaction,
};
use std::{hint::black_box, time::Instant};

fn fixture(pairs: u64, crossed: bool) -> (State, Vec<Transaction>) {
    let footprints = Footprints::new(vec![Footprint { good: 2, units: 2 }]).unwrap();
    let stock = |good, quantity, expires_at, batch| Lot {
        good,
        quantity,
        expires_at,
        batch: Some(batch),
        freshness: Default::default(),
        item: None,
    };
    let mut containers = Vec::new();
    let mut actions = Vec::new();
    for i in 0..pairs {
        let (a, b) = if crossed {
            (Place::Person(i + 1), Place::Person(i + pairs + 1))
        } else {
            (Place::Person(i * 2 + 1), Place::Person(i * 2 + 2))
        };
        containers.extend([
            Container::with_footprints(
                a,
                if i % 5 == 2 { 6 } else { 9 },
                vec![
                    stock(1, 2, Some(30), 4 * i + 1),
                    stock(1, 4, Some(40), 4 * i + 2),
                ],
                &footprints,
            )
            .unwrap(),
            Container::with_footprints(
                b,
                8,
                vec![
                    stock(2, 2, Some(15), 4 * i + 3),
                    stock(2, 2, None, 4 * i + 4),
                ],
                &footprints,
            )
            .unwrap(),
        ]);
        actions.push(Transaction {
            id: i + 1,
            movements: vec![
                Movement {
                    id: 2 * i + 1,
                    from: a,
                    to: Some(b),
                    good: 1,
                    quantity: if i % 5 == 1 { 7 } else { 3 },
                    item: None,
                    batch: None,
                },
                Movement {
                    id: 2 * i + 2,
                    from: b,
                    to: Some(a),
                    good: 2,
                    quantity: if i % 5 == 2 { 4 } else { 3 },
                    item: None,
                    batch: None,
                },
            ],
            creations: Vec::new(),
        });
    }
    containers.sort_unstable_by_key(|row| row.place);
    (
        State {
            tick: 0,
            revision: 0,
            next_batch: Some(4 * pairs + 1),
            expiry_millis: Some(0),
            storage_climate: None,
            footprints,
            containers,
        },
        actions,
    )
}

#[test]
fn exclusive_swaps_preserve_exact_cohorts_and_use_simultaneous_capacity() {
    for (workers, crossed) in [(1, false), (6, false), (6, true)] {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let (state, mut actions) = fixture(260, crossed);
                if crossed {
                    actions.reverse();
                }
                let mut optimized = Store::compile(state.clone()).unwrap();
                let mut reference = Store::compile(state).unwrap();
                let staged = optimized.prepare_transactions_now(11, &actions).unwrap();
                // The advancing API still uses the general arbiter. The explicit
                // custody clock keeps both drafts at the same expiry instant.
                let ordinary = reference.prepare_transactions(11, &actions).unwrap();
                assert_eq!(staged.transactions(), ordinary.transactions());
                assert!(staged.transactions()[0].accepted);
                assert!(!staged.transactions()[1].accepted);
                assert!(!staged.transactions()[2].accepted);
                let actual = optimized.commit(staged).unwrap();
                assert_eq!(actual, reference.commit(ordinary).unwrap());
                assert_eq!(optimized.containers(), reference.containers());
                assert_eq!(optimized.next_expiry(), reference.next_expiry());
                assert_eq!(actual.0[0].lots[0].batch, Some(1));
                assert_eq!(actual.0[0].lots[1].quantity, 1);
            });
    }
}

#[test]
fn contested_swaps_still_arbitrate_and_duplicate_movements_fail() {
    let (state, mut actions) = fixture(128, false);
    let mut conflict = actions[0].clone();
    conflict.id = 129;
    for movement in &mut conflict.movements {
        movement.id += 256;
    }
    actions.push(conflict);

    let optimized = Store::compile(state.clone()).unwrap();
    let reference = Store::compile(state).unwrap();
    let staged = optimized.prepare_transactions_now(11, &actions).unwrap();
    let ordinary = reference.prepare_transactions(11, &actions).unwrap();
    assert_eq!(staged.transactions(), ordinary.transactions());
    assert_ne!(
        staged.transactions()[0].accepted,
        staged.transactions()[128].accepted
    );
    actions.pop();
    actions[127].movements[1].id = actions[0].movements[0].id;
    assert!(optimized.prepare_transactions_now(11, &actions).is_err());
}

#[test]
#[ignore = "physical exchange scaling benchmark"]
fn compare_exclusive_exchange_preparation() {
    let (state, actions) = fixture(25_000, false);
    let workers: usize = std::env::var("RAYON_NUM_THREADS")
        .unwrap_or_else(|_| "1".into())
        .parse()
        .unwrap();
    let settings = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap();
    settings.install(|| {
        let mut expected = None;
        for (run, general) in [false, true, true, false, false, true, true, false]
            .into_iter()
            .enumerate()
        {
            let store = Store::compile(state.clone()).unwrap();
            let start = Instant::now();
            let draft = if general {
                store.prepare_transactions(11, black_box(&actions)).unwrap()
            } else {
                store
                    .prepare_transactions_now(11, black_box(&actions))
                    .unwrap()
            };
            let prepared = start.elapsed();
            let transactions = draft.transactions().to_vec();
            let mut store = store;
            let start = Instant::now();
            let receipts = store.commit(draft).unwrap();
            let published = start.elapsed();
            let fingerprint = (transactions, receipts, store.containers().to_vec());
            if let Some(expected) = &expected {
                assert_eq!(expected, &fingerprint);
            } else {
                expected = Some(fingerprint);
            }
            eprintln!(
                "workers={workers} run={run} general={general} prepare_ms={:.4} commit_ms={:.4}",
                prepared.as_secs_f64() * 1000.0,
                published.as_secs_f64() * 1000.0
            );
        }
    });
}
