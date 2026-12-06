//! Personal questions about remembered sources of food.
use crate::Record;
use game_social::Encounter;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seeking {
    pub region: u64,
    pub lifetime_millis: NonZeroU64,
    pub retry_millis: NonZeroU64,
    #[serde(default)]
    pub min_hunger: u32,
    #[serde(default)]
    pub min_trust: Option<i32>,
    #[serde(default)]
    pub stop_when_remembering: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answering {
    pub willing: bool,
    #[serde(default)]
    pub explicitly_decline: bool,
    #[serde(default)]
    pub max_hunger: Option<u32>,
    #[serde(default)]
    pub min_trust: Option<i32>,
    #[serde(default)]
    pub pressure_threshold: Option<NonZeroU64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub respondent: u64,
    pub region: u64,
    pub asked_at: u128,
    pub expires_at: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mind {
    pub person: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeking: Option<Seeking>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answering: Option<Answering>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Request>,
    #[serde(default, skip_serializing_if = "zero")]
    pub review_at: u128,
}

fn zero(value: &u128) -> bool {
    *value == 0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Questions(Vec<Mind>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Asked,
    Declined,
    Answered(Record),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub asker: u64,
    pub request: Request,
    pub at_millis: u128,
    pub outcome: Outcome,
}

pub trait EncounterView: Sync {
    /// Dead and controlled actors do not choose to initiate or answer automatically.
    fn hunger(&self, person: u64) -> Option<u32>;
    fn trust(&self, observer: u64, other: u64) -> i32;
    fn pressure(&self, observer: u64, other: u64) -> u64;
    fn can_explain_region(&self, speaker: u64, listener: u64, region: u64) -> bool;
    /// A remembered statement preserves its own source, original time, and precision.
    fn remember(&self, person: u64, region: u64) -> Option<Record>;
    fn statement(&self, record: Record, speaker: u64, listener: u64) -> Record;
}

struct Update {
    slot: usize,
    event: Event,
    pending: Option<Request>,
    review_at: u128,
}

pub struct Draft(Vec<Update>);

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn events(&self) -> impl IndexedParallelIterator<Item = &Event> + '_ {
        self.0.par_iter().map(|row| &row.event)
    }

    /// Publish the choices prepared against the opening generation.
    pub fn commit(self, owner: &mut Questions) -> Vec<Event> {
        if let (Some(first), Some(last)) = (self.0.first(), self.0.last()) {
            publish(&mut owner.0[first.slot..=last.slot], first.slot, &self.0);
        }
        self.0.into_par_iter().map(|row| row.event).collect()
    }
}

impl Questions {
    pub fn new(mut minds: Vec<Mind>) -> Self {
        minds.par_sort_unstable_by_key(|row| row.person);
        Self(minds)
    }

    pub fn validate(
        &self,
        people: &HashSet<u64>,
        regions: &HashSet<u64>,
        now: u128,
    ) -> Result<(), &'static str> {
        if self
            .0
            .par_windows(2)
            .any(|rows| rows[0].person >= rows[1].person)
            || self.0.par_iter().any(|mind| {
                !people.contains(&mind.person)
                    || mind
                        .seeking
                        .is_some_and(|choice| !regions.contains(&choice.region))
                    || mind.pending.is_some_and(|request| {
                        mind.seeking
                            .is_none_or(|choice| request.region != choice.region)
                            || request.respondent == mind.person
                            || !people.contains(&request.respondent)
                            || request.asked_at > now
                            || request.expires_at <= request.asked_at
                    })
            })
        {
            return Err("invalid personal questions");
        }
        Ok(())
    }

    fn slot(&self, person: u64) -> Option<usize> {
        self.0.binary_search_by_key(&person, |row| row.person).ok()
    }

    pub fn prepare(&self, meetings: &[Encounter], now: u128, view: &impl EncounterView) -> Draft {
        let mut updates: Vec<_> = meetings
            .par_iter()
            .flat_map_iter(|meeting| {
                [(meeting.a, meeting.b), (meeting.b, meeting.a)]
                    .into_iter()
                    .filter_map(|(asker, respondent)| self.review(asker, respondent, now, view))
            })
            .collect();
        updates.par_sort_unstable_by_key(|row| (row.slot, row.event.request.respondent));
        updates.dedup_by_key(|row| row.slot);
        Draft(updates)
    }

    fn review(
        &self,
        asker: u64,
        respondent: u64,
        now: u128,
        view: &impl EncounterView,
    ) -> Option<Update> {
        let slot = self.slot(asker)?;
        let person = &self.0[slot];
        let seeking = person.seeking?;
        let asker_hunger = view.hunger(asker)?;
        let make_event = |request, outcome| Event {
            asker,
            request,
            outcome,
            at_millis: now,
        };
        if let Some(pending) = person.pending.filter(|row| row.expires_at > now) {
            if pending.respondent != respondent || pending.asked_at >= now {
                return None;
            }
            let answering = self.0[self.slot(respondent)?].answering?;
            let hunger = view.hunger(respondent)?;
            let considered = answering.max_hunger.is_none_or(|limit| hunger <= limit);
            let willing = answering.willing
                && considered
                && answering
                    .min_trust
                    .is_none_or(|trust| view.trust(respondent, asker) >= trust);
            let pressured = answering
                .pressure_threshold
                .is_some_and(|threshold| view.pressure(respondent, asker) >= threshold.get());
            let answer = (willing || pressured)
                .then(|| {
                    view.can_explain_region(respondent, asker, pending.region)
                        .then(|| view.remember(respondent, pending.region))
                        .flatten()
                        .map(|record| Outcome::Answered(view.statement(record, respondent, asker)))
                })
                .flatten();
            let outcome = answer.or_else(|| {
                (considered && answering.explicitly_decline).then_some(Outcome::Declined)
            })?;
            return Some(Update {
                slot,
                event: make_event(pending, outcome),
                pending: None,
                review_at: now.saturating_add(u128::from(seeking.retry_millis.get())),
            });
        }
        if now < person.review_at
            || asker_hunger < seeking.min_hunger
            || seeking
                .min_trust
                .is_some_and(|trust| view.trust(asker, respondent) < trust)
            || seeking.stop_when_remembering.is_some_and(|minimum| {
                view.remember(asker, seeking.region)
                    .is_some_and(|record| record.food >= minimum)
            })
            || !view.can_explain_region(asker, respondent, seeking.region)
        {
            return None;
        }
        let request = Request {
            respondent,
            region: seeking.region,
            asked_at: now,
            expires_at: now.checked_add(u128::from(seeking.lifetime_millis.get()))?,
        };
        Some(Update {
            slot,
            event: make_event(request, Outcome::Asked),
            pending: Some(request),
            review_at: now.saturating_add(u128::from(seeking.retry_millis.get())),
        })
    }
}

