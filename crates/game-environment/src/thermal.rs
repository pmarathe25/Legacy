//! Physical response to local climate at an elapsed exposure event.
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thermal {
    pub neutral_celsius: i16,
    pub coupling_millicelsius_per_degree: NonZeroU32,
    pub approach_millicelsius: NonZeroU32,
    pub tolerance_millicelsius: u32,
    pub injury_step_millicelsius: NonZeroU32,
    pub clothing_millicelsius_per_unit: u32,
    pub wet_cooling_millicelsius: u32,
    pub drying_per_sample: u16,
    pub climates: Vec<Climate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardiness: Option<Hardiness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strain: Option<ThermalStrain>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelter_choices: Vec<ShelterChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Body>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hardiness {
    pub locus: u32,
    pub maximum_additional_tolerance_millicelsius: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThermalStrain {
    pub comfortable_offset_millicelsius: u32,
    pub millicelsius_per_fatigue_unit: NonZeroU32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Climate {
    pub region: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<String>,
    pub ambient_celsius: i16,
    #[serde(default)]
    pub wetting_per_sample: u16,
    #[serde(default)]
    pub shelter_buffer_celsius: u16,
}

impl Climate {
    pub fn key(&self) -> (u64, Option<&str>) {
        (self.region, self.season.as_deref())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShelterChoice {
    pub person: u64,
    pub protection_weight: i32,
    #[serde(default)]
    pub effort: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    pub person: u64,
    /// Deviation from the person's neutral body temperature.
    pub offset_millicelsius: i32,
    /// A thousand parts is fully wet.
    pub wetness: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub garment: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worn: Option<WornItem>,
    #[serde(default)]
    pub sheltered: bool,
    #[serde(default, skip_serializing_if = "no_fatigue")]
    pub thermal_fatigue_gain: u32,
}

fn no_fatigue(value: &u32) -> bool {
    *value == 0
}

/// Elapsed wear sampled for the identified garment currently in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WornItem {
    pub good: u32,
    pub item: u64,
    pub sample_millis: u128,
    pub credit_millis: u64,
}

#[derive(Clone, Copy)]
pub struct Exposure {
    pub target_millicelsius: i32,
    pub wetness: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Injury {
    pub person: u64,
    pub region: u64,
    pub core_offset_millicelsius: i32,
    pub wetness: u16,
    pub garment: Option<u32>,
    pub sheltered: bool,
    pub damage: u32,
}

impl Thermal {
    pub(super) fn normalize_people(
        &mut self,
        known_person: impl Fn(u64) -> bool,
        known_garment: impl Fn(u32) -> bool,
    ) -> Result<(), String> {
        self.climates.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
        self.shelter_choices.sort_unstable_by_key(|row| row.person);
        self.bodies.sort_unstable_by_key(|row| row.person);
        if self
            .shelter_choices
            .windows(2)
            .any(|pair| pair[0].person == pair[1].person)
            || self
                .bodies
                .windows(2)
                .any(|pair| pair[0].person == pair[1].person)
            || self
                .shelter_choices
                .iter()
                .any(|row| !known_person(row.person))
            || self.bodies.iter().any(|row| {
                !known_person(row.person)
                    || row.wetness > 1000
                    || row.garment.is_some_and(|good| !known_garment(good))
                    || row
                        .worn
                        .is_some_and(|wear| wear.item == 0 || row.garment != Some(wear.good))
            })
        {
            return Err("invalid personal thermal state".into());
        }
        Ok(())
    }

    pub fn climate(&self, region: u64, season: Option<&str>) -> Option<&Climate> {
        let find = |season| {
            self.climates
                .binary_search_by(|row| row.key().cmp(&(region, season)))
                .ok()
                .map(|i| &self.climates[i])
        };
        find(season).or_else(|| find(None))
    }

    pub fn body(&self, person: u64) -> Option<Body> {
        self.bodies
            .binary_search_by_key(&person, |row| row.person)
            .ok()
            .map(|i| self.bodies[i])
    }

    pub fn wants_shelter(&self, person: u64, outside: Exposure, inside: Exposure) -> bool {
        self.shelter_choices
            .binary_search_by_key(&person, |row| row.person)
            .ok()
            .is_some_and(|i| {
                let choice = self.shelter_choices[i];
                let benefit = i64::from(outside.target_millicelsius.unsigned_abs())
                    - i64::from(inside.target_millicelsius.unsigned_abs());
                benefit * i64::from(choice.protection_weight) > i64::from(choice.effort)
            })
    }

    pub fn conditions(&self, climate: Option<&Climate>, wetness: u16, sheltered: bool) -> Exposure {
        let (departure, wetting) = climate.map_or((0, 0), |climate| {
            let mut departure =
                i32::from(climate.ambient_celsius) - i32::from(self.neutral_celsius);
            if sheltered {
                let shield =
                    u32::from(climate.shelter_buffer_celsius).min(departure.unsigned_abs());
                departure -= departure.signum() * shield as i32;
            }
            (
                departure,
                if sheltered {
                    0
                } else {
                    climate.wetting_per_sample
                },
            )
        });
        let wetness = if wetting > 0 {
            wetness.saturating_add(wetting).min(1000)
        } else {
            wetness.saturating_sub(self.drying_per_sample)
        };
        let cooling = i64::from(wetness) * i64::from(self.wet_cooling_millicelsius) / 1000;
        let target =
            i64::from(departure) * i64::from(self.coupling_millicelsius_per_degree.get()) - cooling;
        Exposure {
            wetness,
            target_millicelsius: target.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        }
    }

    pub fn with_garment(
        &self,
        exposure: Exposure,
        prior_wetness: u16,
        rain: u16,
        warmth_millicelsius: u64,
        rain_protection_per_thousand: u16,
    ) -> Exposure {
        let (wetness, saved_cooling) = if rain > 0 && rain_protection_per_thousand > 0 {
            let blocked = u32::from(rain) * u32::from(rain_protection_per_thousand) / 1000;
            let remaining = rain - blocked as u16;
            let wetness = if remaining > 0 {
                prior_wetness.saturating_add(remaining).min(1000)
            } else {
                prior_wetness.saturating_sub(self.drying_per_sample)
            };
            let cooling =
                |wetness| u64::from(wetness) * u64::from(self.wet_cooling_millicelsius) / 1000;
            (
                wetness,
                cooling(exposure.wetness).saturating_sub(cooling(wetness)),
            )
        } else {
            (exposure.wetness, 0)
        };
        let improvement = warmth_millicelsius.saturating_add(saved_cooling);
        Exposure {
            wetness,
            target_millicelsius: exposure
                .target_millicelsius
                .saturating_add_unsigned(improvement.min(u64::from(u32::MAX)) as u32),
        }
    }

    pub fn fatigue_gain(&self, offset: i32, additional_tolerance: u32) -> u32 {
        self.strain.map_or(0, |strain| {
            let comfortable = strain
                .comfortable_offset_millicelsius
                .saturating_add(additional_tolerance);
            offset.unsigned_abs().saturating_sub(comfortable)
                / strain.millicelsius_per_fatigue_unit.get()
        })
    }

    pub fn drift(&self, current: i32, target: i32) -> i32 {
        let limit = i64::from(self.approach_millicelsius.get());
        let change = (i64::from(target) - i64::from(current)).clamp(-limit, limit);
        (i64::from(current) + change) as i32
    }

    pub fn injury(&self, offset: i32, additional_tolerance: u32) -> u32 {
        let tolerance = self
            .tolerance_millicelsius
            .saturating_add(additional_tolerance);
        offset
            .unsigned_abs()
            .saturating_sub(tolerance)
            .div_ceil(self.injury_step_millicelsius.get())
    }
}
