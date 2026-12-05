//! Validate chosen meals without rebuilding the field of other opportunities.
use super::*;
use game_lot_diet::Meal;
use game_lots::{Movement, Place};

pub(in crate::core_interval::host) struct SelectedMeals {
    pub meals: Vec<(Meal, Movement)>,
    pub stale: Vec<CoreChoiceEvent>,
}

impl CoreChoiceIntent {
    pub(super) fn meal(person: u64, good: u32, portion: u64, from: Place, value: i64) -> Self {
        Self {
            actor: person,
            key: Key {
                domain: MEAL,
                action: u64::from(good),
            },
            movement: Some(Movement {
                id: 0,
                from,
                to: None,
                good,
                quantity: portion,
                item: None,
                batch: None,
            }),
            meal_value: Some(value),
            food_trip: None,
            local_trip: None,
            fatigue_value: None,
            barrier: None,
            written_form: None,
            strike: None,
            watch: None,
            assembly: None,
            disassembly: None,
            mechanical_load: None,
            cultivation: None,
            second_movement: None,
            work: None,
            experiment: None,
            experiment_value: None,
            tool_damage: None,
            health_value: None,
        }
    }
}

impl CoreHost {
    pub(in crate::core_interval::host) fn validate_selected_meals(
        &self,
        blocked: &[u64],
        intents: &[CoreChoiceIntent],
    ) -> Result<SelectedMeals, String> {
        #[cfg(feature = "profile")]
        let _phase = game_diagnostics::span("choice.revalidate.meal");
        let tick = self.core.physical.tick();
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let busy = self.choice_busy(blocked);
        let has_stock = self
            .schedule
            .as_ref()
            .is_some_and(|schedule| schedule.on_site_meals)
            && intents.par_iter().any(|intent| {
                intent.key.domain == MEAL
                    && intent
                        .movement
                        .is_some_and(|row| matches!(row.from, Place::Stock { .. }))
            });
        let view = has_stock
            .then(|| self.core.physical.view(tick))
            .transpose()?;
        let away = has_stock
            .then(|| self.block_away_from_stock(&busy))
            .flatten();
        let regional = away.as_deref().unwrap_or(&busy);
        let claims = has_stock
            .then(|| self.claims.as_ref().map(game_economy_claims::Claims::index))
            .flatten();
        let physical = &self.core.physical;
        let goods = physical.goods();
        let check = |intent: &CoreChoiceIntent| {
            let person = self.core.person(intent.actor)?;
            if person.health == 0
                || person.controlled
                || !person.seek_meals
                || busy.binary_search(&person.id).is_ok()
            {
                return None;
            }
            let movement = intent.movement?;
            let good = u32::try_from(intent.key.action).ok()?;
            let portion = goods[goods.binary_search_by_key(&good, |row| row.id).ok()?]
                .food
                .as_ref()?
                .portion;
            let value = self.core.meal_value(person, portion);
            if &CoreChoiceIntent::meal(person.id, good, portion, movement.from, value)
                != intent
            {
                return None;
            }
            let available = match movement.from {
                Place::Person(owner) => {
                    owner == person.id
                        && game_economy_person::meal::carried_portion_available(
                            physical, person.id, good, portion,
                        )
                }
                Place::Stock {
                    region,
                    good: stock_good,
                } => {
                    stock_good == good
                        && person.region == Some(region)
                        && regional.binary_search(&person.id).is_err()
                        && claims
                            .as_ref()
                            .is_none_or(|index| index.food_access(person, region, good).is_some())
                        && view.as_ref().is_some_and(|view| {
                            game_economy_person::provision::portion_to_eat_at_stock(
                                view, person.id, region, good, portion,
                            )
                        })
                }
                _ => false,
            };
            available.then_some((
                Meal {
                    action: person.id,
                    person: person.id,
                    good,
                },
                movement,
            ))
        };
        let (meals, stale): (Vec<_>, Vec<_>) = intents
            .par_iter()
            .filter(|intent| intent.key.domain == MEAL)
            .partition_map(|intent| match check(intent) {
                Some(meal) => rayon::iter::Either::Left(meal),
                None => rayon::iter::Either::Right(CoreChoiceEvent {
                    tick,
                    offset_millis,
                    actor: intent.actor,
                    key: Some(intent.key),
                    outcome: CoreChoiceOutcome::Stale,
                }),
            });
        Ok(SelectedMeals { meals, stale })
    }
}
