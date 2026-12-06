//! Private impressions of conversations about supplying a local store.
pub mod citations;
use crate::consultation::Consultation;
use game_opinions::Index;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_SPEAKERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heard {
    pub speaker: u64,
    pub at_millis: u128,
    pub support: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interest {
    pub person: u64,
    pub store: u64,
    pub good: u32,
    pub retain_millis: u64,
    pub support_at_least: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consultation: Option<Consultation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heard: Vec<Heard>,
}

impl Interest {
    pub(super) fn key(&self) -> (u64, u64, u32) {
        (self.person, self.store, self.good)
    }

    fn willing(&self, now: u128, opinions: Option<&Index<'_>>) -> bool {
        let weight: i128 = self
            .heard
            .iter()
            .filter(|row| now.saturating_sub(row.at_millis) < u128::from(self.retain_millis))
            .map(|row| {
                let influence = self.consultation.as_ref().map_or(1, |choice| {
                    choice.weight(self.person, row.speaker, opinions)
                });
                if row.support { influence } else { -influence }
            })
            .sum();
        weight >= i128::from(self.support_at_least)
    }

    fn remember(&mut self, heard: Heard) {
        match self
            .heard
            .binary_search_by_key(&heard.speaker, |row| row.speaker)
        {
            Ok(slot) if self.heard[slot].at_millis <= heard.at_millis => self.heard[slot] = heard,
            Ok(_) => return,
            Err(slot) => self.heard.insert(slot, heard),
        }
        if self.heard.len() > MAX_SPEAKERS {
            let oldest = self
                .heard
                .iter()
                .enumerate()
                .min_by_key(|(_, row)| (row.at_millis, row.speaker))
                .expect("nonempty discussion memory")
                .0;
            self.heard.remove(oldest);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discussion {
    pub interests: Vec<Interest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub citations: Option<citations::Book>,
}

impl Discussion {
    pub fn willing(&self, person: u64, store: u64, good: u32, now: u128) -> bool {
        self.willing_with(person, store, good, now, None)
    }

    pub(crate) fn willing_with(
        &self,
        person: u64,
        store: u64,
        good: u32,
        now: u128,
        opinions: Option<&Index<'_>>,
    ) -> bool {
        self.interest(person, store, good)
            .is_some_and(|interest| interest.willing(now, opinions))
    }

    pub(crate) fn uses_opinions(&self, person: u64, store: u64, good: u32) -> bool {
        self.interest(person, store, good)
            .and_then(|mind| mind.consultation.as_ref())
            .is_some_and(Consultation::uses_opinions)
    }

    fn interest(&self, person: u64, store: u64, good: u32) -> Option<&Interest> {
        self.interests
            .binary_search_by_key(&(person, store, good), Interest::key)
            .ok()
            .map(|slot| &self.interests[slot])
    }

    pub fn set_speaker_weight(
        &mut self,
        listener: u64,
        store: u64,
        good: u32,
        speaker: u64,
        weight: Option<i32>,
    ) -> Result<(), String> {
        let slot = self
            .interests
            .binary_search_by_key(&(listener, store, good), Interest::key)
            .map_err(|_| "person has no consultation about this good and store")?;
        let mind = &mut self.interests[slot];
        if mind
            .heard
            .binary_search_by_key(&speaker, |row| row.speaker)
            .is_err()
        {
            return Err("person does not remember this speaker on the topic".into());
        }
        mind.consultation
            .get_or_insert_with(Consultation::default)
            .set_speaker_weight(speaker, weight)
    }

    pub fn remember(&mut self, listener: u64, store: u64, good: u32, heard: Heard) {
        if heard.speaker != listener
            && let Ok(slot) = self
                .interests
                .binary_search_by_key(&(listener, store, good), Interest::key)
        {
            self.interests[slot].remember(heard);
        }
    }

    pub fn remember_all(&mut self, observations: &[(u64, u64, u32, Heard)]) {
        if observations.len() <= 32 {
            for &(listener, store, good, heard) in observations {
                self.remember(listener, store, good, heard);
            }
            return;
        }
        let mut updates: Vec<_> = observations
            .par_iter()
            .filter_map(|&(listener, store, good, heard)| {
                if listener == heard.speaker {
                    return None;
                }
                let slot = self
                    .interests
                    .binary_search_by_key(&(listener, store, good), Interest::key)
                    .ok()?;
                Some((slot, heard))
            })
            .collect();
        updates.par_sort_unstable_by_key(|&(slot, heard)| {
            (slot, heard.speaker, heard.at_millis, heard.support)
        });
        publish(&mut self.interests, &updates, 0);
    }

    pub(super) fn valid(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
        stores: &[super::Store],
        now: u128,
    ) -> bool {
        self.citations.as_ref().is_none_or(|book| book.valid(self, people, now))
            && self.interests
            .windows(2)
            .all(|pair| pair[0].key() < pair[1].key())
            && self.interests.iter().all(|mind| {
                people.contains(&mind.person)
                    && goods.contains(&mind.good)
                    && stores
                        .binary_search_by_key(&mind.store, |row| row.id)
                        .is_ok()
                    && mind.retain_millis > 0
                    && mind.support_at_least > 0
                    && mind
                        .consultation
                        .as_ref()
                        .is_none_or(|choice| choice.valid_for(mind.person, people))
                    && mind.heard.len() <= MAX_SPEAKERS
                    && mind
                        .heard
                        .windows(2)
                        .all(|pair| pair[0].speaker < pair[1].speaker)
                    && mind.heard.iter().all(|row| {
                        row.speaker != mind.person
                            && people.contains(&row.speaker)
                            && row.at_millis <= now
                    })
            })
    }
}

fn publish(interests: &mut [Interest], updates: &[(usize, Heard)], first: usize) {
    if updates.len() <= 32 {
        for &(slot, heard) in updates {
            interests[slot - first].remember(heard);
        }
        return;
    }
    let middle = updates[updates.len() / 2].0;
    let pivot = updates.partition_point(|&(slot, _)| slot < middle);
    if pivot == 0 {
        for &(slot, heard) in updates {
            interests[slot - first].remember(heard);
        }
        return;
    }
    let (left, right) = interests.split_at_mut(middle - first);
    rayon::join(
        || publish(left, &updates[..pivot], first),
        || publish(right, &updates[pivot..], middle),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_speech_dissent_and_expiry_change_only_the_listeners_assessment() {
        let mut discussion = Discussion {
            citations: None,
            interests: vec![Interest {
                person: 4,
                store: 2,
                good: 1,
                retain_millis: 10,
                support_at_least: 2,
                consultation: None,
                heard: vec![],
            }],
        };
        let support = |speaker, at_millis| Heard {
            speaker,
            at_millis,
            support: true,
        };
        discussion.remember(4, 2, 1, support(1, 0));
        discussion.remember(4, 2, 1, support(1, 1));
        assert!(!discussion.willing(4, 2, 1, 1));
        discussion.remember(4, 2, 1, support(2, 2));
        assert!(discussion.willing(4, 2, 1, 2));
        assert!(!discussion.willing(5, 2, 1, 2));
        assert!(!discussion.willing(4, 2, 1, 11));
        discussion.remember(
            4,
            2,
            1,
            Heard {
                support: false,
                ..support(2, 3)
            },
        );
        assert!(!discussion.willing(4, 2, 1, 3));
        discussion.remember(4, 2, 1, support(2, 2));
        assert!(!discussion.willing(4, 2, 1, 3));
    }

    #[test]
    fn simultaneous_independent_discussions_match_sparse_publication() {
        let opening = Discussion {
            citations: None,
            interests: (10..=150)
                .map(|person| Interest {
                    person,
                    store: 2,
                    good: 1,
                    retain_millis: 1_000,
                    support_at_least: 2,
                    consultation: None,
                    heard: vec![],
                })
                .collect(),
        };
        let heard: Vec<_> = (10..=150)
            .rev()
            .filter(|person| person % 3 != 0)
            .flat_map(|person| {
                [
                    (
                        person,
                        2,
                        1,
                        Heard {
                            speaker: 1,
                            at_millis: 10,
                            support: true,
                        },
                    ),
                    (
                        person,
                        2,
                        1,
                        Heard {
                            speaker: 2,
                            at_millis: 20,
                            support: true,
                        },
                    ),
                ]
            })
            .collect();
        let mut sparse = opening.clone();
        for &(listener, store, good, voice) in &heard {
            sparse.remember(listener, store, good, voice);
        }
        for workers in [1, 6] {
            let mut parallel = opening.clone();
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    parallel.remember_all(&heard);
                });
            assert_eq!(parallel, sparse);
        }
    }
}
