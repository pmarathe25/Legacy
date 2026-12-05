//! Mechanisms share a physical location when all their parts occupy it together.
use super::*;
use game_economy_local_transport::{Endpoint, walking::Location};
use game_lots::{Movement, Place, Transaction};
use game_mechanics::{Disassembly, DisassemblyOutcome};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSharedApparatus {
    pub store: u64,
    pub apparatus: game_mechanics::Apparatus,
    pub missing_parts: Vec<u64>,
}

impl CoreHost {
    pub(super) fn mechanical_workshop(&self, person: u64) -> Option<u64> {
        match self.local_location(person) {
            Some(Location::At {
                endpoint: Endpoint::Store { id },
                ..
            }) if self.mechanical_store_reachable(person, id) => Some(id),
            _ => None,
        }
    }

    pub(super) fn mechanical_store_reachable(&self, person: u64, store: u64) -> bool {
        let Some(person_row) = self.core.person(person) else {
            return false;
        };
        let Some(region) = person_row.region.filter(|_| person_row.health > 0) else {
            return false;
        };
        if self.held_at(person).is_some() || self.has_tactical_engagement(person) {
            return false;
        }
        let known = self.local_transport.as_ref().is_some_and(|owner| {
            indexed(&owner.stores, store, |row| row.id).is_some_and(|row| row.region == region)
        });
        known
            && self.walking().is_none_or(|owner| {
                owner.location(person, region)
                    == Location::At {
                        region,
                        endpoint: Endpoint::Store { id: store },
                    }
            })
    }

    pub(super) fn mechanical_holder(
        &self,
        person: u64,
        apparatus: &game_mechanics::Apparatus,
    ) -> Option<Place> {
        self.reachable_part_holder(person, apparatus.parts.first()?.id)
    }

    pub(super) fn reachable_part_holder(&self, person: u64, item: u64) -> Option<Place> {
        let place = self.core.physical.item_place(item)?;
        match place {
            Place::Person(holder) if holder == person => Some(place),
            Place::Inventory(store) if self.mechanical_store_reachable(person, store) => {
                Some(place)
            }
            _ => None,
        }
    }

    fn can_disassemble(&self, owner: &Runtime, request: Disassembly, now: u64) -> bool {
        self.core
            .person(request.actor)
            .is_some_and(|person| person.health > 0 && person.region.is_some())
            && self.held_at(request.actor).is_none()
            && !self.has_tactical_engagement(request.actor)
            && owner
                .world
                .apparatus_by_id(request.apparatus)
                .is_some_and(|machine| {
                    parts_present(
                        self.mechanical_holder(request.actor, machine)
                            .and_then(|place| self.core.physical.custody(place)),
                        machine,
                        &owner.materials,
                        now,
                    )
                })
    }

    pub(in crate::core_interval::host) fn preview_mechanical_disassemblies(
        &self,
        people: &[u64],
        occupied: &[u64],
    ) -> Vec<(Disassembly, i64)> {
        let Some(owner) = self.mechanics.as_ref() else {
            return Vec::new();
        };
        let now = self.core.physical.lot_instant(self.core.physical.tick());
        people
            .par_iter()
            .filter(|actor| occupied.binary_search(actor).is_err())
            .flat_map_iter(|&actor| {
                let mut options = Vec::new();
                if let Some(person) = self.core.person(actor).filter(|row| !row.controlled)
                    && let Some(memory) = indexed(&owner.memories, person.id, |row| row.person)
                    && let Some(value) = memory
                        .design
                        .as_ref()
                        .and_then(|plan| plan.disassemble_broken_value)
                {
                    let mut considered: Vec<_> = memory
                        .observations
                        .iter()
                        .filter(|row| !row.broken_parts.is_empty())
                        .map(|row| row.apparatus)
                        .chain(
                            memory
                                .witnessed
                                .iter()
                                .filter(|row| row.outcome == game_mechanics::Outcome::Broken)
                                .map(|row| row.apparatus),
                        )
                        .collect();
                    considered.sort_unstable();
                    considered.dedup();
                    options.extend(considered.into_iter().filter_map(|apparatus| {
                        let request = Disassembly { actor, apparatus };
                        self.can_disassemble(owner, request, now)
                            .then_some((request, value))
                    }));
                }
                options
            })
            .collect()
    }

