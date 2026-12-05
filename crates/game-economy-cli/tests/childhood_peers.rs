use game_economy::core_interval::{CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn actual_childhood_meetings_produce_individual_familiarity() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-childhood-peers.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    let run = |workers, spans: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut remembered = Vec::new();
                for &span in spans {
                    let advance = host.advance_continuous(span, &[]).unwrap();
                    assert_eq!(advance.failure, None);
                    for event in advance.events {
                        if let CoreRunEvent::PeerRecognitions(rows) = event {
                            remembered.extend(
                                rows.into_iter()
                                    .map(|row| (row.at_millis, row.child, row.peer)),
                            );
                        }
                    }
                    let save = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&save).unwrap()).unwrap();
                }
                assert_eq!(remembered, [(200, 1, 2)]);
                let state = host.snapshot();
                let familiarity = state.family.as_ref().unwrap().familiarity.as_ref().unwrap();
                let peers = familiarity.peers.as_ref().unwrap();
                assert!(peers.recognizes(1, 2));
                assert!(!peers.recognizes(2, 1));
                assert!(!peers.recognizes(3, 4));
                assert!(!familiarity.recognizes(1, 2));
                state
            })
    };
    assert_eq!(run(1, &[301]), run(6, &[0, 101, 51, 149]));
}

#[test]
fn the_same_childhood_meetings_can_increase_or_reduce_adult_attraction() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-childhood-peers.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    for weight in [-10, 0, 10] {
        let mut state = opening.clone();
        state.family.as_mut().unwrap().members[0]
            .mate_preference
            .as_mut()
            .unwrap()
            .childhood_peer_weight = weight;
        let mut host = CoreHost::resume(state).unwrap();
        assert_eq!(host.advance_continuous(10_401, &[]).unwrap().failure, None);
        let state = host.snapshot();
        let family = state.family.as_ref().unwrap();
        assert_eq!(family.members[0].partner, (weight > 0).then_some(2));
        assert!(
            family
                .familiarity
                .as_ref()
                .unwrap()
                .peers
                .as_ref()
                .unwrap()
                .recognizes(1, 2)
        );
    }
}
