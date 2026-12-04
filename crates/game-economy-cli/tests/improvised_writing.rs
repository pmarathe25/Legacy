use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn writers_compose_different_works_from_their_own_vocabulary_and_marks() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-improvised-writing.toml");
    let run = |workers, quantum, steps: &[u64]| {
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
                let mut editions = Vec::new();
                for &step in steps {
                    let result = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::WrittenWorks(rows) = event {
                            editions.extend(rows);
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(editions.len(), 2);
                assert!(
                    editions
                        .iter()
                        .all(|row| row.improvised && row.at_millis == 0)
                );
                let owner = host.snapshot().writing.unwrap();
                let verses: Vec<_> = editions
                    .iter()
                    .map(|row| {
                        let page = owner
                            .pages
                            .iter()
                            .find(|page| page.item == row.item)
                            .unwrap();
                        let forms = &page.work.as_ref().unwrap().forms;
                        assert_eq!(&row.glyphs, forms);
                        (row.person, forms.clone())
                    })
                    .collect();
                assert_eq!(
                    verses,
                    [
                        (1, vec![vec![12], vec![11], vec![12]]),
                        (2, vec![vec![21], vec![22]])
                    ]
                );
                assert!(!owner.compositions[2].completed);
                (editions, verses)
            })
    };
    assert_eq!(run(1, 37, &[130]), run(6, 119, &[11, 27, 56, 36]));
}
