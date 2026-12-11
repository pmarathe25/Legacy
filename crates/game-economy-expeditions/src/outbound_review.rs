//! Personal reconsideration of an expedition already underway.
use crate::elapsed::{Event, EventKind, Expeditions, Itinerary, Stage};
use game_economy_person::Person;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnReview {
    pub person: u64,
    pub continue_value: i64,
    pub return_value: i64,
    #[serde(default)]
    pub hunger_weight: i32,
    #[serde(default)]
    pub fatigue_weight: i32,
}

impl Itinerary {
    pub(crate) fn turn_back(&mut self) {
        self.stage = Stage::Returning;
        self.rendezvous = None;
        self.waypoint_wait_until_millis = None;
        self.head_home = true;
    }
}

impl Expeditions {
    pub fn review_outbound_returns(
        &mut self,
        people: &[Person],
        busy: &[u64],
        now: u128,
        fatigue: impl Fn(u64) -> u32 + Sync,
    ) -> Vec<Event> {
        if self.return_reviews.is_empty() {
            return Vec::new();
        }
        let reviews = &self.return_reviews;
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                if row.stage != Stage::Outbound || busy.binary_search(&row.person).is_ok() {
                    return None;
                }
                let preference = &reviews[reviews
                    .binary_search_by_key(&row.person, |review| review.person)
                    .ok()?];
                let person = &people[people
                    .binary_search_by_key(&row.person, |person| person.id)
                    .ok()?];
                if person.controlled || person.health == 0 {
                    return None;
                }
                let exertion = match preference.fatigue_weight {
                    0 => 0,
                    weight => i64::from(fatigue(person.id)) * i64::from(weight),
                };
                let value = preference
                    .return_value
                    .saturating_add(i64::from(person.hunger) * i64::from(preference.hunger_weight))
                    .saturating_add(exertion);
                if value <= preference.continue_value {
                    return None;
                }
                row.turn_back();
                Some(Event {
                    at_millis: now,
                    itinerary: row.id,
                    person: row.person,
                    region: person.region.unwrap_or(0),
                    kind: EventKind::ReturnChosen,
                    food_observed: None,
                })
            })
            .collect()
    }
}
