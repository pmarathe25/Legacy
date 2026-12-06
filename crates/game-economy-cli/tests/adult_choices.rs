use game_economy::core_interval::CoreHost;
use std::path::Path;

#[test]
fn reaching_adulthood_keeps_the_persons_meal_inclination() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-core-birth-choices.toml");
    let saved = game_economy_cli::core_scenario(&scenario, &content)
        .unwrap()
        .snapshot();

    for considers_meals in [false, true] {
        let mut opening = saved.clone();
        opening.family.as_mut().unwrap().rules.adult_age = 2;
        opening.dependent_care.as_mut().unwrap().rules.dependent_until = 1;
        let preferences = &mut opening
            .schedule
            .as_mut()
            .unwrap()
            .birth_choices
            .as_mut()
            .unwrap()
            .preferences;
        preferences
            .iter_mut()
            .find(|choice| choice.domain == 7)
            .unwrap()
            .enabled = considers_meals;

        let mut expected = None;
        for (workers, advances) in [(1, vec![10_800_001]), (6, vec![3_600_000, 439, 7_199_562])] {
            let state = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(opening.clone()).unwrap();
                    for elapsed in advances {
                        assert_eq!(host.advance_continuous(elapsed, &[]).unwrap().failure, None);
                        let encoded = serde_json::to_vec(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_slice(&encoded).unwrap()).unwrap();
                    }
                    host.snapshot()
                });
            assert_eq!(
                state
                    .family
                    .as_ref()
                    .unwrap()
                    .members
                    .iter()
                    .find(|row| row.id == 3)
                    .unwrap()
                    .age,
                2
            );
            assert_eq!(
                state
                    .core
                    .people
                    .iter()
                    .find(|row| row.id == 3)
                    .unwrap()
                    .seek_meals,
                considers_meals
            );
            let actual = serde_json::to_vec(&state).unwrap();
            if let Some(expected) = &expected {
                assert_eq!(expected, &actual);
            } else {
                expected = Some(actual);
            }
        }
    }
}
