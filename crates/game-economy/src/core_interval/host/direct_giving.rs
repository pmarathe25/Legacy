//! Ordinary chosen food requests and gifts on the personal clock.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DirectGivingEvent {
    Asked { request: crate::FoodRequest },
    Expired { request: crate::FoodRequest },
    Gift { gift: AidGift },
}

impl CoreHost {
    pub(super) fn has_elapsed_direct_giving(&self) -> bool {
        self.giving
            .as_ref()
            .is_some_and(|owner| owner.elapsed_giving_unit_millis.is_some())
    }

    pub(super) fn next_elapsed_food_request_expiry(&self) -> Option<u64> {
        let expiry = u128::from(self.giving.as_ref()?.next_elapsed_food_request_expiry()?);
        u64::try_from(expiry.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(super) fn expire_elapsed_food_requests(&mut self) -> Vec<DirectGivingEvent> {
        let Some(owner) = self.giving.as_mut() else {
            return Vec::new();
        };
        let Ok(now) = u64::try_from(self.core.simulated_millis()) else {
            return Vec::new();
        };
        owner
            .expire_requests(now)
            .into_iter()
            .map(|request| DirectGivingEvent::Expired { request })
            .collect()
    }

    pub(super) fn review_elapsed_giving(
        &mut self,
        occupied: &[u64],
    ) -> Result<(Vec<u64>, Vec<DirectGivingEvent>), String> {
        if !self.has_elapsed_direct_giving() {
            return Ok((Vec::new(), Vec::new()));
        }
        let tick = self.core.physical.tick();
        let now =
            u64::try_from(self.core.simulated_millis()).map_err(|_| "giving time exhausted")?;
        let Some(mut frame) = self.plan_giving_at(occupied, occupied, &[], None, 1, (tick, now))?
        else {
            return Ok((Vec::new(), Vec::new()));
        };
        let mut requested = frame.contacts;
        requested.par_sort_unstable();
        let mut events: Vec<_> = frame
            .owner
            .requests
            .par_iter()
            .filter(|row| {
                requested
                    .binary_search(&(row.requester, row.target))
                    .is_ok()
            })
            .cloned()
            .map(|request| DirectGivingEvent::Asked { request })
            .collect();

        let mut gifts = Vec::new();
        if !frame.plan.actions.is_empty() {
            let draft = self.core.physical.prepare_interval_transfer(
                &frame.plan.actions,
                self.core.seed ^ self.core.decision_time_key(),
            )?;
            let receipt = game_lot_runtime::Events {
                tick,
                started: vec![],
                start_denied: vec![],
                abandoned: vec![],
                suspended: vec![],
                adopted: vec![],
                finished: vec![],
                delivered: vec![],
                output_lost: vec![],
                interrupted: vec![],
                returned: vec![],
                empty_returns: vec![],
                spoiled: vec![],
                physical_actions: draft.transactions().par_iter().copied().collect(),
                physical_movements: Default::default(),
            };
            gifts = frame
                .plan
                .practice_gifts(&receipt)
                .into_par_iter()
                .map(|(_, giver, recipient, good, quantity)| AidGift {
                    giver,
                    recipient,
                    good,
                    quantity,
                })
                .collect();
            frame.plan.clear_fulfilled_requests(
                &mut frame.owner,
                &receipt,
                self.core.physical.goods(),
            );
            frame
                .plan
                .learn_sharing(&mut frame.owner, &receipt, self.core.physical.goods(), now);
            self.core.physical.validate_interval_consumption(&draft)?;
            self.core.physical.commit_interval_consumption(draft)?;
            if let Some(opinions) = self.opinions.as_mut() {
                opinions.learn_help(&frame.plan.help(&receipt));
            }
        }
        self.giving = Some(frame.owner);
        if !gifts.is_empty() {
            self.observe_elapsed_work(&[], &[], &[], &gifts);
            self.record_aid_gifts(gifts.iter().copied());
            events.extend(
                gifts
                    .into_iter()
                    .map(|gift| DirectGivingEvent::Gift { gift }),
            );
        }
        Ok((frame.actors, events))
    }
}
