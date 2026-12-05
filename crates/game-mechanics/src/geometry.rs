//! The physical setting of a component with an adjustable arm or radius.
use serde::{Deserialize, Serialize};
use std::num::NonZeroU16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    pub drive: NonZeroU16,
    pub driven: NonZeroU16,
}

impl Adjustment {
    pub(super) fn fits(self, span: NonZeroU16) -> bool {
        self.drive <= span && self.driven <= span
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ratio {
    numerator: u64,
    denominator: u64,
}

impl Ratio {
    pub(super) fn new(numerator: u32, denominator: u32, adjusted: Option<Adjustment>) -> Self {
        let (drive, driven) = adjusted.map_or((1, 1), |setting| {
            (setting.drive.get(), setting.driven.get())
        });
        Self {
            numerator: u64::from(numerator) * u64::from(drive),
            denominator: u64::from(denominator) * u64::from(driven),
        }
    }

    pub(super) fn distance(self, input: u64) -> Result<u64, &'static str> {
        u64::try_from(u128::from(input) * u128::from(self.denominator) / u128::from(self.numerator))
            .map_err(|_| "mechanical travel overflow")
    }

    pub(super) fn raw_force(self, input: u64, efficiency: u16) -> u128 {
        u128::from(input) * u128::from(self.numerator) * u128::from(efficiency)
            / (u128::from(self.denominator) * 1000)
    }

    pub(super) fn force_required(self, output: u64, efficiency: u16) -> u128 {
        (u128::from(output) * u128::from(self.denominator) * 1000)
            .div_ceil(u128::from(self.numerator) * u128::from(efficiency))
    }
}