    /// Release parts in their current custody and preserve the remembered design.
    pub fn disassemble_mechanical_apparatus(
        &mut self,
        requests: &[Disassembly],
        occupied: &[u64],
    ) -> Result<Vec<DisassemblyOutcome>, String> {
        if occupied.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("settle the current event before disassembling an apparatus".into());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is disabled")?;
        let busy = self.choice_busy(occupied);
        let instant = self.core.physical.lot_instant(tick);
        if requests.par_iter().any(|&request| {
            busy.binary_search(&request.actor).is_ok()
                || !self.can_disassemble(owner, request, instant)
        }) {
            return Err(
                "disassembly requires an available actor and the whole apparatus within reach"
                    .into(),
            );
        }
        let draft = owner.world.prepare_disassemblies(
            tick,
            self.core.decision_time_key(),
            self.core.seed,
            requests,
        )?;
        let now = self.core.simulated_millis();
        let owner = self.mechanics.as_mut().expect("mechanics checked");
        let mut results = owner.world.commit_disassemblies(draft)?;
        results
            .par_iter_mut()
            .for_each(|result| result.at_millis = Some(now));
        Ok(results)
    }

    pub fn disassemble_controlled_apparatus(
        &mut self,
        person: u64,
        apparatus: u64,
    ) -> Result<DisassemblyOutcome, String> {
        self.controlled_person(person)?;
        let assisting = self.assisting_people();
        self.disassemble_mechanical_apparatus(
            &[Disassembly {
                actor: person,
                apparatus,
            }],
            &assisting,
        )?
        .into_iter()
        .next()
        .ok_or_else(|| "no disassembly receipt".into())
    }

    pub(in crate::core_interval::host) fn shared_apparatus(
        &self,
        person: u64,
    ) -> Vec<CoreSharedApparatus> {
        let Some(owner) = &self.mechanics else {
            return Vec::new();
        };
        let now = self.core.physical.lot_instant(self.core.physical.tick());
        let in_store = |store| {
            let holder = self.core.physical.custody(Place::Inventory(store));
            owner
                .apparatus_in(holder.into_iter())
                .filter_map(move |machine| {
                    let holder = owner.trial_holder(self, person, machine, now)
                        .filter(|holder| holder.place == Place::Inventory(store))?;
                    let missing_parts = present_parts(holder, machine, &owner.materials, now)
                        .filter_map(|(id, present)| (!present).then_some(id)).collect();
                    Some(CoreSharedApparatus { store, apparatus: machine.clone(), missing_parts })
                })
        };
        if self.walking().is_some() {
            return self
                .mechanical_workshop(person)
                .into_iter()
                .flat_map(in_store)
                .collect();
        }
        let Some(transport) = &self.local_transport else {
            return Vec::new();
        };
        let mut shared: Vec<_> = transport
            .stores
            .par_iter()
            .filter(|store| self.mechanical_store_reachable(person, store.id))
            .flat_map_iter(|store| in_store(store.id))
            .collect();
        shared.par_sort_unstable_by_key(|row| row.apparatus.id);
        shared
    }

    /// Move all parts together so that the apparatus remains usable in its new custody.
    pub fn move_controlled_apparatus(
        &mut self,
        person: u64,
        apparatus: u64,
        store: u64,
        put_down: bool,
    ) -> Result<bool, String> {
        self.controlled_person(person)?;
        if !self.mechanical_store_reachable(person, store) {
            return Err("the apparatus store is outside physical reach".into());
        }
        let busy = self.choice_busy(&[]);
        if busy.binary_search(&person).is_ok()
            || self.assisting_people().binary_search(&person).is_ok()
        {
            return Err("the controlled person is occupied".into());
        }
        if self.core.next_deadline(None)?.after_millis == 0 {
            return Err("settle the current event before moving an apparatus".into());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is disabled")?;
        let machine =
            indexed(owner.world.apparatus(), apparatus, |row| row.id).ok_or("unknown apparatus")?;
        let cargo = Place::Person(person);
        let storage = Place::Inventory(store);
        let (from, to) = if put_down {
            (cargo, storage)
        } else {
            (storage, cargo)
        };
        let now = self.core.physical.lot_instant(self.core.physical.tick());
        if !parts_present(
            self.core.physical.custody(from),
            machine,
            &owner.materials,
            now,
        ) {
            return Err("the matching parts are not together at the source".into());
        }
        let moves = machine
            .parts
            .par_iter()
            .enumerate()
            .map(|(slot, part)| {
                let material = owner
                    .materials
                    .binary_search_by_key(&part.component, |row| row.component)
                    .expect("validated mechanical component");
                Movement {
                    id: slot as u64 + 1,
                    from,
                    to: Some(to),
                    good: owner.materials[material].good,
                    quantity: 1,
                    item: Some(part.id),
                    batch: None,
                }
            })
            .collect();
        let transfer = Transaction {
            id: 1,
            movements: moves,
            creations: Vec::new(),
        };
        let seed = self.core.seed ^ self.core.decision_time_key();
        let draft = self
            .core
            .physical
            .prepare_interval_transfer(&[transfer], seed)?;
        let moved = draft.transactions().first().is_some_and(|row| row.accepted);
        if moved {
            self.core.physical.commit_interval_consumption(draft)?;
        }
        Ok(moved)
    }
}
