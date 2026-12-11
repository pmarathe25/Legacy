use game_economy::{
    core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent},
    craft_inquiry::{Event, Evidence, Outcome},
};
use game_lots::{Movement, Place, Transaction};
use std::{path::Path, sync::Arc};

const DECISION: u64 = 900_000;
const END: u64 = 12 * DECISION + 1;

fn opening() -> CoreHostSnapshot {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut host = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-craft-inquiry.toml"),
        &content,
    )
    .unwrap();

    let result = host.write_texts_autonomously(&[]).unwrap();
    assert_eq!(result.items.len(), 2);
    assert_eq!(host.advance_continuous(1, &[1]).unwrap().failure, None);
    let written = host.snapshot();
    let page_good = written
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "written-page")
        .unwrap()
        .id;
    let pages = &written.writing.as_ref().unwrap().pages;
    let transfers = pages
        .iter()
        .map(|page| Movement {
            id: page.item,
            from: Place::Person(page.author),
            to: Some(Place::Person(1)),
            item: Some(page.item),
            good: page_good,
            quantity: 1,
            batch: None,
        })
        .collect();
    let receipt = host
        .transfer_goods(&[Transaction {
            id: 1,
            movements: transfers,
            creations: vec![],
        }])
        .unwrap();
    assert!(receipt.transactions[0].accepted);
    assert_eq!(host.read_texts_autonomously(&[]).unwrap().items.len(), 1);
    assert_eq!(host.read_texts_autonomously(&[]).unwrap().items.len(), 1);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.writing.as_ref().unwrap().text_memories.len(), 2);
    snapshot
}

#[derive(Clone, Copy, Debug)]
enum Response {
    Advice,
    Consult,
    Leave,
    Substitute,
    UnavailableText,
    UnreadableText,
    Refusal,
}

