use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
use game_economy::{
    LocalEndpoint as Endpoint, LocalLocation as Location, LocalWalkOutcome as Outcome,
};
use std::path::Path;

fn scenario() -> CoreHost {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let path = content.join("scenarios/economy-personal-local-departures.toml");
    game_economy_cli::core_scenario(&path, &content).unwrap()
}

#[test]
fn a_chosen_walk_can_take_precedence_over_a_meal_and_keep_moving() {
    let run = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = scenario().snapshot();
                state.core.physical.tick_millis = quantum;
                let mut host = CoreHost::resume(state).unwrap();
                let mut receipts = Vec::new();
                let mut accepted = Vec::new();
                for &elapsed in steps {
                    let result = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        match event {
                            CoreRunEvent::LocalWalking { at_millis, events } => {
                                receipts.extend(events.into_iter().map(|row| {
                                    (at_millis, row.person, row.destination, row.outcome)
                                }));
                            }
                            CoreRunEvent::PersonalChoices(rows) => {
                                accepted.extend(rows.into_iter().filter_map(|row| {
                                    let key = row.key.filter(|key| key.domain == 32)?;
                                    Some((row.actor, key.action, row.outcome))
                                }));
                            }
                            _ => (),
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let store = Endpoint::Store { id: 7 };
                assert_eq!(
                    host.local_location(1),
                    Some(Location::At {
                        region: 1,
                        endpoint: Endpoint::Stock
                    })
                );
                assert_eq!(
                    host.local_location(2),
                    Some(Location::At {
                        region: 1,
                        endpoint: store
                    })
                );
                assert_eq!(host.core().person(1).unwrap().hunger, 0);
                assert_eq!(host.core().person(2).unwrap().hunger, 60);
                assert_eq!(accepted, [(2, 7, CoreChoiceOutcome::Accepted)]);
                assert_eq!(
                    receipts,
                    [
                        (0, 2, store, Outcome::Progressed),
                        (61, 2, store, Outcome::Arrived)
                    ]
                );
                receipts
            })
    };
    assert_eq!(run(1, 37, &[62]), run(6, 119, &[3, 21, 17, 20, 1]));
}

#[test]
fn resuming_the_late_review_keeps_the_walk_already_admitted_in_that_round() {
    let mut host = scenario();
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    assert!(matches!(
        host.local_location(2),
        Some(Location::Walking { .. })
    ));
    let mut state = host.snapshot();
    let schedule = state.schedule.as_mut().unwrap();
    schedule.phase = DecisionPhase::Travel {
        meal_people: vec![2],
    };
    schedule.next_decision_millis = Some(1);
    schedule.reviewed_local_departures = vec![2];
    let saved = serde_json::to_vec(&state).unwrap();
    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
    let result = host.advance_continuous(61, &[]).unwrap();
    assert_eq!(result.failure, None);
    let walks: Vec<_> = result
        .events
        .into_iter()
        .filter_map(|row| {
            if let CoreRunEvent::LocalWalking { at_millis, events } = row {
                Some((at_millis, events[0].outcome))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(walks, [(61, Outcome::Arrived)]);
    assert!(
        host.snapshot()
            .schedule
            .unwrap()
            .reviewed_local_departures
            .is_empty()
    );
}
