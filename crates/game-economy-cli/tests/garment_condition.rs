use game_economy::core_interval::{CoreHost, CoreHostSnapshot};
use game_economy_player::interval::Player;
use game_lots::{Movement, Place, Transaction};
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const SCENE: &str = r#"
seed = 37
tick_millis = 1000
decision_period_millis = 100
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
items = [{ id = 100, good = "quilted-coat" }]

[[people]]
id = 2
region = 1
health = 100
hunger = 0
controlled = true
willing_to_work = false
seek_meals = false
goods = { cotton-cloth = 1 }

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
items = [{ id = 101, good = "quilted-coat" }]

[[tool_wear.rules]]
good = "quilted-coat"
durability = 4
wear = 2
repair_good = "cotton-cloth"
repair_quantity = 1

[[tool_wear.conditions]]
item = 100
good = "quilted-coat"
damage = 0

[[tool_wear.conditions]]
item = 101
good = "quilted-coat"
damage = 0

[environment]
exposure_period_millis = 100
clothing = [{ good = "quilted-coat", insulation = 4, rain_protection_per_thousand = 1000, wear_period_millis = 200 }]
clothing_choices = [
    { person = 1, good = "quilted-coat", protection_weight = 1 },
    { person = 3, good = "quilted-coat", protection_weight = -1 },
]

[[environment.regions]]
region = 1
damage = 0
shelter = 0
shelter_reduction = 0

[environment.thermal]
neutral_celsius = 20
coupling_millicelsius_per_degree = 1000
approach_millicelsius = 40000
tolerance_millicelsius = 60000
injury_step_millicelsius = 1000
clothing_millicelsius_per_unit = 1000
wet_cooling_millicelsius = 10000
drying_per_sample = 0
climates = [{ region = 1, ambient_celsius = 10, wetting_per_sample = 200 }]
"#;

fn scene(config: &str) -> Result<CoreHost, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-garment-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, config).unwrap();
    let result = game_economy_cli::core_scenario(
        &path,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
    );
    std::fs::remove_file(path).unwrap();
    result
}

fn advance(host: &mut CoreHost, steps: &[u64]) {
    for &step in steps {
        let result = host.advance_continuous(step, &[]).unwrap();
        assert_eq!(result.failure, None);
    }
}

fn protection(state: &CoreHostSnapshot, actor: u64) -> (i32, u16, Option<u64>) {
    let body = state
        .environment
        .as_ref()
        .unwrap()
        .thermal
        .as_ref()
        .unwrap()
        .body(actor)
        .unwrap();
    (
        body.offset_millicelsius,
        body.wetness,
        body.worn.map(|worn| worn.item),
    )
}

fn damage(state: &CoreHostSnapshot, item: u64) -> u64 {
    state
        .tool_wear
        .as_ref()
        .unwrap()
        .condition(item)
        .unwrap()
        .damage
}

#[test]
fn wet_weather_degrades_protection_only_for_the_worn_physical_garment() {
    let example = |workers, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(SCENE).unwrap();
                advance(&mut host, &[200]);
                let prior = host.snapshot();
                assert_eq!(protection(&prior, 1), (-6000, 0, Some(100)));
                assert_eq!(protection(&prior, 3), (-14000, 400, None));
                assert_eq!(damage(&prior, 100), 0);
                let mut host = CoreHost::resume(
                    serde_json::from_slice(&serde_json::to_vec(&prior).unwrap()).unwrap(),
                )
                .unwrap();
                advance(&mut host, steps);
                let worn = host.snapshot();
                assert_eq!(protection(&worn, 1), (-9000, 100, Some(100)));
                assert_eq!(damage(&worn, 100), 2);
                assert_eq!(damage(&worn, 101), 0);
                worn
            })
    };
    assert_eq!(example(1, &[100]), example(6, &[21, 1, 73, 5]));
}

#[test]
fn garment_condition_follows_ownership_and_repairs_spend_real_cloth() {
    let mut host = scene(SCENE).unwrap();
    advance(&mut host, &[300]);
    assert!(Player::new(&mut host, 2).unwrap().repair_item(100).is_err());
    let good = host
        .snapshot()
        .tool_wear
        .unwrap()
        .condition(100)
        .unwrap()
        .good;
    let moved = host
        .transfer_goods(&[Transaction {
            id: 1,
            movements: vec![Movement {
                id: 1,
                from: Place::Person(1),
                to: Some(Place::Person(2)),
                good,
                quantity: 1,
                batch: None,
                item: Some(100),
            }],
            creations: Vec::new(),
        }])
        .unwrap();
    assert!(moved.transactions[0].accepted);
    let mut player = Player::new(&mut host, 2).unwrap();
    player.choose_clothing(Some(good)).unwrap();
    advance(&mut host, &[100]);
    let worn = host.snapshot();
    assert_eq!(protection(&worn, 1).2, None);
    assert_eq!(protection(&worn, 2).2, Some(100));
    assert_eq!(damage(&worn, 100), 2);
    let receipt = Player::new(&mut host, 2).unwrap().repair_item(100).unwrap();
    assert!(receipt.accepted);
    let repaired = host.snapshot();
    assert_eq!(damage(&repaired, 100), 0);
    let holder = repaired
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|holder| holder.place == Place::Person(2))
        .unwrap();
    assert_eq!(holder.lots.len(), 1);
    assert_eq!(holder.lots[0].item, Some(100));
    advance(&mut host, &[200]);
    let before = host.snapshot();
    assert_eq!(damage(&before, 100), 2);
    let receipt = Player::new(&mut host, 2).unwrap().repair_item(100).unwrap();
    assert!(!receipt.accepted);
    assert_eq!(damage(&host.snapshot(), 100), 2);
}

#[test]
fn willingness_changes_whether_a_wearer_consumes_their_repair_material() {
    let config = SCENE.replace(
        "items = [{ id = 100, good = \"quilted-coat\" }]",
        "items = [{ id = 100, good = \"quilted-coat\" }]\ngoods = { cotton-cloth = 1 }",
    );
    let run = |willing| {
        let mut host = scene(&format!(
            "{config}\n[[tool_wear.repairs]]\nperson = 1\nitem = 100\nwilling = {willing}\n"
        ))
        .unwrap();
        advance(&mut host, &[400]);
        host.snapshot()
    };
    let declined = run(false);
    let repaired = run(true);
    assert_eq!(damage(&declined, 100), 2);
    assert_eq!(damage(&repaired, 100), 0);
    let carried = |state: &CoreHostSnapshot| {
        state
            .core
            .physical
            .custody
            .containers
            .iter()
            .find(|holder| holder.place == Place::Person(1))
            .unwrap()
            .lots
            .len()
    };
    assert_eq!(carried(&declined), 2);
    assert_eq!(carried(&repaired), 1);
}
