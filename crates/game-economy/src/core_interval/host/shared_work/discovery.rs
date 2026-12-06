//! Bounded discovery of real local crew work for individual choice.
use super::*;
use game_economy_work::shared::{DiscoveredWork, Discovery, Preference};
use game_lot_runtime::{Phase, Work};

const VISIBLE_JOBS: usize = 8;

pub(super) fn find(
    host: &CoreHost,
    profiles: &[Discovery],
    busy: &[u64],
    scope: CrewScope<'_>,
    allowed: &(impl Fn(u64, u64) -> bool + Sync),
) -> Vec<DiscoveredWork> {
    let available: Vec<_> = profiles
        .par_iter()
        .filter_map(|profile| {
            let person = host.core.person(profile.person)?;
            let region = person.region?;
            (!person.controlled && person.health > 0 && busy.binary_search(&person.id).is_err())
                .then_some((profile, person, region))
        })
        .collect();
    if available.is_empty() {
        return Vec::new();
    }
    let work = host.core.physical.work();
    let by_id = |job: &u64| {
        work.binary_search_by_key(job, |row| row.job.id)
            .ok()
            .map(|index| &work[index])
    };
    let category = |job: &Work| (job.job.region, job.job.recipe);
    let running = |job: &&Work| {
        job.phase == Phase::Working
            && job.job.remaining > 0
            && !host.work_is_voluntarily_paused(job.job.id)
    };
    let mut visible: Vec<_> = match scope {
        CrewScope::Local => {
            let mut regions: Vec<_> = available
                .par_iter()
                .map(|&(profile, _, region)| (region, profile.recipe))
                .collect();
            regions.par_sort_unstable();
            regions.dedup();
            work.par_iter()
                .filter(running)
                .filter(|job| regions.binary_search(&category(job)).is_ok())
                .collect()
        }
        CrewScope::Opened(jobs) => jobs.par_iter().filter_map(by_id).filter(running).collect(),
        CrewScope::Selected(_) => Vec::new(),
    };
    visible.par_sort_unstable_by_key(|job| (category(job), job.job.id));
    let opinions = host.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
    let round = host.core.decision_time_key();
    available
        .par_iter()
        .flat_map_iter(|&(profile, person, region)| {
            let mut choices = Vec::new();
            let mut consider = |job: &Work| {
                let lead = job.job.worker;
                if lead == person.id
                    || !running(&job)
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
            if let CrewScope::Selected(selected) = scope {
                if let Some(job) = selected
                    .binary_search_by_key(&person.id, |row| row.0)
                    .ok()
                    .and_then(|index| by_id(&selected[index].1))
                {
                    consider(job);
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
