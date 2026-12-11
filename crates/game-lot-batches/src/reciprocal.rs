//! Resolve atomic reciprocal swaps with exclusive custody endpoints.
use crate::independent_transfer::after_with_footprints;
use game_lot_model::{
    Container, Lot, Movement, OutcomeBatch, OutcomeChunk, PlaceIndex, State, Transaction,
    TransactionOutcome,
};
use game_lot_planning::{Changes, Draft};
use rayon::prelude::*;
use std::ops::Range;

#[derive(Clone, Copy)]
struct Pair {
    left: usize,
    right: usize,
    transaction: usize,
}

fn valid_leg(leg: Movement) -> bool {
    leg.id != 0
        && leg.quantity != 0
        && leg.item.is_none()
        && leg.batch.is_none()
        && leg.from.accepts(leg.good)
        && leg.to.is_some_and(|to| to.accepts(leg.good))
}

fn supply(container: &Container, good: u32) -> &[Lot] {
    let lots = &container.lots;
    let first = lots.partition_point(|lot| lot.good < good);
    let last = lots.partition_point(|lot| lot.good <= good);
    &lots[first..last]
}

fn transfer(lots: &[Lot], mut remaining: u64, arena: &mut Vec<Lot>) -> Range<usize> {
    let start = arena.len();
    for lot in lots {
        let quantity = remaining.min(lot.quantity);
        arena.push(Lot {
            quantity,
            ..lot.clone()
        });
        remaining -= quantity;
        if remaining == 0 {
            break;
        }
    }
    debug_assert_eq!(remaining, 0);
    start..arena.len()
}

