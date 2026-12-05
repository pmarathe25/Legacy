//! Personal storage claims exchanged in contact and retained separately from visits.
use super::{Observation, VisitPreference};
use crate::LocalTransport;
use game_economy_person::Person;
use game_opinions::Opinions;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sharing {
    pub willing: bool,
    pub target: Option<u64>,
    pub fear_at_least: Option<u64>,
    pub obligation_at_least: Option<u64>,
    pub claimed_celsius: Option<i16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reception {
    pub value: i32,
    pub idle: i32,
    pub trust_weight: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub speaker: u64,
    pub listener: u64,
    pub claim: Observation,
    pub received_at_millis: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Exchange {
    pub report: Report,
    pub accepted: bool,
}

impl LocalTransport {
    pub fn has_storage_testimony(&self) -> bool {
        self.preservation.par_iter().any(|row| {
            row.visits
                .is_some_and(|profile| profile.sharing.is_some() && profile.observed.is_some())
        })
    }

    pub fn share_storage_observations(
        &self,
        meetings: &[(u64, u64)],
        people: &[Person],
        opinions: Option<&Opinions>,
        now: u128,
    ) -> Vec<Exchange> {
        let opinions = opinions.map(Opinions::index);
        let available = |id| {
            let person = &people[people.binary_search_by_key(&id, |row| row.id).ok()?];
            let profile = &self.preservation[self
                .preservation
                .binary_search_by_key(&id, |row| row.person)
                .ok()?];
            if person.health == 0 || person.controlled || person.region != Some(profile.region) {
                return None;
            }
            Some((profile.region, profile.visits?))
        };
        let mut exchanges: Vec<_> = meetings
            .par_iter()
            .flat_map_iter(|&(a, b)| [(a, b), (b, a)])
            .filter_map(|(speaker, listener)| {
                let (source_region, source) = available(speaker)?;
                let sharing = source.sharing?;
                let mut claim = source.observed.filter(|&row| source.is_fresh(row, now))?;
                let (region, target) = available(listener)?;
                let reception = target.reception?;
                if region != source_region
                    || sharing.target.is_some_and(|target| target != listener)
                {
                    return None;
                }
                let (fear, obligation) = opinions
                    .as_ref()
                    .map_or((0, 0), |index| index.feelings(speaker, listener));
                if !sharing.willing
                    && !sharing
                        .fear_at_least
                        .is_some_and(|threshold| fear >= threshold)
                    && !sharing
                        .obligation_at_least
                        .is_some_and(|threshold| obligation >= threshold)
                {
                    return None;
                }
                claim.celsius = sharing.claimed_celsius.unwrap_or(claim.celsius);
                if redundant(target, speaker, claim) {
                    return None;
                }
                let trust = opinions
                    .as_ref()
                    .map_or(0, |index| index.trust(listener, speaker));
                let value = i64::from(reception.value)
                    + i64::from(trust) * i64::from(reception.trust_weight);
                Some(Exchange {
                    report: Report {
                        speaker,
                        listener,
                        claim,
                        received_at_millis: now,
                    },
                    accepted: value > i64::from(reception.idle) && target.is_fresh(claim, now),
                })
            })
            .collect();
        exchanges.par_sort_unstable_by_key(|row| (row.report.listener, row.report.speaker));
        exchanges
    }

    pub fn receive_storage_reports(&mut self, exchanges: &[Exchange]) {
        for exchange in exchanges.iter().filter(|row| row.accepted) {
            let report = exchange.report;
            let index = self
                .preservation
                .binary_search_by_key(&report.listener, |row| row.person)
                .expect("report prepared for a listener");
            self.preservation[index]
                .visits
                .as_mut()
                .expect("listener has visit preferences")
                .reported = Some(report);
        }
    }
}

fn redundant(target: VisitPreference, speaker: u64, claim: Observation) -> bool {
    target.reported.is_some_and(|prior| {
        claim.at_millis < prior.claim.at_millis
            || (claim == prior.claim && speaker == prior.speaker)
    })
}
