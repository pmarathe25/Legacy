use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_economy_player::interval::Player;
use game_lots::Place;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const SCENE: &str = r#"
seed = 17
tick_millis = 1000
decision_period_millis = 250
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
stock = {}

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = { timber = 1 }

[[people]]
id = 2
region = 1
health = 100
hunger = 0
controlled = true
willing_to_work = false
seek_meals = false
goods = { timber = 1 }

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = { timber = 1 }

[environment]
exposure_period_millis = 100

[[environment.regions]]
region = 1
damage = 0
shelter = 0
shelter_reduction = 0

[environment.thermal]
neutral_celsius = 20
coupling_millicelsius_per_degree = 1000
approach_millicelsius = 40000
tolerance_millicelsius = 0
injury_step_millicelsius = 20000
clothing_millicelsius_per_unit = 1000
wet_cooling_millicelsius = 0
drying_per_sample = 0
climates = [{ region = 1, ambient_celsius = -5, shelter_buffer_celsius = 5 }]

[[environment.hearths.fixtures]]
store = 1
fuel = "timber"
quantity = 1
burn_millis = 250
warmth_millicelsius = 20000

[[environment.hearths.fixtures]]
store = 2
fuel = "timber"
quantity = 1
burn_millis = 250
warmth_millicelsius = 20000

[[environment.hearths.choices]]
person = 1
store = 1
cold_at_or_below_celsius = -5

[[environment.hearths.choices]]
person = 3
store = 1
cold_at_or_below_celsius = -30

[[local_transport.stores]]
id = 1
region = 1
name = "Workshop"
capacity = 20

[[local_transport.stores]]
id = 2
region = 1
name = "Lodge"
capacity = 20

[local_transport.walking]
routes = []

[local_transport.walking.elapsed]
unit_millis = 1

[[local_transport.walking.positions]]
person = 1
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }

[[local_transport.walking.positions]]
person = 2
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 2 } }

[[local_transport.walking.positions]]
person = 3
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }
"#;

fn scene(config: &str) -> CoreHost {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-hearth-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, config).unwrap();
    let result = game_economy_cli::core_scenario(
        &path,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
    );
    std::fs::remove_file(path).unwrap();
    result.unwrap()
}

fn burns(host: &mut CoreHost, pieces: &[u64]) -> Vec<game_economy::FuelBurned> {
    pieces
        .iter()
        .flat_map(|&step| {
            let run = host.advance_continuous(step, &[]).unwrap();
            assert_eq!(run.failure, None);
            run.events
                .into_iter()
                .filter_map(|event| match event {
                    CoreRunEvent::HearthFuel(rows) => Some(rows),
                    _ => None,
                })
                .flatten()
        })
        .collect()
}

fn carried_units(host: &CoreHost, actor: u64) -> u64 {
    host.snapshot()
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|holder| holder.place == Place::Person(actor))
        .unwrap()
        .lots
        .iter()
        .map(|lot| lot.quantity)
        .sum()
}

#[test]
fn actual_fuel_only_warms_its_room_until_its_saved_deadline() {
    let case = |workers, pieces: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(SCENE);
                let events = burns(&mut host, &[150]);
                assert_eq!(events.len(), 1);
                assert_eq!(
                    (
                        events[0].actor,
                        events[0].store,
                        events[0].warm_until_millis
                    ),
                    (1, 1, 250)
                );
                assert_eq!(carried_units(&host, 1), 0);
                assert_eq!(carried_units(&host, 3), 1);
                let saved = host.snapshot();
                let thermal = saved
                    .environment
                    .as_ref()
                    .unwrap()
                    .thermal
                    .as_ref()
                    .unwrap();
                assert_eq!(thermal.body(1).unwrap().offset_millicelsius, 0);
                assert_eq!(thermal.body(3).unwrap().offset_millicelsius, 0);
                assert_eq!(thermal.body(2).unwrap().offset_millicelsius, -20_000);
                let bytes = serde_json::to_vec(&saved).unwrap();
                let mut host = CoreHost::resume(serde_json::from_slice(&bytes).unwrap()).unwrap();
                assert!(burns(&mut host, pieces).is_empty());
                let saved = host.snapshot();
                let thermal = saved
                    .environment
                    .as_ref()
                    .unwrap()
                    .thermal
                    .as_ref()
                    .unwrap();
                assert_eq!(thermal.body(1).unwrap().offset_millicelsius, -20_000);
                assert_eq!(thermal.body(3).unwrap().offset_millicelsius, -20_000);
                assert_eq!(carried_units(&host, 3), 1);
                saved
            })
    };
    assert_eq!(case(1, &[170]), case(6, &[23, 77, 70]));
}

