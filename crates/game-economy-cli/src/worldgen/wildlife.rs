//! Populate authored habitats with independently seeded animals.
use super::Settings;
use game_fauna::{Animal, Fauna, Species};
use game_genetics::{Genome, NamedAlleles, Sex, random};
use rayon::prelude::*;
use serde::Deserialize;
use std::{collections::HashMap, num::NonZeroU32, sync::Arc};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Population {
    species: u32,
    count: NonZeroU32,
}

impl Settings {
    pub(crate) fn seed_wildlife(&self, seed: u64, fauna: Option<&mut Fauna>) -> Result<(), String> {
        if self.biomes.iter().all(|biome| biome.wildlife.is_empty()) {
            return Ok(());
        }
        let fauna = fauna.ok_or("generated wildlife requires authored species")?;
        let weights = self.cumulative_weights()?;
        let count = u64::from(self.regions.get());
        let populations: Vec<_> = (1..=count)
            .into_par_iter()
            .flat_map_iter(|region| {
                self.biome(region, seed, &weights)
                    .wildlife
                    .iter()
                    .map(move |row| (region, row))
            })
            .collect();
        let species: HashMap<_, _> = fauna.species.par_iter().map(|row| (row.id, row)).collect();
        let mut next = fauna.next_id;
        let cohorts = populations
            .into_iter()
            .map(|(region, row)| {
                let start = next;
                next = next
                    .checked_add(u64::from(row.count.get()))
                    .ok_or("generated animal identity overflow")?;
                let species = species
                    .get(&row.species)
                    .copied()
                    .ok_or_else(|| format!("unknown generated species {}", row.species))?;
                Ok::<_, String>((region, species, start..next))
            })
            .collect::<Result<Vec<_>, _>>()?;
        fauna
            .animals
            .par_extend(cohorts.into_par_iter().flat_map(|(region, species, ids)| {
                ids.into_par_iter()
                    .map(move |id| animal(seed, region, species, id))
            }));
        fauna.next_id = next;
        Ok(())
    }
}

fn animal(seed: u64, region: u64, species: &Species, id: u64) -> Animal {
    let seed = seed ^ u64::from(species.id) ^ 0x91e47;
    let allele = |lane| (random(seed, id, lane) % 1001) as u16;
    let named_loci = species.traits.as_ref().map(|catalog| {
        Arc::new(
            catalog
                .loci
                .iter()
                .filter_map(|locus| {
                    let lane = 11 + 2 * u64::from(locus.id);
                    let alleles = [allele(lane), allele(lane + 1)];
                    (alleles != locus.default_alleles).then_some(NamedAlleles {
                        locus: locus.id,
                        alleles,
                    })
                })
                .collect(),
        )
    });
    Animal {
        id,
        species: species.id,
        region,
        age: species.adult_age,
        health: species.max_health,
        hunger: 0,
        genome: Genome {
            sex: if random(seed, id, 0).is_multiple_of(2) {
                Sex::Female
            } else {
                Sex::Male
            },
            alleles: std::array::from_fn(|locus| {
                let lane = 1 + 2 * locus as u64;
                [allele(lane), allele(lane + 1)]
            }),
            mate_desire: [allele(9), allele(10)],
            named_loci,
        },
        pregnancy: None,
        parents: None,
        social_response: species.newborn_social_response.clone(),
        handling_response: species.newborn_handling_response.clone(),
        restraint_response: species.newborn_restraint_response.clone(),
        opinions: Vec::new(),
    }
}
