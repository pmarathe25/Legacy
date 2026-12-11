use game_agreements::{
    Status,
    lending::{BorrowingChoice, Event, Lending, LendingChoice, Outcome},
};
use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent, LoanReply, LoanTerms};
use game_economy_player::interval::Player;
use game_lots::Place;
use std::{
    num::NonZeroU64,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

fn opening(controlled: bool, borrower_stock: u64, pairs: u64) -> (CoreHostSnapshot, u32) {
    let mut scenario = r#"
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

[agreements]
next_id = 1
time_unit_millis = 1

[agreements.lending]
"#
    .to_owned();
    use std::fmt::Write as _;
    for pair in 0..pairs {
        for (actor, grain, hunger) in [(pair * 2 + 1, 8, 0), (pair * 2 + 2, borrower_stock, 6)] {
            writeln!(
                scenario,
                r#"
[[people]]
id = {actor}
region = 1
health = 100
hunger = {hunger}
willing_to_work = false
seek_meals = false
controlled = {controlled}
goods = {{ grain = {grain} }}
"#
            )
            .unwrap();
        }
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-lending-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::write(&path, scenario).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let host = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let state = host.unwrap().snapshot();
    let good = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Person(1))
        .unwrap()
        .lots[0]
        .good;
    (state, good)
}

fn terms(lender: u64, borrower: u64, good: u32) -> LoanTerms {
    LoanTerms {
        lender,
        borrower,
        principal_good: good,
        principal_quantity: NonZeroU64::new(3).unwrap(),
        repayment_good: good,
        repayment_quantity: NonZeroU64::new(4).unwrap(),
        repay_after_millis: NonZeroU64::new(350).unwrap(),
        offer_duration_millis: NonZeroU64::new(325).unwrap(),
    }
}

fn stock(state: &CoreHostSnapshot, actor: u64) -> u64 {
    state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Person(actor))
        .map_or(0, |row| row.lots.iter().map(|lot| lot.quantity).sum())
}

fn advance(host: &mut CoreHost, millis: u64) -> Vec<Event> {
    let run = host.advance_continuous(millis, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::Loans(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .collect()
}

fn reload(host: &CoreHost) -> CoreHost {
    CoreHost::resume(
        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap()).unwrap(),
    )
    .unwrap()
}

#[test]
fn controlled_parties_can_choose_funding_repayment_and_default() {
    for pays in [true, false] {
        let (opening, good) = opening(true, 2, 1);
        let mut host = CoreHost::resume(opening).unwrap();
        advance(&mut host, 100);
        let offer = Player::new(&mut host, 1)
            .unwrap()
            .offer_loan(terms(1, 2, good))
            .unwrap();
        assert_eq!(offer.outcome, Outcome::Offered);
        assert!(
            Player::new(&mut host, 1)
                .unwrap()
                .reply_to_loan(offer.offer.id, LoanReply::Accept)
                .is_err()
        );
        assert_eq!(stock(&host.snapshot(), 1), 8);
        host = reload(&host);
        let mut borrower = Player::new(&mut host, 2).unwrap();
        assert_eq!(borrower.loan_offers().unwrap(), vec![offer.offer]);
        let funded = borrower
            .reply_to_loan(offer.offer.id, LoanReply::Accept)
            .unwrap();
        assert_eq!(funded.outcome, Outcome::Funded { promise: 1 });
        let state = host.snapshot();
        assert_eq!((stock(&state, 1), stock(&state, 2)), (5, 5));
        let row = &state.agreements.unwrap().contracts[0];
        assert_eq!(
            (row.due, row.status, row.delivered),
            (450, Status::Active, 0)
        );
        advance(&mut host, 350);
        if pays {
            assert!(
                Player::new(&mut host, 2)
                    .unwrap()
                    .deliver_promise(1, 4)
                    .unwrap()
            );
        }
        advance(&mut host, 1);
        let state = host.snapshot();
        if pays {
            assert_eq!((stock(&state, 1), stock(&state, 2)), (9, 1));
            assert_eq!(
                state.agreements.unwrap().contracts[0].status,
                Status::Fulfilled
            );
        } else {
            assert_eq!((stock(&state, 1), stock(&state, 2)), (5, 5));
            assert_eq!(
                state.agreements.unwrap().contracts[0].status,
                Status::Defaulted
            );
        }
    }
}

#[test]
fn full_custody_and_expired_or_withdrawn_offers_create_no_promise() {
    let (opening, good) = opening(true, 20, 1);
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 100);
    let mut lender = Player::new(&mut host, 1).unwrap();
    let expired = lender.offer_loan(terms(1, 2, good)).unwrap().offer;
    advance(&mut host, expired.terms.offer_duration_millis.get());
    assert!(
        Player::new(&mut host, 2)
            .unwrap()
            .reply_to_loan(expired.id, LoanReply::Accept)
            .is_err()
    );
    let mut lender = Player::new(&mut host, 1).unwrap();
    let withdrawn = lender.offer_loan(terms(1, 2, good)).unwrap().offer;
    assert_eq!(
        lender
            .reply_to_loan(withdrawn.id, LoanReply::Withdraw)
            .unwrap()
            .outcome,
        Outcome::Withdrawn
    );
    let fresh = lender.offer_loan(terms(1, 2, good)).unwrap().offer;
    assert_eq!(
        Player::new(&mut host, 2)
            .unwrap()
            .reply_to_loan(fresh.id, LoanReply::Accept)
            .unwrap()
            .outcome,
        Outcome::Unavailable
    );
    let state = host.snapshot();
    assert_eq!((stock(&state, 1), stock(&state, 2)), (8, 20));
    assert!(state.agreements.unwrap().contracts.is_empty());
}

