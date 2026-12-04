use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn a_hungry_person_can_eat_meet_or_choose_to_yield_to_pressure() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-meeting-activity-choice.toml");
    let opening = game_economy_cli::core_scenario(&scenario, &content)
        .unwrap()
        .snapshot();
    let run = |workers, quantum, fear, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.core.physical.tick_millis = quantum;
                state.opinions.as_mut().unwrap().records[0].fear = fear;
                let mut host = CoreHost::resume(state).unwrap();
                let mut meetings = Vec::new();
                let mut social_choices = Vec::new();
                for &elapsed in chunks {
                    let advance = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(advance.failure, None);
                    for event in advance.events {
                        match event {
                            CoreRunEvent::ElapsedEncounters {
                                at_millis,
                                meetings: rows,
                                ..
                            } => {
                                meetings.extend(
                                    rows.into_iter()
                                        .map(|row| (at_millis, row.a, row.b, row.pressured)),
                                );
                            }
                            CoreRunEvent::PersonalChoices(events) => {
                                social_choices.extend(events.into_iter().filter_map(|row| {
                                    let key = row.key.filter(|key| key.domain == 29)?;
                                    assert_eq!(row.outcome, CoreChoiceOutcome::Accepted);
                                    Some((row.actor, key.action))
                                }));
                            }
                            _ => (),
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                let hunger: Vec<_> = host
                    .snapshot()
                    .core
                    .people
                    .iter()
                    .map(|row| row.hunger)
                    .collect();
                (meetings, social_choices, hunger)
            })
    };
    let voluntary = (
        vec![(83, 3, 4, None)],
        vec![(3, 4), (4, 3)],
        vec![24, 24, 84, 84],
    );
    assert_eq!(run(1, 37, 0, &[84]), voluntary);
    assert_eq!(run(6, 119, 5, &[33, 50, 1]), voluntary);
    let pressured = (
        vec![(83, 1, 2, Some(1)), (83, 3, 4, None)],
        vec![(1, 2), (2, 1), (3, 4), (4, 3)],
        vec![84, 84, 84, 84],
    );
    assert_eq!(run(1, 37, 100, &[84]), pressured);
    assert_eq!(run(6, 119, 100, &[17, 24, 42, 1]), pressured);
}
