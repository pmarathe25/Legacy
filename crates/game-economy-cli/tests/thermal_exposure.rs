use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn temperature_drifts_and_only_chosen_physical_protection_changes_exposure() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-thermal-exposure.toml");
    let execute = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let coat = state.environment.as_ref().unwrap().clothing[0].good;
                let mut host = CoreHost::resume(state).unwrap();
                host.choose_controlled_clothing(5, Some(coat)).unwrap();
                let mut injuries = Vec::new();
                let mut elapsed = 0;
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::ThermalInjuries { at_millis, events } = event {
                            injuries.extend(events.into_iter().map(|row| {
                                (
                                    at_millis,
                                    row.person,
                                    row.core_offset_millicelsius,
                                    row.damage,
                                )
                            }));
                        }
                    }
                    let saved = host.snapshot();
                    elapsed += step;
                    if elapsed == 100 {
                        let thermal = saved
                            .environment
                            .as_ref()
                            .unwrap()
                            .thermal
                            .as_ref()
                            .unwrap();
                        let body = thermal.body(1).unwrap();
                        assert_eq!((body.offset_millicelsius, body.wetness), (-400, 500));
                        assert_eq!(saved.core.people[0].health, 100);
                    }
                    let bytes = serde_json::to_vec(&saved).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&bytes).unwrap()).unwrap();
                }
                let saved = host.snapshot();
                let thermal = saved.environment.unwrap().thermal.unwrap();
                let inspect = |id| {
                    let body = thermal.body(id).unwrap();
                    let health = saved.core.people[(id - 1) as usize].health;
                    (
                        body.offset_millicelsius,
                        body.wetness,
                        body.garment,
                        body.sheltered,
                        health,
                    )
                };
                assert_eq!(inspect(1), (-800, 1000, Some(coat), false, 94));
                assert_eq!(inspect(2), (0, 0, None, true, 100));
                assert_eq!(inspect(3), (-1200, 1000, None, false, 90));
                assert_eq!(inspect(4), (1000, 0, None, false, 92));
                assert_eq!(inspect(5), (1200, 0, Some(coat), false, 90));
                assert_eq!(
                    injuries.iter().map(|row| row.0).collect::<Vec<_>>(),
                    [200, 200, 200, 200, 300, 300, 300, 300]
                );
                injuries
            })
    };
    let baseline = execute(1, 37, &[300]);
    assert_eq!(baseline, execute(6, 137, &[100, 11, 89, 100]));
    assert_eq!(baseline, execute(4, 100, &[99, 1, 200]));
}
