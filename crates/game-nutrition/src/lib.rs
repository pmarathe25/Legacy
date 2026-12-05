//! Individual nutrient reserves, with no shared ownership or institutional rules.
pub use game_production_model::FoodEffect;
pub use game_production_model::NUTRIENT_NAMES as NAMES;
use game_production_model::{Good, is_named_nutrient};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub type Nutrients = [u32; 6];

pub fn amounts(source: &BTreeMap<String, u32>) -> Nutrients {
    NAMES.map(|name| source.get(name).copied().unwrap_or(0))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// Apply metabolism and deficiency damage on multiples of this many ticks.
    #[serde(default)]
    pub interval: u64,
    /// Apply metabolism at multiples of this duration from the simulation epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_millis: Option<u64>,
    /// Time between actual consumption and its separate health effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_effect_delay_millis: Option<u64>,
    pub capacity: Nutrients,
    pub initial: Nutrients,
    pub metabolism: Nutrients,
    pub minimum: Nutrients,
    pub deficiency_damage: u32,
    /// Nutrients in one meal from the abstract regional or carried food supply.
    pub scalar_meal: Nutrients,
    /// Additional dietary dimensions identified by stable names in food catalogs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub named: BTreeMap<String, NamedRule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedRule {
    pub id: u32,
    pub capacity: u32,
    pub initial: u32,
    pub metabolism: u32,
    pub minimum: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub person: u64,
    pub reserves: Nutrients,
    /// Only values that differ from their named rule's initial reserve are stored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nutrition {
    pub rules: Rules,
    #[serde(default)]
    pub people: Vec<Person>,
}

pub struct Intake(Vec<Person>);

