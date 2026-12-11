//! Independent personal questions and their retained evidence.
use super::{
    AnswerPreference, Attention, Claim, Condition, Contrast, Observation, Question, Reply, Topic,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Initiative {
    pub attention: Attention,
    pub question_millis: NonZeroU64,
    pub retry_millis: NonZeroU64,
    pub interest: Option<Interest>,
    pub value: i64,
    pub idle: i64,
    pub acquaintance: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interest {
    pub topic: Topic,
    pub condition: Option<Condition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reception {
    pub willing: bool,
    pub minimum_trust: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notebook {
    pub person: u64,
    pub capacity: usize,
    pub inquiry: Option<Initiative>,
    pub answering: Option<AnswerPreference>,
    pub reception: Option<Reception>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub observations: Vec<Observation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<Claim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contrast: Option<Contrast>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Question>,
    #[serde(default)]
    pub next_question_at: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Asked,
    Declined,
    Stated { claim: Claim, retained: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub at_millis: u128,
    pub question: Question,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Notebooks(pub Vec<Notebook>);

impl Notebook {
    fn publish(&mut self, event: Event) {
        if event.outcome == Outcome::Asked {
            self.pending = Some(event.question);
            self.contrast = None;
            if let Some(initiative) = self.inquiry {
                self.next_question_at = event
                    .at_millis
                    .saturating_add(u128::from(initiative.retry_millis.get()));
            }
        } else {
            self.pending = None;
            if let Outcome::Stated {
                claim,
                retained: true,
            } = event.outcome
            {
                if self.claims.len() == self.capacity {
                    self.claims.remove(0);
                }
                self.claims.push(claim);
            }
        }
    }

    fn notice(&mut self, observation: Observation) {
        let now = observation.observed_at_millis;
        if let Some(initiative) = self.inquiry
            && let Some(contrast) =
                initiative
                    .attention
                    .consider(self.person, &self.observations, observation, now)
        {
            self.contrast = Some(contrast);
        }
        if self.observations.len() == self.capacity {
            self.observations.remove(0);
        }
        self.observations.push(observation);
    }
}

impl Notebooks {
    pub fn tracks(&self, person: u64) -> bool {
        self.slot(person).is_some()
    }

    fn slot(&self, person: u64) -> Option<usize> {
        self.0.binary_search_by_key(&person, |row| row.person).ok()
    }

    fn notebook(&self, person: u64) -> Option<&Notebook> {
        self.slot(person).map(|slot| &self.0[slot])
    }

    pub fn validate(&self, people: &HashSet<u64>, now: u128) -> bool {
        self.0
            .par_windows(2)
            .all(|pair| pair[0].person < pair[1].person)
            && self.0.par_iter().all(|row| {
                people.contains(&row.person)
                    && (1..=64).contains(&row.capacity)
                    && row.observations.len() <= row.capacity
                    && row.claims.len() <= row.capacity
                    && row
                        .observations
                        .iter()
                        .all(|item| item.witness == row.person && item.observed_at_millis <= now)
                    && row.claims.iter().all(|item| {
                        item.received_at_millis <= now
                            && item.speaker != row.person
                            && people.contains(&item.speaker)
                            && item.source.is_none_or(|source| {
                                source.observed_at_millis <= item.received_at_millis
                                    && people.contains(&source.witness)
                            })
                    })
                    && row.contrast.is_none_or(|contrast| {
                        contrast.earlier.witness == row.person
                            && contrast.latest.witness == row.person
                            && contrast.earlier.observed_at_millis
                                < contrast.latest.observed_at_millis
                            && contrast.latest.observed_at_millis <= now
                            && contrast.earlier.topic == contrast.latest.topic
                            && contrast.earlier.condition != contrast.latest.condition
                            && contrast.difference > 0
                    })
                    && row.pending.is_none_or(|question| {
                        question.asker == row.person
                            && question.respondent != row.person
                            && people.contains(&question.respondent)
                            && question.asked_at_millis <= now
                            && question.asked_at_millis < question.expires_at_millis
                    })
            })
    }

    /// Observations from the physical owner arrive in witness order.
    pub fn observe(&mut self, observations: &[Observation]) {
        if observations.len() <= 32 {
            for &observation in observations {
                if let Some(slot) = self.slot(observation.witness) {
                    self.0[slot].notice(observation);
                }
            }
            return;
        }
        self.0.par_iter_mut().for_each(|row| {
            let start = observations.partition_point(|item| item.witness < row.person);
            let end = observations.partition_point(|item| item.witness <= row.person);
            for &observation in &observations[start..end] {
                row.notice(observation);
            }
        });
    }

    /// Process an actual contact. Each incoming event updates only its asker.
    /// Callers can evaluate explanatory language before presenting a contact.
    pub fn converse(
        &mut self,
        contacts: &[(u64, u64)],
        now: u128,
        can_speak: impl Fn(u64, u64, Topic) -> bool + Sync,
        pressure: impl Fn(u64, u64) -> u64 + Sync,
        trust: impl Fn(u64, u64) -> i32 + Sync,
    ) -> Vec<Event> {
        if contacts.is_empty() || self.0.is_empty() {
            return Vec::new();
        }
        let mut proposals: Vec<_> = contacts
            .par_iter()
            .flat_map_iter(|&(a, b)| [(a, b), (b, a)])
            .filter_map(|(asker, respondent)| {
                let mind = self.notebook(asker)?;
                if let Some(question) = mind.pending.filter(|row| row.expires_at_millis > now) {
                    if respondent != question.respondent
                        || !can_speak(respondent, asker, question.topic)
                    {
                        return None;
                    }
                    let peer = self.notebook(respondent)?;
                    let reply = peer.answering?.decide(
                        question,
                        respondent,
                        &peer.observations,
                        pressure(respondent, asker),
                        now,
                    )?;
                    let outcome = match reply {
                        Reply::Declined => Outcome::Declined,
                        Reply::Stated(claim) => {
                            let retained = mind.reception.is_some_and(|policy| {
                                policy.willing
                                    && policy
                                        .minimum_trust
                                        .is_none_or(|limit| trust(asker, respondent) >= limit)
                            });
                            Outcome::Stated { claim, retained }
                        }
                    };
                    Some(Event {
                        at_millis: now,
                        question,
                        outcome,
                    })
                } else {
                    let initiative = mind.inquiry?;
                    if initiative.value <= initiative.idle
                        || now < mind.next_question_at
                        || initiative.acquaintance.is_some_and(|id| id != respondent)
                    {
                        return None;
                    }
                    let interest = mind
                        .contrast
                        .filter(|contrast| {
                            now.saturating_sub(contrast.latest.observed_at_millis)
                                <= u128::from(initiative.attention.memory_millis)
                        })
                        .map(|contrast| Interest {
                            topic: contrast.latest.topic,
                            condition: Some(contrast.latest.condition),
                        })
                        .or(initiative.interest)?;
                    if !can_speak(asker, respondent, interest.topic) {
                        return None;
                    }
                    let question = Question {
                        asker,
                        respondent,
                        topic: interest.topic,
                        condition: interest.condition,
                        asked_at_millis: now,
                        expires_at_millis: now
                            .checked_add(u128::from(initiative.question_millis.get()))?,
                    };
                    Some(Event {
                        at_millis: now,
                        question,
                        outcome: Outcome::Asked,
                    })
                }
            })
            .collect();
        proposals.par_sort_unstable_by_key(|row| (row.question.asker, row.question.respondent));
        proposals.dedup_by_key(|row| row.question.asker);
        if proposals.len() <= 32 {
            for &event in &proposals {
                let slot = self
                    .slot(event.question.asker)
                    .expect("prepared question owner");
                self.0[slot].publish(event);
            }
        } else {
            self.0.par_iter_mut().for_each(|mind| {
                if let Ok(index) =
                    proposals.binary_search_by_key(&mind.person, |event| event.question.asker)
                {
                    mind.publish(proposals[index]);
                }
            });
        }
        proposals
    }
}

#[cfg(test)]
mod tests {
    use super::super::Value;
    use super::*;

    fn make_notebook(person: u64) -> Notebook {
        Notebook {
            person,
            capacity: 4,
            inquiry: None,
            answering: None,
            reception: None,
            observations: vec![],
            claims: vec![],
            contrast: None,
            pending: None,
            next_question_at: 0,
        }
    }

    #[test]
    fn a_question_from_a_personal_contrast_survives_a_save_and_can_be_doubted() {
        let run = |workers, trust, reload| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut asker = make_notebook(1);
                    asker.inquiry = Some(Initiative {
                        attention: Attention {
                            minimum_difference: 2,
                            relevance: 0,
                            curiosity_per_unit: 3,
                            minimum_value: 8,
                            memory_millis: 1000,
                        },
                        question_millis: NonZeroU64::new(100).unwrap(),
                        retry_millis: NonZeroU64::new(200).unwrap(),
                        interest: None,
                        value: 10,
                        idle: 0,
                        acquaintance: Some(2),
                    });
                    asker.reception = Some(Reception { willing: true, minimum_trust: Some(0) });
                    let mut adviser = make_notebook(2);
                    adviser.answering = Some(AnswerPreference {
                        willing: false,
                        pressure_threshold: NonZeroU64::new(3),
                        decline_aloud: false,
                        misstate: Some(Value::Quantity(2)),
                    });
                    let mut world = Notebooks(vec![asker, adviser]);
                    let first = Observation {
                        topic: Topic { subject: 8, property: 1 },
                        condition: Condition { location: 11, setting: 0 },
                        value: Value::Quantity(20),
                        witness: 1,
                        observed_at_millis: 10,
                    };
                    let next = Observation {
                        condition: Condition { location: 12, setting: 0 },
                        value: Value::Quantity(5),
                        observed_at_millis: 20,
                        ..first
                    };
                    let adviser = Observation {
                        witness: 2,
                        observed_at_millis: 15,
                        ..next
                    };

                    world.observe(&[first, next, adviser]);
                    let contacts = [(1, 2)];
                    let mut events = world.converse(&contacts, 21, |_, _, _| true, |_, _| 0, |_, _| trust);
                    assert_eq!(events.len(), 1);
                    assert_eq!(events[0].outcome, Outcome::Asked);
                    assert!(world.validate(&[1, 2].into(), 21));
                    if reload {
                        world = serde_json::from_slice(&serde_json::to_vec(&world).unwrap()).unwrap();
                    }
                    assert!(world.converse(&contacts, 22, |_, _, _| true, |_, _| 0, |_, _| trust).is_empty());
                    events.extend(world.converse(&contacts, 31, |_, _, _| true, |_, _| 4, |_, _| trust));
                    assert!(matches!(events[1].outcome, Outcome::Stated { retained, .. } if retained == (trust >= 0)));
                    assert_eq!(world.0[0].observations, [first, next]);
                    assert_eq!(world.0[1].observations, [adviser]);
                    assert_eq!(world.0[0].claims.len(), usize::from(trust >= 0));
                    if let Some(claim) = world.0[0].claims.first() {
                        assert_eq!(claim.value, Value::Quantity(2));
                        assert_eq!(claim.source.unwrap().observed_at_millis, 15);
                    }
                    (world, events)
                })
        };

        assert_eq!(run(1, 3, false), run(6, 3, true));
        run(4, -5, true);
    }
}
