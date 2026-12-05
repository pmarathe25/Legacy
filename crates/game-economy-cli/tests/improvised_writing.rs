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

#[test]
fn a_writer_can_show_a_work_and_the_listener_can_remember_distinct_parts() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let template =
        std::fs::read_to_string(content.join("scenarios/economy-improvised-writing.toml")).unwrap();
    let source = template
        .replace("\r\n", "\n")
        .replace(
            "decision_period_millis = 83",
            "decision_period_millis = 83\nsocial_period_millis = 53",
        )
        .replace(
            "participants = []",
            "participants = [{ person = 1, willing = true }, { person = 3, willing = true }]",
        )
        .replace(
            "[language.writing]\ncapacity = 8",
            r#"[language.writing]
capacity = 8
sharing = [
    { person = 1, show_works = true },
    { person = 3, adopt = false, remember_capacity = 4 },
]"#,
        )
        .replace(
            "[[regions]]",
            r#"[[language.minds]]
person = 3

[[regions]]"#,
        );
    let path = std::env::temp_dir().join(format!("legacy-show-work-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let scene = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let opening = scene.unwrap().snapshot();
    let run = |workers, quantum, steps: &[u64], willing| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.core.physical.tick_millis = quantum;
                let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
                let writing = std::sync::Arc::make_mut(language.writing.as_mut().unwrap());
                writing.sharing[0].show_works = willing;
                let mut host = CoreHost::resume(state).unwrap();
                let mut explanations = Vec::new();
                for &step in steps {
                    let result = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::ElapsedEncounters {
                            at_millis, writing, ..
                        } = event
                        {
                            explanations
                                .extend(writing.into_iter().map(|event| (at_millis, event)));
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let state = host.snapshot();
                let writing = state.writing.unwrap();
                let author_page = writing.pages.iter().find(|page| page.author == 1).unwrap();
                let work = author_page.work.as_ref().unwrap();
                let language = state.social.unwrap().language.unwrap();
                let forms = language.writing.unwrap();
                assert!(!forms.minds.iter().any(|mind| mind.person == 3));
                if willing {
                    let stored: Vec<_> = forms
                        .observations
                        .iter()
                        .map(|row| row.form_index)
                        .collect();
                    assert_eq!(stored, [Some(0), Some(1), Some(2)]);
                    assert!(forms.observations.iter().all(|row| row.person == 3
                        && row.page == author_page.item
                        && row.heard.is_some()));
                    assert!(explanations.iter().all(|(at, event)| {
                        *at >= 53
                            && event.speaker == 1
                            && event.listener == 3
                            && event.page == author_page.item
                            && event.adopted.is_none()
                            && event.marks == work.forms[usize::from(event.form_index.unwrap())]
                    }));
                } else {
                    assert!(forms.observations.is_empty());
                    assert!(explanations.is_empty());
                }
                explanations
                    .into_iter()
                    .map(|(at, event)| (at, event.form_index, event.marks, event.spoken))
                    .collect::<Vec<_>>()
            })
    };
    assert_eq!(
        run(1, 37, &[1698], true),
        run(6, 119, &[37, 82, 310, 131, 1138], true)
    );
    assert!(run(1, 37, &[1698], false).is_empty());
}
