use game_economy::core_interval::{CoreHost, CoreHostSnapshot};
use game_language::{Meaning, Word, syntax::Order};
use std::path::PathBuf;

fn language(state: &CoreHostSnapshot) -> &game_language::Language {
    state.social.as_ref().unwrap().language.as_ref().unwrap()
}

fn language_mut(state: &mut CoreHostSnapshot) -> &mut game_language::Language {
    state.social.as_mut().unwrap().language.as_mut().unwrap()
}

#[test]
fn people_can_coin_adopt_or_reinterpret_a_form_that_introduces_an_embedded_clause() {
    let run = |workers: usize, inference: u16, reverse: bool, demonstrates: bool| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
            let scenario = content.join("scenarios/economy-core-language-topics.toml");
            let mut opening = game_economy_cli::core_scenario(&scenario, &content).unwrap().snapshot();
            let good = |name| opening.core.physical.goods.iter().find(|row| row.name == name).unwrap().id;
            let (grain, paper) = (good("grain"), good("paper"));
            let language_config = language_mut(&mut opening);
            for mind in &mut language_config.minds {
                let syntax = mind.syntax.as_mut().unwrap();
                syntax.order = Some(Order::HolderFirst);
                mind.words = vec![
                    Word { meaning: Meaning::Object(grain), sounds: vec![0] },
                    Word { meaning: Meaning::Object(paper), sounds: vec![1] },
                    Word { meaning: Meaning::Person(1), sounds: vec![2] },
                ];
                mind.words.sort_unstable_by_key(|word| word.meaning);
            }
            let syntax = language_config.minds[0].syntax.as_mut().unwrap();
            syntax.demonstrate = demonstrates;
            syntax.report = Some(serde_json::from_value(serde_json::json!({"initiative": 1000})).unwrap());
            language_config.minds[1].syntax.as_mut().unwrap().report = Some(
                serde_json::from_value(serde_json::json!({"inference": inference, "reverse_on_adoption": reverse})).unwrap(),
            );
            let advance = |host: &mut CoreHost, duration| {
                let prefix = if workers > 1 { 311_013 } else { 0 };
                if prefix > 0 {
                    assert_eq!(host.advance_continuous(prefix, &[]).unwrap().failure, None);
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    *host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(host.advance_continuous(duration - prefix, &[]).unwrap().failure, None);
            };
            let mut host = CoreHost::resume(opening).unwrap();
            advance(&mut host, 1_800_001);
            let saved = host.snapshot();
            let spoken = language(&saved).minds[0].syntax.as_ref().unwrap().report.unwrap().frame.unwrap();
            assert!(language(&saved).minds[1].syntax.as_ref().unwrap().report.unwrap().frame.is_none());
            assert!(language(&saved).events[0].clause.as_ref().unwrap().report.is_some());
            let mut resumed: CoreHostSnapshot = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
            language_mut(&mut resumed).minds[0].topic_policy.as_mut().unwrap().preferences[0].meaning = Meaning::Object(paper);
            let mut host = CoreHost::resume(resumed).unwrap();
            advance(&mut host, 900_000);
            let learned = host.snapshot();
            let report = language(&learned).events[0].clause.as_ref().unwrap().report.as_ref().unwrap();
            let adoption = report.adopted;
            assert_eq!(adoption.is_some(), inference > 0 && demonstrates);
            if let Some(adoption) = adoption {
                assert_eq!(adoption.marker, spoken.marker);
                assert_eq!(adoption.placement != spoken.placement, reverse);
            }
            advance(&mut host, 900_000);
            let continued = host.snapshot();
            let phrase = language(&continued).events[0].clause.as_ref().unwrap().report.as_ref().unwrap();
            assert_eq!(phrase.interpreted.is_some(), adoption.is_some() && !reverse);
            if let Some(report) = phrase.interpreted {
                assert_eq!(report.speaker, 1);
                assert_eq!(report.holding.holder, 1);
                assert_eq!(report.holding.object, paper);
            }
            continued
        })
    };
    for (inference, reverse, demonstrates) in [(1000,false,true),(1000,true,true),(0,false,true),(1000,false,false)] {
        assert_eq!(run(1, inference, reverse, demonstrates), run(6, inference, reverse, demonstrates));
    }
}

