use game_economy::LocalEndpoint;
use game_economy::core_interval::{
    CoreHost, CoreRunEvent, MechanicalApparatus, MechanicalDesignPreferences, MechanicalExperiment,
};
use game_economy_player::interval::Player;
use game_lots::{Container, Movement, Place, Transaction};
use game_mechanics::{Outcome, Part};
use std::path::Path;
use std::sync::Arc;

fn scene() -> CoreHost {
    workshop_scene(false, false)
}

fn workshop_machine() -> MechanicalApparatus {
    MechanicalApparatus {
        id: 7,
        parts: Arc::new(vec![
            Part {
                id: 1001,
                component: 1,
                parent: None,
                share_per_mille: 1000,
                adjustment: None,
                broken: false,
            },
            Part {
                id: 1002,
                component: 2,
                parent: Some(1001),
                share_per_mille: 1000,
                adjustment: None,
                broken: false,
            },
        ]),
    }
}

#[test]
fn a_missing_branch_does_not_disable_the_other_output() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut state = scene().snapshot();
            let bag = state.core.physical.custody.containers.iter_mut()
                .find(|row| row.place == Place::Person(1)).unwrap();
            let tool = bag.lots.iter().find(|row| row.item == Some(1002)).unwrap().clone();
            let mut lots = bag.lots.to_vec();
            lots.push(game_lots::Lot { item: Some(1004), ..tool.clone() });
            *bag = Container::new(bag.place, bag.capacity, lots).unwrap();
            let mut host = CoreHost::resume(state).unwrap();
            let mut machine = workshop_machine();
            let parts = Arc::make_mut(&mut machine.parts);
            parts[1].share_per_mille = 500;
            parts.push(Part { id: 1004, ..parts[1] });
            assert!(Player::new(&mut host, 1).unwrap().assemble(machine).unwrap());
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let transfer = |id, from, to| Transaction {
                id,
                movements: vec![Movement {
                    id,
                    from: Place::Person(from),
                    to: Some(Place::Person(to)),
                    good: tool.good,
                    item: Some(1004),
                    batch: None,
                    quantity: 1,
                }],
                creations: vec![],
            };
            assert!(host.transfer_goods(&[transfer(1, 1, 2)]).unwrap().transactions[0].accepted);
            let mut player = Player::new(&mut host, 1).unwrap();
            assert_eq!(player.view().unwrap().carried_apparatus[0].id, 7);
            let trial = |output_part| MechanicalExperiment {
                actor: 1, apparatus: 7, output_part,
                input_force: 100, input_distance: 100, load_force: 10,
            };
            assert!(player.experiment(trial(1004)).is_err());
            assert_eq!(player.experiment(trial(1002)).unwrap().outcome, Outcome::Moved);
            assert!(host.transfer_goods(&[transfer(2, 2, 1)]).unwrap().transactions[0].accepted);
            assert_eq!(Player::new(&mut host, 1).unwrap().experiment(trial(1004)).unwrap().outcome, Outcome::Moved);
            host.snapshot()
        })
    };
    assert_eq!(run(1), run(6));
}

