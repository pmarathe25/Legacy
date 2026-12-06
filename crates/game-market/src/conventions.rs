//! Personally learned meanings for a unit of goods seen in a trade.
use crate::Offer;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    /// Repeated receipt of this quantity can motivate adopting it as a unit.
    pub adopt_after: Option<NonZeroU64>,
    /// This person may revise their convention after hearing a trusted speaker.
    pub min_teacher_trust: Option<i32>,
    #[serde(default)]
    pub share: bool,
    #[serde(default)]
    pub adapt_by: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub person: u64,
    pub good: u32,
    pub seen_quantity: Option<NonZeroU64>,
    pub repeats: u64,
    pub quantity: Option<NonZeroU64>,
    pub learned_from: Option<u64>,
}

impl Unit {
    fn new(person: u64, good: u32) -> Self {
        Self {
            person,
            good,
            seen_quantity: None,
            repeats: 0,
            quantity: None,
            learned_from: None,
        }
    }

    fn key(self) -> (u64, u32) {
        (self.person, self.good)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub person: u64,
    pub good: u32,
    pub quantity: NonZeroU64,
    pub at_millis: u128,
    pub source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Trade { offer: u64 },
    Taught { speaker: u64, offered: NonZeroU64 },
    Chosen,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conventions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferences: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Unit>,
}

pub struct Observations {
    pub edits: Vec<Unit>,
    pub changes: Vec<Change>,
}

impl Conventions {
    pub fn validate(
        &self,
        contains: impl Fn(u64) -> bool + Sync,
        goods: &HashSet<u32>,
    ) -> Result<(), &'static str> {
        if self
            .preferences
            .par_windows(2)
            .any(|rows| rows[0].person >= rows[1].person)
            || self.preferences.par_iter().any(|row| !contains(row.person))
            || self
                .units
                .par_windows(2)
                .any(|rows| rows[0].key() >= rows[1].key())
            || self.units.par_iter().any(|row| {
                !contains(row.person)
                    || !goods.contains(&row.good)
                    || row.seen_quantity.is_some() != (row.repeats > 0)
                    || row.learned_from.is_some_and(|speaker| {
                        speaker == row.person || !contains(speaker) || row.quantity.is_none()
                    })
            })
        {
            return Err("invalid personal trade conventions");
        }
        Ok(())
    }

    pub fn preference(&self, person: u64) -> Option<Preference> {
        let index = self
            .preferences
            .binary_search_by_key(&person, |row| row.person)
            .ok()?;
        Some(self.preferences[index])
    }

    pub fn units_for(&self, person: u64) -> &[Unit] {
        let first = self.units.partition_point(|row| row.person < person);
        let last = self.units.partition_point(|row| row.person <= person);
        &self.units[first..last]
    }

    pub fn unit(&self, person: u64, good: u32) -> Option<Unit> {
        let index = self
            .units
            .binary_search_by_key(&(person, good), |row| row.key())
            .ok()?;
        Some(self.units[index])
    }

    /// Prepare personal observations only for real two-way trades.
    pub fn observe_exchanges(
        &self,
        accepted: &[&Offer],
        now: u128,
        is_controlled: impl Fn(u64) -> bool + Sync,
    ) -> Observations {
        let mut observations: Vec<_> = accepted
            .par_iter()
            .filter(|row| !row.give.is_empty() && !row.receive.is_empty())
            .flat_map_iter(|row| {
                [row.proposer, row.recipient]
                    .into_iter()
                    .filter(|&person| self.preference(person).is_some() || is_controlled(person))
                    .flat_map(move |person| {
                        row.give
                            .iter()
                            .chain(&row.receive)
                            .filter_map(move |amount| {
                                NonZeroU64::new(amount.quantity)
                                    .map(|quantity| ((person, amount.good), row.id, quantity))
                            })
                    })
            })
            .collect();
        observations.par_sort_unstable();
        let rows: Vec<_> = observations
            .par_chunk_by(|a, b| a.0 == b.0)
            .map(|group| {
                let (person, good) = group[0].0;
                let mut unit = self
                    .unit(person, good)
                    .unwrap_or_else(|| Unit::new(person, good));
                let adoption = (!is_controlled(person))
                    .then(|| self.preference(person).and_then(|row| row.adopt_after))
                    .flatten();
                let mut changes = Vec::new();
                for &(_, offer, quantity) in group {
                    unit.repeats = if unit.seen_quantity == Some(quantity) {
                        unit.repeats.saturating_add(1)
                    } else {
                        unit.seen_quantity = Some(quantity);
                        1
                    };
                    if adoption.is_some_and(|needed| unit.repeats >= needed.get())
                        && unit.quantity != Some(quantity)
                    {
                        unit.quantity = Some(quantity);
                        unit.learned_from = None;
                        changes.push(Change {
                            person,
                            good,
                            quantity,
                            at_millis: now,
                            source: Source::Trade { offer },
                        });
                    }
                }
                (unit, changes)
            })
            .collect();
        let (edits, changes): (Vec<_>, Vec<_>) = rows.into_par_iter().unzip();
        Observations {
            edits,
            changes: changes.into_par_iter().flatten().collect(),
        }
    }

    pub fn choose_unit(
        &mut self,
        person: u64,
        good: u32,
        quantity: NonZeroU64,
        now: u128,
    ) -> Option<Change> {
        let mut row = self.unit(person, good)?;
        row.quantity = Some(quantity);
        row.learned_from = None;
        self.publish(vec![row]);
        Some(Change {
            person,
            good,
            quantity,
            at_millis: now,
            source: Source::Chosen,
        })
    }

    pub fn learn_from_speaker(
        &self,
        speaker: u64,
        listener: u64,
        good: u32,
        offered: NonZeroU64,
        trust: i32,
        now: u128,
    ) -> Option<(Unit, Change)> {
        let choice = self.preference(listener)?;
        if speaker == listener || trust < choice.min_teacher_trust? {
            return None;
        }
        let quantity = NonZeroU64::new(offered.get().saturating_add_signed(choice.adapt_by))?;
        let mut row = self
            .unit(listener, good)
            .unwrap_or_else(|| Unit::new(listener, good));
        if row.quantity == Some(quantity) {
            return None;
        }
        row.quantity = Some(quantity);
        row.learned_from = Some(speaker);
        Some((
            row,
            Change {
                person: listener,
                good,
                quantity,
                at_millis: now,
                source: Source::Taught { speaker, offered },
            },
        ))
    }

    pub fn publish(&mut self, mut edits: Vec<Unit>) {
        if edits.len() <= 8 {
            for &row in edits.iter() {
                match self
                    .units
                    .binary_search_by_key(&row.key(), |entry| entry.key())
                {
                    Ok(slot) => self.units[slot] = row,
                    Err(slot) => self.units.insert(slot, row),
                }
            }
        } else {
            let mut units: Vec<_> = self
                .units
                .par_iter()
                .copied()
                .filter(|row| {
                    edits
                        .binary_search_by_key(&row.key(), |edit| edit.key())
                        .is_err()
                })
                .collect();
            units.append(&mut edits);
            units.par_sort_unstable_by_key(|row| row.key());
            self.units = units;
        }
    }
}
