//! Material operations that publish only after a real apparatus delivers the work.
use super::*;
use game_lots::{Creation, Movement, Place};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalProcess {
    pub id: u32,
    pub input: u32,
    pub input_quantity: u64,
    pub output: u32,
    pub output_quantity: u64,
    pub required_force: u64,
    pub required_travel: u64,
}

pub(super) fn load_force(
    request: &MechanicalLoadRequest,
    materials: &[MechanicalLoadMaterial],
    processes: &[MechanicalProcess],
) -> Option<u64> {
    if let Some(process) = request.process {
        let operation = find(processes, process)?;
        let input = request.movement;
        let bag = Place::Person(request.actor);
        return (input.from == bag
            && input.to == Some(bag)
            && input.good == operation.input
            && input.quantity == operation.input_quantity
            && request.required_travel >= operation.required_travel)
            .then_some(operation.required_force);
    }
    materials
        .binary_search_by_key(&request.movement.good, |row| row.good)
        .ok()
        .and_then(|index| {
            materials[index]
                .force_per_unit
                .checked_mul(request.movement.quantity)
        })
}

pub(super) fn find(processes: &[MechanicalProcess], id: u32) -> Option<&MechanicalProcess> {
    processes
        .binary_search_by_key(&id, |row| row.id)
        .ok()
        .map(|index| &processes[index])
}

pub(super) fn available(host: &CoreHost, input: Movement) -> bool {
    let tick = host.core.physical.lot_instant(host.core.physical.tick());
    host.core
        .physical
        .custody(input.from)
        .is_some_and(|container| {
            let mut remaining = input.quantity;
            container.lots.iter().any(|lot| {
                if lot.good == input.good
                    && lot.item == input.item
                    && input.batch.is_none_or(|batch| lot.batch == Some(batch))
                    && lot.expires_at.is_none_or(|expiry| expiry > tick)
                {
                    remaining = remaining.saturating_sub(lot.quantity);
                }
                remaining == 0
            })
        })
}

pub(super) fn stage(
    host: &CoreHost,
    operation: &MechanicalProcess,
    movement: &mut Movement,
) -> Result<Creation, String> {
    let holder = movement.from;
    movement.to = None;
    let now = host.core.physical.lot_instant(host.core.physical.tick());
    host.core.physical.catalog().creation(
        movement
            .id
            .checked_add(1)
            .ok_or("mechanical output leg overflow")?,
        holder,
        operation.output,
        operation.output_quantity,
        now,
    )
}
