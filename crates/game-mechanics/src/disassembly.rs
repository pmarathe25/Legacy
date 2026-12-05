use super::{World, random};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// A person's choice to disconnect every part of an apparatus in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disassembly {
    pub actor: u64,
    pub apparatus: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisassemblyOutcome {
    pub actor: u64,
    pub apparatus: u64,
    pub accepted: bool,
    pub reusable_parts: Vec<u64>,
    pub broken_parts: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_millis: Option<u128>,
}

pub struct DisassemblyDraft {
    instance: u64,
    revision: u64,
    tick: u64,
    slots: Vec<usize>,
    outcomes: Vec<DisassemblyOutcome>,
}

impl World {
    /// Stage disconnection after the caller checks each person's physical reach.
    pub fn prepare_disassemblies(
        &self,
        tick: u64,
        round: u64,
        seed: u64,
        requests: &[Disassembly],
    ) -> Result<DisassemblyDraft, String> {
        if self.state.last_tick.is_some_and(|last| tick < last)
            || self.state.revision.checked_add(1).is_none()
        {
            return Err("invalid mechanics time or revision".into());
        }
        let mut actors: Vec<_> = requests.par_iter().map(|row| row.actor).collect();
        actors.par_sort_unstable();
        if actors.first() == Some(&0) || actors.par_windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("invalid or overlapping disassembly actors".into());
        }
        let mut proposals = requests
            .par_iter()
            .map(|request| {
                self.state
                    .apparatus
                    .binary_search_by_key(&request.apparatus, |row| row.id)
                    .map(|slot| (slot, request))
                    .map_err(|_| "disassembly requires an active apparatus")
            })
            .collect::<Result<Vec<_>, _>>()?;
        proposals.par_sort_unstable_by_key(|&(slot, row)| (slot, row.actor));
        let contests: Vec<_> = proposals
            .par_chunk_by(|left, right| left.0 == right.0)
            .map(|group| {
                let (slot, first) = group[0];
                let priority = |&(_, row): &(usize, &Disassembly)| {
                    (
                        random(
                            seed ^ round.rotate_left(17)
                                ^ row.apparatus
                                ^ row.actor.rotate_left(29),
                        ),
                        row.actor,
                    )
                };
                let winner = if group.len() >= 1024 {
                    group.par_iter().min_by_key(|row| priority(row))
                } else {
                    group.iter().min_by_key(|row| priority(row))
                }
                .map_or(first.actor, |(_, row)| row.actor);
                (slot, winner)
            })
            .collect();
        let mut outcomes: Vec<_> = proposals
            .par_iter()
            .map(|&(slot, row)| {
                let position = contests
                    .binary_search_by_key(&slot, |&(index, _)| index)
                    .expect("prepared disassembly contest");
                let accepted = contests[position].1 == row.actor;
                let (broken_parts, reusable_parts) = self.state.apparatus[slot]
                    .parts
                    .iter()
                    .filter(|_| accepted)
                    .partition::<Vec<_>, _>(|part| part.broken);
                DisassemblyOutcome {
                    actor: row.actor,
                    apparatus: row.apparatus,
                    accepted,
                    broken_parts: broken_parts.into_iter().map(|part| part.id).collect(),
                    reusable_parts: reusable_parts.into_iter().map(|part| part.id).collect(),
                    at_millis: None,
                }
            })
            .collect();
        outcomes.par_sort_unstable_by_key(|row| row.actor);
        Ok(DisassemblyDraft {
            instance: self.instance,
            revision: self.state.revision,
            tick,
            slots: contests.into_iter().map(|(slot, _)| slot).collect(),
            outcomes,
        })
    }

    pub fn commit_disassemblies(
        &mut self,
        draft: DisassemblyDraft,
    ) -> Result<Vec<DisassemblyOutcome>, String> {
        if draft.instance != self.instance
            || draft.revision != self.state.revision
            || self.state.last_tick.is_some_and(|last| draft.tick < last)
        {
            return Err("stale mechanical disassembly draft".into());
        }
        if draft.slots.is_empty() {
            return Ok(draft.outcomes);
        }
        let machines = &mut self.state.apparatus;
        let topology = &mut self.topology;
        let retired = &mut self.state.retired_apparatus;
        if draft.slots.len() <= 8 {
            for &slot in draft.slots.iter().rev() {
                let machine = machines.remove(slot);
                topology.remove(slot);
                let position = retired.partition_point(|row| row.id < machine.id);
                retired.insert(position, machine);
            }
        } else {
            let mut slots = draft.slots.iter().copied().peekable();
            let mut slot = 0;
            machines.retain(|machine| {
                let keep = slots.next_if_eq(&slot).is_none();
                if !keep {
                    retired.push(machine.clone());
                }
                slot += 1;
                keep
            });
            let mut slots = draft.slots.iter().copied().peekable();
            let mut slot = 0;
            topology.retain(|_| {
                let keep = slots.next_if_eq(&slot).is_none();
                slot += 1;
                keep
            });
            retired.par_sort_unstable_by_key(|row| row.id);
        }
        for outcome in draft.outcomes.iter().filter(|row| row.accepted) {
            for part in &outcome.broken_parts {
                self.retired_parts.insert(*part, true);
                self.part_owners.remove(part);
            }
            for part in &outcome.reusable_parts {
                self.retired_parts.insert(*part, false);
                self.part_owners.remove(part);
            }
        }
        self.state.last_tick = Some(draft.tick);
        self.state.revision += 1;
        Ok(draft.outcomes)
    }
}
