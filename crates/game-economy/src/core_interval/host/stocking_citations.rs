//! Connect actual conversations to personal memories of public stocking claims.
use super::*;
use game_economy_local_transport::discussion::{
    Heard,
    citations::{Pending, Quoted},
};
use game_language::citation::{Event, Offer};

impl CoreHost {
    pub(super) fn stocking_quotes(
        &self,
        meetings: &[game_social::Encounter],
        now: u128,
    ) -> Option<Vec<(Option<Offer>, Option<Offer>)>> {
        let discussion = self.local_transport.as_ref()?.discussion.as_deref()?;
        discussion.citations.as_ref()?;
        let opinions = self
            .opinions
            .as_ref()
            .map(game_opinions::Opinions::ordered_index);
        let offers: Vec<_> = meetings
            .par_iter()
            .map(|meeting| {
                let quote = |speaker, listener| {
                    if self.core.person(speaker).is_none_or(|person| person.controlled) {
                        return None;
                    }
                    let pressured = meeting.pressured_people().any(|person| person == speaker);
                    let choice = discussion.quote(
                        (speaker, listener),
                        now,
                        pressured,
                        opinions.as_ref(),
                        |store| self.knows_stocking_place(speaker, meeting.region, store),
                    )?;
                    Some(Offer {
                        attributed_to: choice.attributed_to,
                        store: choice.store,
                        good: choice.good,
                        support: choice.support,
                        value: choice.value,
                    })
                };
                (quote(meeting.a, meeting.b), quote(meeting.b, meeting.a))
            })
            .collect();
        offers
            .par_iter()
            .any(|(a, b)| a.is_some() || b.is_some())
            .then_some(offers)
    }

    pub(super) fn remember_stocking_speech(
        &mut self,
        direct: &[(u64, u64, u32, Heard)],
        quotations: &[Event],
        now: u128,
    ) -> Vec<(u64, u64)> {
        if direct.is_empty() && quotations.is_empty() {
            return Vec::new();
        }
        let heard: Vec<_> = quotations
            .par_iter()
            .filter_map(|event| {
                let claim = event.interpreted?;
                let region = self.core.person(event.listener)?.region?;
                self.knows_stocking_place(event.listener, region, claim.store)
                    .then_some(Quoted {
                        listener: event.listener,
                        store: claim.store,
                        good: claim.good,
                        claim: Pending {
                            reporter: event.speaker,
                            attributed_to: claim.attributed_to,
                            support: claim.support,
                            at_millis: now,
                        },
                    })
            })
            .collect();
        let Some(discussion) = self
            .local_transport
            .as_mut()
            .and_then(|owner| owner.discussion.as_mut())
        else {
            return Vec::new();
        };
        let discussion = std::sync::Arc::make_mut(discussion);
        let opinions = self
            .opinions
            .as_ref()
            .map(game_opinions::Opinions::ordered_index);
        let discrepancies = discussion.assess_quotes(direct, &heard, opinions.as_ref());
        discussion.remember_all(direct);
        discrepancies
    }
}
