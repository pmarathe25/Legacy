//! Bounded, person-owned alternatives for combining physically reachable components.
use super::*;
use game_mechanics::{Adjustment, Apparatus, Assembly, Part};
use std::num::NonZeroU16;
mod replication;

const PART_SEARCH_LIMIT: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CandidatePart {
    rank: u64,
    item: u64,
    component: u32,
}

fn candidate_parts(
    owner: &Runtime,
    container: Option<&game_lots::Container>,
    now: u64,
    seed: u64,
    round: u64,
) -> Vec<CandidatePart> {
    let mut parts = Vec::with_capacity(PART_SEARCH_LIMIT + 1);
    for lot in container.into_iter().flat_map(|holder| &holder.lots) {
        let Some(item) = lot.item.filter(|&item| owner.world.can_attach_part(item)) else {
            continue;
        };
        if lot.expires_at.is_some_and(|expires| expires <= now) {
            continue;
        }
        let index = owner
            .materials_by_good
            .partition_point(|row| row.good < lot.good);
        let Some(row) = owner
            .materials_by_good
            .get(index)
            .filter(|row| row.good == lot.good)
        else {
            continue;
        };
        let candidate = CandidatePart {
            rank: game_genetics::random(seed, item, round),
            item,
            component: row.component,
        };
        let position = parts.partition_point(|part| *part < candidate);
        if position < PART_SEARCH_LIMIT {
            parts.insert(position, candidate);
            parts.truncate(PART_SEARCH_LIMIT);
        }
    }
    parts
}

fn assemble(
    seed: u64,
    round: u64,
    actor: u64,
    input: CandidatePart,
    outputs: &[CandidatePart],
    chain: bool,
) -> Assembly {
    let mut id = game_genetics::random(seed ^ 0x6d65_6368_6465_7369, actor, round);
    if chain {
        id = game_genetics::random(id, 0x0063_6861_696e, 0);
    }
    for part in std::iter::once(&input).chain(outputs) {
        id = game_genetics::random(id, part.item, u64::from(part.component));
    }
    let part = |proposal: CandidatePart, parent, share_per_mille| Part {
        id: proposal.item,
        component: proposal.component,
        parent,
        share_per_mille,
        adjustment: None,
        broken: false,
    };
    let mut parts = Vec::with_capacity(outputs.len() + 1);
    parts.push(part(input, None, 1000));
    let share_per_mille = if chain {
        1000
    } else {
        1000 / outputs.len() as u16
    };
    let mut parent = input.item;
    for &output in outputs {
        parts.push(part(output, Some(parent), share_per_mille));
        if chain {
            parent = output.item;
        }
    }
    parts.sort_unstable_by_key(|row| row.id);
    Assembly {
        actor,
        apparatus: Apparatus {
            id: id.max(1),
            parts: std::sync::Arc::new(parts),
        },
        replica: None,
    }
}

fn adjustment_choices(
    owner: &Runtime,
    designs: &[Assembly],
    preferences: &MechanicalDesignPreferences,
) -> Vec<Assembly> {
    let Some((design, index, span)) = designs
        .iter()
        .filter(|design| design.replica.is_none())
        .find_map(|design| {
            let index = design
                .apparatus
                .parts
                .iter()
                .position(|part| part.parent.is_none())?;
            let span = owner
                .world
                .adjustment_span(design.apparatus.parts[index].component)?;
            (span.get() > 1).then_some((design, index, span))
        })
    else {
        return Vec::new();
    };
    let unit = NonZeroU16::MIN;
    let alternatives = [
        (span, unit, preferences.force_geometry_value),
        (unit, span, preferences.travel_geometry_value),
    ];
    alternatives
        .into_iter()
        .filter_map(|(drive, driven, value)| {
            value?;
            let mut design = design.clone();
            let part = &mut std::sync::Arc::make_mut(&mut design.apparatus.parts)[index];
            part.adjustment = Some(Adjustment { drive, driven });
            let id = game_genetics::random(
                design.apparatus.id ^ 0x6164_6a75_7374_6d74,
                u64::from(drive.get()),
                u64::from(driven.get()),
            )
            .max(1);
            design.apparatus.id = id;
            owner.world.design_by_id(id).is_none().then_some(design)
        })
        .collect()
}

