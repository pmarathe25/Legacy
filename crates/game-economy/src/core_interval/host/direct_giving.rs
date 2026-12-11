//! Ordinary chosen food requests and gifts on the personal clock.
use super::*;
use game_personal_choice::{Key, rank};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DirectGivingEvent {
    Asked { request: crate::FoodRequest },
    Expired { request: crate::FoodRequest },
    Gift { gift: AidGift },
    SignalLearned { inference: game_signals::LearningEvent },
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
        if self.rank_gifts(&mut frame.plan, occupied)? {
            frame.actors = frame.plan.actors.clone();
            frame
                .actors
                .par_extend(requested.par_iter().map(|row| row.0));
            frame.actors.par_sort_unstable();
            frame.actors.dedup();
        }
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
        let mut learned_signals = Vec::new();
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
            let inference = self.social.as_ref()
                .and_then(|social| social.signals.as_ref())
                .filter(|_| !gifts.is_empty())
                .map(|signals| {
                    let evidence: Vec<_> = gifts.par_iter().map(|gift| game_signals::GiftEvidence {
                        actor: gift.giver,
                        observer: gift.recipient,
                        good: gift.good,
                    }).collect();
                    signals.prepare_elapsed_gift_learning(&evidence, now).map_err(str::to_owned)
                })
                .transpose()?
                .flatten();
            self.core.physical.validate_interval_consumption(&draft)?;
            self.core.physical.commit_interval_consumption(draft)?;
            if let Some(inference) = inference {
                let signals = self.social.as_mut().and_then(|social| social.signals.as_mut())
                    .expect("staged personal signal inference");
                learned_signals = inference.publish(signals);
            }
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
        events.extend(learned_signals.into_iter().map(|inference| {
            DirectGivingEvent::SignalLearned { inference }
        }));
        Ok((frame.actors, events))
    }

    /// Compare actual gift opportunities with the same local activity choices
    /// considered by people who have a gift preference.
    fn rank_gifts(&self, plan: &mut crate::giving::Plan, occupied: &[u64]) -> Result<bool, String> {
        use personal_choice::GIVE;
        let Some(profiles) = self
            .schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_ref())
        else {
            return Ok(false);
        };
        let mut donors = plan.actors.clone();
        donors.dedup();
        let donors: HashMap<_, _> = donors
            .par_iter()
            .filter_map(|giver| {
                let index = profiles.binary_search_by_key(giver, |row| row.id).ok()?;
                let profile = &profiles[index];
                profile
                    .preferences
                    .binary_search_by_key(&GIVE, |row| row.domain)
                    .ok()?;
                Some((*giver, profile))
            })
            .collect();
        if donors.is_empty() {
            return Ok(false);
        }
        let seed = self.core.seed;
        let round = self.core.decision_time_key();
        let domains: HashSet<_> = donors
            .par_iter()
            .flat_map_iter(|(_, profile)| {
                profile
                    .preferences
                    .iter()
                    .filter(|preference| preference.enabled && preference.domain != GIVE)
                    .map(|preference| preference.domain)
            })
            .collect();
        let alternatives = if domains.is_empty() {
            Vec::new()
        } else {
            self.choice_candidates(occupied, |domain| domains.contains(&domain))?
        };
        let mut local: Vec<_> = alternatives
            .into_par_iter()
            .filter_map(|intent| {
                let profile = donors.get(&intent.actor)?;
                Some((
                    intent.actor,
                    Reverse(rank(profile, intent.key, intent.magnitude(), seed, round)?),
                ))
            })
            .collect();
        local.par_sort_unstable();
        let mut gifts: Vec<_> = plan
            .gift_opportunities()
            .filter_map(|gift| {
                let profile = donors.get(&gift.giver)?;
                let key = Key {
                    domain: GIVE,
                    action: gift.recipient,
                };
                let value = gift.quantity.min(i64::MAX as u64) as i64;
                let ranked = rank(profile, key, value, seed, round)?;
                let best_local = local
                    .get(local.partition_point(|row| row.0 < gift.giver))
                    .filter(|row| row.0 == gift.giver);
                best_local.is_none_or(|row| ranked >= row.1.0).then_some((
                    gift.giver,
                    Reverse(ranked),
                    gift.transaction,
                ))
            })
            .collect();
        gifts.par_sort_unstable();
        let accepted: HashSet<_> = gifts
            .par_chunk_by(|a, b| a.0 == b.0)
            .map(|group| group[0].2)
            .collect();
        plan.retain_gift_transactions(|giver, transaction| {
            !donors.contains_key(&giver) || accepted.contains(&transaction)
        });
        Ok(true)
    }
}
