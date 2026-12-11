use game_language::{
    GroundedMeeting, Language, Meaning, Meeting, Mind, Namesake, NamingPolicy, Rules, TopicPolicy,
    TopicPreference, Word,
};
use std::collections::HashSet;

#[test]
fn ungrounded_claims_preserve_private_interpretation_without_teaching() {
    use game_language::UngroundedUtterance;
    fn run(workers: usize, listener: &str) -> Language {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = language();
                state
                    .configure_topics(&[
                        (
                            1,
                            TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![TopicPreference {
                                    meaning: Meaning::Object(1),
                                    enabled: true,
                                    value: 10,
                                }],
                            },
                        ),
                        (
                            2,
                            TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![],
                            },
                        ),
                    ])
                    .unwrap();
                state.minds[0].initiative = 1000;
                state.minds[0].words.push(Word {
                    meaning: Meaning::Object(1),
                    sounds: vec![0, 1],
                });
                state.minds[1].adoption = 1000;
                if listener == "different" || listener == "ambiguous" {
                    state.minds[1].words.push(Word {
                        meaning: Meaning::Object(2),
                        sounds: vec![0, 1],
                    });
                }
                if listener == "ambiguous" {
                    state.minds[1].words.push(Word {
                        meaning: Meaning::Object(3),
                        sounds: vec![0, 1],
                    });
                }
                let opening = state.minds[1].words.clone();
                let next = state
                    .prepare_ungrounded(
                        &[UngroundedUtterance {
                            speaker: 1,
                            listener: 2,
                            meaning: Meaning::Object(1),
                        }],
                        7,
                        1,
                    )
                    .unwrap();
                assert_eq!(next.minds[1].words, opening);
                assert_eq!(next.events.len(), 1);
                assert!(!next.events[0].learned);
                assert_eq!(
                    next.events[0].interpreted,
                    if listener == "different" {
                        Some(Meaning::Object(2))
                    } else {
                        None
                    }
                );
                assert_eq!(state.minds[1].words, opening);
                assert!(next.validate(&HashSet::from([1, 2]), 1).is_ok());
                next
            })
    }
    for listener in ["unknown", "different", "ambiguous"] {
        assert_eq!(run(1, listener), run(4, listener));
    }
}

#[test]
fn ungrounded_speakers_can_coin_or_refuse_without_teaching_listeners() {
    use game_language::UngroundedUtterance;
    let mut state = language();
    state
        .configure_topics(&[
            (
                1,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: Meaning::Object(1),
                        enabled: true,
                        value: 10,
                    }],
                },
            ),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    state.minds[0].initiative = 1000;
    state.minds[1].adoption = 1000;
    let utterance = UngroundedUtterance {
        speaker: 1,
        listener: 2,
        meaning: Meaning::Object(1),
    };
    let next = state.prepare_ungrounded(&[utterance], 7, 1).unwrap();
    assert_eq!(next.minds[0].words.len(), 1);
    assert!(next.minds[1].words.is_empty());
    assert_eq!(next.events[0].interpreted, None);
    state.minds[0].speak = false;
    assert!(
        state
            .prepare_ungrounded(&[utterance], 7, 1)
            .unwrap()
            .events
            .is_empty()
    );
}

#[test]
fn personal_claims_compete_with_grounded_topics_and_decode_subjectively() {
    let intended = Meaning::MechanicalResult {
        apparatus: 1,
        outcome: 0,
    };
    let mistaken = Meaning::MechanicalResult {
        apparatus: 2,
        outcome: 1,
    };
    let mut state = language();
    state
        .configure_topics(&[
            (
                1,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![
                        TopicPreference {
                            meaning: Meaning::Place(7),
                            enabled: true,
                            value: 1,
                        },
                        TopicPreference {
                            meaning: intended,
                            enabled: true,
                            value: 10,
                        },
                    ],
                },
            ),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    state.minds[0].initiative = 1000;
    state.minds[0].words.push(Word {
        meaning: intended,
        sounds: vec![0, 1],
    });
    state.minds[1].words.push(Word {
        meaning: mistaken,
        sounds: vec![0, 1],
    });
    state.minds[1].adoption = 1000;
    let meeting = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7)],
        b_topics: vec![Meaning::Place(7)],
    };
    let result = state
        .prepare_mixed_with_affinity(
            std::slice::from_ref(&meeting),
            Some(&[(Some(intended), None)]),
            7,
            1,
            &|_, _| 0,
        )
        .unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(result.events[0].meaning, intended);
    assert_eq!(result.events[0].interpreted, Some(mistaken));
    assert!(!result.events[0].learned);
    assert_eq!(result.minds[1].words, state.minds[1].words);
    let ordinary = state
        .prepare_mixed_with_affinity(&[meeting], Some(&[(None, None)]), 7, 1, &|_, _| 0)
        .unwrap();
    assert_eq!(ordinary.events[0].meaning, Meaning::Place(7));
    assert!(ordinary.events[0].learned);
}

