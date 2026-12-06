//! Personal repair of physically identified tools.
use super::*;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreToolRepairResults {
    pub actors: Vec<u64>,
    pub events: Vec<game_economy_work::tool_wear::RepairEvent>,
}

impl CoreHost {
    /// Combine rest and tool blockers while retaining one desired work rate.
    pub(super) fn sync_work_rates(&mut self, blocked: &[u64]) -> Result<(), String> {
        if self.tool_requirements.is_empty()
            && self.core.rules.starvation_rate.is_none()
            && self.paused_work_rates.is_empty()
            && self.work_capabilities.is_none()
            && self.fatigue.is_none()
            && self.health.is_none()
            && self.personal_conflict.is_none()
            && self
                .dependent_care
                .as_ref()
                .is_none_or(|owner| owner.elapsed.is_none())
            && self.shared_work.as_ref().is_none_or(|owner| {
                owner
                    .sessions
                    .par_iter()
                    .all(|session| blocked.binary_search(&session.event.person).is_err())
            })
        {
            return Ok(());
        }
        let interval = self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?;
        let revision = interval.custody_revision;
        if self.work_checked_revision == Some(revision) && self.work_checked_blocked == blocked {
            return Ok(());
        }
        let mut rates: Vec<_> = interval
            .rates
            .par_iter()
            .map(|&(job, rate)| (job, rate, false))
            .collect();
        rates.par_extend(
            self.paused_work_rates
                .par_iter()
                .map(|&(job, rate)| (job, rate, true)),
        );
        rates.par_sort_unstable_by_key(|row| row.0);
        let mut attempts: Vec<_> = rates
            .par_iter()
            .map(|(id, _, _)| {
                self.core
                    .physical
                    .work()
                    .binary_search_by_key(id, |row| row.job.id)
                    .ok()
                    .map_or((0, 0), |index| {
                        let job = &self.core.physical.work()[index].job;
                        (job.worker, job.recipe)
                    })
            })
            .collect();
        if let Some(owner) = &self.shared_work
            && self.work_capabilities.is_some()
        {
            attempts.par_extend(
                owner
                    .sessions
                    .par_iter()
                    .map(|row| (row.event.person, row.event.recipe)),
            );
        }
        let capable = self.work_capability_checks(&attempts);
        let view = if self.tool_requirements.is_empty() {
            None
        } else {
            Some(self.core.physical.view(self.core.physical.tick())?)
        };
        let resting = self
            .fatigue
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.fatigue.resting());
        let choices: Vec<_> = rates
            .par_iter()
            .enumerate()
            .filter_map(|(rate_index, &(id, rate, was_paused))| {
                let index = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&id, |row| row.job.id)
                    .ok()?;
                let work = &self.core.physical.work()[index];
                if work.phase != game_lot_runtime::Phase::Working {
                    return None;
                }
                if work.job.remaining == 0 {
                    return Some((id, rate, false));
                }
                let present = view.as_ref().is_none_or(|view| {
                    game_economy_work::tools::available(
                        &self.tool_requirements,
                        view,
                        work.job.worker,
                        work.job.recipe,
                    )
                });
                let rests = resting.binary_search(&work.job.worker).is_ok();
                let worker = self
                    .core
                    .people
                    .binary_search_by_key(&work.job.worker, |person| person.id)
                    .ok()
                    .map(|i| &self.core.people[i]);
                let able = worker.is_some_and(|person| {
                    person.health > 0
                        && person.region == Some(work.job.region)
                        && blocked.binary_search(&person.id).is_err()
                });
                let dead = worker.is_none_or(|person| person.health == 0);
                Some((
                    id,
                    rate,
                    self.work_is_voluntarily_paused(id)
                        || !present
                        || rests
                        || dead
                        || !capable[rate_index]
                        || (was_paused && !able),
                ))
            })
            .collect();
        let mut unavailable: Vec<_> = self.shared_work.as_ref().map_or_else(Vec::new, |owner| {
            owner
                .sessions
                .par_iter()
                .enumerate()
                .filter(|(index, session)| {
                    capable.get(rates.len() + index) == Some(&false)
                        || choices
                            .binary_search_by_key(&session.event.job, |row| row.0)
                            .ok()
                            .is_none_or(|i| choices[i].2)
                        || blocked.binary_search(&session.event.person).is_ok()
                        || resting.binary_search(&session.event.person).is_ok()
                        || view.as_ref().is_some_and(|view| {
                            !game_economy_work::tools::available(
                                &self.tool_requirements,
                                view,
                                session.event.person,
                                session.event.recipe,
                            )
                        })
                        || self
                            .core
                            .people
                            .binary_search_by_key(&session.event.person, |person| person.id)
                            .ok()
                            .is_none_or(|i| {
                                let helper = &self.core.people[i];
                                helper.health == 0
                                    || self
                                        .core
                                        .physical
                                        .work()
                                        .binary_search_by_key(&session.event.job, |row| row.job.id)
                                        .ok()
                                        .is_none_or(|j| {
                                            helper.region
                                                != Some(self.core.physical.work()[j].job.region)
                                        })
                            })
                })
                .map(|(_, session)| session.event.person)
                .collect()
        });
        if !unavailable.is_empty() {
            unavailable.par_sort_unstable();
            self.withdraw_shared_helpers(&unavailable)?;
            return self.sync_work_rates(blocked);
        }
        let enabled: Vec<_> = choices
            .par_iter()
            .filter(|row| !row.2)
            .map(|row| (row.0, row.1))
            .collect();
        let paused: Vec<_> = choices
            .par_iter()
            .filter(|row| row.2)
            .map(|row| (row.0, row.1))
            .collect();
        self.core.physical.replace_interval_rates(&enabled)?;
        self.paused_work_rates = paused;
        self.work_checked_revision = Some(revision);
        self.work_checked_blocked = blocked.to_vec();
        Ok(())
    }
    /// Stage each person's repair and its actual consumed material together.
    pub fn repair_tools_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreToolRepairResults, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let Some(owner) = self
            .tool_wear
            .as_ref()
            .filter(|owner| !owner.repairs.is_empty())
        else {
            return Ok(CoreToolRepairResults::default());
        };
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis() || self.core.has_due_event()? {
            return Err("publish pending interval events before tool repair".into());
        }
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .map(|work| work.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let repairs = owner.prepare_repairs(
            &self.core.physical,
            &self.core.people,
            &busy,
            &[],
            self.core.rules.max_work_hunger,
            1,
        )?;
        self.commit_tool_repairs(repairs)
    }

    /// Observe a physically carried item's current damage and full durability.
    pub fn carried_item_condition(&self, person: u64, item: u64) -> Option<(u64, u64)> {
        self.controlled_person(person).ok()?;
        if self.core.physical.item_place(item) != Some(game_lots::Place::Person(person)) {
            return None;
        }
        let owner = self.tool_wear.as_ref()?;
        let condition = owner.condition(item)?;
        let rule = owner.rule(condition.good)?;
        Some((condition.damage, rule.durability))
    }

    /// Repair a carried item using the controlled person's own materials.
    pub fn repair_controlled_item(
        &mut self,
        person: u64,
        item: u64,
    ) -> Result<game_economy_work::tool_wear::RepairEvent, String> {
        self.controlled_person(person)?;
        if self.core.has_due_event()?
            || self.held_at(person).is_some()
            || self.construction_clock.site_of(person).is_some()
            || self
                .local_walk_exclusions(&[])
                .binary_search(&person)
                .is_ok()
        {
            return Err("the controlled person cannot repair an item now".into());
        }
        let owner = self.tool_wear.as_ref().ok_or("item wear is disabled")?;
        let request = owner.prepare_manual_repair(
            &self.core.physical,
            &self.core.people,
            person,
            item,
            u32::MAX,
            1,
        )?;
        Ok(self
            .commit_tool_repairs(vec![request])?
            .events
            .pop()
            .expect("one repair request produces one receipt"))
    }

    /// Commit only requests already selected and revalidated by the caller.
    pub(super) fn commit_tool_repairs(
        &mut self,
        mut repairs: Vec<(u64, u64, game_lots::Transaction)>,
    ) -> Result<CoreToolRepairResults, String> {
        if repairs.is_empty() {
            return Ok(CoreToolRepairResults::default());
        }
        let tick = self.core.physical.tick();
        if self.tool_wear.is_none() {
            return Err("tool repair requires an owner".into());
        }
        repairs
            .par_iter_mut()
            .for_each(|(_, _, action)| action.movements[0].id = action.id);
        let mut actors: Vec<_> = repairs.par_iter().map(|row| row.0).collect();
        actors.par_sort_unstable();
        actors.dedup();
        let actions: Vec<_> = repairs.par_iter().map(|row| row.2.clone()).collect();
        let physical = self
            .core
            .physical
            .prepare_interval_consumption(&actions, self.core.seed)?;
        let mut outcomes = physical.transactions().to_vec();
        outcomes.par_sort_unstable_by_key(|outcome| outcome.id);
        let next = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        self.core
            .physical
            .validate_interval_consumption(&physical)?;
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(next) = next {
            self.tool_wear = Some(next);
        }
        let owner = self.tool_wear.as_mut().expect("validated repair owner");
        owner.advance(&[], &repairs, &outcomes, &[], tick);
        let events = owner.events.clone();
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        Ok(CoreToolRepairResults { actors, events })
    }
}
