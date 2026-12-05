use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, RestitutionOutcome};
use game_economy_player::interval::Player;
use game_lots::Place;
use std::{path::Path, sync::Arc};

fn assessed_case(value: i64, payer_goods: u64, controlled: bool) -> CoreHostSnapshot {
    let scenario = format!(
        r#"
seed = 17
tick_millis = 1000
decision_period_millis = 250
social_period_millis = 100
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 50
starvation_damage = 1
max_health = 100
carrying_capacity = 20
max_work_hunger = 20

[[regions]]
id = 1
stock = {{}}

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = {controlled}
goods = {{ grain = {payer_goods} }}

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = {{ grain = 2 }}

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = {controlled}

[taking.restitution]
recommend = [{{ person = 3, valid_for_millis = 225, assessment_at_least = 4 }}]
respond = [{{ person = 1, value = {value} }}]

[dynamics.social]
participants = [{{ person = 1, willing = true }}, {{ person = 3, willing = true }}]
[dynamics.social.rules]
interval = 1
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10
"#
    );
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "legacy-restitution-{}-{time}.toml",
        std::process::id()
    ));
    std::fs::write(&path, scenario).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let loaded = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let mut host = loaded.unwrap();
    assert_eq!(host.advance_continuous(2000, &[]).unwrap().failure, None);
    let mut state = host.snapshot();
    let good = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|container| container.place == Place::Person(2))
        .unwrap()
        .lots[0]
        .good;
    let case = serde_json::from_value(serde_json::json!({
        "author": 2, "recipient": 3, "witness": 2,
        "account": {"actor": 1, "target": 2, "good": good, "quantity": 4, "observed_at": 0, "outcome": "transferred"},
        "created_at": 0, "expires_at": 10, "decision": "accepted", "decided_at": 1,
        "answer": {
            "report": {"speaker": 2, "recipient": 3, "actor": 1, "target": 2, "good": good,
                "quantity": 4, "observed_at": 0, "received_at": 2, "claimed_outcome": "transferred", "belief": "believes"},
            "matches_account": true, "assessment": 5,
        },
    })).unwrap();
    Arc::make_mut(&mut state.taking.as_mut().unwrap().complaints).push(case);
    state
}

fn balances(host: &CoreHost) -> (u64, u64) {
    let state = host.snapshot();
    let held = |person| {
        state
            .core
            .physical
            .custody
            .containers
            .iter()
            .find(|container| container.place == Place::Person(person))
            .map_or(0, |container| {
                container.lots.iter().map(|lot| lot.quantity).sum()
            })
    };
    (held(1), held(2))
}

#[test]
fn hearing_a_judgment_leaves_the_payment_to_the_person_and_their_custody() {
    let run = |workers, value, payer_goods, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = CoreHost::resume(assessed_case(value, payer_goods, false)).unwrap();
            let silence = host.advance_continuous(50, &[]).unwrap();
            assert_eq!(silence.failure, None);
            assert!(host.snapshot().taking.unwrap().restitution.heard.is_empty());
            let conversation = host.advance_continuous(51, &[]).unwrap();
            assert_eq!(conversation.failure, None);
            assert!(conversation.events.iter().any(|event| matches!(event, CoreRunEvent::Restitution(rows)
                if rows.len() == 1 && rows[0].outcome == RestitutionOutcome::Recommended && rows[0].at_millis == 2100)));
            assert_eq!(balances(&host), (payer_goods, 2));
            let saved = serde_json::to_vec(&host.snapshot()).unwrap();
            host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            let mut results = Vec::new();
            for &part in parts {
                let run = host.advance_continuous(part, &[]).unwrap();
                assert_eq!(run.failure, None);
                for event in run.events {
                    if let CoreRunEvent::Restitution(rows) = event {
                        results.extend(rows);
                    }
                }
            }
            let can_pay = value > 0 && payer_goods >= 4;
            assert_eq!(balances(&host), if can_pay { (payer_goods - 4, 6) } else { (payer_goods, 2) });
            assert_eq!(results.len(), usize::from(value > 0));
            if let Some(result) = results.first() {
                assert_eq!(result.at_millis, 2250);
                assert_eq!(result.outcome, if can_pay { RestitutionOutcome::Paid } else { RestitutionOutcome::Unavailable });
            }
            (host.snapshot(), results)
        })
    };
    assert_eq!(run(1, 10, 6, &[300]), run(6, 10, 6, &[49, 100, 151]));
    run(4, -10, 6, &[300]);
    run(4, 10, 2, &[300]);
}

