use game_economy::core_interval::CoreHost;
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

#[test]
fn authors_and_learners_retry_after_elapsed_delay_and_use_real_material() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-writing-retry.toml");
    let run = |workers, quantum, before_due: &[u64], after_due: &[u64]| {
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
                assert_eq!(host.advance_continuous(5, &[]).unwrap().failure, None);
                let writing = host.snapshot().writing.unwrap();
                assert_eq!(writing.practice[0].retry_at, 146);
                assert_eq!(writing.authors[0].retry_at, 146);
                assert_eq!(writing.text_authors[0].retry_at, 146);
                let supplies = [writing.paper, writing.ink];
                let transactions: Vec<_> = (1..=3)
                    .map(|person| Transaction {
                        id: person,
                        creations: vec![],
                        movements: supplies
                            .into_iter()
                            .enumerate()
                            .map(|(index, good)| Movement {
                                id: person * 2 + index as u64,
                                from: Place::Stock { region: 1, good },
                                to: Some(Place::Person(person)),
                                good,
                                quantity: 1,
                                batch: None,
                                item: None,
                            })
                            .collect(),
                    })
                    .collect();
                assert!(
                    host.transfer_goods(&transactions)
                        .unwrap()
                        .transactions
                        .iter()
                        .all(|row| row.accepted)
                );
                for &step in before_due {
                    assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                }
                let snapshot = host.snapshot();
                let writing = snapshot.writing.as_ref().unwrap();
                assert_eq!(writing.practice[0].progress, 0);
                assert!(writing.pages.is_empty());
                assert!(!writing.authors[0].completed);
                assert!(!writing.text_authors[0].completed);
                host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                for &step in after_due {
                    assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                }
                let writing = host.snapshot().writing.unwrap();
                assert_eq!(writing.practice[0].progress, 1);
                assert!(writing.literacy[0].write);
                assert!(writing.authors[0].completed);
                assert!(writing.text_authors[0].completed);
                assert_eq!(writing.pages.len(), 2);
                assert_eq!(writing.pages[0].claim.as_ref().unwrap().food, 13);
                assert_eq!(writing.pages[1].text.as_deref(), Some("The river is cold."));
                writing
                    .pages
                    .iter()
                    .map(|page| (page.item, page.author))
                    .collect::<Vec<_>>()
            })
    };
    assert_eq!(
        run(1, 37, &[160], &[2]),
        run(6, 119, &[46, 92, 22], &[1, 1])
    );
}
