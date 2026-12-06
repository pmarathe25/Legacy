//! Personal ground caches and the goods a person is willing to leave behind.
use game_lots::{Container, Footprints};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    pub willing: bool,
    pub desired_free_space: NonZeroU64,
    pub capacity: NonZeroU64,
    #[serde(default)]
    pub keep_food_portions: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cache {
    pub person: u64,
    pub region: u64,
    pub store: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caches {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferences: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Cache>,
}

impl Caches {
    pub fn get(&self, person: u64, region: u64) -> Option<Cache> {
        let slot = self
            .places
            .binary_search_by_key(&(person, region), |row| (row.person, row.region))
            .ok()?;
        Some(self.places[slot])
    }

    pub fn validate(
        &self,
        person_exists: impl Fn(u64) -> bool + Sync,
        location: impl Fn(u64) -> Option<(u64, u64)> + Sync,
    ) -> Result<(), &'static str> {
        if self
            .preferences
            .par_windows(2)
            .any(|rows| rows[0].person >= rows[1].person)
            || self
                .preferences
                .par_iter()
                .any(|row| !person_exists(row.person))
            || self
                .places
                .par_windows(2)
                .any(|rows| (rows[0].person, rows[0].region) >= (rows[1].person, rows[1].region))
            || self.places.par_iter().any(|row| {
                !person_exists(row.person) || location(row.store) != Some((row.person, row.region))
            })
        {
            return Err("invalid personal ground cache");
        }
        let mut ids: Vec<_> = self.places.par_iter().map(|row| row.store).collect();
        ids.par_sort_unstable();
        if ids.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("ground cache is named by more than one person");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Surplus {
    pub good: u32,
    pub quantity: u64,
}

impl Preference {
    /// Keep selected rations and identified possessions in the carried pack.
    pub fn surplus(
        self,
        carried: &Container,
        cache_space: u64,
        footprints: &Footprints,
        now: u64,
        portion_size: impl Fn(u32) -> Option<u64>,
    ) -> Vec<Surplus> {
        let mut left = self
            .desired_free_space
            .get()
            .saturating_sub(carried.capacity - carried.used);
        if !self.willing
            || left == 0
            || cache_space < left
            || self.desired_free_space.get() > carried.capacity
        {
            return Vec::new();
        }
        let mut options: Vec<_> = carried
            .lots
            .chunk_by(|a, b| a.good == b.good)
            .filter_map(|batch| {
                let good = batch[0].good;
                if batch.iter().any(|lot| lot.item.is_some()) {
                    return None;
                }
                let available = batch
                    .iter()
                    .filter(|lot| lot.expires_at.is_none_or(|expires| now < expires))
                    .map(|lot| lot.quantity)
                    .sum::<u64>();
                let portion = portion_size(good);
                let quantity = available
                    .saturating_sub(portion.unwrap_or(0).saturating_mul(self.keep_food_portions));
                (quantity != 0).then_some((
                    portion.is_some(),
                    footprints.admitted(good, quantity),
                    good,
                    quantity,
                ))
            })
            .collect();
        options.sort_unstable_by_key(|&(edible, size, good, _)| (edible, Reverse(size), good));
        let mut space = cache_space;
        let mut selected = Vec::new();
        for (_, _, good, available) in options {
            let quantity = available
                .min(footprints.fit(space, good))
                .min(left.div_ceil(footprints.units(good)));
            if quantity == 0 {
                continue;
            }
            let freed = footprints.admitted(good, quantity);
            selected.push(Surplus { good, quantity });
            left = left.saturating_sub(freed);
            space -= freed;
            if left == 0 {
                return selected;
            }
        }
        Vec::new()
    }
}