#[test]
fn mixed_batch_grounds_only_the_observable_meetings() {
    let claim = Meaning::MechanicalResult {
        apparatus: 1,
        outcome: 0,
    };
    let mut state = language();
    let preference = |meaning| TopicPolicy {
        idle: 0,
        act_on_tie: false,
        preferences: vec![TopicPreference {
            meaning,
            enabled: true,
            value: 10,
        }],
    };
    state
        .configure_topics(&[
            (1, preference(claim)),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
            (3, preference(Meaning::Place(7))),
            (
                4,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    state.minds[0].initiative = 1000;
    state.minds[2].initiative = 1000;
    state.minds[1].adoption = 1000;
    state.minds[3].adoption = 1000;
    let meetings = vec![
        GroundedMeeting {
            a: 1,
            b: 2,
            a_topics: vec![Meaning::Place(7)],
            b_topics: vec![Meaning::Place(7)],
        },
        GroundedMeeting {
            a: 3,
            b: 4,
            a_topics: vec![Meaning::Place(7)],
            b_topics: vec![Meaning::Place(7)],
        },
    ];
    let next = state
        .prepare_mixed_with_affinity(
            &meetings,
            Some(&[(Some(claim), None), (None, None)]),
            7,
            1,
            &|_, _| 0,
        )
        .unwrap();
    assert_eq!(next.events.len(), 2);
    assert!(
        !next
            .events
            .iter()
            .find(|event| event.speaker == 1)
            .unwrap()
            .learned
    );
    assert!(
        next.events
            .iter()
            .find(|event| event.speaker == 3)
            .unwrap()
            .learned
    );
    assert!(next.minds[1].words.is_empty());
    assert_eq!(next.minds[3].words.len(), 1);
}

#[test]
fn specific_topic_refusal_overrides_general_mechanical_interest() {
    let meaning = Meaning::MechanicalResult {
        apparatus: 1,
        outcome: 0,
    };
    let mut state = language();
    state
        .configure_topics(&[
            (
                1,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning,
                        enabled: false,
                        value: 100,
                    }],
                },
            ),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    state.minds[0].initiative = 1000;
    state.minds[0].mechanical_interest = Some(100);
    let meeting = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), meaning],
        b_topics: vec![Meaning::Place(7)],
    };
    let next = state
        .prepare_mixed_with_affinity(&[meeting], Some(&[(Some(meaning), None)]), 7, 1, &|_, _| 0)
        .unwrap();
    assert!(next.events.is_empty());
}

fn language() -> Language {
    Language {
        writing: None,
        rules: Rules {
            sounds: vec!["a".into(), "k".into(), "m".into()],
            word_length: 3,
            capacity: 4,
            topic_defaults: None,
            birth_learning: None,
        },
        minds: vec![],
        events: vec![],
    }
}

