//! Personal helper assignments to real, reserved work.
use super::*;
mod discovery;

pub(super) const LEAVE_CREW: u32 = 42;
pub(super) const KEEP_HELPING: u32 = 43;
const KEEP_HELPING_FROM_FEAR: u32 = 44;
const KEEP_HELPING_FROM_OBLIGATION: u32 = 45;

fn reviews_assistance(person: &game_personal_choice::Person) -> bool {
    person
        .preferences
        .iter()
        .any(|row| {
            matches!(
                row.domain,
                LEAVE_CREW | KEEP_HELPING | KEEP_HELPING_FROM_FEAR | KEEP_HELPING_FROM_OBLIGATION
            )
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CoreCrewStart {
    pub helper: u64,
    pub lead: u64,
    pub job: u64,
    pub recipe: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pressured: bool,
}

#[derive(Clone, Copy)]
pub(super) enum CrewScope<'a> {
    Local,
    Selected(&'a [(u64, u64)]),
    Opened(&'a [u64]),
}

type FatalAssistanceStage = (Vec<(u64, u64)>, Option<CoreSharedWork>);

#[derive(Clone, Copy)]
struct EffortChange {
    helper: u64,
    rate: u64,
    interrupted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreAssistSession {
    pub event: game_economy_work::shared::Event,
    pub elapsed_millis: u64,
    pub base_rate: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began_at_millis: Option<u128>,
}

impl CoreAssistSession {
    fn record(&self, tick: u64, period: u64, finished: bool, interrupted: bool) -> Option<CoreAssistRecord> {
        if self.elapsed_millis == 0 {
            return None;
        }
        let mut event = self.event.clone();
        event.tick = tick;
        event.progress = (u128::from(event.offered) * u128::from(self.elapsed_millis)
            / u128::from(period)).min(u128::from(u64::MAX)) as u64;
        event.finished = finished;
        event.interrupted = interrupted;
        Some(CoreAssistRecord { event, elapsed_millis: self.elapsed_millis })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreAssistRecord {
    pub event: game_economy_work::shared::Event,
    pub elapsed_millis: u64,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSharedWork {
    pub owner: game_economy_work::shared::SharedWork,
    #[serde(default)]
    pub sessions: Vec<CoreAssistSession>,
    #[serde(default)]
    pub records: Vec<CoreAssistRecord>,
}

pub(super) struct SharedBoundaryStage {
    tick: u64,
    ended: Vec<usize>,
    records: Vec<CoreAssistRecord>,
}

impl Clone for CoreSharedWork {
    fn clone(&self) -> Self {
        Self {
            owner: self.owner.clone(),
            sessions: self.sessions.par_iter().cloned().collect(),
            records: self.records.par_iter().cloned().collect(),
        }
    }
}
impl CoreSharedWork {
    pub(super) fn validate(
        &self,
        core: &CoreInterval,
        sites: Option<&CoreSites>,
    ) -> Result<(), String> {
        let sites = sites.ok_or("shared work requires work sites")?;
        let people: HashSet<_> = core.people.par_iter().map(|p| p.id).collect();
        let recipes: HashSet<_> = core.physical.recipes().par_iter().map(|r| r.id).collect();
        self.owner
            .validate(&people, &recipes, core.physical.tick())?;
        if let Some(succession) = &self.owner.succession {
            succession.validate_links(core.physical.work())?;
        }
        let interval = core
            .physical
            .work_interval()
            .ok_or("shared work requires an interval")?;
        let mut unavailable: Vec<_> = core
            .physical
            .work()
            .par_iter()
            .filter(|work| work.phase == game_lot_runtime::Phase::Working)
            .map(|work| work.job.worker)
            .collect();
        if let Some(travel) = &core.travel {
            unavailable.par_extend(travel.journeys.par_iter().map(|journey| journey.person));
        }
        unavailable.par_sort_unstable();
        unavailable.dedup();
        let mut helpers: Vec<_> = self
            .sessions
            .par_iter()
            .map(|session| session.event.person)
            .collect();
        helpers.par_sort_unstable();
        if helpers.par_windows(2).any(|pair| pair[0] == pair[1])
            || self.sessions.par_windows(2).any(|pair| {
                (pair[0].event.job, pair[0].event.person)
                    >= (pair[1].event.job, pair[1].event.person)
            })
            || self.sessions.par_iter().any(|session| {
                let event = &session.event;
                let valid_time = session.began_at_millis.map_or_else(
                    || {
                        event.tick == core.physical.tick()
                            && session.elapsed_millis <= interval.elapsed_millis
                    },
                    |began| {
                        event.tick <= core.physical.tick()
                            && core
                                .simulated_millis()
                                .checked_sub(began)
                                .is_some_and(|elapsed| u128::from(session.elapsed_millis) <= elapsed)
                    },
                );
                session.base_rate == 0
                    || !valid_time
                    || event.progress == 0
                    || event.progress != event.offered
                    || event.person == event.lead
                    || event.finished
                    || event.interrupted
                    || !people.contains(&event.person)
                    || unavailable.binary_search(&event.person).is_ok()
                    || core
                        .physical
                        .work()
                        .binary_search_by_key(&event.job, |row| row.job.id)
                        .ok()
                        .is_none_or(|i| {
                            let job = &core.physical.work()[i];
                            job.phase != game_lot_runtime::Phase::Working
                                || core
                                    .people
                                    .binary_search_by_key(&event.person, |person| person.id)
                                    .ok()
                                    .is_none_or(|i| {
                                        (core.people[i].health == 0 && job.job.remaining != 0)
                                            || core.people[i].region != Some(job.job.region)
                                    })
                                || job.job.worker != event.lead
                                || job.job.recipe != event.recipe
                        })
            })
        {
            return Err("invalid shared work sessions".into());
        }
        if self.records.par_iter().any(|record| {
            record.elapsed_millis == 0
                || !people.contains(&record.event.person)
                || record.event.tick > core.physical.tick()
                || record.event.progress
                    != ((u128::from(record.event.offered) * u128::from(record.elapsed_millis))
                        / u128::from(core.physical.work_rate_period_millis()))
                    .min(u128::from(u64::MAX)) as u64
        }) {
            return Err("invalid shared work history".into());
        }
        let limits: std::collections::HashMap<_, _> = self
            .owner
            .rules
            .par_iter()
            .map(|rule| (rule.recipe, rule.max_helpers))
            .collect();
        self.sessions
            .par_chunk_by(|a, b| a.event.job == b.event.job)
            .try_for_each(|group| -> Result<(), String> {
                if group
                    .par_iter()
                    .any(|row| row.base_rate != group[0].base_rate)
                {
                    return Err("invalid shared work rate".into());
                }
                let binding = sites
                    .facilities
                    .bindings
                    .binary_search_by_key(&group[0].event.job, |binding| binding.job)
                    .ok()
                    .map(|i| &sites.facilities.bindings[i])
                    .ok_or("shared job lacks a site")?;
                let maximum = *limits
                    .get(&group[0].event.recipe)
                    .ok_or("shared job lacks a crew rule")?;
                if group.len() as u128 > u128::from(maximum.min(binding.slots.saturating_sub(1))) {
                    return Err("shared crew exceeds its reserved capacity".into());
                }
                let sum = u128::from(group[0].base_rate)
                    + group
                        .par_iter()
                        .map(|row| u128::from(row.event.progress))
                        .sum::<u128>();
                let sum = u64::try_from(sum).map_err(|_| "invalid shared work rate")?;
                if interval
                    .rates
                    .binary_search_by_key(&group[0].event.job, |row| row.0)
                    .ok()
                    .is_none_or(|i| interval.rates[i].1 != sum)
                {
                    return Err("invalid shared work rate".into());
                }
                Ok(())
            })?;
        Ok(())
    }
}

impl CoreHost {
    pub(super) fn record_crew_starts(&self, run: &mut CoreRun, helpers: Vec<u64>) {
        let Some(owner) = &self.shared_work else {
            return;
        };
        let crew = owner
            .sessions
            .par_iter()
            .filter(|session| helpers.binary_search(&session.event.person).is_ok())
            .map(|session| CoreCrewStart {
                helper: session.event.person,
                lead: session.event.lead,
                job: session.event.job,
                recipe: session.event.recipe,
                pressured: session.event.pressured,
            })
            .collect();
        run.events.push(CoreRunEvent::Assists(helpers));
        run.events.push(CoreRunEvent::CrewStarts {
            at_millis: self.core.simulated_millis(),
            crew,
        });
    }

    pub(super) fn assisting_people(&self) -> Vec<u64> {
        let mut people: Vec<_> = self.shared_work.as_ref().map_or_else(Vec::new, |owner| {
            owner.sessions.par_iter().map(|s| s.event.person).collect()
        });
        people.par_sort_unstable();
        people
    }
    /// Each helper makes a personal choice; no institution or agreement assigns them.
    pub fn assist_work_autonomously(&mut self, blocked: &[u64]) -> Result<Vec<u64>, String> {
        self.assist_unprofiled_work(blocked, |_| true)
    }

    pub(super) fn assist_unprofiled_work(
        &mut self,
        blocked: &[u64],
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Result<Vec<u64>, String> {
        let candidates = self.assistance_candidates(blocked, false, CrewScope::Local, |person, _| allowed(person))?;
        self.admit_assistance(candidates)
    }

    /// An idle person can reconsider a job that opened after their earlier review.
    pub(super) fn assist_newly_started_work(
        &mut self,
        blocked: &[u64],
        intents: &[CoreChoiceIntent],
        starts: &[(u64, u64, bool)],
        profiles: &[game_personal_choice::Person],
    ) -> Result<(Vec<u64>, Vec<CoreChoiceEvent>), String> {
        use game_personal_choice::{Key, rank};
        let Some(owner) = self.shared_work.as_ref().filter(|owner| !owner.owner.discovery.is_empty()) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let mut jobs: Vec<_> = starts.par_iter().filter_map(|&(_, job, accepted)| accepted.then_some(job)).collect();
        if jobs.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        jobs.par_sort_unstable();
        let mut busy = blocked.to_vec();
        busy.par_extend(intents.par_iter().map(|intent| intent.actor));
        busy.par_sort_unstable();
        busy.dedup();
        let looking: HashSet<_> = owner.owner.discovery.par_iter().map(|profile| profile.person).collect();
        let mut candidates = self.assistance_candidates(&busy, true, CrewScope::Opened(&jobs), |person, job| {
            jobs.binary_search(&job).is_ok() && looking.contains(&person)
        })?;
        candidates.par_sort_unstable_by_key(|row| (row.person, row.job));
        let round = self.core.decision_time_key();
        let select: Vec<_> = candidates.par_chunk_by(|a, b| a.person == b.person).filter_map(|offers| {
            let index = profiles.binary_search_by_key(&offers[0].person, |row| row.id).ok()?;
            let profile = &profiles[index];
            offers.iter().filter_map(|offer| {
                let key = Key { domain: personal_choice::ASSIST, action: offer.job };
                rank(profile, key, offer.value, self.core.seed, round).map(|rank| (rank, offer))
            }).max_by_key(|row| row.0).map(|(_, offer)| offer.clone())
        }).collect();
        let attempts: Vec<_> = select.par_iter().map(|offer| (offer.person, offer.job)).collect();
        let admitted = self.admit_assistance(select)?;
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let choices = attempts.into_par_iter().map(|(actor, job)| CoreChoiceEvent {
            tick: self.core.physical.tick(),
            offset_millis,
            actor,
            key: Some(Key { domain: personal_choice::ASSIST, action: job }),
            outcome: if admitted.binary_search(&actor).is_ok() {
                CoreChoiceOutcome::Accepted
            } else {
                CoreChoiceOutcome::Denied
            },
        }).collect();
        Ok((admitted, choices))
    }

    pub(super) fn assist_selected_work(
        &mut self,
        blocked: &[u64],
        selections: &[(u64, u64)],
    ) -> Result<(Vec<u64>, Vec<u64>), String> {
        if selections.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let candidates = self.assistance_candidates(blocked, true, CrewScope::Selected(selections), |person, job| {
            selections.binary_search(&(person, job)).is_ok()
        })?;
        let mut available: Vec<_> = candidates.par_iter().map(|c| c.person).collect();
        available.par_sort_unstable();
        Ok((available, self.admit_assistance(candidates)?))
    }

    pub(super) fn assistance_candidates(
        &self,
        blocked: &[u64],
        personal: bool,
        scope: CrewScope<'_>,
        allowed: impl Fn(u64, u64) -> bool + Sync,
    ) -> Result<Vec<game_economy_work::shared::Candidate>, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.shared_work.as_ref() else {
            return Ok(Vec::new());
        };
        if owner.owner.preferences.is_empty() && (!personal || owner.owner.discovery.is_empty()) {
            return Ok(Vec::new());
        }
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before assisting".into());
        }
        let sites = self
            .sites
            .as_ref()
            .ok_or("shared work requires work sites")?;
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .map(|work| work.job.worker),
        );
        busy.par_extend(
            owner
                .sessions
                .par_iter()
                .map(|session| session.event.person),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let resting = self
            .fatigue
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.fatigue.resting());
        let unavailable = sites
            .maintenance
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.broken(&sites.facilities));
        let claims = self.claims.as_ref().map(|owner| owner.index());
        let classes = claims
            .as_ref()
            .map_or_else(Vec::new, |index| index.site_classes());
        let view = self.core.physical.view(self.core.physical.tick())?;
        let rates = &self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates;
        let occupancies: Vec<_> = owner
            .sessions
            .par_chunk_by(|first, second| first.event.job == second.event.job)
            .map(|crew| (crew[0].event.job, crew.len()))
            .collect();
        let found = if personal {
            discovery::find(self, &owner.owner.discovery, &busy, scope, &allowed)
        } else {
            Vec::new()
        };
        let mut candidates = game_economy_work::shared::Context {
            owner: &owner.owner,
            people: &self.core.people,
            work: self.core.physical.work(),
            rates,
            busy: &busy,
            resting: &resting,
            manual: None,
            sites: &sites.facilities,
            unavailable_sites: &unavailable,
            site_classes: &classes,
            claims: claims.as_ref(),
            skills: self.skills.as_ref().map(|owner| &owner.owner),
            injuries: None,
            family: self.family.as_ref().filter(|_| !personal && self.work_capabilities.is_none()),
            tools: &self.tool_requirements,
            tool_wear: self.tool_wear.as_ref(),
            physical: &self.core.physical,
            view: &view,
            opinions: self.opinions.as_ref(),
            max_hunger: if personal {
                u32::MAX
            } else {
                self.ordinary_work_hunger_limit()
            },
            seed: self.core.seed,
            tick: self.core.physical.tick(),
        }
        .interval_candidates(&occupancies, &found, self.core.decision_time_key(), allowed);
        if self.walking().is_some() || self.confinement().is_some() {
            candidates = candidates
                .into_par_iter()
                .filter(|row| self.same_local_endpoint(row.person, row.lead))
                .collect();
        }
        if self.work_capabilities.is_some() && !candidates.is_empty() {
            let attempts: Vec<_> = candidates
                .par_iter()
                .map(|row| (row.person, row.recipe))
                .collect();
            let permitted = self.work_capability_checks(&attempts);
            candidates = candidates
                .into_par_iter()
                .zip(permitted)
                .filter_map(|(row, physically_capable)| physically_capable.then_some(row))
                .collect();
        }
        Ok(candidates)
    }

    fn admit_assistance(
        &mut self,
        candidates: Vec<game_economy_work::shared::Candidate>,
    ) -> Result<Vec<u64>, String> {
        use game_economy_work::shared;
        let events = shared::admit_interval(candidates, self.core.physical.tick());
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let owner = self.shared_work.as_ref().expect("assistance owner");
        let rates = &self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates;
        events
            .par_chunk_by(|a, b| a.job == b.job)
            .try_for_each(|group| -> Result<(), String> {
                let rate = rates
                    .binary_search_by_key(&group[0].job, |row| row.0)
                    .map_err(|_| "missing shared job rate")?;
                let sum = u128::from(rates[rate].1)
                    + group
                        .par_iter()
                        .map(|event| u128::from(event.progress))
                        .sum::<u128>();
                u64::try_from(sum).map_err(|_| "shared work rate overflow")?;
                Ok(())
            })?;
        let profiles = self
            .schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_deref());
        let now = self.core.simulated_millis();
        let sessions: Vec<_> = events
            .par_iter()
            .map(|event| {
                let base_rate = owner
                    .sessions
                    .binary_search_by_key(&event.job, |session| session.event.job)
                    .ok()
                    .map_or_else(
                        || {
                            let rate = rates
                                .binary_search_by_key(&event.job, |row| row.0)
                                .expect("selected active job");
                            rates[rate].1
                        },
                        |index| owner.sessions[index].base_rate,
                    );
                CoreAssistSession {
                    event: event.clone(),
                    elapsed_millis: 0,
                    base_rate,
                    began_at_millis: profiles
                        .is_some_and(|people| {
                            people
                                .binary_search_by_key(&event.person, |row| row.id)
                                .ok()
                                .is_some_and(|i| reviews_assistance(&people[i]))
                        })
                        .then_some(now),
                }
            })
            .collect();
        let mut effective = rates.clone();
        shared::apply_rates(&events, &mut effective);
        self.core.physical.replace_interval_rates(&effective)?;
        let current = &mut self
            .shared_work
            .as_mut()
            .expect("checked shared work")
            .sessions;
        current.par_extend(sessions);
        current.par_sort_unstable_by_key(|session| (session.event.job, session.event.person));
        self.work_checked_revision = None;
        let mut admitted: Vec<_> = events.into_par_iter().map(|row| row.person).collect();
        admitted.par_sort_unstable();
        Ok(admitted)
    }
}

impl CoreSharedWork {
    fn finish(
        &mut self,
        selected: impl Fn(&CoreAssistSession) -> bool + Sync,
        completed: &[u64],
        interrupted: bool,
        tick: u64,
        period: u64,
    ) {
        let mut records: Vec<_> = self
            .sessions
            .par_iter()
            .filter(|session| selected(session))
            .filter_map(|session| {
                let finished = completed.binary_search(&session.event.job).is_ok();
                session.record(tick, period, finished, interrupted && !finished)
            })
            .collect();
        records.par_sort_unstable_by_key(|record| (record.event.job, record.event.person));
        self.owner
            .events
            .par_extend(records.par_iter().map(|record| record.event.clone()));
        self.records.par_extend(records);
        self.sessions = self
            .sessions
            .par_iter()
            .filter(|session| !selected(session))
            .cloned()
            .collect();
    }
}
impl CoreHost {
    /// Prepare fatal helper withdrawals without publishing rates or records.
    pub(super) fn stage_fatal_assistance(
        &self,
        deaths: &[u64],
        durations: &[u64],
        consumed: u64,
    ) -> Result<FatalAssistanceStage, String> {
        let Some(owner) = &self.shared_work else {
            return Ok((Vec::new(), None));
        };
        if deaths.is_empty()
            || owner.sessions.par_iter().all(|session| {
                deaths.binary_search(&session.event.person).is_err()
                    && deaths.binary_search(&session.event.lead).is_err()
            })
        {
            return Ok((Vec::new(), None));
        }
        if durations.len() != owner.sessions.len() {
            return Err("invalid shared work durations".into());
        }
        let interval = self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?;
        let period = self.core.physical.work_rate_period_millis();
        let selected: Vec<_> = owner
            .sessions
            .par_iter()
            .enumerate()
            .map(|(index, session)| -> Result<_, String> {
                if deaths.binary_search(&session.event.person).is_err()
                    && deaths.binary_search(&session.event.lead).is_err()
                {
                    return Ok(None);
                }
                let job = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&session.event.job, |work| work.job.id)
                    .map_err(|_| "missing shared job")?;
                let rate = interval
                    .rates
                    .binary_search_by_key(&session.event.job, |rate| rate.0)
                    .ok();
                let complete = if let Some(rate) = rate {
                    self.core.physical.work()[job]
                        .completion_after(interval.rates[rate].1, period)
                        .map_err(str::to_owned)?
                        .is_some_and(|deadline| deadline <= u128::from(consumed))
                } else {
                    self.core.physical.work()[job].job.remaining == 0
                };
                Ok((!complete).then_some((index, rate.is_some())))
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_par_iter()
            .flatten()
            .collect();
        if selected.is_empty() {
            return Ok((Vec::new(), None));
        }
        let mut next = owner.clone();
        next.sessions
            .par_iter_mut()
            .zip(durations.par_iter())
            .try_for_each(|(session, duration)| -> Result<(), String> {
                session.elapsed_millis = session
                    .elapsed_millis
                    .checked_add(*duration)
                    .ok_or("shared work duration overflow")?;
                Ok(())
            })?;
        let active: Vec<_> = selected
            .par_iter()
            .filter_map(|&(index, active)| {
                active.then_some((
                    next.sessions[index].event.job,
                    next.sessions[index].event.progress,
                ))
            })
            .collect();
        let reductions: Vec<_> = active
            .par_chunk_by(|a, b| a.0 == b.0)
            .map(|group| {
                let sum: u128 = group.par_iter().map(|row| u128::from(row.1)).sum();
                u64::try_from(sum)
                    .map(|sum| (group[0].0, sum))
                    .map_err(|_| "shared work rate overflow".to_owned())
            })
            .collect::<Result<_, _>>()?;
        let records: Vec<_> = selected
            .par_iter()
            .filter_map(|&(index, _)| {
                next.sessions[index].record(self.core.physical.tick(), period, false, true)
            })
            .collect();
        next.owner
            .events
            .par_extend(records.par_iter().map(|record| record.event.clone()));
        next.records.par_extend(records);
        let selected_ids: Vec<_> = selected.par_iter().map(|&(index, _)| index).collect();
        next.sessions = next
            .sessions
            .into_par_iter()
            .enumerate()
            .filter_map(|(index, session)| {
                selected_ids
                    .binary_search(&index)
                    .is_err()
                    .then_some(session)
            })
            .collect();
        Ok((reductions, Some(next)))
    }

    /// End only the named helpers' current contributions, preserving other helpers.
    /// The sorted list represents personal decisions, not a lead's instruction.
    pub fn withdraw_shared_helpers(&mut self, people: &[u64]) -> Result<(), String> {
        let changes: Vec<_> = people
            .par_iter()
            .map(|&helper| EffortChange { helper, rate: 0, interrupted: true })
            .collect();
        self.change_helper_effort(&changes)
    }

    /// Commit changed contribution rates and close the old effort segments together.
    fn change_helper_effort(&mut self, changes: &[EffortChange]) -> Result<(), String> {
        if changes.par_windows(2).any(|pair| pair[0].helper >= pair[1].helper) {
            return Err("invalid withdrawing people".into());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let owner = self.shared_work.as_ref().ok_or("shared work is disabled")?;
        let change_for = |person| {
            changes.binary_search_by_key(&person, |row| row.helper)
                .ok().map(|i| changes[i])
        };
        let selected: Vec<_> = owner
            .sessions
            .par_iter()
            .filter_map(|session| change_for(session.event.person).map(|change| (session, change)))
            .collect();
        if selected.len() != changes.len() {
            return Err("person is not assisting".into());
        }
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before withdrawing".into());
        }
        let adjustments: Vec<(u64, i128)> = selected
            .par_chunk_by(|a, b| a.0.event.job == b.0.event.job)
            .map(|group| {
                let difference = group
                    .par_iter()
                    .map(|(session, change)| i128::from(change.rate) - i128::from(session.event.progress))
                    .sum();
                (group[0].0.event.job, difference)
            })
            .collect();
        let mut rates = self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates
            .clone();
        let replacements: Vec<_> = adjustments
            .par_iter()
            .map(|&(job, difference)| {
                let index = rates
                    .binary_search_by_key(&job, |row| row.0)
                    .map_err(|_| "missing shared rate")?;
                u64::try_from(i128::from(rates[index].1) + difference)
                    .ok()
                    .filter(|rate| *rate > 0)
                    .map(|rate| (job, rate))
                    .ok_or("invalid shared rate")
            })
            .collect::<Result<_, _>>()?;
        rates.par_iter_mut().for_each(|row| {
            if let Ok(index) = replacements.binary_search_by_key(&row.0, |entry| entry.0) {
                row.1 = replacements[index].1;
            }
        });
        let tick = self.core.physical.tick();
        let period = self.core.physical.work_rate_period_millis();
        let records: Vec<_> = selected.par_iter().filter_map(|(session, change)| {
            session.record(tick, period, false, change.interrupted)
        }).collect();
        self.core.physical.replace_interval_rates(&rates)?;
        let owner = self.shared_work.as_mut().expect("shared work checked");
        owner.owner.events.par_extend(records.par_iter().map(|row| row.event.clone()));
        owner.records.par_extend(records);
        owner.sessions = std::mem::take(&mut owner.sessions)
            .into_par_iter()
            .filter_map(|mut session| {
                if let Some(change) = change_for(session.event.person) {
                    if change.rate == 0 {
                        return None;
                    }
                    session.elapsed_millis = 0;
                    session.event.offered = change.rate;
                    session.event.progress = change.rate;
                }
                Some(session)
            })
            .collect();
        self.work_checked_revision = None;
        Ok(())
    }

    pub(super) fn assist_durations(&self, consumed: u64) -> Result<Vec<u64>, String> {
        let Some(owner) = &self.shared_work else {
            return Ok(Vec::new());
        };
        let interval = self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?;
        owner
            .sessions
            .par_iter()
            .map(|session| {
                let job = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&session.event.job, |work| work.job.id)
                    .map_err(|_| "missing shared job")?;
                let rate = interval
                    .rates
                    .binary_search_by_key(&session.event.job, |rate| rate.0)
                    .map_err(|_| "missing shared rate")?;
                let after = self.core.physical.work()[job]
                    .completion_after(
                        interval.rates[rate].1,
                        self.core.physical.work_rate_period_millis(),
                    )
                    .map_err(str::to_owned)?;
                let duration =
                    after.map_or(consumed, |after| after.min(u128::from(consumed)) as u64);
                session
                    .elapsed_millis
                    .checked_add(duration)
                    .ok_or("shared work duration overflow")?;
                Ok(duration)
            })
            .collect()
    }
    pub(super) fn record_assist_durations(&mut self, durations: &[u64]) {
        if let Some(owner) = &mut self.shared_work {
            owner
                .sessions
                .par_iter_mut()
                .zip(durations.par_iter())
                .for_each(|(session, duration)| session.elapsed_millis += duration);
        }
    }

    /// Review only current commitments. Legacy one-round offers expire here.
    pub(super) fn review_shared_helpers(
        &mut self,
        people: Option<&[game_personal_choice::Person]>,
        blocked: &[u64],
    ) -> Result<Vec<CoreChoiceEvent>, String> {
        use game_personal_choice::{Key, score};
        let Some(owner) = &self.shared_work else {
            return Ok(Vec::new());
        };
        let Some(people) = people.filter(|_| {
            owner
                .sessions
                .par_iter()
                .any(|row| row.began_at_millis.is_some())
        }) else {
            self.release_shared_helpers()?;
            return Ok(Vec::new());
        };
        let opinions = self.opinions.as_ref().map(game_opinions::Opinions::index);
        let tick = self.core.physical.tick();
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let mut choices: Vec<_> = owner
            .sessions
            .par_iter()
            .filter_map(|session| {
                session.began_at_millis?;
                let event = &session.event;
                let person = self.core.person(event.person)?;
                if person.controlled
                    || person.health == 0
                    || blocked.binary_search(&person.id).is_ok()
                {
                    return None;
                }
                let index = people.binary_search_by_key(&event.person, |row| row.id).ok()?;
                let profile = &people[index];
                let leave = Key { domain: LEAVE_CREW, action: event.job };
                let leave_value = score(profile, leave, i64::from(person.hunger))?;
                let (_, affinity, fear, obligation) = opinions
                    .as_ref()
                    .map_or((0, 0, 0, 0), |index| index.subjective(event.person, event.lead));
                let felt = |value: u64| value.min(i64::MAX as u64) as i64;
                let stay_value = [
                    (KEEP_HELPING, i64::from(affinity)),
                    (KEEP_HELPING_FROM_FEAR, felt(fear)),
                    (KEEP_HELPING_FROM_OBLIGATION, felt(obligation)),
                ]
                .into_iter()
                .filter_map(|(domain, value)| {
                    score(profile, Key { domain, action: event.job }, value)
                })
                .max()
                .unwrap_or(i128::MIN);
                let idle_value = i128::from(profile.idle);
                (leave_value > stay_value
                    && (leave_value > idle_value || (leave_value == idle_value && profile.act_on_tie)))
                    .then_some(CoreChoiceEvent {
                        tick,
                        offset_millis,
                        actor: event.person,
                        key: Some(leave),
                        outcome: CoreChoiceOutcome::Stopped,
                    })
            })
            .collect();
        choices.par_sort_unstable_by_key(|event| event.actor);
        let skills = self.skills.as_ref().map(|owner| owner.owner.index());
        let mut changes: Vec<_> = owner
            .sessions
            .par_iter()
            .filter_map(|session| {
                let helper = session.event.person;
                let leaves = choices.binary_search_by_key(&helper, |event| event.actor).is_ok();
                let rate = if leaves || session.began_at_millis.is_none() {
                    0
                } else {
                    skills.as_ref().map_or(1, |skills| skills.rate(helper, session.event.recipe))
                };
                (rate != session.event.offered).then_some(EffortChange {
                    helper, rate, interrupted: leaves,
                })
            })
            .collect();
        changes.par_sort_unstable_by_key(|row| row.helper);
        self.change_helper_effort(&changes)?;
        Ok(choices)
    }

    /// End assignments at a decision while preserving the leads' original rates.
    pub fn release_shared_helpers(&mut self) -> Result<(), String> {
        let Some(owner) = self
            .shared_work
            .as_ref()
            .filter(|owner| !owner.sessions.is_empty())
        else {
            return Ok(());
        };
        let mut rates = self
            .core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates
            .clone();
        rates.par_iter_mut().for_each(|row| {
            if let Ok(i) = owner
                .sessions
                .binary_search_by_key(&row.0, |session| session.event.job)
            {
                row.1 = owner.sessions[i].base_rate;
            }
        });
        let mut completed: Vec<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|work| {
                work.phase == game_lot_runtime::Phase::Working && work.job.remaining == 0
            })
            .map(|work| work.job.id)
            .collect();
        completed.par_sort_unstable();
        self.core.physical.replace_interval_rates(&rates)?;
        self.shared_work.as_mut().expect("checked shared work").finish(
            |_| true,
            &completed,
            false,
            self.core.physical.tick(),
            self.core.physical.work_rate_period_millis(),
        );
        self.work_checked_revision = None;
        Ok(())
    }
    pub(super) fn finished_shared_jobs(&mut self, jobs: &[u64], finished: &[u64]) {
        if let Some(owner) = &mut self.shared_work {
            owner.finish(
                |session| jobs.binary_search(&session.event.job).is_ok(),
                finished,
                true,
                self.core.physical.tick(),
                self.core.physical.work_rate_period_millis(),
            );
        }
    }
    pub(super) fn stage_shared_boundary(
        &self,
        finished: &[u64],
        interrupted: &[u64],
        carry: Option<(&[Person], &[u64])>,
    ) -> Option<SharedBoundaryStage> {
        let owner = self.shared_work.as_ref()?;
        if owner.sessions.is_empty() && owner.owner.events.is_empty() && owner.records.is_empty() {
            return None;
        }
        let tick = self.core.physical.tick();
        let keep = |session: &CoreAssistSession| {
            let event = &session.event;
            session.began_at_millis.is_some()
                && finished.binary_search(&event.job).is_err()
                && interrupted.binary_search(&event.job).is_err()
                && carry.is_some_and(|(people, blocked)| {
                    let work = self.core.physical.work();
                    let Ok(job) = work.binary_search_by_key(&event.job, |row| row.job.id) else {
                        return false;
                    };
                    let region = Some(work[job].job.region);
                    let available = |id| {
                        blocked.binary_search(&id).is_err()
                            && people
                                .binary_search_by_key(&id, |row| row.id)
                                .ok()
                                .is_some_and(|i| people[i].health > 0 && people[i].region == region)
                    };
                    available(event.person) && available(event.lead)
                })
        };
        let ended: Vec<_> = owner.sessions.par_iter().enumerate()
            .filter_map(|(i, session)| (!keep(session)).then_some(i))
            .collect();
        let period = self.core.physical.work_rate_period_millis();
        let records = ended.par_iter().filter_map(|&i| {
            let session = &owner.sessions[i];
            let job = &session.event.job;
            session.record(tick, period, finished.binary_search(job).is_ok(), interrupted.binary_search(job).is_ok())
        }).collect();
        Some(SharedBoundaryStage { tick, ended, records })
    }

    pub(super) fn publish_shared_boundary(&mut self, stage: SharedBoundaryStage, interrupted: &[u64]) {
        let owner = self.shared_work.as_mut().expect("staged shared work");
        let mark_interrupted = |event: &mut game_economy_work::shared::Event| {
            event.interrupted |= interrupted.binary_search(&event.job).is_ok();
        };
        owner.owner.events = std::mem::take(&mut owner.owner.events).into_par_iter()
            .filter(|event| event.tick == stage.tick)
            .map(|mut event| {
                mark_interrupted(&mut event);
                event
            })
            .collect();
        owner.records = std::mem::take(&mut owner.records).into_par_iter()
            .filter(|row| row.event.tick == stage.tick)
            .map(|mut row| {
                mark_interrupted(&mut row.event);
                row
            })
            .collect();
        owner.owner.events.par_extend(stage.records.par_iter().map(|row| row.event.clone()));
        owner.records.par_extend(stage.records);
        if !stage.ended.is_empty() {
            owner.sessions = std::mem::take(&mut owner.sessions).into_par_iter().enumerate()
                .filter_map(|(i, session)| stage.ended.binary_search(&i).is_err().then_some(session))
                .collect();
        }
    }

    pub(super) fn apply_carried_helper_rates(&self, rates: &mut [(u64, u64)]) {
        let Some(owner) = self.shared_work.as_ref().filter(|row| !row.sessions.is_empty()) else {
            return;
        };
        let contributions: Vec<_> = owner
            .sessions
            .par_chunk_by(|a, b| a.event.job == b.event.job)
            .map(|group| {
                let total = group.par_iter().map(|row| row.event.progress).sum::<u64>();
                (group[0].event.job, total)
            })
            .collect();
        rates.par_iter_mut().for_each(|row| {
            if let Ok(i) = contributions.binary_search_by_key(&row.0, |entry| entry.0) {
                row.1 += contributions[i].1;
            }
        });
    }
    pub(super) fn base_shared_rates(&self, rates: &mut [(u64, u64)]) {
        if let Some(owner) = &self.shared_work {
            rates.par_iter_mut().for_each(|row| {
                if let Ok(i) = owner
                    .sessions
                    .binary_search_by_key(&row.0, |session| session.event.job)
                {
                    row.1 = owner.sessions[i].base_rate;
                }
            });
        }
    }
}

impl CoreHost {
    /// A lead may leave unfinished reserved work available for someone else.
    pub fn suspend_shared_work(&mut self, requests: &[(u64, u64)]) -> Result<(), String> {
        let succession = self
            .shared_work
            .as_ref()
            .and_then(|owner| owner.owner.succession.as_ref())
            .ok_or("work succession is disabled")?;
        if requests.is_empty() {
            return Ok(());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before suspending work".into());
        }
        let closes_at = succession.retention_deadline(self.core.simulated_millis())?;
        let until = if closes_at.is_some() { u64::MAX } else {
            tick.checked_add(succession.retention).and_then(|tick| tick.checked_add(1)).ok_or("work retention overflow")?
        };
        let facilities = &self
            .sites
            .as_ref()
            .ok_or("shared work requires work sites")?
            .facilities;
        if requests.par_iter().any(|(job, _)| {
            facilities
                .bindings
                .binary_search_by_key(job, |binding| binding.job)
                .is_err()
        }) {
            return Err("work suspension requires a reserved site".into());
        }
        let transitions: Vec<_> = requests
            .par_iter()
            .map(|&(job, worker)| game_lot_runtime::Suspension { job, worker, until })
            .collect();
        let outcomes: Vec<_> = requests.par_iter().map(|&(job, _)| (job, false)).collect();
        let resolved = self.stage_request_resolution(&outcomes, tick, &self.core.people, false);
        let mut ended: Vec<_> = requests.par_iter().map(|row| row.0).collect();
        ended.par_sort_unstable();
        self.core.physical.suspend_interval_work(&transitions)?;
        if let Some(closes_at) = closes_at {
            self.open_succession_vacancies(&ended, closes_at);
        }
        self.finished_shared_jobs(&ended, &[]);
        self.paused_work_rates
            .retain(|row| ended.binary_search(&row.0).is_err());
        self.voluntarily_paused_work
            .retain(|job| ended.binary_search(job).is_err());
        self.record_early_work_outcomes(&[], &ended);
        self.publish_request_resolution(resolved);
        self.prune_successions();
        self.work_checked_revision = None;
        Ok(())
    }
    /// Select successors by their own preferences and actual access to the reserved job.
    pub fn take_over_work_autonomously(
        &mut self,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Vec<game_lot_runtime::Adoption>, String> {
        if rate == 0 || blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid work succession batch".into());
        }
        let Some(owner) = self
            .shared_work
            .as_ref()
            .and_then(|owner| owner.owner.succession.as_ref())
        else {
            return Ok(Vec::new());
        };
        if owner.preferences.is_empty()
            || !self
                .core
                .physical
                .work()
                .par_iter()
                .any(|work| matches!(work.phase, game_lot_runtime::Phase::Suspended { .. }))
        {
            return Ok(Vec::new());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
            || self.next_succession_expiry() == Some(0)
        {
            return Err("publish pending interval events before succession".into());
        }
        let sites = self
            .sites
            .as_ref()
            .ok_or("shared work requires work sites")?;
        let mut busy = self
            .blocked_with_rest(blocked)
            .unwrap_or_else(|| blocked.to_vec());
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
        let resting = self
            .fatigue
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.fatigue.resting());
        let unavailable = sites
            .maintenance
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.broken(&sites.facilities));
        let claims = self.claims.as_ref().map(|owner| owner.index());
        let classes = claims
            .as_ref()
            .map_or_else(Vec::new, |index| index.site_classes());
        let view = self.core.physical.view(tick)?;
        let capable = self.work_capabilities.as_ref().map(|_| {
            let work = self.core.physical.work();
            let attempts: Vec<_> = owner
                .preferences
                .par_iter()
                .filter_map(|row| {
                    let index = work
                        .binary_search_by_key(&row.job, |work| work.job.id)
                        .ok()?;
                    let job = &work[index];
                    matches!(job.phase, game_lot_runtime::Phase::Suspended { .. })
                        .then_some((row.person, job.job.recipe))
                })
                .collect();
            let permitted = self.work_capability_checks(&attempts);
            attempts
                .into_par_iter()
                .zip(permitted)
                .filter_map(|((person, _), allowed)| allowed.then_some(person))
                .collect::<HashSet<_>>()
        });
        let adoptions = game_economy_work::succession::Context {
            owner,
            people: &self.core.people,
            work: self.core.physical.work(),
            busy: &busy,
            resting: &resting,
            manual: None,
            sites: &sites.facilities,
            unavailable_sites: &unavailable,
            site_classes: &classes,
            claims: claims.as_ref(),
            injuries: None,
            family: self
                .family
                .as_ref()
                .filter(|_| self.work_capabilities.is_none()),
            tools: &self.tool_requirements,
            tool_wear: self.tool_wear.as_ref(),
            physical: &self.core.physical,
            view: &view,
            opinions: self.opinions.as_ref(),
            max_hunger: self.ordinary_work_hunger_limit(),
            seed: self.core.seed,
            tick,
        }
        .prepare_at(self.core.decision_time_key(), |person, _| {
            capable
                .as_ref()
                .is_none_or(|people| people.contains(&person))
        });
        if adoptions.is_empty() {
            return Ok(adoptions);
        }
        let requests: Vec<_> = adoptions
            .par_iter()
            .map(|adoption| -> Result<_, String> {
                let job = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&adoption.job, |work| work.job.id)
                    .map_err(|_| "missing suspended job")?;
                let recipe = self.core.physical.work()[job].job.recipe;
                let multiplier = self
                    .skill_rates
                    .as_ref()
                    .map_or(1, |index| index.rate(adoption.worker, recipe));
                Ok((
                    *adoption,
                    rate.checked_mul(multiplier)
                        .ok_or("skill work rate overflow")?,
                ))
            })
            .collect::<Result<_, _>>()?;
        self.core.physical.adopt_interval_work(&requests)?;
        let succession = self
            .shared_work
            .as_mut()
            .expect("checked shared work")
            .owner
            .succession
            .as_mut()
            .expect("checked succession");
        succession
            .engagements
            .par_extend(adoptions.par_iter().map(|row| {
                game_economy_work::succession::Engagement {
                    job: row.job,
                    person: row.worker,
                    former_worker: row.previous_worker,
                }
            }));
        succession
            .engagements
            .par_sort_unstable_by_key(|row| row.job);
        succession.retain_vacancies(self.core.physical.work());
        self.work_checked_revision = None;
        Ok(adoptions)
    }
    pub(super) fn prune_successions(&mut self) {
        if let Some(succession) = self
            .shared_work
            .as_mut()
            .and_then(|owner| owner.owner.succession.as_mut())
        {
            let work = self.core.physical.work();
            succession.engagements = succession
                .engagements
                .par_iter()
                .filter(|row| {
                    work.binary_search_by_key(&row.job, |work| work.job.id)
                        .ok()
                        .is_some_and(|i| {
                            work[i].phase == game_lot_runtime::Phase::Working
                                && work[i].job.worker == row.person
                        })
                })
                .cloned()
                .collect();
        }
    }
}

impl CoreHost {
    pub(super) fn succession_death_suspensions(
        &self,
        deceased: &[u64],
        tick: u64,
    ) -> Result<(Vec<u64>, u64), String> {
        if deceased.is_empty() {
            return Ok((Vec::new(), 0));
        }
        let Some((owner, sites)) = self
            .shared_work
            .as_ref()
            .and_then(|owner| owner.owner.succession.as_ref())
            .zip(self.sites.as_ref())
        else {
            return Ok((Vec::new(), 0));
        };
        let broken = sites
            .maintenance
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.broken(&sites.facilities));
        let eligible: Vec<_> = sites
            .facilities
            .bindings
            .par_iter()
            .filter(|binding| {
                broken.binary_search(&binding.site).is_err()
                    && self
                        .core
                        .physical
                        .work()
                        .binary_search_by_key(&binding.job, |work| work.job.id)
                        .ok()
                        .is_some_and(|i| {
                            let work = &self.core.physical.work()[i];
                            work.phase == game_lot_runtime::Phase::Working
                                && work.job.remaining > 0
                                && deceased.binary_search(&work.job.worker).is_ok()
                        })
            })
            .map(|binding| binding.job)
            .collect();
        if eligible.is_empty() {
            return Ok((eligible, 0));
        }
        let until = if owner.retention_millis.is_some() { u64::MAX } else {
            tick.checked_add(owner.retention).and_then(|tick| tick.checked_add(1)).ok_or("work retention overflow")?
        };
        Ok((eligible, until))
    }
}

