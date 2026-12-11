//! Personal responses to a missing component in a work goal.
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Investigation {
    pub people: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manuals: Vec<Manual>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attempts: Vec<Option<Attempt>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    #[serde(default)]
    pub idle: i64,
    pub ask: Option<QuestionPreference>,
    pub consult: Option<i64>,
    pub reconsider: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionPreference {
    pub peer: u64,
    pub value: i64,
    pub lifetime_millis: std::num::NonZeroU64,
}

/// The readable contents of a physical text and the technique it explains.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manual {
    pub text: String,
    pub recipe: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Ask(QuestionPreference),
    Consult(u64),
    Reconsider,
}

impl Preference {
    pub fn choose(self, peer_present: bool, manual: Option<u64>) -> Option<Choice> {
        [
            self.ask
                .filter(|_| peer_present)
                .map(|p| (p.value, Choice::Ask(p))),
            self.consult
                .zip(manual)
                .map(|(value, item)| (value, Choice::Consult(item))),
            self.reconsider.map(|value| (value, Choice::Reconsider)),
        ]
        .into_iter()
        .flatten()
        .filter(|(value, _)| *value > self.idle)
        .max_by_key(|(value, _)| *value)
        .map(|(_, choice)| choice)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub goal: u32,
    pub component: u32,
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    Asked {
        peer: u64,
        at_millis: u128,
        expires_at: u128,
    },
    Unanswered,
    Learned {
        evidence: Evidence,
        plan: Technique,
    },
    Reconsidered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Evidence {
    Advice { peer: u64 },
    Text { item: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Technique {
    pub recipe: u32,
    /// The technique produces the desired item instead of the missing input.
    pub substitutes: bool,
}

impl Technique {
    pub fn for_component(
        goal: &game_production_model::Recipe,
        candidate: &game_production_model::Recipe,
        component: u32,
    ) -> Option<Self> {
        if candidate.id == goal.id || candidate.inputs.iter().any(|input| input.good == component) {
            return None;
        }
        let substitutes = !goal.outputs.is_empty()
            && goal.outputs.iter().all(|needed| {
                candidate
                    .outputs
                    .iter()
                    .any(|output| output.good == needed.good && output.quantity >= needed.quantity)
            });
        (substitutes
            || candidate
                .outputs
                .iter()
                .any(|output| output.good == component))
        .then_some(Self {
            recipe: candidate.id,
            substitutes,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub person: u64,
    pub at_millis: u128,
    pub attempt: Attempt,
}

impl Investigation {
    pub(crate) fn validate(
        &self,
        people: &HashSet<u64>,
        recipes: &HashSet<u32>,
        goals: &[(u64, u32)],
    ) -> Result<(), &'static str> {
        if self.people.windows(2).any(|w| w[0].person >= w[1].person)
            || self.people.iter().any(|policy| {
                !people.contains(&policy.person)
                    || policy
                        .ask
                        .is_some_and(|ask| ask.peer == policy.person || !people.contains(&ask.peer))
            })
            || self
                .manuals
                .iter()
                .any(|manual| manual.text.trim().is_empty() || !recipes.contains(&manual.recipe))
            || self
                .manuals
                .windows(2)
                .any(|w| (&w[0].text, w[0].recipe) >= (&w[1].text, w[1].recipe))
            || (!self.attempts.is_empty() && self.attempts.len() != self.people.len())
            || self
                .people
                .iter()
                .zip(&self.attempts)
                .any(|(preference, attempt)| {
                    let Some(attempt) = attempt else { return false };
                    let person = preference.person;
                    self.people
                        .binary_search_by_key(&person, |row| row.person)
                        .is_err()
                        || goals.binary_search(&(person, attempt.goal)).is_err()
                        || attempt.component == 0
                        || match attempt.outcome {
                            Outcome::Asked {
                                peer,
                                at_millis,
                                expires_at,
                            } => {
                                peer == person || !people.contains(&peer) || at_millis >= expires_at
                            }
                            Outcome::Learned { evidence, plan } => {
                                !recipes.contains(&plan.recipe)
                                    || plan.recipe == attempt.goal
                                    || match evidence {
                                        Evidence::Advice { peer } => {
                                            peer == person || !people.contains(&peer)
                                        }
                                        Evidence::Text { item } => item == 0,
                                    }
                            }
                            Outcome::Unanswered | Outcome::Reconsidered => false,
                        }
                })
        {
            return Err("invalid craft investigation state");
        }
        Ok(())
    }

    pub fn validate_obstacles(
        &self,
        recipes: &[game_production_model::Recipe],
        now: u128,
    ) -> Result<(), &'static str> {
        let recipe = |id| {
            recipes
                .binary_search_by_key(&id, |row| row.id)
                .ok()
                .map(|index| &recipes[index])
        };
        if self.attempts.iter().flatten().any(|attempt| {
            recipe(attempt.goal).is_none_or(|goal| {
                !goal
                    .inputs
                    .iter()
                    .any(|input| input.good == attempt.component)
                    || match attempt.outcome {
                        Outcome::Asked { at_millis, .. } => at_millis > now,
                        Outcome::Learned { plan, .. } => recipe(plan.recipe).is_none_or(|chosen| {
                            Technique::for_component(goal, chosen, attempt.component) != Some(plan)
                        }),
                        Outcome::Unanswered | Outcome::Reconsidered => false,
                    }
            })
        }) {
            return Err("craft investigation does not match the observed component");
        }
        Ok(())
    }

    pub fn new(people: Vec<Preference>, manuals: Vec<Manual>) -> Self {
        Self {
            people,
            manuals,
            attempts: Vec::new(),
        }
    }

    pub fn latest(&self, person: u64) -> Option<Attempt> {
        let slot = self
            .people
            .binary_search_by_key(&person, |row| row.person)
            .ok()?;
        self.attempts.get(slot).copied().flatten()
    }

    pub fn attempt(&self, person: u64, goal: u32) -> Option<Attempt> {
        self.latest(person).filter(|row| row.goal == goal)
    }

    /// Publish one decided event per investigator, ordered by person.
    pub fn publish(&mut self, events: &[Event]) {
        if events.is_empty() {
            return;
        }
        if self.attempts.is_empty() {
            self.attempts.resize(self.people.len(), None);
        }
        if events.len() <= 32 {
            for event in events {
                let slot = self
                    .people
                    .binary_search_by_key(&event.person, |row| row.person)
                    .expect("known investigator");
                self.attempts[slot] = Some(event.attempt);
            }
        } else {
            self.attempts
                .par_iter_mut()
                .zip(&self.people)
                .for_each(|(attempt, policy)| {
                    if let Ok(index) = events.binary_search_by_key(&policy.person, |row| row.person)
                    {
                        *attempt = Some(events[index].attempt);
                    }
                });
        }
    }

    pub fn technique(&self, person: u64, goal: u32) -> Option<Technique> {
        let Outcome::Learned { plan, .. } = self.attempt(person, goal)?.outcome else {
            return None;
        };
        Some(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_question_round_trips_its_elapsed_timestamps() {
        for at_millis in [900_000, u128::from(u64::MAX) + 1] {
            let attempt = Attempt {
                goal: 4,
                component: 2,
                outcome: Outcome::Asked {
                    peer: 9,
                    at_millis,
                    expires_at: at_millis + 500,
                },
            };
            let saved = serde_json::to_vec(&attempt).unwrap();
            assert_eq!(serde_json::from_slice::<Attempt>(&saved).unwrap(), attempt);
        }
    }

    #[test]
    fn the_same_opportunity_can_prompt_a_question_reading_or_leaving() {
        let ask = QuestionPreference {
            peer: 9,
            value: 10,
            lifetime_millis: 500.try_into().unwrap(),
        };
        let mut person = Preference {
            person: 1,
            idle: 0,
            ask: Some(ask),
            consult: Some(7),
            reconsider: Some(2),
        };
        assert_eq!(person.choose(true, Some(13)), Some(Choice::Ask(ask)));
        assert_eq!(person.choose(false, Some(13)), Some(Choice::Consult(13)));
        assert_eq!(person.choose(false, None), Some(Choice::Reconsider));
        person.reconsider = Some(11);
        assert_eq!(person.choose(true, Some(13)), Some(Choice::Reconsider));
        person.idle = 12;
        assert_eq!(person.choose(true, Some(13)), None);
    }
}
