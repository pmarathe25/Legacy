//! Hungry people travel using bounded personal reports, which may be stale.
mod choice;
pub use choice::{DestinationValue, FrontierChoice, TravelChoice};
use game_economy_claims::Index as Claims;
use game_economy_knowledge::Knowledge;
use game_economy_person::{
    Person,
    travel::{Departure, RouteReview, Travel, known_paths_at, routes},
};
use game_lots::{Place, View};
use game_production_model::Good;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    pub enabled: bool,
    #[serde(default)]
    pub next_review: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_review_millis: Option<u128>,
    /// A remembered destination remains personal while intermediate legs are traveled.
    #[serde(default)]
    pub target: Option<u64>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoodSearch {
    pub min_hunger: u32,
    pub min_report_food: u32,
    #[serde(default)]
    pub max_report_age: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_report_age_millis: Option<u128>,
    #[serde(default)]
    pub retry_ticks: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_millis: Option<u128>,
    #[serde(default)]
    pub inherit_births: bool,
    pub people: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel_choices: Option<Arc<[TravelChoice]>>,
}
impl Clone for FoodSearch {
    fn clone(&self) -> Self {
        Self {
            min_hunger: self.min_hunger,
            min_report_food: self.min_report_food,
            max_report_age: self.max_report_age,
            max_report_age_millis: self.max_report_age_millis,
            retry_ticks: self.retry_ticks,
            retry_millis: self.retry_millis,
            inherit_births: self.inherit_births,
            people: self.people.par_iter().cloned().collect(),
            travel_choices: self.travel_choices.clone(),
        }
    }
}
/// Inherit a parent's inclination, not the parent's food reports.
pub fn enroll(
    owner: Option<&mut FoodSearch>,
    family: Option<&crate::Families>,
    batch: game_economy_family::BirthBatch<'_>,
) {
    let Some((owner, family)) = owner
        .zip(family)
        .filter(|(owner, family)| owner.inherit_births && family.rules.enroll_births)
    else {
        return;
    };
    let mut preferences: Vec<_> = owner.people.par_iter().collect();
    preferences.par_sort_unstable_by_key(|p| p.person);
    let newborns: Vec<_> = family
        .members
        .par_iter()
        .filter(|m| batch.contains(m))
        .filter_map(|m| {
            let enabled = m.parents.iter().find_map(|id| {
                preferences
                    .binary_search_by_key(id, |p| p.person)
                    .ok()
                    .map(|i| preferences[i].enabled)
            })?;
            Some(Preference {
                person: m.id,
                enabled,
                next_review: batch.tick,
                next_review_millis: None,
                target: None,
            })
        })
        .collect();
    owner.people.par_extend(newborns);
}
impl FoodSearch {
    fn fresh(
        &self,
        record: &game_economy_knowledge::Record,
        now: game_economy_knowledge::StockTime,
    ) -> bool {
        self.max_report_age_millis.map_or_else(
            || now.tick.saturating_sub(record.observed_at) <= self.max_report_age,
            |maximum| record.age_millis(now).is_some_and(|age| age <= maximum),
        )
    }

