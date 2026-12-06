//! Private memories of quotations, separate from the view a speaker stated directly.
use super::{Discussion, Heard};
use game_opinions::Index;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const LIMIT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relay {
    pub value: i64,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub min_source_trust: Option<i32>,
    #[serde(default)]
    pub pressure_value: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    #[serde(default)]
    pub relay: Option<Relay>,
    #[serde(default)]
    pub listen: bool,
    #[serde(default)]
    pub min_reporter_trust: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quotation {
    pub attributed_to: u64,
    pub store: u64,
    pub good: u32,
    pub support: bool,
    pub value: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    pub reporter: u64,
    pub attributed_to: u64,
    pub support: bool,
    pub at_millis: u128,
}

impl Pending {
    fn key(self) -> (u64, u64) {
        (self.attributed_to, self.reporter)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interest {
    pub person: u64,
    pub store: u64,
    pub good: u32,
    pub preference: Preference,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending: Vec<Pending>,
}

impl Interest {
    fn key(&self) -> (u64, u64, u32) {
        (self.person, self.store, self.good)
    }

    fn remember(&mut self, new: Pending) {
        match self
            .pending
            .binary_search_by_key(&new.key(), |row| row.key())
        {
            Ok(index) if self.pending[index].at_millis <= new.at_millis => {
                self.pending[index] = new
            }
            Ok(_) => return,
            Err(index) => self.pending.insert(index, new),
        }
        if self.pending.len() > LIMIT {
            let oldest = self
                .pending
                .iter()
                .enumerate()
                .min_by_key(|(_, row)| (row.at_millis, row.key()))
                .unwrap()
                .0;
            self.pending.remove(oldest);
        }
    }

    fn compare(&mut self, heard: Heard, retain_millis: u64, disputes: &mut Vec<(u64, u64)>) {
        self.pending.retain(|memory| {
            if heard.at_millis.saturating_sub(memory.at_millis) >= u128::from(retain_millis) {
                return false;
            }
            if memory.attributed_to != heard.speaker || memory.at_millis >= heard.at_millis {
                return true;
            }
            if memory.support != heard.support {
                disputes.push((self.person, memory.reporter));
            }
            false
        });
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Book(Vec<Interest>);

impl Book {
    pub fn new(mut entries: Vec<Interest>) -> Self {
        entries.par_sort_unstable_by_key(Interest::key);
        Self(entries)
    }

    pub(super) fn valid(&self, discussion: &Discussion, people: &HashSet<u64>, now: u128) -> bool {
        self.0
            .par_windows(2)
            .all(|rows| rows[0].key() < rows[1].key())
            && self.0.par_iter().all(|mind| {
                discussion
                    .interest(mind.person, mind.store, mind.good)
                    .is_some()
                    && mind.pending.len() <= LIMIT
                    && mind
                        .pending
                        .windows(2)
                        .all(|rows| rows[0].key() < rows[1].key())
                    && mind.pending.iter().all(|row| {
                        row.at_millis <= now
                            && row.reporter != mind.person
                            && row.attributed_to != mind.person
                            && row.reporter != row.attributed_to
                            && people.contains(&row.reporter)
                            && people.contains(&row.attributed_to)
                    })
            })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Quoted {
    pub listener: u64,
    pub store: u64,
    pub good: u32,
    pub claim: Pending,
}

impl Discussion {
    pub fn quote(
        &self,
        (reporter, listener): (u64, u64),
        now: u128,
        pressured: bool,
        opinions: Option<&Index<'_>>,
        knows_store: impl Fn(u64) -> bool,
    ) -> Option<Quotation> {
        let book = self.citations.as_ref()?;
        let first = book
            .0
            .partition_point(|interest| interest.person < reporter);
        book.0[first..]
            .iter()
            .take_while(|interest| interest.person == reporter)
            .filter_map(|interest| {
                let relay = interest.preference.relay?;
                if !knows_store(interest.store) {
                    return None;
                }
                let topic = self.interest(reporter, interest.store, interest.good)?;
                let heard = topic
                    .heard
                    .iter()
                    .filter(|row| {
                        row.speaker != listener
                            && now.saturating_sub(row.at_millis) < u128::from(topic.retain_millis)
                            && relay.min_source_trust.is_none_or(|min| {
                                opinions
                                    .is_some_and(|owner| owner.trust(reporter, row.speaker) >= min)
                            })
                    })
                    .max_by_key(|row| (row.at_millis, row.speaker))?;
                let value =
                    relay
                        .value
                        .saturating_add(if pressured { relay.pressure_value } else { 0 });
                Some(Quotation {
                    attributed_to: heard.speaker,
                    store: interest.store,
                    good: interest.good,
                    support: heard.support ^ relay.reverse,
                    value,
                })
            })
            .max_by_key(|row| (row.value, row.store, row.good, row.attributed_to))
    }

    pub fn assess_quotes(
        &mut self,
        direct: &[(u64, u64, u32, Heard)],
        quotes: &[Quoted],
        opinions: Option<&Index<'_>>,
    ) -> Vec<(u64, u64)> {
        let Some(book) = &self.citations else {
            return Vec::new();
        };
        let mut updates: Vec<_> = direct
            .par_iter()
            .filter_map(|&(listener, store, good, heard)| {
                let key = (listener, store, good);
                let index = book.0.binary_search_by_key(&key, Interest::key).ok()?;
                if book.0[index].pending.is_empty() {
                    return None;
                }
                let retain = self.interest(listener, store, good)?.retain_millis;
                Some((index, Update::Direct(heard, retain)))
            })
            .collect();
        updates.par_extend(quotes.par_iter().filter_map(|row| {
            let key = (row.listener, row.store, row.good);
            let index = book.0.binary_search_by_key(&key, Interest::key).ok()?;
            let choice = book.0[index].preference;
            let trusted = choice.min_reporter_trust.is_none_or(|min| {
                opinions.is_some_and(|owner| owner.trust(row.listener, row.claim.reporter) >= min)
            });
            (choice.listen
                && trusted
                && row.listener != row.claim.reporter
                && row.listener != row.claim.attributed_to
                && row.claim.reporter != row.claim.attributed_to)
                .then_some((index, Update::Quote(row.claim)))
        }));
        if updates.is_empty() {
            return Vec::new();
        }
        updates.par_sort_unstable_by_key(|&(slot, update)| (slot, update.order()));
        let first = updates.first().unwrap().0;
        let last = updates.last().unwrap().0;
        let book = self.citations.as_mut().unwrap();
        publish(&mut book.0[first..=last], first, &updates)
    }
}

#[derive(Clone, Copy)]
enum Update {
    Direct(Heard, u64),
    Quote(Pending),
}

impl Update {
    fn order(self) -> (u128, bool, u64, u64, bool) {
        match self {
            Self::Direct(row, _) => (row.at_millis, false, row.speaker, 0, row.support),
            Self::Quote(row) => (
                row.at_millis,
                true,
                row.attributed_to,
                row.reporter,
                row.support,
            ),
        }
    }
}

fn publish(rows: &mut [Interest], first: usize, updates: &[(usize, Update)]) -> Vec<(u64, u64)> {
    if updates.len() > 32 {
        let middle = updates[updates.len() / 2].0;
        let split = updates.partition_point(|row| row.0 < middle);
        if split > 0 {
            let (left, right) = rows.split_at_mut(middle - first);
            let (mut a, mut b) = rayon::join(
                || publish(left, first, &updates[..split]),
                || publish(right, middle, &updates[split..]),
            );
            a.append(&mut b);
            return a;
        }
    }
    let mut disputes = Vec::new();
    for &(slot, update) in updates {
        let row = &mut rows[slot - first];
        match update {
            Update::Direct(heard, retain) => row.compare(heard, retain, &mut disputes),
            Update::Quote(quoted) => row.remember(quoted),
        }
    }
    disputes
}
