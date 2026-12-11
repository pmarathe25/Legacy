use game_lots::{Container, Lot, Place, State, Store};
use std::{hint::black_box, time::Instant};

fn fixture(people: u64) -> Store {
    let grain = |expires_at| Lot {
        good: 1,
        quantity: 3,
        batch: None,
        item: None,
        freshness: Default::default(),
        expires_at,
    };
    let mut containers =
        vec![Container::new(Place::Stock { region: 1, good: 1 }, 1000, vec![grain(None)]).unwrap()];
    containers.extend((1..=people).map(|person| {
        let capacity = if person == people { 67 } else { 10 };
        let expires = (person == 1).then_some(11);
        Container::new(Place::Person(person), capacity, vec![grain(expires)]).unwrap()
    }));
    Store::compile(State {
        tick: 10,
        revision: 0,
        next_batch: None,
        expiry_millis: None,
        footprints: Default::default(),
        storage_climate: None,
        containers,
    })
    .unwrap()
}

#[test]
fn personal_projection_preserves_live_balances_and_the_full_capacity_limit() {
    let store = fixture(200);
    let (view, limit) = store.personal_view(11, &[1, 55, 201]).unwrap();
    assert_eq!(limit, Some(67));
    let full = store.view(11).unwrap();
    let expected: Vec<_> = [1, 55]
        .into_iter()
        .map(|person| full.container(Place::Person(person)).unwrap().clone())
        .collect();
    assert_eq!(view.containers, expected);
    assert!(view.containers[0].goods.is_empty());
    assert_eq!(view.containers[1].quantity(1), 3);
    assert!(store.personal_view(11, &[55, 1]).is_err());
    assert!(store.personal_view(11, &[55, 55]).is_err());
    assert!(store.personal_view(12, &[1, 55]).is_err());
}

#[test]
#[ignore = "sparse physical projection scaling benchmark"]
fn compare_sparse_and_dense_personal_projection() {
    let store = fixture(150_000);
    let people: Vec<_> = (0..32).map(|i| 1 + i * 4201).collect();
    let workers: usize = std::env::var("RAYON_NUM_THREADS")
        .unwrap_or_else(|_| "1".into())
        .parse()
        .unwrap();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let baseline = store.view(11).unwrap();
            let expected: Vec<_> = people
                .iter()
                .map(|&person| baseline.container(Place::Person(person)).unwrap().clone())
                .collect();
            for run in 0..8 {
                let start = Instant::now();
                let (view, maximum) = black_box(store.personal_view(11, &people).unwrap());
                let sparse = start.elapsed();
                let start = Instant::now();
                let dense = black_box(store.view(11).unwrap());
                let full = start.elapsed();
                assert_eq!(view.containers, expected);
                assert_eq!(maximum, Some(67));
                assert_eq!(dense, baseline);
                eprintln!(
                    "workers={workers} run={run} sparse_ms={:.4} full_ms={:.4}",
                    sparse.as_secs_f64() * 1000.0,
                    full.as_secs_f64() * 1000.0
                );
            }
        });
}
