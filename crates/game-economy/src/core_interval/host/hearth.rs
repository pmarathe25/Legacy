//! Use carried fuel to heat rooms that people actually reach.
use super::*;
use game_economy_local_transport::{Endpoint, walking::Location};
use game_environment::hearth::FuelBurned;
use game_lots::{Movement, Place, Transaction};

impl CoreHost {
    fn hearth_store(&self, store: u64) -> Option<&game_economy_local_transport::Store> {
        let owner = self.local_transport.as_ref()?;
        let index = owner
            .stores
            .binary_search_by_key(&store, |row| row.id)
            .ok()?;
        Some(&owner.stores[index])
            .filter(|row| row.structure.is_none_or(|structure| structure.intact))
    }

    fn fuel_draft(&self, actor: u64, store: u64, now: u128) -> Option<FuelBurned> {
        let fixture = self
            .environment
            .as_ref()?
            .hearths
            .as_ref()?
            .fixture(store)?;
        let site = self.hearth_store(store)?;
        let person = &self.core.people[self
            .core
            .people
            .binary_search_by_key(&actor, |row| row.id)
            .ok()?];
        if person.health == 0
            || person.region != Some(site.region)
            || fixture.warmth_at(now) > 0
            || !self
                .walking()?
                .present(actor, site.region, Endpoint::Store { id: store })
            || self.held_at(actor).is_some()
        {
            return None;
        }
        let custody = self.core.physical.custody(Place::Person(actor))?;
        let carried = custody
            .lots
            .iter()
            .filter(|lot| lot.good == fixture.fuel)
            .map(|lot| lot.quantity)
            .sum::<u64>();
        if carried < fixture.quantity.get() {
            return None;
        }
        Some(FuelBurned {
            actor,
            store,
            fuel: fixture.fuel,
            quantity: fixture.quantity.get(),
            at_millis: now,
            warm_until_millis: now.checked_add(u128::from(fixture.burn_millis.get()))?,
        })
    }

    /// Spend real fuel at the chosen local hearth.
    pub fn fuel_controlled_hearth(&mut self, actor: u64, store: u64) -> Result<FuelBurned, String> {
        self.controlled_person(actor)?;
        let busy = self.local_walk_exclusions(&[]);
        if busy.binary_search(&actor).is_ok() || self.construction_clock.site_of(actor).is_some() {
            return Err("the controlled person is occupied".into());
        }
        let now = self.core.simulated_millis();
        let request = self
            .fuel_draft(actor, store, now)
            .ok_or("lighting a hearth requires carried fuel, reach, and a cold hearth")?;
        self.burn_hearth_fuel(vec![request])?
            .into_iter()
            .next()
            .ok_or_else(|| "fuel was unavailable".into())
    }

    pub(super) fn choose_hearth_fuel(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<FuelBurned>, String> {
        let Some(environment) = &self.environment else {
            return Ok(Vec::new());
        };
        let Some(hearths) = environment
            .hearths
            .as_ref()
            .filter(|owner| !owner.choices.is_empty())
        else {
            return Ok(Vec::new());
        };
        let now = self.core.simulated_millis();
        let tick = self.core.physical.tick();
        let season = environment
            .season_at(now, tick)
            .map(|season| season.name.as_str());
        let Some(thermal) = &environment.thermal else {
            return Ok(Vec::new());
        };
        let mut candidates: Vec<_> = hearths
            .choices
            .par_iter()
            .filter_map(|choice| {
                let person = &self.core.people[self
                    .core
                    .people
                    .binary_search_by_key(&choice.person, |person| person.id)
                    .ok()?];
                let climate = thermal.climate(person.region?, season)?;
                if person.controlled || climate.ambient_celsius > choice.cold_at_or_below_celsius {
                    return None;
                }
                self.fuel_draft(choice.person, choice.store, now)
            })
            .collect();
        if candidates.is_empty() {
            return Ok(candidates);
        }
        let busy = self.local_walk_exclusions(blocked);
        if !busy.is_empty() {
            candidates.retain(|row| busy.binary_search(&row.actor).is_err());
        }
        candidates.par_sort_unstable_by_key(|row| (row.store, row.actor));
        candidates.dedup_by_key(|row| row.store);
        self.burn_hearth_fuel(candidates)
    }

    fn burn_hearth_fuel(
        &mut self,
        mut requests: Vec<FuelBurned>,
    ) -> Result<Vec<FuelBurned>, String> {
        if requests.is_empty() {
            return Ok(requests);
        }
        if self.core.has_due_event()? {
            return Err("publish pending physical events before using a hearth".into());
        }
        let actions: Vec<_> = requests
            .par_iter()
            .map(|row| Transaction {
                id: row.store,
                movements: vec![Movement {
                    id: row.store,
                    from: Place::Person(row.actor),
                    to: None,
                    good: row.fuel,
                    quantity: row.quantity,
                    batch: None,
                    item: None,
                }],
                creations: Vec::new(),
            })
            .collect();
        let draft = self
            .core
            .physical
            .prepare_interval_consumption(&actions, self.core.seed)?;
        let accepted = draft.transactions();
        requests.retain(|row| {
            accepted
                .binary_search_by_key(&row.store, |event| event.id)
                .ok()
                .is_some_and(|index| accepted[index].accepted)
        });
        if requests.is_empty() {
            return Ok(requests);
        }
        let tools = self.stage_tools(&[], None, draft.item_updates())?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        self.core.physical.commit_interval_consumption(draft)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        let fixtures = &mut self
            .environment
            .as_mut()
            .and_then(|owner| owner.hearths.as_mut())
            .expect("checked hearths")
            .fixtures;
        for row in &requests {
            let index = fixtures
                .binary_search_by_key(&row.store, |fixture| fixture.store)
                .expect("checked hearth");
            fixtures[index].warm_until_millis = Some(row.warm_until_millis);
        }
        self.work_checked_revision = None;
        Ok(requests)
    }

    pub(super) fn thermal_rooms(&self, now: u128) -> Vec<(u64, i32)> {
        let Some(owner) = self
            .environment
            .as_ref()
            .and_then(|owner| owner.hearths.as_ref())
        else {
            return Vec::new();
        };
        let Some(walking) = self.walking() else {
            return Vec::new();
        };
        walking
            .positions
            .par_iter()
            .filter_map(|position| {
                let Location::At {
                    region,
                    endpoint: Endpoint::Store { id },
                } = position.location
                else {
                    return None;
                };
                let fixture = owner.fixture(id)?;
                (self.hearth_store(id)?.region == region && self.held_at(position.person).is_none())
                    .then_some((position.person, fixture.warmth_at(now)))
            })
            .collect()
    }
}
