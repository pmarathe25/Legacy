use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn people_can_copy_a_machine_they_actually_choose_to_watch() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let source = std::fs::read_to_string(
        content.join("scenarios/economy-core-mechanical-watching.toml"),
    )
    .unwrap()
    .replace("\r\n", "\n")
    .replace(
        "tick_millis = 900000",
        "tick_millis = 900000\ndecision_period_millis = 100",
    )
    .replace(
        "{ id = 1004, good = \"tool\" }]",
        "{ id = 1004, good = \"tool\" }, { id = 1005, good = \"timber\" }, { id = 1006, good = \"tool\" }]",
    )
    .replace(
        "person = 2\ncapacity = 4\nretain = true",
        "person = 2\ncapacity = 4\nretain = true\ndesign = { witnessed_copy_value = 30 }",
    )
    .replace(
        "preferences = [{ domain = 14, enabled = true, bias = 10 }]",
        "preferences = [{ domain = 13, enabled = true, bias = 10 }, { domain = 14, enabled = true, bias = 10 }]",
    );
    let fixture =
        std::env::temp_dir().join(format!("legacy-watch-copy-{}.toml", std::process::id()));
    std::fs::write(&fixture, source).unwrap();
    let opened = game_economy_cli::core_scenario(&fixture, &content);
    std::fs::remove_file(fixture).unwrap();
    let opening = opened.unwrap().snapshot();

    let run = |workers, watch, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.mechanics.as_mut().unwrap().watch_policies[0].willing = watch;
                let mut host = CoreHost::resume(state).unwrap();
                let before = host.preview_mechanical_designs(&[2], &[]).unwrap();
                assert!(before.iter().all(|row| row.replica.is_none()));

                let first = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(first.failure, None);
                let saved = host.snapshot();
                assert_eq!(
                    saved.mechanics.as_ref().unwrap().memories[1]
                        .witnessed
                        .len(),
                    usize::from(watch),
                );
                let mut host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                let mut copies = Vec::new();
                for &duration in partitions {
                    let advanced = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        if let CoreRunEvent::MechanicalAssemblies(rows) = event {
                            copies.extend(rows.into_iter().filter(|row| row.copied_from.is_some()));
                        }
                    }
                }
                assert_eq!(copies.len(), usize::from(watch));
                if watch {
                    let copy = copies[0];
                    assert!(copy.accepted);
                    assert_eq!(
                        (copy.actor, copy.copied_from, copy.at_millis),
                        (2, Some(1), Some(100))
                    );
                    let state = host.snapshot();
                    assert!(
                        state.mechanics.as_ref().unwrap().memories[1]
                            .observations
                            .is_empty()
                    );
                    let model = state
                        .mechanics
                        .as_ref()
                        .unwrap()
                        .world
                        .apparatus
                        .iter()
                        .find(|row| row.id == copy.apparatus)
                        .unwrap();
                    assert_eq!(model.parts[0].id, 1005);
                    assert_eq!(model.parts[1].parent, Some(1005));
                    assert_eq!(model.parts[1].id, 1006);
                }
                (host.snapshot(), copies)
            })
    };
    assert_eq!(run(1, true, &[100]), run(6, true, &[37, 63]));
    run(4, false, &[100]);
}
