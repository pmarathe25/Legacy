//! A hungry person can leave a store for the regional stock before scouting.
use super::*;
use game_economy_local_transport::{
    Endpoint,
    walking::{Location, Request, Walking},
};
use game_lots::{Place, View};

impl CoreHost {
    pub(in crate::core_interval::host) fn has_frontier_food_choices(&self) -> bool {
        self.food_search
            .as_ref()
            .and_then(|owner| owner.search.travel_choices.as_deref())
            .is_some_and(|rows| rows.par_iter().any(|row| row.frontier.is_some()))
    }

    pub(in crate::core_interval::host) fn frontier_food_walks(
        &self,
        walking: &Walking,
        view: &View,
        blocked: &[u64],
    ) -> Vec<Request> {
        let Some(owner) = self.food_search.as_ref() else {
            return Vec::new();
        };
        let search = &owner.search;
        let profiles = search.travel_choices.as_deref().unwrap_or_default();
        let allowed: HashSet<_> = search
            .people
            .par_iter()
            .filter(|row| row.enabled && blocked.binary_search(&row.person).is_err())
            .map(|row| row.person)
            .collect();
        let catalog = self.core.physical.goods();
        let food_present = |place| {
            view.container(place).is_some_and(|holder| {
                holder.goods.iter().any(|stock| {
                    catalog
                        .binary_search_by_key(&stock.good, |row| row.id)
                        .ok()
                        .and_then(|slot| catalog[slot].food.as_ref())
                        .is_some_and(|food| stock.quantity >= food.portion)
                })
            })
        };
        profiles
            .par_iter()
            .filter_map(|choice| {
                let frontier = choice.frontier?;
                let person = self.core.person(choice.person)?;
                let region = person.region?;
                if person.controlled
                    || person.health == 0
                    || !person.seek_meals
                    || person.hunger
                        < frontier
                            .min_hunger
                            .max(choice.min_hunger.unwrap_or(search.min_hunger))
                    || !allowed.contains(&person.id)
                {
                    return None;
                }
                let Location::At {
                    endpoint: Endpoint::Store { id },
                    ..
                } = walking.location(person.id, region)
                else {
                    return None;
                };
                if food_present(Place::Person(person.id))
                    || (self.considers_food_at_store(person.id, id, person.hunger)
                        && food_present(Place::Inventory(id)))
                {
                    return None;
                }
                let eagerness = i128::from(frontier.value)
                    + i128::from(person.hunger - frontier.min_hunger)
                        * i128::from(frontier.hunger_weight);
                (eagerness > i128::from(choice.stay_value)).then_some(Request {
                    person: person.id,
                    region,
                    destination: Endpoint::Stock,
                })
            })
            .collect()
    }
}
