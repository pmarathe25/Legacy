use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use game_language::writing::Association;
use std::path::Path;

#[test]
fn a_person_can_inscribe_or_eat_when_their_current_materials_allow_it() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-inscription-activity-choice.toml");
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
                assert_eq!(host.advance_continuous(42, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let language = state.social.unwrap().language.unwrap();
                let choices: Vec<_> = language
                    .minds
                    .iter()
                    .map(|mind| {
                        (
                            mind.person,
                            Association {
                                sounds: mind.words[0].sounds.clone(),
                                marks: vec![7],
                            },
                        )
                    })
                    .collect();
                host.choose_written_forms(&choices).unwrap();
                let mut state = host.snapshot();
                for person in &mut state.core.people {
                    person.seek_meals = true;
                }
                host = CoreHost::resume(state).unwrap();
                let mut realized = Vec::new();
                for &elapsed in steps {
                    let run = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::PersonalChoices(rows) = event {
                            realized.extend(rows.into_iter().filter_map(|row| {
                                let key = row.key?;
                                if !matches!(key.domain, 7 | 18) {
                                    return None;
                                }
                                let time = row.tick * quantum + row.offset_millis;
                                Some((time, row.actor, key.domain, row.outcome))
                            }));
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                realized.sort_unstable_by_key(|row| (row.0, row.1));
                assert_eq!(
                    realized,
                    [
                        (83, 1, 18, CoreChoiceOutcome::Accepted),
                        (83, 2, 7, CoreChoiceOutcome::Accepted),
                        (166, 1, 7, CoreChoiceOutcome::Accepted),
                    ]
                );
                let pages = host.snapshot().writing.unwrap().pages;
                assert_eq!(pages.len(), 1);
                assert_eq!(pages[0].author, 1);
                realized
            })
    };
    assert_eq!(run(1, 37, &[125]), run(6, 119, &[29, 13, 55, 28]));
}
