use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn an_aspiration_can_renew_a_completed_goal_at_its_next_eligible_decision() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-aspiration-review.toml");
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
                let mut goals = Vec::new();
                let mut record = |run: game_economy::core_interval::CoreRun| {
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::AspirationReviews { at_millis, events } = event {
                            goals.extend(
                                events
                                    .into_iter()
                                    .map(|row| (at_millis, row.person, row.target)),
                            );
                        }
                    }
                };
                record(host.advance_continuous(1, &[]).unwrap());
                let mut state = host.snapshot();
                assert_eq!(state.dreams.as_ref().unwrap().people[0].next_review, 40);
                state.goals.as_mut().unwrap().people[0].progress = 2;
                host = CoreHost::resume(state).unwrap();
                for &elapsed in steps {
                    record(host.advance_continuous(elapsed, &[]).unwrap());
                    let state = host.snapshot();
                    let next_review = if host.core().simulated_millis() < 51 {
                        40
                    } else {
                        91
                    };
                    assert_eq!(
                        state.dreams.as_ref().unwrap().people[0].next_review,
                        next_review
                    );
                    let saved = serde_json::to_vec(&state).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(goals, [(0, 1, 2), (51, 1, 4)]);
                goals
            })
    };
    assert_eq!(run(1, 37, &[51]), run(6, 119, &[26, 13, 10, 2]));
}