impl CoreHost {
    pub(super) fn next_succession_expiry(&self) -> Option<u64> {
        let expiry = self
            .shared_work
            .as_ref()?
            .owner
            .succession
            .as_ref()?
            .vacancies
            .first()?
            .closes_at_millis;
        u64::try_from(expiry.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(super) fn prune_elapsed_vacancies(&mut self) {
        if let Some(succession) = self
            .shared_work
            .as_mut()
            .and_then(|work| work.owner.succession.as_mut())
        {
            succession.retain_vacancies(self.core.physical.work());
        }
    }

    pub(super) fn open_succession_vacancies(&mut self, jobs: &[u64], closes_at_millis: u128) {
        if let Some(succession) = self
            .shared_work
            .as_mut()
            .and_then(|work| work.owner.succession.as_mut())
        {
            succession.vacancies.par_extend(jobs.par_iter().map(|&job| {
                game_economy_work::succession::Vacancy {
                    closes_at_millis,
                    job,
                }
            }));
            succession.vacancies.par_sort_unstable();
        }
    }

    pub(super) fn expire_succession_vacancies(&mut self) -> Result<Vec<u64>, String> {
        let Some(succession) = self
            .shared_work
            .as_ref()
            .and_then(|work| work.owner.succession.as_ref())
        else {
            return Ok(Vec::new());
        };
        let now = self.core.simulated_millis();
        let due = succession
            .vacancies
            .partition_point(|row| row.closes_at_millis <= now);
        if due == 0 {
            return Ok(Vec::new());
        }
        let mut jobs: Vec<_> = succession.vacancies[..due]
            .par_iter()
            .map(|row| row.job)
            .collect();
        jobs.par_sort_unstable();
        let sites = self.stage_sites(&[], &jobs, false);
        self.core.physical.expire_interval_vacancies(&jobs)?;
        if let Some(sites) = sites {
            self.sites = Some(sites);
        }
        let succession = self
            .shared_work
            .as_mut()
            .and_then(|work| work.owner.succession.as_mut())
            .expect("checked succession");
        succession.vacancies.drain(..due);
        self.work_checked_revision = None;
        Ok(jobs)
    }
}
