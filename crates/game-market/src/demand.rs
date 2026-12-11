//! Personal evidence that someone accepted a good in a completed exchange.
use crate::Offer;
use game_production_model::Good;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

const COUNTERPARTIES: usize = 64;

pub type ResaleValue<'a> = dyn Fn(u64, u32) -> u64 + Sync + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    pub retain_millis: NonZeroU64,
    pub resale_weight: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    pub good: u32,
    pub counterparty: u64,
    pub at_millis: u128,
    pub offer: u64,
}

impl Acceptance {
    fn key(self) -> (u32, u64) {
        (self.good, self.counterparty)
    }

    fn newest(self) -> (u128, u64) {
        (self.at_millis, self.offer)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trader {
    preference: Preference,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    accepted: Vec<Acceptance>,
}

impl Trader {
    fn goods_range(&self, good: u32) -> std::ops::Range<usize> {
        let first = self.accepted.partition_point(|row| row.good < good);
        let last = self.accepted.partition_point(|row| row.good <= good);
        first..last
    }

    fn remember(&mut self, observations: &[(usize, Acceptance)]) {
        for same_good in observations.chunk_by(|a, b| a.1.good == b.1.good) {
            let range = self.goods_range(same_good[0].1.good);
            let mut entries = self.accepted[range.clone()].to_vec();
            entries.extend(same_good.iter().map(|row| row.1));
            entries.sort_unstable_by_key(|row| (row.counterparty, std::cmp::Reverse(row.newest())));
            entries.dedup_by_key(|row| row.counterparty);
            if entries.len() > COUNTERPARTIES {
                entries.select_nth_unstable_by_key(COUNTERPARTIES, |row| {
                    (std::cmp::Reverse(row.newest()), row.counterparty)
                });
                entries.truncate(COUNTERPARTIES);
                entries.sort_unstable_by_key(|row| row.counterparty);
            }
            self.accepted.splice(range, entries);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Demand {
    traders: Vec<Trader>,
}

impl Demand {
    pub fn new(mut preferences: Vec<Preference>) -> Self {
        preferences.sort_unstable_by_key(|row| row.person);
        Self {
            traders: preferences
                .into_iter()
                .map(|preference| Trader {
                    preference,
                    accepted: Vec::new(),
                })
                .collect(),
        }
    }

    pub fn validate(
        &self,
        person_exists: impl Fn(u64) -> bool + Sync,
        goods: &HashSet<u32>,
        now: Option<u128>,
        next_offer: u64,
    ) -> Result<(), &'static str> {
        if self
            .traders
            .par_windows(2)
            .any(|rows| rows[0].preference.person >= rows[1].preference.person)
            || self.traders.par_iter().any(|trader| {
                let person = trader.preference.person;
                !person_exists(person)
                    || trader
                        .accepted
                        .windows(2)
                        .any(|rows| rows[0].key() >= rows[1].key())
                    || trader.accepted.iter().any(|row| {
                        row.counterparty == person
                            || row.offer >= next_offer
                            || !goods.contains(&row.good)
                            || !person_exists(row.counterparty)
                            || now.is_some_and(|now| row.at_millis > now)
                    })
                    || trader
                        .accepted
                        .chunk_by(|a, b| a.good == b.good)
                        .any(|group| group.len() > COUNTERPARTIES)
            })
        {
            return Err("invalid personal memory of trade demand");
        }
        Ok(())
    }

    fn trader(&self, person: u64) -> Option<usize> {
        self.traders
            .binary_search_by_key(&person, |row| row.preference.person)
            .ok()
    }

    pub fn records_for(&self, person: u64) -> &[Acceptance] {
        self.trader(person)
            .map_or(&[], |slot| &self.traders[slot].accepted)
    }

    /// Estimate resale value from personally witnessed trades and expected durability.
    pub fn value(
        &self,
        person: u64,
        good: u32,
        now: u128,
        footprint: u64,
        expected_life_millis: Option<u128>,
    ) -> u64 {
        let Some(slot) = self.trader(person) else {
            return 0;
        };
        let trader = &self.traders[slot];
        let horizon = u128::from(trader.preference.retain_millis.get());
        let duration = expected_life_millis.unwrap_or(horizon).min(horizon);
        let weight: u128 = trader.accepted[trader.goods_range(good)]
            .iter()
            .map(|row| horizon.saturating_sub(now.saturating_sub(row.at_millis)) * 1000 / horizon)
            .sum();
        let resale = weight * u128::from(trader.preference.resale_weight) * duration
            / (1000 * horizon)
            / u128::from(footprint.max(1));
        u64::try_from(resale).unwrap_or(u64::MAX)
    }

    /// Apply the known good's physical portability and ordinary shelf life.
    pub fn value_for_good(
        &self,
        person: u64,
        good: u32,
        now: u128,
        footprint: u64,
        goods: &[Good],
    ) -> u64 {
        let lifetime = goods
            .binary_search_by_key(&good, |row| row.id)
            .ok()
            .and_then(|slot| goods[slot].food.as_ref()?.shelf_days)
            .map(|days| u128::from(days) * 86_400_000);
        self.value(person, good, now, footprint, lifetime)
    }

    /// Learn from physical bilateral receipts, using the original settlement time on replay.
    pub fn observe(&mut self, accepted: &[&Offer], now: u128) {
        if self.traders.is_empty() || accepted.is_empty() {
            return;
        }
        let mut updates: Vec<_> = accepted
            .par_iter()
            .filter(|row| !row.give.is_empty() && !row.receive.is_empty())
            .flat_map_iter(|row| {
                [
                    (row.proposer, row.recipient, &row.give),
                    (row.recipient, row.proposer, &row.receive),
                ]
                .into_iter()
                .filter_map(|(person, counterparty, goods)| {
                    Some((self.trader(person)?, counterparty, goods))
                })
                .flat_map(move |(slot, counterparty, goods)| {
                    goods.iter().map(move |good| {
                        (
                            slot,
                            Acceptance {
                                counterparty,
                                good: good.good,
                                at_millis: now,
                                offer: row.id,
                            },
                        )
                    })
                })
            })
            .collect();
        updates.par_sort_unstable_by_key(|row| (row.0, row.1.key(), row.1.offer));
        if let (Some(first), Some(last)) = (updates.first(), updates.last()) {
            publish(&mut self.traders[first.0..=last.0], first.0, &updates);
        }
    }
}

fn publish(traders: &mut [Trader], first: usize, updates: &[(usize, Acceptance)]) {
    if updates.len() > 32 {
        let middle = updates[updates.len() / 2].0;
        let split = updates.partition_point(|row| row.0 < middle);
        if split > 0 {
            let (left, right) = traders.split_at_mut(middle - first);
            rayon::join(
                || publish(left, first, &updates[..split]),
                || publish(right, middle, &updates[split..]),
            );
            return;
        }
    }
    for group in updates.chunk_by(|a, b| a.0 == b.0) {
        traders[group[0].0 - first].remember(group);
    }
}