#[test]
fn contenders_use_one_actual_fuel_item_and_people_can_choose_to_light_other_rooms() {
    let config = SCENE.replace(
        "cold_at_or_below_celsius = -30",
        "cold_at_or_below_celsius = -5",
    );
    let mut host = scene(&config);
    let mut player = Player::new(&mut host, 2).unwrap();
    assert!(player.fuel_hearth(1).is_err());
    assert_eq!(player.fuel_hearth(2).unwrap().quantity, 1);
    assert!(player.fuel_hearth(2).is_err());
    let events = burns(&mut host, &[101]);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].store, 1);
    assert_eq!(carried_units(&host, 1) + carried_units(&host, 3), 1);
    assert_eq!(carried_units(&host, 2), 0);
    let snapshot = host.snapshot();
    let thermal = snapshot
        .environment
        .as_ref()
        .unwrap()
        .thermal
        .as_ref()
        .unwrap();
    assert_eq!(thermal.body(2).unwrap().offset_millicelsius, 0);
}

#[test]
#[ignore = "manual hearth and thermal scaling benchmark"]
fn hearth_scaling() {
    use game_economy::{LocalEndpoint, LocalLocation, LocalPosition, LocalStore};
    use game_lots::Container;
    use std::hash::{Hash, Hasher};

    let count: u64 = std::env::var("LEGACY_HEARTH_PEOPLE")
        .ok()
        .map_or(20_000, |value| value.parse().unwrap());
    let contested = std::env::var_os("LEGACY_HEARTH_CONTEST").is_some();
    let heated = if contested { 1 } else { count };
    let mut scenario = scene(SCENE).snapshot();
    let mut person = scenario.core.people[0].clone();
    let mut original = scenario
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Person(1))
        .unwrap()
        .clone();
    let hearths = scenario
        .environment
        .as_mut()
        .unwrap()
        .hearths
        .as_mut()
        .unwrap();
    let mut fixture = hearths.fixtures[0].clone();
    let transport = scenario.local_transport.as_mut().unwrap();
    let walking = transport.walking.as_mut().unwrap();
    let cold_at_or_below_celsius = hearths.choices[0].cold_at_or_below_celsius;
    hearths.choices.clear();
    hearths.fixtures.clear();
    transport.stores.clear();
    walking.positions.clear();
    scenario.core.people.clear();
    scenario
        .core
        .physical
        .custody
        .containers
        .retain(|row| !matches!(row.place, Place::Person(_) | Place::Inventory(_)));
    for id in 1..=heated {
        fixture.store = id;
        hearths.fixtures.push(fixture.clone());
        transport.stores.push(LocalStore {
            id,
            region: 1,
            name: format!("Room {id}"),
            structure: None,
            ground_cache: None,
        });
        scenario
            .core
            .physical
            .custody
            .containers
            .push(Container::new(Place::Inventory(id), 20, vec![]).unwrap());
    }
    for id in 1..=count {
        let store = if contested { 1 } else { id };
        person.id = id;
        scenario.core.people.push(person.clone());
        original.place = Place::Person(id);
        scenario
            .core
            .physical
            .custody
            .containers
            .push(original.clone());
        walking.positions.push(LocalPosition {
            person: id,
            location: LocalLocation::At {
                region: 1,
                endpoint: LocalEndpoint::Store { id: store },
            },
        });
        hearths.choices.push(game_economy::HearthFuelChoice {
            person: id,
            store,
            cold_at_or_below_celsius,
        });
    }
    scenario
        .core
        .physical
        .custody
        .containers
        .sort_unstable_by_key(|row| row.place);
    let mut expected = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            pool.install(|| {
                let mut host = CoreHost::resume(scenario.clone()).unwrap();
                let start = std::time::Instant::now();
                let receipts = burns(&mut host, &[101]);
                times.push(start.elapsed());
                assert_eq!(receipts.len() as u64, heated);
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                serde_json::to_vec(&(host.snapshot(), receipts))
                    .unwrap()
                    .hash(&mut hash);
                assert_eq!(*expected.get_or_insert(hash.finish()), hash.finish());
            });
        }
        times.sort_unstable();
        println!(
            "workers={workers} people={count} heated={heated} contested={contested} elapsed={:.6} fingerprint={:016x}",
            times[1].as_secs_f64(),
            expected.unwrap()
        );
    }
}
