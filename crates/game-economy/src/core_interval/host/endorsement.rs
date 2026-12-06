//! Exchange a personally held promise for physical consideration.
mod autonomous;
use super::*;
use game_agreements::{
    Status,
    endorsement::{Endorsement, Event, Outcome, Reply, Request},
};
use game_lots::{Movement, Place, Transaction};

impl CoreHost {
    pub fn controlled_endorsements(&self, person: u64) -> Result<Vec<Endorsement>, String> {
        self.controlled_person(person)?;
        let now = self.endorsement_time()?;
        Ok(self
            .agreements
            .iter()
            .filter_map(|row| row.lending.as_ref())
            .flat_map(|row| &row.endorsements.offers)
            .copied()
            .filter(|row| {
                row.is_current(now)
                    && row.participants().contains(&person)
                    && (person != row.debtor
                        || self.endorsement_reachable(person, row.terms.seller)
                        || self.endorsement_reachable(person, row.terms.purchaser))
            })
            .collect())
    }

    pub fn propose_controlled_endorsement(
        &mut self,
        actor: u64,
        request: Request,
    ) -> Result<Event, String> {
        self.controlled_person(actor)?;
        let now = self.endorsement_time()?;
        let owner = self
            .agreements
            .as_mut()
            .ok_or("personal lending is disabled")?;
        let slot = owner
            .contracts
            .binary_search_by_key(&request.contract, |row| row.id)
            .map_err(|_| "no such personal promise")?;
        let contract = &owner.contracts[slot];
        if actor != request.seller
            || contract.creditor != actor
            || contract.status != Status::Active
            || request.purchaser == contract.debtor
            || now > contract.due
        {
            return Err("the person needs an outstanding claim they can offer".into());
        }
        let quoted = contract.clone();
        if self
            .core
            .physical
            .goods()
            .binary_search_by_key(&request.price_good, |row| row.id)
            .is_err()
        {
            return Err("unknown price good".into());
        }
        if !self.endorsement_reachable(actor, request.purchaser) {
            return Err("the purchaser must be within reach".into());
        }
        self.agreements
            .as_mut()
            .unwrap()
            .lending
            .as_mut()
            .ok_or("personal lending is disabled")?
            .endorsements
            .propose(request, &quoted, now)
            .map_err(str::to_owned)
    }

    pub fn reply_to_controlled_endorsement(
        &mut self,
        actor: u64,
        id: u64,
        reply: Reply,
    ) -> Result<Event, String> {
        if self.controlled_person(actor)?.health == 0 {
            return Err("the person is incapacitated".into());
        }
        let now = self.endorsement_time()?;
        let owner = self
            .agreements
            .as_ref()
            .ok_or("personal lending is disabled")?;
        let offers = &owner
            .lending
            .as_ref()
            .ok_or("personal lending is disabled")?
            .endorsements;
        let index = offers.position(id, now).ok_or("no open endorsement")?;
        let mut endorsement = offers.offers[index];
        let terms = endorsement.terms;
        let contract = owner
            .contracts
            .binary_search_by_key(&terms.contract, |row| row.id)
            .map_err(|_| "no such personal promise")?;
        let current = &owner.contracts[contract];
        let outcome = match reply {
            Reply::Acknowledge if actor == endorsement.debtor => {
                if !(self.endorsement_reachable(actor, terms.seller)
                    || self.endorsement_reachable(actor, terms.purchaser))
                    || current.creditor != terms.seller
                    || current.status != Status::Active
                    || now > current.due
                {
                    return Err(
                        "the outstanding claim and one of the trading people must be present"
                            .into(),
                    );
                }
                endorsement.acknowledged_at_millis = Some(now);
                if endorsement.purchased_at_millis.is_some() {
                    self.redirect_endorsed_promise(endorsement, index, contract);
                    Outcome::Redirected
                } else {
                    self.agreements
                        .as_mut()
                        .unwrap()
                        .lending
                        .as_mut()
                        .unwrap()
                        .endorsements
                        .offers[index] = endorsement;
                    Outcome::Acknowledged
                }
            }
            Reply::Buy if actor == terms.purchaser => {
                if !self.endorsement_reachable(actor, terms.seller)
                    || !endorsement.can_purchase(current, now)
                {
                    return Err("the holder and an outstanding claim must be available".into());
                }
                return self.purchase_endorsement(endorsement, index, contract, now);
            }
            Reply::Decline if actor == endorsement.debtor || actor == terms.purchaser => {
                Outcome::Declined
            }
            Reply::Withdraw
                if actor == terms.seller && endorsement.purchased_at_millis.is_none() =>
            {
                Outcome::Withdrawn
            }
            _ => return Err("that endorsement response is unavailable to this person".into()),
        };
        if outcome == Outcome::Withdrawn
            || (outcome == Outcome::Declined
                && actor == terms.purchaser
                && endorsement.purchased_at_millis.is_none())
        {
            self.agreements
                .as_mut()
                .unwrap()
                .lending
                .as_mut()
                .unwrap()
                .endorsements
                .offers
                .remove(index);
        }
        Ok(Event {
            actor,
            at_millis: now,
            endorsement,
            outcome,
        })
    }

