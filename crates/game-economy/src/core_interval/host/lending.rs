//! Personal loans settle through the same custody arbitration as other transfers.
use super::*;
use game_agreements::{
    Contract, Status,
    lending::{Event, LoanOffer, LoanTerms, Outcome, Reply},
};
use game_economy_person::{Person, travel::Colocation};
use game_lots::{Movement, Place, Transaction};
use std::{cmp::Reverse, collections::HashMap, num::NonZeroU64};

impl CoreHost {
    pub fn controlled_loan_offers(&self, actor: u64) -> Result<Vec<LoanOffer>, String> {
        self.controlled_person(actor)?;
        let now = self.loan_time()?;
        Ok(self
            .agreements
            .iter()
            .filter_map(|owner| owner.lending.as_ref())
            .flat_map(|owner| &owner.offers)
            .copied()
            .filter(|offer| {
                offer.is_open(now) && (offer.terms.lender == actor || offer.terms.borrower == actor)
            })
            .collect())
    }

    pub fn offer_controlled_loan(&mut self, actor: u64, terms: LoanTerms) -> Result<Event, String> {
        self.controlled_person(actor)?;
        let now = self.loan_time()?;
        let owner = self
            .agreements
            .as_ref()
            .and_then(|row| row.lending.as_ref())
            .ok_or("personal lending is disabled")?;
        let locations = Colocation::new(self.core.travel.as_ref());
        if actor != terms.lender || !self.loan_reachable(actor, terms.borrower, &locations) {
            return Err("the borrower must be within reach".into());
        }
        if [terms.principal_good, terms.repayment_good]
            .into_iter()
            .any(|good| {
                self.core
                    .physical
                    .goods()
                    .binary_search_by_key(&good, |row| row.id)
                    .is_err()
            })
        {
            return Err("unknown loan good".into());
        }
        if owner
            .offers
            .iter()
            .any(|offer| offer.terms.lender == actor && offer.is_open(now))
        {
            return Err("withdraw or wait for your current offer to expire".into());
        }
        owner.can_append(1)?;
        let owner = self.agreements.as_mut().unwrap().lending.as_mut().unwrap();
        owner.offers.retain(|row| row.terms.lender != actor);
        Ok(owner.append(&[(terms, 0)], now).remove(0))
    }

    pub fn reply_to_controlled_loan(
        &mut self,
        actor: u64,
        id: u64,
        reply: Reply,
    ) -> Result<Event, String> {
        if self.controlled_person(actor)?.health == 0 {
            return Err("the controlled person is incapacitated".into());
        }
        let now = self.loan_time()?;
        let offer = self
            .agreements
            .as_ref()
            .and_then(|row| row.lending.as_ref())
            .and_then(|owner| owner.offer(id, now))
            .ok_or("no open loan offer")?;
        let outcome = match reply {
            Reply::Accept if offer.terms.borrower == actor => {
                let locations = Colocation::new(self.core.travel.as_ref());
                if !self.loan_reachable(offer.terms.lender, actor, &locations) {
                    return Err("the lender must be within reach".into());
                }
                return self
                    .fund_loans(&[offer], now)
                    .map(|mut rows| rows.remove(0));
            }
            Reply::Decline if offer.terms.borrower == actor => Outcome::Declined,
            Reply::Withdraw if offer.terms.lender == actor => Outcome::Withdrawn,
            _ => return Err("that loan response is unavailable to this person".into()),
        };
        self.agreements
            .as_mut()
            .unwrap()
            .lending
            .as_mut()
            .unwrap()
            .remove(&[id]);
        Ok(Event {
            at_millis: now,
            actor,
            offer,
            outcome,
        })
    }

