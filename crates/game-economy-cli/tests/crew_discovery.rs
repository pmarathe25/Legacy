use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_production::Start;
use std::path::Path;

#[test]
fn a_helper_can_stay_from_fear_or_obligation_and_leave_when_both_are_gone() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let profiles = opening.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap();
    let people = std::sync::Arc::make_mut(profiles);
    people[2].preferences[0].enabled = false;
    people[3].preferences.extend([
        game_personal_choice::Preference { domain: 42, enabled: true, bias: 10, weight: 0 },
        game_personal_choice::Preference { domain: 44, enabled: true, bias: 0, weight: 5_000 },
        game_personal_choice::Preference { domain: 45, enabled: true, bias: 0, weight: 5_000 },
    ]);
    let mut host = CoreHost::resume(opening).unwrap();
    let result = host.advance_continuous(300_001, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(
        event,
        CoreRunEvent::CrewStarts { at_millis: 0, crew }
            if crew.iter().any(|row| row.helper == 4 && row.lead == 2 && row.pressured)
    )));
    let mut fear = host.snapshot();
    assert_eq!(fear.shared_work.as_ref().unwrap().sessions[0].elapsed_millis, 300_001);

    let feeling = |state: &mut game_economy::core_interval::CoreHostSnapshot, fear, obligation| {
        let row = state.opinions.as_mut().unwrap().records.iter_mut()
            .find(|row| row.observer == 4 && row.target == 2).unwrap();
        row.fear = fear;
        row.obligation = obligation;
    };
    feeling(&mut fear, 0, 3);
    let mut host = CoreHost::resume(fear).unwrap();
    assert_eq!(host.advance_continuous(300_000, &[]).unwrap().failure, None);
    let mut obligation = host.snapshot();
    assert_eq!(obligation.shared_work.as_ref().unwrap().sessions[0].elapsed_millis, 600_001);

    feeling(&mut obligation, 0, 0);
    let mut host = CoreHost::resume(obligation).unwrap();
    let result = host.advance_continuous(300_000, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(
        event,
        CoreRunEvent::PersonalChoices(choices)
            if choices.iter().any(|row| row.actor == 4 && row.key.is_some_and(|key| key.domain == 42)
                && row.outcome == game_economy::core_interval::CoreChoiceOutcome::Stopped)
    )));
    let snapshot = host.snapshot();
    let work = snapshot.shared_work.as_ref().unwrap();
    assert!(work.sessions.is_empty());
    assert_eq!(work.records[0].elapsed_millis, 900_000);
}