fn independent_choices(pairs: u64) -> CoreHostSnapshot {
    let (mut state, good) = opening(false, 2, pairs);
    state.agreements.as_mut().unwrap().lending = Some(Lending {
        lending_choices: (0..pairs)
            .map(|i| LendingChoice {
                terms: terms(2 * i + 1, 2 * i + 2, good),
                willing: true,
                min_trust: None,
                reserve: 5,
                allow_unbacked_offer: false,
            })
            .collect(),
        borrowing_choices: (0..pairs)
            .map(|i| BorrowingChoice {
                person: 2 * i + 2,
                willing: i % 2 == 0,
                min_hunger: 6,
                min_trust: None,
                max_repayment: NonZeroU64::new(4).unwrap(),
                consider_resale: false,
                pressure_threshold: None,
            })
            .collect(),
        ..Lending::default()
    });
    state
}

#[test]
fn independent_choices_and_parallel_transfers_replay_exactly() {
    let opening = independent_choices(64);
    let mut prior = None;
    for (workers, steps) in [(1, vec![375]), (6, vec![151, 99, 125])] {
        let (host, events) = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut events = advance(&mut host, 125);
                assert_eq!(events.len(), 64);
                host = reload(&host);
                for step in steps {
                    events.extend(advance(&mut host, step));
                }
                (host, events)
            });
        assert_eq!(
            events
                .iter()
                .filter(|row| matches!(row.outcome, Outcome::Funded { .. }))
                .count(),
            32
        );
        let state = host.snapshot();
        assert_eq!((stock(&state, 1), stock(&state, 2)), (5, 5));
        assert_eq!((stock(&state, 3), stock(&state, 4)), (8, 2));
        assert_eq!(state.agreements.as_ref().unwrap().contracts.len(), 32);
        if let Some((snapshot, previous)) = &prior {
            assert_eq!(&events, previous);
            assert_eq!(&serde_json::to_vec(&state).unwrap(), snapshot);
        }
        prior = Some((serde_json::to_vec(&state).unwrap(), events));
    }
}

