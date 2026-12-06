use game_economy_local_transport::discussion::{
    Discussion, Heard, Interest,
    citations::{self, Book, Pending, Preference, Quoted},
};
use std::time::Instant;

#[test]
#[ignore = "parallel scaling fixture with independent stocking conversations"]
fn reconcile_many_observed_quotations() {
    const PEOPLE: u64 = 16_384;
    let opening = Discussion {
        interests: (1..=PEOPLE)
            .map(|person| Interest {
                person,
                store: 1,
                good: 1,
                retain_millis: 500,
                support_at_least: 1,
                consultation: None,
                heard: Vec::new(),
            })
            .collect(),
        citations: Some(Book::new(
            (1..=PEOPLE)
                .map(|person| citations::Interest {
                    person,
                    store: 1,
                    good: 1,
                    preference: Preference {
                        listen: true,
                        ..Preference::default()
                    },
                    pending: Vec::new(),
                })
                .collect(),
        )),
    };
    let quotes: Vec<_> = (1..=PEOPLE)
        .map(|listener| Quoted {
            listener,
            store: 1,
            good: 1,
            claim: Pending {
                reporter: 2 * listener + PEOPLE,
                attributed_to: 2 * listener + PEOPLE + 1,
                support: false,
                at_millis: 100,
            },
        })
        .collect();
    let direct: Vec<_> = quotes
        .iter()
        .map(|row| {
            (
                row.listener,
                row.store,
                row.good,
                Heard {
                    speaker: row.claim.attributed_to,
                    support: true,
                    at_millis: 200,
                },
            )
        })
        .collect();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let (elapsed, mismatches) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut owner = opening.clone();
                let start = Instant::now();
                assert!(owner.assess_quotes(&[], &quotes, None).is_empty());
                let mismatches = owner.assess_quotes(&direct, &[], None);
                let elapsed = start.elapsed();
                assert!(owner.assess_quotes(&direct, &[], None).is_empty());
                assert_eq!(owner, opening);
                (elapsed, mismatches)
            });
        assert_eq!(mismatches.len(), PEOPLE as usize);
        if let Some(previous) = &reference {
            assert_eq!(previous, &mismatches);
        } else {
            reference = Some(mismatches);
        }
        println!(
            "workers={workers} milliseconds={:.2}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
