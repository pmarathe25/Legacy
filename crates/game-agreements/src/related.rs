//! An individual's assessment of related promises and actual receipts.
use crate::{Agreements, Contract};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelatedDelivery {
    pub delivery: u64,
    pub anticipated_receipt: u64,
    pub amount_received: u64,
    pub value_before_receipt: i64,
    pub value_after_receipt: i64,
    #[serde(default)]
    pub idle: i64,
}

impl RelatedDelivery {
    fn values_delivery(self, received: u64) -> bool {
        let value = if received >= self.amount_received {
            self.value_after_receipt
        } else {
            self.value_before_receipt
        };
        value > self.idle
    }
}

impl Agreements {
    pub(crate) fn validate_related_deliveries(
        &self,
        personal_policies: &[u64],
    ) -> Result<(), &'static str> {
        if self.related_deliveries.is_empty() {
            return Ok(());
        }
        if self
            .related_deliveries
            .par_windows(2)
            .any(|pair| pair[0].delivery >= pair[1].delivery)
        {
            return Err("related delivery choices must have unique ordered promises");
        }
        let contracts: HashMap<_, _> = self.contracts.par_iter().map(|row| (row.id, row)).collect();
        if self.related_deliveries.par_iter().any(|choice| {
            contracts
                .get(&choice.delivery)
                .zip(contracts.get(&choice.anticipated_receipt))
                .is_none_or(|(given, received)| {
                    received.creditor != given.debtor
                        || personal_policies.binary_search(&given.debtor).is_err()
                        || choice.amount_received == 0
                        || choice.amount_received > received.quantity
                })
        }) {
            return Err("related choices require the debtor's own promised receipt");
        }
        Ok(())
    }

    /// Read only the amount that already reached this debtor in their own agreement.
    /// This preference changes the person's willingness. Actual delivery has its own checks.
    pub fn related_delivery_willingness(&self, delivery: &Contract) -> Option<bool> {
        let index = self
            .related_deliveries
            .binary_search_by_key(&delivery.id, |choice| choice.delivery)
            .ok()?;
        let choice = self.related_deliveries[index];
        let source = self
            .contracts
            .binary_search_by_key(&choice.anticipated_receipt, |row| row.id)
            .ok()
            .map(|index| &self.contracts[index])
            .or_else(|| {
                self.contracts
                    .iter()
                    .find(|row| row.id == choice.anticipated_receipt)
            })?;
        (source.creditor == delivery.debtor).then(|| choice.values_delivery(source.delivered))
    }
}