    pub fn validate(
        &self,
        people: &HashSet<u64>,
        knowledge: Option<&Knowledge>,
        travel: Option<&Travel>,
    ) -> Result<(), String> {
        if self.min_report_food == 0
            || (self.retry_ticks == 0) == self.retry_millis.is_none()
            || self.retry_millis == Some(0)
            || (self.max_report_age != 0 && self.max_report_age_millis.is_some())
            || knowledge.is_none()
            || travel.is_none()
        {
            return Err("food search needs valid rules, personal knowledge and routes".into());
        }
        let mut ids: Vec<_> = self.people.par_iter().map(|p| p.person).collect();
        ids.par_sort_unstable();
        let regions: HashSet<_> = travel
            .into_iter()
            .flat_map(|t| &t.routes)
            .flat_map(|r| [r.source, r.destination])
            .collect();
        if ids.par_windows(2).any(|p| p[0] == p[1])
            || ids.par_iter().any(|id| !people.contains(id))
            || self.people.par_iter().any(|p| {
                p.target.is_some_and(|id| !regions.contains(&id))
                    || (p.next_review_millis.is_some()
                        && self.retry_millis.is_none()
                        && travel
                            .and_then(|travel| travel.travel_unit_millis)
                            .is_none())
            })
        {
            return Err("invalid personal food search preference".into());
        }
        let mut choosing = HashSet::new();
        if self
            .travel_choices
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|choice| {
                ids.binary_search(&choice.person).is_err()
                    || !choosing.insert(choice.person)
                    || !choice.valid(&regions)
            })
        {
            return Err("invalid personal food travel choice".into());
        }
        Ok(())
    }
    pub fn publish(
        &mut self,
        departures: &[Departure],
        targets: &[(u64, u64)],
        abandoned: &[u64],
        tick: u64,
        backoff_abandoned: bool,
    ) -> Result<(), String> {
        self.publish_at(
            departures,
            targets,
            abandoned,
            tick,
            None,
            backoff_abandoned,
        )
    }

    pub fn publish_at(
        &mut self,
        departures: &[Departure],
        targets: &[(u64, u64)],
        abandoned: &[u64],
        tick: u64,
        elapsed: Option<(u128, u64)>,
        backoff_abandoned: bool,
    ) -> Result<(), String> {
        let deferred = !departures.is_empty() || (backoff_abandoned && !abandoned.is_empty());
        let next = if elapsed.is_some() || !deferred {
            tick
        } else {
            tick.checked_add(self.retry_ticks)
                .ok_or("food search review overflow")?
        };
        let next_millis = elapsed
            .map(|(now, unit)| {
                let delay = if deferred {
                    self.retry_millis
                        .unwrap_or_else(|| u128::from(unit) * u128::from(self.retry_ticks))
                } else {
                    0
                };
                now.checked_add(delay)
                    .ok_or("elapsed food search review overflow")
            })
            .transpose()?;
        let mut ids: Vec<_> = departures.par_iter().map(|d| d.person).collect();
        ids.par_sort_unstable();
        let mut targets: Vec<_> = targets.par_iter().copied().collect();
        targets.par_sort_unstable();
        let mut abandoned: Vec<_> = abandoned.par_iter().copied().collect();
        abandoned.par_sort_unstable();
        self.people.par_iter_mut().for_each(|p| {
            if ids.binary_search(&p.person).is_ok() {
                p.next_review = next;
                p.next_review_millis = next_millis;
                p.target = targets
                    .binary_search_by_key(&p.person, |row| row.0)
                    .ok()
                    .map(|i| targets[i].1);
            } else if abandoned.binary_search(&p.person).is_ok() {
                p.target = None;
                if backoff_abandoned {
                    p.next_review = next;
                    p.next_review_millis = next_millis;
                }
            }
        });
        Ok(())
    }
}
pub struct Plan {
    pub departures: Vec<Departure>,
    pub targets: Vec<(u64, u64)>,
    pub abandoned: Vec<u64>,
    pub evidence: Vec<Evidence>,
    pub frontiers: Vec<u64>,
}

pub struct Evidence {
    pub person: u64,
    pub record: game_economy_knowledge::Record,
    pub reinforce: bool,
}

