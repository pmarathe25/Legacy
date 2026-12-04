//! Personal attempts to obtain a meal from local physical custody.
use crate::{Person, Rules};
use game_lots::{ContainerView, Movement, Place, Transaction, View};
use game_production_model::Good;
use rayon::prelude::*;
use std::collections::HashMap;

pub struct Plan {
    pub actors: Vec<u64>,
    pub actions: Vec<Transaction>,
}

/// One locally visible food portion before the individual decides to seek it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opportunity {
    pub person: u64,
    pub region: u64,
    pub good: u32,
    pub quantity: u64,
}

/// Count whole portions the person can use from their current cargo.
pub fn carried_portions(
    view: &View,
    goods: &[Good],
    person: u64,
    accepts: impl Fn(u32) -> bool,
) -> u64 {
    view.container(Place::Person(person))
        .into_iter()
        .flat_map(|holder| &holder.goods)
        .filter_map(|stock| {
            let index = goods
                .binary_search_by_key(&stock.good, |good| good.id)
                .ok()?;
            let food = goods[index].food.as_ref()?;
            if !accepts(stock.good) {
                return None;
            }
            stock.quantity.checked_div(food.portion)
        })
        .fold(0, u64::saturating_add)
}

/// Enumerate available regional food without deciding that a person wants it.
/// `consider` applies only that person's own claim-related inclinations.
pub fn opportunities_now(
    people: &[Person],
    goods: &[Good],
    view: &View,
    busy: &[u64],
    consider: impl Fn(&Person, u64, u32) -> Option<u8> + Sync,
) -> Result<Vec<Opportunity>, String> {
    stock_opportunities(people, goods, view, busy, consider, false)
}

/// A local person may choose to eat a portion they cannot fit in their cargo.
pub fn opportunities_to_eat(
    people: &[Person],
    goods: &[Good],
    view: &View,
    busy: &[u64],
    consider: impl Fn(&Person, u64, u32) -> Option<u8> + Sync,
) -> Result<Vec<Opportunity>, String> {
    stock_opportunities(people, goods, view, busy, consider, true)
}

pub fn portion_to_eat_at_stock(
    view: &View,
    person: u64,
    region: u64,
    good: u32,
    portion: u64,
) -> bool {
    portion > 0
        && view
            .container(Place::Stock { region, good })
            .is_some_and(|stock| stock.quantity(good) >= portion)
        && view
            .container(Place::Person(person))
            .is_some_and(|holding| needs_on_site_meal(view, holding, good, portion))
}

fn needs_on_site_meal(view: &View, holding: &ContainerView, good: u32, portion: u64) -> bool {
    portion > view.remaining_quantity(holding, good) && holding.quantity(good) < portion
}

fn stock_opportunities(
    people: &[Person],
    goods: &[Good],
    view: &View,
    busy: &[u64],
    consider: impl Fn(&Person, u64, u32) -> Option<u8> + Sync,
    eat_on_site: bool,
) -> Result<Vec<Opportunity>, String> {
    if people.par_windows(2).any(|rows| rows[0].id >= rows[1].id)
        || busy.par_windows(2).any(|rows| rows[0] >= rows[1])
    {
        return Err("provision people and exclusions must be ordered and unique".into());
    }
    let edible: HashMap<_, _> = goods
        .iter()
        .filter_map(|good| good.food.as_ref().map(|food| (good.id, food.portion)))
        .collect();
    let mut stock: Vec<_> = view
        .containers
        .par_iter()
        .filter_map(|row| {
            let Place::Stock { region, good } = row.place else {
                return None;
            };
            let portion = *edible.get(&good)?;
            (portion > 0 && row.quantity(good) >= portion).then_some((region, good, portion))
        })
        .collect();
    stock.par_sort_unstable();
    let stock = &stock;
    let consider = &consider;
    Ok(people
        .par_iter()
        .flat_map_iter(|person| {
            let region = (person.seek_meals
                && !person.controlled
                && person.health > 0
                && busy.binary_search(&person.id).is_err())
            .then_some(person.region)
            .flatten();
            region.into_iter().flat_map(move |region| {
                let holding = view.container(Place::Person(person.id));
                let start = stock.partition_point(|row| row.0 < region);
                let end = stock.partition_point(|row| row.0 <= region);
                stock[start..end]
                    .iter()
                    .filter_map(move |&(_, good, quantity)| {
                        let accessible = if eat_on_site {
                            holding.is_some_and(|holding| {
                                needs_on_site_meal(view, holding, good, quantity)
                            })
                        } else {
                            quantity
                                <= holding.map_or(0, |holder| view.remaining_quantity(holder, good))
                        };
                        (accessible && consider(person, region, good).is_some()).then_some(
                            Opportunity {
                                person: person.id,
                                region,
                                good,
                                quantity,
                            },
                        )
                    })
            })
        })
        .collect())
}

struct Sources {
    region: u64,
    good: u32,
    portion: u64,
    regional: bool,
    stores: std::ops::Range<usize>,
}