#[test]
fn pressure_can_motivate_a_choice_even_if_the_claimed_principal_is_missing() {
    let mut opening = independent_choices(2);
    let lending = opening
        .agreements
        .as_mut()
        .unwrap()
        .lending
        .as_mut()
        .unwrap();
    lending.lending_choices[1].reserve = 8;
    lending.lending_choices[1].allow_unbacked_offer = true;
    lending.borrowing_choices[1].pressure_threshold = NonZeroU64::new(3);
    opening.opinions = Some(
        serde_json::from_value(serde_json::json!({
            "rules": {"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
            "records": [{"observer":4,"target":3,"trust":-1,"fear":4}]
        }))
        .unwrap(),
    );
    let mut host = CoreHost::resume(opening).unwrap();
    let events = advance(&mut host, 500);
    assert!(
        events
            .iter()
            .any(|event| event.actor == 4 && event.outcome == Outcome::Unavailable)
    );
    let state = host.snapshot();
    assert_eq!((stock(&state, 3), stock(&state, 4)), (8, 2));
    assert_eq!(state.agreements.unwrap().contracts.len(), 1);
}

#[test]
#[ignore = "parallel scaling fixture with thousands of simultaneous offers"]
fn measure_independent_and_concentrated_loan_choices() {
    use std::{
        collections::hash_map::DefaultHasher,
        hash::{Hash, Hasher},
        time::Instant,
    };

    const PAIRS: u64 = 8192;
    let independent = independent_choices(PAIRS);
    let mut concentrated = independent.clone();
    let choices = concentrated
        .agreements
        .as_mut()
        .unwrap()
        .lending
        .as_mut()
        .unwrap();
    choices.borrowing_choices.truncate(1);
    for row in &mut choices.lending_choices {
        row.terms.borrower = 2;
    }
    for (name, opening, expected) in [
        ("independent", independent, PAIRS / 2),
        ("concentrated", concentrated, 1),
    ] {
        let mut comparison = None;
        for workers in [1, 2, 4, 6] {
            let (elapsed, fingerprint, accepted) = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut host = CoreHost::resume(opening.clone()).unwrap();
                    assert_eq!(advance(&mut host, 125).len(), PAIRS as usize);
                    let start = Instant::now();
                    let events = advance(&mut host, 250);
                    let elapsed = start.elapsed();
                    let state = host.snapshot();
                    let mut hash = DefaultHasher::new();
                    serde_json::to_vec(&state).unwrap().hash(&mut hash);
                    serde_json::to_vec(&events).unwrap().hash(&mut hash);
                    let accepted = state.agreements.unwrap().contracts.len();
                    (elapsed, hash.finish(), accepted)
                });
            assert_eq!(accepted as u64, expected);
            assert_eq!(fingerprint, *comparison.get_or_insert(fingerprint));
            eprintln!(
                "{name} workers={workers} funded={accepted} time_ms={:.2} fingerprint={fingerprint:016x}",
                1000.0 * elapsed.as_secs_f64()
            );
        }
    }
}

#[test]
fn buying_a_claim_moves_goods_before_the_borrower_chooses_a_new_recipient() {
    use game_economy::core_interval::{
        ClaimEndorsementOutcome as Status, ClaimEndorsementReply as Reply, ClaimEndorsementRequest,
    };

    let (opening, good) = opening(true, 2, 2);
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 100);
    let offer = Player::new(&mut host, 1)
        .unwrap()
        .offer_loan(terms(1, 2, good))
        .unwrap()
        .offer;
    assert_eq!(
        Player::new(&mut host, 2)
            .unwrap()
            .reply_to_loan(offer.id, LoanReply::Accept)
            .unwrap()
            .outcome,
        Outcome::Funded { promise: 1 }
    );
    let request = ClaimEndorsementRequest {
        contract: 1,
        seller: 1,
        purchaser: 3,
        price_good: good,
        price_quantity: NonZeroU64::new(3).unwrap(),
        lifetime_millis: NonZeroU64::new(150).unwrap(),
    };
    let offered = Player::new(&mut host, 1)
        .unwrap()
        .endorse_claim(request)
        .unwrap();
    assert_eq!(offered.outcome, Status::Proposed);
    assert_eq!(
        Player::new(&mut host, 2)
            .unwrap()
            .reply_to_endorsement(offered.endorsement.id, Reply::Decline)
            .unwrap()
            .outcome,
        Status::Declined
    );
    let bought = Player::new(&mut host, 3)
        .unwrap()
        .reply_to_endorsement(offered.endorsement.id, Reply::Buy)
        .unwrap();
    assert_eq!(bought.outcome, Status::Purchased);
    let state = host.snapshot();
    assert_eq!(
        (stock(&state, 1), stock(&state, 2), stock(&state, 3)),
        (8, 5, 5)
    );
    assert_eq!(state.agreements.unwrap().contracts[0].creditor, 1);
    host = reload(&host);
    advance(&mut host, 200);
    let mut debtor = Player::new(&mut host, 2).unwrap();
    assert_eq!(debtor.endorsements().unwrap(), vec![bought.endorsement]);
    let acknowledged = debtor
        .reply_to_endorsement(offered.endorsement.id, Reply::Acknowledge)
        .unwrap();
    assert_eq!(acknowledged.outcome, Status::Redirected);
    assert!(debtor.deliver_promise(1, 4).unwrap());
    let finished = host.snapshot();
    assert_eq!(
        (
            stock(&finished, 1),
            stock(&finished, 2),
            stock(&finished, 3)
        ),
        (8, 1, 9)
    );
    assert_eq!(finished.agreements.unwrap().contracts[0].creditor, 3);
}

