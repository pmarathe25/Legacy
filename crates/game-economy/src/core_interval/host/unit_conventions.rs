//! People can reuse quantities they have traded or heard in conversation.
use super::*;
use game_market::conventions::{Change, Unit};
use std::{cmp::Reverse, num::NonZeroU64, sync::Arc};

impl CoreHost {
    pub fn controlled_trade_units(&self, actor: u64) -> Result<&[Unit], String> {
        self.controlled_person(actor)?;
        Ok(self
            .market
            .as_ref()
            .and_then(|market| market.conventions.as_ref())
            .map_or(&[], |conventions| conventions.units_for(actor)))
    }

    pub fn choose_controlled_trade_unit(
        &mut self,
        actor: u64,
        good: u32,
        quantity: NonZeroU64,
    ) -> Result<Change, String> {
        if self.controlled_person(actor)?.health == 0 {
            return Err("the person is incapacitated".into());
        }
        let now = self.core.simulated_millis();
        let conventions = self
            .market
            .as_mut()
            .and_then(|market| market.conventions.as_mut())
            .ok_or("personal trade conventions are disabled")?;
        Arc::make_mut(conventions)
            .choose_unit(actor, good, quantity, now)
            .ok_or_else(|| "the person has no trade or conversation about this unit".into())
    }

    pub fn explain_controlled_trade_unit(
        &mut self,
        speaker: u64,
        listener: u64,
        good: u32,
        claimed: Option<NonZeroU64>,
    ) -> Result<Option<Change>, String> {
        let speaker_row = self.controlled_person(speaker)?;
        let recipient = self.core.person(listener).ok_or("unknown listener")?;
        if speaker == listener
            || speaker_row.health == 0
            || recipient.health == 0
            || speaker_row.region.is_none()
            || speaker_row.region != recipient.region
            || !self.same_local_endpoint(speaker, listener)
        {
            return Err("the people must be within conversational reach".into());
        }
        let conventions = self
            .market
            .as_ref()
            .and_then(|market| market.conventions.as_ref())
            .ok_or("personal trade conventions are disabled")?;
        let owned = conventions
            .unit(speaker, good)
            .and_then(|row| row.quantity)
            .ok_or("the speaker has no convention for that good")?;
        if recipient.controlled {
            return Ok(None);
        }
        let trust = self
            .opinions
            .as_ref()
            .map_or(0, |owner| owner.ordered_index().trust(listener, speaker));
        let Some((unit, event)) = conventions.learn_from_speaker(
            speaker,
            listener,
            good,
            claimed.unwrap_or(owned),
            trust,
            self.core.simulated_millis(),
        ) else {
            return Ok(None);
        };
        let owner = self.market.as_mut().unwrap().conventions.as_mut().unwrap();
        Arc::make_mut(owner).publish(vec![unit]);
        Ok(Some(event))
    }

    pub(super) fn share_trade_units(&mut self, meetings: &[game_social::Encounter]) -> Vec<Change> {
        let Some(conventions) = self
            .market
            .as_ref()
            .and_then(|market| market.conventions.as_ref())
            .filter(|owner| !owner.units.is_empty() && !meetings.is_empty())
        else {
            return Vec::new();
        };
        let now = self.core.simulated_millis();
        let trust = self
            .opinions
            .as_ref()
            .map(game_opinions::Opinions::ordered_index);
        let autonomous = |id| {
            self.core
                .person(id)
                .is_some_and(|person| !person.controlled && person.health > 0)
        };
        let mut candidates: Vec<_> = meetings
            .par_iter()
            .flat_map_iter(|meeting| {
                [(meeting.a, meeting.b), (meeting.b, meeting.a)]
                    .into_iter()
                    .filter_map(|(speaker, listener)| {
                        if !autonomous(speaker)
                            || !autonomous(listener)
                            || !conventions.preference(speaker).is_some_and(|row| row.share)
                            || conventions
                                .preference(listener)
                                .and_then(|row| row.min_teacher_trust)
                                .is_none()
                        {
                            return None;
                        }
                        let level = trust
                            .as_ref()
                            .map_or(0, |view| view.trust(listener, speaker));
                        let change = conventions.units_for(speaker).iter().find_map(|row| {
                            conventions.learn_from_speaker(
                                speaker,
                                listener,
                                row.good,
                                row.quantity?,
                                level,
                                now,
                            )
                        })?;
                        Some((listener, change.0.good, Reverse(level), speaker, change))
                    })
            })
            .collect();
        candidates.par_sort_unstable_by_key(|row| (row.0, row.1, row.2, row.3));
        let selected: Vec<_> = candidates
            .par_chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
            .map(|rows| rows[0].4)
            .collect();
        let (units, events): (Vec<_>, Vec<_>) = selected.into_par_iter().unzip();
        if !units.is_empty() {
            let owner = self.market.as_mut().unwrap().conventions.as_mut().unwrap();
            Arc::make_mut(owner).publish(units);
        }
        events
    }
}
