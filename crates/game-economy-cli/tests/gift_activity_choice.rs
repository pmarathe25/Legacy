use game_economy::core_interval::{CoreHost, CoreRunEvent, DirectGivingEvent};
use std::path::Path;

#[test]
fn people_can_choose_to_eat_or_give_when_both_choices_are_real() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-gift-activity-choice.toml");
    let run = |workers, quantum, steps: &[u64]| {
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
                let mut meals = Vec::new();
                let mut gifts = Vec::new();
                let mut expiries = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        match event {
                            CoreRunEvent::Meals(rows) => {
                                meals.extend(rows.into_iter().map(|row| row.0))
                            }
                            CoreRunEvent::ElapsedDirectGiving { at_millis, events } => {
                                for event in events {
                                    match event {
                                        DirectGivingEvent::Gift { gift } => {
                                            gifts.push((at_millis, gift.giver, gift.recipient))
                                        }
                                        DirectGivingEvent::Expired { request } => expiries.push((
                                            at_millis,
                                            request.requester,
                                            request.target,
                                        )),
                                        _ => (),
                                    }
                                }
                            }
                            _ => (),
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(meals, [2]);
                assert_eq!(gifts, [(0, 4, 3)]);
                assert_eq!(expiries, [(55, 1, 2)]);
                assert!(
                    host.core().person(2).unwrap().hunger < host.core().person(4).unwrap().hunger
                );
                (meals, gifts, expiries)
            })
    };
    assert_eq!(run(1, 37, &[60]), run(6, 119, &[13, 24, 18, 5]));
}
