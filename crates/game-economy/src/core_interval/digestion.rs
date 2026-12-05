//! Lazy stomach contents updated only when a person actually eats.
use game_production_model::Good;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Digestion {
    pub capacity: u64,
    pub clearing_units: u64,
    pub clearing_millis: u64,
    pub discomfort: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub individual_capacity: BTreeMap<u64, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stomachs: BTreeMap<u64, Stomach>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stomach {
    /// Portion units scaled by the clearing period, including partial units.
    pub load: u128,
    pub at_millis: u128,
}

impl Digestion {
    pub(super) fn validate(&self, people: &HashSet<u64>, now: u128) -> Result<(), String> {
        if self.capacity == 0
            || self.clearing_millis == 0
            || self.clearing_units == 0
            || self
                .individual_capacity
                .iter()
                .any(|(person, &size)| !people.contains(person) || size == 0)
            || self.stomachs.iter().any(|(person, row)| {
                !people.contains(person) || row.at_millis > now || row.load == 0
            })
        {
            return Err("invalid elapsed digestion state".into());
        }
        Ok(())
    }

    fn volume(&self, units: u64) -> u128 {
        u128::from(units) * u128::from(self.clearing_millis)
    }

    fn remaining(&self, person: u64, now: u128) -> u128 {
        self.stomachs.get(&person).map_or(0, |row| {
            let cleared = now
                .saturating_sub(row.at_millis)
                .saturating_mul(u128::from(self.clearing_units));
            row.load.saturating_sub(cleared)
        })
    }

    fn capacity_for(&self, person: u64) -> u128 {
        self.volume(
            self.individual_capacity
                .get(&person)
                .copied()
                .unwrap_or(self.capacity),
        )
    }

    pub(super) fn fullness_per_mille(&self, person: u64, now: u128) -> u64 {
        let ratio = self.remaining(person, now).saturating_mul(1_000) / self.capacity_for(person);
        u64::try_from(ratio).unwrap_or(u64::MAX)
    }

    pub(super) fn meal_value(&self, person: u64, hunger: u32, portion: u64, now: u128) -> i64 {
        let capacity = self.capacity_for(person);
        let after = self
            .remaining(person, now)
            .saturating_add(self.volume(portion));
        let excess = after.saturating_sub(capacity);
        let penalty = excess.saturating_mul(u128::from(self.discomfort)) / capacity;
        i64::from(hunger).saturating_sub(i64::try_from(penalty).unwrap_or(i64::MAX))
    }

    pub(super) fn swallow(&self, person: u64, good: u32, goods: &[Good], now: u128) -> Stomach {
        let slot = goods
            .binary_search_by_key(&good, |row| row.id)
            .expect("validated edible good");
        let portion = goods[slot]
            .food
            .as_ref()
            .expect("validated food portion")
            .portion;
        Stomach {
            load: self
                .remaining(person, now)
                .saturating_add(self.volume(portion)),
            at_millis: now,
        }
    }
}