impl CoreHost {
    /// Generate a bounded set of viable shapes without inspecting component ratings.
    pub fn preview_mechanical_designs(
        &self,
        designers: &[u64],
        occupied: &[u64],
    ) -> Result<Vec<Assembly>, String> {
        if designers.par_windows(2).any(|row| row[0] >= row[1])
            || occupied.par_windows(2).any(|row| row[0] >= row[1])
        {
            return Err("invalid mechanical design people".into());
        }
        let Some(owner) = self.mechanics.as_ref().filter(|_| !designers.is_empty()) else {
            return Ok(Vec::new());
        };
        self.core.elapsed_millis().ok_or("no physical interval")?;
        let round = self.core.decision_time_key();
        let now = self.core.physical.lot_instant(self.core.physical.tick());
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        let mut stores: Vec<_> = if self.walking().is_some() {
            designers
                .par_iter()
                .filter_map(|&id| self.mechanical_workshop(id))
                .collect()
        } else {
            Vec::new()
        };
        stores.par_sort_unstable();
        stores.dedup();
        let workshop_parts: Vec<_> = stores
            .into_par_iter()
            .map(|id| {
                let container = self.core.physical.custody(game_lots::Place::Inventory(id));
                (
                    id,
                    candidate_parts(owner, container, now, self.core.seed ^ id, round),
                )
            })
            .collect();
        let mut designs: Vec<_> = designers
            .par_iter()
            .flat_map_iter(|&actor| {
                (|| {
                    let person = indexed(&self.core.people, actor, |row| row.id)?;
                    if person.controlled
                        || person.health == 0
                        || person.region.is_none()
                        || occupied.binary_search(&actor).is_ok()
                        || active.contains(&actor)
                    {
                        return None;
                    }
                    let container = self.core.physical.custody(game_lots::Place::Person(actor));
                    let parts =
                        candidate_parts(owner, container, now, self.core.seed ^ actor, round);
                    let shared = (!workshop_parts.is_empty())
                        .then(|| self.mechanical_workshop(actor))
                        .flatten()
                        .and_then(|id| indexed(&workshop_parts, id, |row| row.0))
                        .map(|row| row.1.as_slice());
                    let considers_chain = indexed(&owner.memories, actor, |row| row.person)
                        .and_then(|memory| memory.design.as_ref())
                        .is_some_and(|preferences| preferences.chain_value.is_some());
                    let mut designs = Vec::new();
                    for parts in std::iter::once(parts.as_slice()).chain(shared) {
                        for &input in parts {
                            for &output in parts.iter().filter(|output| output.item != input.item) {
                                designs.push(assemble(
                                    self.core.seed,
                                    round,
                                    actor,
                                    input,
                                    &[output],
                                    false,
                                ));
                            }
                        }
                        if let Some(parts) = parts.get(..3) {
                            for &input in parts {
                                let outputs: Vec<_> = parts
                                    .iter()
                                    .copied()
                                    .filter(|part| part.item != input.item)
                                    .collect();
                                designs.push(assemble(
                                    self.core.seed,
                                    round,
                                    actor,
                                    input,
                                    &outputs,
                                    false,
                                ));
                                if considers_chain {
                                    designs.push(assemble(
                                        self.core.seed,
                                        round,
                                        actor,
                                        input,
                                        &outputs,
                                        true,
                                    ));
                                    designs.push(assemble(
                                        self.core.seed,
                                        round,
                                        actor,
                                        input,
                                        &[outputs[1], outputs[0]],
                                        true,
                                    ));
                                }
                            }
                        }
                    }
                    if let Some(container) = container
                        && let Some(memory) = indexed(&owner.memories, actor, |row| row.person)
                        && let Some(preferences) = &memory.design
                        && (preferences.copy_value.is_some()
                            || preferences.witnessed_copy_value.is_some())
                    {
                        designs.extend(replication::candidates(
                            self,
                            owner,
                            memory,
                            preferences,
                            container,
                        ));
                    }
                    designs.retain(|design| {
                        owner.world.accepts_connections(&design.apparatus)
                            && owner.world.design_by_id(design.apparatus.id).is_none()
                    });
                    if let Some(preferences) = indexed(&owner.memories, actor, |row| row.person)
                        .and_then(|memory| memory.design.as_ref())
                        .filter(|preferences| {
                            preferences.force_geometry_value.is_some()
                                || preferences.travel_geometry_value.is_some()
                        })
                    {
                        let adjusted = adjustment_choices(owner, &designs, preferences);
                        designs.extend(adjusted);
                    }
                    Some(designs)
                })()
                .unwrap_or_default()
            })
            .collect();
        designs.par_sort_unstable_by_key(|design| (design.actor, design.apparatus.id));
        designs.dedup_by_key(|design| (design.actor, design.apparatus.id));
        Ok(designs)
    }

    pub(in crate::core_interval::host) fn mechanical_design_value(&self, design: &Assembly) -> i64 {
        let Some(memory) = self
            .mechanics
            .as_ref()
            .and_then(|owner| indexed(&owner.memories, design.actor, |row| row.person))
            .filter(|memory| memory.design.is_some())
        else {
            return 1;
        };
        let preferences = memory.design.as_ref().expect("design preferences checked");
        let input = design
            .apparatus
            .parts
            .iter()
            .find(|part| part.parent.is_none())
            .expect("generated root");
        let input_value = indexed(&preferences.inputs, u64::from(input.component), |row| {
            u64::from(row.component)
        })
        .map_or(0, |row| row.value);
        let extra_parts = design.apparatus.parts.len().saturating_sub(2) as i64;
        let chain_value = preferences
            .chain_value
            .filter(|_| {
                design
                    .apparatus
                    .parts
                    .iter()
                    .any(|part| part.parent.is_some_and(|parent| parent != input.id))
            })
            .unwrap_or(0);
        let adjustment_value = input
            .adjustment
            .and_then(|setting| {
                if setting.drive > setting.driven {
                    preferences.force_geometry_value
                } else if setting.drive < setting.driven {
                    preferences.travel_geometry_value
                } else {
                    None
                }
            })
            .unwrap_or(0);
        1i64.saturating_add(input_value)
            .saturating_add(adjustment_value)
            .saturating_add(preferences.extra_part_value.saturating_mul(extra_parts))
            .saturating_add(chain_value)
            .saturating_add(
                design
                    .replica
                    .as_ref()
                    .and_then(|replica| memory.replica_value(replica.source))
                    .unwrap_or(0),
            )
    }
}
