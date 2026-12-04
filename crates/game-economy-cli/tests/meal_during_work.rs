use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn workers_choose_to_eat_keep_working_or_stop_around_the_same_deadline() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-meal-during-work.toml");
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
                let mut stops = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        match event {
                            CoreRunEvent::Meals(rows) => {
                                meals.extend(rows.into_iter().map(|(person, _)| person));
                            }
                            CoreRunEvent::PersonalChoices(rows) => {
                                stops.extend(rows.into_iter().filter_map(|choice| {
                                    (choice.outcome == CoreChoiceOutcome::Stopped)
                                        .then_some(choice.actor)
                                }));
                            }
                            _ => (),
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(meals, [1]);
                assert_eq!(stops, [3]);
                let workers: Vec<_> = host
                    .snapshot()
                    .core
                    .physical
                    .work
                    .iter()
                    .filter(|row| row.phase == game_lot_runtime::Phase::Working)
                    .map(|row| row.job.worker)
                    .collect();
                assert_eq!(workers, [1, 2]);
                assert!(
                    host.core().person(1).unwrap().hunger < host.core().person(2).unwrap().hunger
                );
                (meals, stops)
            })
    };
    assert_eq!(run(1, 37, &[90]), run(6, 119, &[20, 31, 32, 7]));
}
