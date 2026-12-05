//! Publish chosen field watering and its custody use at the actual decision time.
use super::*;
use game_economy_agriculture::irrigation::{Choice, Context, Event, Opportunity};

enum Selection<'a> {
    Unprofiled,
    Selected(&'a [CoreChoiceIntent]),
    Controlled(&'a Choice),
}

impl CoreHost {
    pub(super) fn has_elapsed_watering(&self) -> bool {
        self.irrigation.as_ref().is_some_and(|owner| {
            owner.elapsed_actions
                && owner.choices.par_iter().any(|choice| !self.declares_watering(choice.person))
        })
    }

    pub(super) fn water_at_decision(&mut self, blocked: &[u64]) -> Result<Vec<Event>, String> {
        self.apply_elapsed_watering(blocked, Selection::Unprofiled)
    }

    fn declares_watering(&self, person: u64) -> bool {
        self.schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_deref())
            .is_some_and(|people| {
                people
                    .binary_search_by_key(&person, |row| row.id)
                    .ok()
                    .is_some_and(|index| {
                        people[index]
                            .preferences
                            .binary_search_by_key(&personal_choice::WATER_FIELD, |row| row.domain)
                            .is_ok()
                    })
            })
    }

    pub(super) fn has_profiled_watering(&self) -> bool {
        self.irrigation.as_ref().is_some_and(|owner| {
            owner.elapsed_actions
                && owner
                    .choices
                    .par_iter()
                    .any(|choice| self.declares_watering(choice.person))
        })
    }

    pub(super) fn watering_opportunities(
        &self,
        busy: &[u64],
        view: &game_lots::View,
        claims: Option<&game_economy_claims::Index<'_>>,
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Vec<Opportunity> {
        let Some((owner, agriculture)) = self.irrigation.as_ref().zip(self.agriculture.as_ref())
        else {
            return Vec::new();
        };
        let choices: Vec<_> = owner
            .choices
            .par_iter()
            .filter(|row| allowed(row.person) && self.declares_watering(row.person))
            .cloned()
            .collect();
        owner.opportunities(
            Context {
                agriculture,
                people: &self.core.people,
                busy,
                claims,
                opinions: self.opinions.as_ref(),
                view,
                max_hunger: self.core.rules.max_work_hunger,
                manual: None,
                seed: self.core.seed,
                tick: self.core.decision_time_key(),
            },
            &choices,
        )
    }

    pub(super) fn water_chosen_fields(
        &mut self,
        blocked: &[u64],
        intents: &[CoreChoiceIntent],
    ) -> Result<Vec<Event>, String> {
        self.apply_elapsed_watering(blocked, Selection::Selected(intents))
    }

    pub fn water_controlled(
        &mut self,
        person: u64,
        field: u64,
        quantity: u64,
    ) -> Result<Option<Event>, String> {
        let actor = self.controlled_person(person)?;
        let region = actor.region.ok_or("field is outside physical reach")?;
        if quantity == 0 || !self.regional_stock_reachable(person, region) {
            return Err("watering needs positive water and local reach".into());
        }
        let busy = self.choice_busy(&[]);
        if busy.binary_search(&person).is_ok()
            || self.assisting_people().binary_search(&person).is_ok()
        {
            return Err("the controlled person is occupied".into());
        }
        if self.core.next_deadline(None)?.after_millis == 0 {
            return Err("settle the current event before watering".into());
        }
        let choice = Choice {
            person,
            field,
            quantity,
            willing: true,
            hunger_limit: None,
            pressured_by: None,
            fear_at_least: None,
            obligation_at_least: None,
            disregard_claims: true,
        };
        Ok(self
            .apply_elapsed_watering(&[], Selection::Controlled(&choice))?
            .into_iter()
            .next())
    }

    fn apply_elapsed_watering(
        &mut self,
        blocked: &[u64],
        selection: Selection<'_>,
    ) -> Result<Vec<Event>, String> {
        let owner = self
            .irrigation
            .as_ref()
            .filter(|row| row.elapsed_actions)
            .ok_or("elapsed watering is disabled")?;
        let agriculture = self
            .agriculture
            .as_ref()
            .ok_or("watering requires cultivated fields")?;
        let busy = self.choice_busy(blocked);
        let away = self.block_away_from_stock(&busy);
        let tick = self.core.physical.tick();
        let view = self.core.physical.view(tick)?;
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let round = self.core.decision_time_key();
        let seed = self.core.seed ^ round;
        let manual = match selection {
            Selection::Controlled(choice) => Some(choice),
            _ => None,
        };
        let context = Context {
            agriculture,
            people: &self.core.people,
            busy: away.as_deref().unwrap_or(&busy),
            claims: claims.as_ref(),
            opinions: self.opinions.as_ref(),
            view: &view,
            max_hunger: self.core.rules.max_work_hunger,
            manual,
            seed: self.core.seed,
            tick: round,
        };
        let choices: Vec<_> = match selection {
            Selection::Unprofiled => owner
                .choices
                .par_iter()
                .filter(|row| !self.declares_watering(row.person))
                .cloned()
                .collect(),
            Selection::Selected(intents) => intents
                .par_iter()
                .filter_map(|intent| {
                    let index = owner
                        .choices
                        .binary_search_by_key(&intent.actor, |row| row.person)
                        .ok()?;
                    let row = &owner.choices[index];
                    let movement = intent.movement?;
                    (row.field == intent.key.action && movement.good == owner.water).then(|| {
                        Choice {
                            quantity: row.quantity.min(movement.quantity),
                            ..row.clone()
                        }
                    })
                })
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
            .prepare_interval_cultivation(actions, seed)?;
        let uses: Vec<_> = plan.uses().collect();
        let (_, claims) = self.stage_cultivation(None, &outcomes, &uses)?;
        let next = owner.advance(plan, &outcomes, tick);
        let events = next.events.clone();
        if events.par_iter().any(|row| row.accepted) {
            self.core.physical.commit_interval_consumption(draft)?;
        }
        self.irrigation = Some(next);
        if let Some((claims, opinions)) = claims {
            self.claims = Some(claims);
            self.opinions = opinions;
        }
        Ok(events)
    }
}