    pub(super) fn review_personal_loans(&mut self, blocked: &[u64]) -> Result<Vec<Event>, String> {
        let Some(agreements) = self.agreements.as_ref() else {
            return Ok(Vec::new());
        };
        let Some(owner) = &agreements.lending else {
            return Ok(Vec::new());
        };
        if owner.lending_choices.is_empty() && owner.borrowing_choices.is_empty() {
            return Ok(Vec::new());
        }
        let now = self.loan_time()?;
        let locations = Colocation::new(self.core.travel.as_ref());
        let resting = self.blocked_with_rest(blocked);
        let blocked = resting.as_deref().unwrap_or(blocked);
        let workers: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        let eligible = |person: &Person| {
            !person.controlled
                && person.health > 0
                && blocked.binary_search(&person.id).is_err()
                && !workers.contains(&person.id)
        };
        let feelings = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
        let trust = |observer, target| {
            feelings
                .as_ref()
                .map_or(0, |view| view.trust(observer, target))
        };
        let demand = self.market.as_ref().and_then(|market| market.demand.as_deref());
        let physical = &self.core.physical;
        let mut candidates: Vec<_> = owner
            .offers
            .par_iter()
            .filter_map(|&offer| {
                let terms = offer.terms;
                let slot = owner
                    .borrowing_choices
                    .binary_search_by_key(&terms.borrower, |row| row.person)
                    .ok()?;
                let choice = owner.borrowing_choices[slot];
                let borrower = self.loan_person(terms.borrower)?;
                if !offer.is_open(now)
                    || !eligible(borrower)
                    || choice.max_repayment < terms.repayment_quantity
                    || !self.loan_reachable(terms.lender, terms.borrower, &locations)
                {
                    return None;
                }
                let pressured = choice.pressure_threshold.is_some_and(|minimum| {
                    feelings.as_ref().is_some_and(|view| {
                        let (fear, obligation) = view.feelings(terms.borrower, terms.lender);
                        fear.saturating_add(obligation) >= minimum.get()
                    })
                });
                let trust = trust(terms.borrower, terms.lender);
                let willing = choice.willing
                    && borrower.hunger >= choice.min_hunger
                    && choice.min_trust.is_none_or(|floor| trust >= floor);
                let storage = self.core.physical.custody(Place::Person(terms.borrower))?;
                let fits = self
                    .core
                    .physical
                    .footprints()
                    .fit(storage.capacity - storage.used, terms.principal_good)
                    >= terms.principal_quantity.get();
                if !(willing || pressured) || !fits {
                    return None;
                }
                let surplus = demand.filter(|_| choice.consider_resale).map_or(
                    (Reverse(0), 0),
                    |demand| {
                        let value = |good, quantity: NonZeroU64| {
                            u128::from(demand.value_for_good(
                                borrower.id,
                                good,
                                u128::from(now),
                                physical.footprints().units(good),
                                physical.goods(),
                            )) * u128::from(quantity.get())
                        };
                        let principal = value(terms.principal_good, terms.principal_quantity);
                        let repayment = value(terms.repayment_good, terms.repayment_quantity);
                        (
                            Reverse(principal.saturating_sub(repayment)),
                            repayment.saturating_sub(principal),
                        )
                    },
                );
                Some((offer, surplus, trust))
            })
            .collect();
        candidates.par_sort_unstable_by_key(|(offer, surplus, trust)| {
            (
                offer.terms.borrower,
                *surplus,
                Reverse(*trust),
                offer.terms.repayment_quantity,
                offer.id,
            )
        });
        let chosen: Vec<_> = candidates
            .par_chunk_by(|a, b| a.0.terms.borrower == b.0.terms.borrower)
            .map(|group| group[0].0)
            .collect();
        let open_lenders: HashSet<_> = owner
            .offers
            .par_iter()
            .filter(|row| row.is_open(now))
            .map(|row| row.terms.lender)
            .collect();
        let new: Vec<_> = owner
            .lending_choices
            .par_iter()
            .filter_map(|choice| {
                let terms = choice.terms;
                if !choice.willing
                    || !eligible(self.loan_person(terms.lender)?)
                    || open_lenders.contains(&terms.lender)
                    || chosen
                        .binary_search_by_key(&terms.lender, |row| row.terms.borrower)
                        .is_ok()
                    || !self.loan_reachable(terms.lender, terms.borrower, &locations)
                    || choice
                        .min_trust
                        .is_some_and(|floor| trust(terms.lender, terms.borrower) < floor)
                    || (!choice.allow_unbacked_offer
                        && self.loan_principal(terms).saturating_sub(choice.reserve)
                            < terms.principal_quantity.get())
                    || self.agreement_deadlines.as_ref().is_some_and(|index| {
                        index.has_live_promise(
                            (terms.borrower, terms.lender, terms.repayment_good),
                            now,
                        )
                    })
                {
                    return None;
                }
                Some((terms, choice.reserve))
            })
            .collect();
        owner.can_append(new.len())?;
        let mut expired: Vec<_> = owner
            .offers
            .par_iter()
            .filter(|row| !row.is_open(now))
            .map(|row| row.id)
            .collect();
        expired.par_sort_unstable();
        let mut events = self.fund_loans(&chosen, now)?;
        let owner = self.agreements.as_mut().unwrap().lending.as_mut().unwrap();
        owner.remove(&expired);
        events.extend(owner.append(&new, now));
        Ok(events)
    }

    fn loan_time(&self) -> Result<u64, String> {
        u64::try_from(self.core.simulated_millis()).map_err(|_| "loan clock overflow".into())
    }

    fn loan_person(&self, actor: u64) -> Option<&Person> {
        let slot = self
            .core
            .people
            .binary_search_by_key(&actor, |row| row.id)
            .ok()?;
        Some(&self.core.people[slot])
    }

