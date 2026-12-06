//! Stage a batch of physical repayments without copying settled agreements.
use crate::{Agreements, Contract, Delivery, Event, EventKind, Instant, Status, Transfer};
use rayon::prelude::*;

pub struct PreparedDeliveries {
    rows: Vec<PreparedDelivery>,
}

struct PreparedDelivery {
    slot: usize,
    delivered: u64,
    transfer: Transfer,
    event: Event,
}

impl PreparedDeliveries {
    pub fn prepare(
        owner: &Agreements,
        ordered: &[Delivery],
        instant: Instant,
    ) -> Result<Self, &'static str> {
        if ordered
            .par_windows(2)
            .any(|rows| rows[0].contract >= rows[1].contract)
        {
            return Err("deliveries must have unique ordered agreements");
        }
        let rows = ordered
            .par_iter()
            .map(|request| {
                let slot = owner
                    .contracts
                    .binary_search_by_key(&request.contract, |row| row.id)
                    .map_err(|_| "unknown agreement")?;
                let row = &owner.contracts[slot];
                let (_, delivered, transfer, event) =
                    crate::validate_delivery(row, request, instant)?;
                Ok(PreparedDelivery {
                    slot,
                    delivered,
                    transfer,
                    event,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { rows })
    }

    pub fn transfers(&self) -> impl IndexedParallelIterator<Item = Transfer> + '_ {
        self.rows.par_iter().map(|row| row.transfer)
    }

    pub fn accept(self, accepted: &[u64]) -> Publication {
        let rows = if accepted.len() == self.rows.len()
            && accepted
                .par_iter()
                .zip(&self.rows)
                .all(|(&id, row)| id == row.event.contract)
        {
            self.rows
        } else {
            self.rows
                .into_par_iter()
                .filter(|row| accepted.binary_search(&row.event.contract).is_ok())
                .collect()
        };
        Publication { rows }
    }
}

/// The caller keeps the agreement owner unchanged until its physical batch settles.
pub struct Publication {
    rows: Vec<PreparedDelivery>,
}

impl Publication {
    pub fn commit(self, owner: &mut Agreements) -> Vec<(u64, u64, u32)> {
        const BLOCK: usize = 4096;
        let patch = |contract: &mut Contract, row: &PreparedDelivery| {
            contract.delivered = row.delivered;
            if row.event.kind == EventKind::Fulfilled {
                contract.status = Status::Fulfilled;
            }
        };
        if self.rows.len() <= 64 {
            for row in &self.rows {
                patch(&mut owner.contracts[row.slot], row);
            }
        } else {
            let first = self
                .rows
                .first()
                .expect("nonempty delivery publication")
                .slot;
            let last = self
                .rows
                .last()
                .expect("nonempty delivery publication")
                .slot;
            owner.contracts[first..=last]
                .par_chunks_mut(BLOCK)
                .enumerate()
                .for_each(|(block, contracts)| {
                    let base = first + block * BLOCK;
                    let start = self.rows.partition_point(|row| row.slot < base);
                    let end = self
                        .rows
                        .partition_point(|row| row.slot < base + contracts.len());
                    for row in &self.rows[start..end] {
                        patch(&mut contracts[row.slot - base], row);
                    }
                });
        }
        let changed: Vec<_> = self
            .rows
            .par_iter()
            .filter_map(|row| {
                (row.event.kind == EventKind::Fulfilled).then_some((
                    row.transfer.debtor,
                    row.transfer.creditor,
                    row.transfer.good,
                ))
            })
            .collect();
        owner.events = self.rows.into_par_iter().map(|row| row.event).collect();
        changed
    }
}
