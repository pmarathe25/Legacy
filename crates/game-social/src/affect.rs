//! Subjective reactions to personally experienced encounters.
use crate::Encounter;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::num::{NonZeroU32, NonZeroU64};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wellbeing {
    pub capacity: NonZeroU32,
    pub recovery_millis_per_point: NonZeroU64,
    pub people: Vec<Appraisal>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appraisal {
    pub person: u64,
    #[serde(default)]
    pub conversation_value: i32,
    #[serde(default)]
    pub affinity_weight: i32,
    #[serde(default)]
    pub trust_weight: i32,
    #[serde(default)]
    pub fear_weight: i32,
    #[serde(default)]
    pub obligation_weight: i32,
    #[serde(default)]
    pub pressure_value: i32,
    #[serde(default)]
    pub choice_weight: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    condition: Option<Condition>,
}

/// A point is stored as an exact quantity of recovery time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    at_millis: u128,
    stress: u128,
    satisfaction: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mood {
    pub stress: u32,
    pub satisfaction: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub person: u64,
    pub at_millis: u128,
    pub appraisal: i64,
    pub mood: Mood,
}

impl Condition {
    fn recovered(mut self, now: u128) -> Self {
        let elapsed = now.saturating_sub(self.at_millis);
        self.stress = self.stress.saturating_sub(elapsed);
        self.satisfaction = self.satisfaction.saturating_sub(elapsed);
        self.at_millis = now;
        self
    }

    fn mood(self, unit: u128) -> Mood {
        Mood {
            stress: self.stress.div_ceil(unit) as u32,
            satisfaction: self.satisfaction.div_ceil(unit) as u32,
        }
    }
}

impl Appraisal {
    fn value(&self, attitudes: (i32, i32, u64, u64), pressured: bool) -> i64 {
        let (trust, affinity, fear, obligation) = attitudes;
        let value = i128::from(self.conversation_value)
            + i128::from(trust) * i128::from(self.trust_weight)
            + i128::from(affinity) * i128::from(self.affinity_weight)
            + i128::from(fear) * i128::from(self.fear_weight)
            + i128::from(obligation) * i128::from(self.obligation_weight)
            + i128::from(self.pressure_value) * i128::from(pressured);
        value.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    fn opening(&self, now: u128) -> Condition {
        self.condition.map_or(
            Condition {
                at_millis: now,
                stress: 0,
                satisfaction: 0,
            },
            |state| state.recovered(now),
        )
    }
}

impl Wellbeing {
    pub fn normalize(
        &mut self,
        known: impl Fn(u64) -> bool + Sync,
        now: u128,
    ) -> Result<(), String> {
        self.people.par_sort_unstable_by_key(|row| row.person);
        let limit =
            u128::from(self.capacity.get()) * u128::from(self.recovery_millis_per_point.get());
        if self
            .people
            .par_windows(2)
            .any(|rows| rows[0].person == rows[1].person)
            || self.people.par_iter().any(|row| {
                !known(row.person)
                    || row.condition.is_some_and(|state| {
                        state.at_millis > now || state.stress > limit || state.satisfaction > limit
                    })
            })
        {
            return Err("invalid personal wellbeing".into());
        }
        Ok(())
    }

    pub fn mood(&self, person: u64, now: u128) -> Option<Mood> {
        let index = self
            .people
            .binary_search_by_key(&person, |row| row.person)
            .ok()?;
        Some(
            self.people[index]
                .opening(now)
                .mood(u128::from(self.recovery_millis_per_point.get())),
        )
    }

    pub fn meeting_motive(
        &self,
        person: u64,
        now: u128,
        attitudes: (i32, i32, u64, u64),
        pressured: bool,
    ) -> i64 {
        let Ok(index) = self.people.binary_search_by_key(&person, |row| row.person) else {
            return 0;
        };
        let row = &self.people[index];
        if row.choice_weight == 0 {
            return 0;
        }
        let unit = u128::from(self.recovery_millis_per_point.get());
        let stress = row.opening(now).mood(unit).stress;
        let expected = i128::from(row.value(attitudes, pressured))
            * i128::from(row.choice_weight)
            * (1 + i128::from(stress));
        expected.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    pub fn observe(
        &mut self,
        encounters: &[Encounter],
        now: u128,
        attitudes: impl Fn(u64, u64) -> (i32, i32, u64, u64) + Sync,
    ) -> Vec<Reaction> {
        let mut experienced: Vec<_> = encounters
            .par_iter()
            .flat_map_iter(|encounter| {
                [(encounter.a, encounter.b), (encounter.b, encounter.a)]
                    .into_iter()
                    .filter_map(|(person, other)| {
                        let index = self
                            .people
                            .binary_search_by_key(&person, |row| row.person)
                            .ok()?;
                        let pressured = encounter.pressured_people().any(|actor| actor == person);
                        let appraisal =
                            self.people[index].value(attitudes(person, other), pressured);
                        (appraisal != 0).then_some((index, appraisal))
                    })
            })
            .collect();
        if experienced.is_empty() {
            return Vec::new();
        }
        // A person can experience multiple events at the same instant. Their
        // appraisals combine before applying the capacity bounds.
        experienced.par_sort_unstable_by_key(|row| row.0);
        let changes: Vec<_> = experienced
            .par_chunk_by(|a, b| a.0 == b.0)
            .map(|group| {
                (
                    group[0].0,
                    group.iter().map(|row| i128::from(row.1)).sum::<i128>(),
                )
            })
            .collect();
        let unit = u128::from(self.recovery_millis_per_point.get());
        let capacity = u128::from(self.capacity.get());
        let apply = |row: &mut Appraisal, value: i128| {
            if value == 0 {
                return None;
            }
            let mut state = row.opening(now);
            let impact = value.unsigned_abs().min(capacity) * unit;
            let limit = capacity * unit;
            if value > 0 {
                state.stress = state.stress.saturating_sub(impact);
                state.satisfaction = (state.satisfaction + impact).min(limit);
            } else {
                state.stress = (state.stress + impact).min(limit);
                state.satisfaction = state.satisfaction.saturating_sub(impact);
            }
            row.condition = Some(state);
            Some(Reaction {
                person: row.person,
                at_millis: now,
                appraisal: value.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
                mood: state.mood(unit),
            })
        };
        if changes.len() <= 64 {
            changes
                .into_iter()
                .filter_map(|(index, value)| apply(&mut self.people[index], value))
                .collect()
        } else {
            self.people
                .par_iter_mut()
                .enumerate()
                .filter_map(|(index, row)| {
                    let slot = changes
                        .binary_search_by_key(&index, |change| change.0)
                        .ok()?;
                    apply(row, changes[slot].1)
                })
                .collect()
        }
    }
}
