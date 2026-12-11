use game_economy::{
    MissionObjective,
    core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, ExpeditionEventKind},
};
use game_economy_player::interval::Player;
use game_lots::Place;
use std::{path::Path, sync::Arc};

const COURIER: u64 = 1;
const RECEIVER: u64 = 2;

fn amount(state: &CoreHostSnapshot, person: u64, good: u32) -> u64 {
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
        .filter(|row| row.good == good)
        .map(|row| row.quantity)
        .sum()
}

#[test]
fn a_courier_can_eat_before_delivering_or_prioritize_the_delivery() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut host = game_economy_cli::core_scenario(
        &root.join("scenarios/economy-expedition-delivery-priority.toml"),
        &root,
    )
    .unwrap();
    let opening = host.snapshot();
    let good_id = |name: &str| {
        opening
            .core
            .physical
            .goods
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .id
    };
    let bread = good_id("bread");
    let timber = good_id("timber");
    let bread_portion = opening.core.physical.goods.iter().find(|row| row.id == bread)
        .unwrap().food.as_ref().unwrap().portion;
    let mut courier = Player::new(&mut host, COURIER).unwrap();
    courier
        .plan_expedition(
            2,
            10_000,
            Some(MissionObjective::Deliver {
                person: RECEIVER,
                good: timber,
                quantity: 3,
                delivered: 0,
            }),
        )
        .unwrap();
    assert!(
        courier
            .continue_expedition()
            .unwrap()
            .iter()
            .any(|event| { event.kind == ExpeditionEventKind::OutboundLeg })
    );
    assert_eq!(courier.advance(1001).unwrap().failure, None);
    assert_eq!(courier.view().unwrap().person.region, Some(2));

    let run = |workers, prioritize_delivery: bool, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut opening = host.snapshot();
                opening.core.people[0].controlled = false;
                opening.expeditions.as_mut().unwrap().itineraries[0].delivery_preference =
                    serde_json::from_value(serde_json::json!({"willing": true})).unwrap();
                if prioritize_delivery {
                    let choices = opening
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap();
                    let preferences = &mut Arc::make_mut(choices)[0].preferences;
                    preferences
                        .iter_mut()
                        .find(|row| row.domain == 46)
                        .unwrap()
                        .bias = 120;
                }

                let mut host = CoreHost::resume(opening).unwrap();
                let mut events = Vec::new();
                for &duration in parts {
                    let result = host.advance_continuous(duration, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    events.extend(result.events);
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let after_choice = host.snapshot();
                assert_eq!(
                    amount(&after_choice, COURIER, bread),
                    if prioritize_delivery { bread_portion } else { 0 }
                );
                assert_eq!(
                    amount(&after_choice, RECEIVER, timber),
                    if prioritize_delivery { 3 } else { 0 }
                );
                let outcome = |events: &[CoreRunEvent]| {
                    events.iter().any(|event| {
                        matches!(event, CoreRunEvent::Expeditions(rows) if rows.iter().any(|row| {
                            row.kind == ExpeditionEventKind::ObjectiveMet
                        }))
                    })
                };
                assert_eq!(outcome(&events), prioritize_delivery);
                let later = host.advance_continuous(1000, &[]).unwrap();
                assert_eq!(later.failure, None);
                assert_eq!(outcome(&later.events), !prioritize_delivery);
                assert_eq!(amount(&host.snapshot(), RECEIVER, timber), 3);
                (format!("{events:?}"), host.snapshot())
            })
    };

    assert_eq!(run(1, false, &[1001]), run(6, false, &[17, 500, 480, 4]));
    run(4, true, &[1001]);
}