fn publish(minds: &mut [Mind], first: usize, updates: &[Update]) {
    if updates.len() > 32 {
        let middle = updates[updates.len() / 2].slot;
        let split = updates.partition_point(|row| row.slot < middle);
        if split > 0 {
            let (left, right) = minds.split_at_mut(middle - first);
            rayon::join(
                || publish(left, first, &updates[..split]),
                || publish(right, middle, &updates[split..]),
            );
            return;
        }
    }
    for row in updates {
        let mind = &mut minds[row.slot - first];
        mind.pending = row.pending;
        mind.review_at = row.review_at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct View {
        inspected_answer: AtomicUsize,
        willing_channel: bool,
    }

    impl EncounterView for View {
        fn hunger(&self, _person: u64) -> Option<u32> {
            Some(40)
        }
        fn trust(&self, _observer: u64, _other: u64) -> i32 {
            0
        }
        fn pressure(&self, _observer: u64, _other: u64) -> u64 {
            0
        }
        fn can_explain_region(&self, _speaker: u64, _listener: u64, _region: u64) -> bool {
            self.willing_channel
        }
        fn remember(&self, person: u64, region: u64) -> Option<Record> {
            if person != 2 {
                return None;
            }
            self.inspected_answer.fetch_add(1, Ordering::Relaxed);
            Some(Record {
                region,
                food: 12,
                observed_at: 0,
                observed_at_millis: Some(3),
                survey: None,
                witness: 2,
                learned_from: None,
            })
        }
        fn statement(&self, record: Record, speaker: u64, listener: u64) -> Record {
            record.stated_to(speaker, listener, None)
        }
    }

    #[test]
    fn asking_teaches_nothing_and_never_reads_the_respondents_memory() {
        for willing in [false, true] {
            let mut owner = Questions::new(vec![
                Mind {
                    person: 1,
                    seeking: Some(Seeking {
                        region: 8,
                        lifetime_millis: NonZeroU64::new(30).unwrap(),
                        retry_millis: NonZeroU64::new(30).unwrap(),
                        min_hunger: 10,
                        min_trust: None,
                        stop_when_remembering: None,
                    }),
                    answering: None,
                    pending: None,
                    review_at: 0,
                },
                Mind {
                    person: 2,
                    seeking: None,
                    answering: Some(Answering {
                        willing,
                        explicitly_decline: true,
                        max_hunger: None,
                        min_trust: None,
                        pressure_threshold: None,
                    }),
                    pending: None,
                    review_at: 0,
                },
            ]);
            let view = View {
                inspected_answer: AtomicUsize::new(0),
                willing_channel: true,
            };
            let visit = [Encounter {
                tick: 1,
                region: 1,
                a: 1,
                b: 2,
                pressured: None,
                also_pressured: None,
            }];
            let asked = owner.prepare(&visit, 100, &view).commit(&mut owner);
            assert_eq!(asked.len(), 1);
            assert_eq!(asked[0].outcome, Outcome::Asked);
            assert_eq!(view.inspected_answer.load(Ordering::Relaxed), 0);
            assert!(owner.prepare(&visit, 100, &view).is_empty());
            let mut owner =
                serde_json::from_slice::<Questions>(&serde_json::to_vec(&owner).unwrap()).unwrap();
            let answered = owner.prepare(&visit, 110, &view).commit(&mut owner);
            match &answered[0].outcome {
                Outcome::Answered(report) if willing => {
                    assert_eq!((report.region, report.food, report.witness), (8, 12, 2));
                    assert_eq!(
                        (report.observed_at_millis, report.learned_from),
                        (Some(3), Some(2))
                    );
                }
                Outcome::Declined if !willing => {}
                other => panic!("unexpected reply {other:?}"),
            }
            assert!(owner.prepare(&visit, 111, &view).is_empty());
        }
    }
}