/// The custody owner has checked that no item or thermal treatment is touched
/// and that no expiry is due at the current instant.
pub(super) fn prepare(
    state: &State,
    instance: u64,
    transactions: &[Transaction],
) -> Result<Option<Draft>, String> {
    if transactions.len() < 128 {
        return Ok(None);
    }
    let index = PlaceIndex::new(&state.containers, |container| container.place);
    let pairs: Option<Vec<_>> = transactions
        .par_iter()
        .enumerate()
        .map(|(position, transaction)| {
            let &[a, b] = transaction.movements.as_slice() else {
                return None;
            };
            if transaction.id == 0
                || !transaction.creations.is_empty()
                || a.from == b.from
                || a.to != Some(b.from)
                || b.to != Some(a.from)
                || !valid_leg(a)
                || !valid_leg(b)
            {
                return None;
            }
            let left = index.locate(a.from)?;
            let right = index.locate(b.from)?;
            // The general planner splits scans of unusually large holders.
            if state.containers[left].lots.len() > 256 || state.containers[right].lots.len() > 256 {
                return None;
            }
            Some(Pair {
                left,
                right,
                transaction: position,
            })
        })
        .collect();
    let Some(pairs) = pairs else {
        return Ok(None);
    };

    if transactions
        .par_windows(2)
        .any(|rows| rows[0].id >= rows[1].id)
    {
        let mut ids: Vec<_> = transactions.par_iter().map(|row| row.id).collect();
        ids.par_sort_unstable();
        if ids.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("invalid or duplicate transaction id".into());
        }
    }
    if transactions
        .par_iter()
        .any(|row| row.movements[0].id >= row.movements[1].id)
        || transactions
            .par_windows(2)
            .any(|rows| rows[0].movements[1].id >= rows[1].movements[0].id)
    {
        let mut ids: Vec<_> = transactions
            .par_iter()
            .flat_map_iter(|row| row.movements.iter().map(|leg| leg.id))
            .collect();
        ids.par_sort_unstable();
        if ids.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("duplicate lot movement id".into());
        }
    }

    // Consecutive pairs ordered by endpoint need no endpoint sort. A crossed
    // layout may still contain independent pairs. Verify it using just indices.
    let ordered = |pair: &Pair| (pair.left.min(pair.right), pair.left.max(pair.right));
    let ordered_pairs = pairs
        .par_windows(2)
        .all(|rows| ordered(&rows[0]).1 < ordered(&rows[1]).0);
    if !ordered_pairs {
        let mut endpoints: Vec<_> = pairs
            .par_iter()
            .flat_map_iter(|row| [row.left, row.right])
            .collect();
        endpoints.par_sort_unstable();
        if endpoints.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Ok(None);
        }
    }

    let instant = state.expiry_millis.unwrap_or(state.tick);
    let footprints = &state.footprints;
    state
        .revision
        .checked_add(1)
        .ok_or("lot revision overflow")?;
    let chunk_size = pairs.len().div_ceil(64).clamp(16, 2048);
    let (receipt_parts, (transaction_parts, changes)): (Vec<_>, (Vec<_>, Vec<_>)) = pairs
        .par_chunks(chunk_size)
        .map(|chunk| {
            let mut lots = Vec::with_capacity(chunk.len() * 2);
            let mut headers = Vec::with_capacity(chunk.len() * 2);
            let mut outcomes = Vec::with_capacity(chunk.len());
            let mut changes = Vec::with_capacity(chunk.len() * 2);
            for pair in chunk {
                let transaction = &transactions[pair.transaction];
                let a = transaction.movements[0];
                let b = transaction.movements[1];
                let left = &state.containers[pair.left];
                let right = &state.containers[pair.right];
                let a_stock = supply(left, a.good);
                let b_stock = supply(right, b.good);
                let available = |lots: &[Lot]| lots.iter().map(|lot| lot.quantity).sum::<u64>();
                let a_units = footprints.occupied(a.good, a.quantity);
                let b_units = footprints.occupied(b.good, b.quantity);
                let accepted = available(a_stock) >= a.quantity
                    && available(b_stock) >= b.quantity
                    && b_units <= u128::from(left.capacity - left.used) + a_units
                    && a_units <= u128::from(right.capacity - right.used) + b_units;

                let start = lots.len();
                let (a_range, b_range) = if accepted {
                    let a_range = transfer(a_stock, a.quantity, &mut lots);
                    let b_range = transfer(b_stock, b.quantity, &mut lots);
                    let new_left = after_with_footprints(
                        left,
                        instant,
                        a.good,
                        a.quantity,
                        &lots[b_range.clone()],
                        footprints,
                    );
                    let new_right = after_with_footprints(
                        right,
                        instant,
                        b.good,
                        b.quantity,
                        &lots[a_range.clone()],
                        footprints,
                    );
                    if pair.left < pair.right {
                        changes.extend([(pair.left, new_left), (pair.right, new_right)]);
                    } else {
                        changes.extend([(pair.right, new_right), (pair.left, new_left)]);
                    }
                    (a_range, b_range)
                } else {
                    (start..start, start..start)
                };
                headers.extend([(a.id, accepted, a_range), (b.id, accepted, b_range)]);
                outcomes.push(TransactionOutcome {
                    id: transaction.id,
                    accepted,
                });
            }
            (OutcomeChunk { headers, lots }, (outcomes, changes))
        })
        .unzip();

    let mut outcomes = OutcomeBatch::from_chunks(receipt_parts);
    outcomes.sort_by_id();
    let mut transactions: Vec<_> = transaction_parts.into_par_iter().flatten().collect();
    if transactions.par_windows(2).any(|p| p[0].id > p[1].id) {
        transactions.par_sort_unstable_by_key(|row| row.id);
    }
    let changes = if ordered_pairs {
        Changes::ordered_runs(changes)
    } else {
        let mut changes: Vec<_> = changes.into_par_iter().flatten().collect();
        changes.par_sort_unstable_by_key(|row| row.0);
        Changes::Flat(changes)
    };

    Ok(Some(Draft {
        base_instance: instance,
        base_tick: state.tick,
        base_revision: state.revision,
        next_tick: state.tick,
        changes,
        outcomes,
        spoiled: Vec::new(),
        creations: Vec::new(),
        transactions,
    }))
}
