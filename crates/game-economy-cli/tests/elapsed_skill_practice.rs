use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn actual_practice_earns_elapsed_credits_even_before_work_finishes() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-skill-practice.toml");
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
                let mut skills = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::ElapsedSkillPractice { at_millis, events } = event {
                            skills.extend(
                                events
                                    .into_iter()
                                    .map(|row| (at_millis, row.person, row.level)),
                            );
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let snapshot = host.snapshot();
                let records = snapshot.skills.unwrap().owner.records;
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].person, 1);
                assert_eq!(records[0].completions, 3);
                let mut credit_times: Vec<_> = records[0]
                    .credited_jobs
                    .iter()
                    .map(|row| row.at_millis)
                    .collect();
                credit_times.sort_unstable();
                assert_eq!(credit_times, [Some(40), Some(80), Some(120)]);
                assert_eq!(skills, [(40, 1, 1), (120, 1, 2)]);
                assert!(
                    snapshot
                        .core
                        .physical
                        .work
                        .iter()
                        .any(|row| row.job.worker == 1)
                );
                (skills, records)
            })
    };
    let expected = run(1, 37, &[125]);
    assert_eq!(expected, run(6, 119, &[4, 59, 13, 39, 10]));
    assert_eq!(expected, run(4, 40, &[27, 13, 80, 5]));
}
