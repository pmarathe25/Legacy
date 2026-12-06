use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn scene(fear: u64, fear_weight: i32) -> CoreHost {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut source = std::fs::read_to_string(
        root.join("content/scenarios/economy-personal-meeting-refusal.toml"),
    )
    .unwrap()
    .replace("affinity = -8", &format!("affinity = -8\nfear = {fear}"));
    source.push_str(&format!(
        r#"
[social_wellbeing]
capacity = 40
recovery_millis_per_point = 3

[[social_wellbeing.people]]
person = 1
affinity_weight = 2

[[social_wellbeing.people]]
person = 2
affinity_weight = 1
fear_weight = {fear_weight}
pressure_value = -2
"#
    ));
    let path = std::env::temp_dir().join(format!(
        "legacy-wellbeing-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, source).unwrap();
    let host = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    host.unwrap()
}

#[test]
fn the_same_conversation_can_bring_satisfaction_or_stress_under_pressure() {
    let case = |workers, fear, fear_weight, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(fear, fear_weight);
                let mut reactions = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::SocialReactions(records) = event {
                            reactions.extend(records);
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let state = host.snapshot();
                let wellbeing = state.social.as_ref().unwrap().wellbeing.as_ref().unwrap();
                let current = |person| {
                    let mood = wellbeing.mood(person, 53).unwrap();
                    (mood.stress, mood.satisfaction)
                };
                (reactions, current(1), current(2))
            })
    };
    let stressed = case(1, 8, -1, &[53]);
    assert_eq!(stressed, case(6, 8, -1, &[17, 24, 5, 7]));
    assert_eq!(
        stressed
            .0
            .iter()
            .map(|row| (row.person, row.at_millis, row.appraisal))
            .collect::<Vec<_>>(),
        [(1, 41, 16), (2, 41, -18)]
    );
    assert_eq!((stressed.1, stressed.2), ((0, 12), (14, 0)));
    assert_eq!(case(2, 8, 3, &[53]).2, (0, 10));
    let declined = case(2, 0, -1, &[53]);
    assert!(declined.0.is_empty());
    assert_eq!((declined.1, declined.2), ((0, 0), (0, 0)));
}

#[test]
fn anticipated_discomfort_can_make_a_person_decline_the_same_meeting() {
    let reacts = |value| {
        let mut state = scene(8, -1).snapshot();
        let appraisal = &mut state
            .social
            .as_mut()
            .unwrap()
            .wellbeing
            .as_mut()
            .unwrap()
            .people[0];
        appraisal.conversation_value = value;
        appraisal.choice_weight = 4;
        state.schedule.as_mut().unwrap().personal_choices = Some(std::sync::Arc::new(
            serde_json::from_value(serde_json::json!([{
                "id": 1, "idle": 0,
                "preferences": [{ "domain": 29, "enabled": true, "bias": 0 }]
            }]))
            .unwrap(),
        ));
        let mut host = CoreHost::resume(state).unwrap();
        let run = host.advance_continuous(41, &[]).unwrap();
        assert_eq!(run.failure, None);
        run.events
            .into_iter()
            .any(|event| matches!(event, CoreRunEvent::SocialReactions(_)))
    };
    assert!(reacts(0));
    assert!(!reacts(-20));
}
