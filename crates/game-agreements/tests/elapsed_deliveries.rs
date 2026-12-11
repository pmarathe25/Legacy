use game_agreements::{
    Agreements, Contract, Delivery, Instant, Status, deliveries::PreparedDeliveries,
    related::RelatedDelivery, runtime::Runtime,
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
        related_deliveries: vec![],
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

#[test]
fn only_a_persons_own_sufficient_receipt_changes_their_related_choice() {
    let outbound = contract(2, 300);
    let mut receipt = contract(1, 200);
    receipt.creditor = 1;
    receipt.debtor = 3;
    let mut owner = agreements(vec![outbound.clone(), receipt]);
    owner.related_deliveries.push(RelatedDelivery {
        delivery: 2,
        anticipated_receipt: 1,
        amount_received: 2,
        value_before_receipt: -5,
        value_after_receipt: 5,
        idle: 0,
    });
    assert_eq!(owner.related_delivery_willingness(&outbound), Some(false));
    for quantity in [1, 2] {
        owner = owner
            .deliver_at(
                &[Delivery {
                    contract: 1,
                    actor: 3,
                    quantity: 1,
                }],
                Instant {
                    now: quantity,
                    evidence_tick: quantity,
                },
            )
            .unwrap()
            .state;
        assert_eq!(
            owner.related_delivery_willingness(&outbound),
            Some(quantity == 2)
        );
        assert_eq!(
            owner.contracts.iter().find(|row| row.id == 2).unwrap(),
            &outbound
        );
    }
    let other = Contract {
        debtor: 4,
        ..outbound
    };
    assert_eq!(owner.related_delivery_willingness(&other), None);
}
