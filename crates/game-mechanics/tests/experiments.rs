use game_mechanics::{Apparatus, Catalog, Experiment, Outcome, Part, Snapshot, World};

#[test]
fn assemblies_reserve_all_parts_and_reject_stale_drafts() {
    use game_mechanics::Assembly;
    fn run(workers: usize) -> (Snapshot, Vec<game_mechanics::AssemblyOutcome>) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = world(1);
                let first = machine(2);
                let mut second = first.clone();
                second.id = 3;
                let requests = vec![
                    Assembly {
                        actor: 1,
                        apparatus: first,
                        replica: None,
                    },
                    Assembly {
                        actor: 2,
                        apparatus: second,
                        replica: None,
                    },
                    Assembly {
                        actor: 3,
                        apparatus: machine(4),
                        replica: None,
                    },
                ];
                let before = world.snapshot();
                let stale = world.prepare_assemblies(1, 7, &requests).unwrap();
                let draft = world.prepare_assemblies(1, 7, &requests).unwrap();
                assert_eq!(before, world.snapshot());
                let outcomes = world.commit_assemblies(draft).unwrap();
                assert_eq!(outcomes.iter().filter(|row| row.accepted).count(), 2);
                assert!(outcomes[2].accepted);
                assert_eq!(
                    world.part_owner(21),
                    Some(
                        outcomes
                            .iter()
                            .find(|row| { row.actor <= 2 && row.accepted })
                            .unwrap()
                            .apparatus
                    )
                );
                let after = world.snapshot();
                assert!(world.commit_assemblies(stale).is_err());
                assert_eq!(after, world.snapshot());
                let restored = World::compile(
                    serde_json::from_str(&serde_json::to_string(&after).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), after);
                for machine in &after.apparatus {
                    for part in machine.parts.iter() {
                        assert_eq!(restored.part_owner(part.id), Some(machine.id));
                    }
                    assert_eq!(restored.apparatus_by_id(machine.id), Some(machine));
                }
                (after, outcomes)
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn invalid_or_already_used_assembly_parts_do_not_mutate_world() {
    use game_mechanics::Assembly;
    let mut world = world(1);
    let before = world.snapshot();
    let mut reused = machine(1);
    reused.id = 2;
    let draft = world
        .prepare_assemblies(
            1,
            9,
            &[Assembly {
                actor: 1,
                apparatus: reused,
                replica: None,
            }],
        )
        .unwrap();
    assert!(!draft.outcomes()[0].accepted);
    world.commit_assemblies(draft).unwrap();
    assert_eq!(world.snapshot(), before);
    let mut invalid = machine(3);
    std::sync::Arc::make_mut(&mut invalid.parts)[1].parent = Some(999);
    assert!(
        world
            .prepare_assemblies(
                1,
                9,
                &[Assembly {
                    actor: 1,
                    apparatus: invalid,
                    replica: None,
                }]
            )
            .is_err()
    );
    assert_eq!(world.snapshot(), before);
}

#[test]
fn disassembly_releases_sound_parts_while_preserving_damage_and_the_design() {
    use game_mechanics::{Assembly, Disassembly, Replica};
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = world(12);
                let mut overload = request(1, 1, 2);
                overload.input_force = 1_001;
                let draft = world.prepare(1, 5, &[overload]).unwrap();
                assert_eq!(world.commit(draft).unwrap()[0].broken_parts, [11]);
                let mut requests: Vec<_> = (1..=10)
                    .rev()
                    .map(|id| Disassembly {
                        actor: id,
                        apparatus: id,
                    })
                    .collect();
                requests.push(Disassembly {
                    actor: 20,
                    apparatus: 1,
                });
                let first = world.prepare_disassemblies(1, 17, 3, &requests).unwrap();
                let stale = world.prepare_disassemblies(1, 17, 3, &requests).unwrap();
                let receipts = world.commit_disassemblies(first).unwrap();
                assert_eq!(receipts.iter().filter(|row| row.accepted).count(), 10);
                assert_eq!(
                    world
                        .apparatus()
                        .iter()
                        .map(|row| row.id)
                        .collect::<Vec<_>>(),
                    [11, 12]
                );
                let released = receipts
                    .iter()
                    .find(|row| row.apparatus == 1 && row.accepted)
                    .unwrap();
                assert_eq!(released.reusable_parts, [12, 13]);
                assert_eq!(released.broken_parts, [11]);
                assert!(world.commit_disassemblies(stale).is_err());

                let saved = serde_json::to_vec(&world.snapshot()).unwrap();
                let mut world = World::compile(serde_json::from_slice(&saved).unwrap()).unwrap();
                assert!(world.apparatus_by_id(1).is_none());
                assert!(world.design_by_id(1).unwrap().parts[0].broken);
                assert_eq!(world.part_owner(12), None);
                assert!(world.tracks_part(12));
                assert!(!world.can_attach_part(11));
                let copy = |replacement| {
                    let replica = Replica {
                        source: 1,
                        replacements: vec![131, replacement, 13],
                    };
                    Assembly {
                        actor: 1,
                        apparatus: replica.rebuild(world.design_by_id(1).unwrap(), 13).unwrap(),
                        replica: Some(replica),
                    }
                };
                let damaged = world.prepare_assemblies(2, 5, &[copy(11)]).unwrap();
                assert!(!damaged.outcomes()[0].accepted);
                let sound = world.prepare_assemblies(2, 5, &[copy(12)]).unwrap();
                assert!(world.commit_assemblies(sound).unwrap()[0].accepted);
                assert_eq!(world.part_owner(12), Some(13));
                (world.snapshot(), receipts)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn a_missing_link_stalls_the_connected_output_until_it_returns() {
    let mut state = world(1).snapshot();
    std::sync::Arc::make_mut(&mut state.apparatus[0].parts)[2].parent = Some(12);
    let mut world = World::compile(state).unwrap();
    let observation = request(1, 1, 3);
    let draft = world.prepare_with_missing_parts(1, Some(120), 2, &[observation], |_, _| vec![12]).unwrap();
    let disconnected = world.commit(draft).unwrap();
    assert_eq!(disconnected[0].outcome, Outcome::Stalled);
    assert!(disconnected[0].broken_parts.is_empty());
    assert!(world.apparatus()[0].parts.iter().all(|part| !part.broken));
    let draft = world.prepare_at(1, Some(130), 2, &[observation]).unwrap();
    assert_eq!(world.commit(draft).unwrap()[0].outcome, Outcome::Moved);
}

#[test]
#[ignore = "manual assembly scaling benchmark"]
fn assembly_scaling() {
    use game_mechanics::Assembly;
    let count = std::env::var("LEGACY_ASSEMBLIES")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(100_000);
    let existing = std::env::var("LEGACY_ASSEMBLY_EXISTING")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let contended = std::env::var_os("LEGACY_ASSEMBLY_CONTENDED").is_some();
    let requests: Vec<_> = (1..=count)
        .map(|actor| {
            let mut apparatus = machine(existing + if contended { 1 } else { actor });
            apparatus.id = existing + actor;
            Assembly {
                actor,
                apparatus,
                replica: None,
            }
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
            let mut world = world(existing);
            let start = std::time::Instant::now();
            let outcomes = pool.install(|| {
                let draft = world.prepare_assemblies(1, 7, &requests).unwrap();
                world.commit_assemblies(draft).unwrap()
            });
            times.push(start.elapsed());
            assert_eq!(
                outcomes.iter().filter(|row| row.accepted).count(),
                if contended { 1 } else { count as usize }
            );
            let state = world.snapshot();
            if let Some(expected) = &reference {
                assert_eq!(&state, expected);
            } else {
                reference = Some(state);
            }
        }
        times.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {count} assemblies with {existing} existing; contended={contended}",
            times[1]
        );
    }
}

fn catalog() -> Catalog {
    toml::from_str(include_str!("../../../content/mechanics/basic.toml")).unwrap()
}

fn machine(id: u64) -> Apparatus {
    let base = id * 10;
    Apparatus {
        id,
        parts: std::sync::Arc::new(vec![
            Part {
                id: base + 1,
                component: 1,
                parent: None,
                share_per_mille: 1000,
                adjustment: None,
                broken: false,
            },
            Part {
                id: base + 2,
                component: 2,
                parent: Some(base + 1),
                share_per_mille: 600,
                adjustment: None,
                broken: false,
            },
            Part {
                id: base + 3,
                component: 3,
                parent: Some(base + 1),
                share_per_mille: 400,
                adjustment: None,
                broken: false,
            },
        ]),
    }
}

fn world(count: u64) -> World {
    World::compile(Snapshot {
        catalog: catalog(),
        apparatus: (1..=count).map(machine).collect(),
        retired_apparatus: vec![],
        revision: 0,
        last_tick: None,
    })
    .unwrap()
}

fn request(actor: u64, apparatus: u64, output: u64) -> Experiment {
    Experiment {
        actor,
        apparatus,
        output_part: apparatus * 10 + output,
        input_force: 100,
        input_distance: 120,
        load_force: 50,
    }
}

#[test]
fn branched_transmission_never_creates_work() {
    let mut world = world(2);
    let first = request(1, 1, 2);
    let second = request(2, 2, 3);
    let draft = world.prepare(1, 7, &[first, second]).unwrap();
    let rows = draft.observations().to_vec();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            rows[0].input_force,
            rows[0].input_distance,
            rows[0].load_force
        ),
        (100, 120, 50)
    );
    assert!(rows.iter().all(|row| row.outcome == Outcome::Moved));
    let maximum: u128 = rows
        .iter()
        .map(|row| u128::from(row.available_force) * u128::from(row.travel))
        .sum();
    assert!(maximum <= u128::from(first.input_force) * u128::from(first.input_distance));
    assert!(
        rows.iter()
            .all(|row| row.delivered_work
                <= u128::from(row.available_force) * u128::from(row.travel))
    );
    assert_eq!(world.commit(draft).unwrap(), rows);
}

