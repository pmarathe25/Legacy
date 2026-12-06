use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, FoodTripReceipt};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn opening(food: u64, known_open_road: bool, from_store: bool) -> CoreHostSnapshot {
    opening_with_store_meal(food, known_open_road, from_store, false)
}

fn opening_with_store_meal(
    food: u64,
    known_open_road: bool,
    from_store: bool,
    with_meal: bool,
) -> CoreHostSnapshot {
    let mut scenario = format!(
        r#"
seed = 29
tick_millis = 1000
decision_period_millis = 250
stock_capacity = 100
food_relief_divisor = 20
travel_unit_millis = 200
on_site_meals = true
personal_route_planning = {known_open_road}

[travel_pace]
full_load_additional_per_thousand = 1000

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 30
starvation_damage = 1
max_health = 100
carrying_capacity = 20
max_work_hunger = 20

[[regions]]
id = 1
stock = {{}}

[[regions]]
id = 2
stock = {{ grain = {food} }}

[[routes]]
source = 1
destination = 2
ticks = 1

[[routes]]
source = 2
destination = 1
ticks = 1

[[people]]
id = 1
region = 1
health = 100
hunger = 12
willing_to_work = false
seek_meals = true
goods = {{ timber = 10 }}

[[people]]
id = 2
region = 1
health = 100
hunger = 12
willing_to_work = false
seek_meals = true

[knowledge]
max_records = 4
minds = [{{ person = 1 }}, {{ person = 2 }}]

[food_search]
min_hunger = 5
min_report_food = 1
retry_millis = 250
max_report_age_millis = 10000
people = [{{ person = 1, enabled = true }}, {{ person = 2, enabled = true }}]

[[food_search.travel_choices]]
person = 1
time_unit_millis = 100
food_weight = 1
duration_cost = 1
frontier = {{ min_hunger = 10, value = 7, hunger_weight = 1 }}

[[food_search.travel_choices]]
person = 2
time_unit_millis = 100
food_weight = 1
duration_cost = 1
frontier = {{ min_hunger = 10, value = -5 }}
"#
    );
    if known_open_road {
        scenario.push_str(
            r#"
[[route_observations]]
person = 1
source = 1
destination = 2
open = true
observed_at = 0
estimated_ticks = 1
"#,
        );
    }
    if from_store {
        scenario.push_str(
            r#"
[local_transport]
[[local_transport.stores]]
id = 1
region = 1
name = "Empty food store"
capacity = 50

[local_transport.walking.elapsed]
unit_millis = 50

[[local_transport.walking.routes]]
region = 1
from = { kind = "store", id = 1 }
to = { kind = "stock" }
ticks = 1

[[local_transport.walking.positions]]
person = 1
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }
"#,
        );
    }
    if with_meal {
        scenario = scenario.replace("[local_transport]\n", "[local_transport]\nstore_meals = [{ person = 1, store = 1, willing = true }, { person = 2, store = 1, willing = false }]\n");
        scenario = scenario.replace("capacity = 50\n", "capacity = 50\ngoods = { grain = 10 }\n");
        scenario.push_str(
            r#"
[[local_transport.walking.positions]]
person = 2
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }
"#,
        );
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-food-frontier-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, scenario).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    host.unwrap().snapshot()
}

