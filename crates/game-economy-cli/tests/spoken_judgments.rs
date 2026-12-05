use game_economy::core_interval::CoreHost;
use game_language::Meaning;
use std::path::Path;

#[derive(Clone, Copy)]
enum Choice {
    Approve,
    Misrepresent,
    Misunderstand,
    UnknownForm,
    Distrust,
    ReactContrarily,
    StayQuiet,
}

#[test]
fn private_judgments_depend_on_spoken_forms_and_listener_choices() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-spoken-judgments.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let run = |workers, advances: &[u64], choice| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut opening = opening.clone();
                let opinions = opening.opinions.as_mut().unwrap();
                match choice {
                    Choice::Approve => (),
                    Choice::Misrepresent => {
                        opinions.sensitivities_mut()[0]
                            .assessment_speech
                            .as_mut()
                            .unwrap()
                            .misrepresent = true;
                    }
                    Choice::Misunderstand => {
                        let language = opening.social.as_mut().unwrap().language.as_mut().unwrap();
                        language.minds[1].words[1].sounds = vec![2];
                        language.minds[1].words[2].sounds = vec![1];
                    }
                    Choice::UnknownForm => {
                        let language = opening.social.as_mut().unwrap().language.as_mut().unwrap();
                        let speaker = &mut language.minds[0];
                        speaker.words.pop();
                        speaker.phonemes = vec![2];
                    }
                    Choice::Distrust => opinions.records[1].trust = 0,
                    Choice::ReactContrarily => {
                        opinions.sensitivities_mut()[1].assessment_affinity = Some(-4)
                    }
                    Choice::StayQuiet => opinions.sensitivities_mut()[0].assessment_speech = None,
                }
                let mut host = CoreHost::resume(opening).unwrap();
                for &span in advances {
                    assert_eq!(host.advance_continuous(span, &[]).unwrap().failure, None);
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let state = host.snapshot();
                let event = &state
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .events[0];
                assert_eq!(
                    (event.tick, event.speaker, event.listener, event.meaning),
                    (60_000, 1, 2, Meaning::Person(3))
                );
                let judgment = event
                    .assessment
                    .as_ref()
                    .map(|row| (row.favorable, row.interpreted));
                let expected = match choice {
                    Choice::Approve => (Some((true, Some(true))), 4),
                    Choice::Misrepresent => (Some((false, Some(false))), -4),
                    Choice::Misunderstand => (Some((true, Some(false))), -4),
                    Choice::UnknownForm => (Some((true, None)), 0),
                    Choice::Distrust => (Some((true, Some(true))), 0),
                    Choice::ReactContrarily => (Some((true, Some(true))), -4),
                    Choice::StayQuiet => (None, 0),
                };
                let opinions = state.opinions.as_ref().unwrap().index();
                assert_eq!((judgment, opinions.affinity(2, 3)), expected);
                assert_eq!(opinions.affinity(1, 3), 12);
                state
            })
    };
    for choice in [
        Choice::Approve,
        Choice::Misrepresent,
        Choice::Misunderstand,
        Choice::UnknownForm,
        Choice::Distrust,
        Choice::ReactContrarily,
        Choice::StayQuiet,
    ] {
        assert_eq!(run(1, &[60_001], choice), run(4, &[13, 59_987, 1], choice));
    }
}
