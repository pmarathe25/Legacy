//! Identify recurring ties across complete years of observed cooperation.
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

type Links = BTreeSet<(u64, u64)>;

#[derive(Default)]
pub(super) struct Networks {
    current: Links,
    previous: Links,
    latest_year: Option<u64>,
    active: BTreeMap<Vec<u64>, Episode>,
    earlier: Vec<(Vec<u64>, Episode)>,
}

#[derive(Clone, Copy)]
struct Episode {
    first_year: u64,
    last_year: u64,
    latest_links: usize,
}

fn groups(previous: &Links, current: &Links) -> Vec<(Vec<u64>, usize)> {
    let mut neighbors = BTreeMap::<u64, Vec<u64>>::new();
    for &(a, b) in previous.intersection(current) {
        neighbors.entry(a).or_default().push(b);
        neighbors.entry(b).or_default().push(a);
    }
    let mut visited = BTreeSet::new();
    let mut groups = Vec::new();
    for &person in neighbors.keys() {
        if !visited.insert(person) {
            continue;
        }
        let mut pending = vec![person];
        let mut members = Vec::new();
        let mut degrees = 0;
        while let Some(member) = pending.pop() {
            members.push(member);
            degrees += neighbors[&member].len();
            pending.extend(
                neighbors[&member]
                    .iter()
                    .copied()
                    .filter(|id| visited.insert(*id)),
            );
        }
        if members.len() >= 3 {
            members.sort_unstable();
            groups.push((members, degrees / 2));
        }
    }
    groups
}

impl Networks {
    pub(super) fn record(&mut self, a: u64, b: u64) {
        self.current.insert((a.min(b), a.max(b)));
    }

    pub(super) fn close_year(&mut self, year: u64) {
        if let Some(previous) = self.latest_year
            && previous.checked_add(1) == Some(year)
        {
            let mut active = BTreeMap::new();
            for (members, links) in groups(&self.previous, &self.current) {
                let first_year = self
                    .active
                    .remove(&members)
                    .map_or(previous, |episode| episode.first_year);
                active.insert(
                    members,
                    Episode {
                        first_year,
                        last_year: year,
                        latest_links: links,
                    },
                );
            }
            self.earlier.extend(std::mem::take(&mut self.active));
            self.active = active;
        } else {
            self.earlier.extend(std::mem::take(&mut self.active));
        }
        self.earlier
            .sort_unstable_by(|(members_a, a), (members_b, b)| {
                (
                    Reverse(a.last_year - a.first_year),
                    Reverse(members_a.len()),
                    a.first_year,
                    members_a,
                )
                    .cmp(&(
                        Reverse(b.last_year - b.first_year),
                        Reverse(members_b.len()),
                        b.first_year,
                        members_b,
                    ))
            });
        self.earlier.truncate(10);
        self.latest_year = Some(year);
        self.previous = std::mem::take(&mut self.current);
    }

    pub(super) fn summary(&self) -> Vec<Value> {
        let mut rows: Vec<_> = self
            .active
            .iter()
            .chain(
                self.earlier
                    .iter()
                    .map(|(members, episode)| (members, episode)),
            )
            .collect();
        rows.sort_unstable_by_key(|&(members, episode)| {
            (
                Reverse(episode.last_year - episode.first_year),
                Reverse(members.len()),
                episode.first_year,
                members,
            )
        });
        rows.into_iter()
            .take(10)
            .map(|(members, episode)| {
                json!({
                    "people": members,
                    "first_year": episode.first_year,
                    "last_year": episode.last_year,
                    "latest_recurring_links": episode.latest_links,
                    "observed_through_latest_year": Some(episode.last_year) == self.latest_year,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repeated_links_in_complete_years_connect_a_network() {
        let mut networks = Networks::default();
        for year in 1..=3 {
            networks.record(1, 2);
            networks.record(2, 1);
            networks.record(3, 2);
            networks.record(8, 9);
            if year == 2 {
                networks.record(3, 8);
            }
            networks.close_year(year);
        }
        assert_eq!(
            networks.summary(),
            [json!({
                "people": [1, 2, 3], "first_year": 1, "last_year": 3,
                "latest_recurring_links": 2, "observed_through_latest_year": true,
            })]
        );
        networks.close_year(4);
        assert_eq!(networks.summary()[0]["observed_through_latest_year"], false);
        assert_eq!(networks.summary()[0]["last_year"], 3);
    }
}
