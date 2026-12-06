//! Individual preferences for selling, buying, and recognizing promises.
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seller {
    pub person: u64,
    pub purchaser: u64,
    pub willing: bool,
    pub price_good: u32,
    pub price_quantity: NonZeroU64,
    pub lifetime_millis: NonZeroU64,
    #[serde(default)]
    pub minimum_outstanding: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purchaser {
    pub person: u64,
    pub willing: bool,
    pub maximum_price: NonZeroU64,
    #[serde(default)]
    pub min_debtor_trust: Option<i32>,
    #[serde(default)]
    pub pressure_threshold: Option<NonZeroU64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Debtor {
    pub person: u64,
    pub willing: bool,
    #[serde(default)]
    pub min_purchaser_trust: Option<i32>,
    #[serde(default)]
    pub pressure_threshold: Option<NonZeroU64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sellers: Vec<Seller>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub purchasers: Vec<Purchaser>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub debtors: Vec<Debtor>,
}

impl Choices {
    pub(super) fn validate(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
    ) -> Result<(), &'static str> {
        if self
            .sellers
            .windows(2)
            .any(|rows| rows[0].person >= rows[1].person)
            || self.sellers.iter().any(|row| {
                row.person == row.purchaser
                    || !people.contains(&row.person)
                    || !people.contains(&row.purchaser)
                    || !goods.contains(&row.price_good)
            })
            || self
                .purchasers
                .windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self
                .purchasers
                .iter()
                .any(|row| !people.contains(&row.person))
            || self
                .debtors
                .windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self.debtors.iter().any(|row| !people.contains(&row.person))
        {
            return Err("invalid personal endorsement preferences");
        }
        Ok(())
    }
}

impl Purchaser {
    pub fn considers(self, price: NonZeroU64, trust: i32, pressure: u64) -> bool {
        price <= self.maximum_price
            && ((self.willing && self.min_debtor_trust.is_none_or(|limit| trust >= limit))
                || self
                    .pressure_threshold
                    .is_some_and(|threshold| pressure >= threshold.get()))
    }
}

impl Debtor {
    pub fn considers(self, trust: i32, pressure: u64) -> bool {
        (self.willing && self.min_purchaser_trust.is_none_or(|limit| trust >= limit))
            || self
                .pressure_threshold
                .is_some_and(|threshold| pressure >= threshold.get())
    }
}
