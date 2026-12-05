use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_language::{Meaning, Word};
use game_lots::Place;
use std::path::Path;
use std::sync::Arc;

fn scene(support: bool, bias: i64) -> CoreHost {
    scene_with_weight(support, bias, None)
}

fn scene_with_weight(support: bool, bias: i64, weight: Option<i32>) -> CoreHost {
    scene_with_walking(support, bias, weight, false)
}

fn scene_with_walking(support: bool, bias: i64, weight: Option<i32>, walking: bool) -> CoreHost {
    let consultation = weight.map_or_else(String::new, |weight| format!("consultation = {{ default_weight = 0, speakers = [{{ speaker = 1, weight = {weight} }}] }}"));
    let source = format!(
        r#"
seed = 7
tick_millis = 1000
social_period_millis = 100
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
stock = {{}}

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = {{ grain = 10 }}

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = {{ grain = 10 }}

[dynamics.social]
participants = [{{ person = 1, willing = true }}, {{ person = 2, willing = true }}]
[dynamics.social.rules]
interval = 1
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10

[language.rules]
sounds = ["a", "k", "m"]
word_length = 1
capacity = 8
[[language.minds]]
person = 1
initiative = 1000
adoption = 1000
[[language.minds]]
person = 2
initiative = 1000
adoption = 1000
[[language_topic_profiles]]
person = 1
preferences = [{{ stocking = {{ store = 1, good = "grain", support = {support} }}, enabled = true, value = 10 }}]
[[language_topic_profiles]]
person = 2
preferences = []

[[local_transport.stores]]
id = 1
region = 1
name = "Common store"
capacity = 10
[[local_transport.policies]]
person = 2
region = 1
source = {{ kind = "person" }}
destination = {{ kind = "store", id = 1 }}
good = "grain"
quantity = 10
willing = false
[[local_transport.policies]]
person = 3
region = 1
source = {{ kind = "person" }}
destination = {{ kind = "store", id = 1 }}
good = "grain"
quantity = 10
willing = false
[[local_transport.stocking_interests]]
person = 2
store = 1
good = "grain"
retain_millis = 1000
support_at_least = 1
{consultation}
[[local_transport.stocking_interests]]
person = 3
store = 1
good = "grain"
retain_millis = 1000
support_at_least = 1

[[personal_choices]]
id = 2
idle = 0
preferences = [{{ domain = 2, enabled = true, bias = {bias} }}]
[[personal_choices]]
id = 3
idle = 0
preferences = [{{ domain = 2, enabled = true, bias = 0 }}]
"#
    );
    let mut source = source;
    if walking {
        source.push_str(
            r#"
[local_transport.walking.elapsed]
unit_millis = 1

[[local_transport.walking.routes]]
region = 1
from = { kind = "stock" }
to = { kind = "store", id = 1 }
ticks = 20

[[local_transport.walking.routes]]
region = 1
from = { kind = "store", id = 1 }
to = { kind = "stock" }
ticks = 20

[[local_transport.walking.positions]]
person = 1
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }

[[local_transport.walking.positions]]
person = 2
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }
"#,
        );
    }
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-stocking-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    ));
    std::fs::write(&path, source).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let mut opening = host.unwrap().snapshot();
    let good = opening
        .core
        .physical
        .goods
        .iter()
        .find(|row| row.name == "grain")
        .unwrap()
        .id;
    let language = opening.social.as_mut().unwrap().language.as_mut().unwrap();
    for mind in &mut language.minds {
        mind.words = vec![Word {
            meaning: Meaning::Stocking {
                store: 1,
                good,
                support,
            },
            sounds: vec![0],
        }];
    }
    CoreHost::resume(opening).unwrap()
}

fn quantity(state: &CoreHostSnapshot, place: Place) -> u64 {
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
        .map(|lot| lot.quantity)
        .sum()
}

#[test]
fn spoken_support_can_motivate_a_transfer_each_listener_can_decline() {
    let run = |workers, support, bias| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(support, bias);
                let conversation = host.advance_continuous(101, &[]).unwrap();
                assert_eq!(conversation.failure, None);
                let opening = host.snapshot();
                let views = &opening
                    .local_transport
                    .as_ref()
                    .unwrap()
                    .discussion
                    .as_ref()
                    .unwrap()
                    .interests;
                assert_eq!(views[0].heard[0].support, support);
                assert_eq!(views[0].heard[0].speaker, 1);
                assert!(views[1].heard.is_empty());
                assert_eq!(quantity(&opening, Place::Inventory(1)), 0);
                let saved = serde_json::to_vec(&opening).unwrap();
                let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                let run = host.advance_continuous(150, &[]).unwrap();
                assert_eq!(run.failure, None);
                let end = host.snapshot();
                let moves: Vec<_> = run
                    .events
                    .into_iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::LocalCarries(rows) => Some(rows),
                        _ => None,
                    })
                    .flatten()
                    .filter(|row| row.moved)
                    .map(|row| row.person)
                    .collect();
                assert_eq!(
                    quantity(&end, Place::Inventory(1)),
                    if support && bias == 0 { 10 } else { 0 }
                );
                assert_eq!(
                    moves,
                    if support && bias == 0 {
                        vec![2]
                    } else {
                        vec![]
                    }
                );
                assert_eq!(quantity(&end, Place::Person(3)), 10);
                end
            })
    };
    for (support, bias) in [(true, 0), (true, -100), (false, 0)] {
        assert_eq!(run(1, support, bias), run(6, support, bias));
    }
}

