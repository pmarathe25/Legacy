use game_economy::WrittenEditionMode;
use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_language::Meaning;
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

#[test]
fn physically_held_works_can_be_copied_rephrased_or_left_alone() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-written-editions.toml");
    let simulate = |workers, quantum, after_transfer: &[u64]| {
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
                let started = host.advance_continuous(22, &[]).unwrap();
                assert_eq!(started.failure, None);
                let authored = started
                    .events
                    .into_iter()
                    .find_map(|event| {
                        if let CoreRunEvent::WrittenWorks(rows) = event {
                            Some(rows)
                        } else {
                            None
                        }
                    })
                    .unwrap();
                let [adapted] = authored.as_slice() else {
                    panic!("only the rephrased edition is ready")
                };
                assert_eq!((adapted.person, adapted.at_millis), (2, 0));
                assert_eq!(adapted.glyphs, [vec![11], vec![22]]);
                let source = adapted.source.unwrap();
                assert_eq!(
                    (source.item, source.author, source.mode),
                    (11, 3, WrittenEditionMode::Rephrase)
                );
                assert_eq!(
                    host.observe_written_work(2, adapted.item).unwrap().forms[1].meanings,
                    [Meaning::Person(5)]
                );

                let good = host.snapshot().writing.unwrap().page;
                let moved = host
                    .transfer_goods(&[Transaction {
                        id: 1,
                        movements: vec![Movement {
                            id: 1,
                            from: Place::Person(3),
                            to: Some(Place::Person(1)),
                            good,
                            quantity: 1,
                            batch: None,
                            item: Some(10),
                        }],
                        creations: Vec::new(),
                    }])
                    .unwrap();
                assert!(moved.transactions[0].accepted);

                let mut editions = authored;
                for &step in after_transfer {
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::WrittenWorks(rows) = event {
                            editions.extend(rows);
                        }
                    }
                }
                assert_eq!(editions.len(), 2);
                let copied = &editions[1];
                assert_eq!((copied.person, copied.at_millis), (1, 83));
                assert_eq!(copied.glyphs, [vec![11], vec![12], vec![13]]);
                let source = copied.source.unwrap();
                assert_eq!(
                    (source.item, source.author, source.mode),
                    (10, 3, WrittenEditionMode::Copy)
                );
                assert!(host.observe_written_work(1, 10).is_ok());
                assert!(host.observe_written_work(3, 10).is_err());
                let state = host.snapshot();
                let writing = state.writing.as_ref().unwrap();
                assert_eq!(writing.pages.len(), 6);
                assert_eq!(
                    writing
                        .compositions
                        .iter()
                        .map(|row| row.completed)
                        .collect::<Vec<_>>(),
                    [true, true, false, false]
                );
                for edition in &editions {
                    let page = writing
                        .pages
                        .iter()
                        .find(|page| page.item == edition.item)
                        .unwrap();
                    assert_eq!(page.work.as_ref().unwrap().source, edition.source);
                    let custody = state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|held| held.place == Place::Person(edition.person))
                        .unwrap();
                    assert_eq!(custody.lots.len(), 2);
                }
                editions
            })
    };
    assert_eq!(simulate(1, 37, &[110]), simulate(6, 119, &[17, 44, 11, 38]));
}
