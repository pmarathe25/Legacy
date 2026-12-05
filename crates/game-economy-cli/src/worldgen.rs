//! Generate independent physical regions and connected routes from authored biomes.
mod wildlife;
use super::{GatheringConfig, Region, ResourceConfig, Route, Scenario};
use rayon::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::num::{NonZeroU32, NonZeroU64};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    pub regions: NonZeroU32,
    pub min_route_millis: NonZeroU64,
    pub max_route_millis: NonZeroU64,
    biomes: Vec<Biome>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Biome {
    weight: NonZeroU32,
    #[serde(default)]
    stock: BTreeMap<String, u64>,
    #[serde(default)]
    stock_per_founder: BTreeMap<String, u64>,
    climate: Option<Weather>,
    #[serde(default)]
    resources: Vec<ResourcePatch>,
    #[serde(default)]
    wildlife: Vec<wildlife::Population>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourcePatch {
    good: String,
    capacity: NonZeroU64,
    yield_per_action: NonZeroU64,
    available: Option<u64>,
    renewal_rate: Option<game_economy::ResourceRenewalRate>,
    #[serde(default)]
    seasonal: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Weather {
    pub ambient_celsius: i16,
    #[serde(default)]
    pub wetting_per_sample: u16,
    #[serde(default)]
    pub shelter_buffer_celsius: u16,
}

struct Geography {
    pub regions: Vec<Region>,
    pub routes: Vec<Route>,
    pub climates: Vec<(u64, Weather)>,
    pub patches: Vec<ResourceConfig>,
}

impl Settings {
    fn generate(&self, seed: u64, travel_unit: u64) -> Result<Geography, String> {
        let min = self.min_route_millis.get();
        let max = self.max_route_millis.get();
        if min > max
            || travel_unit == 0
            || !min.is_multiple_of(travel_unit)
            || !max.is_multiple_of(travel_unit)
        {
            return Err(
                "generated route limits must be ordered multiples of the travel unit".into(),
            );
        }
        let biomes = self.cumulative_weights()?;
        let count = u64::from(self.regions.get());
        let (regions, climates): (Vec<_>, Vec<_>) = (1..=count)
            .into_par_iter()
            .map(|id| {
                let biome = self.biome(id, seed, &biomes);
                let region = Region {
                    id,
                    stock: biome.stock.clone(),
                    storage: None,
                };
                (region, biome.climate.map(|weather| (id, weather)))
            })
            .unzip();
        let shortest = min / travel_unit;
        let longest = max / travel_unit;
        let mut routes: Vec<_> = (2..=count)
            .into_par_iter()
            .flat_map_iter(|destination| {
                // Every parent precedes its child, so connectivity needs no shared search.
                let source =
                    1 + game_genetics::random(seed, destination, 0xc132) % (destination - 1);
                let ticks = shortest
                    + game_genetics::random(seed, destination, 0xc133) % (longest - shortest + 1);
                [
                    Route {
                        source,
                        destination,
                        ticks,
                    },
                    Route {
                        source: destination,
                        destination: source,
                        ticks,
                    },
                ]
            })
            .collect();
        routes.par_sort_unstable_by_key(|row| (row.source, row.destination));
        let patches = (1..=count)
            .into_par_iter()
            .flat_map_iter(|region| {
                self.biome(region, seed, &biomes)
                    .resources
                    .iter()
                    .map(move |patch| ResourceConfig {
                        id: 0,
                        region,
                        good: patch.good.clone(),
                        available: patch.available.unwrap_or(patch.capacity.get()),
                        capacity: patch.capacity.get(),
                        regrowth: 0,
                        renewal_rate: patch.renewal_rate,
                        seasonal: patch.seasonal,
                        yield_per_action: patch.yield_per_action.get(),
                    })
            })
            .collect();
        Ok(Geography {
            regions,
            routes,
            climates: climates.into_iter().flatten().collect(),
            patches,
        })
    }

    /// Add the biome's physical supplies for the people who actually start there.
    pub(super) fn stock_founders(
        &self,
        seed: u64,
        regions: &mut [Region],
        people: &[super::Resident],
    ) -> Result<(), String> {
        if self
            .biomes
            .iter()
            .all(|biome| biome.stock_per_founder.is_empty())
        {
            return Ok(());
        }
        let counts = people
            .par_iter()
            .fold(HashMap::<u64, u64>::new, |mut counts, person| {
                *counts.entry(person.region).or_default() += 1;
                counts
            })
            .reduce(HashMap::new, |mut first, second| {
                for (region, count) in second {
                    *first.entry(region).or_default() += count;
                }
                first
            });
        let weights = self.cumulative_weights()?;
        regions.par_iter_mut().try_for_each(|region| {
            let Some(&count) = counts.get(&region.id) else {
                return Ok(());
            };
            let biome = self.biome(region.id, seed, &weights);
            for (good, per_founder) in &biome.stock_per_founder {
                let stock = region.stock.entry(good.clone()).or_default();
                *stock = per_founder
                    .checked_mul(count)
                    .and_then(|amount| amount.checked_add(*stock))
                    .ok_or_else(|| {
                        format!(
                            "generated stock of {good} overflows in region {}",
                            region.id
                        )
                    })?;
            }
            Ok(())
        })
    }

    fn cumulative_weights(&self) -> Result<Vec<u64>, String> {
        if self.biomes.is_empty() {
            return Err("world generation requires a biome".into());
        }
        let mut total = 0u64;
        self.biomes
            .iter()
            .map(|biome| {
                total = total
                    .checked_add(u64::from(biome.weight.get()))
                    .ok_or("biome weight overflow")?;
                Ok(total)
            })
            .collect()
    }

    fn biome(&self, region: u64, seed: u64, weights: &[u64]) -> &Biome {
        let draw = game_genetics::random(seed, region, 0xc131) % weights[weights.len() - 1];
        &self.biomes[weights.partition_point(|limit| *limit <= draw)]
    }
}

pub(super) fn apply(scenario: &mut Scenario, seed: u64) -> Result<(), String> {
    let Some(settings) = &scenario.worldgen else {
        return Ok(());
    };
    if !scenario.regions.is_empty() || !scenario.routes.is_empty() {
        return Err("choose either authored regions and routes or world generation".into());
    }
    let unit = scenario.travel_unit_millis.unwrap_or(1);
    let world = settings.generate(seed, unit)?;
    if !world.climates.is_empty() {
        let environment = scenario
            .environment
            .as_mut()
            .ok_or("generated climates require thermal rules")?;
        let thermal = environment
            .thermal
            .as_mut()
            .ok_or("generated climates require thermal rules")?;
        let scheduled: std::collections::HashSet<_> =
            environment.regions.iter().map(|row| row.region).collect();
        environment
            .regions
            .extend(world.climates.iter().filter_map(|&(region, _)| {
                (!scheduled.contains(&region)).then_some(super::HazardConfig {
                    region,
                    damage: 0,
                    shelter: 0,
                    shelter_reduction: 0,
                    shelter_good: None,
                })
            }));
        let authored: std::collections::HashSet<_> = thermal
            .climates
            .iter()
            .filter(|climate| climate.season.is_none())
            .map(|climate| climate.region)
            .collect();
        thermal
            .climates
            .par_extend(
                world
                    .climates
                    .into_par_iter()
                    .filter_map(|(region, weather)| {
                        (!authored.contains(&region)).then_some(game_economy::Climate {
                            region,
                            season: None,
                            ambient_celsius: weather.ambient_celsius,
                            wetting_per_sample: weather.wetting_per_sample,
                            shelter_buffer_celsius: weather.shelter_buffer_celsius,
                        })
                    }),
            );
        thermal
            .climates
            .par_sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    }
    if !world.patches.is_empty() {
        let gathering = scenario.gathering.get_or_insert_with(|| GatheringConfig {
            max_hunger: u32::MAX,
            elapsed_renewal: true,
            elapsed_actions: true,
            inherit_births: false,
            nodes: Vec::new(),
            wild_plants: None,
            policies: Vec::new(),
        });
        if !gathering.elapsed_renewal && world.patches.iter().any(|row| row.renewal_rate.is_some())
        {
            return Err("generated renewable patches require elapsed gathering renewal".into());
        }
        let last_id = gathering.nodes.iter().map(|row| row.id).max().unwrap_or(0);
        let count =
            u64::try_from(world.patches.len()).map_err(|_| "too many generated resources")?;
        last_id
            .checked_add(count)
            .ok_or("generated resource identity overflow")?;
        gathering
            .nodes
            .extend(
                world
                    .patches
                    .into_iter()
                    .zip(1..=count)
                    .map(|(mut patch, offset)| {
                        patch.id = last_id + offset;
                        patch
                    }),
            );
    }
    scenario.regions = world.regions;
    scenario.routes = world.routes;
    scenario.travel_unit_millis = Some(unit);
    Ok(())
}
