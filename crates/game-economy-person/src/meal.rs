//! Personal meal choices based on actual, unexpired carried goods.
use crate::{Person, Rules};
use game_lot_diet::{Meal, Plan};
use game_lots::{Place, View};
use game_production_model::Good;
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Choice {
    pub person: u64,
    pub good: u32,
}

/// A physically available portion, before the person decides whether to eat it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opportunity {
    pub person: u64,
    pub good: u32,
    pub portion: u64,
}

fn has_portion(lots: &[game_lots::Lot], tick: u64, portion: u64) -> bool {
    portion > 0
        && lots
            .iter()
            .filter(|lot| lot.expires_at.is_none_or(|at| at > tick))
            .map(|lot| u128::from(lot.quantity))
            .sum::<u128>()
            >= u128::from(portion)
}

pub fn carried_portion_available(
    physical: &game_lot_runtime::Runtime,
    person: u64,
    good: u32,
    portion: u64,
) -> bool {
    physical
        .custody(Place::Person(person))
        .is_some_and(|holder| {
            let start = holder.lots.partition_point(|lot| lot.good < good);
            let end = holder.lots.partition_point(|lot| lot.good <= good);
            has_portion(
                &holder.lots[start..end],
                physical.lot_instant(physical.tick()),
                portion,
            )
        })
}

/// Enumerate all carried foods without deciding that hunger, nourishment, or
/// a particular food is desirable. The caller applies personal preferences.
pub fn opportunities_now(
    people: &[Person],
    goods: &[Good],
    physical: &game_lot_runtime::Runtime,
    blocked: &[u64],
) -> Result<Vec<Opportunity>, String> {
    if people.par_windows(2).any(|rows| rows[0].id >= rows[1].id)
        || blocked.par_windows(2).any(|rows| rows[0] >= rows[1])
    {
        return Err("meal people and exclusions must be ordered and unique".into());
    }
    let edible: HashMap<_, _> = goods
        .iter()
        .filter_map(|good| good.food.as_ref().map(|food| (good.id, food.portion)))
        .collect();
    let now = physical.lot_instant(physical.tick());
    Ok(people
        .par_iter()
        .flat_map_iter(|person| {
            let holder = (!person.controlled
                && person.seek_meals
                && person.health > 0
                && blocked.binary_search(&person.id).is_err())
            .then(|| physical.custody(Place::Person(person.id)))
            .flatten();
            holder.into_iter().flat_map(|holder| {
                holder
                    .lots
                    .chunk_by(|a, b| a.good == b.good)
                    .filter_map(|lots| {
                        let portion = *edible.get(&lots[0].good)?;
                        has_portion(lots, now, portion).then_some(Opportunity {
                            person: person.id,
                            good: lots[0].good,
                            portion,
                        })
                    })
            })
        })
        .collect())
}

/// Select one carried meal per hungry, autonomous person at the current
/// instant. The host supplies people unavailable for another activity.
pub fn choose_now(
    people: &[Person],
    rules: &Rules,
    goods: &[Good],
    physical: &game_lot_runtime::Runtime,
    blocked: &[u64],
) -> Result<Vec<Meal>, String> {
    choose_now_with(
        people,
        rules,
        goods,
        physical,
        blocked,
        None::<fn(&Person, u64) -> i64>,
    )
}

/// An optional personal score accounts for discomfort and can favor a smaller portion.
pub fn choose_now_with(
    people: &[Person],
    rules: &Rules,
    goods: &[Good],
    physical: &game_lot_runtime::Runtime,
    blocked: &[u64],
    meal_score: Option<impl Fn(&Person, u64) -> i64 + Sync>,
) -> Result<Vec<Meal>, String> {
    if people.par_windows(2).any(|rows| rows[0].id >= rows[1].id)
        || blocked.par_windows(2).any(|rows| rows[0] >= rows[1])
    {
        return Err("meal people and exclusions must be ordered and unique".into());
    }
    let edible: HashMap<_, _> = goods
        .iter()
        .filter_map(|good| good.food.as_ref().map(|food| (good.id, food.portion)))
        .collect();
    let now = physical.lot_instant(physical.tick());
    Ok(people
        .par_iter()
        .filter_map(|person| {
            if person.controlled
                || !person.seek_meals
                || person.health == 0
                || person.hunger < rules.meal_threshold
                || blocked.binary_search(&person.id).is_ok()
            {
                return None;
            }
            let holder = physical.custody(Place::Person(person.id))?;
            let mut available = holder
                .lots
                .chunk_by(|a, b| a.good == b.good)
                .filter_map(|lots| {
                    let portion = *edible.get(&lots[0].good)?;
                    has_portion(lots, now, portion).then_some((lots[0].good, portion))
                });
            let good = if let Some(score) = meal_score.as_ref() {
                let (_, std::cmp::Reverse(good)) = available
                    .map(|(good, portion)| (score(person, portion), std::cmp::Reverse(good)))
                    .filter(|&(value, _)| value >= i64::from(rules.meal_threshold))
                    .max()?;
                good
            } else {
                available.next()?.0
            };
            Some(Meal {
                action: person.id,
                person: person.id,
                good,
            })
        })
        .collect())
}

pub fn prepare(
    people: &[Person],
    rules: &Rules,
    goods: &[Good],
    view: &View,
    choice: Option<Choice>,
    blocked: &[u64],
) -> Result<(Vec<(u64, u32)>, Plan), String> {
    let edible: HashMap<_, _> = goods
        .iter()
        .filter_map(|good| good.food.as_ref().map(|food| (good.id, food)))
        .collect();
    let mut selected: Vec<_> = people
        .par_iter()
        .filter_map(|person| {
            if person.controlled
                || blocked.binary_search(&person.id).is_ok()
                || !person.seek_meals
                || person.health == 0
                || person.hunger.saturating_add(rules.hunger_per_tick) < rules.meal_threshold
            {
                return None;
            }
            let holding = view.container(Place::Person(person.id))?;
            let good = holding.goods.iter().find(|item| {
                edible
                    .get(&item.good)
                    .is_some_and(|food| item.quantity >= food.portion)
            })?;
            Some((person.id, good.good))
        })
        .collect();
    if let Some(choice) = choice {
        if people
            .binary_search_by_key(&choice.person, |p| p.id)
            .ok()
            .is_none_or(|i| !people[i].controlled || people[i].health == 0)
            || !edible.contains_key(&choice.good)
        {
            return Err("meal requires a living controlled person and edible good".into());
        }
        selected.push((choice.person, choice.good));
        selected.par_sort_unstable();
    }
    let meals: Vec<_> = selected
        .par_iter()
        .enumerate()
        .map(|(index, &(person, good))| Meal {
            action: index as u64 + 1,
            person,
            good,
        })
        .collect();
    let plan = game_lot_diet::plan(&meals, goods)?;
    Ok((selected, plan))
}
