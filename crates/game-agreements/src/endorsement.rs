//! A personally proposed transfer of an outstanding claim.
pub mod choices;
use crate::{Contract, Status};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub contract: u64,
    pub seller: u64,
    pub purchaser: u64,
    pub price_good: u32,
    pub price_quantity: NonZeroU64,
    pub lifetime_millis: NonZeroU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endorsement {
    pub id: u64,
    pub terms: Request,
    pub debtor: u64,
    pub repayment_good: u32,
    pub repayment_quantity: NonZeroU64,
    pub due_millis: u64,
    pub offered_at_millis: u64,
    /// The debtor heard and chose to acknowledge the proposed change locally.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at_millis: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchased_at_millis: Option<u64>,
}

impl Endorsement {
    pub fn participants(self) -> [u64; 3] {
        [self.terms.seller, self.terms.purchaser, self.debtor]
    }
    pub fn is_open(self, now: u64) -> bool {
        self.offered_at_millis <= now
            && now - self.offered_at_millis < self.terms.lifetime_millis.get()
    }

    pub fn is_current(self, now: u64) -> bool {
        now <= self.due_millis
            && (self.is_open(now) || self.purchased_at_millis.is_some_and(|at| at <= now))
    }

    pub fn can_purchase(self, contract: &Contract, now: u64) -> bool {
        self.is_open(now)
            && self.purchased_at_millis.is_none()
            && contract.id == self.terms.contract
            && contract.creditor == self.terms.seller
            && contract.debtor == self.debtor
            && contract.status == Status::Active
            && now <= contract.due
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Proposed,
    Acknowledged,
    Purchased,
    Redirected,
    Unavailable,
    Declined,
    Withdrawn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub actor: u64,
    pub at_millis: u64,
    pub endorsement: Endorsement,
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Acknowledge,
    Buy,
    Decline,
    Withdraw,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endorsements {
    #[serde(default = "first")]
    pub next_id: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Endorsement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<choices::Choices>,
}

fn first() -> u64 {
    1
}

impl Default for Endorsements {
    fn default() -> Self {
        Self {
            next_id: first(),
            offers: Vec::new(),
            choices: None,
        }
    }
}

impl Endorsements {
    pub fn is_empty(&self) -> bool {
        self.next_id == first() && self.offers.is_empty() && self.choices.is_none()
    }
    pub fn validate(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
        contracts: &[Contract],
        now: u64,
    ) -> Result<(), &'static str> {
        if let Some(choices) = &self.choices {
            choices.validate(people, goods)?;
        }
        if self.next_id == 0
            || self
                .offers
                .par_windows(2)
                .any(|rows| rows[0].id >= rows[1].id)
            || self.offers.par_iter().any(|row| {
                let request = row.terms;
                let referenced = contracts
                    .binary_search_by_key(&request.contract, |contract| contract.id)
                    .ok()
                    .is_some_and(|slot| contracts[slot].debtor == row.debtor);
                row.id == 0
                    || row.id >= self.next_id
                    || row.offered_at_millis > now
                    || !referenced
                    || !goods.contains(&request.price_good)
                    || !goods.contains(&row.repayment_good)
                    || row.due_millis < row.offered_at_millis
                    || !people.contains(&request.seller)
                    || !people.contains(&request.purchaser)
                    || request.seller == request.purchaser
                    || request.purchaser == row.debtor
                    || row
                        .acknowledged_at_millis
                        .is_some_and(|at| !row.is_current(at) || at > now)
                    || row
                        .purchased_at_millis
                        .is_some_and(|at| !row.is_open(at) || at > now)
            })
        {
            return Err("invalid personal endorsement state");
        }
        let mut contracts: Vec<_> = self
            .offers
            .par_iter()
            .filter(|row| row.is_current(now))
            .map(|row| row.terms.contract)
            .collect();
        contracts.par_sort_unstable();
        if contracts.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("one personal claim cannot be offered twice");
        }
        Ok(())
    }

    pub fn propose(
        &mut self,
        terms: Request,
        contract: &Contract,
        now: u64,
    ) -> Result<Event, &'static str> {
        if self
            .offers
            .iter()
            .any(|row| row.terms.contract == terms.contract && row.is_current(now))
        {
            return Err("the seller has already offered that claim");
        }
        self.can_append(1)?;
        Ok(self.append_validated(&[(terms, contract)], now).remove(0))
    }

    pub fn can_append(&self, count: usize) -> Result<(), &'static str> {
        self.next_id
            .checked_add(count as u64)
            .ok_or("endorsement identity overflow")?;
        Ok(())
    }

    /// The caller has checked identity capacity and a distinct active claim for each seller.
    pub fn append_validated(&mut self, requests: &[(Request, &Contract)], now: u64) -> Vec<Event> {
        if requests.is_empty() {
            return Vec::new();
        }
        let first = self.next_id;
        self.offers.retain(|row| row.is_current(now));
        let events: Vec<_> = requests
            .par_iter()
            .enumerate()
            .map(|(offset, &(terms, contract))| {
                let endorsement = Endorsement {
                    id: first + offset as u64,
                    terms,
                    debtor: contract.debtor,
                    repayment_good: contract.good,
                    repayment_quantity: NonZeroU64::new(contract.quantity - contract.delivered)
                        .expect("validated outstanding promise"),
                    due_millis: contract.due,
                    offered_at_millis: now,
                    acknowledged_at_millis: None,
                    purchased_at_millis: None,
                };
                Event {
                    actor: terms.seller,
                    at_millis: now,
                    endorsement,
                    outcome: Outcome::Proposed,
                }
            })
            .collect();
        self.next_id += events.len() as u64;
        self.offers.extend(events.iter().map(|row| row.endorsement));
        events
    }

    pub fn position(&self, id: u64, now: u64) -> Option<usize> {
        let slot = self.offers.binary_search_by_key(&id, |row| row.id).ok()?;
        self.offers[slot].is_current(now).then_some(slot)
    }
}