#[test]
fn personal_grammar_emerges_from_distinct_physical_demonstrations() {
    fn run(workers: usize, inference: u16, reverse: bool, demonstrates: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let id = |name| {
                    state
                        .core
                        .physical
                        .goods
                        .iter()
                        .find(|good| good.name == name)
                        .unwrap()
                        .id
                };
                let (grain, paper) = (id("grain"), id("paper"));
                let talk = language_mut(&mut state);
                talk.minds[0].syntax.as_mut().unwrap().demonstrate = demonstrates;
                let listener = talk.minds[1].syntax.as_mut().unwrap();
                listener.inference = inference;
                listener.reverse_on_adoption = reverse;
                for mind in &mut talk.minds {
                    assert_eq!(mind.syntax.as_ref().unwrap().order, None);
                    mind.words = vec![
                        Word {
                            meaning: Meaning::Object(grain),
                            sounds: vec![0],
                        },
                        Word {
                            meaning: Meaning::Object(paper),
                            sounds: vec![1],
                        },
                        Word {
                            meaning: Meaning::Person(1),
                            sounds: vec![2],
                        },
                    ];
                    mind.words.sort_by_key(|word| word.meaning);
                }
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let first = host.snapshot();
                let talk = language(&first);
                let first_order = talk.minds[0].syntax.as_ref().unwrap().order.unwrap();
                assert_eq!(talk.minds[1].syntax.as_ref().unwrap().order, None);
                assert_eq!(
                    talk.events[0].clause.as_ref().unwrap().intended.object,
                    grain
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let repeat = host.snapshot();
                assert_eq!(
                    language(&repeat).minds[1].syntax.as_ref().unwrap().order,
                    None
                );

                // Change what the speaker wants to show. Both objects were in
                // their custody at the start, and the words were already known.
                let mut next: CoreHostSnapshot =
                    serde_json::from_slice(&serde_json::to_vec(&repeat).unwrap()).unwrap();
                language_mut(&mut next).minds[0]
                    .topic_policy
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .meaning = Meaning::Object(paper);
                let mut host = CoreHost::resume(next).unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let learned = host.snapshot();
                let talk = language(&learned);
                let clause = talk.events[0].clause.as_ref().unwrap();
                assert_eq!(clause.intended.object, paper);
                let expected =
                    (inference == 1000 && demonstrates).then_some(match (first_order, reverse) {
                        (Order::HolderFirst, true) => Order::ObjectFirst,
                        (Order::ObjectFirst, true) => Order::HolderFirst,
                        (order, false) => order,
                    });
                assert_eq!(clause.adopted_order, expected);
                assert_eq!(talk.minds[1].syntax.as_ref().unwrap().order, expected);
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let final_state = host.snapshot();
                let clause = language(&final_state).events[0].clause.as_ref().unwrap();
                assert_eq!(
                    clause.interpreted,
                    (expected == Some(first_order)).then_some(clause.intended)
                );
                serde_json::to_value(final_state).unwrap()
            })
    }
    for (inference, reverse, demonstrates) in [
        (0, false, true),
        (1000, false, false),
        (1000, false, true),
        (1000, true, true),
    ] {
        assert_eq!(
            run(1, inference, reverse, demonstrates),
            run(4, inference, reverse, demonstrates)
        );
    }
}

