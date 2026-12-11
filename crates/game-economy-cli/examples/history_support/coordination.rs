//! Track people around whom actual cooperation concentrates in the archive.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct History {
    people: BTreeMap<u64, Series>,
    networks: super::networks::Networks,
}

#[derive(Clone, Copy)]
pub(super) enum Evidence {
    Crew,
    Delivery,
    Gift,
    Trade,
    Project,
    Expedition,
}

struct Series {
    first_year: u64,
    latest_year: u64,
    active_years: u64,
    collaborators: BTreeSet<u64>,
    gift_sources: BTreeSet<u64>,
    trade_partners: BTreeSet<u64>,
    peak: (u64, BTreeSet<u64>),
    crew_choices: u64,
    delivery_ties: u64,
    gift_ties: u64,
    trade_ties: u64,
    project_contributions: u64,
    departures_after_invitations: u64,
}

impl Series {
    fn new(year: u64) -> Self {
        Self {
            first_year: year,
            latest_year: year,
            active_years: 1,
            collaborators: BTreeSet::new(),
            gift_sources: BTreeSet::new(),
            trade_partners: BTreeSet::new(),
            peak: (year, BTreeSet::new()),
            crew_choices: 0,
            delivery_ties: 0,
            gift_ties: 0,
            trade_ties: 0,
            project_contributions: 0,
            departures_after_invitations: 0,
        }
    }

    fn observe(&mut self, collaborator: u64, year: u64, evidence: Evidence) {
        if year > self.latest_year {
            if self.collaborators.len() > self.peak.1.len() {
                self.peak = (self.latest_year, std::mem::take(&mut self.collaborators));
            } else {
                self.collaborators.clear();
            }
            self.latest_year = year;
            self.active_years += 1;
            self.gift_sources.clear();
            self.trade_partners.clear();
        }
        self.collaborators.insert(collaborator);
        match evidence {
            Evidence::Crew => self.crew_choices += 1,
            Evidence::Delivery => self.delivery_ties += 1,
            Evidence::Gift => self.gift_ties += u64::from(self.gift_sources.insert(collaborator)),
            Evidence::Trade => self.trade_ties += u64::from(self.trade_partners.insert(collaborator)),
            Evidence::Project => self.project_contributions += 1,
            Evidence::Expedition => self.departures_after_invitations += 1,
        }
    }

    fn peak(&self) -> (u64, &BTreeSet<u64>) {
        if self.collaborators.len() > self.peak.1.len() {
            (self.latest_year, &self.collaborators)
        } else {
            (self.peak.0, &self.peak.1)
        }
    }
}

impl History {
    pub(super) fn observe(
        &mut self,
        person: u64,
        collaborator: u64,
        year: u64,
        evidence: Evidence,
    ) {
        if person != 0 && collaborator != 0 && person != collaborator {
            self.networks.record(person, collaborator);
            self.people
                .entry(person)
                .or_insert_with(|| Series::new(year))
                .observe(collaborator, year, evidence);
        }
    }

    pub(super) fn close_year(&mut self, year: u64) {
        self.networks.close_year(year);
    }

    pub(super) fn networks(&self) -> Vec<Value> {
        self.networks.summary()
    }

    pub(super) fn summary(&self) -> Vec<Value> {
        let mut rows: Vec<_> = self
            .people
            .iter()
            .filter(|(_, row)| row.active_years >= 2 && row.peak().1.len() >= 2)
            .collect();
        rows.sort_unstable_by_key(|&(person, row)| {
            (
                std::cmp::Reverse(row.active_years),
                std::cmp::Reverse(row.peak().1.len()),
                *person,
            )
        });
        rows.into_iter()
            .take(10)
            .map(|(&person, row)| {
                let (peak_year, peak_people) = row.peak();
                json!({
                    "person": person, "first_year": row.first_year, "latest_year": row.latest_year,
                    "active_years": row.active_years, "peak_year": peak_year,
                    "peak_collaborators": peak_people.len(), "peak_people": peak_people,
                    "latest_people": row.collaborators, "crew_choices": row.crew_choices,
                    "annual_delivery_ties": row.delivery_ties, "annual_gift_ties": row.gift_ties,
                    "annual_trade_ties": row.trade_ties,
                    "project_contributions": row.project_contributions,
                    "departures_after_invitations": row.departures_after_invitations,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_peaks_and_latest_evidence_come_from_distinct_collaborators() {
        let mut history = History::default();
        history.observe(1, 2, 2, Evidence::Crew);
        history.observe(1, 2, 2, Evidence::Delivery);
        history.observe(1, 3, 2, Evidence::Crew);
        history.observe(1, 1, 3, Evidence::Crew);
        history.observe(5, 6, 3, Evidence::Crew);
        history.observe(5, 7, 3, Evidence::Crew);
        history.observe(1, 4, 4, Evidence::Delivery);
        assert_eq!(
            history.summary(),
            [json!({ "person": 1, "first_year": 2,
                "latest_year": 4, "active_years": 2, "peak_year": 2, "peak_collaborators": 2,
                "peak_people": [2, 3], "latest_people": [4],
                "crew_choices": 2, "annual_delivery_ties": 2, "annual_gift_ties": 0,
                "annual_trade_ties": 0, "project_contributions": 0, "departures_after_invitations": 0,
            })]
        );
    }
}