pub type LocalAccess<'a> = dyn Fn(u64, u64) -> Option<Place> + Sync + 'a;
pub type AccessView<'a> = (&'a View, &'a [(u64, u64)], Option<&'a LocalAccess<'a>>);

/// People select from stock visible at the next boundary. Competing attempts
/// still require the physical store's shared-resource arbitration.
pub fn prepare(
    people: &[Person],
    rules: &Rules,
    goods: &[Good],
    (view, stores, local_access): AccessView<'_>,
    busy: &[u64],
    action_base: u64,
    consider: impl Fn(&Person, u64, u32) -> Option<u8> + Sync,
) -> Result<Plan, String> {
    let edible: HashMap<_, _> = goods
        .iter()
        .filter_map(|row| row.food.as_ref().map(|food| (row.id, food.portion)))
        .collect();
    let mut stock: Vec<_> = view
        .containers
        .par_iter()
        .filter_map(|row| {
            let Place::Stock { region, good } = row.place else {
                return None;
            };
            let portion = *edible.get(&good)?;
            (row.quantity(good) >= portion).then_some((region, good, 0u8, 0u64, portion))
        })
        .collect();
    let edible_index = &edible;
    stock.par_extend(stores.par_iter().flat_map_iter(|&(region, id)| {
        view.container(Place::Inventory(id))
            .into_iter()
            .flat_map(move |container| {
                container.goods.iter().filter_map(move |item| {
                    let portion = *edible_index.get(&item.good)?;
                    (item.quantity >= portion).then_some((region, item.good, 1, id, portion))
                })
            })
    }));
    stock.par_sort_unstable();
    let starts: Vec<_> = stock
        .par_iter()
        .enumerate()
        .filter_map(|(index, row)| {
            (index == 0 || (stock[index - 1].0, stock[index - 1].1) != (row.0, row.1))
                .then_some(index)
        })
        .collect();
    let sources: Vec<_> = starts
        .par_iter()
        .enumerate()
        .map(|(index, &start)| {
            let end = starts.get(index + 1).copied().unwrap_or(stock.len());
            let regional = stock[start].2 == 0;
            Sources {
                region: stock[start].0,
                good: stock[start].1,
                portion: stock[start].4,
                regional,
                stores: start + usize::from(regional)..end,
            }
        })
        .collect();
    let selected: Vec<_> = people
        .par_iter()
        .filter_map(|person| {
            if person.controlled
                || !person.seek_meals
                || person.health == 0
                || person.hunger.saturating_add(rules.hunger_per_tick) < rules.meal_threshold
                || busy.binary_search(&person.id).is_ok()
            {
                return None;
            }
            let region = person.region?;
            let holding = view.container(Place::Person(person.id))?;
            let location = local_access.map(|access| access(person.id, region));
            let first = sources.partition_point(|row| row.region < region);
            let last = sources.partition_point(|row| row.region <= region);
            sources[first..last]
                .iter()
                .filter(|row| row.portion <= view.remaining_quantity(holding, row.good))
                .filter_map(|row| {
                    let regional = row
                        .regional
                        .then_some(())
                        .filter(|_| {
                            location.is_none_or(|place| matches!(place, Some(Place::Stock { .. })))
                        })
                        .and_then(|_| consider(person, region, row.good))
                        .map(|rank| {
                            (
                                rank,
                                0u8,
                                Place::Stock {
                                    region,
                                    good: row.good,
                                },
                            )
                        });
                    let store = match location {
                        Some(Some(Place::Inventory(id))) => stock[row.stores.clone()]
                            .binary_search_by_key(&id, |source| source.3)
                            .ok()
                            .map(|_| (0, 1, Place::Inventory(id))),
                        Some(_) => None,
                        None if !row.stores.is_empty() => {
                            let offset = (person.id % row.stores.len() as u64) as usize;
                            Some((0, 1, Place::Inventory(stock[row.stores.start + offset].3)))
                        }
                        None => None,
                    };
                    regional
                        .into_iter()
                        .chain(store)
                        .min_by_key(|choice| (choice.0, choice.1))
                        .map(|choice| (choice.0, row.good, choice.1, choice.2, row.portion))
                })
                .min_by_key(|row| (row.0, row.1, row.2))
                .map(|(_, good, _, from, portion)| (person.id, good, portion, from))
        })
        .collect();
    let count = u64::try_from(selected.len()).map_err(|_| "food pickup count overflow")?;
    action_base
        .checked_add(count)
        .ok_or("food pickup identity overflow")?;
    let actions = selected
        .par_iter()
        .enumerate()
        .map(|(index, &(person, good, quantity, from))| {
            let id = action_base + index as u64;
            Transaction {
                id,
                movements: vec![Movement {
                    batch: None,
                    item: None,
                    id,
                    from,
                    to: Some(Place::Person(person)),
                    good,
                    quantity,
                }],
                creations: vec![],
            }
        })
        .collect();
    Ok(Plan {
        actors: selected.par_iter().map(|row| row.0).collect(),
        actions,
    })
}
