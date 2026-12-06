//! Thermal protection and elapsed wear derive from actual carried garments.
use game_economy_work::tool_wear::ToolWear;
use game_environment::{Clothing, thermal::WornItem};
use game_lots::Container;
use std::cmp::Reverse;

#[derive(Clone, Copy)]
pub(super) struct GarmentWear {
    pub item: u64,
    pub periods: u64,
    pub remaining_millis: u64,
}

pub(super) struct Protection {
    pub warmth_millicelsius: u64,
    pub rain_per_thousand: u16,
    pub worn: Option<WornItem>,
}

/// Each elapsed exposure accounts for the item worn over the previous sample period.
pub(super) fn accrued_wear(
    worn: Option<WornItem>,
    holder: Option<&Container>,
    clothing: &[Clothing],
    sample_millis: u128,
) -> Option<GarmentWear> {
    let worn = worn?;
    let garment = &clothing[clothing
        .binary_search_by_key(&worn.good, |row| row.good)
        .ok()?];
    let period = u128::from(garment.wear_period_millis?.get());
    if !garment_lots(holder?, worn.good).any(|lot| lot.item == Some(worn.item)) {
        return None;
    }
    let elapsed = sample_millis.saturating_sub(worn.sample_millis);
    let elapsed = elapsed.saturating_add(u128::from(worn.credit_millis));
    Some(GarmentWear {
        item: worn.item,
        periods: (elapsed / period).min(u128::from(u64::MAX)) as u64,
        remaining_millis: (elapsed % period) as u64,
    })
}

pub(super) fn carried_protection(
    garment: Clothing,
    holder: Option<&Container>,
    opening: Option<GarmentWear>,
    conditions: Option<&ToolWear>,
    sample_millis: u128,
    millicelsius_per_unit: u32,
) -> Option<Protection> {
    let warmth = u64::from(garment.insulation) * u64::from(millicelsius_per_unit);
    // There may also be ordinary garments in older scenarios.
    if garment.wear_period_millis.is_none() {
        return Some(Protection {
            warmth_millicelsius: warmth,
            rain_per_thousand: garment.rain_protection_per_thousand,
            worn: None,
        });
    }
    let conditions = conditions.expect("validated garment conditions");
    let rule = conditions
        .rule(garment.good)
        .expect("validated garment rule");
    let (remaining, Reverse(item), credit_millis) = garment_lots(holder?, garment.good)
        .filter_map(|lot| {
            let item = lot.item?;
            let condition = conditions.condition(item)?;
            let wear = opening.filter(|wear| wear.item == item);
            let damage = rule.damage_after(condition.damage, wear.map_or(0, |wear| wear.periods));
            let remaining = rule.durability - damage;
            let credit_millis = wear.map_or(0, |wear| wear.remaining_millis);
            Some((remaining, Reverse(item), credit_millis))
        })
        .max()?;
    let fraction = u128::from(remaining);
    let durability = u128::from(rule.durability);
    let rain = u128::from(garment.rain_protection_per_thousand) * fraction / durability;
    let warmth = u128::from(warmth) * fraction / durability;
    Some(Protection {
        warmth_millicelsius: warmth as u64,
        rain_per_thousand: rain as u16,
        worn: Some(WornItem {
            good: garment.good,
            item,
            sample_millis,
            credit_millis,
        }),
    })
}

fn garment_lots(holder: &Container, good: u32) -> impl Iterator<Item = &game_lots::Lot> {
    let first = holder.lots.partition_point(|lot| lot.good < good);
    holder.lots[first..]
        .iter()
        .take_while(move |lot| lot.good == good)
}