#[test]
fn a_controlled_person_can_choose_to_pay_a_heard_recommendation_once() {
    let mut host = CoreHost::resume(assessed_case(-10, 6, true)).unwrap();
    let recommendation = Player::new(&mut host, 3)
        .unwrap()
        .recommend_restitution(100)
        .unwrap();
    assert_eq!(recommendation.outcome, RestitutionOutcome::Recommended);
    assert_eq!(balances(&host), (6, 2));
    let mut payer = Player::new(&mut host, 1).unwrap();
    assert_eq!(payer.restitution_requests().unwrap().len(), 1);
    assert_eq!(payer.advance(10).unwrap().failure, None);
    assert_eq!(
        payer.pay_restitution(3).unwrap().outcome,
        RestitutionOutcome::Paid
    );
    assert!(payer.pay_restitution(3).is_err());
    assert_eq!(balances(&host), (2, 6));
}

#[test]
fn two_voluntary_payments_compete_for_actual_recipient_capacity() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut opening = assessed_case(10, 6, true);
                let mut second_payer = opening.core.people[0].clone();
                second_payer.id = 4;
                let mut second_speaker = opening.core.people[2].clone();
                second_speaker.id = 5;
                opening.core.people.extend([second_payer, second_speaker]);
                let custody = &mut opening.core.physical.custody;
                let receiver = custody
                    .containers
                    .iter_mut()
                    .find(|container| container.place == Place::Person(2))
                    .unwrap();
                receiver.lots[0].quantity = 16;
                *receiver = game_lots::Container::with_footprints(
                    receiver.place,
                    receiver.capacity,
                    receiver.lots.clone(),
                    &custody.footprints,
                )
                .unwrap();
                let mut second_cargo = custody
                    .containers
                    .iter()
                    .find(|container| container.place == Place::Person(1))
                    .unwrap()
                    .clone();
                second_cargo.place = Place::Person(4);
                custody.containers.push(second_cargo);
                custody.containers.sort_unstable_by_key(|row| row.place);
                let taking = opening.taking.as_mut().unwrap();
                let mut case = serde_json::to_value(&taking.complaints[0]).unwrap();
                case["recipient"] = serde_json::json!(5);
                case["account"]["actor"] = serde_json::json!(4);
                case["answer"]["report"]["actor"] = serde_json::json!(4);
                case["answer"]["report"]["recipient"] = serde_json::json!(5);
                Arc::make_mut(&mut taking.complaints).push(serde_json::from_value(case).unwrap());
                let mut preference = taking.restitution.respond[0];
                preference.person = 4;
                Arc::make_mut(&mut taking.restitution.respond).push(preference);
                let mut host = CoreHost::resume(opening).unwrap();
                Player::new(&mut host, 3)
                    .unwrap()
                    .recommend_restitution(500)
                    .unwrap();
                Player::new(&mut host, 5)
                    .unwrap()
                    .recommend_restitution(500)
                    .unwrap();
                let mut after_speech = host.snapshot();
                after_speech.core.people[0].controlled = false;
                after_speech.core.people[3].controlled = false;
                host = CoreHost::resume(after_speech).unwrap();
                let advance = host.advance_continuous(275, &[]).unwrap();
                assert_eq!(advance.failure, None);
                let events = advance
                    .events
                    .into_iter()
                    .find_map(|event| match event {
                        CoreRunEvent::Restitution(events) => Some(events),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(events.len(), 2);
                assert_eq!(
                    events
                        .iter()
                        .filter(|row| row.outcome == RestitutionOutcome::Paid)
                        .count(),
                    1
                );
                let state = host.snapshot();
                let quantity = |person| {
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(person))
                        .unwrap()
                        .lots
                        .iter()
                        .map(|row| row.quantity)
                        .sum::<u64>()
                };
                assert_eq!(quantity(2), 20);
                assert_eq!(quantity(1) + quantity(4), 8);
                (state, events)
            })
    };
    assert_eq!(run(1), run(6));
}