#[test]
fn people_choose_private_word_forms_in_atomic_independent_batches() {
    fn run(workers: usize) -> Language {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = language();
                state
                    .configure_topics(&[
                        (
                            1,
                            TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![],
                            },
                        ),
                        (
                            2,
                            TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![],
                            },
                        ),
                    ])
                    .unwrap();
                let choices = [
                    (
                        1,
                        Word {
                            meaning: Meaning::Place(1),
                            sounds: vec![0, 1],
                        },
                    ),
                    (
                        2,
                        Word {
                            meaning: Meaning::Place(1),
                            sounds: vec![2],
                        },
                    ),
                ];
                state.assign_words(&choices).unwrap();
                assert_eq!(state.minds[0].words[0].sounds, vec![0, 1]);
                assert_eq!(state.minds[1].words[0].sounds, vec![2]);
                let before = state.clone();
                assert!(
                    state
                        .assign_words(&[
                            (
                                1,
                                Word {
                                    meaning: Meaning::Object(1),
                                    sounds: vec![0]
                                }
                            ),
                            (
                                2,
                                Word {
                                    meaning: Meaning::Place(1),
                                    sounds: vec![9]
                                }
                            )
                        ])
                        .is_err()
                );
                assert_eq!(state, before);
                state
                    .assign_words(&[(
                        1,
                        Word {
                            meaning: Meaning::Place(1),
                            sounds: vec![2, 2],
                        },
                    )])
                    .unwrap();
                assert_eq!(state.minds[1], before.minds[1]);
                state
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn namesake_choice_uses_the_speakers_subjective_affinity_and_confusion() {
    let mut state = language();
    state
        .configure_topics(&[
            (
                1,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: Meaning::Person(2),
                        enabled: true,
                        value: 10,
                    }],
                },
            ),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    state.minds[0].initiative = 1000;
    state.minds[0].words.push(Word {
        meaning: Meaning::Person(3),
        sounds: vec![2, 2],
    });
    state.minds[0].naming = Some(NamingPolicy {
        idle: 0,
        act_on_tie: false,
        novel_value: Some(5),
        confusion_weight: 10,
        near_confusion_weight: 0,
        namesakes: vec![Namesake {
            person: 3,
            value: 0,
            affinity_weight: 1000,
        }],
    });
    let meeting = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), Meaning::Person(2)],
        b_topics: vec![Meaning::Place(7)],
    };
    let liked = state
        .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|a, b| {
            if (a, b) == (1, 3) { 100 } else { 0 }
        })
        .unwrap();
    assert_eq!(liked.events[0].sounds, vec![2, 2]);
    let disliked = state
        .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| -100)
        .unwrap();
    assert_eq!(disliked.events[0].sounds.len(), 3);
    let mut refuses = state.clone();
    refuses.minds[0].naming.as_mut().unwrap().novel_value = None;
    assert!(
        refuses
            .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| -100)
            .unwrap()
            .events
            .is_empty()
    );
    let mut forgotten = state.clone();
    forgotten.minds[0].words.clear();
    forgotten.minds[0].naming.as_mut().unwrap().novel_value = None;
    assert!(
        forgotten
            .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| 100)
            .unwrap()
            .events
            .is_empty()
    );
    let mut unable = state.clone();
    unable.minds[0].phonemes = vec![0, 1];
    unable.minds[0].naming.as_mut().unwrap().novel_value = None;
    assert!(
        unable
            .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| 100)
            .unwrap()
            .events
            .is_empty()
    );
    let policy = refuses.minds[0].naming.as_mut().unwrap();
    policy.confusion_weight = -200;
    assert_eq!(
        refuses
            .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| -100)
            .unwrap()
            .events[0]
            .sounds,
        vec![2, 2]
    );
    assert!(liked.validate(&HashSet::from([1, 2, 3]), 1).is_ok());
    assert!(liked.validate(&HashSet::from([1, 2]), 1).is_err());
    let mut similar = state;
    similar.minds[0].words.extend([
        Word {
            meaning: Meaning::Person(4),
            sounds: vec![2, 0],
        },
        Word {
            meaning: Meaning::Person(5),
            sounds: vec![2],
        },
    ]);
    let naming = similar.minds[0].naming.as_mut().unwrap();
    naming.novel_value = None;
    naming.near_confusion_weight = 4;
    naming.namesakes[0].value = 15;
    assert!(
        similar
            .prepare_grounded_with_affinity(std::slice::from_ref(&meeting), 7, 1, &|_, _| 0)
            .unwrap()
            .events
            .is_empty()
    );
    let attached = similar
        .prepare_grounded_with_affinity(&[meeting], 7, 1, &|a, b| {
            if (a, b) == (1, 3) { 5 } else { 0 }
        })
        .unwrap();
    assert_eq!(attached.events[0].sounds, [2, 2]);
    assert_eq!(
        serde_json::from_str::<Language>(&serde_json::to_string(&liked).unwrap()).unwrap(),
        liked
    );
}

