use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

#[test]
fn people_choose_a_remembered_title_among_the_works_they_can_handle() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut host = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-remembered-work-title.toml"),
        &content,
    )
    .unwrap();
    let room = host.advance_continuous(201, &[]).unwrap();
    assert_eq!(room.failure, None);
    assert!(room.events.iter().any(|event| {
        matches!(event, CoreRunEvent::ElapsedEncounters { writing: rows, .. }
            if rows.iter().any(|row| row.listener == 1 && row.page == 10 && row.form_index == Some(0)))
    }));
    let opening = host.snapshot();
    assert!(!opening.writing.as_ref().unwrap().compositions[0].completed);
    assert!(
        opening
            .social
            .as_ref()
            .unwrap()
            .language
            .as_ref()
            .unwrap()
            .writing
            .as_ref()
            .unwrap()
            .observations
            .iter()
            .any(|row| row.person == 1 && row.page == 10)
    );
    let good = opening.writing.as_ref().unwrap().page;

    let run = |workers, acquire: bool, seek_title: bool, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = opening.clone();
                if !seek_title {
                    let writing = snapshot.writing.as_mut().unwrap();
                    std::sync::Arc::make_mut(&mut writing.compositions)[0]
                        .edition
                        .as_mut()
                        .unwrap()
                        .remembered_title = None;
                }
                let mut host = CoreHost::resume(snapshot).unwrap();
                if acquire {
                    let moved = host
                        .transfer_goods(&[Transaction {
                            id: 1,
                            movements: vec![Movement {
                                id: 1,
                                from: Place::Person(2),
                                to: Some(Place::Person(1)),
                                good,
                                quantity: 1,
                                item: Some(10),
                                batch: None,
                            }],
                            creations: vec![],
                        }])
                        .unwrap();
                    assert!(moved.transactions[0].accepted);
                }
                let mut works = Vec::new();
                for &part in parts {
                    let result = host.advance_continuous(part, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::WrittenWorks(editions) = event {
                            works.extend(editions);
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let copied: Vec<_> = works.iter().map(|row| row.source.unwrap().item).collect();
                let expected = match (seek_title, acquire) {
                    (true, true) => vec![10],
                    (true, false) => vec![],
                    _ => vec![9],
                };
                assert_eq!(copied, expected);
                (works, host.snapshot())
            })
    };
    assert_eq!(
        run(1, true, true, &[100]),
        run(6, true, true, &[11, 20, 69])
    );
    run(4, false, true, &[100]);
    run(4, true, false, &[100]);
}