pub struct Context<'a> {
    pub owner: &'a FoodSearch,
    pub knowledge: &'a Knowledge,
    pub travel: &'a Travel,
    pub people: &'a [Person],
    pub goods: &'a [Good],
    pub view: &'a View,
    pub claims: Option<&'a Claims<'a>>,
    pub busy: &'a [u64],
    pub stock_time: game_economy_knowledge::StockTime,
}
impl Context<'_> {
    pub fn prepare(&self, include_evidence: bool) -> Plan {
        let choices: HashMap<_, _> = self
            .owner
            .travel_choices
            .as_deref()
            .unwrap_or_default()
            .par_iter()
            .map(|choice| (choice.person, choice))
            .collect();
        let scouts = choices.values().any(|choice| choice.frontier.is_some());
        let mut roads: Vec<_> = if scouts && !self.travel.personal_routing {
            self.travel.routes.par_iter().collect()
        } else {
            Vec::new()
        };
        if roads.par_windows(2).any(|rows| rows[0].source > rows[1].source) {
            roads.par_sort_unstable_by_key(|row| row.source);
        }
        let elapsed_delay = self.owner.retry_millis.or_else(|| {
            self.travel
                .travel_unit_millis
                .map(|unit| u128::from(unit) * u128::from(self.owner.retry_ticks))
        });
        let route_review = RouteReview {
            tick: self.stock_time.tick,
            elapsed: self.stock_time.millis().zip(elapsed_delay),
            delay: self.owner.retry_ticks,
            legacy_tick_millis: self.owner.retry_millis.and(self.stock_time.tick_millis()),
        };
        let portions: HashMap<_, _> = self
            .goods
            .iter()
            .filter_map(|g| g.food.as_ref().map(|food| (g.id, food.portion)))
            .collect();
        let mut local: Vec<_> = if !scouts && choices.len() == self.owner.people.len() {
            Vec::new()
        } else {
            self.view
                .containers
                .par_iter()
                .filter_map(|c| {
                    let Place::Stock { region, good } = c.place else {
                        return None;
                    };
                    let portion = *portions.get(&good)?;
                    (c.quantity(good) >= portion).then_some((region, good))
                })
                .collect()
        };
        if local.par_windows(2).any(|p| p[0] > p[1]) {
            local.par_sort_unstable();
        }
        let mut minds: Vec<_> = self.knowledge.minds.par_iter().collect();
        if minds.par_windows(2).any(|p| p[0].person > p[1].person) {
            minds.par_sort_unstable_by_key(|m| m.person);
        }
        let recall = self.knowledge.recall_index();
        let mut destinations: Vec<_> = if self.travel.personal_routing {
            Vec::new()
        } else {
            minds
                .par_iter()
                .flat_map_iter(|mind| {
                    mind.records
                        .iter()
                        .filter(|r| {
                            recall.remembers(mind.person, r, self.stock_time)
                                && r.food >= self.owner.min_report_food
                                && self.owner.fresh(r, self.stock_time)
                        })
                        .map(|r| r.region)
                })
                .chain(self.owner.people.par_iter().filter_map(|p| p.target))
                .collect()
        };
        destinations.par_sort_unstable();
        destinations = destinations
            .par_chunk_by(|a, b| a == b)
            .map(|group| group[0])
            .collect();
        let routes = if self.travel.personal_routing {
            HashMap::new()
        } else {
            routes(self.travel, &destinations)
        };
        let mut route_reports: Vec<_> = if self.travel.personal_routing {
            self.travel.observations.par_iter().collect()
        } else {
            Vec::new()
        };
        route_reports.par_sort_unstable_by_key(|report| report.person);
        let decisions: Vec<_> = self
            .owner
            .people
            .par_iter()
            .filter_map(|preference| {
                let person = self
                    .people
                    .binary_search_by_key(&preference.person, |p| p.id)
                    .ok()
                    .map(|i| &self.people[i])?;
                let region = person.region?;
                let choice = choices.get(&person.id).copied();
                let minimum_hunger = choice
                    .and_then(|row| row.min_hunger)
                    .unwrap_or(self.owner.min_hunger);
                if !preference.enabled
                    || person.controlled
                    || person.health == 0
                    || !person.seek_meals
                    || person.hunger < minimum_hunger
                {
                    return preference.target.map(|_| (person.id, None));
                }
                let holding = self.view.container(Place::Person(person.id))?;
                if holding.goods.iter().any(|item| {
                    portions
                        .get(&item.good)
                        .is_some_and(|portion| item.quantity >= *portion)
                }) {
                    return preference.target.map(|_| (person.id, None));
                }
                let food_at_home = || {
                    let start = local.partition_point(|row| row.0 < region);
                    let end = local.partition_point(|row| row.0 <= region);
                    local[start..end].iter().any(|(_, good)| {
                        self.claims
                            .is_none_or(|claims| claims.allows(person.id, region, *good))
                    })
                };
                if choice.is_none() && food_at_home() {
                    return preference.target.map(|_| (person.id, None));
                }
                if preference.target == Some(region) {
                    return Some((person.id, None));
                }
                let deferred = match self.stock_time.millis().zip(preference.next_review_millis) {
                    Some((now, next)) => now < next,
                    None => self.stock_time.tick < preference.next_review,
                };
                if self.busy.binary_search(&person.id).is_ok()
                    || (deferred
                        && (preference.target.is_none()
                            || !self.travel.closures.is_empty()
                            || self.travel.personal_routing))
                {
                    return None;
                }
                let mind = minds
                    .binary_search_by_key(&person.id, |m| m.person)
                    .ok()
                    .map(|i| minds[i])?;
                let personal_reports = self.travel.personal_routing.then(|| {
                    let start = route_reports.partition_point(|report| report.person < person.id);
                    let end = route_reports.partition_point(|report| report.person <= person.id);
                    &route_reports[start..end]
                });
                let personal_routes = personal_reports
                    .filter(|reports| reports.len() > 1)
                    .map(|reports| known_paths_at(reports, region, route_review));
                let path = |destination| match personal_reports {
                    Some([report]) => {
                        if report.source == region
                            && report.destination == destination
                            && route_review.permits(report)
                        {
                            report.estimated_ticks.map(|ticks| (ticks, destination))
                        } else {
                            None
                        }
                    }
                    Some(_) => personal_routes
                        .as_ref()
                        .and_then(|paths| paths.get(&destination).copied()),
                    None => routes.get(&(region, destination)).copied(),
                };
                if let Some(choice) = choice {
                    let unit = self
                        .travel
                        .travel_unit_millis
                        .or_else(|| self.stock_time.tick_millis())
                        .unwrap_or(1);
                    let mut stay = i128::from(choice.stay_value);
                    let mut best = None;
                    for record in &mind.records {
                        if !recall.remembers(person.id, record, self.stock_time)
                            || record.food < self.owner.min_report_food
                            || !self.owner.fresh(record, self.stock_time)
                        {
                            continue;
                        }
                        if record.region == region {
                            stay = stay.max(choice.score(record, self.stock_time, 0, false));
                        } else if let Some((ticks, next)) = path(record.region) {
                            let duration = u128::from(ticks) * u128::from(unit);
                            let score = choice.score(
                                record,
                                self.stock_time,
                                duration,
                                preference.target == Some(record.region),
                            );
                            let candidate = (
                                score,
                                (record.observed_at, record.observed_at_millis),
                                std::cmp::Reverse(record.region),
                                next,
                            );
                            best = Some(best.map_or(candidate, |previous| candidate.max(previous)));
                        }
                    }
                    if let Some((score, _, destination, next)) = best
                        && score > stay
                    {
                        return Some((person.id, Some((next, destination.0, false))));
                    }
                    if choice.frontier.is_some() && !food_at_home() {
                        let consider = |destination, ticks| {
                            let duration = u128::from(ticks) * u128::from(unit);
                            let experienced = mind.records.iter().any(|record| {
                                record.region == destination && record.witness == person.id
                                    && record.learned_from.is_none()
                                    && recall.remembers(person.id, record, self.stock_time)
                                    && self.owner.fresh(record, self.stock_time)
                            });
                            let score = choice.scout_score(destination, duration, person.hunger)?;
                            (!experienced && score > stay).then_some((
                                score, std::cmp::Reverse(duration), std::cmp::Reverse(destination),
                            ))
                        };
                        let frontier = if let Some(reports) = personal_reports {
                            reports.iter().filter_map(|row| {
                                if row.source != region || !route_review.permits(row) {
                                    return None;
                                }
                                consider(row.destination, row.estimated_ticks?)
                            }).max()
                        } else {
                            let first = roads.partition_point(|row| row.source < region);
                            let end = roads.partition_point(|row| row.source <= region);
                            roads[first..end].iter().filter_map(|row| {
                                consider(row.destination, row.ticks)
                            }).max()
                        };
                        if let Some((_, _, destination)) = frontier {
                            return Some((person.id, Some((destination.0, destination.0, true))));
                        }
                    }
                    return (preference.target.is_some() || self.travel.personal_routing)
                        .then_some((person.id, None));
                }
                let destination = preference.target.or_else(|| {
                    mind.records
                        .iter()
                        .filter_map(|record| {
                            let (ticks, _) = path(record.region)?;
                            (recall.remembers(mind.person, record, self.stock_time)
                                && record.region != region
                                && record.food >= self.owner.min_report_food
                                && self.owner.fresh(record, self.stock_time))
                            .then_some((
                                record.food,
                                (record.observed_at, record.observed_at_millis),
                                std::cmp::Reverse(ticks),
                                std::cmp::Reverse(record.region),
                            ))
                        })
                        .max()
                        .map(|row| row.3.0)
                });
                let Some(destination) = destination else {
                    return self.travel.personal_routing.then_some((person.id, None));
                };
                let Some((_, next)) = path(destination) else {
                    return preference.target.map(|_| (person.id, None));
                };
                Some((person.id, Some((next, destination, false))))
            })
            .collect();
        let departures = decisions
            .par_iter()
            .filter_map(|&(person, choice)| {
                choice.map(|(destination, _, _)| Departure {
                    person,
                    destination,
                })
            })
            .collect();
        let targets: Vec<(u64, u64)> = decisions
            .par_iter()
            .filter_map(|&(person, choice)| choice.map(|(_, target, _)| (person, target)))
            .collect();
        let mut frontiers: Vec<_> = decisions
            .par_iter()
            .filter_map(|&(person, choice)| choice.filter(|row| row.2).map(|_| person))
            .collect();
        frontiers.par_sort_unstable();
        let abandoned = decisions
            .par_iter()
            .filter_map(|&(person, choice)| choice.is_none().then_some(person))
            .collect();
        let evidence = if !include_evidence && self.knowledge.retention.is_empty() {
            Vec::new()
        } else {
            let mut continuing: Vec<_> = self
                .owner
                .people
                .par_iter()
                .filter_map(|row| row.target.map(|region| (row.person, region)))
                .collect();
            continuing.par_sort_unstable();
            let mut uses: Vec<_> = targets
                .par_iter()
                .filter_map(|&(person, region)| {
                    let reinforce = recall.tracks(person)
                        && continuing.binary_search(&(person, region)).is_err();
                    if frontiers.binary_search(&person).is_ok() || (!include_evidence && !reinforce) {
                        return None;
                    }
                    let mind = minds
                        .binary_search_by_key(&person, |mind| mind.person)
                        .ok()
                        .map(|index| minds[index])?;
                    let record = mind.records.iter().find(|record| {
                        record.region == region && recall.remembers(person, record, self.stock_time)
                    })?;
                    Some(Evidence {
                        person,
                        record: record.clone(),
                        reinforce,
                    })
                })
                .collect();
            uses.par_sort_unstable_by_key(|row| row.person);
            uses
        };
        Plan {
            departures,
            targets,
            abandoned,
            evidence,
            frontiers,
        }
    }
}
