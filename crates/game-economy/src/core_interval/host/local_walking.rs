//! Personal movement between local endpoints.
use super::*;
use game_economy_local_transport::{
    Endpoint,
    walking::{Event, Location, Outcome, Progress, Request, Walking},
};
use game_personal_choice::Key;

type Search = crate::local_walking::SearchProposal;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum WalkMotive {
    Ordinary,
    Preservation,
    Expedition {
        itinerary: u64,
        first_attempt: Option<(u64, u64)>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        for_provisions: bool,
    },
    Goal {
        search: Option<Box<game_economy_local_transport::goal::SearchPreference>>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreLocalTrip {
    pub request: Request,
    origin: Location,
    motive: WalkMotive,
}

impl CoreLocalTrip {
    pub(super) fn key(&self) -> Option<Key> {
        match self.request.destination {
            Endpoint::Stock => Some(Key {
                domain: personal_choice::WALK_TO_STOCK,
                action: self.request.region,
            }),
            Endpoint::Store { id } => Some(Key {
                domain: personal_choice::WALK_TO_STORE,
                action: id,
            }),
            Endpoint::Person => None,
        }
    }
}

struct LocalWalkPlan {
    trips: Vec<CoreLocalTrip>,
    searches_without_trips: Vec<Search>,
}

pub(super) struct ChosenLocalWalks {
    pub people: Vec<u64>,
    pub events: Vec<Event>,
    pub choices: Vec<CoreChoiceEvent>,
}

impl CoreHost {
    pub(super) fn walking(&self) -> Option<&Walking> {
        self.local_transport.as_ref()?.walking.as_ref()
    }

    pub fn local_location(&self, person: u64) -> Option<Location> {
        let actor = self
            .core
            .people
            .binary_search_by_key(&person, |row| row.id)
            .ok()?;
        Some(
            self.walking()?
                .location(person, self.core.people[actor].region?),
        )
    }

    pub(super) fn regional_stock_reachable(&self, person: u64, region: u64) -> bool {
        self.held_at(person).is_none()
            && !self.has_tactical_engagement(person)
            && self
                .walking()
                .is_none_or(|walking| walking.stock_reachable(person, region))
    }

    pub(super) fn local_partition(&self, person: u64) -> (u64, u64) {
        if self.has_tactical_engagement(person) {
            return (4, person);
        }
        if let Some(site) = self.held_at(person) {
            return (3, site);
        }
        match self.local_location(person) {
            Some(Location::At {
                endpoint: Endpoint::Store { id },
                ..
            }) => (1, id),
            Some(Location::Walking { .. }) => (2, person),
            _ => (0, 0),
        }
    }

    pub(super) fn same_local_endpoint(&self, a: u64, b: u64) -> bool {
        let a = self.local_partition(a);
        !matches!(a.0, 2 | 4) && a == self.local_partition(b)
    }

    pub(super) fn clear_local_positions(&mut self, departed: &[u64]) {
        if departed.is_empty() {
            return;
        }
        if let Some(walking) = self
            .local_transport
            .as_mut()
            .and_then(|owner| owner.walking.as_mut())
        {
            let departed: std::collections::HashSet<_> = departed.par_iter().copied().collect();
            walking.positions = std::mem::take(&mut walking.positions)
                .into_par_iter()
                .filter(|position| !departed.contains(&position.person))
                .collect();
            if let Some(clock) = &mut walking.elapsed {
                clock.paused.retain(|person| !departed.contains(person));
            }
        }
    }

    pub(super) fn block_away_from_stock(&self, busy: &[u64]) -> Option<Vec<u64>> {
        let mut excluded: Vec<_> = self
            .walking()
            .map_or(&[][..], |owner| owner.positions.as_slice())
            .par_iter()
            .filter_map(|position| {
                (!matches!(
                    position.location,
                    Location::At {
                        endpoint: Endpoint::Stock,
                        ..
                    }
                ))
                .then_some(position.person)
            })
            .collect();
        if let Some(owner) = self.confinement() {
            excluded.par_extend(owner.holds.par_iter().map(|hold| hold.person));
        }
        if let Some(owner) = self.tactical() {
            excluded.extend(owner.actors());
        }
        if excluded.is_empty() {
            return None;
        }
        excluded.par_extend(busy.par_iter().copied());
        excluded.par_sort_unstable();
        excluded.dedup();
        Some(excluded)
    }

    fn can_walk(&self, person: u64) -> bool {
        self.held_at(person).is_none()
            && self
                .core
                .people
                .binary_search_by_key(&person, |row| row.id)
                .ok()
                .is_some_and(|index| {
                    self.core.people[index].health > 0 && self.core.people[index].region.is_some()
                })
    }

    pub(super) fn next_local_arrival(&self) -> Option<u64> {
        self.walking()?.next_arrival(|person| self.can_walk(person))
    }

    pub(super) fn local_travelers(&self) -> impl ParallelIterator<Item = u64> + '_ {
        let walking = self.walking();
        walking
            .map_or(&[][..], |owner| owner.positions.as_slice())
            .par_iter()
            .filter_map(move |position| {
                let Location::Walking { region, .. } = position.location else {
                    return None;
                };
                (walking.is_some_and(|walking| walking.moving(position.person, region))
                    && self.can_walk(position.person))
                .then_some(position.person)
            })
    }

    pub(super) fn stage_local_progress(&self, consumed: u64) -> Option<Progress> {
        self.walking()?.stage_elapsed(
            |person| self.can_walk(person),
            consumed,
            self.core.physical.tick(),
        )
    }

    pub(super) fn publish_local_progress(&mut self, progress: Option<Progress>) -> Vec<Event> {
        let Some(progress) = progress else {
            return Vec::new();
        };
        let owner = self.local_transport.as_mut().expect("walking owner");
        let walking = owner.walking.as_mut().expect("walking owner");
        walking.positions = progress.positions;
        if !progress.arrivals.is_empty() {
            walking.events = progress.arrivals.par_iter().cloned().collect();
            owner.remember_visited_stores(
                &progress.arrivals,
                self.core.simulated_millis(),
                |place| self.core.physical.storage_celsius(place),
            );
            self.work_checked_revision = None;
            self.observe_arrival_facts(&progress.arrivals);
        }
        progress.arrivals
    }

    pub(super) fn local_walk_exclusions(&self, blocked: &[u64]) -> Vec<u64> {
        let resting = self.blocked_with_rest(blocked);
        let mut busy = resting.as_deref().unwrap_or(blocked).to_vec();
        if let Some(owner) = self.tactical() {
            busy.extend(owner.actors());
        }
        busy.par_extend(self.core.physical.work().par_iter().filter_map(|row| {
            (row.phase == game_lot_runtime::Phase::Working && !self.work_is_voluntarily_paused(row.job.id))
                .then_some(row.job.worker)
        }));
        if let Some(shared) = &self.shared_work {
            busy.par_extend(shared.sessions.par_iter().map(|row| row.event.person));
        }
        if let Some(schedule) = &self.schedule {
            busy.par_extend(
                schedule
                    .pending_cultivation
                    .par_iter()
                    .map(|row| row.person),
            );
            busy.par_extend(schedule.pending_gathering.par_iter().map(|row| row.person));
        }
        busy.par_sort_unstable();
        busy.dedup();
        busy
    }

    pub(super) fn has_ranked_local_walks(&self) -> bool {
        self.walking().is_some()
            && self
                .schedule
                .as_ref()
                .and_then(|schedule| schedule.personal_choices.as_ref())
                .is_some_and(|profiles| {
                    profiles.par_iter().any(|profile| {
                        profile.preferences.iter().any(|row| {
                            matches!(
                                row.domain,
                                personal_choice::WALK_TO_STOCK | personal_choice::WALK_TO_STORE
                            )
                        })
                    })
                })
    }

    fn declares_local_walk(&self, trip: &CoreLocalTrip) -> bool {
        let Some(key) = trip.key() else {
            return false;
        };
        self.schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_ref())
            .and_then(|profiles| {
                profiles
                    .binary_search_by_key(&trip.request.person, |row| row.id)
                    .ok()
                    .map(|index| &profiles[index])
            })
            .is_some_and(|person| {
                person
                    .preferences
                    .binary_search_by_key(&key.domain, |row| row.domain)
                    .is_ok()
            })
    }

    fn plan_local_walks(
        &self,
        blocked: &[u64],
        view: &game_lots::View,
        claims: Option<&game_economy_claims::Index<'_>>,
    ) -> Result<Option<LocalWalkPlan>, String> {
        let Some(owner) = &self.local_transport else {
            return Ok(None);
        };
        let Some(walking) = &owner.walking else {
            return Ok(None);
        };
        let mut busy = self.local_walk_exclusions(blocked);
        if let Some(owner) = self.confinement() {
            busy.par_extend(owner.holds.par_iter().map(|hold| hold.person));
            busy.par_sort_unstable();
            busy.dedup();
        }
        let make_trip = |request: Request, motive| CoreLocalTrip {
            origin: walking.location(request.person, request.region),
            request,
            motive,
        };
        let ordinary = game_economy_local_transport::walking::personal_requests(
            owner,
            walking,
            &self.core.people,
            view,
            (&busy, &[]),
            self.opinions.as_ref(),
            (u32::MAX, self.core.physical.goods(), claims, self.core.simulated_millis()),
        );
        let cellars = if owner.preservation.is_empty() {
            Vec::new()
        } else {
            game_economy_local_transport::Context {
                now: self.core.simulated_millis(),
                owner,
                people: &self.core.people,
                view,
                opinions: self.opinions.as_ref(),
                claims,
                busy: &busy,
                max_hunger: u32::MAX,
                manual: None,
                walking: Some(walking),
                storage_celsius: &|place| self.core.physical.storage_celsius(place),
            }
            .cellar_walks(&ordinary)
        };
        let mut trips: Vec<_> = ordinary
            .into_par_iter()
            .map(|request| make_trip(request, WalkMotive::Ordinary))
            .collect();
        trips.par_extend(
            cellars
                .into_par_iter()
                .map(|request| make_trip(request, WalkMotive::Preservation)),
        );
        let occupied = |trips: &[CoreLocalTrip]| {
            let mut rows = busy.clone();
            rows.par_extend(trips.par_iter().map(|trip| trip.request.person));
            rows.par_sort_unstable();
            rows.dedup();
            rows
        };
        if self.has_frontier_food_choices() {
            let food = self.frontier_food_walks(walking, view, &occupied(&trips));
            trips.par_extend(food.into_par_iter().map(|request| make_trip(request, WalkMotive::Ordinary)));
        }
        if self.has_expedition_supply_walks() {
            let supply = self.expedition_supply_walks(&occupied(&trips));
            trips.par_extend(supply.into_par_iter().map(|row| {
                make_trip(
                    row.request,
                    WalkMotive::Expedition {
                        itinerary: row.itinerary,
                        first_attempt: row.first_attempt,
                        for_provisions: row.for_provisions,
                    },
                )
            }));
        }
        let mut searches_without_trips = Vec::new();
        if self.goals.is_some() && !owner.goal_fetchers.is_empty() {
            let mut plan = self.plan_local_goal_routes(owner, walking, view, &occupied(&trips))?;
            plan.searches.par_sort_unstable_by_key(|row| row.person);
            trips.par_extend(plan.requests.into_par_iter().map(|request| {
                let search = plan
                    .searches
                    .binary_search_by_key(&request.person, |row| row.person)
                    .ok()
                    .map(|index| Box::new(plan.searches[index].search.clone()));
                make_trip(request, WalkMotive::Goal { search })
            }));
            searches_without_trips = plan
                .searches
                .into_par_iter()
                .filter(|row| row.request.is_none())
                .collect();
        }
        trips.par_sort_unstable_by_key(|trip| trip.request.person);
        Ok(Some(LocalWalkPlan {
            trips,
            searches_without_trips,
        }))
    }

    pub(super) fn local_walk_opportunities(
        &self,
        busy: &[u64],
        view: &game_lots::View,
        claims: Option<&game_economy_claims::Index<'_>>,
    ) -> Result<Vec<CoreLocalTrip>, String> {
        let Some(plan) = self.plan_local_walks(busy, view, claims)? else {
            return Ok(Vec::new());
        };
        let walking = self.walking().expect("prepared walking");
        Ok(plan
            .trips
            .into_par_iter()
            .filter(|trip| {
                self.declares_local_walk(trip)
                    && !walking.moving(trip.request.person, trip.request.region)
            })
            .collect())
    }

    fn publish_local_walks(
        &mut self,
        starts: &[Request],
        mut halting: Vec<u64>,
    ) -> Result<Vec<Event>, String> {
        if starts.is_empty() && halting.is_empty() {
            return Ok(Vec::new());
        }
        let mut next = self.walking().expect("prepared walking").prepare(
            &self.core.people,
            starts,
            self.core.physical.tick(),
        )?;
        let clock = next.elapsed.as_mut().expect("elapsed walking");
        clock.paused.append(&mut halting);
        clock.paused.par_sort_unstable();
        clock.paused.dedup();
        let events = next.events.par_iter().cloned().collect();
        self.local_transport
            .as_mut()
            .expect("local transport")
            .walking = Some(next);
        self.work_checked_revision = None;
        Ok(events)
    }

    fn publish_trip_motives(
        &mut self,
        trips: &[CoreLocalTrip],
        (admitted, continuing): (&[u64], &[u64]),
        mut searches: Vec<Search>,
        release_unmentioned: impl Fn(u64) -> bool + Sync,
    ) {
        let mut attempts: Vec<_> = trips
            .par_iter()
            .filter(|trip| admitted.binary_search(&trip.request.person).is_ok())
            .filter_map(|trip| match trip.motive {
                WalkMotive::Expedition { first_attempt, for_provisions, .. } => {
                    first_attempt.map(|(itinerary, store)| {
                        game_economy_expeditions::provisions::SupplyVisit { itinerary, store, for_provisions }
                    })
                }
                _ => None,
            })
            .collect();
        if !attempts.is_empty() {
            self.expeditions
                .as_mut()
                .expect("supply itineraries")
                .record_supply_store_attempts(&mut attempts);
        }
        searches.par_extend(
            trips
                .par_iter()
                .filter(|trip| continuing.binary_search(&trip.request.person).is_ok())
                .filter_map(|trip| {
                    let WalkMotive::Goal {
                        search: Some(search),
                    } = &trip.motive
                    else {
                        return None;
                    };
                    Some(Search {
                        person: trip.request.person,
                        request: Some(trip.request),
                        search: search.as_ref().clone(),
                    })
                }),
        );
        self.publish_local_goal_searches(searches, release_unmentioned);
    }

    pub(super) fn walk_chosen_locally(
        &mut self,
        blocked: &[u64],
        intents: &[CoreChoiceIntent],
    ) -> Result<ChosenLocalWalks, String> {
        let tick = self.core.physical.tick();
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let view = self.core.physical.view(tick)?;
        let current = self.local_walk_opportunities(blocked, &view, claims.as_ref())?;
        let starts: Vec<_> = intents
            .par_iter()
            .filter_map(|intent| {
                let selected = intent.local_trip.as_deref()?;
                let index = current
                    .binary_search_by_key(&intent.actor, |row| row.request.person)
                    .ok()?;
                (current[index] == *selected).then_some(selected.request)
            })
            .collect();
        let events = self.publish_local_walks(&starts, Vec::new())?;
        let mut admitted: Vec<_> = events
            .par_iter()
            .filter_map(|event| (event.outcome == Outcome::Progressed).then_some(event.person))
            .collect();
        admitted.par_sort_unstable();
        self.publish_trip_motives(&current, (&admitted, &admitted), Vec::new(), |person| {
            admitted.binary_search(&person).is_ok()
        });
        let choices = intents
            .par_iter()
            .map(|intent| {
                let outcome = if admitted.binary_search(&intent.actor).is_ok() {
                    CoreChoiceOutcome::Accepted
                } else if starts
                    .binary_search_by_key(&intent.actor, |request| request.person)
                    .is_ok()
                {
                    CoreChoiceOutcome::Denied
                } else {
                    CoreChoiceOutcome::Stale
                };
                CoreChoiceEvent {
                    tick,
                    offset_millis,
                    actor: intent.actor,
                    key: Some(intent.key),
                    outcome,
                }
            })
            .collect();
        Ok(ChosenLocalWalks {
            people: admitted,
            events,
            choices,
        })
    }

    pub(super) fn walk_autonomously(&mut self, blocked: &[u64]) -> Result<Vec<Event>, String> {
        if self.walking().is_none() {
            return Ok(Vec::new());
        }
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let view = self.core.physical.view(self.core.physical.tick())?;
        let plan = self
            .plan_local_walks(blocked, &view, claims.as_ref())?
            .expect("walking plan");
        let reviewed = self.schedule.as_ref().map_or_else(Vec::new, |schedule| {
            schedule.reviewed_local_departures.clone()
        });
        let walking = self.walking().expect("walking owner");
        let halting: Vec<_> = walking
            .positions
            .par_iter()
            .filter_map(|position| {
                let Location::Walking { region, .. } = position.location else {
                    return None;
                };
                let id = position.person;
                let actor = self.core.person(id)?;
                (!actor.controlled
                    && walking.moving(id, region)
                    && reviewed.binary_search(&id).is_err()
                    && plan
                        .trips
                        .binary_search_by_key(&id, |trip| trip.request.person)
                        .is_err())
                .then_some(id)
            })
            .collect();
        let starts: Vec<_> = plan
            .trips
            .par_iter()
            .filter_map(|trip| {
                let request = trip.request;
                (!walking.moving(request.person, request.region)
                    && !self.declares_local_walk(trip)
                    && reviewed.binary_search(&request.person).is_err())
                .then_some(request)
            })
            .collect();
        let mut continuing: Vec<_> = plan
            .trips
            .par_iter()
            .filter_map(|trip| {
                (walking.moving(trip.request.person, trip.request.region)
                    && reviewed.binary_search(&trip.request.person).is_err())
                .then_some(trip.request.person)
            })
            .collect();
        let events = self.publish_local_walks(&starts, halting)?;
        let mut admitted: Vec<_> = events
            .par_iter()
            .filter_map(|event| (event.outcome == Outcome::Progressed).then_some(event.person))
            .collect();
        admitted.par_sort_unstable();
        continuing.extend(admitted.iter().copied());
        continuing.par_sort_unstable();
        continuing.dedup();
        self.publish_trip_motives(
            &plan.trips,
            (&admitted, &continuing),
            plan.searches_without_trips,
            |person| reviewed.binary_search(&person).is_err(),
        );
        Ok(events)
    }

    pub fn walk_controlled(
        &mut self,
        person: u64,
        destination: Endpoint,
    ) -> Result<Outcome, String> {
        if self
            .core
            .elapsed_millis()
            .is_none_or(|offset| offset >= self.core.physical.tick_millis())
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before walking".into());
        }
        if self.held_at(person).is_some() {
            return Err("a physical barrier blocks walking".into());
        }
        let actor = self
            .core
            .people
            .binary_search_by_key(&person, |row| row.id)
            .ok()
            .map(|index| &self.core.people[index])
            .filter(|row| row.controlled && row.health > 0)
            .ok_or("walking requires an available controlled person")?;
        let region = actor.region.ok_or("person is between regions")?;
        if self.construction_clock.site_of(person).is_some() || self
            .local_walk_exclusions(&[])
            .binary_search(&person)
            .is_ok()
        {
            return Err("person is occupied".into());
        }
        let owner = self
            .local_transport
            .as_mut()
            .and_then(|owner| owner.walking.as_mut())
            .ok_or("local walking is disabled")?;
        let next = owner.prepare(
            &self.core.people,
            &[Request {
                person,
                region,
                destination,
            }],
            self.core.physical.tick(),
        )?;
        let outcome = next.events[0].outcome;
        *owner = next;
        self.work_checked_revision = None;
        Ok(outcome)
    }

    pub fn pause_controlled_walk(&mut self, person: u64, paused: bool) -> Result<bool, String> {
        let actor = self
            .core
            .people
            .binary_search_by_key(&person, |row| row.id)
            .ok()
            .map(|index| &self.core.people[index])
            .filter(|row| row.controlled && row.health > 0)
            .ok_or("walking requires an available controlled person")?;
        let region = actor.region.ok_or("person is between regions")?;
        if !paused
            && self
                .local_walk_exclusions(&[])
                .binary_search(&person)
                .is_ok()
        {
            return Err("person is occupied".into());
        }
        let owner = self
            .local_transport
            .as_mut()
            .and_then(|owner| owner.walking.as_mut())
            .ok_or("local walking is disabled")?;
        let changed = owner.pause(person, region, paused);
        if changed {
            self.work_checked_revision = None;
        }
        Ok(changed)
    }
}