#[test]
fn an_acknowledged_endorsement_stays_unfunded_when_the_purchaser_lacks_goods() {
    use game_economy::core_interval::{
        ClaimEndorsementOutcome as Status, ClaimEndorsementReply as Reply, ClaimEndorsementRequest,
    };
    let (opening, good) = opening(true, 2, 2);
    let mut host = CoreHost::resume(opening).unwrap();
    advance(&mut host, 100);
    let offer = Player::new(&mut host, 1)
        .unwrap()
        .offer_loan(terms(1, 2, good))
        .unwrap()
        .offer;
    Player::new(&mut host, 2)
        .unwrap()
        .reply_to_loan(offer.id, LoanReply::Accept)
        .unwrap();
    let offer = Player::new(&mut host, 1)
        .unwrap()
        .endorse_claim(ClaimEndorsementRequest {
            contract: 1,
            seller: 1,
            purchaser: 3,
            price_good: good,
            price_quantity: NonZeroU64::new(10).unwrap(),
            lifetime_millis: NonZeroU64::new(150).unwrap(),
        })
        .unwrap()
        .endorsement;
    assert_eq!(
        Player::new(&mut host, 2)
            .unwrap()
            .reply_to_endorsement(offer.id, Reply::Acknowledge)
            .unwrap()
            .outcome,
        Status::Acknowledged
    );
    assert_eq!(
        Player::new(&mut host, 3)
            .unwrap()
            .reply_to_endorsement(offer.id, Reply::Buy)
            .unwrap()
            .outcome,
        Status::Unavailable
    );
    let state = host.snapshot();
    assert_eq!(
        (stock(&state, 1), stock(&state, 2), stock(&state, 3)),
        (5, 5, 8)
    );
    assert_eq!(state.agreements.unwrap().contracts[0].creditor, 1);
    advance(&mut host, 150);
    assert!(
        Player::new(&mut host, 3)
            .unwrap()
            .endorsements()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn people_can_independently_sell_buy_and_recognize_an_outstanding_claim() {
    use game_agreements::endorsement::choices::{Choices, Debtor, Purchaser, Seller};
    use game_economy::core_interval::ClaimEndorsementOutcome as Stage;

    let mut opening = independent_choices(2);
    let lending = opening
        .agreements
        .as_mut()
        .unwrap()
        .lending
        .as_mut()
        .unwrap();
    lending.lending_choices.truncate(1);
    let terms = &mut lending.lending_choices[0].terms;
    terms.repay_after_millis = NonZeroU64::new(1000).unwrap();
    lending.endorsements.choices = Some(Choices {
        sellers: vec![Seller {
            person: 1,
            purchaser: 3,
            willing: true,
            price_good: terms.principal_good,
            price_quantity: NonZeroU64::new(3).unwrap(),
            lifetime_millis: NonZeroU64::new(600).unwrap(),
            minimum_outstanding: 1,
        }],
        purchasers: vec![Purchaser {
            person: 3,
            willing: true,
            maximum_price: NonZeroU64::new(3).unwrap(),
            min_debtor_trust: None,
            pressure_threshold: None,
        }],
        debtors: vec![Debtor {
            person: 2,
            willing: true,
            min_purchaser_trust: None,
            pressure_threshold: None,
        }],
    });
    let mut previous = None;
    for (workers, advances) in [(1, vec![925]), (6, vec![185, 270, 470])] {
        let current = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut stages = Vec::new();
                for delta in advances {
                    let run = host.advance_continuous(delta, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    stages.extend(
                        run.events
                            .into_iter()
                            .filter_map(|event| match event {
                                CoreRunEvent::Endorsements(rows) => Some(rows),
                                _ => None,
                            })
                            .flatten(),
                    );
                    host = reload(&host);
                }
                let state = host.snapshot();
                assert_eq!(
                    (stock(&state, 1), stock(&state, 2), stock(&state, 3)),
                    (8, 5, 5)
                );
                assert_eq!(state.agreements.as_ref().unwrap().contracts[0].creditor, 3);
                (serde_json::to_vec(&state).unwrap(), stages)
            });
        assert_eq!(
            current
                .1
                .iter()
                .map(|row| (row.actor, row.at_millis, row.outcome))
                .collect::<Vec<_>>(),
            [
                (1, 250, Stage::Proposed),
                (3, 500, Stage::Purchased),
                (2, 750, Stage::Redirected)
            ]
        );
        if let Some(previous) = &previous {
            assert_eq!(&current, previous);
        }
        previous = Some(current);
    }
}