#[test]
fn overload_breaks_real_part_and_stale_drafts_cannot_publish() {
    let mut world = world(1);
    let opening = world.snapshot();
    let other = World::compile(opening.clone()).unwrap();
    let foreign = other.prepare(1, 3, &[request(1, 1, 2)]).unwrap();
    assert!(world.commit(foreign).is_err());
    assert_eq!(world.snapshot(), opening);
    let stale = world.prepare(1, 3, &[request(1, 1, 2)]).unwrap();
    assert!(world.validate_draft(&stale).is_ok());
    let mut overload = request(2, 1, 2);
    overload.input_force = 1001;
    let draft = world.prepare(1, 3, &[overload]).unwrap();
    assert_eq!(world.snapshot(), opening);
    let rows = world.commit(draft).unwrap();
    assert_eq!(rows[0].outcome, Outcome::Broken);
    assert_eq!(rows[0].broken_parts, vec![11]);
    assert!(!opening.apparatus[0].parts[0].broken);
    let after = world.snapshot();
    assert!(world.validate_draft(&stale).is_err());
    assert!(world.commit(stale).is_err());
    assert_eq!(world.snapshot(), after);
    let saved = serde_json::to_string(&after).unwrap();
    let resumed = World::compile(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(
        resumed
            .prepare(2, 3, &[request(1, 1, 2)])
            .unwrap()
            .observations()[0]
            .outcome,
        Outcome::Broken
    );
}

#[test]
fn contested_experiments_are_independent_of_order_and_worker_count() {
    let requests: Vec<_> = (1..=2048).map(|actor| request(actor, 1, 2)).collect();
    let run = |workers, reverse: bool| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = world(1);
                let mut requests = requests.clone();
                if reverse {
                    requests.reverse();
                }
                let draft = world.prepare(1, 9, &requests).unwrap();
                let rows = world.commit(draft).unwrap();
                assert_eq!(
                    rows.iter()
                        .filter(|row| row.outcome == Outcome::Moved)
                        .count(),
                    1
                );
                (world.snapshot(), rows)
            })
    };
    assert_eq!(run(1, false), run(4, true));
}

