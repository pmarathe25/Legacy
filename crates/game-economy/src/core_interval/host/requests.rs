//! Personal responses to addressed work requests in the limited core.
use super::*;
use game_autowork::requests::{Event, Outcome, Requests};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreRequestResults {
    /// People who considered an addressed request, including refusals.
    pub actors: Vec<u64>,
    pub events: Vec<Event>,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreDeliveryResults {
    /// People who chose to attempt a delivery, even if custody rejected it.
    pub actors: Vec<u64>,
    pub outcomes: Vec<game_lots::TransactionOutcome>,
    pub transfers: Vec<CorePromiseTransfer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CorePromiseTransfer {
    pub contract: u64,
    pub debtor: u64,
    pub creditor: u64,
    pub region: u64,
    pub good: u32,
    pub quantity: u64,
}

fn together(people: &[Person], requester: u64, worker: u64, region: u64) -> bool {
    [requester, worker].into_iter().all(|id| {
        people
            .binary_search_by_key(&id, |person| person.id)
            .ok()
            .is_some_and(|index| {
                let person = &people[index];
                person.health > 0 && person.region == Some(region)
            })
    })
}

impl CoreHost {
    pub(super) fn next_work_request_expiry(&self) -> Option<u64> {
        let clock = self.autowork.as_ref()?.requests.as_ref()?.elapsed?;
        let when = clock.next_expiry_millis?;
        u64::try_from(when.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(super) fn expire_due_work_requests(&mut self) -> Vec<Event> {
        self.autowork.as_mut().and_then(|owner| owner.requests.as_mut())
            .map_or_else(Vec::new, |requests| {
                requests.expire_elapsed(self.core.physical.tick(), self.core.simulated_millis())
            })
    }

    /// A controlled person can describe a future transfer without reserving goods.
    pub fn promise_controlled(
        &mut self,
        person: u64,
        recipient: u64,
        good: u32,
        quantity: u64,
        due_in_millis: u64,
    ) -> Result<u64, String> {
        let actor = self.controlled_person(person)?;
        let local = actor
            .region
            .is_some_and(|region| together(&self.core.people, person, recipient, region));
        if !local || !self.same_local_endpoint(person, recipient) {
            return Err("the recipient is outside conversational reach".into());
        }
        let owner = self
            .agreements
            .as_ref()
            .filter(|owner| owner.time_unit_millis.is_some())
            .ok_or("elapsed promises are disabled")?;
        let now = owner
            .instant(self.core.simulated_millis(), self.core.physical.tick())
            .map_err(str::to_owned)?
            .now;
        let due = now
            .checked_add(due_in_millis)
            .ok_or("promise deadline overflow")?;
        let proposal = game_agreements::Proposal {
            debtor: person,
            creditor: recipient,
            good,
            quantity,
            due,
        };
        let ids = self.propose_agreements(&[proposal])?;
        Ok(ids[0])
    }

    pub fn respond_to_controlled_promise(
        &mut self,
        person: u64,
        contract: u64,
        reply: CorePromiseReply,
    ) -> Result<(), String> {
        let actor = self.controlled_person(person)?;
        if actor.health == 0 {
            return Err("the controlled person is incapacitated".into());
        }
        let known = self
            .agreements
            .as_ref()
            .and_then(|owner| {
                owner.contracts.par_iter().find_any(|row| {
                    row.id == contract
                        && match reply {
                            CorePromiseReply::Accept | CorePromiseReply::Decline => {
                                row.creditor == person
                            }
                            CorePromiseReply::Withdraw => row.debtor == person,
                        }
                })
            })
            .ok_or("no promise available for this choice")?;
        if reply != CorePromiseReply::Withdraw
            && (!actor
                .region
                .is_some_and(|region| together(&self.core.people, known.debtor, person, region))
                || !self.same_local_endpoint(known.debtor, person))
        {
            return Err("the proposer is outside conversational reach".into());
        }
        self.decide_agreements(&[game_agreements::Decision {
            contract,
            actor: person,
            accept: reply == CorePromiseReply::Accept,
        }])
    }

    pub fn deliver_controlled_promise(
        &mut self,
        person: u64,
        contract: u64,
        quantity: u64,
    ) -> Result<bool, String> {
        self.controlled_person(person)?;
        let delivery = game_agreements::Delivery {
            contract,
            actor: person,
            quantity,
        };
        let outcomes = self.deliver_agreements(&[delivery])?;
        Ok(outcomes.first().is_some_and(|row| row.accepted))
    }

    /// Each debtor evaluates their own policy and directed feelings. Neither
    /// the promise nor another person's wishes force physical delivery.
    pub fn deliver_agreements_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreDeliveryResults, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let Some(owner) = self.agreements.as_ref().filter(|owner| {
            self.agreement_deadlines.as_ref().map_or_else(
                || !owner.contracts.is_empty(),
                game_agreements::runtime::Runtime::has_open_contracts,
            )
                && (!owner.related_deliveries.is_empty()
                    || owner.policies.par_iter().any(|policy| {
                        policy.honor
                            || policy.fear_honor_threshold.is_some()
                            || policy.obligation_honor_threshold.is_some()
                    }))
        }) else {
            return Ok(CoreDeliveryResults::default());
        };
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before delivering".into());
        }
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.core
                .people
                .par_iter()
                .filter(|person| person.controlled || person.health == 0)
                .map(|person| person.id),
        );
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
        let people: Vec<_> = self
            .core
            .people
            .par_iter()
            .map(|person| (person.id, person.region, person.health, person.hunger))
            .collect();
        let at_reachable_endpoint = |debtor, creditor| self.can_pass_possession(debtor, creditor);
        let now = owner
            .instant(self.core.simulated_millis(), tick)
            .map_err(str::to_owned)?
            .now;
        let plan = game_lot_projection::agreement::Context {
            agreements: owner,
            opinions: self.opinions.as_ref(),
            people: &people,
            locations: None,
            endpoint_together: Some(&at_reachable_endpoint),
            busy: &busy,
            blocked_receivers: &[],
            tick: now,
        }
        .plan_with_runtime(1, self.agreement_deadlines.as_ref())?;
        let mut result = self.settle_agreement_deliveries(&plan.selected_deliveries())?;
        result.actors = plan.actors();
        Ok(result)
    }
    /// Record personally chosen offers without reserving the promised goods.
    pub fn propose_agreements(
        &mut self,
        proposals: &[game_agreements::Proposal],
    ) -> Result<Vec<u64>, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before offering".into());
        }
        let owner = self.agreements.as_ref().ok_or("no agreement owner")?;
        let people: HashSet<_> = self
            .core
            .people
            .par_iter()
            .map(|person| person.id)
            .collect();
        let goods: HashSet<_> = self
            .core
            .physical
            .goods()
            .par_iter()
            .map(|good| good.id)
            .collect();
        let (next, ids) = owner
            .propose_at(
                proposals,
                &people,
                &goods,
                owner
                    .instant(self.core.simulated_millis(), tick)
                    .map_err(str::to_owned)?,
            )
            .map_err(str::to_owned)?;
        let mut opinions = self
            .opinions
            .as_ref()
            .filter(|owner| owner.tracks_promise_obligation())
            .cloned();
        game_economy_promises::learn_promises(opinions.as_mut(), proposals);
        self.publish_agreements(next);
        if let Some(opinions) = opinions {
            self.opinions = Some(opinions);
        }
        Ok(ids)
    }

    /// Apply each person's own acceptance, refusal, or withdrawal decision.
    pub fn decide_agreements(
        &mut self,
        decisions: &[game_agreements::Decision],
    ) -> Result<(), String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before deciding".into());
        }
        let owner = self.agreements.as_ref().ok_or("no agreement owner")?;
        let instant = owner
            .instant(self.core.simulated_millis(), tick)
            .map_err(str::to_owned)?;
        let next = owner.decide_at(decisions, instant).map_err(str::to_owned)?;
        self.publish_agreements(next);
        Ok(())
    }

    /// Carry out personally chosen deliveries from actual personal custody.
    /// Each delivery can fail independently; only physically accepted ones
    /// advance their corresponding agreement.
    pub fn deliver_agreements(
        &mut self,
        deliveries: &[game_agreements::Delivery],
    ) -> Result<Vec<game_lots::TransactionOutcome>, String> {
        Ok(self.settle_agreement_deliveries(deliveries)?.outcomes)
    }

    fn settle_agreement_deliveries(
        &mut self,
        deliveries: &[game_agreements::Delivery],
    ) -> Result<CoreDeliveryResults, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before delivering".into());
        }
        if deliveries.is_empty() {
            return Ok(CoreDeliveryResults::default());
        }
        let owner = self.agreements.as_ref().ok_or("no agreement owner")?;
        let instant = owner
            .instant(self.core.simulated_millis(), tick)
            .map_err(str::to_owned)?;
        let mut ordered = deliveries.to_vec();
        ordered.par_sort_unstable_by_key(|delivery| delivery.contract);
        let planned = game_agreements::deliveries::PreparedDeliveries::prepare(owner, &ordered, instant)
            .map_err(str::to_owned)?;
        let transfers: Vec<_> = planned.transfers().collect();
        if transfers.par_iter().any(|transfer| {
            self.core
                .people
                .binary_search_by_key(&transfer.debtor, |person| person.id)
                .ok()
                .and_then(|index| self.core.people[index].region)
                .is_none_or(|region| {
                    !self.can_pass_possession(transfer.debtor, transfer.creditor)
                        || !together(
                            &self.core.people,
                            transfer.debtor,
                            transfer.creditor,
                            region,
                        )
                })
        }) {
            return Err("agreement delivery requires local living people".into());
        }
        let actions: Vec<_> = ordered
            .par_iter()
            .zip(transfers.par_iter())
            .map(|(delivery, transfer)| game_lots::Transaction {
                id: delivery.contract,
                movements: vec![game_lots::Movement {
                    batch: None,
                    id: delivery.contract,
                    from: game_lots::Place::Person(transfer.debtor),
                    to: Some(game_lots::Place::Person(transfer.creditor)),
                    good: transfer.good,
                    quantity: transfer.quantity,
                    item: None,
                }],
                creations: vec![],
            })
            .collect();
        let physical = self
            .core
            .physical
            .prepare_interval_transfer(&actions, self.core.seed)?;
        let outcomes = physical.transactions().to_vec();
        let mut accepted: Vec<_> = outcomes
            .par_iter()
            .filter(|row| row.accepted)
            .map(|row| row.id)
            .collect();
        if accepted.is_empty() {
            return Ok(CoreDeliveryResults { outcomes, ..Default::default() });
        }
        accepted.par_sort_unstable();
        let published = planned.accept(&accepted);
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        let owner = self.agreements.as_mut().expect("staged agreement deliveries");
        let settled = published.commit(owner);
        if let Some(deadlines) = self.agreement_deadlines.as_mut().filter(|_| !settled.is_empty()) {
            deadlines.refresh_parties(owner, &settled);
            deadlines.skip_resolved_prefix(owner);
        }
        let receipts: Vec<_> = ordered.par_iter().zip(&transfers)
            .filter_map(|(delivery, transfer)| {
                accepted.binary_search(&delivery.contract).ok()?;
                let index = self.core.people.binary_search_by_key(&transfer.debtor, |person| person.id)
                    .expect("validated debtor");
                Some(CorePromiseTransfer {
                    contract: delivery.contract,
                    debtor: transfer.debtor,
                    creditor: transfer.creditor,
                    region: self.core.people[index].region.expect("validated local debtor"),
                    good: transfer.good,
                    quantity: transfer.quantity,
                })
            }).collect();
        if self.expeditions.is_some() {
            let mut deliveries: Vec<_> = receipts.par_iter().map(|receipt| {
                game_economy_expeditions::elapsed::Delivery {
                    traveler: receipt.debtor, receiver: receipt.creditor, region: receipt.region,
                    good: receipt.good, quantity: receipt.quantity,
                }
            }).collect();
            self.record_expedition_deliveries(&mut deliveries);
        }
        if self.tracks_work_expectations() && self.elapsed_work_unit().is_none() {
            let base = (self.practice_work_evidence.starts.len()
                + self.practice_work_evidence.gifts.len()) as u64;
            self.practice_work_evidence
                .gifts
                .par_extend(
                    receipts
                        .par_iter()
                        .enumerate()
                        .map(|(index, transfer)| {
                            (
                                transfer.creditor,
                                transfer.debtor,
                                transfer.good,
                                transfer.quantity,
                                offset,
                                base + index as u64,
                            )
                        }),
                );
        }
        let gifts: Vec<_> = receipts.par_iter().map(|row| super::AidGift {
            giver: row.debtor,
            recipient: row.creditor,
            good: row.good,
            quantity: row.quantity,
        }).collect();
        if !gifts.is_empty() {
            self.observe_elapsed_work(&[], &[], &[], &gifts);
            self.record_aid_gifts(gifts);
        }
        Self::learn_agreement_outcomes(
            &self.core.people, self.opinions.as_mut(),
            self.agreements.as_ref().expect("published agreement deliveries"),
        );
        Ok(CoreDeliveryResults { outcomes, transfers: receipts, ..Default::default() })
    }

    /// Let people with active personal goals address local requests.
    pub fn ask_for_work(&mut self, blocked: &[u64]) -> Result<Vec<u64>, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before asking".into());
        }
        let Some(owner) = self
            .autowork
            .as_ref()
            .and_then(|auto| auto.requests.as_ref())
        else {
            return Ok(Vec::new());
        };
        let practice_time = self.elapsed_work_unit().map(|_| self.core.simulated_millis());
        let practices: Vec<_> = self
            .giving
            .as_ref()
            .and_then(|giving| giving.practices.as_ref())
            .map_or(&[][..], |owner| owner.minds.as_slice())
            .par_iter()
            .filter_map(|mind| {
                let work = mind.work.as_ref()?;
                let proposal = work.authored.as_ref()?;
                let person = self
                    .core
                    .people
                    .binary_search_by_key(&mind.person, |person| person.id)
                    .ok()
                    .map(|index| &self.core.people[index])?;
                (work.ask_willing
                    && work.engagement.is_none()
                    && practice_time.map_or(proposal.expires > tick, |now| {
                        u128::from(proposal.created) < now && u128::from(proposal.expires) > now
                    })
                    && person.health > 0
                    && !person.controlled)
                    .then_some(game_economy_work::PracticeRequest {
                        requester: mind.person,
                        worker: proposal.worker,
                        recipe: proposal.recipe,
                        expires: proposal.expires,
                        expires_at_millis: practice_time.map(|_| u128::from(proposal.expires)),
                    })
            })
            .collect();
        if self.goals.is_none() || (owner.askers.is_empty() && practices.is_empty()) {
            return Ok(Vec::new());
        }
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.core
                .people
                .par_iter()
                .filter(|person| person.controlled || person.health == 0)
                .map(|person| person.id),
        );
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
        let people: Vec<_> = self
            .core
            .people
            .par_iter()
            .map(|person| (person.id, person.region, person.health, person.hunger))
            .collect();
        let offer_time = self.agreements.as_ref().map_or(Ok(tick), |agreements| {
            agreements.instant(self.core.simulated_millis(), tick).map(|at| at.now)
        }).map_err(str::to_owned)?;
        let offers = owner.offer_index(self.agreements.as_ref(), offer_time);
        let endpoint = |person, _| match self.local_partition(person) {
            (0, _) => Some(None),
            (1, store) => Some(Some(store)),
            _ => None,
        };
        let timing = game_work_asking::Timing {
            tick,
            now: Some(self.core.simulated_millis()),
            decision_period_millis: self.schedule.as_ref().map_or(1, |row| row.period_millis),
        };
        let Some(draft) = game_work_asking::prepare_at(
            owner,
            self.goals.as_ref(),
            &people,
            &busy,
            offers.as_ref(),
            &practices,
            (timing, Some(&endpoint)),
        )
        .map_err(str::to_owned)?
        else {
            return Ok(Vec::new());
        };
        let actors = draft.actors.clone();
        if !practices.is_empty() && practice_time.is_some() {
            self.remember_elapsed_work_asks(&draft.requests);
        } else if !practices.is_empty() {
            let mut intentions: Vec<_> = practices
                .par_iter()
                .map(|row| (row.requester, row.worker, row.recipe))
                .collect();
            intentions.par_sort_unstable();
            self.practice_work_asks.par_extend(
                draft
                    .requests
                    .par_iter()
                    .filter(|request| {
                        intentions
                            .binary_search(&(request.requester, request.worker, request.recipe))
                            .is_ok()
                    })
                    .cloned(),
            );
            self.practice_work_asks
                .par_sort_unstable_by_key(|request| request.id);
        }
        game_work_asking::publish(
            self.autowork
                .as_mut()
                .expect("checked owner")
                .requests
                .as_mut()
                .expect("checked requests"),
            draft,
        );
        Ok(actors)
    }

    /// Stage progress for work actually completed and help personally witnessed.
    pub(super) fn stage_goals(
        &self,
        finished: &[u64],
        tick: u64,
        people: &[Person],
        clear_events: bool,
    ) -> Result<Option<game_goals::Goals>, String> {
        let Some(goals) = &self.goals else {
            return Ok(None);
        };
        let blocked: Vec<_> = if clear_events && goals.review_clock.is_none() {
            self.goal_setbacks
                .par_iter()
                .map(|&(person, recipe)| game_goals::Completion { person, recipe })
                .collect()
        } else {
            Vec::new()
        };
        if finished.is_empty() && blocked.is_empty() {
            if clear_events && !goals.events.is_empty() {
                let mut next = goals.clone();
                next.events.clear();
                return Ok(Some(next));
            }
            return Ok(None);
        }
        let mut jobs = finished.to_vec();
        jobs.par_sort_unstable();
        let mut completed: Vec<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|work| jobs.binary_search(&work.job.id).is_ok())
            .map(|work| game_goals::Completion {
                person: work.job.worker,
                recipe: work.job.recipe,
            })
            .collect();
        if let Some(requests) = self
            .autowork
            .as_ref()
            .and_then(|auto| auto.requests.as_ref())
        {
            let observed: Vec<_> = requests
                .work_links
                .par_iter()
                .filter(|link| {
                    jobs.binary_search(&link.job).is_ok()
                        && together(people, link.requester, link.worker, link.region)
                })
                .map(|link| (link.requester, link.recipe))
                .collect();
            completed.par_extend(goals.recognized_help(&observed));
        }
        if let Some(next) = goals
            .prepare_at(&completed, &blocked, tick, Some(self.core.simulated_millis()))
            .map_err(str::to_owned)?
        {
            return Ok(Some(next));
        }
        if clear_events && !goals.events.is_empty() {
            let mut next = goals.clone();
            next.events.clear();
            return Ok(Some(next));
        }
        Ok(None)
    }

    /// Resolve local addressed requests using each worker's directed feelings.
    /// No response binds future work; a failed reservation stays pending.
    pub fn respond_to_work_requests(
        &mut self,
        blocked: &[u64],
        rate: u64,
    ) -> Result<CoreRequestResults, String> {
        if rate == 0 || blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid request response batch".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before responding".into());
        }
        let Some(auto) = &self.autowork else {
            return Ok(CoreRequestResults::default());
        };
        let Some(requests) = &auto.requests else {
            return Ok(CoreRequestResults::default());
        };
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.core
                .people
                .par_iter()
                .filter(|person| person.controlled || person.health == 0)
                .map(|person| person.id),
        );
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
        let people: Vec<_> = self
            .core
            .people
            .par_iter()
            .map(|person| (person.id, person.region, person.health, person.hunger))
            .collect();
        let offer_time = self.agreements.as_ref().map_or(Ok(tick), |agreements| {
            agreements.instant(self.core.simulated_millis(), tick).map(|at| at.now)
        }).map_err(str::to_owned)?;
        let offers = requests.offer_index(self.agreements.as_ref(), offer_time);
        let draft = requests.prepare_filtered_at(
            &people,
            self.opinions.as_ref(),
            &busy,
            offers.as_ref(),
            (tick, Some(self.core.simulated_millis())),
            |request| {
                request.created_at <= tick
                    && together(
                        &self.core.people,
                        request.requester,
                        request.worker,
                        request.region,
                    )
                    && self.same_local_endpoint(request.requester, request.worker)
            },
        );
        let actors: Vec<_> = draft
            .decisions
            .par_iter()
            .map(|decision| decision.worker)
            .collect();
        let helping: Vec<_> = if let Some(owner) = self
            .claims
            .as_ref()
            .filter(|owner| !owner.claims.is_empty())
        {
            let claims = owner.index();
            let recipes: std::collections::HashMap<_, _> = self
                .core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| (recipe.id, recipe))
                .collect();
            draft
                .decisions
                .par_iter()
                .filter(|decision| {
                    decision.help
                        && (decision.disregard_claims || {
                            recipes.get(&decision.recipe).is_some_and(|recipe| {
                                claims.allows_inputs(decision.worker, decision.region, recipe)
                            })
                        })
                })
                .collect()
        } else {
            draft
                .decisions
                .par_iter()
                .filter(|decision| decision.help)
                .collect()
        };
        let helping: Vec<_> = helping.into_par_iter()
            .filter(|decision| self.regional_stock_reachable(decision.worker, decision.region))
            .collect();
        let (first, next) = if helping.is_empty() {
            (0, auto.next_id)
        } else {
            let first =
                auto.next_id
                    .max(self.core.physical.work().last().map_or(Ok(1), |row| {
                        row.job.id.checked_add(1).ok_or("job id overflow")
                    })?);
            let next = first
                .checked_add(u64::try_from(helping.len()).map_err(|_| "job count overflow")?)
                .ok_or("job id overflow")?;
            (first, next)
        };
        let starts: Vec<_> = helping
            .par_iter()
            .enumerate()
            .map(|(index, decision)| {
                (
                    game_production_model::Start {
                        id: first + index as u64,
                        worker: decision.worker,
                        region: decision.region,
                        recipe: decision.recipe,
                        units: 1,
                    },
                    rate,
                )
            })
            .collect();
        let uses = if self
            .claims
            .as_ref()
            .is_some_and(|owner| !owner.claims.is_empty())
        {
            let work: Vec<_> = starts.par_iter().map(|row| row.0).collect();
            game_economy_claims::work(&work, self.core.physical.recipes())?
        } else {
            Vec::new()
        };
        let mut visible: Vec<_> = requests
            .pending
            .par_iter()
            .filter(|request| {
                together(
                    &self.core.people,
                    request.requester,
                    request.worker,
                    request.region,
                )
            })
            .map(|request| request.id)
            .collect();
        visible.par_sort_unstable();
        let outcomes = if starts.is_empty() {
            Vec::new()
        } else {
            self.start_with_sites_hunger_limit(&starts, u32::MAX, true, None)?
        };
        if !uses.is_empty() {
            self.publish_claim_work(&uses, &outcomes, tick);
        }
        let mut events: Vec<_> = draft
            .decisions
            .par_iter()
            .filter_map(|decision| {
                let outcome = if !decision.help {
                    Outcome::Refused
                } else {
                    let index = helping
                        .binary_search_by_key(&decision.worker, |row| row.worker)
                        .ok()?;
                    let job = first + index as u64;
                    let accepted = outcomes
                        .binary_search_by_key(&job, |row| row.0)
                        .ok()
                        .is_some_and(|i| outcomes[i].1);
                    if !accepted {
                        return None;
                    }
                    Outcome::Started { job }
                };
                Some(Event {
                    tick,
                    request: decision.request,
                    worker: decision.worker,
                    outcome,
                })
            })
            .collect();
        events.par_extend(draft.expired);
        events.par_sort_unstable_by_key(|event| event.request);
        let practice_starts: Vec<_> = if self.tracks_work_expectations() {
            let owner = self
                .autowork
                .as_ref()
                .and_then(|auto| auto.requests.as_ref())
                .expect("checked request owner");
            let mut pending: Vec<_> = owner.pending.par_iter().collect();
            pending.par_sort_unstable_by_key(|request| request.id);
            events
                .par_iter()
                .filter_map(|event| {
                    let Outcome::Started { job } = event.outcome else {
                        return None;
                    };
                    let request = pending
                        .binary_search_by_key(&event.request, |row| row.id)
                        .ok()
                        .map(|index| pending[index])?;
                    Some(game_economy_work::StartedRequest {
                        request: request.id,
                        requester: request.requester,
                        worker: request.worker,
                        recipe: request.recipe,
                        job,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let observed_at = self.elapsed_work_unit().map(|_| self.core.simulated_millis());
        let auto = self.autowork.as_mut().expect("checked work owner");
        if !starts.is_empty() {
            auto.next_id = next;
        }
        let requests = auto.requests.as_mut().expect("checked request owner");
        requests.record_starts(&events);
        requests.observe_refusals_at(&events, &visible, tick, observed_at);
        let ended: Vec<_> = events.iter().map(|event| event.request).collect();
        requests.end_requests(&ended);
        requests.events = events.clone();
        if self.elapsed_work_unit().is_some() {
            if !practice_starts.is_empty() {
                self.observe_elapsed_work(&practice_starts, &[], &[], &[]);
            }
            return Ok(CoreRequestResults { actors, events });
        }
        let base = (self.practice_work_evidence.starts.len()
            + self.practice_work_evidence.gifts.len()) as u64;
        self.practice_work_evidence.start_times.par_extend(
            practice_starts
                .par_iter()
                .enumerate()
                .map(|(index, row)| (row.job, tick, offset, base + index as u64)),
        );
        self.practice_work_evidence
            .starts
            .par_extend(practice_starts);
        Ok(CoreRequestResults { actors, events })
    }

    /// Prepare personal learning from committed job outcomes without mutating
    /// the saved request owner before the physical generation commits.
    pub(super) fn stage_request_resolution(
        &self,
        completed: &[(u64, bool)],
        tick: u64,
        people: &[Person],
        clear_events: bool,
    ) -> Option<Requests> {
        let owner = self.autowork.as_ref()?.requests.as_ref()?;
        let resolving = !completed.is_empty() && !owner.work_links.is_empty();
        if !resolving && (!clear_events || owner.events.is_empty()) {
            return None;
        }
        let mut next = owner.clone();
        if clear_events {
            next.events.clear();
        }
        let now = self.elapsed_work_unit().map(|_| self.core.simulated_millis());
        next.resolve_at(completed, tick, now, |link| {
            together(people, link.requester, link.worker, link.region)
        });
        Some(next)
    }
    pub(super) fn publish_request_resolution(&mut self, next: Option<Requests>) {
        if let Some(next) = next {
            self.autowork.as_mut().expect("staged work owner").requests = Some(next);
        }
    }
}
