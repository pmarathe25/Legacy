use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn a_crafted_item_can_supply_the_actual_part_for_a_new_apparatus() {
    use game_lots::{Movement, Place, Transaction};
    use game_mechanics::{Apparatus, Assembly, Experiment, Outcome, Part};

    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-core-mechanics.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let good = |name| {
        opening
            .core
            .physical
            .goods
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .id
    };
    let tool = good("tool");
    let timber = good("timber");
    let recipe = opening
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    opening.tool_wear = Some(serde_json::from_value(serde_json::json!({
        "next_item":5000,
        "rules":[{"good":tool,"durability":100,"wear":1,"repair_good":timber,"repair_quantity":1}],
        "conditions":[{"item":1002,"good":tool,"damage":0}]
    })).unwrap());
    let mut host = CoreHost::resume(opening).unwrap();
    let work = game_production::Start {
        id: 1,
        worker: 1,
        region: 1,
        recipe,
        units: 1,
    };
    assert_eq!(
        host.start_chosen_work(&[(work, 3_600_000)]).unwrap(),
        [(1, true)]
    );
    assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
    let saved = host.snapshot();
    let (source, made) = saved
        .core
        .physical
        .custody
        .containers
        .iter()
        .find_map(|holder| {
            let part = holder
                .lots
                .iter()
                .find_map(|lot| lot.item.filter(|&id| id >= 5000 && lot.good == tool))?;
            Some((holder.place, part))
        })
        .expect("the physical recipe output has an identified tool");
    assert!(
        saved
            .tool_wear
            .as_ref()
            .unwrap()
            .conditions
            .iter()
            .any(|row| row.item == made)
    );

    let actions = [Transaction {
        id: 1,
        movements: vec![Movement {
            id: 1,
            from: source,
            to: Some(Place::Person(1)),
            good: tool,
            quantity: 1,
            batch: None,
            item: Some(made),
        }],
        creations: vec![],
    }];
    if source != Place::Person(1) {
        assert!(host.transfer_goods(&actions).unwrap().transactions[0].accepted);
    }
    let request = Assembly {
        actor: 1,
        apparatus: Apparatus {
            id: 2,
            parts: std::sync::Arc::new(vec![Part {
                id: made,
                component: 2,
                parent: None,
                share_per_mille: 1000,
                adjustment: None,
                broken: false,
            }]),
        },
        replica: None,
    };
    assert!(host.assemble_mechanical_apparatus(&[request], &[]).unwrap()[0].accepted);
    let trial = Experiment {
        actor: 1,
        apparatus: 2,
        output_part: made,
        input_force: 100,
        input_distance: 40,
        load_force: 20,
    };
    assert_eq!(
        host.experiment_mechanics(&[trial], &[]).unwrap()[0].outcome,
        Outcome::Moved
    );
    CoreHost::resume(host.snapshot()).unwrap();
}

#[test]
fn a_person_can_reopen_a_stalled_inquiry_with_a_different_trial() {
    use game_economy::core_interval::{MechanicalExploration, MechanicalReactions};
    use game_mechanics::{Experiment, Outcome};

    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-core-mechanics.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    opening.core.rules.hunger_per_tick = 0;
    let schedule = opening.schedule.as_mut().unwrap();
    schedule.period_millis = 300;
    std::sync::Arc::make_mut(schedule.personal_choices.as_mut().unwrap())[0]
        .preferences
        .retain(|preference| preference.domain == 6);
    let owner = opening.mechanics.as_mut().unwrap();
    owner.policies.clear();
    owner.memories[0].reactions = Some(MechanicalReactions {
        stalled: -100,
        ..Default::default()
    });

    let run = |workers, quantum, spans: &[u64], value| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.core.physical.tick_millis = quantum;
                let memory = &mut state.mechanics.as_mut().unwrap().memories[0];
                memory.exploration = Some(
                    serde_json::from_value::<MechanicalExploration>(serde_json::json!({
                        "revisit_stall": {
                            "after_millis":300,
                            "change":{"distance":-20,"load":-980},
                            "value":value
                        }
                    }))
                    .unwrap(),
                );
                let mut host = CoreHost::resume(state).unwrap();
                let request = Experiment {
                    actor: 1,
                    apparatus: 1,
                    output_part: 1002,
                    input_force: 100,
                    input_distance: 100,
                    load_force: 1000,
                };
                let prior = host.experiment_mechanics(&[request], &[]).unwrap();
                assert_eq!(prior[0].outcome, Outcome::Stalled);
                let mut trials = Vec::new();
                for &span in spans {
                    let advanced = host.advance_continuous(span, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        if let CoreRunEvent::MechanicalExperiments(rows) = event {
                            trials.extend(rows.into_iter().map(|row| {
                                (
                                    row.at_millis,
                                    row.input_distance,
                                    row.load_force,
                                    row.outcome,
                                )
                            }));
                        }
                    }
                    let state = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&state).unwrap()).unwrap();
                }
                trials
            })
    };
    let expected = [(Some(300), 80, 20, Outcome::Moved)];
    assert_eq!(run(1, 1001, &[301], 120), expected);
    assert_eq!(run(6, 233, &[17, 216, 67, 1], 120), expected);
    assert!(run(6, 233, &[299, 2], -120).is_empty());
}

