//! Bounded discovery of real local crew work for individual choice.
use super::*;
use game_economy_work::shared::{DiscoveredWork, Discovery, Preference};
use game_lot_runtime::{Phase, Work};

const VISIBLE_JOBS: usize = 8;

pub(super) fn find(
    host: &CoreHost,
    profiles: &[Discovery],
    busy: &[u64],
    selected: Option<&[(u64, u64)]>,
    allowed: &(impl Fn(u64, u64) -> bool + Sync),
) -> Vec<DiscoveredWork> {
    if profiles.is_empty() {
        return Vec::new();
    }
    let work = host.core.physical.work();
    let mut visible: Vec<_> = if selected.is_none() {
        work.par_iter()
            .filter(|row| row.phase == Phase::Working)
            .collect()
    } else {
        Vec::new()
    };
    let category = |job: &Work| (job.job.region, job.job.recipe);
    visible.par_sort_unstable_by_key(|job| (category(job), job.job.id));
    let opinions = host.opinions.as_ref().map(game_opinions::Opinions::index);
    let round = host.core.decision_time_key();
    profiles
        .par_iter()
        .flat_map_iter(|profile| {
            let mut choices = Vec::new();
            let Some(person) = host.core.person(profile.person).filter(|person| {
                !person.controlled && person.health > 0 && busy.binary_search(&person.id).is_err()
            }) else {
                return choices;
            };
            let Some(region) = person.region else {
                return choices;
            };
            let mut consider = |job: &Work| {
                let lead = job.job.worker;
                if lead == person.id
                    || job.phase != Phase::Working
                    || category(job) != (region, profile.recipe)
                    || !allowed(person.id, job.job.id)
                    || !host.same_local_endpoint(person.id, lead)
                {
                    return;
                }
                let (affinity, trust) = opinions.as_ref().map_or((0, 0), |index| {
                    let (trust, affinity, _, _) = index.subjective(person.id, lead);
                    (affinity, trust)
                });
                let value = i128::from(affinity) * i128::from(profile.affinity_weight)
                    + i128::from(trust) * i128::from(profile.trust_weight)
                    + 1;
                choices.push(DiscoveredWork {
                    preference: Preference {
                        person: person.id,
                        lead,
                        recipe: profile.recipe,
                        willing: profile.willing,
                        fear_at_least: profile.fear_at_least,
                        obligation_at_least: profile.obligation_at_least,
                        disregard_claims: profile.disregard_claims,
                    },
                    value: value.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
                });
            };
            if let Some(selected) = selected {
                if let Some(index) = selected
                    .binary_search_by_key(&person.id, |row| row.0)
                    .ok()
                    .and_then(|index| {
                        work.binary_search_by_key(&selected[index].1, |row| row.job.id)
                            .ok()
                    })
                {
                    consider(&work[index]);
                }
            } else {
                let first = visible.partition_point(|job| category(job) < (region, profile.recipe));
                let last = visible.partition_point(|job| category(job) <= (region, profile.recipe));
                let local = &visible[first..last];
                let start = game_genetics::random(host.core.seed, person.id, round)
                    .checked_rem(local.len() as u64)
                    .unwrap_or(0) as usize;
                for slot in 0..local.len().min(VISIBLE_JOBS) {
                    consider(local[(start + slot) % local.len()]);
                }
            }
            choices
        })
        .collect()
}