#[test]
fn people_can_choose_and_share_personal_sound_forms_for_a_person() {
    let mut state = language();
    state
        .configure_topics(&[
            (
                1,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: Meaning::Person(2),
                        enabled: true,
                        value: 10,
                    }],
                },
            ),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![],
                },
            ),
        ])
        .unwrap();
    for mind in &mut state.minds {
        mind.initiative = 1000;
        mind.adoption = 1000;
    }
    let meeting = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), Meaning::Person(2)],
        b_topics: vec![Meaning::Place(7)],
    };
    let spoken = state
        .prepare_grounded(std::slice::from_ref(&meeting), 7, 1)
        .unwrap();
    assert_eq!(
        (spoken.events[0].speaker, spoken.events[0].meaning),
        (1, Meaning::Person(2))
    );
    assert!(spoken.events[0].learned);
    assert_eq!(spoken.minds[0].words[0].meaning, Meaning::Person(2));
    assert_eq!(spoken.minds[1].words[0].meaning, Meaning::Person(2));
    let mut refuses = state.clone();
    refuses.minds[1].learn = false;
    assert!(!refuses.prepare_grounded(&[meeting], 7, 1).unwrap().events[0].learned);
    assert!(spoken.validate(&HashSet::from([1, 2]), 1).is_ok());
    assert!(spoken.validate(&HashSet::from([1]), 1).is_err());
    assert_eq!(
        serde_json::from_str::<Language>(&serde_json::to_string(&spoken).unwrap()).unwrap(),
        spoken
    );
}

#[test]
fn grounded_topic_choices_preserve_the_actual_speakers_preferences() {
    let mut state = language();
    let policy = |meaning| TopicPolicy {
        idle: 0,
        act_on_tie: false,
        preferences: vec![TopicPreference {
            meaning,
            enabled: true,
            value: 10,
        }],
    };
    state
        .configure_topics(&[
            (1, policy(Meaning::Object(10))),
            (2, policy(Meaning::Object(20))),
        ])
        .unwrap();
    for mind in &mut state.minds {
        mind.initiative = 1000;
        mind.adoption = 0;
    }
    let meeting = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), Meaning::Object(10)],
        b_topics: vec![Meaning::Place(7), Meaning::Object(20)],
    };
    for seed in 0..20 {
        let next = state
            .prepare_grounded(std::slice::from_ref(&meeting), seed, 1)
            .unwrap();
        let event = &next.events[0];
        assert_eq!(
            event.meaning,
            if event.speaker == 1 {
                Meaning::Object(10)
            } else {
                Meaning::Object(20)
            }
        );
        assert!(!event.learned);
        assert_eq!(
            next.minds
                .iter()
                .find(|mind| mind.person == event.listener)
                .unwrap()
                .words
                .len(),
            0
        );
    }
    let saved = serde_json::to_string(&state).unwrap();
    assert_eq!(serde_json::from_str::<Language>(&saved).unwrap(), state);
}

#[test]
fn grounded_silence_missing_objects_and_legacy_behavior_are_personal() {
    let initial = language();
    let original = Meeting {
        a: 1,
        b: 2,
        meaning: Meaning::Place(7),
    };
    let grounded = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), Meaning::Object(10)],
        b_topics: vec![Meaning::Place(7)],
    };
    for seed in 0..30 {
        assert_eq!(
            initial.prepare(&[original], seed, 1).unwrap(),
            initial
                .prepare_grounded(std::slice::from_ref(&grounded), seed, 1)
                .unwrap()
        );
    }
    let mut state = initial;
    let silent = TopicPolicy {
        idle: 0,
        act_on_tie: false,
        preferences: vec![],
    };
    state
        .configure_topics(&[
            (1, silent.clone()),
            (
                2,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: Meaning::Object(10),
                        enabled: true,
                        value: 10,
                    }],
                },
            ),
        ])
        .unwrap();
    for mind in &mut state.minds {
        mind.initiative = 1000;
    }
    assert!(state.prepare(&[original], 1, 1).unwrap().events.is_empty());
    assert!(
        state
            .prepare_grounded(std::slice::from_ref(&grounded), 1, 1)
            .unwrap()
            .events
            .is_empty()
    );
    let before = state.clone();
    assert!(
        state
            .configure_topics(&[(1, silent.clone()), (1, silent)])
            .is_err()
    );
    assert_eq!(state, before);
    let invalid = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![Meaning::Place(7), Meaning::Object(10), Meaning::Object(10)],
        b_topics: vec![Meaning::Place(7)],
    };
    assert!(state.prepare_grounded(&[invalid], 1, 1).is_err());
}