fn workshop_scene(stored_parts: bool, autonomous: bool) -> CoreHost {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let authored =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-personal-design.toml"))
            .unwrap();
    let mut source = authored.replace(
        "willing_to_work = false",
        "controlled = true\nwilling_to_work = false",
    );
    source.push_str(
        r#"
[[people]]
id = 2
region = 1
health = 100
hunger = 0
controlled = true
willing_to_work = false
seek_meals = false

[[mechanics.capabilities]]
person = 2
max_force = 200
max_distance = 200

[[mechanics.apparatus]]
id = 8
parts = [{ id = 1003, component = 2, share_per_mille = 1000 }]

[[local_transport.stores]]
id = 8
region = 1
name = "Shelf"
capacity = 1

[[local_transport.stores]]
id = 9
region = 1
name = "Workshop"
capacity = 10
items = [{ id = 1003, good = "tool" }]

[local_transport.walking.elapsed]
unit_millis = 1

[[local_transport.walking.routes]]
region = 1
from = { kind = "stock" }
to = { kind = "store", id = 8 }
ticks = 120

[[local_transport.walking.routes]]
region = 1
from = { kind = "stock" }
to = { kind = "store", id = 9 }
ticks = 120

[[local_transport.walking.routes]]
region = 1
from = { kind = "store", id = 8 }
to = { kind = "store", id = 9 }
ticks = 120
"#,
    );
    if stored_parts {
        source = source.replace(
            "items = [{ id = 1001, good = \"timber\" }, { id = 1002, good = \"tool\" }]\n",
            "",
        );
        source = source.replace("items = [{ id = 1003, good = \"tool\" }]", "items = [{ id = 1001, good = \"timber\" }, { id = 1002, good = \"tool\" }, { id = 1003, good = \"tool\" }]");
    }
    if autonomous {
        source = source
            .replacen("controlled = true\n", "", 1)
            .replace("{ domain = 6, enabled = true, bias = 10 }, ", "");
        source.push_str(
            r#"
[[local_transport.walking.positions]]
person = 1
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 9 } }
"#,
        );
    }
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-shared-mechanics-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    loaded.unwrap()
}

