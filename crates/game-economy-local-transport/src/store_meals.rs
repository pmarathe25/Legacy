//! Individual inclinations to eat from a reachable store.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    pub store: u64,
    pub willing: bool,
    #[serde(default)]
    pub min_hunger: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meal {
    pub person: u64,
    pub store: u64,
    pub good: u32,
    pub quantity: u64,
    pub at_millis: u128,
}