fn advance(host: &mut CoreHost, millis: u64) -> Vec<(u128, FoodTripReceipt)> {
    let run = host.advance_continuous(millis, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .flat_map(|event| match event {
            CoreRunEvent::ChosenFoodDepartures { at_millis, events } => {
                events.into_iter().map(|row| (at_millis, row)).collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn people_can_explore_a_known_road_without_peeking_at_food_there() {
    let mut sent = None;
    for food in [1, 80] {
        let mut host = CoreHost::resume(opening(food, false, false)).unwrap();
        let events = advance(&mut host, 125);
        assert_eq!(events.len(), 1);
        let (now, receipt) = &events[0];
        assert_eq!(
            (
                *now,
                receipt.trip.person,
                receipt.trip.source,
                receipt.trip.destination
            ),
            (0, 1, 1, 2)
        );
        assert!(receipt.departed && receipt.trip.frontier && receipt.trip.evidence.is_none());
        if let Some(sent) = &sent {
            assert_eq!(&events, sent);
        }
        sent = Some(events);
        let opening_road = host.snapshot().core.travel.unwrap();
        assert_eq!(
            opening_road.journeys[0].paced_unit_millis.unwrap().get(),
            300
        );
        assert_eq!(host.snapshot().core.people[1].region, Some(1));
    }
}

#[test]
fn a_scout_can_walk_to_stock_then_travel_and_eat_across_reloads() {
    let opening = opening(80, true, true);
    let mut previous = None;
    for (workers, steps) in [(1, vec![1175]), (6, vec![41, 220, 173, 741])] {
        let (state, receipts) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut receipts = Vec::new();
                for step in steps {
                    receipts.extend(advance(&mut host, step));
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                (host.snapshot(), receipts)
            });
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].0, 250);
        assert!(receipts[0].1.departed && receipts[0].1.trip.frontier);
        assert_eq!(state.core.people[0].region, Some(2));
        assert!(
            state.core.people[0].hunger < 12,
            "scout at known food still has hunger {}",
            state.core.people[0].hunger
        );
        assert_eq!(state.core.people[1].region, Some(1));
        let current = (serde_json::to_vec(&state).unwrap(), receipts);
        if let Some(previous) = &previous {
            assert_eq!(&current, previous);
        }
        previous = Some(current);
    }
}

#[test]
fn a_person_can_eat_at_a_store_while_a_neighbor_declines() {
    let opening = opening_with_store_meal(80, true, true, true);
    let mut host = CoreHost::resume(opening).unwrap();
    let run = host.advance_continuous(125, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(
        run.events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::StoreMeals(rows)
        if rows.len() == 1 && rows[0].person == 1 && rows[0].store == 1 && rows[0].quantity == 10))
    );
    let state = host.snapshot();
    let inventory = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == game_lots::Place::Inventory(1))
        .unwrap();
    assert!(inventory.lots.is_empty());
    assert!(state.core.people[0].hunger < 12);
    assert_eq!(state.core.people[1].hunger, 12);
}

#[test]
fn a_single_stored_portion_is_consumed_once_across_worker_counts() {
    let mut opening = opening_with_store_meal(80, true, true, true);
    opening.local_transport.as_mut().unwrap().store_meals[1].willing = true;
    let mut previous = None;
    for workers in [1, 6] {
        let result = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let run = host.advance_continuous(125, &[]).unwrap();
                assert_eq!(run.failure, None);
                let meals: Vec<_> = run
                    .events
                    .into_iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::StoreMeals(meals) => Some(meals),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert_eq!(meals.len(), 1);
                let state = host.snapshot();
                assert_eq!(
                    state
                        .core
                        .people
                        .iter()
                        .filter(|row| row.hunger < 12)
                        .count(),
                    1
                );
                (serde_json::to_vec(&state).unwrap(), meals)
            });
        if let Some(previous) = &previous {
            assert_eq!(&result, previous);
        }
        previous = Some(result);
    }
}

#[test]
fn a_player_can_choose_a_portion_from_the_store_they_are_visiting() {
    let mut opening = opening_with_store_meal(80, true, true, true);
    opening.core.people[0].controlled = true;
    let grain = opening
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == game_lots::Place::Inventory(1))
        .unwrap()
        .lots[0]
        .good;
    let mut host = CoreHost::resume(opening).unwrap();
    let mut player = game_economy_player::interval::Player::new(&mut host, 1).unwrap();
    assert!(player.eat_at_store(2, grain).is_err());
    assert!(player.eat_at_store(1, grain).unwrap());
    assert!(!player.eat_at_store(1, grain).unwrap());
}