#[test]
fn contention_and_invalid_requests_do_not_force_another_action() {
    let mut world = world(1);
    let before = world.snapshot();
    assert!(
        world
            .prepare(1, 5, &[request(1, 1, 2), request(1, 1, 3)])
            .is_err()
    );
    assert_eq!(world.snapshot(), before);
    let draft = world
        .prepare(1, 5, &[request(1, 1, 2), request(2, 1, 3)])
        .unwrap();
    let rows = world.commit(draft).unwrap();
    assert_eq!(
        rows.iter()
            .filter(|row| row.outcome == Outcome::Contended)
            .count(),
        1
    );
    assert_eq!(
        rows.iter()
            .filter(|row| row.outcome == Outcome::Moved)
            .count(),
        1
    );
    assert!(rows.windows(2).all(|rows| rows[0].actor < rows[1].actor));
}

#[test]
fn independent_experiments_match_across_worker_counts() {
    let requests: Vec<_> = (1..=2000).map(|id| request(id, id, 2)).collect();
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut world = world(2000);
                let draft = world.prepare(1, 9, &requests).unwrap();
                let observations = world.commit(draft).unwrap();
                (world.snapshot(), observations)
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn invalid_graphs_and_unrepresentable_travel_are_atomic() {
    let mut invalid = world(1).snapshot();
    std::sync::Arc::make_mut(&mut invalid.apparatus[0].parts)[1].share_per_mille = 700;
    assert!(World::compile(invalid).is_err());
    let mut state = world(1).snapshot();
    state.catalog.components[0].force_ratio_numerator = 1;
    state.catalog.components[0].force_ratio_denominator = u32::MAX;
    let world = World::compile(state).unwrap();
    let before = world.snapshot();
    let mut huge = request(1, 1, 2);
    huge.input_distance = u64::MAX;
    assert!(world.prepare(1, 9, &[huge]).is_err());
    assert_eq!(world.snapshot(), before);
}

#[test]
#[ignore = "manual independent apparatus scaling benchmark"]
fn independent_apparatus_benchmark() {
    let count: u64 = std::env::var("LEGACY_MECHANISMS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(50_000);
    let requests: Vec<_> = (1..=count).map(|id| request(id, id, 2)).collect();
    let opening = world(count).snapshot();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut samples = Vec::new();
        for _ in 0..3 {
            let mut world = World::compile(opening.clone()).unwrap();
            let start = std::time::Instant::now();
            let observations = pool.install(|| {
                let draft = world.prepare(1, 9, &requests).unwrap();
                world.commit(draft).unwrap()
            });
            samples.push(start.elapsed());
            assert_eq!(observations.len(), count as usize);
            let state = (world.snapshot(), observations);
            if let Some(expected) = &reference {
                assert_eq!(&state, expected);
            } else {
                reference = Some(state);
            }
        }
        samples.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {count} apparatus",
            samples[1]
        );
    }
}

