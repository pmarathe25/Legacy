//! A person's recommendation and another person's choice to return goods.
use crate::{Complaint, ComplaintDecision, Outcome};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, num::NonZeroU64, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecommendationPreference {
    pub person: u64,
    pub valid_for_millis: NonZeroU64,
    #[serde(default)]
    pub assessment_at_least: Option<i32>,
    #[serde(default)]
    pub assessment_at_most: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponsePreference {
    pub person: u64,
    pub value: i64,
    #[serde(default)]
    pub trust_weight: i32,
    #[serde(default)]
    pub fear_weight: i32,
    #[serde(default)]
    pub obligation_weight: i32,
}

impl ResponsePreference {
    pub fn value(self, trust: i32, fear: u64, obligation: u64) -> i64 {
        let contribution = |weight: i32, feeling: u64| {
            i64::from(weight).saturating_mul(i64::try_from(feeling).unwrap_or(i64::MAX))
        };
        self.value
            .saturating_add(i64::from(self.trust_weight) * i64::from(trust))
            .saturating_add(contribution(self.fear_weight, fear))
            .saturating_add(contribution(self.obligation_weight, obligation))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recommendation {
    pub speaker: u64,
    pub payer: u64,
    pub payee: u64,
    pub good: u32,
    pub quantity: u64,
    pub incident: u64,
    pub heard_at_millis: u128,
    pub expires_at_millis: u128,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_at_millis: Option<u128>,
}

impl Recommendation {
    pub fn new(case: &Complaint, now: u128, lifetime: NonZeroU64) -> Option<Self> {
        let account = case.account;
        case.answer.as_ref()?.assessment?;
        let expires_at_millis = now.checked_add(u128::from(lifetime.get()))?;
        (case.decision == ComplaintDecision::Accepted
            && account.outcome == Outcome::Transferred
            && case.recipient != account.actor)
            .then_some(Self {
                speaker: case.recipient,
                payer: account.actor,
                payee: account.target,
                good: account.good,
                quantity: account.quantity,
                incident: account.observed_at,
                heard_at_millis: now,
                expires_at_millis,
                paid_at_millis: None,
            })
    }

    pub fn can_respond(self, now: u128) -> bool {
        self.paid_at_millis.is_none() && self.heard_at_millis < now && now < self.expires_at_millis
    }

    fn key(&self) -> (u64, u64) {
        (self.payer, self.speaker)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restitution {
    #[serde(default, skip_serializing_if = "crate::arc_vec_is_empty")]
    pub recommend: Arc<Vec<RecommendationPreference>>,
    #[serde(default, skip_serializing_if = "crate::arc_vec_is_empty")]
    pub respond: Arc<Vec<ResponsePreference>>,
    #[serde(default, skip_serializing_if = "crate::arc_vec_is_empty")]
    pub heard: Arc<Vec<Recommendation>>,
}

impl Restitution {
    pub(crate) fn is_empty(&self) -> bool {
        self.recommend.is_empty() && self.respond.is_empty() && self.heard.is_empty()
    }

    pub fn valid_at(&self, now: u128) -> bool {
        self.heard.par_iter().all(|row| {
            row.heard_at_millis <= now && row.paid_at_millis.is_none_or(|paid| paid <= now)
        })
    }

    pub(crate) fn valid(&self, people: &HashSet<u64>, goods: &HashSet<u32>, tick: u64) -> bool {
        self.recommend
            .par_windows(2)
            .all(|pair| pair[0].person < pair[1].person)
            && self
                .respond
                .par_windows(2)
                .all(|pair| pair[0].person < pair[1].person)
            && self
                .heard
                .par_windows(2)
                .all(|pair| pair[0].key() < pair[1].key())
            && self.recommend.par_iter().all(|row| {
                people.contains(&row.person)
                    && row
                        .assessment_at_least
                        .zip(row.assessment_at_most)
                        .is_none_or(|(min, max)| min <= max)
            })
            && self
                .respond
                .par_iter()
                .all(|row| people.contains(&row.person))
            && self.heard.par_iter().all(|row| {
                row.speaker != row.payer
                    && row.payer != row.payee
                    && [row.speaker, row.payer, row.payee]
                        .into_iter()
                        .all(|person| people.contains(&person))
                    && row.quantity > 0
                    && goods.contains(&row.good)
                    && row.incident <= tick
                    && row.heard_at_millis < row.expires_at_millis
                    && row.paid_at_millis.is_none_or(|paid| {
                        row.heard_at_millis < paid && paid < row.expires_at_millis
                    })
            })
    }

    /// Only cases the speaker had already considered at the start of the meeting
    /// can be mentioned. Actual conversations determine who hears them.
    pub fn recommendations(
        &self,
        cases: &[Complaint],
        contacts: &[(u64, u64)],
        now: u128,
        autonomous: &(impl Fn(u64) -> bool + Sync),
    ) -> Vec<Recommendation> {
        if self.recommend.is_empty() || contacts.is_empty() || cases.is_empty() {
            return Vec::new();
        }
        let mut pairs: Vec<_> = contacts
            .par_iter()
            .map(|&(a, b)| (a.min(b), a.max(b)))
            .collect();
        pairs.par_sort_unstable();
        let mut recommendations: Vec<_> = cases
            .par_iter()
            .filter_map(|case| {
                let profile = &self.recommend[self
                    .recommend
                    .binary_search_by_key(&case.recipient, |row| row.person)
                    .ok()?];
                let assessment = case.answer.as_ref()?.assessment?;
                let payer = case.account.actor;
                let pair = (profile.person.min(payer), profile.person.max(payer));
                if !autonomous(profile.person)
                    || pairs.binary_search(&pair).is_err()
                    || profile
                        .assessment_at_least
                        .is_some_and(|min| assessment < min)
                    || profile
                        .assessment_at_most
                        .is_some_and(|max| assessment > max)
                {
                    return None;
                }
                Recommendation::new(case, now, profile.valid_for_millis)
                    .filter(|row| self.can_record(*row))
            })
            .collect();
        recommendations.par_sort_unstable_by_key(|row| row.speaker);
        recommendations
    }

    pub fn response(&self, person: u64) -> Option<ResponsePreference> {
        Some(
            self.respond[self
                .respond
                .binary_search_by_key(&person, |row| row.person)
                .ok()?],
        )
    }

    pub fn heard_by(&self, payer: u64) -> &[Recommendation] {
        let start = self.heard.partition_point(|row| row.payer < payer);
        let end = start + self.heard[start..].partition_point(|row| row.payer == payer);
        &self.heard[start..end]
    }

    fn can_record(&self, recommendation: Recommendation) -> bool {
        !self
            .heard
            .binary_search_by_key(&recommendation.key(), Recommendation::key)
            .is_ok_and(|index| self.heard[index].incident >= recommendation.incident)
    }

    pub fn record(&mut self, recommendation: Recommendation) -> bool {
        if !self.can_record(recommendation) {
            return false;
        }
        let heard = Arc::make_mut(&mut self.heard);
        match heard.binary_search_by_key(&recommendation.key(), Recommendation::key) {
            Ok(index) => heard[index] = recommendation,
            Err(index) => heard.insert(index, recommendation),
        }
        true
    }

    pub fn record_payments(&mut self, payments: &[(u64, u64)], now: u128) {
        if !payments.is_empty() {
            let heard = Arc::make_mut(&mut self.heard);
            for key in payments {
                let index = heard
                    .binary_search_by_key(key, Recommendation::key)
                    .expect("payment has a recommendation");
                heard[index].paid_at_millis = Some(now);
            }
        }
    }
}