#[test]
fn workshop_assembly_can_be_chosen_without_taking_custody() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = workshop_scene(true, true);
                let mut designs = host.preview_mechanical_designs(&[1], &[]).unwrap();
                assert!(!designs.is_empty());
                let rival = designs.pop().unwrap().apparatus;
                assert!(Player::new(&mut host, 2).unwrap().assemble(rival).is_err());

                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(|event| matches!(event,
                    CoreRunEvent::MechanicalAssemblies(rows)
                        if rows.iter().any(|row| row.actor == 1 && row.accepted)
                )));
                {
                    let mut visitor = Player::new(&mut host, 2).unwrap();
                    visitor.walk(LocalEndpoint::Store { id: 9 }).unwrap();
                }
                assert_eq!(host.advance_continuous(120, &[]).unwrap().failure, None);
                let visitor = Player::new(&mut host, 2).unwrap();
                let view = visitor.view().unwrap();
                assert!(view.possessions.is_empty());
                assert_eq!(view.shared_apparatus.len(), 2);
                assert!(view.shared_apparatus.iter().any(|row| {
                    row.store == 9
                        && row
                            .apparatus
                            .parts
                            .iter()
                            .map(|part| part.id)
                            .eq([1001, 1002])
                }));
                let snapshot = host.snapshot();
                assert_eq!(
                    CoreHost::resume(snapshot.clone()).unwrap().snapshot(),
                    snapshot
                );
                snapshot
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn a_reachable_shared_machine_uses_its_real_parts_and_arbitrates_simultaneous_trials() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene();
                let apparatus = workshop_machine();
                let trial = |actor| MechanicalExperiment {
                    actor,
                    apparatus: 7,
                    output_part: 1002,
                    input_force: 100,
                    input_distance: 100,
                    load_force: 10,
                };
                let mut builder = Player::new(&mut host, 1).unwrap();
                assert!(builder.assemble(apparatus.clone()).unwrap());
                assert!(builder.move_apparatus(7, 9, true).is_err());
                builder.walk(LocalEndpoint::Store { id: 8 }).unwrap();
                assert_eq!(host.advance_continuous(120, &[]).unwrap().failure, None);

                let mut builder = Player::new(&mut host, 1).unwrap();
                assert!(!builder.move_apparatus(7, 8, true).unwrap());
                assert_eq!(
                    builder.view().unwrap().carried_apparatus.as_slice(),
                    std::slice::from_ref(&apparatus)
                );
                builder.walk(LocalEndpoint::Store { id: 9 }).unwrap();
                assert_eq!(host.advance_continuous(120, &[]).unwrap().failure, None);
                let mut builder = Player::new(&mut host, 1).unwrap();
                assert!(builder.move_apparatus(7, 9, true).unwrap());
                assert!(builder.view().unwrap().carried_apparatus.is_empty());

                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                let mut visitor = Player::new(&mut host, 2).unwrap();
                assert!(visitor.view().unwrap().shared_apparatus.is_empty());
                assert!(visitor.experiment(trial(2)).is_err());
                visitor.walk(LocalEndpoint::Store { id: 9 }).unwrap();
                assert_eq!(host.advance_continuous(120, &[]).unwrap().failure, None);

                let visitor = Player::new(&mut host, 2).unwrap();
                let view = visitor.view().unwrap();
                assert!(view.possessions.is_empty());
                assert_eq!(view.shared_apparatus[0].apparatus, apparatus);
                assert_eq!(view.shared_apparatus[0].store, 9);

                let results = host
                    .experiment_mechanics(&[trial(1), trial(2)], &[])
                    .unwrap();
                assert!(results.iter().all(|row| row.at_millis == Some(360)));
                assert_eq!(
                    results
                        .iter()
                        .filter(|row| row.outcome == Outcome::Moved)
                        .count(),
                    1
                );
                assert_eq!(
                    results
                        .iter()
                        .filter(|row| row.outcome == Outcome::Contended)
                        .count(),
                    1
                );
                let independent = host
                    .experiment_mechanics(
                        &[
                            trial(1),
                            MechanicalExperiment {
                                apparatus: 8,
                                output_part: 1003,
                                ..trial(2)
                            },
                        ],
                        &[],
                    )
                    .unwrap();
                assert!(
                    independent
                        .iter()
                        .all(|row| { row.outcome == Outcome::Moved && row.at_millis == Some(360) })
                );
                let mut visitor = Player::new(&mut host, 2).unwrap();
                assert!(visitor.move_apparatus(7, 9, false).unwrap());
                assert_eq!(visitor.view().unwrap().carried_apparatus, [apparatus]);
                let state = host.snapshot();
                let holder = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                let mut items: Vec<_> = holder.lots.iter().filter_map(|row| row.item).collect();
                items.sort_unstable();
                assert_eq!(items, [1001, 1002]);
                (results, state)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn someone_can_choose_to_recover_workshop_parts_after_witnessing_a_break() {
    let run = |workers, value| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene();
                let mut builder = Player::new(&mut host, 1).unwrap();
                assert!(builder.assemble(workshop_machine()).unwrap());
                builder.walk(LocalEndpoint::Store { id: 9 }).unwrap();
                assert_eq!(host.advance_continuous(120, &[]).unwrap().failure, None);
                let mut builder = Player::new(&mut host, 1).unwrap();
                assert!(builder.move_apparatus(7, 9, true).unwrap());
                assert!(Player::new(&mut host, 2).unwrap().disassemble(7).is_err());
                let mut snapshot = host.snapshot();
                let mechanics = snapshot.mechanics.as_mut().unwrap();
                mechanics.capabilities[0].max_force = 1_001;
                mechanics.memories[0].design = Some(MechanicalDesignPreferences {
                    inputs: vec![],
                    extra_part_value: 0,
                    copy_value: None,
                    chain_value: None,
                    force_geometry_value: None,
                    travel_geometry_value: None,
                    witnessed_copy_value: None,
                    disassemble_broken_value: Some(value),
                });
                let mut host = CoreHost::resume(snapshot).unwrap();
                let trial = MechanicalExperiment {
                    actor: 1,
                    apparatus: 7,
                    output_part: 1002,
                    input_force: 1_001,
                    input_distance: 100,
                    load_force: 10,
                };
                assert_eq!(
                    Player::new(&mut host, 1)
                        .unwrap()
                        .experiment(trial)
                        .unwrap()
                        .broken_parts,
                    [1001]
                );
                Player::new(&mut host, 2)
                    .unwrap()
                    .walk(LocalEndpoint::Store { id: 9 })
                    .unwrap();
                let mut state = host.snapshot();
                state.core.people[0].controlled = false;
                let mut host = CoreHost::resume(state).unwrap();
                let run = host.advance_continuous(900_001, &[]).unwrap();
                assert_eq!(run.failure, None);
                let disassembly = run.events.into_iter().find_map(|event| match event {
                    CoreRunEvent::MechanicalDisassemblies(rows) => Some(rows),
                    _ => None,
                });
                if value < 0 {
                    assert!(disassembly.is_none());
                    assert!(
                        host.snapshot()
                            .mechanics
                            .unwrap()
                            .world
                            .retired_apparatus
                            .is_empty()
                    );
                    return host.snapshot();
                }
                let receipts = disassembly.unwrap();
                assert_eq!(receipts[0].actor, 1);
                assert_eq!(receipts[0].reusable_parts, [1002]);
                assert_eq!(receipts[0].broken_parts, [1001]);
                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                let mut visitor = Player::new(&mut host, 2).unwrap();
                assert!(
                    visitor
                        .view()
                        .unwrap()
                        .shared_apparatus
                        .iter()
                        .all(|row| row.apparatus.id != 7)
                );
                assert!(
                    visitor
                        .experiment(MechanicalExperiment { actor: 2, ..trial })
                        .is_err()
                );
                let detached = visitor.disassemble(8).unwrap();
                assert_eq!(detached.reusable_parts, [1003]);
                let mut damaged = workshop_machine();
                damaged.id = 15;
                assert!(!visitor.assemble(damaged).unwrap());
                let mut renewed = workshop_machine();
                renewed.id = 16;
                let parts = Arc::make_mut(&mut renewed.parts);
                parts[0].id = 1002;
                parts[0].component = 2;
                parts[1].id = 1003;
                parts[1].parent = Some(1002);
                assert!(visitor.assemble(renewed).unwrap());
                let end = host.snapshot();
                let mechanics = end.mechanics.as_ref().unwrap();
                assert_eq!(mechanics.memories[0].observations[0].apparatus, 7);
                assert!(mechanics.world.retired_apparatus[0].parts[0].broken);
                end
            })
    };
    run(1, -100);
    assert_eq!(run(1, 100), run(6, 100));
}

