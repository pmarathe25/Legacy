//! Personal offers and physical exchanges.
use super::*;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreMarketResults {
    pub actors: Vec<u64>,
    pub offers: Vec<u64>,
    pub unit_changes: Vec<game_market::conventions::Change>,
    pub recorded_trades: Vec<SettledTrade>,
}

/// An observed exchange whose opposing transfers both committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettledTrade {
    pub offer: u64,
    pub proposer: u64,
    pub recipient: u64,
}

impl CoreHost {
    pub(super) fn stage_market_boundary(&self) -> Option<game_market::Market> {
        let owner = self.market.as_ref()?;
        let tick = self.core.physical.tick();
        if owner.events.par_iter().all(|event| event.tick == tick) {
            return None;
        }
        let mut next = owner.clone();
        next.events = owner
            .events
            .par_iter()
            .filter(|event| event.tick == tick)
            .cloned()
            .collect();
        Some(next)
    }
    fn exchange_busy(&self, blocked: &[u64]) -> Vec<u64> {
        let mut busy = self
            .blocked_with_rest(blocked)
            .unwrap_or_else(|| blocked.to_vec());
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
        busy
    }
    fn exchange_time(&self) -> Result<u64, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before exchange".into());
        }
        Ok(tick)
    }
    /// Make personal offers without reserving or asserting possession of the offered goods.
    pub fn propose_personal_exchanges(
        &mut self,
        proposals: &[game_market::Proposal],
    ) -> Result<Vec<u64>, String> {
        let tick = self.exchange_time()?;
        let owner = self
            .market
            .as_ref()
            .ok_or("personal exchange is disabled")?;
        if proposals.par_iter().any(|proposal| {
            let participants = [proposal.proposer, proposal.recipient].map(|id| {
                self.core
                    .people
                    .binary_search_by_key(&id, |p| p.id)
                    .ok()
                    .map(|i| &self.core.people[i])
            });
            match participants {
                [Some(a), Some(b)] => {
                    a.id == b.id
                        || a.health == 0
                        || b.health == 0
                        || a.region.is_none()
                        || a.region != b.region
                        || !self.same_local_endpoint(a.id, b.id)
                }
                _ => true,
            }
        }) {
            return Err("exchange requires local living people".into());
        }
        let (next, ids) = owner.propose_batch(proposals, tick)?;
        let people: HashSet<_> = self.core.people.par_iter().map(|p| p.id).collect();
        let goods: HashSet<_> = self
            .core
            .physical
            .goods()
            .par_iter()
            .map(|g| g.id)
            .collect();
        next.validate(&people, &goods, tick)?;
        self.market = Some(next);
        Ok(ids)
    }
    /// A proposer can withdraw, and a recipient can decline, without a physical transfer.
    pub fn decline_personal_exchanges(
        &mut self,
        decisions: &[game_market::Decision],
    ) -> Result<(), String> {
        let tick = self.exchange_time()?;
        if decisions.par_iter().any(|decision| {
            decision.outcome == game_market::Outcome::Accepted
                || self
                    .core
                    .people
                    .binary_search_by_key(&decision.actor, |person| person.id)
                    .ok()
                    .is_none_or(|i| self.core.people[i].health == 0)
        }) {
            return Err("invalid personal exchange decision".into());
        }
        let owner = self
            .market
            .as_ref()
            .ok_or("personal exchange is disabled")?;
        let draft = owner.stage_decisions(decisions, tick, false)?;
        let mut next = owner.clone();
        draft.commit(&mut next);
        self.market = Some(next);
        Ok(())
    }
    /// Let recipients independently evaluate outstanding offers and exchange actual possessions atomically.
    pub fn respond_to_personal_exchanges(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreMarketResults, String> {
        self.respond_to_exchanges(blocked, false)
    }

    pub(super) fn respond_to_exchanges(
        &mut self,
        blocked: &[u64],
        record_trades: bool,
    ) -> Result<CoreMarketResults, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self
            .market
            .as_ref()
            .filter(|owner| !owner.offers.is_empty() && !owner.policies.is_empty())
        else {
            return Ok(CoreMarketResults::default());
        };
        let tick = self.exchange_time()?;
        let now = self.core.simulated_millis();
        let mut busy = self.exchange_busy(blocked);
        let snapshot = |p: &game_economy_person::Person| (p.id, p.region, p.health, p.hunger);
        let capacity = self.core.rules.carrying_capacity;
        let (people, view, cargo) = if owner.offers.len() < self.core.people.len() / 4 {
            // A few offers only need the participants' spendable balances.
            let mut participants: Vec<_> = owner
                .offers
                .par_iter()
                .flat_map_iter(|offer| [offer.proposer, offer.recipient])
                .collect();
            participants.par_sort_unstable();
            participants.dedup();
            let people: Vec<_> = participants
                .par_iter()
                .filter_map(|&id| self.core.person(id).map(snapshot))
                .collect();
            let (view, maximum) = self.core.physical.personal_view(tick, &participants)?;
            let cargo = game_lot_projection::cargo_at_capacity(&view, maximum.unwrap_or(capacity))?;
            (people, view, cargo)
        } else {
            let people = self.core.people.par_iter().map(snapshot).collect();
            let view = self.core.physical.view(tick)?;
            let cargo = game_lot_projection::cargo_for_choices(&view, capacity)?;
            (people, view, cargo)
        };
        let together = |a, b| self.same_local_endpoint(a, b);
        let context = game_economy_exchange::Context {
            market: Some(owner),
            view: &view,
            capacity: self.core.rules.carrying_capacity,
            cargo: Some(&cargo),
            people: &people,
            goods: self.core.physical.goods(),
            now,
            opinions: self.opinions.as_ref(),
            endpoint: None,
            together: (self.walking().is_some() || self.confinement().is_some())
                .then_some(&together),
        };
        let Some(mut plan) = context.trade(&mut busy, 1)? else {
            return Ok(CoreMarketResults::default());
        };
        let actors = plan.actors();
        if plan.actions().is_empty() {
            return Ok(CoreMarketResults {
                actors,
                offers: vec![],
                ..CoreMarketResults::default()
            });
        }
        let actions = plan.interval_actions()?;
        let physical = self
            .core
            .physical
            .prepare_interval_transfer(actions, self.core.seed)?;
        let decisions = plan.interval_decisions(owner, tick, physical.transactions())?;
        let Some(decisions) = decisions else {
            return Ok(CoreMarketResults {
                actors,
                offers: vec![],
                ..CoreMarketResults::default()
            });
        };
        let offers: Vec<_> = decisions
            .events()
            .par_iter()
            .map(|event| event.offer)
            .collect();
        let accepted = if record_trades
            || owner.conventions.is_some()
            || owner.demand.is_some()
            || self.health.is_some()
        {
            plan.accepted_offers(&decisions)
        } else {
            Vec::new()
        };
        let recorded_trades = if record_trades {
            accepted.par_iter()
                .filter(|offer| !offer.give.is_empty() && !offer.receive.is_empty())
                .map(|offer| SettledTrade {
                    offer: offer.id,
                    proposer: offer.proposer,
                    recipient: offer.recipient,
                })
                .collect()
        } else {
            Vec::new()
        };
        let trade_units = owner.conventions.as_ref().map(|conventions| {
            conventions.observe_exchanges(&accepted, now, |id| {
                self.core.person(id).is_some_and(|row| row.controlled)
            })
        });
        let health = if self.health.is_some() {
            let contacts: Vec<_> = accepted
                .par_iter()
                .map(|offer| (offer.proposer, offer.recipient))
                .collect();
            self.stage_contact_health(None, &contacts, tick)?
        } else {
            None
        };
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        let mut opinions = self
            .opinions
            .as_ref()
            .filter(|owner| owner.tracks_help() && !decisions.gifts().is_empty())
            .cloned();
        if let Some(opinions) = &mut opinions {
            opinions.learn_help(decisions.gifts());
        }
        self.core
            .physical
            .commit_interval_consumption_without_receipts(physical)?;
        let market = self
            .market
            .as_mut()
            .expect("checked personal exchange owner");
        decisions.commit(market);
        if let Some(demand) = &mut market.demand {
            std::sync::Arc::make_mut(demand).observe(&accepted, now);
        }
        let unit_changes = trade_units.map_or_else(Vec::new, |draft| {
            if !draft.edits.is_empty() {
                std::sync::Arc::make_mut(
                    market
                        .conventions
                        .as_mut()
                        .expect("observed trade conventions"),
                )
                .publish(draft.edits);
            }
            draft.changes
        });
        if let Some(owner) = opinions {
            self.opinions = Some(owner);
        }
        if let Some(owner) = health {
            self.health = Some(owner);
        }
        if let Some(owner) = tools {
            self.tool_wear = Some(owner);
        }
        if let Some(owner) = writing {
            self.writing = Some(owner);
        }
        self.work_checked_revision = None;
        Ok(CoreMarketResults {
            actors,
            offers,
            unit_changes,
            recorded_trades,
        })
    }
    /// Let each person choose offers from locally visible possessions and personal values.
    pub fn propose_personal_exchanges_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreMarketResults, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.market.as_ref().filter(|owner| {
            owner
                .policies
                .par_iter()
                .any(|policy| policy.enabled && (policy.propose || policy.request_help))
        }) else {
            return Ok(CoreMarketResults::default());
        };
        let tick = self.exchange_time()?;
        let now = self.core.simulated_millis();
        let mut busy = self.exchange_busy(blocked);
        let people: Vec<_> = self
            .core
            .people
            .par_iter()
            .map(|p| (p.id, p.region, p.health, p.hunger))
            .collect();
        let view = self.core.physical.view(tick)?;
        let cargo =
            game_lot_projection::cargo_for_choices(&view, self.core.rules.carrying_capacity)?;
        let endpoint = |person, region| {
            if self.held_at(person).is_some() {
                return None;
            }
            match self
                .walking()
                .map(|walking| walking.location(person, region))
            {
                None
                | Some(crate::LocalLocation::At {
                    endpoint: crate::LocalEndpoint::Stock,
                    ..
                }) => Some(None),
                Some(crate::LocalLocation::At {
                    endpoint: crate::LocalEndpoint::Store { id },
                    ..
                }) => Some(Some(id)),
                _ => None,
            }
        };
        let context = game_economy_exchange::Context {
            market: Some(owner),
            view: &view,
            capacity: self.core.rules.carrying_capacity,
            cargo: Some(&cargo),
            people: &people,
            goods: self.core.physical.goods(),
            now,
            opinions: self.opinions.as_ref(),
            endpoint: (self.walking().is_some() || self.confinement().is_some())
                .then_some(&endpoint),
            together: None,
        };
        let Some(draft) = context.proposals(&mut busy)? else {
            return Ok(CoreMarketResults::default());
        };
        let actors = draft.actors.clone();
        let old = owner.next_id;
        let mut next = owner.clone();
        draft.commit(&mut next);
        let offers = (old..next.next_id).into_par_iter().collect();
        self.market = Some(next);
        Ok(CoreMarketResults { actors, offers, ..CoreMarketResults::default() })
    }
}