#[test]
fn each_helper_can_keep_or_leave_a_crew_after_settlement() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    opening.core.people[1].controlled = true;
    opening.sites.as_mut().unwrap().facilities.requirements[0].slots = 3;
    let shared = &mut opening.shared_work.as_mut().unwrap().owner;
    shared.rules[0].max_helpers = 2;
    shared.discovery[1].willing = true;
    let people = std::sync::Arc::make_mut(
        opening.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap(),
    );
    for person in &mut people[2..] {
        person.preferences.push(game_personal_choice::Preference {
            domain: 42,
            enabled: true,
            bias: 10,
            weight: 0,
        });
    }
    people[3].preferences.push(game_personal_choice::Preference {
        domain: 43,
        enabled: true,
        bias: 20,
        weight: 0,
    });

    let run = |workers, quantum, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = opening.clone();
                snapshot.core.physical.tick_millis = quantum;
                let mut host = CoreHost::resume(snapshot).unwrap();
                let mut starts = Vec::new();
                let mut departures = Vec::new();
                let mut at = 0;
                for duration in parts {
                    let advanced = host.advance_continuous(*duration, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        match event {
                            CoreRunEvent::CrewStarts { at_millis, crew } => starts.extend(
                                crew.iter().map(|row| (at_millis, row.helper, row.lead, row.job)),
                            ),
                            CoreRunEvent::PersonalChoices(choices) => {
                                departures.extend(choices.iter().filter_map(|row| {
                                    let key = row.key.filter(|key| key.domain == 42)?;
                                    assert_eq!(row.outcome, game_economy::core_interval::CoreChoiceOutcome::Stopped);
                                    Some((row.tick * quantum + row.offset_millis, row.actor, key.action))
                                }));
                            }
                            _ => {}
                        }
                    }
                    at += duration;
                    let snapshot = host.snapshot();
                    if (0..300_000).contains(&at) {
                        let sessions = &snapshot.shared_work.as_ref().unwrap().sessions;
                        assert_eq!(sessions.len(), 2);
                        assert!(sessions.iter().all(|row| row.elapsed_millis == at));
                    }
                    let encoded = serde_json::to_vec(&snapshot).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&encoded).unwrap()).unwrap();
                }
                let end = host.snapshot();
                let shared = end.shared_work.as_ref().unwrap();
                assert_eq!(shared.sessions.len(), 1);
                assert_eq!(shared.sessions[0].event.person, 4);
                assert_eq!(shared.sessions[0].elapsed_millis, 300_017);
                assert_eq!(shared.records.len(), 1);
                let record = &shared.records[0];
                assert!(record.event.interrupted);
                assert_eq!((record.event.person, record.elapsed_millis), (3, 300_000));
                let work = &end.core.physical.work[0];
                let rate = end.core.physical.work_interval.as_ref().unwrap().rates[0].1;
                assert_eq!(rate, shared.sessions[0].base_rate + shared.sessions[0].event.offered);
                let job = work.job.id;
                assert_eq!(starts, [(0, 3, 1, job), (0, 4, 1, job)]);
                assert_eq!(departures, [(300_000, 3, job)]);
                let physical = (work.job.remaining, work.progress_remainder, rate);
                (end, physical)
            })
    };
    let whole = run(1, 60_000, &[300_017]);
    let irregular = &[1, 223_002, 31, 76_966, 17];
    assert_eq!(whole, run(6, 60_000, irregular));
    assert_eq!(whole.1, run(6, 223_003, irregular).1);
}

#[test]
fn improved_skill_updates_future_effort_without_repricing_past_help() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let people = std::sync::Arc::make_mut(
        opening.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap(),
    );
    people[2].preferences.push(game_personal_choice::Preference {
        domain: 43,
        enabled: true,
        bias: 20,
        weight: 0,
    });
    let recipe = opening.core.physical.recipes.iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    opening.skills = Some(serde_json::from_value(serde_json::json!({
        "owner": {
            "rules": [{
                "recipe":recipe,"completions_per_level":1,"max_level":1,"work_per_level":2,
                "practice_each_tick":true
            }]
        },
        "practice_period_millis":200_000
    })).unwrap());
    let mut host = CoreHost::resume(opening).unwrap();
    assert_eq!(host.advance_continuous(101, &[]).unwrap().failure, None);
    let checkpoint = host.snapshot();
    let original = checkpoint.shared_work.as_ref().unwrap().sessions[0].event.clone();
    assert_eq!((original.person, original.offered), (3, 1));
    let mut host = CoreHost::resume(checkpoint).unwrap();
    let advanced = host.advance_continuous(299_900, &[]).unwrap();
    assert_eq!(advanced.failure, None);
    assert!(advanced.events.iter().any(|event| matches!(
        event,
        CoreRunEvent::ElapsedSkillPractice { at_millis: 200_000, events }
            if events.iter().any(|row| row.person == 3 && row.level == 1)
    )));
    let saved = host.snapshot();
    let shared = saved.shared_work.as_ref().unwrap();
    let prior = shared.records.iter().find(|row| row.event.person == 3).unwrap();
    let current = shared.sessions.iter().find(|row| row.event.person == 3).unwrap();
    assert_eq!((prior.event.offered, prior.elapsed_millis), (1, 300_000));
    assert_eq!((current.event.offered, current.elapsed_millis), (3, 1));
    assert_eq!(current.began_at_millis, Some(0));
    let rates = &saved.core.physical.work_interval.as_ref().unwrap().rates;
    assert!(rates.contains(&(original.job, current.base_rate + 3)));
    CoreHost::resume(saved).unwrap();
}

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
