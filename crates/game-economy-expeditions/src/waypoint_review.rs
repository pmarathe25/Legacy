//! Personal choices to wait for company between legs of a journey.
use crate::elapsed::{Event, EventKind, Expeditions, Stage};
use crate::rendezvous::Rendezvous;
use game_economy_person::Person;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaypointPreference {
    pub person: u64,
    pub region: u64,
    /// A rendezvous the traveler knows about.
    pub group: u64,
    #[serde(default)]
    pub returning: bool,
    pub minimum_companions: u32,
    pub wait_millis: NonZeroU64,
    pub wait_value: i64,
    pub continue_value: i64,
    /// Signed influence of hunger and fatigue on the value of waiting.
    #[serde(default)]
    pub hunger_weight: i32,
    #[serde(default)]
    pub fatigue_weight: i32,
}

impl WaypointPreference {
    pub fn key(self) -> (u64, u64, bool) {
        (self.person, self.region, self.returning)
    }

    fn prefers_company(self, hunger: u32, fatigue: u32) -> bool {
        let value = i128::from(self.wait_value)
            + i128::from(hunger) * i128::from(self.hunger_weight)
            + i128::from(fatigue) * i128::from(self.fatigue_weight);
        value > i128::from(self.continue_value)
    }
}

impl Expeditions {
    pub(crate) fn valid_waypoint_preferences(
        &self,
        people: &HashSet<u64>,
        regions: &HashSet<u64>,
    ) -> bool {
        self.waypoint_preferences
            .par_windows(2)
            .all(|pair| pair[0].key() < pair[1].key())
            && self.waypoint_preferences.par_iter().all(|preference| {
                preference.group > 0
                    && people.contains(&preference.person)
                    && regions.contains(&preference.region)
            })
    }

    pub fn review_waypoints(
        &mut self,
        people: &[Person],
        busy: &[u64],
        now: u128,
        fatigue: impl Fn(u64) -> u32 + Sync,
    ) -> Vec<Event> {
        let preferences = &self.waypoint_preferences;
        if preferences.is_empty() {
            return Vec::new();
        }
        self.itineraries
            .par_iter_mut()
            .filter_map(|row| {
                let (returning, target) = match row.stage {
                    Stage::Outbound if row.go_on => (false, row.destination),
                    Stage::Returning if row.head_home => (true, row.origin),
                    _ => return None,
                };
                if busy.binary_search(&row.person).is_ok() {
                    return None;
                }
                let person = &people[people
                    .binary_search_by_key(&row.person, |person| person.id)
                    .ok()?];
                let region = person.region?;
                if person.controlled || person.health == 0 || region == target {
                    return None;
                }
                let preference = preferences[preferences
                    .binary_search_by_key(&(row.person, region, returning), |row| row.key())
                    .ok()?];
                let wait = preference.prefers_company(person.hunger, fatigue(row.person));
                let next = if !wait {
                    row.waypoint_wait_until_millis?;
                    row.rendezvous?;
                    None
                } else {
                    if row.rendezvous.is_some() {
                        return None;
                    }
                    // Rejoining keeps the deadline the traveler chose here.
                    let deadline = match row.waypoint_wait_until_millis {
                        Some(deadline) if deadline <= now => return None,
                        Some(deadline) => deadline,
                        None => now.checked_add(u128::from(preference.wait_millis.get()))?,
                    };
                    row.waypoint_wait_until_millis = Some(deadline);
                    Some(Rendezvous {
                        group: preference.group,
                        minimum_companions: preference.minimum_companions,
                        wait_until_millis: deadline,
                    })
                };
                row.rendezvous = next;
                Some(Event {
                    at_millis: now,
                    itinerary: row.id,
                    person: row.person,
                    region,
                    kind: EventKind::RendezvousChanged { rendezvous: next },
                    food_observed: None,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunger_and_exertion_can_change_the_value_of_waiting() {
        let preference = WaypointPreference {
            person: 1,
            region: 2,
            group: 7,
            returning: false,
            minimum_companions: 1,
            wait_millis: NonZeroU64::new(1000).unwrap(),
            wait_value: 3,
            continue_value: 5,
            hunger_weight: -2,
            fatigue_weight: 2,
        };
        assert!(!preference.prefers_company(0, 0));
        assert!(preference.prefers_company(0, 2));
        assert!(!preference.prefers_company(2, 2));
        assert!(
            !WaypointPreference {
                fatigue_weight: -2,
                ..preference
            }
            .prefers_company(0, 2)
        );
    }

    #[test]
    fn a_traveler_can_rejoin_an_appointment_within_their_original_wait() {
        let mut owner = Expeditions {
            next_id: 1,
            itineraries: vec![],
            return_reviews: vec![],
            waypoint_preferences: vec![WaypointPreference {
                person: 1,
                region: 2,
                group: 7,
                returning: false,
                minimum_companions: 1,
                wait_millis: NonZeroU64::new(1000).unwrap(),
                wait_value: 3,
                continue_value: 5,
                hunger_weight: 0,
                fatigue_weight: 2,
            }],
            provisions: vec![],
            invitation_pressure: None,
            pending_events: vec![],
            invitations: Default::default(),
        };
        owner
            .start(
                crate::elapsed::Plan {
                    person: 1,
                    origin: 1,
                    destination: 3,
                    visit_millis: 1_000,
                    depart_after_millis: None,
                    head_home: true,
                    objective: None,
                },
                0,
            )
            .unwrap();
        owner.itineraries[0].stage = Stage::Outbound;
        let people = [Person {
            id: 1,
            region: Some(2),
            health: 100,
            hunger: 0,
            hunger_remainder: 0,
            starvation_remainder: 0,
            immortal: None,
            willing_to_work: false,
            seek_meals: false,
            controlled: false,
        }];
        assert_eq!(owner.review_waypoints(&people, &[], 100, |_| 3).len(), 1);
        let appointment = owner.active(1).unwrap().rendezvous.unwrap();
        assert_eq!(appointment.wait_until_millis, 1100);
        assert_eq!(
            owner.review_waypoints(&people, &[], 200, |_| 0)[0].kind,
            EventKind::RendezvousChanged { rendezvous: None }
        );
        assert_eq!(
            owner.review_waypoints(&people, &[], 300, |_| 3)[0].kind,
            EventKind::RendezvousChanged {
                rendezvous: Some(appointment)
            }
        );
        assert_eq!(owner.review_waypoints(&people, &[], 400, |_| 0).len(), 1);
        assert!(owner.review_waypoints(&people, &[], 1100, |_| 3).is_empty());
    }
}
