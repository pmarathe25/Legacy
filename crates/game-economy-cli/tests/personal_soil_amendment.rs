use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use game_lots::Place;
use std::path::Path;

#[test]
fn a_person_can_choose_to_eat_or_treat_a_field_using_real_material() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-personal-soil-amendment.toml");
    let run =
        |workers, quantum, steps: &[u64]| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut state = game_economy_cli::core_scenario(&scenario, &content)
                        .unwrap()
                        .snapshot();
                    state.core.physical.tick_millis = quantum;
                    let mut host = CoreHost::resume(state).unwrap();
                    let mut amended = Vec::new();
                    let mut selected = Vec::new();
                    for &elapsed in steps {
                        let result = host.advance_continuous(elapsed, &[]).unwrap();
                        assert_eq!(result.failure, None);
                        for event in result.events {
                            match event {
                                CoreRunEvent::SoilAmendment { at_millis, events } => {
                                    amended.extend(events.into_iter().map(|row| {
                                        (at_millis, row.person, row.field, row.accepted)
                                    }));
                                }
                                CoreRunEvent::PersonalChoices(events) => {
                                    selected.extend(events.into_iter().filter_map(|row| {
                                        let key = row.key.filter(|key| key.domain == 30)?;
                                        Some((row.actor, key.action, row.outcome))
                                    }));
                                }
                                _ => (),
                            }
                        }
                        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                    }
                    let state = host.snapshot();
                    let soil = state.agriculture.unwrap().soil.unwrap();
                    assert_eq!(soil.fields[0].fertility, 50);
                    assert_eq!(soil.fields[1].fertility, 65);
                    let bark = soil.amendment.unwrap().good;
                    let store = state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| {
                            row.place
                                == Place::Stock {
                                    region: 1,
                                    good: bark,
                                }
                        })
                        .unwrap();
                    assert!(store.lots.is_empty());
                    assert_eq!(state.core.people[0].hunger, 0);
                    assert_eq!(state.core.people[1].hunger, 0);
                    assert_eq!(selected, [(2, 2, CoreChoiceOutcome::Accepted)]);
                    assert_eq!(amended, [(0, 2, 2, true)]);
                    amended
                })
        };
    assert_eq!(run(1, 37, &[84]), run(6, 119, &[31, 20, 33]));
}
