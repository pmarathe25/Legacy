//! Turn personally heard recommendations into independent physical attempts.
use super::*;
use game_economy_taking::restitution::Recommendation;
use std::{cmp::Reverse, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestitutionOutcome {
    Recommended,
    Paid,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestitutionEvent {
    pub actor: u64,
    pub at_millis: u128,
    pub recommendation: Recommendation,
    pub outcome: RestitutionOutcome,
}

impl CoreHost {
    pub(super) fn stage_restitution_recommendations(
        &self,
        owner: &mut game_economy_taking::Taking,
        previous: &game_economy_taking::Taking,
        contacts: &[(u64, u64)],
    ) -> Vec<RestitutionEvent> {
        let now = self.core.simulated_millis();
        let proposals =
            previous
                .restitution
                .recommendations(&previous.complaints, contacts, now, &|speaker| {
                    self.restitution_person(speaker)
                        .is_some_and(|person| !person.controlled)
                });
        proposals
            .into_iter()
            .filter_map(|recommendation| {
                owner
                    .restitution
                    .record(recommendation)
                    .then_some(RestitutionEvent {
                        actor: recommendation.speaker,
                        at_millis: now,
                        recommendation,
                        outcome: RestitutionOutcome::Recommended,
                    })
            })
            .collect()
    }

    /// Express a personal recommendation based on an inquiry this person considered.
    pub fn recommend_controlled_restitution(
        &mut self,
        speaker: u64,
        lifetime_millis: NonZeroU64,
    ) -> Result<RestitutionEvent, String> {
        self.controlled_person(speaker)?;
        let now = self.core.simulated_millis();
        let owner = self
            .taking
            .as_ref()
            .ok_or("personal inquiries are disabled")?;
        let recommendation = owner
            .complaints
            .iter()
            .find(|case| case.recipient == speaker)
            .and_then(|case| Recommendation::new(case, now, lifetime_millis))
            .ok_or("no current assessment of a reported transfer")?;
        if !self.restitution_reachable(speaker, recommendation.payer) {
            return Err("the person has to be within speaking reach".into());
        }
        let owner = self.taking.as_mut().expect("personal inquiries checked");
        if !owner.restitution.record(recommendation) {
            return Err("the person has already heard this recommendation".into());
        }
        Ok(RestitutionEvent {
            actor: speaker,
            at_millis: now,
            recommendation,
            outcome: RestitutionOutcome::Recommended,
        })
    }

    /// Inspect recommendations this controlled respondent actually heard.
    pub fn controlled_restitution_requests(
        &self,
        actor: u64,
    ) -> Result<Vec<Recommendation>, String> {
        self.controlled_person(actor)?;
        Ok(self
            .taking
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.restitution.heard_by(actor).to_vec()))
    }

    /// A respondent chooses to transfer their own goods. An existing recommendation
    /// has no effect unless this physical action succeeds.
    pub fn pay_controlled_restitution(
        &mut self,
        actor: u64,
        speaker: u64,
    ) -> Result<RestitutionEvent, String> {
        self.controlled_person(actor)?;
        let now = self.core.simulated_millis();
        let recommendation = self
            .taking
            .iter()
            .flat_map(|owner| owner.restitution.heard_by(actor))
            .find(|row| row.speaker == speaker && row.can_respond(now))
            .ok_or("no heard recommendation available to answer")?;
        if !self.restitution_reachable(actor, recommendation.payee) {
            return Err("the recipient is outside physical reach".into());
        }
        self.settle_restitution(&[*recommendation])?
            .into_iter()
            .next()
            .ok_or_else(|| "missing restitution result".into())
    }

    pub(super) fn review_restitution(
        &mut self,
        occupied: &[u64],
    ) -> Result<Vec<RestitutionEvent>, String> {
        let Some(owner) = self
            .taking
            .as_ref()
            .map(|owner| &owner.restitution)
            .filter(|owner| !owner.respond.is_empty() && !owner.heard.is_empty())
        else {
            return Ok(Vec::new());
        };
        let now = self.core.simulated_millis();
        let feelings = self
            .opinions
            .as_ref()
            .filter(|_| {
                owner.respond.par_iter().any(|preference| {
                    preference.trust_weight != 0
                        || preference.fear_weight != 0
                        || preference.obligation_weight != 0
                })
            })
            .map(game_opinions::Opinions::ordered_index);
        let mut candidates: Vec<_> = owner
            .heard
            .par_iter()
            .filter_map(|&row| {
                let preference = owner.response(row.payer)?;
                if !row.can_respond(now)
                    || occupied.binary_search(&row.payer).is_ok()
                    || !self.restitution_reachable(row.payer, row.payee)
                    || self
                        .restitution_person(row.payer)
                        .is_none_or(|person| person.controlled)
                {
                    return None;
                }
                let (trust, fear, obligation) = feelings.as_ref().map_or((0, 0, 0), |index| {
                    let (fear, obligation) = index.feelings(row.payer, row.speaker);
                    (index.trust(row.payer, row.speaker), fear, obligation)
                });
                let value = preference.value(trust, fear, obligation);
                (value > 0).then_some((row, value))
            })
            .collect();
        candidates
            .par_sort_unstable_by_key(|(row, value)| (row.payer, Reverse(*value), row.speaker));
        let chosen: Vec<_> = candidates
            .par_chunk_by(|a, b| a.0.payer == b.0.payer)
            .map(|group| group[0].0)
            .collect();
        self.settle_restitution(&chosen)
    }

    fn settle_restitution(
        &mut self,
        chosen: &[Recommendation],
    ) -> Result<Vec<RestitutionEvent>, String> {
        if chosen.is_empty() {
            return Ok(Vec::new());
        }
        let now = self.core.simulated_millis();
        let moves: Vec<_> = chosen
            .par_iter()
            .map(|row| game_lots::Transaction {
                id: row.payer,
                movements: vec![game_lots::Movement {
                    id: row.payer,
                    from: game_lots::Place::Person(row.payer),
                    to: Some(game_lots::Place::Person(row.payee)),
                    good: row.good,
                    quantity: row.quantity,
                    batch: None,
                    item: None,
                }],
                creations: Vec::new(),
            })
            .collect();
        let draft = self
            .core
            .physical
            .prepare_interval_transfer(&moves, self.core.seed ^ self.core.decision_time_key())?;
        let receipts = draft.transactions().to_vec();
        self.core.physical.commit_interval_consumption(draft)?;
        let events: Vec<_> = chosen
            .par_iter()
            .map(|&recommendation| {
                let mut recommendation = recommendation;
                let accepted = receipts
                    .binary_search_by_key(&recommendation.payer, |row| row.id)
                    .is_ok_and(|index| receipts[index].accepted);
                let outcome = if accepted {
                    recommendation.paid_at_millis = Some(now);
                    RestitutionOutcome::Paid
                } else {
                    RestitutionOutcome::Unavailable
                };
                RestitutionEvent {
                    actor: recommendation.payer,
                    at_millis: now,
                    recommendation,
                    outcome,
                }
            })
            .collect();
        let paid: Vec<_> = events
            .par_iter()
            .filter(|event| event.outcome == RestitutionOutcome::Paid)
            .map(|event| (event.recommendation.payer, event.recommendation.speaker))
            .collect();
        let owner = self.taking.as_mut().expect("choice originates from taking");
        owner.restitution.record_payments(&paid, now);
        Ok(events)
    }

    fn restitution_person(&self, person: u64) -> Option<&game_economy_person::Person> {
        let index = self
            .core
            .people
            .binary_search_by_key(&person, |row| row.id)
            .ok()?;
        Some(&self.core.people[index])
    }

    fn restitution_reachable(&self, a: u64, b: u64) -> bool {
        self.restitution_person(a)
            .zip(self.restitution_person(b))
            .is_some_and(|(a, b)| {
                a.health != 0
                    && b.health != 0
                    && self.same_local_endpoint(a.id, b.id)
                    && game_economy_person::travel::Colocation::new(self.core.travel.as_ref())
                        .region((a.id, a.region), (b.id, b.region))
                        .is_some()
            })
    }
}
