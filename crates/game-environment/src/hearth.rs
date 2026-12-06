//! Physical hearths and people's independent inclinations to spend fuel.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::num::{NonZeroU32, NonZeroU64};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hearth {
    pub store: u64,
    pub fuel: u32,
    pub quantity: NonZeroU64,
    pub burn_millis: NonZeroU64,
    pub warmth_millicelsius: NonZeroU32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warm_until_millis: Option<u128>,
}

impl Hearth {
    pub fn warmth_at(&self, now: u128) -> i32 {
        if self.warm_until_millis.is_some_and(|until| now < until) {
            self.warmth_millicelsius.get() as i32
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FuelChoice {
    pub person: u64,
    pub store: u64,
    pub cold_at_or_below_celsius: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hearths {
    pub fixtures: Vec<Hearth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<FuelChoice>,
}

impl Hearths {
    pub fn normalize(&mut self) {
        self.fixtures.sort_unstable_by_key(|row| row.store);
        self.choices.sort_unstable_by_key(|row| row.person);
    }

    pub fn validate(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
        known_store: impl Fn(u64) -> bool,
    ) -> Result<(), String> {
        if self
            .fixtures
            .windows(2)
            .any(|rows| rows[0].store >= rows[1].store)
            || self.fixtures.iter().any(|fixture| {
                !known_store(fixture.store)
                    || !goods.contains(&fixture.fuel)
                    || fixture.warmth_millicelsius.get() > i32::MAX as u32
            })
            || self
                .choices
                .windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self.choices.iter().any(|choice| {
                !people.contains(&choice.person) || self.fixture(choice.store).is_none()
            })
        {
            return Err("invalid hearth or personal fuel choice".into());
        }
        Ok(())
    }

    pub fn fixture(&self, store: u64) -> Option<&Hearth> {
        self.fixtures
            .binary_search_by_key(&store, |row| row.store)
            .ok()
            .map(|index| &self.fixtures[index])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FuelBurned {
    pub actor: u64,
    pub store: u64,
    pub fuel: u32,
    pub quantity: u64,
    pub at_millis: u128,
    pub warm_until_millis: u128,
}
