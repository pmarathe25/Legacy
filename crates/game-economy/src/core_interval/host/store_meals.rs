//! People choose whether to eat an actual portion at a local store.
use super::*;
use game_economy_local_transport::{Endpoint, LocalTransport, Store, store_meals::Meal};
use game_lots::{Movement, Place};
use std::cmp::Reverse;

impl CoreHost {
    pub fn eat_controlled_at_store(
        &mut self,
        person: u64,
        store: u64,
        good: u32,
    ) -> Result<bool, String> {
        let actor = self.controlled_person(person)?;
        if actor.health == 0
            || self.held_at(person).is_some()
            || self
                .local_walk_exclusions(&[])
                .binary_search(&person)
                .is_ok()
        {
            return Err("the controlled person is unavailable for this meal".into());
        }
        let owner = self
            .local_transport
            .as_ref()
            .ok_or("local storage is disabled")?;
        let slot = owner
            .stores
            .binary_search_by_key(&store, |row| row.id)
            .map_err(|_| "unknown store")?;
        if !self.can_eat_at_store(owner, actor, &owner.stores[slot]) {
            return Err("the store is outside physical reach".into());
        }
        let catalog = self.core.physical.goods();
        let slot = catalog
            .binary_search_by_key(&good, |row| row.id)
            .map_err(|_| "unknown good")?;
        let portion = catalog[slot]
            .food
            .as_ref()
            .ok_or("the object is not food")?
            .portion;
        let selected = store_meal(person, store, good, portion);
        let outcomes = self.eat_selected(&[selected])?;
        Ok(outcomes.first().is_some_and(|outcome| outcome.accepted))
    }

    pub(super) fn eat_at_stores(&mut self, blocked: &[u64]) -> Result<Vec<Meal>, String> {
        let Some(owner) = self
            .local_transport
            .as_ref()
            .filter(|row| !row.store_meals.is_empty())
        else {
            return Ok(Vec::new());
        };
        let occupied = self.local_walk_exclusions(blocked);
        let physical = &self.core.physical;
        let time = physical.lot_instant(physical.tick());
        let catalog = physical.goods();
        let mut candidates: Vec<_> = owner
            .store_meals
            .par_iter()
            .filter_map(|preference| {
                let person = self.core.person(preference.person)?;
                let limit = preference.min_hunger.max(self.core.rules.meal_threshold);
                if !preference.willing
                    || person.controlled
                    || person.health == 0
                    || !person.seek_meals
                    || person.hunger < limit
                    || occupied.binary_search(&person.id).is_ok()
                    || self.held_at(person.id).is_some()
                {
                    return None;
                }
                let store = &owner.stores[owner
                    .stores
                    .binary_search_by_key(&preference.store, |row| row.id)
                    .ok()?];
                if !self.can_eat_at_store(owner, person, store) {
                    return None;
                }
                let place = Place::Inventory(store.id);
                let stock = physical.custody(place)?;
                let (_, Reverse(good), portion) = stock
                    .lots
                    .chunk_by(|a, b| a.good == b.good)
                    .filter_map(|lots| {
                        let good = lots[0].good;
                        let definition =
                            &catalog[catalog.binary_search_by_key(&good, |row| row.id).ok()?];
                        let portion = definition.food.as_ref()?.portion;
                        let score = self.core.meal_value(person, portion);
                        let available: u64 = lots
                            .iter()
                            .filter(|row| row.expires_at.is_none_or(|deadline| time < deadline))
                            .map(|row| row.quantity)
                            .sum();
                        (available >= portion && score >= i64::from(limit)).then_some((
                            score,
                            Reverse(good),
                            portion,
                        ))
                    })
                    .max()?;
                Some(store_meal(person.id, store.id, good, portion))
            })
            .collect();
        candidates.par_sort_unstable_by_key(|row| row.0.person);
        let committed = self.eat_selected(&candidates)?;
        let now = self.core.simulated_millis();
        Ok(candidates
            .into_par_iter()
            .filter_map(|(meal, movement)| {
                let slot = committed
                    .binary_search_by_key(&meal.action, |row| row.id)
                    .ok()?;
                let Place::Inventory(store) = movement.from else {
                    return None;
                };
                committed[slot].accepted.then_some(Meal {
                    person: meal.person,
                    store,
                    good: meal.good,
                    quantity: movement.quantity,
                    at_millis: now,
                })
            })
            .collect())
    }

    fn can_eat_at_store(&self, owner: &LocalTransport, person: &Person, store: &Store) -> bool {
        person.region == Some(store.region)
            && if store.ground_cache.is_some() {
                self.regional_stock_reachable(person.id, store.region)
            } else {
                owner.walking.as_ref().is_none_or(|walking| {
                    walking.present(person.id, store.region, Endpoint::Store { id: store.id })
                })
            }
    }

    pub(super) fn considers_food_at_store(&self, person: u64, store: u64, hunger: u32) -> bool {
        self.local_transport.as_ref().is_some_and(|owner| {
            owner
                .store_meals
                .binary_search_by_key(&person, |row| row.person)
                .ok()
                .is_some_and(|slot| {
                    let choice = owner.store_meals[slot];
                    choice.store == store && choice.willing && hunger >= choice.min_hunger
                })
        })
    }
}

fn store_meal(
    person: u64,
    store: u64,
    good: u32,
    quantity: u64,
) -> (game_lot_diet::Meal, Movement) {
    (
        game_lot_diet::Meal {
            person,
            good,
            action: person,
        },
        Movement {
            id: person,
            from: Place::Inventory(store),
            to: None,
            good,
            quantity,
            batch: None,
            item: None,
        },
    )
}
