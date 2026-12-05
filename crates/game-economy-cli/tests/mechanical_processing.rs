use game_economy::core_interval::{CoreHost, CoreRunEvent, MechanicalLoadOutcome};
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

#[test]
fn completed_processing_supplies_work_and_failed_attempts_leave_material_intact() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let content = root.join("content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-core-mechanical-processing.toml"),
        &content,
    )
    .unwrap()
    .snapshot();

    let run = |workers, partitions: &[u64], expected| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                let policy = &mut state.mechanics.as_mut().unwrap().load_policies;
                match expected {
                    MechanicalLoadOutcome::Stalled => {
                        for row in policy {
                            row.request.input_force = 5;
                        }
                    }
                    MechanicalLoadOutcome::InsufficientTravel => {
                        for row in policy {
                            row.request.input_distance = 30;
                        }
                    }
                    _ => {}
                }
                let process = state.mechanics.as_ref().unwrap().processes[0];
                let mut host = CoreHost::resume(state).unwrap();
                let mut outcomes = Vec::new();
                for &elapsed in partitions {
                    let result = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::MechanicalLoads(loads) = event {
                            outcomes.extend(loads);
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(outcomes.len(), 2);
                assert!(outcomes.iter().all(|row| row.process == Some(process.id)));
                let actor = outcomes
                    .iter()
                    .find(|row| row.outcome == expected)
                    .unwrap()
                    .actor;
                let other = outcomes.iter().find(|row| row.actor != actor).unwrap();
                assert_eq!(other.outcome, MechanicalLoadOutcome::Contended);

                let state = host.snapshot();
                let quantity = |person, good| {
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(person))
                        .unwrap()
                        .lots
                        .iter()
                        .filter(|lot| lot.good == good)
                        .map(|lot| lot.quantity)
                        .sum::<u64>()
                };
                assert_eq!(quantity(other.actor, process.input), 8);
                assert_eq!(quantity(other.actor, process.output), 0);
                if expected == MechanicalLoadOutcome::Processed {
                    assert_eq!(quantity(actor, process.input), 0);
                    assert_eq!(quantity(actor, process.output), 8);
                    let mut controlled = state.clone();
                    controlled
                        .core
                        .people
                        .iter_mut()
                        .find(|person| person.id == actor)
                        .unwrap()
                        .controlled = true;
                    let mut player = CoreHost::resume(controlled).unwrap();
                    let recipe = state
                        .core
                        .physical
                        .recipes
                        .iter()
                        .find(|row| row.name == "bind-book")
                        .unwrap()
                        .id;
                    assert!(!player.start_controlled_work(actor, recipe, 1).unwrap().1);
                    let transfer = player
                        .transfer_goods(&[Transaction {
                            id: 1,
                            movements: vec![Movement {
                                id: 1,
                                from: Place::Person(actor),
                                to: Some(Place::Stock {
                                    region: 1,
                                    good: process.output,
                                }),
                                good: process.output,
                                quantity: 8,
                                batch: None,
                                item: None,
                            }],
                            creations: vec![],
                        }])
                        .unwrap();
                    assert!(transfer.transactions[0].accepted);
                    assert!(player.start_controlled_work(actor, recipe, 1).unwrap().1);
                } else {
                    assert_eq!(quantity(actor, process.input), 8);
                    assert_eq!(quantity(actor, process.output), 0);
                    assert_eq!(state.core.physical.custody, opening.core.physical.custody);
                }
                (state, outcomes)
            })
    };
    for expected in [
        MechanicalLoadOutcome::Processed,
        MechanicalLoadOutcome::Stalled,
        MechanicalLoadOutcome::InsufficientTravel,
    ] {
        assert_eq!(run(1, &[1], expected), run(6, &[0, 1], expected));
    }
}
