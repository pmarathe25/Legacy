//! Optional inquiries grounded in a person's own account and an actual meeting.
use crate::{Complaint, ComplaintDecision, InquiryTime, PersonalCase, Taking};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::HashSet, num::NonZeroU64, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Initiative {
    pub person: u64,
    pub investigator: u64,
    pub witness: u64,
    pub subject: u64,
    pub value: i64,
    pub lifetime_millis: NonZeroU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened {
    pub actor: u64,
    pub investigator: u64,
    pub witness: u64,
    pub subject: u64,
    pub at_millis: u128,
    pub expires_at_millis: u128,
}

impl Taking {
    pub(crate) fn valid_initiatives(&self, people: &HashSet<u64>) -> bool {
        self.inquiry_initiatives
            .par_windows(2)
            .all(|rows| rows[0].person < rows[1].person)
            && self.inquiry_initiatives.par_iter().all(|row| {
                row.person != row.investigator
                    && row.witness != row.investigator
                    && [row.person, row.investigator, row.witness, row.subject]
                        .into_iter()
                        .all(|person| people.contains(&person))
            })
    }

    pub fn initiate_inquiries(
        &mut self,
        previous: &Taking,
        contacts: &[(u64, u64)],
        tick: u64,
        now: u128,
        seed: u64,
        autonomous: &(impl Fn(u64) -> bool + Sync),
    ) -> Vec<Opened> {
        if contacts.is_empty() || self.inquiry_initiatives.is_empty() {
            return Vec::new();
        }
        let mut pairs: Vec<_> = contacts
            .par_iter()
            .map(|&(a, b)| (a.min(b), a.max(b)))
            .collect();
        pairs.par_sort_unstable();
        let candidates: Vec<_> = self
            .inquiry_initiatives
            .par_iter()
            .filter(|row| {
                let pair = (
                    row.person.min(row.investigator),
                    row.person.max(row.investigator),
                );
                row.value > 0 && autonomous(row.person) && pairs.binary_search(&pair).is_ok()
            })
            .collect();
        if candidates.is_empty() {
            return Vec::new();
        }
        let mut witnesses: Vec<_> = previous
            .witnesses
            .par_iter()
            .filter(|row| row.last_seen.is_some())
            .collect();
        witnesses.par_sort_unstable_by_key(|row| (row.person, row.actor));
        let mut cases: Vec<_> = self.complaints.par_iter().collect();
        cases.par_sort_unstable_by_key(|row| row.recipient);
        let mut proposals: Vec<_> = candidates
            .par_iter()
            .filter_map(|row| {
                let prior = cases
                    .binary_search_by_key(&row.investigator, |case| case.recipient)
                    .ok()
                    .map(|i| cases[i]);
                if prior.is_some_and(|case| {
                    let open = case
                        .elapsed
                        .map_or(tick < case.expires_at, |time| now < time.expires_at_millis);
                    open && matches!(
                        case.decision,
                        ComplaintDecision::Pending | ComplaintDecision::Accepted
                    ) && case.answer.is_none()
                }) {
                    return None;
                }
                let observed = witnesses
                    .binary_search_by_key(&(row.person, row.subject), |person| {
                        (person.person, person.actor)
                    })
                    .ok()
                    .and_then(|i| witnesses[i].last_seen);
                let account = previous.account_for_inquiry(row.person, row.subject, observed)?;
                if prior.is_some_and(|case| case.author == row.person && case.account == account) {
                    return None;
                }
                let expires_at_millis = now.checked_add(u128::from(row.lifetime_millis.get()))?;
                let previous_case = prior.and_then(|case| {
                    case.answer
                        .as_ref()
                        .and_then(|answer| {
                            Some(Arc::new(PersonalCase {
                                person: case.recipient,
                                account: case.account,
                                assessment: answer.assessment?,
                                remembered_at: tick,
                            }))
                        })
                        .or_else(|| case.previous_case.clone())
                });
                let priority =
                    game_genetics::random(seed, row.person, now as u64 ^ (now >> 64) as u64);
                Some((
                    row.value,
                    priority,
                    Complaint {
                        author: row.person,
                        recipient: row.investigator,
                        witness: row.witness,
                        account,
                        created_at: tick,
                        expires_at: tick,
                        decision: ComplaintDecision::Pending,
                        decided_at: None,
                        elapsed: Some(InquiryTime {
                            opened_at_millis: now,
                            expires_at_millis,
                            decided_at_millis: None,
                            answered_at_millis: None,
                        }),
                        previous_case,
                        answer: None,
                    },
                ))
            })
            .collect();
        proposals.par_sort_unstable_by_key(|(value, priority, row)| {
            (row.recipient, Reverse(*value), *priority, row.author)
        });
        let opened: Vec<_> = proposals
            .par_chunk_by(|a, b| a.2.recipient == b.2.recipient)
            .map(|rows| rows[0].2.clone())
            .collect();
        if opened.is_empty() {
            return Vec::new();
        }
        let mut next: Vec<_> = self
            .complaints
            .par_iter()
            .filter(|case| {
                opened
                    .binary_search_by_key(&case.recipient, |row| row.recipient)
                    .is_err()
            })
            .cloned()
            .collect();
        next.par_extend(opened.par_iter().cloned());
        next.par_sort_unstable_by_key(|case| case.recipient);
        self.complaints = Arc::new(next);
        opened
            .into_iter()
            .map(|case| Opened {
                actor: case.author,
                investigator: case.recipient,
                witness: case.witness,
                subject: case.account.actor,
                at_millis: now,
                expires_at_millis: case.elapsed.expect("opened with a clock").expires_at_millis,
            })
            .collect()
    }
}
