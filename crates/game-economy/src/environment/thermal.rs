//! Match voluntary protection choices to physical shelter and personal custody.
use super::{garments, *};
use game_economy_work::tool_wear::ToolWear;
use game_environment::thermal::{Body, Exposure, Injury};
use game_lot_runtime::Runtime;
use std::cmp::Reverse;

pub struct ThermalProgress {
    pub bodies: Vec<Body>,
    pub injuries: Vec<Injury>,
    pub casualties: Vec<u64>,
    pub garment_wear: Vec<(u64, u64)>,
}

pub struct ThermalInputs<'a> {
    pub tolerance: &'a HashMap<u64, u32>,
    pub rooms: &'a [(u64, i32)],
    pub equipment: Option<(&'a Runtime, &'a ToolWear)>,
}

struct Sample {
    region: u64,
    previous: Option<Body>,
    outside: Exposure,
    inside: Exposure,
    seeks_shelter: bool,
    in_room: bool,
    rain: u16,
}

pub fn apply_thermal(
    environment: &Environment,
    view: &View,
    travel: Option<&Travel>,
    people: &mut [Person],
    (tick, sample_millis): (u64, u128),
    inputs: ThermalInputs<'_>,
) -> Option<ThermalProgress> {
    let ThermalInputs {
        tolerance,
        rooms,
        equipment,
    } = inputs;
    let thermal = environment.thermal.as_ref()?;
    let period = environment
        .exposure_period_millis
        .expect("validated elapsed climate");
    let cycle = sample_millis / u128::from(period);
    let season = environment
        .season_at(sample_millis, tick)
        .map(|season| season.name.as_str());
    let climates: HashMap<_, _> = environment
        .regions
        .par_iter()
        .filter_map(|hazard| Some((hazard.region, thermal.climate(hazard.region, season)?)))
        .collect();
    let journeys: HashMap<_, _> = travel
        .map_or(&[][..], |owner| owner.journeys.as_slice())
        .par_iter()
        .map(|journey| (journey.person, journey.source))
        .collect();
    let samples: Vec<_> = people
        .par_iter()
        .map(|person| {
            if person.health == 0 {
                return None;
            }
            let region = person
                .region
                .or_else(|| journeys.get(&person.id).copied())?;
            let previous = thermal.body(person.id);
            let wetness = previous.map_or(0, |body| body.wetness);
            let climate = climates.get(&region).copied();
            let room = rooms
                .binary_search_by_key(&person.id, |row| row.0)
                .ok()
                .map(|index| rooms[index].1);
            if climate.is_none() && previous.is_none() && room.is_none() {
                return None;
            }
            let outside = thermal.conditions(climate, wetness, false);
            let mut inside = thermal.conditions(climate, wetness, true);
            if let Some(heat) = room {
                inside.target_millicelsius = inside.target_millicelsius.saturating_add(heat);
            }
            let seeks_shelter = room.is_none()
                && person.region.is_some()
                && climate.is_some()
                && thermal.wants_shelter(person.id, outside, inside);
            Some(Sample {
                region,
                previous,
                outside,
                inside,
                seeks_shelter,
                in_room: room.is_some(),
                rain: climate.map_or(0, |climate| climate.wetting_per_sample),
            })
        })
        .collect();
    let mut seekers: Vec<_> = people
        .par_iter()
        .zip(&samples)
        .filter_map(|(person, sample)| {
            let sample = sample.as_ref().filter(|sample| sample.seeks_shelter)?;
            Some((sample.region, person.id))
        })
        .collect();
    seekers.par_sort_unstable();
    let capacity: HashMap<_, _> = environment
        .regions
        .par_iter()
        .filter_map(|hazard| {
            let first = seekers.partition_point(|row| row.0 < hazard.region);
            let last = seekers.partition_point(|row| row.0 <= hazard.region);
            let count = last - first;
            let capacity = shelter_capacity(hazard, view, count);
            (capacity > 0).then_some((hazard.region, (first, count, capacity)))
        })
        .collect();
    let rows: Vec<_> = people
        .par_iter_mut()
        .zip(samples)
        .filter_map(|(person, sample)| {
            let sample = sample?;
            let sheltered = sample.in_room
                || sample.seeks_shelter
                    && capacity
                        .get(&sample.region)
                        .is_some_and(|&(first, count, capacity)| {
                            let Ok(index) = seekers.binary_search(&(sample.region, person.id))
                            else {
                                return false;
                            };
                            let first_in_line = (cycle % count as u128) as usize;
                            (index - first + count - first_in_line) % count < capacity
                        });
            let exposure = if sheltered {
                sample.inside
            } else {
                sample.outside
            };
            let first_choice = environment
                .clothing_choices
                .partition_point(|row| row.person < person.id);
            let choices = &environment.clothing_choices[first_choice..];
            let has_choices = choices.first().is_some_and(|row| row.person == person.id);
            let good_stock = has_choices
                .then(|| view.container(Place::Person(person.id)))
                .flatten();
            let previous_worn = sample.previous.and_then(|body| body.worn);
            let holder = equipment
                .filter(|_| has_choices || previous_worn.is_some())
                .and_then(|(physical, _)| physical.custody(Place::Person(person.id)));
            let opening =
                garments::accrued_wear(previous_worn, holder, &environment.clothing, sample_millis);
            let previous_wetness = sample.previous.map_or(0, |body| body.wetness);
            let rain = if sheltered { 0 } else { sample.rain };
            let garment = choices
                .iter()
                .take_while(|row| row.person == person.id)
                .filter_map(|choice| {
                    if !good_stock.is_some_and(|holder| holder.quantity(choice.good) > 0) {
                        return None;
                    }
                    let garment = environment
                        .clothing
                        .binary_search_by_key(&choice.good, |row| row.good)
                        .ok()
                        .map(|i| environment.clothing[i])?;
                    let protection = garments::carried_protection(
                        garment,
                        holder,
                        opening,
                        equipment.map(|(_, owner)| owner),
                        sample_millis,
                        thermal.clothing_millicelsius_per_unit,
                    )?;
                    let conditions = thermal.with_garment(
                        exposure,
                        previous_wetness,
                        rain,
                        protection.warmth_millicelsius,
                        protection.rain_per_thousand,
                    );
                    let benefit = i128::from(exposure.target_millicelsius.unsigned_abs())
                        - i128::from(conditions.target_millicelsius.unsigned_abs());
                    let score = benefit * i128::from(choice.protection_weight)
                        + i128::from(person.hunger) * i128::from(choice.hunger_weight)
                        - i128::from(choice.effort);
                    (person.controlled || score > 0).then_some((
                        score,
                        Reverse(choice.good),
                        conditions,
                        protection.worn,
                    ))
                })
                .max_by_key(|row| (row.0, row.1));
            let conditions = garment.map_or(exposure, |row| row.2);
            let current = sample.previous.map_or(0, |body| body.offset_millicelsius);
            let offset = thermal.drift(current, conditions.target_millicelsius);
            let hardiness = tolerance.get(&person.id).copied().unwrap_or(0);
            let damage = thermal.injury(offset, hardiness);
            let damage = damage.min(person.health);
            person.health -= damage;
            let body = Body {
                person: person.id,
                offset_millicelsius: offset,
                wetness: conditions.wetness,
                garment: garment.map(|row| row.1.0),
                worn: garment.and_then(|row| row.3),
                sheltered,
                thermal_fatigue_gain: thermal.fatigue_gain(offset, hardiness),
            };
            let injury = (damage > 0).then_some(Injury {
                person: person.id,
                region: sample.region,
                core_offset_millicelsius: offset,
                wetness: body.wetness,
                garment: body.garment,
                sheltered,
                damage,
            });
            let death = (person.health == 0).then_some(person.id);
            let retain_body =
                offset != 0 || body.wetness != 0 || body.garment.is_some() || sheltered;
            let wear = opening
                .filter(|wear| wear.periods > 0)
                .map(|wear| (wear.item, wear.periods));
            Some((retain_body.then_some(body), injury, death, wear))
        })
        .collect();
    Some(ThermalProgress {
        bodies: rows.par_iter().filter_map(|row| row.0).collect(),
        injuries: rows.par_iter().filter_map(|row| row.1).collect(),
        casualties: rows.par_iter().filter_map(|row| row.2).collect(),
        garment_wear: if equipment.is_some() {
            rows.par_iter().filter_map(|row| row.3).collect()
        } else {
            Vec::new()
        },
    })
}
