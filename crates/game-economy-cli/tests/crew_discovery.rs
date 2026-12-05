use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_production::Start;
use std::path::Path;

#[test]
fn people_can_choose_to_join_jobs_opened_after_their_first_review() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let run = |workers, spans: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut admitted = Vec::new();
                for &span in spans {
                    let run = host.advance_continuous(span, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::CrewStarts { at_millis, crew } = event {
                            admitted.extend(
                                crew.into_iter()
                                    .map(|row| (at_millis, row.helper, row.lead)),
                            );
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                admitted.sort_unstable();
                assert_eq!(
                    admitted,
                    [(0, 3, 1), (0, 4, 2), (300_000, 3, 1), (300_000, 4, 2)]
                );
                (host.snapshot(), admitted)
            })
    };
    assert_eq!(run(1, &[300_001]), run(6, &[13, 299_987, 1]));
}

#[test]
fn each_helper_can_find_and_rank_local_crews_on_their_own() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let recipe = opening
        .core
        .physical
        .recipes
        .iter()
        .find(|r| r.name == "fixture-tool")
        .unwrap()
        .id;
    let start = |worker| {
        (
            Start {
                id: worker,
                worker,
                region: 1,
                recipe,
                units: 1,
            },
            1,
        )
    };

    let run = |workers, partitions: &[u64], change_opinions| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                if change_opinions {
                    let records = &mut state.opinions.as_mut().unwrap().records;
                    records[0].trust = -20;
                    records[2].fear = 0;
                }
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(
                    host.start_chosen_work(&[start(1), start(2)]).unwrap(),
                    [(1, true), (2, true)]
                );
                let choices = host.preview_personal_choices(&[]).unwrap().0;
                let selected: Vec<_> = choices
                    .iter()
                    .filter(|row| row.key.domain == 26)
                    .map(|row| (row.actor, row.key.action))
                    .collect();
                let expected = if change_opinions {
                    vec![(3, 2)]
                } else {
                    vec![(3, 1), (4, 2)]
                };
                assert_eq!(selected, expected);

                let mut helpers = Vec::new();
                for &duration in partitions {
                    let advanced = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        if let CoreRunEvent::CrewStarts { at_millis, crew } = event {
                            assert_eq!(at_millis, 0);
                            helpers.extend(
                                crew.into_iter()
                                    .map(|row| (row.helper, row.lead, row.pressured)),
                            );
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                helpers.sort_unstable();
                assert_eq!(
                    helpers,
                    expected
                        .into_iter()
                        .map(|(helper, lead)| (helper, lead, helper == 4))
                        .collect::<Vec<_>>()
                );
                (host.snapshot(), helpers)
            })
    };
    assert_eq!(run(1, &[17], false), run(6, &[0, 3, 14], false));
    run(4, &[17], true);
}