#[test]
fn speakers_coin_role_particles_and_listeners_choose_a_personal_mapping() {
    use game_language::syntax::roles::Role;
    let run = |workers, split, inference, reinterpret, demonstrates| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let good = |name| {
                    state
                        .core
                        .physical
                        .goods
                        .iter()
                        .find(|good| good.name == name)
                        .unwrap()
                        .id
                };
                let (grain, paper) = (good("grain"), good("paper"));
                let talk = language_mut(&mut state);
                talk.minds[0].syntax.as_mut().unwrap().demonstrate = demonstrates;
                let listener = talk.minds[1].syntax.as_mut().unwrap();
                listener.inference = 0;
                listener.role_marking = Some(
                    serde_json::from_value(serde_json::json!({
                        "inference": inference, "reinterpret": reinterpret,
                    }))
                    .unwrap(),
                );
                for mind in &mut talk.minds {
                    mind.words = vec![
                        Word {
                            meaning: Meaning::Object(grain),
                            sounds: vec![0],
                        },
                        Word {
                            meaning: Meaning::Object(paper),
                            sounds: vec![1],
                        },
                        Word {
                            meaning: Meaning::Person(1),
                            sounds: vec![2],
                        },
                    ];
                    mind.words.sort_unstable_by_key(|word| word.meaning);
                }
                let mut host = CoreHost::resume(state).unwrap();
                let advance = |host: &mut CoreHost, elapsed| {
                    if split {
                        let first = 417_183;
                        assert_eq!(host.advance_continuous(first, &[]).unwrap().failure, None);
                        assert_eq!(
                            host.advance_continuous(elapsed - first, &[])
                                .unwrap()
                                .failure,
                            None
                        );
                    } else {
                        assert_eq!(host.advance_continuous(elapsed, &[]).unwrap().failure, None);
                    }
                };
                advance(&mut host, 900_001);
                let first = host.snapshot();
                let clause = language(&first).events[0].clause.as_ref().unwrap();
                let marker = clause.role_marker.unwrap();
                assert_eq!(marker.intended_role, Role::Holder);
                assert_eq!(clause.parts[usize::from(marker.noun)], [2]);
                assert!(marker.adopted.is_none());
                advance(&mut host, 900_000);
                let mut repeated: CoreHostSnapshot =
                    serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap()).unwrap();
                assert!(
                    language(&repeated).events[0]
                        .clause
                        .as_ref()
                        .unwrap()
                        .role_marker
                        .unwrap()
                        .adopted
                        .is_none()
                );
                language_mut(&mut repeated).minds[0]
                    .topic_policy
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .meaning = Meaning::Object(paper);
                let mut host = CoreHost::resume(repeated).unwrap();
                advance(&mut host, 900_000);
                let learned = host.snapshot();
                let received = language(&learned).events[0]
                    .clause
                    .as_ref()
                    .unwrap()
                    .role_marker
                    .unwrap();
                let expected = (demonstrates && inference == 1000).then_some(if reinterpret {
                    Role::Object
                } else {
                    Role::Holder
                });
                assert_eq!(received.sound, marker.sound);
                assert_eq!(received.adopted.map(|marker| marker.role), expected);
                advance(&mut host, 900_000);
                let final_state = host.snapshot();
                let clause = language(&final_state).events[0].clause.as_ref().unwrap();
                assert_eq!(
                    clause.interpreted,
                    (expected == Some(Role::Holder)).then_some(clause.intended)
                );
                serde_json::to_value(language(&final_state)).unwrap()
            })
    };
    for (inference, reinterpret, demonstrates) in [
        (0, false, true),
        (1000, false, false),
        (1000, false, true),
        (1000, true, true),
    ] {
        assert_eq!(
            run(1, false, inference, reinterpret, demonstrates),
            run(6, true, inference, reinterpret, demonstrates),
        );
    }
}

