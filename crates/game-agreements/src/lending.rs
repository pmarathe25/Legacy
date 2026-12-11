//! Offers of real goods in exchange for a personally accepted future promise.
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoanTerms {
    pub lender: u64,
    pub borrower: u64,
    pub principal_good: u32,
    pub principal_quantity: NonZeroU64,
    pub repayment_good: u32,
    pub repayment_quantity: NonZeroU64,
    pub repay_after_millis: NonZeroU64,
    pub offer_duration_millis: NonZeroU64,
}

impl LoanTerms {
    pub fn validate(self, people: &HashSet<u64>, goods: &HashSet<u32>) -> bool {
        self.lender != self.borrower
            && people.contains(&self.lender)
            && people.contains(&self.borrower)
            && goods.contains(&self.principal_good)
            && goods.contains(&self.repayment_good)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoanOffer {
    pub id: u64,
    pub at_millis: u64,
    pub terms: LoanTerms,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reserve: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl LoanOffer {
    pub fn is_open(self, now: u64) -> bool {
        self.at_millis <= now && now - self.at_millis < self.terms.offer_duration_millis.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LendingChoice {
    pub terms: LoanTerms,
    pub willing: bool,
    /// This person may claim they can lend even when their own reserve leaves too little.
    #[serde(default, skip_serializing_if = "is_false")]
    pub allow_unbacked_offer: bool,
    #[serde(default)]
    pub min_trust: Option<i32>,
    #[serde(default)]
    pub reserve: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorrowingChoice {
    pub person: u64,
    pub willing: bool,
    #[serde(default)]
    pub min_hunger: u32,
    pub max_repayment: NonZeroU64,
    /// Compare offers by this person's own experience of demand for each good.
    #[serde(default, skip_serializing_if = "is_false")]
    pub consider_resale: bool,
    #[serde(default)]
    pub min_trust: Option<i32>,
    #[serde(default)]
    pub pressure_threshold: Option<NonZeroU64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lending {
    #[serde(default = "first_offer")]
    pub next_offer: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<LoanOffer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lending_choices: Vec<LendingChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borrowing_choices: Vec<BorrowingChoice>,
    #[serde(default, skip_serializing_if = "super::endorsement::Endorsements::is_empty")]
    pub endorsements: super::endorsement::Endorsements,
}

fn first_offer() -> u64 {
    1
}

impl Default for Lending {
    fn default() -> Self {
        Self {
            next_offer: first_offer(),
            offers: Vec::new(),
            lending_choices: Vec::new(),
            borrowing_choices: Vec::new(),
            endorsements: super::endorsement::Endorsements::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Accept,
    Decline,
    Withdraw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Offered,
    Funded { promise: u64 },
    Unavailable,
    Declined,
    Withdrawn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at_millis: u64,
    pub actor: u64,
    pub offer: LoanOffer,
    pub outcome: Outcome,
}

impl Lending {
    pub fn validate(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
        now: u64,
    ) -> Result<(), &'static str> {
        let lenders: HashSet<_> = self.offers.par_iter().map(|row| row.terms.lender).collect();
        if self.next_offer == 0
            || lenders.len() != self.offers.len()
            || self
                .offers
                .par_windows(2)
                .any(|rows| rows[0].id >= rows[1].id)
            || self.offers.par_iter().any(|offer| {
                offer.id == 0
                    || offer.id >= self.next_offer
                    || offer.at_millis > now
                    || !offer.terms.validate(people, goods)
            })
            || self
                .lending_choices
                .par_windows(2)
                .any(|rows| rows[0].terms.lender >= rows[1].terms.lender)
            || self
                .lending_choices
                .par_iter()
                .any(|choice| !choice.terms.validate(people, goods))
            || self
                .borrowing_choices
                .par_windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self
                .borrowing_choices
                .par_iter()
                .any(|choice| !people.contains(&choice.person))
        {
            return Err("invalid personal loan state");
        }
        Ok(())
    }

    pub fn offer(&self, id: u64, now: u64) -> Option<LoanOffer> {
        let slot = self.offers.binary_search_by_key(&id, |row| row.id).ok()?;
        let offer = self.offers[slot];
        offer.is_open(now).then_some(offer)
    }

    pub fn can_append(&self, count: usize) -> Result<(), &'static str> {
        self.next_offer
            .checked_add(count as u64)
            .ok_or("loan offer id overflow")?;
        Ok(())
    }

    /// Terms are ordered by the caller after each lender makes a personal choice.
    pub fn append(&mut self, terms: &[(LoanTerms, u64)], now: u64) -> Vec<Event> {
        if terms.is_empty() {
            return Vec::new();
        }
        let first = self.next_offer;
        let events: Vec<_> = terms
            .par_iter()
            .enumerate()
            .map(|(index, &(terms, reserve))| Event {
                actor: terms.lender,
                at_millis: now,
                offer: LoanOffer {
                    id: first + index as u64,
                    at_millis: now,
                    terms,
                    reserve,
                },
                outcome: Outcome::Offered,
            })
            .collect();
        self.next_offer += events.len() as u64;
        self.offers.extend(events.iter().map(|event| event.offer));
        events
    }

    pub fn remove(&mut self, ids: &[u64]) {
        match ids {
            [] => {}
            [id] => {
                if let Ok(slot) = self.offers.binary_search_by_key(id, |row| row.id) {
                    self.offers.remove(slot);
                }
            }
            _ => {
                self.offers = self
                    .offers
                    .par_iter()
                    .copied()
                    .filter(|row| ids.binary_search(&row.id).is_err())
                    .collect();
            }
        }
    }
}
