use game_economy::core_interval::{CoreHost, CoreHostSnapshot};
use game_market::Outcome;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn scenario(available: u64) -> CoreHostSnapshot {
    let timber = if available > 0 {
        format!(", timber = {available}")
    } else {
        String::new()
    };
    let mut bystanders = String::new();
    use std::fmt::Write as _;
    for id in 5..=24 {
        writeln!(
            bystanders,
            "\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\n\
             willing_to_work = false\nseek_meals = false\ncarrying_capacity = 60"
        )
        .unwrap();
    }
    let content = format!(
        r#"
seed = 77
tick_millis = 1000
decision_period_millis = 250
stock_capacity = 100
food_relief_divisor = 1

[good_footprints]
timber = 2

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
goods = {{ grain = 1{timber} }}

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
goods = {{ timber = 2 }}

[[people]]
id = 4
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = {{ grain = 2 }}

{bystanders}

[market]
demand_preferences = [
    {{ person = 1, retain_millis = 2000, resale_weight = 12 }},
    {{ person = 4, retain_millis = 2000, resale_weight = 12 }},
]

[[market.policies]]
person = 1
min_gain = 1
values = {{ grain = 1 }}

[[market.policies]]
person = 2
min_gain = 1
values = {{ grain = 1, timber = 8 }}

[[market.policies]]
person = 4
min_gain = 1
values = {{ grain = 1 }}

[[market.offers]]
proposer = 1
recipient = 2
give = {{ timber = 1 }}
receive = {{ grain = 1 }}

[[market.offers]]
proposer = 3
recipient = 1
give = {{ timber = 1 }}
receive = {{ grain = 1 }}

[[market.offers]]
proposer = 3
recipient = 4
give = {{ timber = 1 }}
receive = {{ grain = 1 }}
"#
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-trade-demand-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, content).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let result = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(&path).unwrap();
    result.unwrap().snapshot()
}

fn advance(host: &mut CoreHost, delta: u64) {
    let run = host.advance_continuous(delta, &[]).unwrap();
    assert_eq!(run.failure, None);
}

#[test]
fn only_an_experienced_trader_accepts_a_good_for_resale() {
    let opening = scenario(1);
    let mut expected = None;
    for (workers, advances) in [(1, vec![525]), (6, vec![125, 270, 130])] {
        let state = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                for delta in advances {
                    advance(&mut host, delta);
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                host.snapshot()
            });
        let market = state.market.as_ref().unwrap();
        let demand = market.demand.as_ref().unwrap();
        assert_eq!(
            market.offers.iter().map(|row| row.id).collect::<Vec<_>>(),
            [3]
        );
        assert!(
            market
                .events
                .iter()
                .any(|row| row.offer == 2 && row.outcome == Outcome::Accepted)
        );
        let learned = demand
            .records_for(1)
            .iter()
            .find(|row| row.counterparty == 2)
            .unwrap();
        assert_eq!(learned.offer, 1);
        assert!(demand.value(1, learned.good, learned.at_millis + 500, 2, None) >= 2);
        assert_eq!(
            demand.value(1, learned.good, learned.at_millis + 2_000, 2, None),
            0
        );
        assert!(demand.records_for(4).is_empty());
        let bytes = serde_json::to_vec(&state).unwrap();
        if let Some(previous) = &expected {
            assert_eq!(previous, &bytes);
        }
        expected = Some(bytes);
    }

    let mut host = CoreHost::resume(scenario(0)).unwrap();
    advance(&mut host, 525);
    let market = host.snapshot().market.unwrap();
    assert!(market.demand.unwrap().records_for(1).is_empty());
    assert_eq!(market.offers.len(), 3);
}

#[test]
fn learned_demand_can_also_motivate_a_new_offer() {
    let mut opening = scenario(1);
    opening.market.as_mut().unwrap().offers.truncate(1);
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 525);
    let mut spare = host.snapshot();
    let market = spare.market.as_mut().unwrap();
    assert!(market.offers.is_empty());
    market.policies[0].propose = true;
    let timber = market.demand.as_ref().unwrap().records_for(1)[0].good;
    let mut host = CoreHost::resume(spare.clone()).unwrap();
    let proposals = host.propose_personal_exchanges_autonomously(&[]).unwrap();
    assert_eq!(proposals.offers.len(), 1);
    let market = host.snapshot().market.unwrap();
    assert_eq!(
        (market.offers[0].proposer, market.offers[0].recipient),
        (1, 2)
    );
    assert_eq!(market.offers[0].receive[0].good, timber);

    spare.market.as_mut().unwrap().policies[0].propose = false;
    let mut host = CoreHost::resume(spare).unwrap();
    advance(&mut host, 2500);
    let mut expired = host.snapshot();
    expired.market.as_mut().unwrap().policies[0].propose = true;
    let mut host = CoreHost::resume(expired).unwrap();
    let proposals = host.propose_personal_exchanges_autonomously(&[]).unwrap();
    assert!(proposals.offers.is_empty());
}

#[test]
fn a_borrower_can_compare_offers_using_personally_learned_resale_value() {
    let mut opening = scenario(1);
    let grain = opening.market.as_ref().unwrap().offers[0].receive[0].good;
    let timber = opening.market.as_ref().unwrap().offers[0].give[0].good;
    opening.market.as_mut().unwrap().offers.truncate(1);
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 525);
    let learned = host.snapshot();

    for (consider_resale, forget_before_loan, expected_creditor) in
        [(false, false, 4), (true, false, 3), (true, true, 4)]
    {
        let mut host = CoreHost::resume(learned.clone()).unwrap();
        if forget_before_loan {
            advance(&mut host, 2000);
        }
        let now = u64::try_from(host.core().simulated_millis()).unwrap();
        let mut opening = host.snapshot();
        let loans = [(4, grain), (3, timber)].map(|(lender, principal_good)| {
            serde_json::json!({
                "id": if lender == 4 { 1 } else { 2 },
                "at_millis": now,
                "terms": {
                    "lender": lender,
                    "borrower": 1,
                    "principal_good": principal_good,
                    "principal_quantity": 1,
                    "repayment_good": grain,
                    "repayment_quantity": 2,
                    "repay_after_millis": 5000,
                    "offer_duration_millis": 500
                }
            })
        });
        opening.agreements = Some(
            serde_json::from_value(serde_json::json!({
                "next_id": 1,
                "time_unit_millis": 1,
                "contracts": [],
                "events": [],
                "lending": {
                    "next_offer": 3,
                    "offers": loans,
                    "borrowing_choices": [{
                        "person": 1,
                        "willing": true,
                        "max_repayment": 2,
                        "consider_resale": consider_resale
                    }]
                }
            }))
            .unwrap(),
        );

        let mut expected = None;
        for (workers, parts) in [(1, vec![325]), (6, vec![15, 155, 155])] {
            let state = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(opening.clone()).unwrap();
                    for part in parts {
                        advance(&mut host, part);
                        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                    }
                    let saved = host.snapshot();
                    let agreements = saved.agreements.as_ref().unwrap();
                    assert_eq!(agreements.contracts.len(), 1);
                    assert_eq!(agreements.contracts[0].creditor, expected_creditor);
                    serde_json::to_vec(&saved).unwrap()
                });
            if let Some(expected) = &expected {
                assert_eq!(expected, &state);
            }
            expected = Some(state);
        }
    }
}
