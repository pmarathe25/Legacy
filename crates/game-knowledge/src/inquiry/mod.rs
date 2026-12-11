//! A character compares only evidence they have personally retained.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Topic {
    pub subject: u64,
    pub property: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    Quantity(i64),
    Category(u32),
    Present(bool),
}

impl Value {
    fn difference(self, other: Self) -> Option<u64> {
        match (self, other) {
            (Self::Quantity(a), Self::Quantity(b)) => Some(a.abs_diff(b)),
            (Self::Category(a), Self::Category(b)) => Some(u64::from(a != b)),
            (Self::Present(a), Self::Present(b)) => Some(u64::from(a != b)),
            _ => None,
        }
    }
}

/// A description of the conditions in which an individual noticed a value.
/// Observation adapters supply an identifier from the physical owner's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub location: u64,
    pub setting: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub topic: Topic,
    pub condition: Condition,
    pub value: Value,
    pub witness: u64,
    pub observed_at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub topic: Topic,
    pub condition: Option<Condition>,
    pub value: Value,
    pub source: Option<Source>,
    pub speaker: u64,
    pub received_at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub witness: u64,
    pub observed_at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub asker: u64,
    pub respondent: u64,
    pub topic: Topic,
    pub condition: Option<Condition>,
    pub asked_at_millis: u128,
    pub expires_at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Declined,
    Stated(Claim),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerPreference {
    pub willing: bool,
    pub pressure_threshold: Option<std::num::NonZeroU64>,
    pub decline_aloud: bool,
    pub misstate: Option<Value>,
}

