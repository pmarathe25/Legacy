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
    active: Vec<Episode>,
    earlier: Vec<Episode>,
}

struct Episode {
    first_year: u64,
    last_year: u64,
    founding_members: Vec<u64>,
    latest_members: Vec<u64>,
    latest_links: usize,
    peak_size: usize,
    roster_changes: u64,
}

impl Episode {
    fn new(first_year: u64, last_year: u64, members: Vec<u64>, links: usize) -> Self {
        Self {
            first_year,
            last_year,
            founding_members: members.clone(),
            peak_size: members.len(),
            latest_members: members,
            latest_links: links,
            roster_changes: 0,
        }
    }

    fn observe(&mut self, year: u64, members: Vec<u64>, links: usize) {
        self.roster_changes += u64::from(self.latest_members != members);
        self.peak_size = self.peak_size.max(members.len());
        self.latest_members = members;
        self.latest_links = links;
        self.last_year = year;
    }

    fn rank(&self) -> (Reverse<u64>, Reverse<usize>, u64, &[u64]) {
        (
            Reverse(self.last_year - self.first_year),
            Reverse(self.peak_size),
            self.first_year,
            &self.latest_members,
        )
    }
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
            let by_member: BTreeMap<_, _> = self
                .active
                .iter()
                .enumerate()
                .flat_map(|(index, episode)| {
                    let size = episode.latest_members.len();
                    episode
                        .latest_members
                        .iter()
                        .map(move |&member| (member, (index, size)))
                })
                .collect();
            let mut prior: Vec<_> = self.active.drain(..).map(Some).collect();

            for (members, links) in groups(&self.previous, &self.current) {
                let mut overlap = BTreeMap::<_, usize>::new();
                for prior_group in members.iter().filter_map(|member| by_member.get(member)) {
                    *overlap.entry(*prior_group).or_default() += 1;
                }
                // Disjoint groups can have at most one mutual strict majority.
                // An even split or merger starts new episodes.
                let continuation = overlap.into_iter().find_map(|((index, old_size), count)| {
                    (count > old_size / 2 && count > members.len() / 2).then_some(index)
                });
                let episode =
                    if let Some(mut episode) = continuation.and_then(|id| prior[id].take()) {
                        episode.observe(year, members, links);
                        episode
                    } else {
                        Episode::new(previous, year, members, links)
                    };
                self.active.push(episode);
            }
            self.earlier.extend(prior.into_iter().flatten());
        } else {
            self.earlier.append(&mut self.active);
        }
        self.earlier
            .sort_unstable_by(|a, b| a.rank().cmp(&b.rank()));
        self.earlier.truncate(10);
        self.latest_year = Some(year);
        self.previous = std::mem::take(&mut self.current);
    }

    pub(super) fn summary(&self) -> Vec<Value> {
        let mut rows: Vec<_> = self.active.iter().chain(&self.earlier).collect();
        rows.sort_unstable_by(|a, b| a.rank().cmp(&b.rank()));
        rows.into_iter()
            .take(10)
            .map(|episode| {
                json!({
                    "people": episode.latest_members,
                    "founding_people": episode.founding_members,
                    "first_year": episode.first_year,
                    "last_year": episode.last_year,
                    "latest_recurring_links": episode.latest_links,
                    "peak_size": episode.peak_size,
                    "roster_changes": episode.roster_changes,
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
                "people": [1, 2, 3], "founding_people": [1, 2, 3], "first_year": 1, "last_year": 3,
                "peak_size": 3, "roster_changes": 0,
                "latest_recurring_links": 2, "observed_through_latest_year": true,
            })]
        );
        networks.close_year(4);
        assert_eq!(networks.summary()[0]["observed_through_latest_year"], false);
        assert_eq!(networks.summary()[0]["last_year"], 3);
    }

    #[test]
    fn preserves_a_network_through_turnover_then_reports_its_disappearance() {
        let mut networks = Networks::default();
        for (year, links) in [
            (1, &[(1, 2), (2, 3)][..]),
            (2, &[(1, 2), (2, 3), (2, 4)][..]),
            (3, &[(1, 2), (2, 4)][..]),
            (4, &[][..]),
        ] {
            for &(a, b) in links {
                networks.record(a, b);
            }
            networks.close_year(year);
        }
        assert_eq!(
            networks.summary(),
            [json!({
                "people": [1, 2, 4], "founding_people": [1, 2, 3], "first_year": 1, "last_year": 3,
                "peak_size": 3, "roster_changes": 1, "latest_recurring_links": 2,
                "observed_through_latest_year": false,
            })]
        );
    }

    #[test]
    fn an_even_split_leaves_two_new_networks_without_an_assigned_successor() {
        let mut networks = Networks::default();
        for year in 1..=3 {
            for (a, b) in [(1, 2), (2, 3), (4, 5), (5, 6)] {
                networks.record(a, b);
            }
            if year <= 2 {
                networks.record(3, 4);
            }
            networks.close_year(year);
        }
        let summary = networks.summary();
        assert_eq!(summary.len(), 3);
        assert_eq!(summary[0]["people"], json!([1, 2, 3, 4, 5, 6]));
        assert_eq!(summary[0]["last_year"], 2);
        assert_eq!(summary[0]["observed_through_latest_year"], false);
        assert_eq!(summary[1]["first_year"], 2);
        assert_eq!(summary[1]["people"], json!([1, 2, 3]));
        assert_eq!(summary[2]["first_year"], 2);
        assert_eq!(summary[2]["people"], json!([4, 5, 6]));
    }
}
