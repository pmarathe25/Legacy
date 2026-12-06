use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, TradeUnitChange};
use game_economy_player::interval::Player;
use game_market::conventions::Source;
use std::{
    num::NonZeroU64,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn scenario(available: u64) -> CoreHostSnapshot {
    let content = format!(
        r#"
seed = 77
tick_millis = 1000
decision_period_millis = 250
stock_capacity = 100
food_relief_divisor = 1

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 40
starvation_damage = 1
max_health = 100
carrying_capacity = 40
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
goods = {{ grain = {available} }}

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = {{ timber = 12 }}

[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[[people]]
id = 4
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[opinions.rules]
minimum = -10
maximum = 10
initial = 0
fulfilled_gain = 1
default_loss = 1

[[opinions.records]]
observer = 3
target = 1
trust = 4

[[opinions.records]]
observer = 4
target = 1
trust = 0

[market]
unit_preferences = [
    {{ person = 1, adopt_after = 2, share = true }},
    {{ person = 2 }},
    {{ person = 3, min_teacher_trust = 2, adapt_by = 1 }},
    {{ person = 4, min_teacher_trust = 2 }},
]

[[market.policies]]
person = 2
enabled = true
min_gain = 1
values = {{ grain = 8, timber = 1 }}

[[market.offers]]
proposer = 1
recipient = 2
give = {{ grain = 3 }}
receive = {{ timber = 2 }}

[[market.offers]]
proposer = 1
recipient = 2
give = {{ grain = 3 }}
receive = {{ timber = 2 }}
"#
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-trade-units-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, content).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let result = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    result.unwrap().snapshot()
}

fn advance(host: &mut CoreHost, delta: u64) -> Vec<TradeUnitChange> {
    let run = host.advance_continuous(delta, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::TradeUnits(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn actual_trades_can_shape_personal_units_across_reloads_and_workers() {
    let opening = scenario(12);
    let mut previous = None;
    for (workers, advances) in [(1, vec![525]), (6, vec![125, 270, 130])] {
        let (state, changes) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut changes = Vec::new();
                for delta in advances {
                    changes.extend(advance(&mut host, delta));
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                (host.snapshot(), changes)
            });
        assert_eq!(changes.len(), 2);
        assert!(
            changes
                .iter()
                .all(|row| row.person == 1 && row.source == (Source::Trade { offer: 2 }))
        );
        let units = state.market.as_ref().unwrap().conventions.as_ref().unwrap();
        assert!(
            units
                .units_for(1)
                .iter()
                .all(|row| row.quantity == row.seen_quantity)
        );
        assert!(
            units
                .units_for(2)
                .iter()
                .all(|row| row.quantity.is_none() && row.repeats == 2)
        );
        let current = (serde_json::to_vec(&state).unwrap(), changes);
        if let Some(previous) = &previous {
            assert_eq!(&current, previous);
        }
        previous = Some(current);
    }

    let mut host = CoreHost::resume(scenario(1)).unwrap();
    assert!(advance(&mut host, 525).is_empty());
    assert!(
        host.snapshot()
            .market
            .unwrap()
            .conventions
            .unwrap()
            .units
            .is_empty()
    );
}

#[test]
fn listeners_choose_whether_and_how_to_accept_a_speakers_quantity() {
    let mut host = CoreHost::resume(scenario(12)).unwrap();
    let changes = advance(&mut host, 525);
    let grain = changes
        .iter()
        .find(|event| event.quantity.get() == 3)
        .unwrap()
        .good;
    let mut opening = host.snapshot();
    opening.core.people[0].controlled = true;
    let mut host = CoreHost::resume(opening).unwrap();
    let mut player = Player::new(&mut host, 1).unwrap();
    let claim = NonZeroU64::new(6).unwrap();
    assert!(
        player
            .teach_trade_unit(4, grain, Some(claim))
            .unwrap()
            .is_none()
    );
    let understood = player
        .teach_trade_unit(3, grain, Some(claim))
        .unwrap()
        .unwrap();
    assert_eq!((understood.person, understood.quantity.get()), (3, 7));
    assert_eq!(
        understood.source,
        Source::Taught {
            speaker: 1,
            offered: claim
        }
    );
    assert_eq!(
        player
            .trade_units()
            .unwrap()
            .iter()
            .find(|row| row.good == grain)
            .unwrap()
            .quantity
            .unwrap()
            .get(),
        3
    );
    let next = NonZeroU64::new(4).unwrap();
    assert_eq!(
        player.choose_trade_unit(grain, next).unwrap().source,
        Source::Chosen
    );
    assert!(player.teach_trade_unit(1, grain, None).is_err());
    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
    let resumed = CoreHost::resume(serde_json::from_slice(&saved).unwrap())
        .unwrap()
        .snapshot();
    let units = resumed.market.unwrap().conventions.unwrap();
    assert_eq!(units.unit(3, grain).unwrap().quantity.unwrap().get(), 7);
    assert!(units.unit(4, grain).is_none());
}
