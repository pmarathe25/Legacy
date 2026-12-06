//! Prepare independent choices against the opening state of personal claims.
use super::*;
use game_agreements::endorsement::choices::Choices;
use std::cmp::Reverse;

#[derive(Clone, Copy)]
pub(super) struct PendingChoice {
    pub index: usize,
    pub endorsement: Endorsement,
    pub contract: usize,
}

pub(super) struct Plan {
    pub purchases: Vec<PendingChoice>,
    pub acknowledgements: Vec<PendingChoice>,
    pub proposed: Vec<(Request, usize)>,
}

impl CoreHost {
    pub(in crate::core_interval::host) fn has_endorsement_choices(&self) -> bool {
        self.agreements
            .as_ref()
            .and_then(|owner| owner.lending.as_ref())
            .and_then(|lending| lending.endorsements.choices.as_ref())
            .is_some()
    }

    pub(in crate::core_interval::host) fn review_endorsements(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<Event>, String> {
        let now = self.endorsement_time()?;
        let Some(plan) = self.prepare_endorsements(blocked, now) else {
            return Ok(Vec::new());
        };
        let opening = self.agreements.as_ref().unwrap();
        let book = &opening.lending.as_ref().unwrap().endorsements;
        book.can_append(plan.proposed.len())?;
        if plan.acknowledgements.is_empty() && plan.purchases.is_empty() && plan.proposed.is_empty()
        {
            return Ok(Vec::new());
        }
        let actions: Vec<_> = plan
            .purchases
            .par_iter()
            .map(|choice| purchase_action(choice.endorsement))
            .collect();
        let physical = (!actions.is_empty())
            .then(|| {
                self.core.physical.prepare_interval_transfer(
                    &actions,
                    self.core.seed ^ self.core.decision_time_key(),
                )
            })
            .transpose()?;
        let mut purchases: Vec<_> = plan
            .purchases
            .into_par_iter()
            .map(|mut choice| {
                let row = &mut choice.endorsement;
                let funded = physical.as_ref().is_some_and(|draft| {
                    draft
                        .transactions()
                        .binary_search_by_key(&row.id, |receipt| receipt.id)
                        .is_ok_and(|slot| draft.transactions()[slot].accepted)
                });
                if funded {
                    row.purchased_at_millis = Some(now);
                }
                (choice, funded)
            })
            .collect();
        let mut acknowledgements = plan.acknowledgements;
        acknowledgements.par_iter_mut().for_each(|choice| {
            choice.endorsement.acknowledged_at_millis = Some(now);
        });
        let mut events: Vec<_> = acknowledgements
            .par_iter()
            .map(|choice| Event {
                actor: choice.endorsement.debtor,
                endorsement: choice.endorsement,
                at_millis: now,
                outcome: Outcome::Redirected,
            })
            .chain(purchases.par_iter().map(|(choice, funded)| Event {
                actor: choice.endorsement.terms.purchaser,
                endorsement: choice.endorsement,
                at_millis: now,
                outcome: if *funded {
                    Outcome::Purchased
                } else {
                    Outcome::Unavailable
                },
            }))
            .collect();
        if let Some(physical) = physical {
            self.publish_endorsement_custody(physical)?;
        }
        let mut redirects = acknowledgements;
        let owner = self
            .agreements
            .as_mut()
            .expect("prepared endorsement owner");
        let book = &mut owner
            .lending
            .as_mut()
            .expect("prepared lending owner")
            .endorsements;
        for (choice, funded) in purchases.drain(..) {
            if funded {
                if choice.endorsement.acknowledged_at_millis.is_some() {
                    redirects.push(choice);
                } else {
                    book.offers[choice.index] = choice.endorsement;
                }
            }
        }
        if !redirects.is_empty() {
            let mut closed: Vec<_> = redirects.par_iter().map(|row| row.endorsement.id).collect();
            closed.par_sort_unstable();
            book.offers
                .retain(|row| closed.binary_search(&row.id).is_err());
            let mut affected = Vec::with_capacity(redirects.len() * 2);
            for redirect in redirects {
                affected.extend(redirect_claim(
                    &mut owner.contracts[redirect.contract],
                    redirect.endorsement,
                ));
            }
            self.agreement_deadlines
                .as_mut()
                .expect("elapsed endorsements")
                .refresh_parties(owner, &affected);
        }
        let proposed: Vec<_> = plan
            .proposed
            .par_iter()
            .map(|&(request, slot)| (request, &owner.contracts[slot]))
            .collect();
        events.extend(
            owner
                .lending
                .as_mut()
                .unwrap()
                .endorsements
                .append_validated(&proposed, now),
        );
        Ok(events)
    }

    pub(super) fn prepare_endorsements(&self, blocked: &[u64], now: u64) -> Option<Plan> {
        let owner = self.agreements.as_ref()?;
        let book = &owner.lending.as_ref()?.endorsements;
        let Choices {
            sellers,
            purchasers,
            debtors,
        } = book.choices.as_ref()?;
        let occupied = self.local_walk_exclusions(blocked);
        let free = |actor| {
            occupied.binary_search(&actor).is_err()
                && self
                    .core
                    .person(actor)
                    .is_some_and(|row| !row.controlled && row.health > 0)
        };
        let feelings = self
            .opinions
            .as_ref()
            .map(game_opinions::Opinions::ordered_index);
        let trust = |a, b| feelings.as_ref().map_or(0, |view| view.trust(a, b));
        let pressure = |a, b| {
            feelings.as_ref().map_or(0, |view| {
                let (fear, obligation) = view.feelings(a, b);
                fear.saturating_add(obligation)
            })
        };
        let pending: Vec<_> = book
            .offers
            .par_iter()
            .enumerate()
            .filter_map(|(index, &endorsement)| {
                if !endorsement.is_current(now) {
                    return None;
                }
                let contract = owner
                    .contracts
                    .binary_search_by_key(&endorsement.terms.contract, |row| row.id)
                    .ok()?;
                let row = &owner.contracts[contract];
                (row.status == Status::Active
                    && row.due >= now
                    && row.creditor == endorsement.terms.seller)
                    .then_some(PendingChoice {
                        index,
                        endorsement,
                        contract,
                    })
            })
            .collect();
        let mut acknowledgements: Vec<_> = pending
            .par_iter()
            .copied()
            .filter(|choice| {
                let row = choice.endorsement;
                let person = row.debtor;
                let purchaser = row.terms.purchaser;
                if row.purchased_at_millis.is_none()
                    || !free(person)
                    || !(self.endorsement_reachable(person, purchaser)
                        || self.endorsement_reachable(person, row.terms.seller))
                {
                    return false;
                }
                let Ok(slot) = debtors.binary_search_by_key(&person, |row| row.person) else {
                    return false;
                };
                debtors[slot].considers(
                    trust(person, purchaser),
                    pressure(person, purchaser).max(pressure(person, row.terms.seller)),
                )
            })
            .collect();
        acknowledgements
            .par_sort_unstable_by_key(|row| (row.endorsement.debtor, row.endorsement.id));
        acknowledgements.dedup_by_key(|row| row.endorsement.debtor);
        let is_acknowledging = |person| {
            acknowledgements
                .binary_search_by_key(&person, |row| row.endorsement.debtor)
                .is_ok()
        };
        let mut purchases: Vec<_> = pending
            .par_iter()
            .copied()
            .filter_map(|choice| {
                let row = choice.endorsement;
                let person = row.terms.purchaser;
                let slot = purchasers
                    .binary_search_by_key(&person, |row| row.person)
                    .ok()?;
                if row.purchased_at_millis.is_some()
                    || !free(person)
                    || is_acknowledging(person)
                    || !self.endorsement_reachable(person, row.terms.seller)
                {
                    return None;
                }
                let regard = trust(person, row.debtor);
                purchasers[slot]
                    .considers(
                        row.terms.price_quantity,
                        regard,
                        pressure(person, row.terms.seller),
                    )
                    .then_some((choice, regard))
            })
            .collect();
        purchases.par_sort_unstable_by_key(|(choice, regard)| {
            let row = choice.endorsement;
            (
                row.terms.purchaser,
                Reverse(*regard),
                row.terms.price_quantity,
                row.id,
            )
        });
        let purchases: Vec<_> = purchases
            .par_chunk_by(|a, b| a.0.endorsement.terms.purchaser == b.0.endorsement.terms.purchaser)
            .map(|rows| rows[0].0)
            .collect();
        let active_claims: HashSet<_> = pending
            .par_iter()
            .map(|choice| choice.endorsement.terms.contract)
            .collect();
        let mut proposals: Vec<_> = owner
            .open_contract_candidates(self.agreement_deadlines.as_ref())
            .filter_map(|contract| {
                let actor = contract.creditor;
                let slot = sellers
                    .binary_search_by_key(&actor, |row| row.person)
                    .ok()?;
                let choice = sellers[slot];
                let outstanding = contract.quantity.saturating_sub(contract.delivered);
                if !choice.willing
                    || !free(actor)
                    || is_acknowledging(actor)
                    || purchases
                        .binary_search_by_key(&actor, |row| row.endorsement.terms.purchaser)
                        .is_ok()
                    || contract.status != Status::Active
                    || contract.due < now
                    || outstanding < choice.minimum_outstanding
                    || active_claims.contains(&contract.id)
                    || contract.debtor == choice.purchaser
                    || !self.endorsement_reachable(actor, choice.purchaser)
                {
                    return None;
                }
                let request = Request {
                    contract: contract.id,
                    seller: actor,
                    purchaser: choice.purchaser,
                    price_good: choice.price_good,
                    price_quantity: choice.price_quantity,
                    lifetime_millis: choice.lifetime_millis,
                };
                let contract = owner
                    .contracts
                    .binary_search_by_key(&contract.id, |row| row.id)
                    .ok()?;
                Some((request, contract, outstanding))
            })
            .collect();
        proposals.par_sort_unstable_by_key(|(request, _, outstanding)| {
            (request.seller, Reverse(*outstanding), request.contract)
        });
        let proposed = proposals
            .par_chunk_by(|a, b| a.0.seller == b.0.seller)
            .map(|rows| (rows[0].0, rows[0].1))
            .collect();
        Some(Plan {
            purchases,
            acknowledgements,
            proposed,
        })
    }
}
