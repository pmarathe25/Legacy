use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, ExpeditionEventKind};
use game_lots::Place;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const SCENE: &str = r#"
seed = 71
tick_millis = 3001
decision_period_millis = 1000
travel_unit_millis = 1000
expedition_visit_unit_millis = 1000
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_rate = { units = 3, per_millis = 1000 }
meal_threshold = 5
starvation_threshold = 90
starvation_damage = 1
max_health = 100
carrying_capacity = 10
max_work_hunger = 20

[[regions]]
id = 1
stock = { bread = 4 }

[[regions]]
id = 2
stock = {}

[[routes]]
source = 1
destination = 2
ticks = 4

[[routes]]
source = 2
destination = 1
ticks = 4

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = true

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = true

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = true

[missions]
next_id = 4
entries = [
    { id = 1, person = 1, origin = 1, destination = 2, visit_ticks = 10, phase = "ready" },
    { id = 2, person = 2, origin = 1, destination = 2, visit_ticks = 10, phase = "ready" },
    { id = 3, person = 3, origin = 1, destination = 2, visit_ticks = 10, phase = "ready" },
]

[[expedition_rendezvous]]
person = 1
group = 8
minimum_companions = 2
wait_millis = 9000

[[expedition_rendezvous]]
person = 2
group = 8
minimum_companions = 2
wait_millis = 9000

[[expedition_rendezvous]]
person = 3
group = 8
minimum_companions = 2
wait_millis = 9000
"#;

fn scene(source: &str) -> CoreHost {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-provisions-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, source).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let result = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    result.unwrap()
}

fn amount(snapshot: &CoreHostSnapshot, place: Place, good: u32) -> u64 {
    snapshot
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|holder| holder.place == place)
        .unwrap()
        .lots
        .iter()
        .filter(|lot| lot.good == good)
        .map(|lot| lot.quantity)
        .sum()
}

fn advance(host: &mut CoreHost, millis: u64) -> Vec<CoreRunEvent> {
    let result = host.advance_continuous(millis, &[]).unwrap();
    assert_eq!(result.failure, None);
    result.events
}

#[test]
fn indivisible_cargo_contends_for_real_food_and_is_eaten_while_traveling() {
    let source = format!(
        r#"{SCENE}
[[expedition_provisions]]
person = 1
good = "bread"
target = 4

[[expedition_provisions]]
person = 2
good = "bread"
target = 4
"#
    );
    let run = |workers, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(&source);
                let mut expedition = Vec::new();
                let mut meals = Vec::new();
                for &step in steps {
                    for event in advance(&mut host, step) {
                        match event {
                            CoreRunEvent::Expeditions(events) => expedition.extend(events),
                            CoreRunEvent::Meals(events) => meals.extend(events),
                            _ => {}
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let packed: Vec<_> = expedition
                    .iter()
                    .filter_map(|event| match event.kind {
                        ExpeditionEventKind::ProvisionsPacked {
                            good,
                            quantity,
                            from,
                        } => Some((event.person, good, quantity, from)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(packed.len(), 1);
                let (packer, bread, quantity, from) = packed[0];
                assert!(packer <= 2);
                assert_eq!(quantity, 4);
                assert_eq!(
                    from,
                    Place::Stock {
                        region: 1,
                        good: bread
                    }
                );
                assert!(
                    !meals.is_empty(),
                    "people={:?}, expedition={expedition:?}",
                    host.snapshot().core.people
                );
                assert!(
                    meals
                        .iter()
                        .all(|&(person, good)| (person, good) == (packer, bread))
                );
                assert_eq!(
                    expedition
                        .iter()
                        .filter(|event| matches!(
                            event.kind,
                            ExpeditionEventKind::CompanionsDeparted {
                                group: 8,
                                companions: 2
                            }
                        ))
                        .count(),
                    3
                );
                let saved = host.snapshot();
                assert!(
                    saved
                        .core
                        .people
                        .iter()
                        .all(|person| person.region.is_none())
                );
                assert_eq!(amount(&saved, from, bread), 0);
                assert_eq!(
                    amount(&saved, Place::Person(packer), bread),
                    4 - 4 * meals.len() as u64
                );
                assert_eq!(amount(&saved, Place::Person(3), bread), 0);
                (expedition, meals, saved)
            })
    };
    assert_eq!(run(1, &[3100]), run(6, &[19, 912, 1679, 490]));
}

#[test]
fn a_traveler_can_visit_a_known_store_to_pack_food_before_departing() {
    let empty = SCENE.replace("stock = { bread = 4 }", "stock = {}");
    let source = format!(
        r#"{empty}
[[expedition_provisions]]
person = 1
good = "bread"
target = 4
known_store = 9

[[local_transport.stores]]
id = 9
region = 1
name = "Travel provisions"
capacity = 10
goods = {{ bread = 4 }}

[local_transport.walking.elapsed]
unit_millis = 100

[[local_transport.walking.routes]]
region = 1
from = {{ kind = "stock" }}
to = {{ kind = "store", id = 9 }}
ticks = 2

[[local_transport.walking.routes]]
region = 1
from = {{ kind = "store", id = 9 }}
to = {{ kind = "stock" }}
ticks = 2
"#
    );
    let mut host = scene(&source);
    let events: Vec<_> = advance(&mut host, 6100)
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::Expeditions(events) => Some(events),
            _ => None,
        })
        .flatten()
        .collect();
    let packed = events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                ExpeditionEventKind::ProvisionsPacked {
                    quantity: 4,
                    from: Place::Inventory(9),
                    ..
                }
            )
        })
        .unwrap();
    let departed = events
        .iter()
        .find(|event| event.person == 1 && event.kind == ExpeditionEventKind::OutboundLeg)
        .unwrap();
    assert!(packed.at_millis >= 200);
    assert!(departed.at_millis > packed.at_millis);
    assert_eq!(host.expedition(1).unwrap().visited_provision_store, Some(9));
}

