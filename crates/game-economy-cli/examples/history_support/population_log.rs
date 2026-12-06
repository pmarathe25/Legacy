//! Observe wildlife arrivals and losses with no allocation on unchanged samples.
use game_fauna::Animal;

pub(super) struct PopulationChange<'a> {
    pub appeared: Vec<&'a Animal>,
    pub inactive: Vec<u64>,
}

pub(super) struct AnimalPopulation {
    living: Vec<u64>,
}

impl AnimalPopulation {
    pub(super) fn new(living: impl Iterator<Item = u64>) -> Self {
        Self {
            living: living.collect(),
        }
    }

    pub(super) fn observe<'a>(&mut self, animals: &'a [Animal]) -> Option<PopulationChange<'a>> {
        let alive = || animals.iter().filter(|animal| animal.health > 0);
        if alive()
            .map(|animal| animal.id)
            .eq(self.living.iter().copied())
        {
            return None;
        }
        // The fauna owner publishes its animals in identity order.
        let appeared = alive()
            .filter(|animal| self.living.binary_search(&animal.id).is_err())
            .collect();
        let inactive = self
            .living
            .iter()
            .copied()
            .filter(|id| {
                animals
                    .binary_search_by_key(id, |animal| animal.id)
                    .map_or(true, |index| animals[index].health == 0)
            })
            .collect();
        self.living.clear();
        self.living.extend(alive().map(|animal| animal.id));
        Some(PopulationChange { appeared, inactive })
    }
}