impl Nutrition {
    pub fn validate(&self, people: &HashSet<u64>) -> Result<(), &'static str> {
        let invalid_cadence = match self.rules.interval_millis {
            Some(millis) => millis == 0 || self.rules.interval != 0,
            None => self.rules.interval == 0,
        };
        let mut named: Vec<_> = self.rules.named.values().collect();
        named.sort_unstable_by_key(|row| row.id);
        if invalid_cadence
            || !named.is_empty() && self.rules.interval_millis.is_none()
            || named.windows(2).any(|pair| pair[0].id == pair[1].id)
            || self.rules.named.iter().any(|(name, row)| {
                !is_named_nutrient(name)
                    || row.id == 0
                    || row.capacity == 0
                    || row.initial > row.capacity
                    || row.minimum > row.capacity
            })
            || self
                .rules
                .health_effect_delay_millis
                .is_some_and(|delay| delay == 0 || self.rules.interval_millis.is_none())
            || (0..6).any(|i| {
                self.rules.initial[i] > self.rules.capacity[i]
                    || self.rules.minimum[i] > self.rules.capacity[i]
            })
            || self.people.par_iter().any(|row| {
                !people.contains(&row.person)
                    || (0..6).any(|i| row.reserves[i] > self.rules.capacity[i])
                    || row
                        .named
                        .windows(2)
                        .any(|entries| entries[0].0 >= entries[1].0)
                    || row.named.iter().any(|&(id, reserve)| {
                        named
                            .binary_search_by_key(&id, |rule| rule.id)
                            .ok()
                            .is_none_or(|index| {
                                reserve == named[index].initial || reserve > named[index].capacity
                            })
                    })
            })
        {
            return Err("invalid nutrition state");
        }
        let mut ids: Vec<_> = self.people.par_iter().map(|row| row.person).collect();
        ids.par_sort_unstable();
        if ids.par_windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("duplicate nutrition person");
        }
        Ok(())
    }

    /// Time until the next metabolism event. An event at the current instant
    /// has already been applied by the progress operation that reached it.
    pub fn next_metabolism(&self, millis: u128) -> Option<u64> {
        let period = self.rules.interval_millis.filter(|&period| period != 0)?;
        Some(period - (millis % u128::from(period)) as u64)
    }

    /// Stage a physical metabolism event. The host supplies sorted identities
    /// and whether they metabolized over the preceding interval.
    pub fn metabolize(&self, people: &[(u64, bool)]) -> (Self, Vec<u64>) {
        let mut old: Vec<_> = self.people.par_iter().collect();
        old.par_sort_unstable_by_key(|row| row.person);
        let mut named_rules: Vec<_> = self.rules.named.values().collect();
        named_rules.sort_unstable_by_key(|rule| rule.id);
        let rows: Vec<_> = people
            .par_iter()
            .map(|&(person, living)| {
                let mut reserves = self.reserves_for(&old, person);
                let mut deficient = false;
                if living {
                    for (reserve, metabolism) in
                        reserves.reserves.iter_mut().zip(self.rules.metabolism)
                    {
                        *reserve = reserve.saturating_sub(metabolism);
                    }
                    let mut named_deficient = false;
                    for rule in &named_rules {
                        let reserve = reserves
                            .adjust_named(rule, |prior| prior.saturating_sub(rule.metabolism));
                        named_deficient |= reserve < rule.minimum;
                    }
                    deficient = self.rules.deficiency_damage > 0
                        && (named_deficient
                            || reserves
                                .reserves
                                .iter()
                                .zip(self.rules.minimum)
                                .any(|(&reserve, min)| reserve < min));
                }
                (reserves, deficient)
            })
            .collect();
        let deficient = rows
            .par_iter()
            .filter_map(|(row, deficient)| deficient.then_some(row.person))
            .collect();
        let people = rows.into_par_iter().map(|(row, _)| row).collect();
        (
            Self {
                rules: self.rules.clone(),
                people,
            },
            deficient,
        )
    }

    /// Add the nutrients carried by already validated consumption receipts.
    /// Contributions from separate meals accumulate up to physical capacity.
    pub fn ingest(&self, intake: &[FoodEffect], goods: &[Good]) -> Self {
        let mut next = self.clone();
        next.people.par_sort_unstable_by_key(|row| row.person);
        let draft = next.prepare_intake(intake, goods);
        next.commit_intake(draft);
        next
    }

    /// Calculate new reserves from an opening state ordered by person.
    pub fn prepare_intake(&self, intake: &[FoodEffect], goods: &[Good]) -> Intake {
        let mut intake: Vec<_> = intake
            .par_iter()
            .filter(|row| {
                row.nutrients != [0; 6]
                    || (!self.rules.named.is_empty() && row.nutrient_source.is_some())
            })
            .collect();
        intake.par_sort_unstable_by_key(|row| row.person);
        let updated = intake
            .par_chunk_by(|a, b| a.person == b.person)
            .map(|meals| {
                let person = meals[0].person;
                let mut reserves = self.people.binary_search_by_key(&person, |row| row.person)
                    .map_or_else(|_| self.initial_reserves(person), |slot| self.people[slot].clone());
                for meal in meals {
                    for (index, reserve) in reserves.reserves.iter_mut().enumerate() {
                        *reserve = reserve
                            .saturating_add(meal.nutrients[index])
                            .min(self.rules.capacity[index]);
                    }
                    if !self.rules.named.is_empty()
                        && let Some(good) = meal.nutrient_source
                        && let Ok(index) = goods.binary_search_by_key(&good, |row| row.id)
                        && let Some(food) = &goods[index].food
                    {
                        for (name, &amount) in &food.nutrients {
                            if amount > 0
                                && let Some(rule) = self.rules.named.get(name)
                            {
                                reserves.adjust_named(rule, |prior| prior.saturating_add(amount));
                            }
                        }
                    }
                }
                reserves
            })
            .collect();
        Intake(updated)
    }

    /// Publish only the people who received nutrients.
    pub fn commit_intake(&mut self, Intake(mut updated): Intake) {
        if updated.len() <= 32 {
            for row in updated {
                match self.people.binary_search_by_key(&row.person, |prior| prior.person) {
                    Ok(slot) => self.people[slot] = row,
                    Err(slot) => self.people.insert(slot, row),
                }
            }
        } else {
            let mut replacements = updated.iter().peekable();
            self.people.retain(|row| {
                while replacements.peek().is_some_and(|new| new.person < row.person) {
                    replacements.next();
                }
                replacements.next_if(|new| new.person == row.person).is_none()
            });
            self.people.append(&mut updated);
            self.people.par_sort_unstable_by_key(|row| row.person);
        }
    }

    fn initial_reserves(&self, person: u64) -> Person {
        Person {
            person,
            reserves: self.rules.initial,
            named: Vec::new(),
        }
    }

    fn reserves_for(&self, old: &[&Person], person: u64) -> Person {
        old.binary_search_by_key(&person, |row| row.person)
            .ok()
            .map_or_else(
                || self.initial_reserves(person),
                |index| old[index].clone(),
            )
    }
}

impl Person {
    fn adjust_named(&mut self, rule: &NamedRule, update: impl Fn(u32) -> u32) -> u32 {
        let slot = self.named.binary_search_by_key(&rule.id, |entry| entry.0);
        let previous = slot.map_or(rule.initial, |index| self.named[index].1);
        let next = update(previous).min(rule.capacity);
        match slot {
            Ok(index) if next == rule.initial => {
                self.named.remove(index);
            }
            Ok(index) => self.named[index].1 = next,
            Err(index) if next != rule.initial => self.named.insert(index, (rule.id, next)),
            Err(_) => {}
        }
        next
    }
}

/// Wrap a checked carried-food action with its delayed nutrient intake.
#[macro_export]
macro_rules! eat_scalar {
    ($world:expr, $person:expr) => {{
        let nutrients = $world
            .nutrition
            .as_ref()
            .map(|owner| owner.rules.scalar_meal)
            .unwrap_or([0; 6]);
        let at = if nutrients != [0; 6] {
            Some(
                $world
                    .tick
                    .checked_add(1)
                    .ok_or("food effect tick overflow")?,
            )
        } else {
            None
        };
        $world.cargo_context().eat_carried_food($person)?;
        if let Some(at) = at {
            $world
                .food_effects
                .get_or_insert_with(Default::default)
                .pending
                .push($crate::FoodEffect {
                    person: $person,
                    at,
                    at_millis: None,
                    health: 0,
                    nutrients,
                    nutrient_source: None,
                });
        }
        Ok(())
    }};
}