#[test]
#[ignore = "measures departure preparation at research population sizes"]
fn provision_scaling() {
    use std::{
        fmt::Write,
        hash::{DefaultHasher, Hash, Hasher},
        time::Instant,
    };

    let people = std::env::var("LEGACY_PROVISION_PEOPLE")
        .map_or(20_000, |value| value.parse::<u64>().unwrap());
    let concentrated = std::env::var_os("LEGACY_PROVISION_CONTEST").is_some();
    let per_region = if concentrated { people } else { 64 };
    let regions = people.div_ceil(per_region);
    let destination = regions + 1;
    let mut source = SCENE
        .split_once("[[regions]]")
        .unwrap()
        .0
        .replace("stock_capacity = 100", "stock_capacity = 1000000");
    for region in 1..=regions {
        let residents = (people - (region - 1) * per_region).min(per_region);
        let stock = if concentrated {
            (people / 8) * 4
        } else {
            residents * 4
        };
        writeln!(
            source,
            "[[regions]]\nid = {region}\nstock = {{ bread = {stock} }}"
        )
        .unwrap();
    }
    writeln!(source, "[[regions]]\nid = {destination}\nstock = {{}}").unwrap();
    for region in 1..=regions {
        writeln!(
            source,
            "[[routes]]\nsource = {region}\ndestination = {destination}\nticks = 4"
        )
        .unwrap();
    }
    for person in 1..=people {
        let region = 1 + (person - 1) / per_region;
        writeln!(source, "[[people]]\nid = {person}\nregion = {region}\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = true").unwrap();
    }
    writeln!(source, "[missions]\nnext_id = {}", people + 1).unwrap();
    for person in 1..=people {
        let region = 1 + (person - 1) / per_region;
        writeln!(source, "[[missions.entries]]\nid = {person}\nperson = {person}\norigin = {region}\ndestination = {destination}\nvisit_ticks = 10\nphase = \"ready\"").unwrap();
    }
    for person in 1..=people {
        writeln!(
            source,
            "[[expedition_provisions]]\nperson = {person}\ngood = \"bread\"\ntarget = 4"
        )
        .unwrap();
    }
    let expected = if concentrated { people / 8 } else { people };
    let mut digest = None;
    for workers in [1, 2, 4, 6] {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = scene(&source);
            let start = Instant::now();
            let events = advance(&mut host, 1);
            let elapsed = start.elapsed().as_secs_f64();
            let events: Vec<_> = events.into_iter().filter_map(|event| match event {
                CoreRunEvent::Expeditions(events) => Some(events), _ => None,
            }).flatten().collect();
            let packed = events.iter().filter(|row| matches!(row.kind, ExpeditionEventKind::ProvisionsPacked { .. })).count();
            assert_eq!(packed as u64, expected);
            let mut hash = DefaultHasher::new();
            serde_json::to_vec(&(events, host.snapshot())).unwrap().hash(&mut hash);
            let observed = hash.finish();
            assert_eq!(*digest.get_or_insert(observed), observed);
            println!("workers={workers} people={people} concentrated={concentrated} packed={packed} elapsed={elapsed:.6} fingerprint={observed:016x}");
        });
    }
}