#[test]
fn grounded_topics_respect_coining_and_are_worker_invariant() {
    let mut state = language();
    let entries: Vec<_> = (1..=2_000)
        .map(|person| {
            (
                person,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: Meaning::Object(10),
                        enabled: true,
                        value: 5,
                    }],
                },
            )
        })
        .collect();
    state.configure_topics(&entries).unwrap();
    for mind in &mut state.minds {
        mind.initiative = 1000;
        mind.adoption = 1000;
    }
    let meetings: Vec<_> = (0..1_000)
        .map(|index| GroundedMeeting {
            a: index * 2 + 1,
            b: index * 2 + 2,
            a_topics: vec![Meaning::Place(7), Meaning::Object(10)],
            b_topics: vec![Meaning::Place(7), Meaning::Object(10)],
        })
        .collect();
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| state.prepare_grounded(&meetings, 7, 1).unwrap())
    };
    let one = run(1);
    assert_eq!(one, run(4));
    assert_eq!(one.events.len(), 1_000);
    let mut unwilling_to_coin = state;
    for mind in &mut unwilling_to_coin.minds {
        mind.coin = false;
    }
    assert!(
        unwilling_to_coin
            .prepare_grounded(&meetings, 7, 1)
            .unwrap()
            .events
            .is_empty()
    );
}

#[test]
#[ignore = "personal topic scaling benchmark"]
fn parallel_personally_chosen_topics_benchmark() {
    let person_topics = std::env::var_os("LEGACY_LANGUAGE_PERSON_TOPICS").is_some();
    let people: u64 = std::env::var("LEGACY_LANGUAGE_PEOPLE")
        .ok()
        .map(|value| value.parse().expect("invalid population"))
        .unwrap_or(50_000);
    assert!(people > 0 && people.is_multiple_of(2));
    let mut state = language();
    let policies: Vec<_> = (1..=people)
        .map(|person| {
            (
                person,
                TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![TopicPreference {
                        meaning: if person_topics {
                            Meaning::Person(person)
                        } else {
                            Meaning::Object(10)
                        },
                        enabled: true,
                        value: 10,
                    }],
                },
            )
        })
        .collect();
    state.configure_topics(&policies).unwrap();
    for mind in &mut state.minds {
        mind.initiative = 1000;
        mind.adoption = 1000;
    }
    let meetings: Vec<_> = (0..people / 2)
        .map(|index| GroundedMeeting {
            a: index * 2 + 1,
            b: index * 2 + 2,
            a_topics: vec![
                Meaning::Place(1),
                if person_topics {
                    Meaning::Person(index * 2 + 1)
                } else {
                    Meaning::Object(10)
                },
            ],
            b_topics: vec![
                Meaning::Place(1),
                if person_topics {
                    Meaning::Person(index * 2 + 2)
                } else {
                    Meaning::Object(10)
                },
            ],
        })
        .collect();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let next = pool.install(|| state.prepare_grounded(&meetings, 7, 1).unwrap());
            times.push(start.elapsed());
            assert_eq!(next.events.len() as u64, people / 2);
            if let Some(expected) = &reference {
                assert_eq!(&next, expected);
            } else {
                reference = Some(next);
            }
        }
        times.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {people} people",
            times[1]
        );
    }
}

#[test]
fn a_physical_meeting_coins_and_grounds_a_personal_place_word() {
    let initial = language();
    let next = (0..100)
        .map(|seed| {
            initial
                .prepare(
                    &[Meeting {
                        a: 1,
                        b: 2,
                        meaning: Meaning::Place(7),
                    }],
                    seed,
                    1,
                )
                .unwrap()
        })
        .find(|next| next.events.first().is_some_and(|event| event.learned))
        .unwrap();
    assert!(initial.minds.is_empty());
    assert_eq!(next.events.len(), 1);
    assert_eq!(next.events[0].interpreted, None);
    assert!(next.events[0].learned);
    assert_eq!(next.minds[0].words, next.minds[1].words);
    assert_eq!(next.minds[0].words[0].meaning, Meaning::Place(7));
    next.validate(&HashSet::from([1, 2]), 1).unwrap();
    let saved = serde_json::to_string(&next).unwrap();
    let restored: Language = serde_json::from_str(&saved).unwrap();
    assert_eq!(next, restored);
}

