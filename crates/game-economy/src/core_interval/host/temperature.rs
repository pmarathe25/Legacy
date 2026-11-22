//! Bridge inherited tolerance and committed physiological exposure.
use super::*;
use game_environment::thermal::Injury;
use std::collections::HashMap;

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
        progress.injuries
    }
}
