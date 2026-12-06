//! Personal food-seeking travel based on each person's remembered reports.
mod scouting;
use super::*;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreFoodSearch {
    pub search: crate::FoodSearch,
    /// Reads saves written before knowledge became an independent owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knowledge: Option<game_economy_knowledge::Knowledge>,
    /// Reads saves written before claims became an independent owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<game_economy_claims::Claims>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreFoodProvision {
    pub actors: Vec<u64>,
    pub outcomes: Vec<game_lots::TransactionOutcome>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreFoodTrip {
    pub person: u64,
    pub destination: u64,
    pub source: u64,
    pub target: Option<u64>,
    pub evidence: Option<game_economy_knowledge::Record>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub frontier: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    reinforce: bool,
}

impl CoreFoodTrip {
    pub(super) fn expected_food(&self) -> i64 {
        self.evidence
            .as_ref()
            .map_or(1, |record| i64::from(record.food))
    }
}

pub(super) struct ChosenFoodTrips {
    pub people: Vec<u64>,
    pub departures: Vec<travel::DepartureOutcome>,
    pub choices: Vec<CoreChoiceEvent>,
    pub receipts: Vec<FoodTripReceipt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoodTripReceipt {
    pub trip: CoreFoodTrip,
    pub departed: bool,
}

#[derive(Default)]
pub(super) struct FoodSearchReview {
    pub departures: Vec<travel::DepartureOutcome>,
    pub scouting: Vec<FoodTripReceipt>,
}

impl Clone for CoreFoodSearch {
    fn clone(&self) -> Self {
        Self {
            search: self.search.clone(),
            claims: self.claims.clone(),
            knowledge: self
                .knowledge
                .as_ref()
                .map(|knowledge| game_economy_knowledge::Knowledge {
                    max_records: knowledge.max_records,
                    minds: knowledge.minds.par_iter().cloned().collect(),
                    retention: knowledge.retention.par_iter().cloned().collect(),
                    episodes: knowledge.episodes.clone(),
                }),
        }
    }
}

impl CoreHost {
    /// People personally seek a portion from their local regional stock.
    pub fn acquire_food_autonomously(
        &mut self,
        occupied: &[u64],
    ) -> Result<CoreFoodProvision, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        if self.food_search.is_none() {
            return Ok(CoreFoodProvision::default());
        }
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before food acquisition".into());
        }
        let off_stock = self.block_away_from_stock(occupied);
        let occupied = off_stock.as_deref().unwrap_or(occupied);
        let extra = self.blocked_with_rest(occupied);
        let occupied = extra.as_deref().unwrap_or(occupied);
        let mut busy = occupied.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working && !self.work_is_voluntarily_paused(row.job.id))
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let tick = self.core.physical.tick();
        let view = self.core.physical.view(tick)?;
        let claims = self.claims.as_ref();
        let index = claims.map(game_economy_claims::Claims::index);
        let plan = game_economy_person::provision::prepare(
            &self.core.people,
            &self.core.rules,
            self.core.physical.goods(),
            (&view, &[], None),
            &busy,
            1,
            |person, region, good| {
                index
                    .as_ref()
                    .map_or(Some(0), |index| index.food_access(person, region, good))
            },
        )?;
        self.commit_provision(plan)
    }

    /// Publish claim consequences and commit a previously selected pickup batch.
    pub(super) fn commit_provision(
        &mut self,
        plan: game_economy_person::provision::Plan,
    ) -> Result<CoreFoodProvision, String> {
        if plan.actions.is_empty() {
            return Ok(CoreFoodProvision::default());
        }
        let draft = self
            .core
            .physical
            .prepare_interval_transfer(&plan.actions, self.core.seed)?;
        let tools = self.stage_tools(&[], None, draft.item_updates())?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        let claims =
            self.stage_food_claims(&game_economy_claims::pickups(&plan), draft.transactions());
        let outcomes = self.core.physical.commit_interval_consumption(draft)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        if let Some((owner, opinions)) = claims {
            self.claims = Some(owner);
            self.opinions = opinions;
        }
        Ok(CoreFoodProvision {
            actors: plan.actors,
            outcomes: outcomes.transactions,
        })
    }

    pub(super) fn stage_food_claims(
        &self,
        uses: &[game_economy_claims::Use],
        transactions: &[game_lots::TransactionOutcome],
    ) -> Option<(game_economy_claims::Claims, Option<game_opinions::Opinions>)> {
        let mut claims = self.claims.as_ref().filter(|_| !uses.is_empty())?.clone();
        let mut opinions = self.opinions.clone();
        let tick = self.core.physical.tick();
        let old_events: Vec<_> = std::mem::take(&mut claims.events)
            .into_par_iter()
            .filter(|event| event.tick == tick)
            .collect();
        let events = game_lot_runtime::Events {
            tick,
            physical_actions: transactions.par_iter().cloned().collect(),
            started: vec![],
            start_denied: vec![],
            abandoned: vec![],
            suspended: vec![],
            adopted: vec![],
            finished: vec![],
            delivered: vec![],
            output_lost: vec![],
            interrupted: vec![],
            returned: vec![],
            empty_returns: vec![],
            spoiled: vec![],
            physical_movements: Default::default(),
        };
        game_economy_claims::publish(
            &mut claims,
            uses,
            &events,
            &self.core.people,
            &mut opinions,
            None,
        );
        claims.events.par_extend(old_events);
        claims
            .events
            .par_sort_unstable_by_key(|e| (e.tick, e.claimant, e.person, e.region, e.good));
        Some((claims, opinions))
    }

    fn food_search_exclusions(&self, occupied: &[u64]) -> Vec<u64> {
        let off_stock = self.block_away_from_stock(occupied);
        let occupied = off_stock.as_deref().unwrap_or(occupied);
        let extra = self.blocked_with_rest(occupied);
        let occupied = extra.as_deref().unwrap_or(occupied);
        let mut busy = occupied.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working && !self.work_is_voluntarily_paused(row.job.id))
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        busy
    }

    fn prepare_food_search(
        &self,
        owner: &CoreFoodSearch,
        knowledge: &game_economy_knowledge::Knowledge,
        view: &game_lots::View,
        busy: &[u64],
        include_evidence: bool,
    ) -> Result<crate::food_search::Plan, String> {
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let plan = crate::food_search::Context {
            owner: &owner.search,
            knowledge,
            travel: self
                .core
                .travel
                .as_ref()
                .ok_or("food search needs travel")?,
            people: &self.core.people,
            goods: self.core.physical.goods(),
            view,
            claims: claims.as_ref(),
            busy,
            stock_time: self.stock_time(),
        }
        .prepare(include_evidence);
        Ok(plan)
    }

    fn declares_food_trip(&self, person: u64) -> bool {
        self.schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_ref())
            .and_then(|profiles| {
                profiles
                    .binary_search_by_key(&person, |profile| profile.id)
                    .ok()
                    .map(|index| &profiles[index])
            })
            .is_some_and(|profile| {
                profile
                    .preferences
                    .binary_search_by_key(&personal_choice::SEEK_FOOD, |preference| {
                        preference.domain
                    })
                    .is_ok()
            })
    }

    pub(super) fn has_ranked_food_trips(&self) -> bool {
        self.food_search.as_ref().is_some_and(|owner| {
            owner
                .search
                .people
                .par_iter()
                .any(|row| row.enabled && self.declares_food_trip(row.person))
        })
    }

    pub(super) fn food_trip_opportunities(
        &self,
        occupied: &[u64],
        view: &game_lots::View,
    ) -> Result<Vec<CoreFoodTrip>, String> {
        let Some(owner) = &self.food_search else {
            return Ok(Vec::new());
        };
        let knowledge = self
            .knowledge
            .as_ref()
            .ok_or("food search needs knowledge")?;
        let busy = self.food_search_exclusions(occupied);
        let mut plan = self.prepare_food_search(owner, knowledge, view, &busy, true)?;
        plan.departures.par_sort_unstable_by_key(|row| row.person);
        plan.targets.par_sort_unstable();
        Ok(plan
            .departures
            .into_par_iter()
            .filter_map(|row| {
                if !self.declares_food_trip(row.person) {
                    return None;
                }
                let source = self.core.person(row.person)?.region?;
                let target = plan
                    .targets
                    .binary_search_by_key(&row.person, |row| row.0)
                    .ok()
                    .map(|index| plan.targets[index].1);
                let evidence = plan
                    .evidence
                    .binary_search_by_key(&row.person, |row| row.person)
                    .ok()
                    .map(|index| &plan.evidence[index]);
                Some(CoreFoodTrip {
                    person: row.person,
                    source,
                    destination: row.destination,
                    target,
                    evidence: evidence.map(|row| row.record.clone()),
                    frontier: plan.frontiers.binary_search(&row.person).is_ok(),
                    reinforce: evidence.is_some_and(|row| row.reinforce),
                })
            })
            .collect())
    }

    /// Stage ordinary search decisions and current route observations together.
    pub fn seek_food_autonomously(
        &mut self,
        occupied: &[u64],
    ) -> Result<Vec<travel::DepartureOutcome>, String> {
        self.review_food_search(occupied).map(|review| review.departures)
    }

    pub(super) fn review_food_search(
        &mut self,
        occupied: &[u64],
    ) -> Result<FoodSearchReview, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = &self.food_search else {
            return Ok(FoodSearchReview::default());
        };
        let old_knowledge = self
            .knowledge
            .as_ref()
            .ok_or("food search needs knowledge")?;
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before food search".into());
        }
        let busy = self.food_search_exclusions(occupied);
        let view = self.core.physical.view(self.core.physical.tick())?;
        let knowledge = game_economy_knowledge::advance(
            Some(old_knowledge),
            &self.core.people,
            self.core.physical.goods(),
            &view,
            None,
            None,
            game_economy_knowledge::ObservationAccess {
                now: self.stock_time(),
                not_at_stock: &busy,
            },
        )?
        .ok_or("food search needs knowledge")?;
        let mut plan = self.prepare_food_search(owner, &knowledge, &view, &busy, false)?;
        if self.has_ranked_food_trips() {
            plan.departures = plan
                .departures
                .into_par_iter()
                .filter(|departure| !self.declares_food_trip(departure.person))
                .collect();
            plan.targets = plan
                .targets
                .into_par_iter()
                .filter(|(person, _)| !self.declares_food_trip(*person))
                .collect();
            plan.evidence = plan
                .evidence
                .into_par_iter()
                .filter(|row| !self.declares_food_trip(row.person))
                .collect();
        }
        let planned: Vec<_> = if plan.frontiers.is_empty() {
            Vec::new()
        } else {
            plan.departures.par_iter().filter_map(|row| {
                if plan.frontiers.binary_search(&row.person).is_err() {
                    return None;
                }
                Some(CoreFoodTrip {
                    person: row.person,
                    source: self.core.person(row.person)?.region?,
                    destination: row.destination,
                    target: Some(row.destination),
                    evidence: None,
                    frontier: true,
                    reinforce: false,
                })
            }).collect()
        };
        let departures = self.commit_food_search(plan, knowledge, &busy)?;
        let scouting = planned.into_par_iter().filter_map(|trip| {
            let slot = departures.binary_search_by_key(&trip.person, |row| row.person).ok()?;
            Some(FoodTripReceipt { trip, departed: departures[slot].departed })
        }).collect();
        Ok(FoodSearchReview { departures, scouting })
    }

    pub(super) fn seek_chosen_food(
        &mut self,
        occupied: &[u64],
        intents: &[CoreChoiceIntent],
    ) -> Result<ChosenFoodTrips, String> {
        let tick = self.core.physical.tick();
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let view = self.core.physical.view(tick)?;
        let current = self.food_trip_opportunities(occupied, &view)?;
        let selected: Vec<_> = intents
            .par_iter()
            .filter_map(|intent| {
                let trip = intent.food_trip.as_deref()?;
                let index = current
                    .binary_search_by_key(&intent.actor, |row| row.person)
                    .ok()?;
                (&current[index] == trip).then_some(trip)
            })
            .collect();
        let departures = if selected.is_empty() {
            Vec::new()
        } else {
            let busy = self.food_search_exclusions(occupied);
            let knowledge = self
                .knowledge
                .clone()
                .ok_or("food search needs knowledge")?;
            let plan = crate::food_search::Plan {
                departures: selected
                    .par_iter()
                    .map(|trip| travel::Departure {
                        person: trip.person,
                        destination: trip.destination,
                    })
                    .collect(),
                targets: selected
                    .par_iter()
                    .filter_map(|trip| trip.target.map(|target| (trip.person, target)))
                    .collect(),
                abandoned: Vec::new(),
                frontiers: Vec::new(),
                evidence: selected
                    .par_iter()
                    .filter_map(|trip| {
                        Some(crate::food_search::Evidence {
                            person: trip.person,
                            record: trip.evidence.clone()?,
                            reinforce: trip.reinforce,
                        })
                    })
                    .collect(),
            };
            self.commit_food_search(plan, knowledge, &busy)?
        };
        let people = departures
            .par_iter()
            .filter_map(|row| row.departed.then_some(row.person))
            .collect();
        let choices = intents
            .par_iter()
            .map(|intent| {
                let outcome = match departures.binary_search_by_key(&intent.actor, |row| row.person)
                {
                    Ok(index) if departures[index].departed => CoreChoiceOutcome::Accepted,
                    Ok(_) => CoreChoiceOutcome::Denied,
                    Err(_) => CoreChoiceOutcome::Stale,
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
        let receipts = selected
            .par_iter()
            .filter_map(|trip| {
                let index = departures
                    .binary_search_by_key(&trip.person, |row| row.person)
                    .ok()?;
                Some(FoodTripReceipt {
                    trip: (**trip).clone(),
                    departed: departures[index].departed,
                })
            })
            .collect();
        Ok(ChosenFoodTrips {
            people,
            departures,
            choices,
            receipts,
        })
    }

    fn commit_food_search(
        &mut self,
        mut plan: crate::food_search::Plan,
        mut knowledge: game_economy_knowledge::Knowledge,
        busy: &[u64],
    ) -> Result<Vec<travel::DepartureOutcome>, String> {
        let tick = self.core.physical.tick();
        let travel = self
            .core
            .travel
            .as_ref()
            .ok_or("food search needs travel")?;
        let mut next_owner = CoreFoodSearch {
            search: self
                .food_search
                .as_ref()
                .ok_or("food search is disabled")?
                .search
                .clone(),
            knowledge: None,
            claims: None,
        };
        plan.departures.par_sort_unstable_by_key(|row| row.person);
        next_owner.search.publish_at(
            &plan.departures,
            &plan.targets,
            &plan.abandoned,
            tick,
            travel
                .travel_unit_millis
                .or_else(|| {
                    next_owner
                        .search
                        .retry_millis
                        .map(|_| self.core.physical.tick_millis())
                })
                .map(|unit| (self.core.simulated_millis(), unit)),
            travel.personal_routing,
        )?;
        if plan.departures.is_empty() {
            self.food_search = Some(next_owner);
            self.knowledge = Some(knowledge);
            return Ok(Vec::new());
        }
        let generation = self
            .core
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let (next_travel, people, outcomes) = travel.attempt_at(
            &self.core.people,
            &plan.departures,
            busy,
            tick,
            Some(self.core.simulated_millis()),
        )?;
        if plan.evidence.par_iter().any(|row| row.reinforce) {
            let mut departed: Vec<_> = outcomes
                .par_iter()
                .filter(|row| row.departed)
                .map(|row| row.person)
                .collect();
            departed.par_sort_unstable();
            let uses: Vec<_> = plan
                .evidence
                .into_par_iter()
                .filter(|row| row.reinforce && departed.binary_search(&row.person).is_ok())
                .map(|row| (row.person, row.record))
                .collect();
            knowledge
                .reinforce_uses_at(&uses, self.stock_time())
                .map_err(str::to_owned)?;
        }
        self.food_search = Some(next_owner);
        self.knowledge = Some(knowledge);
        self.core.travel = Some(next_travel);
        self.core.people = people;
        self.finish_regional_departures(&outcomes);
        self.core.generation = generation;
        self.work_checked_revision = None;
        Ok(outcomes)
    }
}