#[test]
#[ignore = "manual concentrated apparatus scaling benchmark"]
fn concentrated_apparatus_benchmark() {
    let count: u64 = std::env::var("LEGACY_MECHANISMS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(50_000);
    let requests: Vec<_> = (1..=count).map(|actor| request(actor, 1, 2)).collect();
    let opening = world(1).snapshot();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut samples = Vec::new();
        for _ in 0..3 {
            let mut world = World::compile(opening.clone()).unwrap();
            let start = std::time::Instant::now();
            let observations = pool.install(|| {
                let draft = world.prepare(1, 9, &requests).unwrap();
                world.commit(draft).unwrap()
            });
            samples.push(start.elapsed());
            assert_eq!(
                observations
                    .iter()
                    .filter(|row| row.outcome == Outcome::Moved)
                    .count(),
                1
            );
            let result = (world.snapshot(), observations);
            if let Some(expected) = &reference {
                assert_eq!(&result, expected);
            } else {
                reference = Some(result);
            }
        }
        samples.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {count} competing experiments",
            samples[1]
        );
    }
}

#[test]
fn component_identity_can_be_reordered_without_changing_physics() {
    let mut opening = world(1).snapshot();
    let unchanged = World::compile(opening.clone()).unwrap();
    let solved = unchanged.prepare(1, 7, &[request(1, 1, 2)]).unwrap();
    let parts = std::sync::Arc::make_mut(&mut opening.apparatus[0].parts);
    for part in parts.iter_mut() {
        part.id = 24 - part.id;
        part.parent = part.parent.map(|parent| 24 - parent);
    }
    parts.sort_unstable_by_key(|part| part.id);
    let reversed = World::compile(opening.clone()).unwrap();
    assert_ne!(reversed.terminal_part(1), Some(13));
    let output = reversed.prepare(1, 7, &[request(1, 1, 2)]).unwrap();
    assert_eq!(solved.observations(), output.observations());
    let disconnected = std::sync::Arc::make_mut(&mut opening.apparatus[0].parts);
    disconnected[0].parent = Some(12);
    disconnected[1].parent = Some(11);
    assert!(World::compile(opening).is_err());
}