#[test]
fn a_listener_can_have_a_different_interpretation_and_decline_learning() {
    let mut state = language();
    state.minds = vec![
        Mind {
            person: 1,
            speak: true,
            hear: true,
            learn: false,
            coin: false,
            initiative: 1000,
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
            adoption: 0,
            modify: false,
            phonemes: vec![],
            words: vec![Word {
                meaning: Meaning::Place(8),
                sounds: vec![0],
            }],
        },
        Mind {
            person: 2,
            speak: true,
            hear: true,
            learn: false,
            coin: false,
            initiative: 1000,
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
            adoption: 0,
            modify: false,
            phonemes: vec![],
            words: vec![Word {
                meaning: Meaning::Place(7),
                sounds: vec![0],
            }],
        },
    ];
    let next = (0..100)
        .map(|seed| {
            state
                .prepare(
                    &[Meeting {
                        a: 1,
                        b: 2,
                        meaning: Meaning::Place(7),
                    }],
                    seed,
                    1,
                )
                .unwrap()
        })
        .find(|next| !next.events.is_empty())
        .unwrap();
    let event = &next.events[0];
    assert_eq!(event.speaker, 2);
    assert_eq!(event.interpreted, Some(Meaning::Place(8)));
    assert!(!event.learned);
    assert_eq!(next.minds, state.minds);
}

#[test]
fn people_can_decline_to_speak_or_choose_to_change_a_form() {
    let mut state = language();
    state.minds = (1..=2)
        .map(|person| Mind {
            person,
            speak: true,
            hear: true,
            learn: true,
            coin: true,
            initiative: 0,
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
            adoption: 1000,
            modify: true,
            phonemes: vec![0, 1],
            words: vec![],
        })
        .collect();
    let meeting = [Meeting {
        a: 1,
        b: 2,
        meaning: Meaning::Place(4),
    }];
    assert!(state.prepare(&meeting, 1, 1).unwrap().events.is_empty());
    for mind in &mut state.minds {
        mind.initiative = 1000;
    }
    let next = state.prepare(&meeting, 1, 1).unwrap();
    let event = &next.events[0];
    assert!(event.learned);
    let speaker = next
        .minds
        .iter()
        .find(|mind| mind.person == event.speaker)
        .unwrap();
    let listener = next
        .minds
        .iter()
        .find(|mind| mind.person == event.listener)
        .unwrap();
    assert_eq!(speaker.words[0].sounds, event.sounds);
    assert_ne!(speaker.words[0].sounds, listener.words[0].sounds);
    assert!(listener.words[0].sounds.iter().all(|sound| *sound < 2));
}

#[test]
fn grounded_meanings_are_not_limited_to_places() {
    let state = language();
    let meeting = [Meeting {
        a: 1,
        b: 2,
        meaning: Meaning::Object(42),
    }];
    let next = (0..100)
        .map(|seed| state.prepare(&meeting, seed, 1).unwrap())
        .find(|next| next.events.first().is_some_and(|event| event.learned))
        .unwrap();
    assert_eq!(next.minds[0].words[0].meaning, Meaning::Object(42));
    assert_eq!(next.minds[1].words[0].meaning, Meaning::Object(42));
}

#[test]
fn observer_transcription_preserves_phoneme_boundaries() {
    let state = language();
    assert_eq!(state.rules.render(&[1, 0, 2]).unwrap(), "k·a·m");
    assert!(state.rules.render(&[]).is_err());
    assert!(state.rules.render(&[255]).is_err());
}

#[test]
fn sparse_person_ids_do_not_require_a_dense_allocation() {
    let state = language();
    let meeting = [Meeting {
        a: 1,
        b: u64::MAX,
        meaning: Meaning::Place(9),
    }];
    let next = (0..100)
        .map(|seed| state.prepare(&meeting, seed, 1).unwrap())
        .find(|next| next.events.first().is_some_and(|event| event.learned))
        .unwrap();
    assert_eq!(next.minds.len(), 2);
    next.validate(&HashSet::from([1, u64::MAX]), 1).unwrap();
}

