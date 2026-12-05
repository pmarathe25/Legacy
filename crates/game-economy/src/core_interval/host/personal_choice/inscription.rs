//! Validate a selected glyph against the author's actual materials and vocabulary.
use super::*;
use game_language::writing::Association;
use rayon::iter::Either;

impl CoreChoiceIntent {
    pub(super) fn inscription(actor: u64, action: u64, form: &Association) -> Self {
        Self {
            actor,
            key: Key {
                domain: MARK_INSCRIPTION,
                action,
            },
            written_form: Some(form.clone()),
            experiment_value: Some(1),
            food_trip: None,
            local_trip: None,
            fatigue_value: None,
            barrier: None,
            strike: None,
            watch: None,
            assembly: None,
            disassembly: None,
            cultivation: None,
            mechanical_load: None,
            movement: None,
            second_movement: None,
            work: None,
            experiment: None,
            meal_value: None,
            tool_damage: None,
            health_value: None,
        }
    }
}

impl CoreHost {
    pub(super) fn inscription_available(&self, profile: &Person, busy: &[u64]) -> bool {
        profile
            .preferences
            .binary_search_by_key(&MARK_INSCRIPTION, |row| row.domain)
            .ok()
            .is_some_and(|index| profile.preferences[index].enabled)
            && busy.binary_search(&profile.id).is_err()
            && self.core.person(profile.id).is_some_and(|actor| {
                actor.health > 0 && actor.region.is_some() && !actor.controlled
            })
            && self.can_inscribe_current_surface(profile.id)
    }

    pub(in crate::core_interval::host) fn validate_selected_inscriptions(
        &self,
        blocked: &[u64],
        profiles: &[Person],
        intents: &[CoreChoiceIntent],
    ) -> Result<(Vec<CoreMarkInscription>, Vec<CoreChoiceEvent>), String> {
        #[cfg(feature = "profile")]
        let _phase = game_diagnostics::span("choice.revalidate.inscription");
        let tick = self.core.physical.tick();
        let offset_millis = self.core.elapsed_millis().ok_or("no physical interval")?;
        let busy = self.choice_busy(blocked);
        let forms = self
            .social
            .as_ref()
            .and_then(|owner| owner.language.as_ref())
            .and_then(|language| language.writing.as_ref());
        let check = |intent: &CoreChoiceIntent| {
            let profile = &profiles[profiles
                .binary_search_by_key(&intent.actor, |row| row.id)
                .ok()?];
            if !self.inscription_available(profile, &busy) {
                return None;
            }
            let forms = forms?;
            let mind = &forms.minds[forms
                .minds
                .binary_search_by_key(&intent.actor, |row| row.person)
                .ok()?];
            let form = mind
                .associations
                .get(usize::try_from(intent.key.action.checked_sub(1)?).ok()?)?;
            (&CoreChoiceIntent::inscription(intent.actor, intent.key.action, form) == intent).then(
                || CoreMarkInscription {
                    person: intent.actor,
                    sounds: form.sounds.clone(),
                },
            )
        };
        Ok(intents
            .par_iter()
            .filter(|row| row.key.domain == MARK_INSCRIPTION)
            .partition_map(|intent| match check(intent) {
                Some(write) => Either::Left(write),
                None => Either::Right(CoreChoiceEvent {
                    tick,
                    offset_millis,
                    actor: intent.actor,
                    key: Some(intent.key),
                    outcome: CoreChoiceOutcome::Stale,
                }),
            }))
    }
}
