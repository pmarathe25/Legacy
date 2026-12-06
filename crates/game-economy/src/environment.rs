//! Regional exposure against actual people and currently available shelter.
use game_economy_person::{Person, travel::Travel};
use game_environment::Environment;
use game_lots::{Place, View};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

mod garments;
mod thermal;
pub use thermal::{ThermalInputs, ThermalProgress, apply_thermal};

fn shelter_capacity(hazard: &game_environment::Hazard, view: &View, demand: usize) -> usize {
    let extra = hazard
        .shelter_good
        .and_then(|good| {
            view.container(Place::Stock {
                region: hazard.region,
                good,
            })
            .map(|stock| stock.quantity(good))
        })
        .unwrap_or(0);
    u64::from(hazard.shelter)
        .saturating_add(extra)
        .min(demand as u64) as usize
}

pub fn validate(
    environment: Option<&Environment>,
    view: &View,
    goods: &HashSet<u32>,
) -> Result<(), String> {
    let Some(environment) = environment else {
        return Ok(());
    };
    let regions: HashSet<_> = view.regions().iter().copied().collect();
    environment.validate(&regions)?;
    if environment.regions.iter().any(|h| {
        h.shelter_good.is_some_and(|good| {
            !goods.contains(&good)
                || view
                    .container(Place::Stock {
                        region: h.region,
                        good,
                    })
                    .is_none()
        })
    }) {
        return Err("invalid shelter good".into());
    }
    Ok(())
}

pub fn apply(
    environment: Option<&Environment>,
    view: &View,
    travel: Option<&Travel>,
    people: &mut [Person],
    tick: u64,
    elapsed: Option<u128>,
) -> Vec<u64> {
    let Some(environment) = environment else {
        return Vec::new();
    };
    let journeys: HashMap<_, _> = travel
        .map_or(&[][..], |t| t.journeys.as_slice())
        .par_iter()
        .map(|j| (j.person, j.source))
        .collect();
    let mut residents: Vec<_> = people
        .par_iter()
        .filter_map(|p| (p.health > 0).then_some((p.region?, p.id)))
        .collect();
    if residents.par_windows(2).any(|p| p[0] > p[1]) {
        residents.par_sort_unstable();
    }
    let hazards: HashMap<_, _> = environment
        .regions
        .iter()
        .map(|h| {
            let first = residents.partition_point(|row| row.0 < h.region);
            let last = residents.partition_point(|row| row.0 <= h.region);
            let capacity = shelter_capacity(h, view, last - first);
            (h.region, (h, first, last, capacity))
        })
        .collect();
    let season = elapsed.map_or_else(
        || environment.season(tick),
        |millis| environment.season_at(millis, tick),
    );
    let exposure_index = elapsed
        .zip(environment.exposure_period_millis)
        .map_or(u128::from(tick.saturating_sub(1)), |(millis, period)| {
            millis / u128::from(period)
        });
    people
        .par_iter_mut()
        .filter_map(|person| {
            if person.health == 0 {
                return None;
            }
            let region = person.region.or_else(|| journeys.get(&person.id).copied());
            let (hazard, first, last, capacity) = region.and_then(|r| hazards.get(&r)).copied()?;
            let count = last - first;
            let sheltered = person.region.is_some()
                && count > 0
                && residents
                    .binary_search(&(hazard.region, person.id))
                    .ok()
                    .is_some_and(|index| {
                        let offset = (exposure_index % count as u128) as usize;
                        (index - first + count - offset) % count < capacity
                    });
            let damage = hazard.damage.saturating_sub(if sheltered {
                hazard.shelter_reduction
            } else {
                0
            });
            let damage = season.map_or(damage, |s| s.exposure(damage));
            let insulation =
                environment.choose_clothing(person.id, person.hunger, damage, |good| {
                    view.container(Place::Person(person.id))
                        .is_some_and(|holder| holder.quantity(good) > 0)
                });
            person.health = person
                .health
                .saturating_sub(damage.saturating_sub(insulation));
            (person.health == 0).then_some(person.id)
        })
        .collect()
}
