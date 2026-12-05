use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use game_lots::Place;
use std::path::Path;

#[test]
fn destruction_and_recovery_follow_separate_personal_decisions() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-chosen-site-changes.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let run = |workers, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                assert_eq!(host.build_controlled_site(5, 1).unwrap(), Some(1));
                let mut demolished = Vec::new();
                let mut recovered = Vec::new();
                let mut choices = Vec::new();
                for &duration in partitions {
                    let advanced = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(advanced.failure, None);
                    for event in advanced.events {
                        match event {
                            CoreRunEvent::SiteChanges { at_millis, changes } => {
                                demolished.extend(
                                    changes
                                        .demolished
                                        .into_iter()
                                        .map(|row| (at_millis, row.site, row.destroyed)),
                                );
                                recovered.extend(changes.salvaged.into_iter().map(|row| {
                                    (at_millis, row.person, row.site, row.quantity, row.recovered)
                                }));
                            }
                            CoreRunEvent::PersonalChoices(events) => {
                                choices.extend(events.into_iter().filter(|row| {
                                    row.key.is_some_and(|key| matches!(key.domain, 37 | 38))
                                }))
                            }
                            _ => (),
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(demolished, [(0, 1, true), (0, 1, false)]);
                assert_eq!(recovered, [(100, 3, 1, 1, true)]);
                assert_eq!(choices.len(), 3);
                assert_eq!(
                    choices
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Accepted)
                        .count(),
                    2
                );
                assert_eq!(
                    choices
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Denied)
                        .count(),
                    1
                );
                let state = host.snapshot();
                assert!(state.sites.as_ref().unwrap().facilities.sites.is_empty());
                assert!(state.construction.as_ref().unwrap().materials.is_empty());
                let containers = &state.core.physical.custody.containers;
                let used = |person| {
                    containers
                        .iter()
                        .find(|row| row.place == Place::Person(person))
                        .unwrap()
                        .used
                };
                assert_eq!((used(3), used(4)), (1, 0));
                (state, choices)
            })
    };
    assert_eq!(run(1, &[101]), run(6, &[0, 70, 30, 1]));
}
