use game_economy::core_interval::{
    CoreHost, CoreRunEvent, ExpeditionEvent, ExpeditionEventKind, ExpeditionStage,
};
use game_economy_player::interval::Player;
use std::path::Path;

fn scene(quantum: u64, case: &str, closed: bool) -> CoreHost {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut text =
        std::fs::read_to_string(root.join("content/scenarios/economy-expedition-rendezvous.toml"))
            .unwrap()
            .replace("tick_millis = 3001", &format!("tick_millis = {quantum}"));
    if closed {
        text.push_str("\n[[route_closures]]\nsource = 1\ndestination = 2\nstart = 15\nend = 25\nunit_millis = 100\n");
    }
    let path = std::env::temp_dir().join(format!(
        "legacy-rendezvous-{}-{case}-{quantum}.toml",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    loaded.unwrap()
}

fn advance(host: &mut CoreHost, millis: u64) -> Vec<ExpeditionEvent> {
    let run = host.advance_continuous(millis, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::Expeditions(events) => Some(events),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn independent_wait_and_timeout_decisions_are_stable_across_workers_and_elapsed_partitions() {
    let run = |workers, quantum, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(quantum, "determinism", false);
                let mut events = Vec::new();
                for &chunk in chunks {
                    events.extend(advance(&mut host, chunk));
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(host.expedition(4).unwrap().stage, ExpeditionStage::Ready);
                assert_eq!(host.expedition(4).unwrap().visit_millis, 10000);
                events
            })
    };
    let events = run(1, 701, &[4301]);
    assert_eq!(events, run(6, 3001, &[19, 944, 1089, 2249]));
    let outbound: Vec<_> = events
        .iter()
        .filter(|row| row.kind == ExpeditionEventKind::OutboundLeg)
        .map(|row| (row.person, row.at_millis))
        .collect();
    assert_eq!(outbound, [(1, 2000), (2, 2000), (3, 3000)]);
    let together: Vec<_> = events
        .iter()
        .filter(|row| {
            matches!(
                row.kind,
                ExpeditionEventKind::CompanionsDeparted {
                    group: 7,
                    companions: 1
                }
            )
        })
        .map(|row| (row.person, row.at_millis))
        .collect();
    assert_eq!(together, [(1, 2000), (2, 2000)]);
}

#[test]
fn a_player_can_join_or_change_their_own_rendezvous() {
    let mut host = scene(3001, "controlled", false);
    let mut player = Player::new(&mut host, 4).unwrap();
    player
        .set_expedition_rendezvous(Some((7, 1, 5000)))
        .unwrap();
    player.set_expedition_rendezvous(None).unwrap();
    assert!(
        player
            .view()
            .unwrap()
            .expedition
            .unwrap()
            .rendezvous
            .is_none()
    );
    player
        .set_expedition_rendezvous(Some((7, 2, 4500)))
        .unwrap();
    let events = advance(&mut host, 2001);
    let group: Vec<_> = events
        .iter()
        .filter(|row| {
            matches!(
                row.kind,
                ExpeditionEventKind::CompanionsDeparted {
                    group: 7,
                    companions: 2
                }
            )
        })
        .map(|row| (row.person, row.at_millis))
        .collect();
    assert_eq!(group, [(1, 2000), (2, 2000), (4, 2000)]);
    assert_eq!(host.expedition(3).unwrap().stage, ExpeditionStage::Ready);
    assert_eq!(host.expedition(4).unwrap().stage, ExpeditionStage::Outbound);
}

#[test]
fn independently_chosen_return_appointments_wait_for_later_arrivals() {
    let run = |workers, quantum, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = scene(quantum, "return", false);
            let mut events = Vec::new();
            for &chunk in chunks {
                events.extend(advance(&mut host, chunk));
                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            }
            events
        })
    };
    let events = run(1, 701, &[15_001]);
    assert_eq!(events, run(6, 3001, &[100, 12_899, 700, 1_302]));
    let returned: Vec<_> = events.iter().filter(|event| matches!(event.kind,
        ExpeditionEventKind::CompanionsDeparted { group: 17, companions: 2 }
    )).map(|event| (event.person, event.at_millis, event.region)).collect();
    assert_eq!(returned, [(1, 14_000, 1), (2, 14_000, 1), (3, 14_000, 1)]);
    assert_eq!(events.iter().filter(|event| event.kind == ExpeditionEventKind::ReachedOrigin).count(), 3);
}

#[test]
fn the_archive_counts_joint_departure_only_after_actual_physical_admission() {
    let mut host = scene(3001, "closed", true);
    let events = advance(&mut host, 2001);
    assert_eq!(
        events
            .iter()
            .filter(|row| row.kind == ExpeditionEventKind::RouteUnavailable)
            .count(),
        2
    );
    assert!(
        !events
            .iter()
            .any(|row| matches!(row.kind, ExpeditionEventKind::CompanionsDeparted { .. }))
    );
    assert_eq!(host.expedition(1).unwrap().stage, ExpeditionStage::Ready);
    assert_eq!(host.expedition(2).unwrap().stage, ExpeditionStage::Ready);
    let events = advance(&mut host, 1000);
    assert_eq!(
        events
            .iter()
            .filter(|row| matches!(
                row.kind,
                ExpeditionEventKind::CompanionsDeparted {
                    group: 7,
                    companions: 2
                }
            ))
            .count(),
        3
    );
}

#[test]
fn companions_can_split_at_a_waypoint_and_later_travel_together_again() {
    let run = |workers, wait_at_start: bool, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("scenarios/economy-expedition-waypoints.toml"),
                    &root,
                )
                .unwrap()
                .snapshot();
                if !wait_at_start {
                    let owner = opening.expeditions.as_mut().unwrap();
                    let first_waypoint = owner
                        .waypoint_preferences
                        .iter_mut()
                        .find(|row| row.person == 2 && row.region == 2)
                        .unwrap();
                    first_waypoint.wait_value = 5;
                }

                let mut host = CoreHost::resume(opening).unwrap();
                let mut events = Vec::new();
                for &part in partitions {
                    events.extend(advance(&mut host, part));
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                for person in [1, 2] {
                    assert_eq!(host.core().person(person).unwrap().region, Some(4));
                }
                let departures: Vec<_> = events
                    .iter()
                    .filter(|event| event.kind == ExpeditionEventKind::OutboundLeg)
                    .map(|event| (event.person, event.region, event.at_millis))
                    .collect();
                let joint: Vec<_> = events
                    .iter()
                    .filter(|event| {
                        matches!(
                            event.kind,
                            ExpeditionEventKind::CompanionsDeparted {
                                group: 7,
                                companions: 1
                            }
                        )
                    })
                    .map(|event| (event.person, event.region, event.at_millis))
                    .collect();
                let second_departure = if wait_at_start { 3000 } else { 1000 };
                let regrouped = if wait_at_start { 4000 } else { 2000 };
                assert_eq!(
                    departures,
                    [
                        (1, 2, 0),
                        (2, 2, 0),
                        (1, 3, 1000),
                        (2, 3, second_departure),
                        (1, 4, regrouped),
                        (2, 4, regrouped),
                    ]
                );
                assert_eq!(
                    joint,
                    [(1, 2, 0), (2, 2, 0), (1, 4, regrouped), (2, 4, regrouped)]
                );
                (events, host.snapshot())
            })
    };

    assert_eq!(
        run(1, true, &[5001]),
        run(6, true, &[17, 997, 2459, 1528])
    );
    run(4, false, &[5001]);
}