#[test]
fn responsive_actuator_applies_exactly_the_effort_needed_by_the_selected_branch() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut state = world(16).snapshot();
            state.catalog.components[0].max_input_force = 60;
            state.catalog.components[0].load_feedback = true;
            let requests: Vec<_> = (1..=16).map(|id| Experiment {
                input_distance: 121 + id,
                load_force: 20 + id * 2,
                input_force: 100,
                ..request(id, id, if id % 2 == 0 { 2 } else { 3 })
            }).collect();
            let mut world = World::compile(state.clone()).unwrap();
            let draft = world.prepare(1, 99, &requests).unwrap();
            let rows = world.commit(draft).unwrap();

            state.catalog.components[0].load_feedback = false;
            let direct = World::compile(state).unwrap();
            for (request, row) in requests.into_iter().zip(&rows) {
                assert_eq!(row.outcome, Outcome::Moved);
                assert_eq!(row.input_force, 100);
                let used = row.applied_input_force.unwrap();
                assert!(used < 60);
                let draft = direct.prepare(1, 99, &[Experiment { input_force: used, ..request }]).unwrap();
                assert_eq!(draft.observations()[0].available_force, row.available_force);
                let draft = direct.prepare(1, 99, &[Experiment { input_force: used - 1, ..request }]).unwrap();
                assert_eq!(draft.observations()[0].outcome, Outcome::Stalled);
                assert!(row.delivered_work <= u128::from(used) * u128::from(request.input_distance));
            }
            (world.snapshot(), rows)
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn output_strength_fails_only_the_parts_that_receive_the_overload() {
    let mut state = world(1).snapshot();
    state.catalog.components[1].max_output_force = std::num::NonZeroU64::new(20);
    let mut world = World::compile(state).unwrap();
    let request = request(1, 1, 2);
    let draft = world.prepare(1, 25, &[request]).unwrap();
    let rows = world.commit(draft).unwrap();
    assert_eq!(rows[0].outcome, Outcome::Broken);
    assert_eq!(rows[0].broken_parts, [12]);
    let draft = world.prepare(1, 26, &[Experiment { output_part: 13, ..request }]).unwrap();
    assert_eq!(draft.observations()[0].outcome, Outcome::Moved);
}

#[test]
fn adjustable_geometry_changes_the_force_and_travel_of_the_same_parts() {
    use game_mechanics::{Adjustment, Replica};
    use std::num::NonZeroU16;

    let mut baseline = world(1).snapshot();
    baseline.catalog.components[0].adjustment_span = NonZeroU16::new(2);
    baseline.catalog.components[0].load_feedback = true;
    let request = request(1, 1, 2);
    let nominal = World::compile(baseline.clone()).unwrap().prepare(1, 2, &[request]).unwrap();
    let mut stronger = baseline.clone();
    std::sync::Arc::make_mut(&mut stronger.apparatus[0].parts)[0].adjustment = Some(
        Adjustment { drive: NonZeroU16::new(2).unwrap(), driven: NonZeroU16::MIN }
    );
    let replacement = Replica { source: 1, replacements: vec![21, 22, 23] };
    let rebuilt = replacement.rebuild(&stronger.apparatus[0], 2).unwrap();
    assert_eq!(rebuilt.parts[0].adjustment, stronger.apparatus[0].parts[0].adjustment);

    let saved = serde_json::to_vec(&stronger).unwrap();
    let adjusted = World::compile(serde_json::from_slice(&saved).unwrap()).unwrap();
    let draft = adjusted.prepare(1, 2, &[request]).unwrap();
    let before = &nominal.observations()[0];
    let after = &draft.observations()[0];
    assert_eq!(after.outcome, Outcome::Moved);
    assert_eq!(after.travel * 2, before.travel);
    assert!(after.applied_input_force.unwrap() < before.applied_input_force.unwrap());

    stronger.catalog.components[0].adjustment_span = NonZeroU16::new(1);
    assert!(World::compile(stronger).is_err());
}