#[test]
fn listeners_preparing_to_stock_the_same_store_contend_for_real_capacity() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(true, 0);
                assert_eq!(host.advance_continuous(101, &[]).unwrap().failure, None);
                let mut opening = host.snapshot();
                let owner = opening.local_transport.as_mut().unwrap();
                let interests = &mut Arc::make_mut(owner.discussion.as_mut().unwrap()).interests;
                interests[1].heard = interests[0].heard.clone();
                let mut host = CoreHost::resume(opening).unwrap();
                let run = host.advance_continuous(150, &[]).unwrap();
                assert_eq!(run.failure, None);
                let rows: Vec<_> = run
                    .events
                    .into_iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::LocalCarries(rows) => Some(rows),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert_eq!(rows.len(), 2);
                assert_eq!(rows.iter().filter(|row| row.moved).count(), 1);
                let end = host.snapshot();
                assert_eq!(quantity(&end, Place::Inventory(1)), 10);
                assert_eq!(
                    quantity(&end, Place::Person(2)) + quantity(&end, Place::Person(3)),
                    10
                );
                (rows, end)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personally_weighted_advice_changes_choices_with_the_same_heard_words() {
    use game_economy_player::interval::Player;
    let run = |workers, weight, revise| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene_with_weight(true, 0, Some(weight));
                assert_eq!(host.advance_continuous(101, &[]).unwrap().failure, None);
                let mut opening = host.snapshot();
                let interest = &opening
                    .local_transport
                    .as_ref()
                    .unwrap()
                    .discussion
                    .as_ref()
                    .unwrap()
                    .interests[0];
                assert_eq!(interest.heard.len(), 1);
                assert_eq!(
                    (interest.heard[0].speaker, interest.heard[0].support),
                    (1, true)
                );
                let good = interest.good;
                if revise {
                    opening.core.people[1].controlled = true;
                    let mut control = CoreHost::resume(opening).unwrap();
                    let mut player = Player::new(&mut control, 2).unwrap();
                    assert!(player.set_stocking_weight(1, good, 3, Some(100)).is_err());
                    player.set_stocking_weight(1, good, 1, Some(2)).unwrap();
                    opening = control.snapshot();
                    opening.core.people[1].controlled = false;
                }
                let checkpoint = serde_json::to_vec(&opening).unwrap();
                let mut host =
                    CoreHost::resume(serde_json::from_slice(&checkpoint).unwrap()).unwrap();
                for step in [17, 117, 16] {
                    assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                }
                let end = host.snapshot();
                assert_eq!(
                    quantity(&end, Place::Inventory(1)),
                    if weight > 0 || revise { 10 } else { 0 }
                );
                assert_eq!(quantity(&end, Place::Person(3)), 10);
                end
            })
    };
    for (weight, revise) in [(2, false), (-2, false), (-2, true)] {
        assert_eq!(run(1, weight, revise), run(6, weight, revise));
    }
}

#[test]
fn remembered_advice_can_independently_motivate_returning_to_a_store() {
    use game_economy::LocalEndpoint;
    use game_economy_player::interval::Player;

    let run = |workers, weight| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene_with_walking(true, 0, Some(weight), true);
                assert_eq!(host.advance_continuous(101, &[]).unwrap().failure, None);
                let mut opening = host.snapshot();
                assert_eq!(
                    opening
                        .local_transport
                        .as_ref()
                        .unwrap()
                        .discussion
                        .as_ref()
                        .unwrap()
                        .interests[0]
                        .heard
                        .len(),
                    1
                );
                opening.core.people[1].controlled = true;
                let mut host = CoreHost::resume(opening).unwrap();
                Player::new(&mut host, 2)
                    .unwrap()
                    .walk(LocalEndpoint::Stock)
                    .unwrap();
                assert_eq!(host.advance_continuous(30, &[]).unwrap().failure, None);
                let mut at_stock = host.snapshot();
                at_stock.core.people[1].controlled = false;
                let mut host = CoreHost::resume(at_stock).unwrap();
                let run = host.advance_continuous(620, &[]).unwrap();
                assert_eq!(run.failure, None);
                let returned = run.events.iter().any(|event| matches!(event,
                    CoreRunEvent::LocalWalking { at_millis: 270, events }
                        if events.iter().any(|row| row.person == 2)
                ));
                assert_eq!(returned, weight > 0);
                let end = host.snapshot();
                assert_eq!(
                    quantity(&end, Place::Inventory(1)),
                    if weight > 0 { 10 } else { 0 }
                );
                (run.events, end)
            })
    };
    for weight in [-2, 2] {
        assert_eq!(run(1, weight), run(6, weight));
    }
}
