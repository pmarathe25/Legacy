use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_economy::{LocalEndpoint, LocalLocation, LocalWalkOutcome};
use game_lots::Place;
use std::path::Path;

#[test]
fn a_store_report_can_motivate_a_visit_but_cannot_change_its_physical_temperature() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scene = content.join("scenarios/economy-store-testimony.toml");
    let simulate = |workers, quantum, parts: &[u64], listen: bool, misstate: bool| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scene, &content).unwrap().snapshot();
                state.core.physical.tick_millis = quantum;
                let profiles = &mut state.local_transport.as_mut().unwrap().preservation;
                if !misstate {
                    profiles[0].visits.as_mut().unwrap().sharing.as_mut().unwrap().claimed_celsius = None;
                }
                if !listen {
                    profiles[1].visits.as_mut().unwrap().reception.as_mut().unwrap().value = -10;
                }
                let mut host = CoreHost::resume(state).unwrap();
                let store = LocalEndpoint::Store { id: 50 };
                assert_eq!(host.walk_controlled(1, store).unwrap(), LocalWalkOutcome::Progressed);
                assert_eq!(host.advance_continuous(23, &[]).unwrap().failure, None);
                assert_eq!(host.walk_controlled(1, LocalEndpoint::Stock).unwrap(), LocalWalkOutcome::Progressed);
                assert_eq!(host.advance_continuous(23, &[]).unwrap().failure, None);
                let mut state = host.snapshot();
                state.core.people[0].controlled = false;
                host = CoreHost::resume(state).unwrap();

                let mut events = Vec::new();
                for &part in parts {
                    let run = host.advance_continuous(part, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::StorageReports { reports, .. } = event {
                            events.extend(reports);
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let [contact] = events.as_slice() else { panic!("expected one storage report: {events:?}") };
                assert_eq!(contact.accepted, listen);
                assert_eq!((contact.report.speaker, contact.report.listener), (1, 2));
                assert_eq!(contact.report.claim.at_millis, 23);
                assert_eq!(contact.report.received_at_millis, 60);
                assert_eq!(contact.report.claim.celsius, if misstate { 0 } else { 18 });

                let state = host.snapshot();
                let receiver = state.local_transport.as_ref().unwrap().preservation[1].visits.unwrap();
                assert_eq!(receiver.reported, listen.then_some(contact.report));
                if listen && misstate {
                    assert!(matches!(host.local_location(2), Some(LocalLocation::At { endpoint, .. }) if endpoint == store));
                    let observation = receiver.observed.unwrap();
                    assert_eq!((observation.store, observation.celsius), (50, 18));
                    assert!(observation.at_millis > contact.report.claim.at_millis);
                } else {
                    assert!(matches!(host.local_location(2), Some(LocalLocation::At { endpoint: LocalEndpoint::Stock, .. })));
                    assert!(receiver.observed.is_none());
                }
                let shelf = state.core.physical.custody.containers.iter()
                    .find(|row| row.place == Place::Inventory(50)).unwrap();
                assert_eq!(shelf.used, 0);
                let bag = state.core.physical.custody.containers.iter()
                    .find(|row| row.place == Place::Person(2)).unwrap();
                assert_eq!(bag.lots.iter().map(|row| row.quantity).sum::<u64>(), 2);
                (events, receiver)
            })
    };
    for (listen, misstate) in [(true, true), (false, true), (true, false)] {
        assert_eq!(
            simulate(1, 37, &[58], listen, misstate),
            simulate(6, 119, &[13, 1, 19, 25], listen, misstate)
        );
    }
}