#[test]
fn a_person_can_speak_even_when_the_other_person_cannot_hear() {
    let mut state = language();
    state.minds = (1..=2)
        .map(|person| Mind {
            person,
            speak: true,
            hear: false,
            learn: true,
            coin: true,
            initiative: 1000,
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
            adoption: 1000,
            modify: false,
            phonemes: vec![],
            words: vec![],
        })
        .collect();
    let next = state
        .prepare(
            &[Meeting {
                a: 1,
                b: 2,
                meaning: Meaning::Need(1),
            }],
            1,
            1,
        )
        .unwrap();
    assert_eq!(next.events.len(), 1);
    assert!(!next.events[0].heard);
    assert!(!next.events[0].learned);
    assert_eq!(
        next.minds
            .iter()
            .filter(|mind| !mind.words.is_empty())
            .count(),
        1
    );
}

#[test]
fn a_chosen_form_can_spread_through_separate_grounded_encounters() {
    let mut state = language();
    state.minds = (1..=3)
        .map(|person| Mind {
            person,
            speak: person == 1,
            hear: true,
            learn: true,
            coin: true,
            initiative: 1000,
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
            adoption: 1000,
            modify: false,
            phonemes: vec![],
            words: vec![],
        })
        .collect();
    let first = state
        .prepare(
            &[Meeting {
                a: 1,
                b: 2,
                meaning: Meaning::Place(12),
            }],
            3,
            1,
        )
        .unwrap();
    assert_eq!(first.minds[0].words, first.minds[1].words);
    let mut next = first;
    next.minds[1].speak = true;
    let second = next
        .prepare(
            &[Meeting {
                a: 2,
                b: 3,
                meaning: Meaning::Place(12),
            }],
            3,
            2,
        )
        .unwrap();
    assert_eq!(second.minds[1].words, second.minds[2].words);
    assert!(second.events[0].learned);
}

#[test]
fn disjoint_conversations_are_deterministic_across_worker_counts() {
    let meetings: Vec<_> = (0..10_000)
        .map(|n| Meeting {
            a: 2 * n + 1,
            b: 2 * n + 2,
            meaning: Meaning::Place(n % 4 + 1),
        })
        .collect();
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| language().prepare(&meetings, 27, 1).unwrap())
    };
    assert_eq!(run(1), run(4));
    assert!(
        language()
            .prepare(
                &[
                    Meeting {
                        a: 1,
                        b: 2,
                        meaning: Meaning::Place(1)
                    },
                    Meeting {
                        a: 2,
                        b: 3,
                        meaning: Meaning::Place(1)
                    }
                ],
                1,
                1
            )
            .is_err()
    );
}

#[test]
#[ignore = "performance measurement"]
fn parallel_grounded_conversation_benchmark() {
    let meetings: Vec<_> = (0..100_000)
        .map(|n| Meeting {
            a: 2 * n + 1,
            b: 2 * n + 2,
            meaning: Meaning::Place(n % 64 + 1),
        })
        .collect();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let result = pool.install(|| language().prepare(&meetings, 27, 1).unwrap());
            times.push(start.elapsed());
            if let Some(expected) = &reference {
                assert_eq!(&result, expected);
            } else {
                reference = Some(result);
            }
        }
        times.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {} encounters",
            times[1],
            meetings.len()
        );
    }
}

#[test]
#[ignore = "ungrounded utterance scaling benchmark"]
fn parallel_ungrounded_utterance_benchmark() {
    use game_language::UngroundedUtterance;
    let utterances: Vec<_> = (0..100_000)
        .map(|n| UngroundedUtterance {
            speaker: 2 * n + 1,
            listener: 2 * n + 2,
            meaning: Meaning::Object((n % 64 + 1) as u32),
        })
        .collect();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let result =
                pool.install(|| language().prepare_ungrounded(&utterances, 27, 1).unwrap());
            times.push(start.elapsed());
            assert!(result.events.iter().all(|event| !event.learned));
            if let Some(expected) = &reference {
                assert_eq!(&result, expected);
            } else {
                reference = Some(result);
            }
        }
        times.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {} ungrounded utterances",
            times[1],
            utterances.len()
        );
    }
}

