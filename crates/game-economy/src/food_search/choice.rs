use game_economy_knowledge::{Record, StockTime};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::num::NonZeroU64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelChoice {
    pub person: u64,
    pub min_hunger: Option<u32>,
    pub time_unit_millis: NonZeroU64,
    pub food_weight: i32,
    pub duration_cost: i32,
    #[serde(default)]
    pub age_cost: i32,
    #[serde(default)]
    pub testimony_cost: i32,
    #[serde(default)]
    pub continuation_value: i32,
    #[serde(default)]
    pub stay_value: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frontier: Option<FrontierChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub destinations: Vec<DestinationValue>,
}

/// The person's willingness to explore a road without a current food report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrontierChoice {
    pub min_hunger: u32,
    pub value: i32,
    #[serde(default)]
    pub hunger_weight: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DestinationValue {
    pub region: u64,
    pub value: i32,
}

impl TravelChoice {
    pub(super) fn valid(&self, routes: &HashSet<u64>) -> bool {
        let mut seen = HashSet::new();
        self.destinations
            .iter()
            .all(|row| routes.contains(&row.region) && seen.insert(row.region))
    }

    pub(super) fn score(
        &self,
        record: &Record,
        time: StockTime,
        duration_millis: u128,
        continuing: bool,
    ) -> i128 {
        let age = self.units(record.age_millis(time).unwrap_or_default());
        let testimony = record.learned_from.is_some() || record.witness != self.person;
        i128::from(record.food) * i128::from(self.food_weight)
            - self.units(duration_millis) * i128::from(self.duration_cost)
            - age * i128::from(self.age_cost)
            - i128::from(self.testimony_cost) * i128::from(testimony)
            + i128::from(self.continuation_value) * i128::from(continuing)
            + self.bias(record.region)
    }

    pub(super) fn scout_score(
        &self,
        region: u64,
        duration_millis: u128,
        hunger: u32,
    ) -> Option<i128> {
        let frontier = self.frontier.filter(|row| hunger >= row.min_hunger)?;
        let eagerness =
            i128::from(hunger - frontier.min_hunger) * i128::from(frontier.hunger_weight);
        Some(
            i128::from(frontier.value) + eagerness + self.bias(region)
                - self.units(duration_millis) * i128::from(self.duration_cost),
        )
    }

    fn units(&self, millis: u128) -> i128 {
        let count = millis / u128::from(self.time_unit_millis.get());
        i128::from(u64::try_from(count).unwrap_or(u64::MAX))
    }

    fn bias(&self, region: u64) -> i128 {
        self.destinations
            .iter()
            .find(|row| row.region == region)
            .map_or(0, |row| i128::from(row.value))
    }
}
