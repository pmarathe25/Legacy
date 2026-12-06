use game_agreements::{
    Agreements, Contract, Delivery, Instant, Status, deliveries::PreparedDeliveries,
    runtime::Runtime,
};

fn contract(id: u64, due: u64) -> Contract {
    Contract {
        id,
        debtor: 1,
        creditor: 2,
        good: 1,
        quantity: 2,
        delivered: 0,
        due,
        status: Status::Active,
    }
}

fn agreements(contracts: Vec<Contract>) -> Agreements {
    Agreements {
        next_id: contracts.len() as u64 + 1,
        time_unit_millis: Some(1),
        policies: Vec::new(),
        offering: Vec::new(),
        work_offering: Vec::new(),
        bulk_debtors: Vec::new(),
        lending: None,
        contracts,
        events: Vec::new(),
    }
}

#[test]
fn a_paid_future_deadline_does_not_hide_an_earlier_new_promise() {
    let mut owner = agreements(vec![contract(1, 300)]);
    let mut runtime = Runtime::compile(&owner);
    let delivery = Delivery {
        contract: 1,
        actor: 1,
        quantity: 2,
    };
    let now = Instant {
        now: 100,
        evidence_tick: 1,
    };
    let expected = owner.deliver_at(&[delivery], now).unwrap().state;
    let affected = PreparedDeliveries::prepare(&owner, &[delivery], now)
        .unwrap()
        .accept(&[1])
        .commit(&mut owner);
    runtime.refresh_parties(&owner, &affected);
    runtime.skip_resolved_prefix(&owner);
    assert_eq!(owner, expected);
    assert_eq!(runtime.next_expiration_after(100), None);
    owner.contracts.push(contract(2, 200));
    owner.next_id += 1;
    runtime.publish_new_contracts(&owner, 1);
    assert_eq!(runtime.next_expiration_after(100), Some(101));
    runtime.advance_at(
        &mut owner,
        Instant {
            now: 201,
            evidence_tick: 2,
        },
    );
    assert_eq!(owner.contracts[0].status, Status::Fulfilled);
    assert_eq!(owner.contracts[1].status, Status::Defaulted);
}
