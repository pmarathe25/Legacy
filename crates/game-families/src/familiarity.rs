//! Familiarity learned from actual childhood visits and meetings.
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

const CONTACT_LIMIT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Learning {
    pub before_age: u64,
    pub visits: NonZeroU32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    pub person: u64,
    /// An explicit absent learning policy overrides a scenario default.
    pub learning: Option<Learning>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Familiarity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_learning: Option<Learning>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferences: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub learners: Vec<Learner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peers: Option<Box<PeerFamiliarity>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerFamiliarity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_learning: Option<Learning>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preferences: Vec<Preference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub learners: Vec<Learner>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Learner {
    pub person: u64,
    pub contacts: Vec<Contact>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    pub caregiver: u64,
    pub visits: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recognized_at: Option<u128>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Experience {
    pub child: u64,
    pub age: u64,
    pub caregiver: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recognition {
    pub child: u64,
    pub caregiver: u64,
    pub at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerRecognition {
    pub child: u64,
    pub peer: u64,
    pub at_millis: u128,
}

fn policy(
    preferences: &[Preference],
    default_learning: Option<Learning>,
    learner: u64,
) -> Option<Learning> {
    match preferences.binary_search_by_key(&learner, |row| row.person) {
        Ok(index) => preferences[index].learning,
        Err(_) => default_learning,
    }
}

fn normalize(preferences: &mut [Preference], learners: &mut [Learner]) {
    preferences.par_sort_unstable_by_key(|row| row.person);
    learners.par_sort_unstable_by_key(|row| row.person);
    learners.par_iter_mut().for_each(|row| {
        row.contacts
            .sort_unstable_by_key(|contact| contact.caregiver);
    });
}

fn learner(learners: &[Learner], person: u64) -> Option<&Learner> {
    let index = learners
        .binary_search_by_key(&person, |row| row.person)
        .ok()?;
    Some(&learners[index])
}

fn recognizes(learners: &[Learner], person: u64, other: u64) -> bool {
    let Some(learner) = learner(learners, person) else {
        return false;
    };
    learner
        .contacts
        .binary_search_by_key(&other, |row| row.caregiver)
        .ok()
        .is_some_and(|index| learner.contacts[index].recognized_at.is_some())
}

impl Familiarity {
    pub fn normalize(&mut self) {
        normalize(&mut self.preferences, &mut self.learners);
        if let Some(peers) = &mut self.peers {
            normalize(&mut peers.preferences, &mut peers.learners);
        }
    }

    pub fn recognizes(&self, person: u64, caregiver: u64) -> bool {
        recognizes(&self.learners, person, caregiver)
    }

    pub fn validate(
        &self,
        adult_age: u64,
        now: u128,
        known_learner: impl Fn(u64) -> bool + Sync,
        known_caregiver: impl Fn(u64) -> bool + Sync,
    ) -> Result<(), &'static str> {
        let valid = validate_memory(
            self.default_learning,
            &self.preferences,
            &self.learners,
            adult_age,
            now,
            &known_learner,
            &known_caregiver,
        ) && self.peers.as_ref().is_none_or(|peers| {
            validate_memory(
                peers.default_learning,
                &peers.preferences,
                &peers.learners,
                adult_age,
                now,
                &known_learner,
                &known_learner,
            )
        });
        valid.then_some(()).ok_or("invalid childhood familiarity")
    }

    pub fn observe_care(&mut self, experiences: &[Experience], now: u128) -> Vec<Recognition> {
        observe(&mut self.learners, experiences, now, |child| {
            policy(&self.preferences, self.default_learning, child)
        })
    }
}

impl PeerFamiliarity {
    pub fn recognizes(&self, person: u64, peer: u64) -> bool {
        recognizes(&self.learners, person, peer)
    }

    pub fn can_learn(&self, child: u64, age: u64, peer: u64) -> bool {
        policy(&self.preferences, self.default_learning, child)
            .is_some_and(|rule| age < rule.before_age)
            && !self.recognizes(child, peer)
    }

    pub fn observe_meetings(&mut self, meetings: &[Experience], now: u128) -> Vec<PeerRecognition> {
        observe(&mut self.learners, meetings, now, |child| {
            policy(&self.preferences, self.default_learning, child)
        })
        .into_par_iter()
        .map(|row| PeerRecognition {
            child: row.child,
            peer: row.caregiver,
            at_millis: row.at_millis,
        })
        .collect()
    }
}

fn validate_memory(
    default_learning: Option<Learning>,
    preferences: &[Preference],
    learners: &[Learner],
    adult_age: u64,
    now: u128,
    known_learner: &(impl Fn(u64) -> bool + Sync),
    known_contact: &(impl Fn(u64) -> bool + Sync),
) -> bool {
    let age_valid = |policy: Learning| policy.before_age > 0 && policy.before_age <= adult_age;
    default_learning.is_none_or(age_valid)
        && preferences
            .par_windows(2)
            .all(|pair| pair[0].person < pair[1].person)
        && preferences
            .par_iter()
            .all(|row| known_learner(row.person) && row.learning.is_none_or(age_valid))
        && learners
            .par_windows(2)
            .all(|pair| pair[0].person < pair[1].person)
        && learners.par_iter().all(|row| {
            known_learner(row.person)
                && (1..=CONTACT_LIMIT).contains(&row.contacts.len())
                && row
                    .contacts
                    .windows(2)
                    .all(|pair| pair[0].caregiver < pair[1].caregiver)
                && policy(preferences, default_learning, row.person).is_some_and(|policy| {
                    row.contacts.iter().all(|contact| {
                        contact.caregiver != row.person
                            && known_contact(contact.caregiver)
                            && (1..=policy.visits.get()).contains(&contact.visits)
                            && (contact.visits == policy.visits.get())
                                == contact.recognized_at.is_some()
                            && contact.recognized_at.is_none_or(|at| at <= now)
                    })
                })
        })
}

fn observe(
    learners: &mut Vec<Learner>,
    experiences: &[Experience],
    now: u128,
    policy: impl Fn(u64) -> Option<Learning> + Sync,
) -> Vec<Recognition> {
    // Each owner publishes at most one experience per learner at this opportunity.
    let mut changes: Vec<_> = experiences
        .par_iter()
        .filter_map(|experience| {
            let policy = policy(experience.child)?;
            (experience.child != experience.caregiver && experience.age < policy.before_age)
                .then_some(())?;
            let previous = learner(learners, experience.child);
            let lookup = previous.map_or(Err(0), |row| {
                row.contacts
                    .binary_search_by_key(&experience.caregiver, |contact| contact.caregiver)
            });
            match (lookup, previous) {
                (Ok(index), Some(row)) if row.contacts[index].recognized_at.is_some() => {
                    return None;
                }
                (Err(_), Some(row)) if row.contacts.len() == CONTACT_LIMIT => return None,
                _ => {}
            }
            let mut next = previous.cloned().unwrap_or_else(|| Learner {
                person: experience.child,
                contacts: Vec::new(),
            });
            let index = match lookup {
                Ok(index) => index,
                Err(index) => {
                    next.contacts.insert(
                        index,
                        Contact {
                            caregiver: experience.caregiver,
                            visits: 0,
                            recognized_at: None,
                        },
                    );
                    index
                }
            };
            let contact = &mut next.contacts[index];
            contact.visits += 1;
            let recognition = (contact.visits == policy.visits.get()).then(|| {
                contact.recognized_at = Some(now);
                Recognition {
                    child: experience.child,
                    caregiver: experience.caregiver,
                    at_millis: now,
                }
            });
            Some((next, previous.is_some(), recognition))
        })
        .collect();
    if changes.is_empty() {
        return Vec::new();
    }
    changes.par_sort_unstable_by_key(|row| row.0.person);
    learners.par_chunks_mut(512).for_each(|chunk| {
        let start = changes.partition_point(|row| row.0.person < chunk[0].person);
        for (learner, existing, _) in &changes[start..] {
            if learner.person > chunk[chunk.len() - 1].person {
                break;
            }
            if *existing {
                let slot = chunk
                    .binary_search_by_key(&learner.person, |row| row.person)
                    .expect("prepared existing learner");
                chunk[slot].contacts.clone_from(&learner.contacts);
            }
        }
    });
    let recognized = changes.par_iter().filter_map(|row| row.2).collect();
    let additions: Vec<_> = changes
        .into_par_iter()
        .filter_map(|(learner, existing, _)| (!existing).then_some(learner))
        .collect();
    if !additions.is_empty() {
        learners.par_extend(additions);
        learners.par_sort_unstable_by_key(|row| row.person);
    }
    recognized
}
