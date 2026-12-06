//! Rations are an individual's preferred carried reserve on their own trip.
use crate::{DeliveryAcquisition, elapsed::SupplyNeed};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvisionChoice {
    pub person: u64,
    pub good: u32,
    pub target: NonZeroU64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_store: Option<u64>,
    #[serde(default)]
    pub disregard_claims: bool,
}

/// Which personally chosen errand led to a visit to a known store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupplyVisit {
    pub itinerary: u64,
    pub store: u64,
    pub for_provisions: bool,
}

impl ProvisionChoice {
    pub(super) fn supply_need(self) -> SupplyNeed {
        SupplyNeed {
            recipient: None,
            good: self.good,
            desired: self.target.get(),
            choice: DeliveryAcquisition {
                willing: true,
                pressure_threshold: None,
                disregard_claims: self.disregard_claims,
                known_store: self.known_store,
            },
        }
    }
}
