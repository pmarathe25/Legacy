//! Elapsed review of conditional work proposals and their independently chosen fulfillment.
use super::*;
use game_autowork::requests::Request;
use game_practices::work::{self, Engagement, Witness, outcome};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkTermsTransition {
    Proposed {
        terms: work::Proposal,
    },
    Responded {
        actor: u64,
        author: u64,
        sequence: u64,
        decision: game_practices::Decision,
        approved: bool,
    },
    Gift {
        request: u64,
        gift: AidGift,
    },
}

impl CoreHost {
    pub(super) fn elapsed_work_unit(&self) -> Option<u64> {
        let giving = self.giving.as_ref()?;
        giving.practices.as_ref()?;
        giving
            .elapsed_work_unit_millis
            .map(std::num::NonZeroU64::get)
    }

    pub(super) fn remember_elapsed_work_asks(&mut self, asks: &[Request]) {
        let Some(practices) = self
            .giving
            .as_mut()
            .and_then(|owner| owner.practices.as_mut())
        else {
            return;
        };
        let mut asks: Vec<_> = asks
            .par_iter()
            .filter(|row| row.elapsed.is_some())
            .collect();
        asks.par_sort_unstable_by_key(|row| row.requester);
        practices.minds.par_iter_mut().for_each(|mind| {
            let Some(work) = mind.work.as_mut() else {
                return;
            };
            let Some(terms) = work.authored.as_ref() else {
                return;
            };
            let Ok(index) = asks.binary_search_by_key(&mind.person, |row| row.requester) else {
                return;
            };
            let ask = asks[index];
            if work.engagement.is_none()
                && ask.worker == terms.worker
                && ask.recipe == terms.recipe
                && ask
                    .elapsed
                    .is_some_and(|time| time.ends_at == u128::from(terms.expires))
            {
                let engagement = Engagement {
                    proposal: terms.clone(),
                    request: ask.id,
                    delivered: 0,
                };
                Arc::make_mut(work).engagement = Some(engagement);
            }
        });
    }

