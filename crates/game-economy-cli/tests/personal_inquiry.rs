use game_economy::{
    LocalEndpoint, LocalWalkOutcome,
    core_interval::{CoreHost, CoreRunEvent},
    personal_inquiry::{Value, book::Outcome},
};
use std::{path::Path, sync::Arc};

#[test]
fn actual_visits_can_prompt_a_question_and_the_listener_decides_whether_to_keep_the_claim() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut host = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-personal-inquiry.toml"),
        &content,
    )
    .unwrap();
    let warm = LocalEndpoint::Store { id: 50 };
    let cold = LocalEndpoint::Store { id: 51 };

    for (person, target) in [(1, warm), (1, LocalEndpoint::Stock)] {
        assert_eq!(
            host.walk_controlled(person, target).unwrap(),
            LocalWalkOutcome::Progressed
        );
        assert_eq!(host.advance_continuous(23, &[]).unwrap().failure, None);
    }
    for person in [1, 2] {
        assert_eq!(
            host.walk_controlled(person, cold).unwrap(),
            LocalWalkOutcome::Progressed
        );
    }
    assert_eq!(host.advance_continuous(23, &[]).unwrap().failure, None);
    let mut opening = host.snapshot();
    let notebooks = &opening
        .social
        .as_ref()
        .unwrap()
        .personal_inquiry
        .as_ref()
        .unwrap()
        .0;
    assert_eq!(
        notebooks[0]
            .observations
            .iter()
            .map(|row| row.value)
            .collect::<Vec<_>>(),
        [Value::Quantity(20), Value::Quantity(4)]
    );
    assert_eq!(notebooks[0].contrast.unwrap().difference, 16);
    assert_eq!(notebooks[1].observations[0].value, Value::Quantity(4));
    for person in &mut opening.core.people {
        person.controlled = false;
    }

    let run = |workers, interested: bool, accepts: bool, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                let book = &mut Arc::make_mut(
                    state
                        .social
                        .as_mut()
                        .unwrap()
                        .personal_inquiry
                        .as_mut()
                        .unwrap(),
                )
                .0[0];
                if !interested {
                    book.inquiry.as_mut().unwrap().value = 0;
                }
                book.reception.as_mut().unwrap().willing = accepts;
                let mut host = CoreHost::resume(state).unwrap();
                let mut events = Vec::new();
                for &duration in parts {
                    let report = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(report.failure, None);
                    events.extend(
                        report
                            .events
                            .into_iter()
                            .filter_map(|event| {
                                if let CoreRunEvent::PersonalInquiry(rows) = event {
                                    Some(rows)
                                } else {
                                    None
                                }
                            })
                            .flatten(),
                    );
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                if interested {
                    assert_eq!(events.len(), 2, "{events:?}");
                    assert_eq!(events[0].outcome, Outcome::Asked);
                    assert!(events[0].at_millis < events[1].at_millis);
                    assert!(
                        matches!(events[1].outcome, Outcome::Stated { claim, retained }
                    if claim.value == Value::Quantity(12) && retained == accepts
                        && claim.source.unwrap().witness == 2)
                    );
                } else {
                    assert!(events.is_empty());
                }
                let state = host.snapshot();
                let books = &state
                    .social
                    .as_ref()
                    .unwrap()
                    .personal_inquiry
                    .as_ref()
                    .unwrap()
                    .0;
                assert_eq!(books[0].claims.len(), usize::from(interested && accepts));
                assert_eq!(books[0].observations[1].value, Value::Quantity(4));
                (events, state)
            })
    };
    assert_eq!(
        run(1, true, true, &[132]),
        run(6, true, true, &[32, 17, 83])
    );
    run(4, true, false, &[132]);
    run(4, false, true, &[132]);
}
