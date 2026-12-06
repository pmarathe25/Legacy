//! Elapsed individual proposals for aid, their interpretation, and actual transfers.
use super::*;
use game_practices::{Case, Decision, Observation};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AidGift {
    pub giver: u64,
    pub recipient: u64,
    pub good: u32,
    pub quantity: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AidGiftObservation {
    pub at_millis: u128,
    pub sequence: u128,
    pub gift: AidGift,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AidTransition {
    Proposed {
        actor: u64,
        other: u64,
        sequence: u64,
        expires_at_millis: u64,
    },
    Responded {
        actor: u64,
        other: u64,
        sequence: u64,
        decision: Decision,
        approved: bool,
    },
    Readiness {
        actor: u64,
        other: u64,
        sequence: u64,
        claimed_ready: bool,
    },
    Gift {
        gift: AidGift,
    },
}

#[derive(Default)]
pub(super) struct AidRound {
    pub actors: Vec<u64>,
    pub events: Vec<AidTransition>,
}

impl CoreHost {
    pub(super) fn tracks_elapsed_aid(&self) -> bool {
        self.giving.as_ref().is_some_and(|owner| {
            owner.elapsed_aid_unit_millis.is_some() && owner.practices.is_some()
        })
    }

    pub(super) fn record_aid_gifts(&mut self, rows: impl IntoIterator<Item = AidGift>) {
        if !self.tracks_elapsed_aid() {
            return;
        }
        let now = self.core.simulated_millis();
        let mut ordinal = self.practice_work_evidence.aid_sequence;
        self.practice_work_evidence.aid_gifts.extend(
            rows.into_iter()
                .filter(|gift| {
                    self.core
                        .physical
                        .goods()
                        .binary_search_by_key(&gift.good, |row| row.id)
                        .ok()
                        .is_some_and(|index| self.core.physical.goods()[index].food.is_some())
                })
                .map(|gift| {
                    ordinal += 1;
                    AidGiftObservation {
                        at_millis: now,
                        sequence: ordinal,
                        gift,
                    }
                }),
        );
        self.practice_work_evidence.aid_sequence = ordinal;
    }

    pub(super) fn review_elapsed_aid(&mut self, occupied: &[u64]) -> Result<AidRound, String> {
        let Some((owner, policy)) = self.giving.as_ref().and_then(|giving| {
            giving
                .practices
                .as_ref()
                .zip(giving.elapsed_aid_unit_millis)
        }) else {
            return Ok(AidRound::default());
        };
        if owner.minds.is_empty() {
            return Ok(AidRound::default());
        }
        let now = self.core.simulated_millis();
        if self.practice_work_evidence.aid_reviewed_at == Some(now) {
            return Ok(AidRound::default());
        }
        let time = u64::try_from(now).map_err(|_| "aid timestamp exhausted")?;
        let tick = self.core.physical.tick();
        let view = self.core.physical.view(tick)?;
        let person = |id| {
            self.core
                .people
                .binary_search_by_key(&id, |row| row.id)
                .ok()
                .map(|index| &self.core.people[index])
        };
        let minds: std::collections::HashMap<_, _> = owner
            .minds
            .par_iter()
            .map(|mind| (mind.person, mind))
            .collect();
        let opinions = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
        let pressure = |id, other| {
            opinions.as_ref().map_or(0, |index| {
                let (fear, obligation) = index.feelings(id, other);
                fear.saturating_add(obligation)
            })
        };
        let trust = |id, other| opinions.as_ref().map_or(0, |index| index.trust(id, other));
        let affinity = |id, other| {
            opinions
                .as_ref()
                .map_or(0, |index| index.affinity(id, other))
        };
        let rest = self.blocked_with_rest(occupied);
        let busy = rest.as_deref().unwrap_or(occupied);
        let can_decide = |id| {
            person(id).is_some_and(|row| row.health > 0 && !row.controlled)
                && busy.binary_search(&id).is_err()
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
        let mut contacts: Vec<_> = self
            .social
            .as_ref()
            .and_then(|social| {
                let clock = social.elapsed?;
                (clock.completed > 0
                    && clock.last_at() <= now
                    && now - clock.last_at() <= u128::from(clock.period_millis))
                .then_some(social.owner.events.as_slice())
            })
            .unwrap_or_default()
            .par_iter()
            .filter(|row| local(row.a, row.b))
            .map(|row| (row.a.min(row.b), row.a.max(row.b)))
            .collect();
        contacts.par_sort_unstable();
        contacts.dedup();
        let holder = |id| view.container(game_lots::Place::Person(id));
        let contains_meal = |id| {
            holder(id).is_some_and(|holder| {
                holder.goods.iter().any(|row| {
                    self.core
                        .physical
                        .goods()
                        .binary_search_by_key(&row.good, |good| good.id)
                        .ok()
                        .and_then(|i| self.core.physical.goods()[i].food.as_ref())
                        .is_some_and(|food| row.quantity >= food.portion)
                })
            })
        };
        let mut observed: Vec<_> = owner
            .minds
            .par_iter()
            .filter_map(|mind| {
                let row = person(mind.person)?;
                (can_decide(row.id)
                    && row.hunger >= mind.shortage_threshold
                    && !contains_meal(row.id))
                .then_some(Observation {
                    person: row.id,
                    case: Case::Shortage {
                        tick: time,
                        hunger: row.hunger,
                    },
                })
            })
            .collect();
        observed.par_extend(
            self.practice_work_evidence
                .aid_gifts
                .par_iter()
                .flat_map_iter(|entry| {
                    let gift = entry.gift;
                    let time =
                        u64::try_from(entry.at_millis).expect("gift precedes current review");
                    [
                        Observation {
                            person: gift.recipient,
                            case: Case::Received {
                                tick: time,
                                helper: gift.giver,
                                good: gift.good,
                                quantity: gift.quantity,
                            },
                        },
                        Observation {
                            person: gift.giver,
                            case: Case::Gave {
                                tick: time,
                                recipient: gift.recipient,
                                good: gift.good,
                                quantity: gift.quantity,
                            },
                        },
                    ]
                }),
        );
        let next = owner
            .prepare_aid_at(
                &contacts,
                &observed,
                (time, policy.get()),
                (pressure, trust, affinity),
                can_decide,
                |id, good, needed| holder(id).is_some_and(|row| row.quantity(good) >= needed),
            )
            .map_err(str::to_owned)?;
        let mut events: Vec<_> = next
            .minds
            .par_iter()
            .flat_map_iter(|mind| {
                let previous = minds[&mind.person];
                mind.authored
                    .iter()
                    .filter_map(move |row| {
                        (row.sequence > previous.sequence).then_some(AidTransition::Proposed {
                            actor: row.author,
                            other: row.recipient,
                            sequence: row.sequence,
                            expires_at_millis: row.expires,
                        })
                    })
                    .chain(mind.inbox.iter().filter_map(move |row| {
                        let terms = &row.proposal;
                        (row.decision != Decision::Pending
                            && previous.inbox.iter().any(|old| {
                                old.proposal.author == terms.author
                                    && old.proposal.sequence == terms.sequence
                                    && old.decision == Decision::Pending
                            }))
                        .then_some(AidTransition::Responded {
                            actor: mind.person,
                            other: terms.author,
                            sequence: terms.sequence,
                            decision: row.decision,
                            approved: row.approved,
                        })
                    }))
                    .chain(mind.sent_reports.iter().filter_map(move |report| {
                        (report.tick == time && !previous.sent_reports.contains(report)).then_some(
                            AidTransition::Readiness {
                                actor: report.speaker,
                                other: report.listener,
                                sequence: report.sequence,
                                claimed_ready: report.claimed_ready,
                            },
                        )
                    }))
            })
            .collect();
        let mut candidates: Vec<_> = owner
            .minds
            .par_iter()
            .filter_map(|asker| {
                let actor = person(asker.person)?;
                if !asker.ask_willing || !can_decide(actor.id) || contains_meal(actor.id) {
                    return None;
                }
                let terms = asker.authored.iter().rev().find(|row| {
                    row.expires >= time
                        && actor.hunger >= row.ask_hunger
                        && local(actor.id, row.recipient)
                        && (!asker.require_believed_ready
                            || asker.reports.iter().any(|report| {
                                report.statement.speaker == row.recipient
                                    && report.statement.sequence == row.sequence
                                    && report.statement.claimed_ready
                                    && report.belief == game_practices::Belief::Believes
                            }))
                })?;
                let giver = minds.get(&terms.recipient)?;
                if !can_decide(giver.person) {
                    return None;
                }
                let pressured = giver
                    .pressure_threshold
                    .is_some_and(|limit| pressure(giver.person, actor.id) >= limit);
                let adopted = giver.inbox.iter().any(|item| {
                    item.decision == Decision::Adopted
                        && item.proposal.author == actor.id
                        && item.proposal.sequence == terms.sequence
                });
                if !(pressured || (giver.willing && adopted)) {
                    return None;
                }
                let needed = terms.quantity.checked_add(terms.reserve)?;
                if holder(giver.person).is_none_or(|row| row.quantity(terms.good) < needed) {
                    return None;
                }
                let score = giver
                    .proposal_affinity_weight
                    .saturating_mul(i64::from(affinity(giver.person, actor.id)));
                Some((
                    giver.person,
                    Reverse(score),
                    actor.id,
                    terms.good,
                    terms.quantity,
                ))
            })
            .collect();
        candidates.par_sort_unstable();
        let chosen: Vec<_> = candidates
            .par_chunk_by(|a, b| a.0 == b.0)
            .map(|group| {
                let (giver, _, recipient, good, quantity) = group[0];
                AidGift {
                    giver,
                    recipient,
                    good,
                    quantity,
                }
            })
            .collect();
        let actions: Vec<_> = chosen
            .par_iter()
            .enumerate()
            .map(|(i, row)| {
                let id = i as u64 + 1;
                game_lots::Transaction {
                    id,
                    creations: Vec::new(),
                    movements: vec![game_lots::Movement {
                        id,
                        from: game_lots::Place::Person(row.giver),
                        to: Some(game_lots::Place::Person(row.recipient)),
                        good: row.good,
                        quantity: row.quantity,
                        batch: None,
                        item: None,
                    }],
                }
            })
            .collect();
        let accepted = if actions.is_empty() {
            Vec::new()
        } else {
            let custody = self.core.physical.prepare_interval_transfer(
                &actions,
                self.core.seed ^ self.core.decision_time_key(),
            )?;
            let rows: Vec<_> = custody
                .transactions()
                .par_iter()
                .filter(|row| row.accepted)
                .map(|row| chosen[(row.id - 1) as usize])
                .collect();
            self.core.physical.validate_interval_consumption(&custody)?;
            self.core.physical.commit_interval_consumption(custody)?;
            rows
        };
        self.giving.as_mut().expect("prepared aid owner").practices = Some(next);
        self.practice_work_evidence.aid_gifts.clear();
        self.practice_work_evidence.aid_reviewed_at = Some(now);
        if !accepted.is_empty() {
            self.observe_elapsed_work(&[], &[], &[], &accepted);
        }
        self.record_aid_gifts(accepted.iter().copied());
        let mut actors: Vec<_> = chosen
            .par_iter()
            .flat_map_iter(|gift| [gift.giver, gift.recipient])
            .collect();
        actors.par_sort_unstable();
        actors.dedup();
        events.extend(
            accepted
                .into_iter()
                .map(|gift| AidTransition::Gift { gift }),
        );
        Ok(AidRound { actors, events })
    }
}