    pub(super) fn observe_elapsed_work(
        &mut self,
        starts: &[game_economy_work::StartedRequest],
        finished: &[u64],
        failed: &[u64],
        gifts: &[AidGift],
    ) {
        let Some(unit) = self.elapsed_work_unit() else {
            return;
        };
        let Ok(now) = u64::try_from(self.core.simulated_millis()) else {
            return;
        };
        let prior = self
            .giving
            .as_ref()
            .and_then(|owner| owner.practices.as_ref())
            .expect("work practice owner");
        let mut next = prior.clone();
        let engaged: HashSet<_> = if starts.is_empty() {
            HashSet::new()
        } else {
            prior
                .minds
                .par_iter()
                .filter_map(|mind| {
                    let entry = mind.work.as_ref()?.engagement.as_ref()?;
                    Some((mind.person, entry.request))
                })
                .collect()
        };
        let starts: Vec<_> = starts
            .par_iter()
            .filter(|row| engaged.contains(&(row.requester, row.request)))
            .map(|row| outcome::Start {
                requester: row.requester,
                worker: row.worker,
                recipe: row.recipe,
                request: row.request,
                job: row.job,
            })
            .collect();
        let gifts: Vec<_> = gifts
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, row)| {
                [
                    (row.giver, row.recipient, true),
                    (row.recipient, row.giver, false),
                ]
                .map(|(person, other, given)| work::GiftObservation {
                    person,
                    action: i as u64 + 1,
                    gift: work::Gift {
                        tick: now,
                        other,
                        good: row.good,
                        quantity: row.quantity,
                        given,
                    },
                })
            })
            .collect();
        let reactions = outcome::advance_at(
            prior,
            &mut next,
            &starts,
            finished,
            failed,
            &gifts,
            (now, None, Some(unit)),
        );
        work::remember_gifts(&mut next, &gifts);
        self.giving.as_mut().expect("work practice owner").practices = Some(next);
        if let Some(opinions) = self.opinions.as_mut().filter(|_| !reactions.is_empty()) {
            let changes: Vec<_> = reactions
                .into_par_iter()
                .map(|row| game_opinions::PersonalChange {
                    observer: row.observer,
                    target: row.target,
                    trust: row.trust,
                    affinity: row.affinity,
                    fear: row.fear,
                    obligation: row.obligation,
                })
                .collect();
            opinions.apply_personal_changes(&changes, self.core.physical.tick());
        }
    }

    pub(super) fn review_elapsed_work_practices(
        &mut self,
        occupied: &[u64],
    ) -> Result<(Vec<u64>, Vec<WorkTermsTransition>), String> {
        let Some(unit) = self.elapsed_work_unit() else {
            return Ok((Vec::new(), Vec::new()));
        };
        let now = u64::try_from(self.core.simulated_millis())
            .map_err(|_| "work practice timestamp exhausted")?;
        let tick = self.core.physical.tick();
        let giving = self.giving.as_ref().expect("work practice owner");
        let prior = giving.practices.as_ref().expect("work practice owner");
        if !prior.minds.par_iter().any(|mind| mind.work.is_some()) {
            return Ok((Vec::new(), Vec::new()));
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let person = |id| {
            self.core
                .people
                .binary_search_by_key(&id, |p| p.id)
                .ok()
                .map(|index| &self.core.people[index])
        };
        let can_decide = |id| {
            person(id).is_some_and(|p| p.health > 0 && !p.controlled)
                && occupied.binary_search(&id).is_err()
        };
        let local = |first, second| {
            person(first).zip(person(second)).is_some_and(|(a, b)| {
                a.health > 0
                    && b.health > 0
                    && a.region.is_some()
                    && a.region == b.region
                    && self.same_local_endpoint(first, second)
                    && self.can_pass_possession(first, second)
            })
        };
        let opinions = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
        let pressure = |id, other| {
            opinions.as_ref().map_or(0, |index| {
                let (fear, obligation) = index.feelings(id, other);
                fear.saturating_add(obligation)
            })
        };
        let mut contacts: Vec<_> = self
            .social
            .as_ref()
            .and_then(|social| {
                let clock = social.elapsed?;
                (clock.completed > 0 && clock.last_at() == u128::from(now))
                    .then_some(social.owner.events.as_slice())
            })
            .unwrap_or_default()
            .par_iter()
            .filter(|row| local(row.a, row.b))
            .map(|row| (row.a, row.b))
            .collect();
        contacts.par_sort_unstable();
        contacts.dedup();
        let requests = self
            .autowork
            .as_ref()
            .and_then(|owner| owner.requests.as_ref());
        let memories = requests.map_or(&[][..], |owner| owner.memories.as_slice());
        let witnesses: Vec<_> = if contacts.is_empty() {
            Vec::new()
        } else {
            memories
                .par_iter()
                .filter_map(|memory| {
                    let receipt = memory.last_success?;
                    Some(Witness {
                        observer: memory.observer,
                        worker: memory.worker,
                        recipe: memory.recipe,
                        request: receipt.request,
                        job: receipt.job,
                        tick: u64::try_from(memory.last_success_millis?).ok()?,
                    })
                })
                .collect()
        };
        let goals: Vec<_> = if contacts.is_empty() {
            Vec::new()
        } else {
            self.goals
                .as_ref()
                .map_or(&[][..], |owner| owner.people.as_slice())
                .par_iter()
                .filter(|goal| goal.enabled && goal.progress < goal.target)
                .map(|goal| (goal.person, goal.recipe))
                .collect()
        };
        let mut next = prior.clone();
        work::advance_at(
            prior,
            &mut next,
            work::Context {
                goals: &goals,
                witnesses: &witnesses,
                contacts: &contacts,
                tick: now,
                can_decide,
                pressure,
            },
            |id, other| {
                opinions.as_ref().map_or((0, 0), |index| {
                    (index.affinity(id, other), index.trust(id, other))
                })
            },
            unit,
        )
        .map_err(str::to_owned)?;
        let mut transitions: Vec<_> = prior
            .minds
            .par_iter()
            .zip(next.minds.par_iter())
            .flat_map_iter(|(old, new)| {
                old.work
                    .as_ref()
                    .zip(new.work.as_ref())
                    .into_iter()
                    .flat_map(move |(old, work)| {
                        work.authored
                            .iter()
                            .filter(|terms| terms.sequence > old.sequence)
                            .map(|terms| WorkTermsTransition::Proposed {
                                terms: terms.clone(),
                            })
                            .chain(work.inbox.iter().filter_map(move |row| {
                                (row.decision != game_practices::Decision::Pending
                                    && old.inbox.iter().any(|previous| {
                                        previous.proposal == row.proposal
                                            && previous.decision
                                                == game_practices::Decision::Pending
                                    }))
                                .then_some(
                                    WorkTermsTransition::Responded {
                                        actor: new.person,
                                        author: row.proposal.author,
                                        sequence: row.proposal.sequence,
                                        decision: row.decision,
                                        approved: row.approved,
                                    },
                                )
                            }))
                    })
            })
            .collect();

        let view = self.core.physical.view(tick)?;
        let mut completions: Vec<_> = memories
            .par_iter()
            .filter_map(|memory| {
                let receipt = memory.last_success?;
                Some((
                    memory.observer,
                    memory.worker,
                    memory.recipe,
                    receipt.request,
                ))
            })
            .collect();
        completions.par_sort_unstable();
        let chosen: Vec<_> = prior
            .minds
            .par_iter()
            .enumerate()
            .filter_map(|(index, mind)| {
                let work = mind.work.as_ref()?;
                let entry = work.engagement.as_ref()?;
                let terms = &entry.proposal;
                let giver = terms.author;
                let recipient = terms.worker;
                if !can_decide(giver)
                    || !local(giver, recipient)
                    || !(work.willing
                        || work
                            .pressure_threshold
                            .is_some_and(|limit| pressure(giver, recipient) >= limit))
                    || completions
                        .binary_search(&(giver, recipient, terms.recipe, entry.request))
                        .is_err()
                {
                    return None;
                }
                let quantity = terms.quantity.checked_sub(entry.delivered)?;
                let stock = view.container(game_lots::Place::Person(giver))?;
                let needed = quantity.checked_add(terms.reserve)?;
                (stock.quantity(terms.good) >= needed).then_some((
                    index,
                    entry.request,
                    AidGift {
                        giver,
                        recipient,
                        good: terms.good,
                        quantity,
                    },
                ))
            })
            .collect();
        let accepted = if chosen.is_empty() {
            Vec::new()
        } else {
            let actions: Vec<_> = chosen
                .par_iter()
                .enumerate()
                .map(|(index, (_, _, gift))| {
                    let id = index as u64 + 1;
                    game_lots::Transaction {
                        id,
                        creations: Vec::new(),
                        movements: vec![game_lots::Movement {
                            id,
                            from: game_lots::Place::Person(gift.giver),
                            to: Some(game_lots::Place::Person(gift.recipient)),
                            good: gift.good,
                            quantity: gift.quantity,
                            batch: None,
                            item: None,
                        }],
                    }
                })
                .collect();
            let draft = self.core.physical.prepare_interval_transfer(
                &actions,
                self.core.seed ^ self.core.decision_time_key(),
            )?;
            let accepted = draft
                .transactions()
                .par_iter()
                .filter(|row| row.accepted)
                .map(|row| chosen[(row.id - 1) as usize])
                .collect();
            self.core.physical.validate_interval_consumption(&draft)?;
            self.core.physical.commit_interval_consumption(draft)?;
            accepted
        };
        for &(index, _, _) in &accepted {
            if let Some(work) = next.minds[index].work.as_mut() {
                Arc::make_mut(work).engagement = None;
            }
        }
        self.giving.as_mut().expect("work practice owner").practices = Some(next);
        let gifts: Vec<_> = accepted.par_iter().map(|row| row.2).collect();
        self.observe_elapsed_work(&[], &[], &[], &gifts);
        self.record_aid_gifts(gifts);
        let mut actors: Vec<_> = chosen
            .into_par_iter()
            .map(|(_, _, gift)| gift.giver)
            .collect();
        actors.par_sort_unstable();
        transitions.extend(
            accepted
                .into_iter()
                .map(|(_, request, gift)| WorkTermsTransition::Gift { request, gift }),
        );
        Ok((actors, transitions))
    }
}