impl AnswerPreference {
    /// Called only for a question the respondent was able to hear again.
    pub fn decide(
        self,
        question: Question,
        respondent: u64,
        observations: &[Observation],
        pressure: u64,
        now: u128,
    ) -> Option<Reply> {
        if question.respondent != respondent
            || question.asker == respondent
            || now <= question.asked_at_millis
            || now >= question.expires_at_millis
        {
            return None;
        }
        let willing = self.willing
            || self
                .pressure_threshold
                .is_some_and(|limit| pressure >= limit.get());
        if !willing {
            return self.decline_aloud.then_some(Reply::Declined);
        }
        let available = observations
            .iter()
            .copied()
            .filter(|evidence| {
                evidence.witness == respondent
                    && evidence.topic == question.topic
                    && question
                        .condition
                        .is_none_or(|condition| condition == evidence.condition)
                    && evidence.observed_at_millis <= now
            })
            .max_by_key(|evidence| (evidence.observed_at_millis, evidence.condition));
        let value = self
            .misstate
            .or_else(|| available.map(|evidence| evidence.value))?;
        Some(Reply::Stated(Claim {
            topic: question.topic,
            condition: question
                .condition
                .or_else(|| available.map(|row| row.condition)),
            value,
            source: available.map(|row| Source {
                witness: row.witness,
                observed_at_millis: row.observed_at_millis,
            }),
            speaker: respondent,
            received_at_millis: now,
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contrast {
    pub earlier: Observation,
    pub latest: Observation,
    pub difference: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attention {
    pub minimum_difference: u64,
    pub relevance: i64,
    pub curiosity_per_unit: i32,
    pub minimum_value: i64,
    pub memory_millis: u64,
}

impl Attention {
    /// The same discrepancy can be worth investigating to one person and
    /// unimportant to another. A comparison is a prompt, not a causal result.
    pub fn consider(
        self,
        person: u64,
        observations: &[Observation],
        latest: Observation,
        now: u128,
    ) -> Option<Contrast> {
        if latest.witness != person || latest.observed_at_millis > now {
            return None;
        }
        observations
            .iter()
            .filter_map(|&earlier| {
                if earlier.topic != latest.topic
                    || earlier.witness != person
                    || earlier.condition == latest.condition
                    || earlier.observed_at_millis >= latest.observed_at_millis
                    || now - earlier.observed_at_millis > u128::from(self.memory_millis)
                {
                    return None;
                }
                let difference = earlier.value.difference(latest.value)?;
                if difference == 0 || difference < self.minimum_difference {
                    return None;
                }
                let value = i128::from(self.relevance)
                    + i128::from(difference) * i128::from(self.curiosity_per_unit);
                (value > i128::from(self.minimum_value)).then_some((
                    (value, earlier.observed_at_millis, earlier.condition),
                    Contrast {
                        earlier,
                        latest,
                        difference,
                    },
                ))
            })
            .max_by_key(|&(rank, _)| rank)
            .map(|(_, contrast)| contrast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observed(setting: u32, value: Value, when: u128, witness: u64) -> Observation {
        Observation {
            topic: Topic {
                subject: 1,
                property: 3,
            },
            condition: Condition {
                location: 6,
                setting,
            },
            value,
            witness,
            observed_at_millis: when,
        }
    }

    fn curious() -> Attention {
        Attention {
            minimum_difference: 2,
            relevance: 0,
            curiosity_per_unit: 3,
            minimum_value: 8,
            memory_millis: 1000,
        }
    }

    #[test]
    fn a_person_finds_a_comparable_contrast_in_their_own_evidence() {
        let before = observed(1, Value::Quantity(9), 20, 1);
        let after = observed(2, Value::Quantity(3), 30, 1);
        let recent_report = observed(4, Value::Quantity(30), 28, 2);
        let unrelated = Observation {
            topic: Topic {
                subject: 2,
                property: 3,
            },
            ..before
        };
        let old = observed(8, Value::Quantity(100), 10, 1);
        let evidence = [recent_report, unrelated, old, before];
        let attention = Attention {
            memory_millis: 15,
            ..curious()
        };

        assert_eq!(
            attention.consider(1, &evidence, after, 30),
            Some(Contrast {
                earlier: before,
                latest: after,
                difference: 6
            })
        );
        let indifferent = Attention {
            minimum_value: 20,
            ..attention
        };
        assert!(indifferent.consider(1, &evidence, after, 30).is_none());
    }

    #[test]
    fn a_respondent_can_share_decline_or_make_a_claim_without_evidence() {
        let seen = observed(1, Value::Quantity(9), 20, 2);
        let question = Question {
            asker: 1,
            respondent: 2,
            topic: seen.topic,
            condition: Some(seen.condition),
            asked_at_millis: 21,
            expires_at_millis: 50,
        };
        let reserved = AnswerPreference {
            willing: false,
            pressure_threshold: std::num::NonZeroU64::new(4),
            decline_aloud: false,
            misstate: None,
        };
        assert_eq!(reserved.decide(question, 2, &[seen], 0, 30), None);
        let says_no = AnswerPreference {
            decline_aloud: true,
            ..reserved
        };
        assert_eq!(
            says_no.decide(question, 2, &[seen], 0, 30),
            Some(Reply::Declined)
        );
        assert_eq!(
            reserved.decide(question, 2, &[seen], 4, 30),
            Some(Reply::Stated(Claim {
                topic: seen.topic,
                condition: Some(seen.condition),
                value: seen.value,
                source: Some(Source {
                    witness: 2,
                    observed_at_millis: 20
                }),
                speaker: 2,
                received_at_millis: 30,
            }))
        );
        let liar = AnswerPreference {
            willing: true,
            misstate: Some(Value::Quantity(100)),
            ..reserved
        };
        assert!(matches!(
            liar.decide(question, 2, &[], 0, 30),
            Some(Reply::Stated(Claim {
                value: Value::Quantity(100),
                source: None,
                ..
            }))
        ));
        assert_eq!(liar.decide(question, 2, &[], 0, 50), None);
    }

    #[test]
    fn choices_can_turn_on_categorical_observations() {
        let before = observed(1, Value::Category(4), 20, 1);
        let after = observed(2, Value::Category(5), 30, 1);
        let attentive = Attention {
            minimum_difference: 1,
            relevance: 6,
            ..curious()
        };
        assert_eq!(
            attentive
                .consider(1, &[before], after, 30)
                .unwrap()
                .difference,
            1
        );
    }
}

pub mod book;
