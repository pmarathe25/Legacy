//! Settle soil treatment at the time an individual chooses to apply material.
use super::*;
use game_economy_agriculture::amendment::{Amendment, Choice, Context, Event, Opportunity};

enum Selection<'a> {
    Unprofiled,
    Chosen(&'a [CoreChoiceIntent]),
    Controlled(&'a Choice),
}

impl CoreHost {
    fn elapsed_amendment(&self) -> Option<&Amendment> {
        self.agriculture
            .as_ref()
            .and_then(|farm| farm.soil.as_ref())
            .and_then(|soil| soil.amendment.as_ref())
            .filter(|owner| owner.elapsed_actions)
    }

    fn declares_amendment(&self, person: u64) -> bool {
        self.schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_ref())
            .and_then(|profiles| {
                profiles
                    .binary_search_by_key(&person, |row| row.id)
                    .ok()
                    .map(|index| &profiles[index])
            })
            .is_some_and(|profile| {
                profile
                    .preferences
                    .binary_search_by_key(&personal_choice::AMEND_FIELD, |preference| {
                        preference.domain
                    })
                    .is_ok()
            })
    }

    pub(super) fn has_elapsed_amendment(&self) -> bool {
        self.elapsed_amendment().is_some_and(|owner| {
            owner
                .choices
                .par_iter()
                .any(|choice| !self.declares_amendment(choice.person))
        })
    }

    pub(super) fn has_profiled_amendment(&self) -> bool {
        self.elapsed_amendment().is_some_and(|owner| {
            owner
                .choices
                .par_iter()
                .any(|choice| self.declares_amendment(choice.person))
        })
    }

    pub(super) fn amendment_opportunities(
        &self,
        busy: &[u64],
        nonstock: &[u64],
        view: &game_lots::View,
        claims: Option<&game_economy_claims::Index<'_>>,
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Option<(&Amendment, Vec<Opportunity>)> {
        let owner = self.elapsed_amendment()?;
        let choices: Vec<_> = owner
            .choices
            .par_iter()
            .filter(|choice| allowed(choice.person) && self.declares_amendment(choice.person))
            .cloned()
            .collect();
        let context = self.amendment_context(busy, nonstock, view, claims, None);
        Some((owner, owner.opportunities(context, &choices)))
    }

    pub(super) fn amend_at_decision(&mut self, blocked: &[u64]) -> Result<Vec<Event>, String> {
        self.amend_fields(blocked, Selection::Unprofiled)
    }

    pub(super) fn amend_chosen_fields(
        &mut self,
        blocked: &[u64],
        intents: &[CoreChoiceIntent],
    ) -> Result<Vec<Event>, String> {
        self.amend_fields(blocked, Selection::Chosen(intents))
    }

    pub fn amend_controlled(&mut self, person: u64, field: u64) -> Result<bool, String> {
        let actor = self.controlled_person(person)?;
        let region = actor.region.ok_or("field is outside physical reach")?;
        if !self.regional_stock_reachable(person, region) {
            return Err("soil amendment requires local material".into());
        }
        if self.choice_busy(&[]).binary_search(&person).is_ok()
            || self.assisting_people().binary_search(&person).is_ok()
        {
            return Err("the controlled person is occupied".into());
        }
        if self.core.next_deadline(None)?.after_millis == 0 {
            return Err("settle the current event before treating soil".into());
        }
        let choice = Choice {
            person,
            field,
            willing: true,
            hunger_limit: None,
            pressured_by: None,
            fear_at_least: None,
            obligation_at_least: None,
            disregard_claims: true,
        };
        Ok(self
            .amend_fields(&[], Selection::Controlled(&choice))?
            .first()
            .is_some_and(|event| event.accepted))
    }

    fn amendment_context<'a>(
        &'a self,
        busy: &'a [u64],
        nonstock: &'a [u64],
        view: &'a game_lots::View,
        claims: Option<&'a game_economy_claims::Index<'a>>,
        manual: Option<&'a Choice>,
    ) -> Context<'a> {
        let agriculture = self
            .agriculture
            .as_ref()
            .expect("soil treatment requires fields");
        Context {
            soil: agriculture
                .soil
                .as_ref()
                .expect("soil treatment needs soil"),
            agriculture,
            people: &self.core.people,
            busy,
            nonstock,
            occupied_fields: &[],
            claims,
            opinions: self.opinions.as_ref(),
            view,
            seed: self.core.seed,
            tick: self.core.decision_time_key(),
            manual,
        }
    }

    fn amend_fields(
        &mut self,
        blocked: &[u64],
        selection: Selection<'_>,
    ) -> Result<Vec<Event>, String> {
        let owner = self
            .elapsed_amendment()
            .ok_or("elapsed soil treatment is disabled")?;
        let busy = self.choice_busy(blocked);
        let away = self.block_away_from_stock(&busy);
        let tick = self.core.physical.tick();
        let view = self.core.physical.view(tick)?;
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let manual = match selection {
            Selection::Controlled(choice) => Some(choice),
            _ => None,
        };
        let context = self.amendment_context(
            &busy,
            away.as_deref().unwrap_or(&[]),
            &view,
            claims.as_ref(),
            manual,
        );
        let round = context.tick;
        let choices: Vec<_> = match selection {
            Selection::Unprofiled => owner
                .choices
                .par_iter()
                .filter(|choice| !self.declares_amendment(choice.person))
                .cloned()
                .collect(),
            Selection::Chosen(intents) => owner
                .choices
                .par_iter()
                .filter(|choice| {
                    let Ok(index) =
                        intents.binary_search_by_key(&choice.person, |intent| intent.actor)
                    else {
                        return false;
                    };
                    let intent = &intents[index];
                    intent.key.action == choice.field
                        && intent.movement.is_some_and(|movement| {
                            movement.good == owner.good && movement.quantity == owner.quantity
                        })
                })
                .cloned()
                .collect(),
            Selection::Controlled(_) => Vec::new(),
        };
        let plan = owner.prepare_choices(context, 1, &choices)?;
        if plan.is_empty() {
            return Ok(Vec::new());
        }
        let actions: Vec<_> = plan.actions().cloned().collect();
        let (draft, outcomes) = self
            .core
            .physical
            .prepare_interval_cultivation(actions, self.core.seed ^ round)?;
        let uses: Vec<_> = plan.uses().collect();
        let (_, claims) = self.stage_cultivation(None, &outcomes, &uses)?;
        let events = plan.outcomes(&outcomes, tick);
        if events.par_iter().any(|row| row.accepted) {
            self.core.physical.commit_interval_consumption(draft)?;
        }
        self.agriculture
            .as_mut()
            .and_then(|farm| farm.soil.as_mut())
            .expect("prepared field soil")
            .apply_amendments(events.clone());
        if let Some((claims, opinions)) = claims {
            self.claims = Some(claims);
            self.opinions = opinions;
        }
        Ok(events)
    }
}
