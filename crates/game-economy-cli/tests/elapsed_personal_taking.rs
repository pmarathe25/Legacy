use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_economy_taking::Outcome;
use game_lots::Place;
use std::path::Path;

#[test]
fn persons_review_taking_when_an_elapsed_window_has_passed() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-personal-taking.toml");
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
                let mut attempts = Vec::new();
                for &step in steps {
                    let result = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::ElapsedTaking { at_millis, events } = event {
                            attempts.extend(
                                events
                                    .into_iter()
                                    .map(|row| (at_millis, row.actor, row.target, row.outcome)),
                            );
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(
                    attempts,
                    [
                        (72, 1, 2, Outcome::Transferred),
                        (72, 3, 4, Outcome::Resisted),
                        (120, 1, 2, Outcome::Transferred),
                        (120, 3, 4, Outcome::Resisted),
                    ]
                );
                let custody = host.snapshot().core.physical.custody;
                let cargo = |person| {
                    custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(person))
                        .unwrap()
                        .used
                };
                assert_eq!([cargo(1), cargo(2), cargo(3), cargo(4)], [4, 8, 0, 12]);
                attempts
            })
    };
    assert_eq!(run(1, 37, &[125]), run(6, 119, &[51, 11, 27, 36]));
}