#[test]
fn people_can_copy_a_machine_they_actually_choose_to_watch() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let source = std::fs::read_to_string(
        content.join("scenarios/economy-core-mechanical-watching.toml"),
    )
    .unwrap()
    .replace("\r\n", "\n")
    .replace(
        "tick_millis = 900000",
        "tick_millis = 900000\ndecision_period_millis = 100",
    )
    .replace(
        "{ id = 1004, good = \"tool\" }]",
        "{ id = 1004, good = \"tool\" }, { id = 1005, good = \"timber\" }, { id = 1006, good = \"tool\" }]",
    )
    .replace(
        "person = 2\ncapacity = 4\nretain = true",
        "person = 2\ncapacity = 4\nretain = true\ndesign = { witnessed_copy_value = 30 }",
    )
    .replace(
        "preferences = [{ domain = 14, enabled = true, bias = 10 }]",
        "preferences = [{ domain = 13, enabled = true, bias = 10 }, { domain = 14, enabled = true, bias = 10 }]",
    );
    let fixture =
        std::env::temp_dir().join(format!("legacy-watch-copy-{}.toml", std::process::id()));
    std::fs::write(&fixture, source).unwrap();
    let opened = game_economy_cli::core_scenario(&fixture, &content);
    std::fs::remove_file(fixture).unwrap();
    let opening = opened.unwrap().snapshot();

    let run = |workers, watch, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.mechanics.as_mut().unwrap().watch_policies[0].willing = watch;
                let mut host = CoreHost::resume(state).unwrap();
                let before = host.preview_mechanical_designs(&[2], &[]).unwrap();
                assert!(before.iter().all(|row| row.replica.is_none()));

                let first = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(first.failure, None);
                let saved = host.snapshot();
                assert_eq!(
                    saved.mechanics.as_ref().unwrap().memories[1]
                        .witnessed
                        .len(),
                    usize::from(watch),
                );
                let mut host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                let mut copies = Vec::new();
                for &duration in partitions {
                    let advanced = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        if let CoreRunEvent::MechanicalAssemblies(rows) = event {
                            copies.extend(rows.into_iter().filter(|row| row.copied_from.is_some()));
                        }
                    }
                }
                assert_eq!(copies.len(), usize::from(watch));
                if watch {
                    let copy = copies[0];
                    assert!(copy.accepted);
                    assert_eq!(
                        (copy.actor, copy.copied_from, copy.at_millis),
                        (2, Some(1), Some(100))
                    );
                    let state = host.snapshot();
                    assert!(
                        state.mechanics.as_ref().unwrap().memories[1]
                            .observations
                            .is_empty()
                    );
                    let model = state
                        .mechanics
                        .as_ref()
                        .unwrap()
                        .world
                        .apparatus
                        .iter()
                        .find(|row| row.id == copy.apparatus)
                        .unwrap();
                    assert_eq!(model.parts[0].id, 1005);
                    assert_eq!(model.parts[1].parent, Some(1005));
                    assert_eq!(model.parts[1].id, 1006);
                }
                (host.snapshot(), copies)
            })
    };
    assert_eq!(run(1, true, &[100]), run(6, true, &[37, 63]));
    run(4, false, &[100]);
}
