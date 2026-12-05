use super::*;
use game_mechanics::{MAX_REPLICATION_PARTS, Outcome, Replica};

const RECENT_DESIGNS: usize = 4;

pub(super) fn candidates(
    host: &CoreHost,
    owner: &Runtime,
    memory: &MechanicalMemory,
    preferences: &MechanicalDesignPreferences,
    container: &game_lots::Container,
) -> Vec<Assembly> {
    let actor = memory.person;
    let round = host.core.decision_time_key();
    let now = host.core.physical.lot_instant(host.core.physical.tick());
    let seed = host.core.seed ^ 0x7265_706c_6963_6100;
    let firsthand = preferences.copy_value.into_iter().flat_map(|value| {
        memory.observations.iter().filter_map(move |trial| {
            (trial.outcome != Outcome::Contended).then_some((value, trial.tick, trial.apparatus))
        })
    });
    let demonstrations = preferences
        .witnessed_copy_value
        .into_iter()
        .flat_map(|value| {
            memory
                .witnessed
                .iter()
                .map(move |trial| (value, trial.tick, trial.apparatus))
        });
    let mut models: Vec<_> = firsthand.chain(demonstrations).collect();
    models.sort_unstable_by_key(|&evidence| std::cmp::Reverse(evidence));
    let mut seen = Vec::with_capacity(RECENT_DESIGNS);
    let mut proposals = Vec::new();
    for (_, _, source) in models {
        if seen.contains(&source) {
            continue;
        }
        seen.push(source);
        if let Some(model) = indexed(owner.world.apparatus(), source, |row| row.id)
            .filter(|model| model.parts.len() <= MAX_REPLICATION_PARTS)
            && let Some(replica) = copy_parts(owner, model, container, now, seed ^ actor, round)
        {
            let id = replica
                .replacements
                .iter()
                .fold(game_genetics::random(seed, actor, round), |id, &item| {
                    game_genetics::random(id, item, model.id)
                })
                .max(1);
            if let Some(apparatus) = replica.rebuild(model, id) {
                proposals.push(Assembly {
                    actor,
                    apparatus,
                    replica: Some(replica),
                });
            }
        }
        if seen.len() == RECENT_DESIGNS {
            break;
        }
    }
    proposals
}

fn copy_parts(
    owner: &Runtime,
    model: &Apparatus,
    container: &game_lots::Container,
    now: u64,
    seed: u64,
    round: u64,
) -> Option<Replica> {
    let mut replacements = Vec::with_capacity(model.parts.len());
    for part in model.parts.iter() {
        let index = owner
            .materials
            .binary_search_by_key(&part.component, |material| material.component)
            .ok()?;
        let good = owner.materials[index].good;
        let item = container
            .lots
            .iter()
            .filter(|lot| lot.good == good && lot.expires_at.is_none_or(|expires| expires > now))
            .filter_map(|lot| lot.item)
            .filter(|item| !owner.owns_part(*item) && !replacements.contains(item))
            .min_by_key(|&item| (game_genetics::random(seed, item, round), item))?;
        replacements.push(item);
    }
    Some(Replica {
        source: model.id,
        replacements,
    })
}
