use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, GroundCacheEvent};
use game_economy_player::interval::Player;
use game_lots::Place;
use std::{
    num::NonZeroU64,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn opening(people: u64, controlled: bool) -> CoreHostSnapshot {
    scenario_opening(people, controlled, false)
}

fn scenario_opening(people: u64, controlled: bool, ranked_carry: bool) -> CoreHostSnapshot {
    use std::fmt::Write as _;
    let mut scenario = r#"
seed = 17
tick_millis = 1000
decision_period_millis = 250
stock_capacity = 100
food_relief_divisor = 20
travel_unit_millis = 200

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 50
starvation_damage = 1
max_health = 100
carrying_capacity = 30
max_work_hunger = 20

[[regions]]
id = 1
stock = {}

[[regions]]
id = 2
stock = {}

[[routes]]
source = 1
destination = 2
ticks = 1

[[routes]]
source = 2
destination = 1
ticks = 1

[local_transport]
"#
    .to_owned();
    for id in 1..=people {
        writeln!(
            scenario,
            r#"
[[people]]
id = {id}
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = {controlled}
goods = {{ grain = 15, timber = 12 }}

[[local_transport.cache_preferences]]
person = {id}
willing = {}
desired_free_space = 10
capacity = {}
keep_food_portions = 2
"#,
            id % 3 != 2,
            if id % 3 == 0 { 6 } else { 12 }
        )
        .unwrap();
    }
    if ranked_carry {
        scenario.push_str(
            r#"
[[local_transport.stores]]
id = 1
region = 1
name = "Timber store"
capacity = 30

[[local_transport.policies]]
person = 2
region = 1
source = { kind = "person" }
destination = { kind = "store", id = 1 }
good = "timber"
quantity = 2
willing = true

[[personal_choices]]
id = 2
idle = 0
preferences = [{ domain = 2, enabled = true, bias = 10 }]
"#,
        );
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-ground-cache-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, scenario).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    host.unwrap().snapshot()
}

fn advance(host: &mut CoreHost, millis: u64) -> Vec<GroundCacheEvent> {
    let run = host.advance_continuous(millis, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::GroundCaches(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

fn goods(state: &CoreHostSnapshot, place: Place) -> Vec<(u32, u64)> {
    state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == place)
        .unwrap()
        .lots
        .iter()
        .map(|lot| (lot.good, lot.quantity))
        .collect()
}

fn reload(host: &CoreHost) -> CoreHost {
    CoreHost::resume(
        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap()).unwrap(),
    )
    .unwrap()
}

#[test]
fn personal_choices_can_leave_real_surplus_keep_food_or_do_nothing() {
    let opening = opening(3, false);
    let initial = goods(&opening, Place::Person(1));
    let timber = initial.iter().find(|row| row.1 == 12).unwrap().0;
    let grain = initial.iter().find(|row| row.1 == 15).unwrap().0;
    let mut previous = None;
    for (workers, steps) in [(1, vec![610]), (6, vec![125, 270, 215])] {
        let (state, receipts) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut receipts = Vec::new();
                for step in steps {
                    receipts.extend(advance(&mut host, step));
                    host = reload(&host);
                }
                (host.snapshot(), receipts)
            });
        assert_eq!(receipts.len(), 1);
        let row = &receipts[0];
        assert_eq!(
            (row.person, row.region, row.at_millis, row.created),
            (1, 1, 0, true)
        );
        assert_eq!(
            goods(&state, Place::Inventory(row.store)),
            vec![(timber, 7)]
        );
        assert_eq!(goods(&state, Place::Person(1)), [(grain, 15), (timber, 5)]);
        assert_eq!(goods(&state, Place::Person(2)), initial);
        assert_eq!(goods(&state, Place::Person(3)), initial);
        let current = (serde_json::to_vec(&state).unwrap(), receipts);
        if let Some(previous) = &previous {
            assert_eq!(&current, previous);
        }
        previous = Some(current);
    }
}

#[test]
fn a_player_can_use_a_cache_again_only_from_the_right_place() {
    let opening = opening(1, true);
    let timber = goods(&opening, Place::Person(1))
        .into_iter()
        .find(|row| row.1 == 12)
        .unwrap()
        .0;
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 100);
    let target = NonZeroU64::new(10).unwrap();
    let capacity = NonZeroU64::new(12).unwrap();
    let mut player = Player::new(&mut host, 1).unwrap();
    let store = player
        .cache_surplus(target, capacity, 2)
        .unwrap()
        .unwrap()
        .store;
    assert!(
        player
            .stores()
            .unwrap()
            .iter()
            .any(|row| row.id == store && row.reachable)
    );
    assert!(player.carry_store(store, timber, 2, false).unwrap());
    let replacement = player.cache_surplus(target, capacity, 2).unwrap().unwrap();
    assert_eq!(replacement.store, store);
    assert!(!replacement.created);
    host = reload(&host);
    let mut player = Player::new(&mut host, 1).unwrap();
    assert!(player.depart(2).unwrap());
    assert!(player.carry_store(store, timber, 2, false).is_err());
    advance(&mut host, 200);
    let state = host.snapshot();
    assert_eq!(state.core.people[0].region, Some(2));
    assert!(
        Player::new(&mut host, 1)
            .unwrap()
            .carry_store(store, timber, 2, false)
            .is_err()
    );
    assert_eq!(goods(&state, Place::Inventory(store)), vec![(timber, 7)]);
}

#[test]
fn ranked_carrying_leaves_the_cache_review_reachable() {
    let mut host = CoreHost::resume(scenario_opening(2, false, true)).unwrap();
    let events = advance(&mut host, 125);
    let snapshot = host.snapshot();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].person, 1);
    assert_eq!(goods(&snapshot, Place::Inventory(1))[0].1, 2);
    assert_eq!(goods(&snapshot, Place::Inventory(events[0].store))[0].1, 7);
}

#[test]
#[ignore = "parallel scaling fixture with thousands of personal packs in one region"]
fn measure_surplus_and_cache_creation() {
    use std::{
        collections::hash_map::DefaultHasher,
        hash::{Hash, Hasher},
        time::Instant,
    };

    let original = opening(6000, false);
    let mut identical = None;
    for workers in [1, 2, 4, 6] {
        let (ms, hash, count) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(original.clone()).unwrap();
                let time = Instant::now();
                let events = advance(&mut host, 125);
                let elapsed = time.elapsed();
                let mut hash = DefaultHasher::new();
                serde_json::to_vec(&host.snapshot())
                    .unwrap()
                    .hash(&mut hash);
                serde_json::to_vec(&events).unwrap().hash(&mut hash);
                (elapsed.as_secs_f64() * 1000.0, hash.finish(), events.len())
            });
        assert_eq!(count, 2000);
        assert_eq!(hash, *identical.get_or_insert(hash));
        println!(
            "workers={workers} time_ms={ms:.2} populated_caches={count} fingerprint={hash:016x}"
        );
    }
}