#[test]
fn individual_design_preferences_choose_different_physical_settings() {
    let run = |workers, prefer_force: bool| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut opening = workshop_scene(true, true).snapshot();
            let owner = opening.mechanics.as_mut().unwrap();
            owner.world.catalog.components[0].adjustment_span = std::num::NonZeroU16::new(2);
            let (force, travel) = if prefer_force {(25, -25)} else {(-25, 25)};
            owner.memories[0].design = Some(serde_json::from_value(serde_json::json!({
                "inputs":[{"component":1,"value":10}],
                "force_geometry_value":force,
                "travel_geometry_value":travel,
            })).unwrap());
            let mut host = CoreHost::resume(opening).unwrap();
            assert_eq!(host.preview_mechanical_designs(&[1], &[]).unwrap().iter()
                .filter(|design| design.apparatus.parts.iter().any(|part| part.adjustment.is_some())).count(), 2);
            let run = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(run.failure, None);
            let state = host.snapshot();
            let world = &state.mechanics.as_ref().unwrap().world;
            let assembly = world.apparatus.iter().find(|machine| machine.id != 8).unwrap();
            let root = assembly.parts.iter().find(|part| part.parent.is_none()).unwrap();
            let setting = root.adjustment.unwrap();
            assert_eq!(setting.drive > setting.driven, prefer_force);
            CoreHost::resume(state.clone()).unwrap();
            state
        })
    };
    for prefer_force in [true, false] {
        assert_eq!(run(1, prefer_force), run(6, prefer_force));
    }
}
