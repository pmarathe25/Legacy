//! Derive an actuator's minimum usable effort from the outlet load.
use super::*;

pub(super) fn applied_force(
    machine: &Apparatus,
    topology: &[SolveNode],
    catalog: &Catalog,
    target: usize,
    request: Experiment,
    missing: &[u64],
) -> u64 {
    if request.load_force == 0 {
        return request.input_force;
    }
    minimum_force(machine, topology, catalog, target, request, missing)
        .map_or(request.input_force, |force| force.min(request.input_force))
}

fn minimum_force(
    machine: &Apparatus,
    topology: &[SolveNode],
    catalog: &Catalog,
    mut target: usize,
    request: Experiment,
    missing: &[u64],
) -> Option<u64> {
    let mut path = SmallVec::<[SolveNode; 8]>::new();
    for node in topology.iter().rev() {
        if node.part == target {
            let part = &machine.parts[node.part];
            if part.broken || missing.binary_search(&part.id).is_ok() {
                return None;
            }
            path.push(*node);
            if let Some(parent) = node.parent {
                target = parent;
            } else {
                break;
            }
        }
    }

    let mut travels = SmallVec::<[(u64, u64); 8]>::new();
    let mut input = request.input_distance;
    for node in path.iter().rev() {
        let component = &catalog.components[node.component];
        let output = output_distance(component, input).ok()?;
        if output == 0 {
            return None;
        }
        travels.push((input, output));
        input = output;
    }

    let mut needed = request.load_force;
    for (node, &(input, output)) in path.iter().zip(travels.iter().rev()) {
        let component = &catalog.components[node.component];
        let efficiency = u128::from(component.efficiency_per_mille);
        let ratio_need =
            (u128::from(needed) * u128::from(component.force_ratio_denominator) * 1000)
                .div_ceil(u128::from(component.force_ratio_numerator) * efficiency);
        let output_work = u128::from(needed) * u128::from(output);
        let work_need = ((output_work / efficiency)
            .saturating_mul(1000)
            .saturating_add(((output_work % efficiency) * 1000).div_ceil(efficiency)))
        .div_ceil(u128::from(input));
        let local = u64::try_from(ratio_need.max(work_need)).ok()?;
        let share = u128::from(machine.parts[node.part].share_per_mille);
        needed = u64::try_from((u128::from(local) * 1000).div_ceil(share)).ok()?;
    }
    Some(needed)
}

pub(super) fn output_distance(component: &Component, distance: u64) -> Result<u64, &'static str> {
    u64::try_from(
        u128::from(distance) * u128::from(component.force_ratio_denominator)
            / u128::from(component.force_ratio_numerator),
    )
    .map_err(|_| "mechanical travel overflow")
}
