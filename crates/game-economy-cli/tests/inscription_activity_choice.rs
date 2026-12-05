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

#[test]
fn a_saved_inscription_does_not_switch_to_a_revised_glyph() {
    use game_economy::core_interval::{CoreChoiceIntent, DecisionPhase};
    use game_language::{Meaning, Word};
    use game_lots::Place;
    use serde_json::json;

    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario =
        std::fs::read_to_string(content.join("scenarios/economy-inscription-activity-choice.toml"))
            .unwrap()
            .replace(
                "goods = { barley = 10, paper = 1 }",
                "goods = { barley = 10, paper = 1, ink = 1 }",
            );
    let path = std::env::temp_dir().join(format!(
        "legacy-selected-inscription-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, scenario).unwrap();
    let initial = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let initial = initial.unwrap().snapshot();
    let run = |workers, quantum| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = initial.clone();
                state.core.physical.tick_millis = quantum;
                let ink = state.writing.as_ref().unwrap().ink;
                let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
                language
                    .assign_words(&[1, 2].map(|person| {
                        (
                            person,
                            Word {
                                meaning: Meaning::Place(1),
                                sounds: vec![0, 1],
                            },
                        )
                    }))
                    .unwrap();
                let mut host = CoreHost::resume(state).unwrap();
                host.choose_written_forms(&[
                    (
                        1,
                        Association {
                            sounds: vec![0, 1],
                            marks: vec![8],
                        },
                    ),
                    (
                        2,
                        Association {
                            sounds: vec![0, 1],
                            marks: vec![7],
                        },
                    ),
                ])
                .unwrap();
                let mut state = host.snapshot();
                let selected = |actor| -> CoreChoiceIntent {
                    serde_json::from_value(json!({
                        "actor": actor, "key": {"domain": 18, "action": 1},
                        "experiment_value": 1, "written_form": {"sounds": [0, 1], "marks": [7]},
                    }))
                    .unwrap()
                };
                state.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenMarkInscription {
                    meal_people: Vec::new(),
                    intents: vec![selected(1), selected(2)].into(),
                    remaining: 0,
                };
                let saved = serde_json::to_vec(&state).unwrap();
                host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let outcomes: Vec<_> = result
                    .events
                    .into_iter()
                    .flat_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => rows,
                        _ => Vec::new(),
                    })
                    .map(|row| (row.actor, row.outcome))
                    .collect();
                assert_eq!(
                    outcomes,
                    [
                        (1, CoreChoiceOutcome::Stale),
                        (2, CoreChoiceOutcome::Accepted)
                    ]
                );
                let state = host.snapshot();
                let writing = state.writing.unwrap();
                let [page] = writing.pages.as_slice() else {
                    panic!("expected one written page")
                };
                assert_eq!((page.author, page.marks.as_deref()), (2, Some(&[7][..])));
                let first_inventory = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|container| container.place == Place::Person(1))
                    .unwrap();
                assert!(
                    first_inventory
                        .lots
                        .iter()
                        .any(|lot| lot.good == ink && lot.quantity == 1)
                );
                outcomes
            })
    };
    assert_eq!(run(1, 37), run(6, 119));
}