#[test]
fn three_part_phrases_have_a_personally_learned_location_word_order() {
    use game_language::syntax::location::Placement;

    let simulate = |workers, split, inference, reverse, demonstrates| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let good = |name| {
                    state
                        .core
                        .physical
                        .goods
                        .iter()
                        .find(|good| good.name == name)
                        .unwrap()
                        .id
                };
                let (grain, paper) = (good("grain"), good("paper"));
                let talk = language_mut(&mut state);
                let speaker = talk.minds[0].syntax.as_mut().unwrap();
                speaker.demonstrate = demonstrates;
                speaker.order = Some(Order::HolderFirst);
                speaker.location = Some(
                    serde_json::from_value(serde_json::json!({
                        "initiative": 1000, "placement": "last"
                    }))
                    .unwrap(),
                );
                let listener = talk.minds[1].syntax.as_mut().unwrap();
                listener.order = Some(Order::HolderFirst);
                listener.location = Some(
                    serde_json::from_value(serde_json::json!({
                        "inference": inference, "reverse_on_adoption": reverse
                    }))
                    .unwrap(),
                );
                for mind in &mut talk.minds {
                    mind.words = vec![
                        Word {
                            meaning: Meaning::Object(grain),
                            sounds: vec![0],
                        },
                        Word {
                            meaning: Meaning::Object(paper),
                            sounds: vec![1],
                        },
                        Word {
                            meaning: Meaning::Person(1),
                            sounds: vec![2],
                        },
                        Word {
                            meaning: Meaning::Place(1),
                            sounds: vec![2, 1],
                        },
                    ];
                    mind.words.sort_unstable_by_key(|word| word.meaning);
                }

                let mut host = CoreHost::resume(state).unwrap();
                let advance = |host: &mut CoreHost, duration| {
                    if split {
                        assert_eq!(host.advance_continuous(311_013, &[]).unwrap().failure, None);
                        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                        *host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                        assert_eq!(
                            host.advance_continuous(duration - 311_013, &[])
                                .unwrap()
                                .failure,
                            None
                        );
                    } else {
                        assert_eq!(
                            host.advance_continuous(duration, &[]).unwrap().failure,
                            None
                        );
                    }
                };
                advance(&mut host, 900_001);
                let first = host.snapshot();
                let first_clause = language(&first).events[0].clause.as_ref().unwrap();
                let first_phrase = first_clause.location.as_ref().unwrap();
                assert_eq!(first_phrase.parts, [vec![2], vec![0], vec![2, 1]]);
                assert_eq!(first_phrase.place, 1);
                assert_eq!(first_phrase.interpreted, None);
                assert_eq!(first_phrase.adopted_placement, None);

                advance(&mut host, 900_000);
                let mut repeat = host.snapshot();
                assert!(
                    language(&repeat).minds[1]
                        .syntax
                        .as_ref()
                        .unwrap()
                        .location
                        .unwrap()
                        .placement
                        .is_none()
                );
                language_mut(&mut repeat).minds[0]
                    .topic_policy
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .meaning = Meaning::Object(paper);
                let mut host = CoreHost::resume(repeat).unwrap();
                advance(&mut host, 900_000);
                let next = host.snapshot();
                let expected = (inference != 0 && demonstrates).then_some(if reverse {
                    Placement::First
                } else {
                    Placement::Last
                });
                assert_eq!(
                    language(&next).events[0]
                        .clause
                        .as_ref()
                        .unwrap()
                        .location
                        .as_ref()
                        .unwrap()
                        .adopted_placement,
                    expected
                );
                advance(&mut host, 900_000);
                let final_state = host.snapshot();
                let clause = language(&final_state).events[0].clause.as_ref().unwrap();
                let phrase = clause.location.as_ref().unwrap();
                assert_eq!(phrase.parts, [vec![2], vec![1], vec![2, 1]]);
                assert_eq!(
                    phrase.interpreted,
                    (expected == Some(Placement::Last)).then_some(
                        game_language::syntax::location::Scene {
                            holding: clause.intended,
                            place: 1
                        }
                    )
                );
                phrase.clone()
            })
    };
    for (inference, reverse, demonstrates) in [
        (1000, false, true),
        (1000, true, true),
        (0, false, true),
        (1000, false, false),
    ] {
        assert_eq!(
            simulate(1, false, inference, reverse, demonstrates),
            simulate(6, true, inference, reverse, demonstrates),
        );
    }
}