#[test]
fn unconfigured_people_can_learn_and_respeak_grounded_objects() {
    fn run(workers: usize, reload: bool) -> Language {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut owner = language();
                owner.rules.topic_defaults = Some(game_language::TopicDefaults {
                    object: Some(10),
                    ..Default::default()
                });
                let object = Meaning::Object(7);
                let place = Meaning::Place(1);
                let first = GroundedMeeting {
                    a: 1,
                    b: 2,
                    a_topics: vec![place, object],
                    b_topics: vec![place],
                };
                let mut heard = None;
                for tick in 1..50 {
                    owner = owner.prepare_grounded(std::slice::from_ref(&first), 13, tick).unwrap();
                    if let Some(event) = owner.events.iter().find(|event| event.learned) {
                        assert_eq!((event.speaker, event.listener, event.meaning), (1, 2, object));
                        heard = Some(event.sounds.clone());
                        break;
                    }
                }
                let heard = heard.expect("person 2 should learn in an actual encounter");
                if reload {
                    owner = serde_json::from_slice(&serde_json::to_vec(&owner).unwrap()).unwrap();
                }
                owner.configure_topics(&[(3, TopicPolicy {
                    idle: 0,
                    act_on_tie: false,
                    preferences: Vec::new(),
                })]).unwrap();
                let later = GroundedMeeting {
                    a: 2,
                    b: 3,
                    a_topics: vec![place, object],
                    b_topics: vec![place, object],
                };
                for tick in 50..100 {
                    owner = owner.prepare_grounded(std::slice::from_ref(&later), 13, tick).unwrap();
                    if let Some(event) = owner.events.first() {
                        assert_eq!((event.speaker, event.listener, event.meaning), (2, 3, object));
                        assert_eq!(event.sounds, heard);
                        return owner;
                    }
                }
                panic!("person 2 did not reuse the remembered word");
            })
    }
    assert_eq!(run(1, false), run(4, true));
}

#[test]
fn speaking_an_inferred_need_does_not_give_the_partner_the_same_inference() {
    let mut owner = language();
    owner.rules.topic_defaults = Some(game_language::TopicDefaults {
        need: Some(10),
        ..Default::default()
    });
    let need = Meaning::Need(5);
    let place = Meaning::Place(1);
    let contact = GroundedMeeting {
        a: 1,
        b: 2,
        a_topics: vec![place, need],
        b_topics: vec![place],
    };
    for tick in 1..50 {
        owner = owner.prepare_grounded(std::slice::from_ref(&contact), 19, tick).unwrap();
        if let Some(event) = owner.events.first() {
            assert_eq!((event.speaker, event.listener, event.meaning), (1, 2, need));
            assert!(!event.learned);
            assert!(owner.minds[1].words.is_empty());
            return;
        }
    }
    panic!("person 1 did not speak about their own inference");
}

#[test]
#[ignore = "parallel scaling fixture for defaults and grounded encounters"]
fn measure_independent_personal_topic_choices() {
    use std::{hint::black_box, time::Instant};
    let mut owner = language();
    owner.rules.topic_defaults = Some(game_language::TopicDefaults {
        idle: 0,
        place: Some(2),
        person: Some(3),
        object: Some(6),
        variation: 4,
        ..Default::default()
    });
    let contacts: Vec<_> = (0..16_384u64)
        .map(|i| {
            let a = i * 2 + 1;
            let b = a + 1;
            let place = Meaning::Place(i % 32 + 1);
            GroundedMeeting {
                a,
                b,
                a_topics: vec![place, Meaning::Object(7), Meaning::Person(b)],
                b_topics: vec![place, Meaning::Object(8), Meaning::Person(a)],
            }
        })
        .collect();
    let mut expected = None;
    for workers in [1, 2, 4, 6, 6, 4, 2, 1] {
        let (result, samples) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut samples = Vec::new();
                let mut last = None;
                for _ in 0..5 {
                    let start = Instant::now();
                    let staged = owner.prepare_grounded(black_box(&contacts), 17, 60_000).unwrap();
                    samples.push(start.elapsed());
                    last = Some(staged);
                }
                (last.unwrap(), samples)
            });
        if let Some(prior) = &expected {
            assert_eq!(prior, &result);
        } else {
            expected = Some(result);
        }
        let mut ranked = samples;
        ranked.sort_unstable();
        eprintln!("workers={workers} encounters={} median_ms={:.4}",
            contacts.len(), ranked[ranked.len() / 2].as_secs_f64() * 1000.0);
    }
}
