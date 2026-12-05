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

#[test]
fn a_new_opening_is_visible_among_many_older_jobs() {
    use game_lots::{Container, Lot, Place};
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut state = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let recipe = state
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    let timber = state
        .core
        .physical
        .goods
        .iter()
        .find(|row| row.name == "timber")
        .unwrap()
        .id;
    let stock = Place::Stock {
        region: 1,
        good: timber,
    };
    let inventory = state
        .core
        .physical
        .custody
        .containers
        .binary_search_by_key(&stock, |row| row.place)
        .unwrap();
    state.core.physical.custody.containers[inventory] = Container::new(
        stock,
        1000,
        vec![Lot {
            batch: None,
            item: None,
            good: timber,
            quantity: 500,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    state.sites.as_mut().unwrap().facilities.sites[0].capacity = 100;
    let old_people = 100..140;
    for id in old_people.clone() {
        let mut person = state.core.people[0].clone();
        person.id = id;
        person.willing_to_work = false;
        state.core.people.push(person);
        state
            .core
            .physical
            .custody
            .containers
            .push(Container::new(Place::Person(id), 100, Vec::new()).unwrap());
    }
    state
        .core
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let previous: Vec<_> = old_people
        .map(|person| {
            (
                Start {
                    id: person,
                    worker: person,
                    region: 1,
                    recipe,
                    units: 1,
                },
                1,
            )
        })
        .collect();
    let run = |workers: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(state.clone()).unwrap();
                assert!(
                    host.start_chosen_work(&previous)
                        .unwrap()
                        .iter()
                        .all(|row| row.1)
                );
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let crews: Vec<_> = result
                    .events
                    .into_iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::CrewStarts { crew, .. } => Some(crew),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert!(crews.iter().any(|row| row.helper == 4
                    && row.lead == 2
                    && row.job >= 140
                    && row.pressured));
                (host.snapshot(), crews)
            })
    };
    assert_eq!(run(1), run(6));
}
