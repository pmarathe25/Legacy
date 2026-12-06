//! Carried load and injury can lengthen an individual's road journey.
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pace {
    #[serde(default)]
    pub full_load_additional_per_thousand: u32,
    #[serde(default)]
    pub full_injury_additional_per_thousand: u32,
}

impl Pace {
    /// Compute the duration of one distance unit at departure.
    pub fn duration(
        self,
        base: NonZeroU64,
        (used, capacity): (u64, u64),
        (health, maximum_health): (u32, u32),
    ) -> NonZeroU64 {
        let load = u128::from(used.min(capacity))
            * u128::from(self.full_load_additional_per_thousand)
            / u128::from(capacity.max(1));
        let injury = u128::from(maximum_health.saturating_sub(health))
            * u128::from(self.full_injury_additional_per_thousand)
            / u128::from(maximum_health.max(1));
        let millis = (u128::from(base.get()) * (1000 + load + injury)).div_ceil(1000);
        NonZeroU64::new(millis.min(u128::from(u64::MAX)) as u64).expect("positive travel time")
    }
}
