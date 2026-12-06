//! Bridge inherited tolerance and committed physiological exposure.
use super::*;
use game_environment::thermal::Injury;
use std::collections::HashMap;

pub(super) fn validate_garments(
    environment: &game_environment::Environment,
    wear: Option<&ToolWear>,
    now: u128,
) -> Result<(), String> {
    if environment.clothing.iter().any(|garment| {
        garment.wear_period_millis.is_some()
            && wear.is_none_or(|owner| owner.rule(garment.good).is_none())
    }) {
        return Err("wearable garments need an identified item condition rule".into());
    }
    if let Some(thermal) = &environment.thermal
        && thermal
            .bodies
            .par_iter()
            .filter_map(|body| body.worn)
            .any(|worn| {
                let period = environment
                    .clothing
                    .binary_search_by_key(&worn.good, |row| row.good)
                    .ok()
                    .and_then(|index| environment.clothing[index].wear_period_millis);
                worn.sample_millis > now
                    || period.is_none_or(|period| worn.credit_millis >= period.get())
            })
    {
        return Err("invalid elapsed garment wear state".into());
    }
    Ok(())
}

impl CoreHost {
    pub(super) fn thermal_tolerance(&self) -> HashMap<u64, u32> {
        let Some(hardiness) = self
            .environment
            .as_ref()
            .and_then(|owner| owner.thermal.as_ref())
            .and_then(|thermal| thermal.hardiness)
        else {
            return HashMap::new();
        };
        let family = self.family.as_ref().expect("validated thermal family");
        let traits = family
            .traits
            .as_ref()
            .expect("validated thermal trait catalog");
        let maximum = u64::from(hardiness.maximum_additional_tolerance_millicelsius);
        family
            .members
            .par_iter()
            .filter_map(|member| {
                let expression = traits.expression(&member.genome, hardiness.locus)?;
                Some((member.id, (u64::from(expression) * maximum / 1000) as u32))
            })
            .collect()
    }

    pub(super) fn publish_thermal(
        &mut self,
        progress: Option<crate::environment::ThermalProgress>,
    ) -> Vec<Injury> {
        let Some(progress) = progress else {
            return Vec::new();
        };
        self.environment
            .as_mut()
            .and_then(|owner| owner.thermal.as_mut())
            .expect("prepared thermal environment")
            .bodies = progress.bodies;
        if !progress.garment_wear.is_empty() {
            self.tool_wear
                .as_mut()
                .expect("prepared garment conditions")
                .wear_periods(progress.garment_wear);
        }
        progress.injuries
    }
}
