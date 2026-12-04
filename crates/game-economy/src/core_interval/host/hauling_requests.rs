//! Personal requests for hauling, without binding the carrier.
use super::*;

impl CoreHost {
    pub(super) fn next_hauling_request_expiry(&self) -> Option<u64> {
        let when = u128::from(self.hauling.as_ref()?.next_elapsed_expiry()?);
        u64::try_from(when.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(super) fn expire_due_hauling_requests(&mut self) -> Vec<crate::hauling::Request> {
        self.hauling.as_mut().map_or_else(Vec::new, |owner| {
            owner.expire_elapsed(self.core.simulated_millis())
        })
    }

    pub fn request_hauling_autonomously(&mut self, blocked: &[u64]) -> Result<Vec<u64>, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.hauling.as_ref() else {
            return Ok(Vec::new());
        };
        if owner.asking.is_empty() && owner.requests.is_empty() {
            return Ok(Vec::new());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before hauling requests".into());
        }
        let rest = self.blocked_with_rest(blocked);
        let mut busy = rest.as_deref().unwrap_or(blocked).to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .map(|work| work.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let mut next = owner.clone();
        let now = owner.clock(tick, self.core.simulated_millis())?;
        if owner.elapsed_unit_millis.is_none() {
            next.requests.retain(|request| request.expires_at >= now);
        }
        let locations = game_economy_person::travel::Colocation::new(self.core.travel.as_ref());
        let actors = next.ask(&self.core.people, &busy, &locations, now, self.walking())?;
        self.hauling = Some(next);
        Ok(actors)
    }
}
