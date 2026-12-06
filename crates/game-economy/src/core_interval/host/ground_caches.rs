//! Choose to leave surplus goods at a finite cache near a regional stock.
use super::*;
use game_economy_local_transport::{
    Store,
    cache::{Cache, Preference, Surplus},
};
use game_lots::{Container, Movement, Place, Transaction};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroundCacheEvent {
    pub person: u64,
    pub region: u64,
    pub store: u64,
    pub at_millis: u128,
    pub created: bool,
    pub stored: Vec<Surplus>,
}

struct Deposit {
    profile: Preference,
    region: u64,
    store: Option<u64>,
    goods: Vec<Surplus>,
}

impl CoreHost {
    pub fn cache_controlled_surplus(
        &mut self,
        actor: u64,
        preference: Preference,
    ) -> Result<Option<GroundCacheEvent>, String> {
        self.controlled_person(actor)?;
        if actor != preference.person {
            return Err("a person can choose what to cache from their own pack".into());
        }
        if self.local_transport.is_none() {
            return Err("local storage is disabled".into());
        }
        let busy = self.blocked_with_rest(&[]).unwrap_or_default();
        let work = self.core.physical.work();
        if busy.binary_search(&actor).is_ok()
            || work
                .par_iter()
                .any(|row| row.job.worker == actor && row.phase == game_lot_runtime::Phase::Working)
        {
            return Err("the person is occupied".into());
        }
        self.choose_cache(preference)
            .map(|deposit| self.publish_caches(vec![deposit]))
            .transpose()
            .map(|result| result.and_then(|rows| rows.into_iter().next()))
    }

    pub(super) fn choose_personal_caches(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<GroundCacheEvent>, String> {
        let Some(caches) = self
            .local_transport
            .as_ref()
            .and_then(|owner| owner.caches.as_ref())
        else {
            return Ok(Vec::new());
        };
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let working: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        let choices = caches
            .preferences
            .par_iter()
            .filter_map(|&profile| {
                let person = self.core.person(profile.person)?;
                if person.controlled
                    || blocked.binary_search(&person.id).is_ok()
                    || working.contains(&person.id)
                {
                    return None;
                }
                self.choose_cache(profile)
            })
            .collect();
        self.publish_caches(choices)
    }

    fn choose_cache(&self, profile: Preference) -> Option<Deposit> {
        let person = self.core.person(profile.person)?;
        let region = person.region?;
        if person.health == 0 || !self.regional_stock_reachable(person.id, region) {
            return None;
        }
        let physical = &self.core.physical;
        let held = physical.custody(Place::Person(person.id))?;
        let store = self
            .local_transport
            .as_ref()?
            .caches
            .as_ref()
            .and_then(|owner| owner.get(person.id, region))
            .map(|cache| cache.store);
        let cache_space = store.map_or(profile.capacity.get(), |id| {
            physical
                .custody(Place::Inventory(id))
                .map_or(0, |row| row.capacity - row.used)
        });
        let now = physical.lot_instant(physical.tick());
        let catalog = physical.goods();
        let goods = profile.surplus(held, cache_space, physical.footprints(), now, |good| {
            let slot = catalog.binary_search_by_key(&good, |row| row.id).ok()?;
            Some(catalog[slot].food.as_ref()?.portion)
        });
        (!goods.is_empty()).then_some(Deposit {
            profile,
            region,
            store,
            goods,
        })
    }

    fn publish_caches(&mut self, choices: Vec<Deposit>) -> Result<Vec<GroundCacheEvent>, String> {
        if choices.is_empty() {
            return Ok(Vec::new());
        }
        let mut next = self.core.physical.last_inventory_id();
        let mut holders = Vec::new();
        let stores = choices
            .iter()
            .map(|deposit| {
                if let Some(id) = deposit.store {
                    return Ok(id);
                }
                next = next
                    .checked_add(1)
                    .ok_or("ground storage identity overflow")?;
                holders.push((
                    deposit.profile.person,
                    Container::new(
                        Place::Inventory(next),
                        deposit.profile.capacity.get(),
                        Vec::new(),
                    )?,
                ));
                Ok::<_, String>(next)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let actions: Vec<_> = choices
            .par_iter()
            .zip(&stores)
            .map(|(deposit, &store)| Transaction {
                id: deposit.profile.person,
                movements: deposit
                    .goods
                    .iter()
                    .map(|row| Movement {
                        id: 0,
                        from: Place::Person(deposit.profile.person),
                        to: Some(Place::Inventory(store)),
                        good: row.good,
                        quantity: row.quantity,
                        item: None,
                        batch: None,
                    })
                    .collect(),
                creations: Vec::new(),
            })
            .collect();
        let physical = self.core.physical.prepare_interval_cache_deposits(
            &actions,
            &holders,
            self.core.seed,
        )?;
        let now = self.core.simulated_millis();
        let post: Vec<_> = choices
            .into_par_iter()
            .zip(stores)
            .filter_map(|(deposit, store)| {
                let actor = deposit.profile.person;
                let slot = physical
                    .transactions()
                    .binary_search_by_key(&actor, |row| row.id)
                    .ok()?;
                physical.transactions()[slot]
                    .accepted
                    .then_some(GroundCacheEvent {
                        person: actor,
                        region: deposit.region,
                        store,
                        at_millis: now,
                        created: deposit.store.is_none(),
                        stored: deposit.goods,
                    })
            })
            .collect();
        let new: Vec<_> = post
            .par_iter()
            .filter(|row| row.created)
            .map(|row| Store {
                id: row.store,
                region: row.region,
                name: format!("Ground cache of {}", row.person),
                structure: None,
                ground_cache: Some(row.person),
            })
            .collect();
        let tool_update = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(owner) = tool_update {
            self.tool_wear = Some(owner);
        }
        if let Some(owner) = writing {
            self.writing = Some(owner);
        }
        if !new.is_empty() {
            let owner = self
                .local_transport
                .as_mut()
                .expect("caching requires local storage");
            let caches = Arc::make_mut(owner.caches.get_or_insert_with(Arc::default));
            caches
                .places
                .par_extend(post.par_iter().filter(|row| row.created).map(|row| Cache {
                    person: row.person,
                    region: row.region,
                    store: row.store,
                }));
            caches
                .places
                .par_sort_unstable_by_key(|row| (row.person, row.region));
            owner.stores.extend(new);
        }
        Ok(post)
    }
}