    fn endorsement_time(&self) -> Result<u64, String> {
        u64::try_from(self.core.simulated_millis()).map_err(|_| "endorsement clock overflow".into())
    }

    fn endorsement_reachable(&self, a: u64, b: u64) -> bool {
        a != b
            && self
                .core
                .person(a)
                .zip(self.core.person(b))
                .is_some_and(|(a, b)| {
                    a.health > 0
                        && b.health > 0
                        && a.region.is_some()
                        && a.region == b.region
                        && self.can_pass_possession(a.id, b.id)
                })
    }

    fn purchase_endorsement(
        &mut self,
        endorsement: Endorsement,
        index: usize,
        slot: usize,
        now: u64,
    ) -> Result<Event, String> {
        let terms = endorsement.terms;
        let action = purchase_action(endorsement);
        let physical = self
            .core
            .physical
            .prepare_interval_transfer(&[action], self.core.seed)?;
        let mut event = Event {
            actor: terms.purchaser,
            at_millis: now,
            endorsement,
            outcome: Outcome::Unavailable,
        };
        if !physical
            .transactions()
            .first()
            .is_some_and(|row| row.accepted)
        {
            return Ok(event);
        }
        self.publish_endorsement_custody(physical)?;
        event.endorsement.purchased_at_millis = Some(now);
        if endorsement.acknowledged_at_millis.is_some() {
            self.redirect_endorsed_promise(event.endorsement, index, slot);
        } else {
            self.agreements
                .as_mut()
                .unwrap()
                .lending
                .as_mut()
                .unwrap()
                .endorsements
                .offers[index] = event.endorsement;
        }
        event.outcome = Outcome::Purchased;
        Ok(event)
    }

    fn redirect_endorsed_promise(&mut self, endorsement: Endorsement, index: usize, slot: usize) {
        let owner = self
            .agreements
            .as_mut()
            .expect("there is an acknowledged promise");
        let affected = redirect_claim(&mut owner.contracts[slot], endorsement);
        owner
            .lending
            .as_mut()
            .unwrap()
            .endorsements
            .offers
            .remove(index);
        self.agreement_deadlines
            .as_mut()
            .expect("elapsed lending")
            .refresh_parties(owner, &affected);
    }

    fn publish_endorsement_custody(
        &mut self,
        physical: game_lot_runtime::IntervalConsumptionDraft,
    ) -> Result<(), String> {
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let writings = self.stage_written_page_removals(physical.item_updates());
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(owner) = tools {
            self.tool_wear = Some(owner);
        }
        if let Some(owner) = writings {
            self.writing = Some(owner);
        }
        Ok(())
    }
}

fn redirect_claim(
    row: &mut game_agreements::Contract,
    endorsement: Endorsement,
) -> [(u64, u64, u32); 2] {
    let terms = endorsement.terms;
    let affected = [
        (row.debtor, terms.seller, row.good),
        (row.debtor, terms.purchaser, row.good),
    ];
    row.creditor = terms.purchaser;
    affected
}

fn purchase_action(offer: Endorsement) -> Transaction {
    let terms = offer.terms;
    Transaction {
        id: offer.id,
        movements: vec![Movement {
            id: offer.id,
            from: Place::Person(terms.purchaser),
            to: Some(Place::Person(terms.seller)),
            good: terms.price_good,
            quantity: terms.price_quantity.get(),
            item: None,
            batch: None,
        }],
        creations: Vec::new(),
    }
}