    fn loan_reachable(&self, lender: u64, borrower: u64, locations: &Colocation) -> bool {
        lender != borrower
            && self
                .loan_person(lender)
                .zip(self.loan_person(borrower))
                .is_some_and(|(lender, borrower)| {
                    lender.health > 0
                        && borrower.health > 0
                        && self.can_pass_possession(lender.id, borrower.id)
                        && locations
                            .region((lender.id, lender.region), (borrower.id, borrower.region))
                            .is_some()
                })
    }

    fn loan_principal(&self, terms: LoanTerms) -> u64 {
        let time = self.core.physical.lot_instant(self.core.physical.tick());
        self.core
            .physical
            .custody(Place::Person(terms.lender))
            .map_or(0, |stock| {
                let good = terms.principal_good;
                let first = stock.lots.partition_point(|row| row.good < good);
                stock.lots[first..]
                    .iter()
                    .take_while(|row| row.good == good)
                    .filter(|row| row.expires_at.is_none_or(|deadline| time < deadline))
                    .map(|row| row.quantity)
                    .sum()
            })
    }

    fn fund_loans(&mut self, chosen: &[LoanOffer], now: u64) -> Result<Vec<Event>, String> {
        if chosen.is_empty() {
            return Ok(Vec::new());
        }
        let owner = self
            .agreements
            .as_ref()
            .ok_or("personal lending is disabled")?;
        let first_id = owner.next_id;
        let first_slot = owner.contracts.len();
        first_id
            .checked_add(chosen.len() as u64)
            .ok_or("agreement id overflow")?;
        let payments: Vec<_> = chosen
            .par_iter()
            .filter(|offer| {
                let terms = offer.terms;
                self.loan_principal(terms).saturating_sub(offer.reserve)
                    >= terms.principal_quantity.get()
            })
            .map(|offer| {
                let terms = offer.terms;
                if now.checked_add(terms.repay_after_millis.get()).is_none() {
                    return Err("repayment date overflow");
                }
                Ok(Transaction {
                    id: offer.id,
                    movements: vec![Movement {
                        id: offer.id,
                        from: Place::Person(terms.lender),
                        to: Some(Place::Person(terms.borrower)),
                        good: terms.principal_good,
                        quantity: terms.principal_quantity.get(),
                        batch: None,
                        item: None,
                    }],
                    creations: Vec::new(),
                })
            })
            .collect::<Result<_, _>>()?;
        let physical = self
            .core
            .physical
            .prepare_interval_transfer(&payments, self.core.seed ^ self.core.decision_time_key())?;
        let funded: Vec<_> = chosen
            .par_iter()
            .copied()
            .filter(|offer| {
                physical
                    .transactions()
                    .binary_search_by_key(&offer.id, |row| row.id)
                    .is_ok_and(|slot| physical.transactions()[slot].accepted)
            })
            .collect();
        let contracts: Vec<_> = funded
            .par_iter()
            .enumerate()
            .map(|(index, offer)| {
                let terms = offer.terms;
                Contract {
                    id: first_id + index as u64,
                    debtor: terms.borrower,
                    creditor: terms.lender,
                    good: terms.repayment_good,
                    quantity: terms.repayment_quantity.get(),
                    delivered: 0,
                    due: now + terms.repay_after_millis.get(),
                    status: Status::Active,
                }
            })
            .collect();
        let promise_pairs = self
            .opinions
            .as_ref()
            .filter(|opinions| opinions.tracks_promise_obligation())
            .map(|_| {
                contracts
                    .par_iter()
                    .map(|row| (row.debtor, row.creditor))
                    .collect::<Vec<_>>()
            });
        let by_offer: HashMap<_, _> = funded
            .par_iter()
            .zip(&contracts)
            .map(|(offer, contract)| (offer.id, contract.id))
            .collect();
        let mut closed: Vec<_> = chosen.par_iter().map(|row| row.id).collect();
        closed.par_sort_unstable();
        let events = chosen
            .par_iter()
            .map(|&offer| Event {
                at_millis: now,
                actor: offer.terms.borrower,
                offer,
                outcome: by_offer
                    .get(&offer.id)
                    .copied()
                    .map_or(Outcome::Unavailable, |promise| Outcome::Funded { promise }),
            })
            .collect();
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        if let Some((pairs, opinions)) = promise_pairs.zip(self.opinions.as_mut()) {
            opinions.learn_promises(&pairs);
        }
        let owner = self.agreements.as_mut().expect("lending was checked");
        owner.next_id += contracts.len() as u64;
        owner.contracts.extend(contracts);
        owner
            .lending
            .as_mut()
            .expect("lending was checked")
            .remove(&closed);
        self.agreement_deadlines
            .as_mut()
            .expect("elapsed lending")
            .publish_new_contracts(owner, first_slot);
        Ok(events)
    }
}
