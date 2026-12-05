//! A listener's private weights for advice they have heard.
use game_opinions::Index;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_NAMED_SPEAKERS: usize = 32;

fn default_weight() -> i32 {
    1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeakerWeight {
    pub speaker: u64,
    pub weight: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consultation {
    #[serde(default = "default_weight")]
    pub default_weight: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speakers: Vec<SpeakerWeight>,
    #[serde(default)]
    pub trust_weight: i32,
    #[serde(default)]
    pub affinity_weight: i32,
    #[serde(default)]
    pub fear_weight: i32,
    #[serde(default)]
    pub obligation_weight: i32,
}

impl Default for Consultation {
    fn default() -> Self {
        Self {
            default_weight: default_weight(),
            speakers: Vec::new(),
            trust_weight: 0,
            affinity_weight: 0,
            fear_weight: 0,
            obligation_weight: 0,
        }
    }
}

impl Consultation {
    pub(super) fn set_speaker_weight(
        &mut self,
        speaker: u64,
        weight: Option<i32>,
    ) -> Result<(), String> {
        match (
            self.speakers
                .binary_search_by_key(&speaker, |row| row.speaker),
            weight,
        ) {
            (Ok(index), Some(weight)) => self.speakers[index].weight = weight,
            (Ok(index), None) => {
                self.speakers.remove(index);
            }
            (Err(index), Some(weight)) if self.speakers.len() < MAX_NAMED_SPEAKERS => {
                self.speakers
                    .insert(index, SpeakerWeight { speaker, weight });
            }
            (Err(_), Some(_)) => {
                return Err("personal consultation already has enough explicit preferences".into());
            }
            (Err(_), None) => {}
        }
        Ok(())
    }

    pub(super) fn valid_for(&self, listener: u64, people: &HashSet<u64>) -> bool {
        self.speakers.len() <= MAX_NAMED_SPEAKERS
            && self
                .speakers
                .windows(2)
                .all(|pair| pair[0].speaker < pair[1].speaker)
            && self
                .speakers
                .iter()
                .all(|row| row.speaker != listener && people.contains(&row.speaker))
    }

    pub(super) fn uses_opinions(&self) -> bool {
        [
            self.trust_weight,
            self.affinity_weight,
            self.fear_weight,
            self.obligation_weight,
        ]
        .into_iter()
        .any(|weight| weight != 0)
    }

    pub(super) fn weight(&self, listener: u64, speaker: u64, opinions: Option<&Index<'_>>) -> i128 {
        let fixed = self
            .speakers
            .binary_search_by_key(&speaker, |row| row.speaker)
            .ok()
            .map_or(self.default_weight, |index| self.speakers[index].weight);
        let Some((trust, affinity, fear, obligation)) = opinions
            .filter(|_| self.uses_opinions())
            .map(|index| index.subjective(listener, speaker))
        else {
            return i128::from(fixed);
        };
        i128::from(fixed)
            + i128::from(trust) * i128::from(self.trust_weight)
            + i128::from(affinity) * i128::from(self.affinity_weight)
            + i128::from(fear) * i128::from(self.fear_weight)
            + i128::from(obligation) * i128::from(self.obligation_weight)
    }
}