fn run(opening: &CoreHostSnapshot, response: Response, reload: bool) -> (Vec<Event>, Vec<u8>) {
    let mut snapshot = opening.clone();
    let substitute = matches!(response, Response::Substitute);
    let target = if substitute {
        "mill-grain"
    } else {
        "mix-mortar"
    };
    let recipe_id = |name: &str| {
        opening
            .core
            .physical
            .recipes
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .id
    };
    let goal_id = recipe_id(target);
    let goals = snapshot.goals.as_mut().unwrap();
    for goal in &mut goals.people {
        goal.enabled = goal.recipe == goal_id;
    }
    let policy = &mut Arc::make_mut(goals.investigation.as_mut().unwrap()).people[0];
    match response {
        Response::Advice => {}
        Response::Consult
        | Response::Substitute
        | Response::UnavailableText
        | Response::UnreadableText => policy.consult = Some(20),
        Response::Leave => policy.reconsider = Some(20),
        Response::Refusal => policy.consult = None,
    }
    if matches!(response, Response::Refusal) {
        snapshot
            .skills
            .as_mut()
            .unwrap()
            .owner
            .recipe_knowledge
            .as_mut()
            .unwrap()
            .minds[1]
            .willing_to_share = false;
    }
    if matches!(response, Response::UnreadableText) {
        let writing = snapshot.writing.as_mut().unwrap();
        Arc::make_mut(&mut writing.literacy)
            .iter_mut()
            .find(|row| row.person == 1)
            .unwrap()
            .read = false;
        assert_eq!(writing.text_memories.len(), 2);
    }
    let mut host = CoreHost::resume(snapshot).unwrap();
    if matches!(response, Response::UnavailableText) {
        let world = host.snapshot();
        let writing = world.writing.as_ref().unwrap();
        let page = writing
            .pages
            .iter()
            .find(|page| {
                page.text
                    .as_deref()
                    .is_some_and(|text| text.contains("limestone"))
            })
            .unwrap();
        let good = world
            .core
            .physical
            .goods
            .iter()
            .find(|good| good.name == "written-page")
            .unwrap()
            .id;
        let receipt = host
            .transfer_goods(&[Transaction {
                id: 2,
                movements: vec![Movement {
                    id: 1,
                    from: Place::Person(1),
                    to: Some(Place::Person(3)),
                    good,
                    quantity: 1,
                    item: Some(page.item),
                    batch: None,
                }],
                creations: vec![],
            }])
            .unwrap();
        assert!(receipt.transactions[0].accepted);
        assert_eq!(host.snapshot().writing.unwrap().text_memories.len(), 2);
    }
    let parts = if reload {
        vec![DECISION + 17, DECISION - 11, END - 2 * DECISION - 6]
    } else {
        vec![END]
    };
    let mut events = Vec::new();
    for (index, elapsed) in parts.into_iter().enumerate() {
        let run = host.advance_continuous(elapsed, &[]).unwrap();
        assert_eq!(run.failure, None);
        events.extend(
            run.events
                .into_iter()
                .filter_map(|event| match event {
                    CoreRunEvent::CraftInquiry(events) => Some(events),
                    _ => None,
                })
                .flatten(),
        );
        if reload {
            let checkpoint = host.snapshot();
            if index == 0
                && matches!(
                    response,
                    Response::Advice
                        | Response::UnavailableText
                        | Response::UnreadableText
                        | Response::Refusal
                )
            {
                let pending = checkpoint
                    .goals
                    .as_ref()
                    .unwrap()
                    .investigation
                    .as_ref()
                    .unwrap()
                    .attempt(1, goal_id)
                    .unwrap();
                assert!(matches!(pending.outcome, Outcome::Asked { peer: 2, .. }));
            }
            let bytes = serde_json::to_vec(&checkpoint).unwrap();
            host = CoreHost::resume(serde_json::from_slice(&bytes).unwrap()).unwrap();
        }
    }
    let state = host.snapshot();
    let outcomes: Vec<_> = events.iter().map(|event| event.attempt.outcome).collect();
    let expected_plan = if substitute {
        recipe_id("mill-barley")
    } else {
        recipe_id("burn-lime")
    };
    let asked = |outcome| matches!(outcome, Outcome::Asked { peer: 2, .. });
    let received_advice = |outcome| {
        matches!(outcome, Outcome::Learned { evidence: Evidence::Advice { peer: 2 }, plan }
        if plan.recipe == expected_plan && plan.substitutes == substitute)
    };
    match response {
        Response::Advice | Response::UnavailableText | Response::UnreadableText => {
            assert_eq!(outcomes.len(), 2, "{outcomes:?}");
            assert!(
                asked(outcomes[0]) && received_advice(outcomes[1]),
                "{outcomes:?}"
            );
            assert!(events[1].at_millis > events[0].at_millis);
        }
        Response::Consult | Response::Substitute => {
            assert!(
                matches!(outcomes.as_slice(), [Outcome::Learned { evidence: Evidence::Text { .. }, plan }]
                if plan.recipe == expected_plan && plan.substitutes == substitute),
                "{outcomes:?}"
            );
        }
        Response::Leave => assert_eq!(outcomes, [Outcome::Reconsidered]),
        Response::Refusal => {
            assert!(asked(outcomes[0]));
            assert_eq!(outcomes[1..], [Outcome::Unanswered, Outcome::Reconsidered]);
        }
    }
    let goal = state
        .goals
        .as_ref()
        .unwrap()
        .people
        .iter()
        .find(|goal| goal.recipe == goal_id)
        .unwrap();
    let completed = !matches!(response, Response::Leave | Response::Refusal);
    let knowledge = state
        .skills
        .as_ref()
        .unwrap()
        .owner
        .recipe_knowledge
        .as_ref()
        .unwrap();
    assert_eq!(knowledge.knows(1, expected_plan), completed);
    assert_eq!(
        (goal.progress, goal.enabled),
        (u64::from(completed), completed)
    );
    let product = if substitute { "flour" } else { "mortar" };
    let good = state
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == product)
        .unwrap()
        .id;
    let amount: u64 = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .filter(|row| row.place == Place::Stock { region: 1, good })
        .flat_map(|row| &row.lots)
        .map(|lot| lot.quantity)
        .sum();
    let expected_amount = if substitute { 16 } else { 10 };
    assert_eq!(amount, if completed { expected_amount } else { 0 });
    (events, serde_json::to_vec(&state).unwrap())
}

#[test]
fn a_missing_component_prompts_personal_inquiry_or_reconsideration() {
    let opening = opening();
    let pool = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
    };
    let serial = pool(1);
    let parallel = pool(4);
    for response in [
        Response::Advice,
        Response::Consult,
        Response::Leave,
        Response::Substitute,
        Response::UnavailableText,
        Response::UnreadableText,
        Response::Refusal,
    ] {
        assert_eq!(
            serial.install(|| run(&opening, response, false)),
            parallel.install(|| run(&opening, response, true)),
            "{response:?}"
        );
    }
}
