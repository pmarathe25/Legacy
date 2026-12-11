//! Person- and location-owned physical lots with staged expiry and movement.
mod batch_allocation;
mod compose;
mod expiry;
mod maturation;
mod temperature;
mod view;
pub use batch_allocation::{BatchAllocation, BatchCount, BatchRange};
pub use compose::{Composed, compose};
pub use game_lot_model::{
    Container, Creation, Footprint, Footprints, Lot, LotList, Movement, Outcome, OutcomeBatch,
    OutcomeHeader, OutcomeRef, Place, PlaceIndex, SimpleTransfer, Spoilage, State, StorageClimate,
    StorageTemperature, Transaction, TransactionOutcome, deadline,
};
use rayon::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
pub use view::{Balance, ContainerView, View};

static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(1);

fn instance() -> Result<u64, String> {
    NEXT_INSTANCE
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| "lot store instance overflow".into())
}

pub struct Store {
    state: State,
    instance: u64,
    items: Vec<(u64, Place)>,
    item_places: Vec<Place>,
    expiry: expiry::ExpiryIndex,
}
/// An elapsed advance can update just the clock or also remove due lots.
pub struct ExpiryDraft {
    instance: u64,
    revision: u64,
    before: u64,
    at: u64,
    custody: Option<Draft>,
}

impl ExpiryDraft {
    pub fn spoiled(&self) -> &[Spoilage] {
        self.custody.as_ref().map_or(&[], Draft::spoiled)
    }
}

/// Tentative new custody is removed automatically unless its boundary commits.
pub struct Stage<'a> {
    store: &'a mut Store,
    added: Vec<Place>,
    revision: u64,
    committed: bool,
}
impl Stage<'_> {
    pub fn prepare_transactions(
        &self,
        seed: u64,
        actions: &[Transaction],
    ) -> Result<Draft, String> {
        self.store.prepare_transactions(seed, actions)
    }
    pub fn prepare_transactions_now(
        &self,
        seed: u64,
        actions: &[Transaction],
    ) -> Result<Draft, String> {
        self.store.prepare_transactions_now(seed, actions)
    }
    pub fn commit(mut self, draft: Draft) -> Result<(Vec<Outcome>, Vec<Spoilage>), String> {
        let result = self.store.commit(draft)?;
        self.committed = true;
        Ok(result)
    }
}
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if self.committed || self.added.is_empty() {
            return;
        }
        self.store.state.containers = std::mem::take(&mut self.store.state.containers)
            .into_par_iter()
            .filter(|row| self.added.binary_search(&row.place).is_err())
            .collect();
        self.store.state.revision = self.revision;
    }
}
/// An unpublished snapshot; its physical changes cannot be altered by callers.
pub struct Draft {
    inner: game_lot_planning::Draft,
    base_elapsed_millis: Option<u64>,
    additions: Vec<Container>,
    retire: Vec<Place>,
    item_updates: Vec<(u64, Option<Place>)>,
    batch_next: Option<u64>,
    temperatures: Option<Vec<StorageTemperature>>,
}
impl Draft {
    /// Staged item custody updates; `None` means the item was consumed.
    /// This remains available even when ordinary movement receipts are drained.
    pub fn item_updates(&self) -> &[(u64, Option<Place>)] {
        &self.item_updates
    }
    pub fn outcomes(&self) -> Vec<Outcome> {
        self.inner
            .outcomes
            .par_iter()
            .map(OutcomeRef::to_owned)
            .collect()
    }
    pub fn spoiled(&self) -> &[Spoilage] {
        &self.inner.spoiled
    }
    /// Move receipt data to a detached owner. The draft still commits the same
    /// custody changes, but its eventual commit returns no drained receipts.
    pub fn take_receipts(&mut self) -> (Vec<Outcome>, Vec<Spoilage>) {
        (
            std::mem::take(&mut self.inner.outcomes).into_owned(),
            std::mem::take(&mut self.inner.spoiled),
        )
    }
    /// Move the packed receipts without materializing individually owned lots.
    pub fn take_outcome_batch(&mut self) -> (OutcomeBatch, Vec<Spoilage>) {
        (
            std::mem::take(&mut self.inner.outcomes),
            std::mem::take(&mut self.inner.spoiled),
        )
    }
    pub fn creations(&self) -> &[(u64, bool)] {
        &self.inner.creations
    }
    pub fn transactions(&self) -> &[TransactionOutcome] {
        &self.inner.transactions
    }
}
fn normalize_climate(state: &mut State) -> Result<(), String> {
    if let Some(climate) = &mut state.storage_climate {
        climate.places.par_sort_unstable_by_key(|row| row.place);
        climate
            .aging_rates
            .sort_unstable_by_key(|row| row.from_celsius);
        if state.expiry_millis.is_none()
            || climate
                .places
                .par_windows(2)
                .any(|pair| pair[0].place == pair[1].place)
            || climate.places.par_iter().any(|row| !row.place.valid())
            || climate
                .aging_rates
                .windows(2)
                .any(|pair| pair[0].from_celsius == pair[1].from_celsius)
            || climate
                .aging_rates
                .iter()
                .any(|rate| rate.per_thousand == 0)
        {
            return Err("invalid elapsed storage conditions".into());
        }
    }
    Ok(())
}

impl Store {
    /// Date starting goods once for their first storage conditions.
    pub fn date_authored_custody(state: &mut State) -> Result<(), String> {
        normalize_climate(state)?;
        if !state.ages_with_temperature() {
            return Ok(());
        }
        let at = state
            .expiry_millis
            .ok_or("elapsed storage requires a clock")?;
        let containers = state
            .containers
            .par_iter()
            .map(|holder| {
                if holder.next_expiry.is_none() {
                    return Ok(holder.clone());
                }
                let mut lots = holder.lots.clone();
                for lot in &mut lots {
                    state.date_lot(lot, None, holder.place, at)?;
                }
                Container::with_footprints(holder.place, holder.capacity, lots, &state.footprints)
            })
            .collect::<Result<_, _>>()?;
        state.containers = containers;
        Ok(())
    }
    /// Validate a saved state once; subsequent mutations go through staged drafts.
    pub fn compile(mut state: State) -> Result<Self, String> {
        normalize_climate(&mut state)?;
        state.footprints.validate()?;
        let now = state.expiry_millis.unwrap_or(state.tick);
        if state
            .containers
            .par_windows(2)
            .any(|pair| pair[0].place >= pair[1].place)
            || state.containers.par_iter().any(|container| {
                container.validate_with(&state.footprints).is_err()
                    || container.next_expiry.is_some_and(|at| at <= now)
                    || container
                        .lots
                        .iter()
                        .any(|lot| !state.valid_age(container.place, lot))
            })
        {
            return Err("invalid lot state".into());
        }
        if state.next_batch.is_some_and(|next| {
            next == 0
                || state.containers.par_iter().any(|container| {
                    container
                        .lots
                        .iter()
                        .any(|lot| lot.batch.is_some_and(|batch| batch >= next))
                })
        }) {
            return Err("invalid batch allocation high-water mark".into());
        }
        let mut items: Vec<_> = state
            .containers
            .par_iter()
            .flat_map_iter(|container| {
                container
                    .lots
                    .iter()
                    .filter_map(|lot| lot.item.map(|id| (id, container.place)))
            })
            .collect();
        items.par_sort_unstable_by_key(|row| row.0);
        if items.par_windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("duplicate physical item".into());
        }
        let instance = instance()?;
        let item_places = item_places(&items);
        let expiry = expiry::ExpiryIndex::new(&state.containers);
        Ok(Self {
            state,
            instance,
            items,
            item_places,
            expiry,
        })
    }
    /// Load custody whose expiration dates are expressed as absolute milliseconds.
    pub fn compile_elapsed(mut state: State, elapsed_millis: u64) -> Result<Self, String> {
        state.expiry_millis = Some(elapsed_millis);
        Self::compile(state)
    }
    /// Stage new empty custody with the same commit/rollback boundary as actions.
    pub fn stage(&mut self, containers: Vec<Container>) -> Result<Stage<'_>, String> {
        let mut added: Vec<_> = containers.par_iter().map(|row| row.place).collect();
        added.par_sort_unstable();
        let revision = self.state.revision;
        // A discarded stage must never make an escaped draft valid again.
        let next_instance = if added.is_empty() {
            self.instance
        } else {
            instance()?
        };
        self.add_empty(containers)?;
        self.instance = next_instance;
        Ok(Stage {
            store: self,
            added,
            revision,
            committed: false,
        })
    }
    /// Register new, empty custody before staging actions for newborns or jobs.
    /// Existing drafts become stale. Duplicate or nonempty entries fail atomically.
    pub fn add_empty(&mut self, mut containers: Vec<Container>) -> Result<(), String> {
        if containers.is_empty() {
            return Ok(());
        }
        containers.par_sort_unstable_by_key(|row| row.place);
        if containers
            .par_windows(2)
            .any(|pair| pair[0].place == pair[1].place)
            || containers.par_iter().any(|row| {
                row.validate().is_err()
                    || row.used != 0
                    || self
                        .state
                        .containers
                        .binary_search_by_key(&row.place, |old| old.place)
                        .is_ok()
            })
        {
            return Err("invalid or existing new custody".into());
        }
        let revision = self
            .state
            .revision
            .checked_add(1)
            .ok_or("lot revision overflow")?;
        self.state.containers.append(&mut containers);
        self.state
            .containers
            .par_sort_unstable_by_key(|row| row.place);
        self.state.revision = revision;
        Ok(())
    }
    /// Retire empty custody after a job or person no longer needs it.
    pub fn remove_empty(&mut self, mut places: Vec<Place>) -> Result<(), String> {
        if places.is_empty() {
            return Ok(());
        }
        places.par_sort_unstable();
        if places.par_windows(2).any(|pair| pair[0] == pair[1])
            || places.par_iter().any(|place| {
                self.state
                    .containers
                    .binary_search_by_key(place, |row| row.place)
                    .map_or(true, |index| self.state.containers[index].used != 0)
            })
        {
            return Err("missing, duplicate, or nonempty custody".into());
        }
        let revision = self
            .state
            .revision
            .checked_add(1)
            .ok_or("lot revision overflow")?;
        self.state.containers = std::mem::take(&mut self.state.containers)
            .into_par_iter()
            .filter(|row| places.binary_search(&row.place).is_err())
            .collect();
        self.state.revision = revision;
        Ok(())
    }
    /// Build one immutable aggregate view for decision owners at this or the next boundary.
    pub fn view(&self, boundary: u64) -> Result<View, String> {
        view::prepare(
            &self.state,
            boundary,
            self.state.expiry_millis.unwrap_or(boundary),
        )
    }
    /// Read only regional stock without materializing personal or job custody.
    pub fn stock_view(&self, boundary: u64) -> Result<View, String> {
        view::prepare_stocks(
            &self.state,
            boundary,
            self.state.expiry_millis.unwrap_or(boundary),
        )
    }
    /// Earliest pending expiry in the custody clock, rebuilt when a save loads.
    pub fn next_expiry(&self) -> Option<u64> {
        self.expiry.next()
    }
    pub fn storage_celsius(&self, place: Place) -> i16 {
        const AMBIENT_CELSIUS: i16 = 20;
        self.state
            .storage_climate
            .as_ref()
            .map_or(AMBIENT_CELSIUS, |climate| climate.temperature(place))
    }

    pub fn elapsed_millis(&self) -> Option<u64> {
        self.state.expiry_millis
    }

    /// Prepare one elapsed segment ending at or before the earliest pending expiry.
    pub fn prepare_expiry_at(&self, at: u64) -> Result<ExpiryDraft, String> {
        let before = self
            .state
            .expiry_millis
            .ok_or("custody uses boundary expiry")?;
        if before > at || self.expiry.next().is_some_and(|due| due < at) {
            return Err("elapsed custody must reach each expiry in order".into());
        }
        let custody = if self.expiry.next() == Some(at) {
            let time = game_lot_planning::TransactionTime {
                at,
                next_tick: self.state.tick,
            };
            let planned = self.expiry.prepare(&self.state, self.instance, time)?;
            Some(self.item_draft(planned, Vec::new(), false)?)
        } else {
            None
        };
        Ok(ExpiryDraft {
            instance: self.instance,
            revision: self.state.revision,
            before,
            at,
            custody,
        })
    }

    /// Replace expired preparations at the same instant as their old goods leave custody.
    pub fn stage_matured(
        &self,
        draft: &mut ExpiryDraft,
        creations: &[Creation],
        is_prepared: impl Fn(u32) -> bool,
    ) -> Result<Vec<(u64, bool)>, String> {
        self.validate_expiry_at(draft)?;
        let custody = draft
            .custody
            .as_mut()
            .ok_or("no preparations expire here")?;
        let result = if creations.is_empty() {
            Vec::new()
        } else {
            maturation::stage(&self.state, &mut custody.inner, draft.at, creations)?
        };
        custody.inner.spoiled.retain(|row| !is_prepared(row.good));
        Ok(result)
    }

    /// Stage other custody effects from the same elapsed event atomically.
    pub fn stage_expiry_custody(
        &self,
        draft: &mut ExpiryDraft,
        people: Vec<Container>,
        batches: Option<BatchAllocation>,
    ) -> Result<(), String> {
        self.validate_expiry_at(draft)?;
        if people.is_empty() && batches.is_none() {
            return Ok(());
        }
        if draft.custody.is_none() {
            draft.custody = Some(self.prepare_idle(false)?);
        }
        let custody = draft.custody.as_mut().expect("prepared expiry custody");
        self.add_empty_in(custody, people)?;
        if let Some(batches) = batches {
            self.attach_batch_allocation(custody, batches)?;
        }
        Ok(())
    }

    pub fn validate_expiry_at(&self, draft: &ExpiryDraft) -> Result<(), String> {
        if self.instance != draft.instance
            || self.state.revision != draft.revision
            || self.state.expiry_millis != Some(draft.before)
        {
            return Err("stale elapsed custody draft".into());
        }
        if let Some(custody) = &draft.custody {
            self.validate_commit(custody)?;
        }
        Ok(())
    }

    pub fn commit_expiry_at(&mut self, draft: ExpiryDraft) -> Result<Vec<Spoilage>, String> {
        self.validate_expiry_at(&draft)?;
        let spoiled = if let Some(custody) = draft.custody {
            self.commit(custody)?.1
        } else {
            Vec::new()
        };
        self.state.expiry_millis = Some(draft.at);
        Ok(spoiled)
    }

    fn transaction_time(
        &self,
        advance: bool,
    ) -> Result<game_lot_planning::TransactionTime, String> {
        let tick = self
            .state
            .tick
            .checked_add(u64::from(advance))
            .ok_or("lot tick overflow")?;
        Ok(game_lot_planning::TransactionTime {
            at: self.state.expiry_millis.unwrap_or(tick),
            next_tick: tick,
        })
    }

    pub fn tick(&self) -> u64 {
        self.state.tick
    }
    /// Generation of committed custody changes.
    pub fn revision(&self) -> u64 {
        self.state.revision
    }
    pub fn next_batch(&self) -> Option<u64> {
        self.state.next_batch
    }
    /// Enable durable generated batch IDs. Existing drafts become stale.
    pub fn enable_batch_allocator(&mut self, minimum: u64) -> Result<u64, String> {
        if minimum == 0 {
            return Err("invalid batch allocator minimum".into());
        }
        if self.state.next_batch.is_some() {
            return Err("batch allocator already enabled".into());
        }
        let highest = self
            .state
            .containers
            .par_iter()
            .flat_map_iter(|container| container.lots.iter().filter_map(|lot| lot.batch))
            .max();
        let next = match highest {
            Some(id) => minimum.max(id.checked_add(1).ok_or("batch identity overflow")?),
            None => minimum,
        };
        let revision = self
            .state
            .revision
            .checked_add(1)
            .ok_or("lot revision overflow")?;
        self.state.next_batch = Some(next);
        self.state.revision = revision;
        Ok(next)
    }

    /// Assign speculative, disjoint ranges in stable owner order without mutation.
    pub fn plan_batches(&self, counts: &[BatchCount]) -> Result<BatchAllocation, String> {
        let opening = self
            .state
            .next_batch
            .ok_or("batch allocator is not enabled")?;
        let mut counts = counts.to_vec();
        counts.sort_unstable_by_key(|row| row.owner);
        if counts.iter().any(|row| row.owner == 0 || row.count == 0)
            || counts.windows(2).any(|rows| rows[0].owner == rows[1].owner)
        {
            return Err("invalid batch allocation counts".into());
        }
        let mut next = opening;
        let mut ranges = Vec::with_capacity(counts.len());
        for row in counts {
            ranges.push(BatchRange {
                owner: row.owner,
                start: next,
                count: row.count,
            });
            next = next
                .checked_add(row.count)
                .ok_or("batch identity overflow")?;
        }
        Ok(BatchAllocation {
            instance: self.instance,
            revision: self.state.revision,
            opening,
            next,
            ranges,
        })
    }
    /// Attach identities for owner state staged alongside an already prepared
    /// physical draft. The caller must publish that owner state atomically with
    /// this draft; no creation in the draft may use the reserved range.
    pub fn attach_batch_allocation(
        &self,
        draft: &mut Draft,
        allocation: BatchAllocation,
    ) -> Result<(), String> {
        self.validate_commit(draft)?;
        if draft.batch_next.is_some()
            || allocation.instance != self.instance
            || allocation.revision != self.state.revision
            || self.state.next_batch != Some(allocation.opening)
        {
            return Err("stale or duplicate batch allocation".into());
        }
        draft.batch_next = Some(allocation.next);
        Ok(())
    }
    /// Borrow the ordered committed custody without copying it.
    pub fn containers(&self) -> &[Container] {
        &self.state.containers
    }
    pub fn container(&self, place: Place) -> Option<&Container> {
        self.state
            .containers
            .binary_search_by_key(&place, |row| row.place)
            .ok()
            .map(|index| &self.state.containers[index])
    }
    pub fn footprints(&self) -> &Footprints {
        &self.state.footprints
    }

    pub fn export(&self) -> State {
        self.state.clone()
    }
    /// Current physical custody of an identified item, if it exists.
    pub fn item_place(&self, id: u64) -> Option<Place> {
        let direct = self
            .items
            .first()
            .and_then(|row| id.checked_sub(row.0))
            .and_then(|offset| usize::try_from(offset).ok())
            .filter(|&index| self.items.get(index).is_some_and(|row| row.0 == id));
        direct
            .or_else(|| self.items.binary_search_by_key(&id, |row| row.0).ok())
            .map(|i| self.items[i].1)
    }
    /// Highest currently held unique item identity, if any.
    pub fn highest_item(&self) -> Option<u64> {
        self.items.last().map(|row| row.0)
    }
    /// Find the first unused item identity at or above `start`.
    pub fn next_unused_item(&self, start: u64) -> Option<u64> {
        if start == 0 {
            return None;
        }
        let base = self.items.partition_point(|row| row.0 < start);
        let mut low = 0usize;
        let mut high = self.items.len() - base;
        while low < high {
            let middle = low + (high - low) / 2;
            let expected = start.checked_add(u64::try_from(middle).ok()?);
            if expected == Some(self.items[base + middle].0) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        start.checked_add(u64::try_from(low).ok()?)
    }
    /// Allocate distinct unused identities in ascending order without mutating custody.
    pub fn next_unused_items(&self, start: u64, count: usize) -> Option<Vec<u64>> {
        if start == 0 {
            return None;
        }
        let base = self.items.partition_point(|row| row.0 < start);
        (0..count)
            .into_par_iter()
            .map(|rank| {
                let rank = u64::try_from(rank).ok()?;
                let mut low = 0usize;
                let mut high = self.items.len() - base;
                while low < high {
                    let middle = low + (high - low) / 2;
                    let occupied_before = u64::try_from(middle).ok()?;
                    let gaps = self.items[base + middle].0 - start - occupied_before;
                    if gaps <= rank {
                        low = middle + 1;
                    } else {
                        high = middle;
                    }
                }
                start
                    .checked_add(rank)?
                    .checked_add(u64::try_from(low).ok()?)
            })
            .collect()
    }
    fn touches_item(&self, movement: &Movement) -> bool {
        self.item_places.binary_search(&movement.from).is_ok()
            || movement
                .to
                .is_some_and(|place| self.item_places.binary_search(&place).is_ok())
    }
    fn item_draft(
        &self,
        inner: game_lot_planning::Draft,
        additions: Vec<Container>,
        check_items: bool,
    ) -> Result<Draft, String> {
        let mut item_updates = Vec::new();
        if check_items {
            let mut containers: Vec<_> = self
                .state
                .containers
                .par_iter()
                .chain(additions.par_iter())
                .collect();
            if !additions.is_empty() {
                containers.par_sort_unstable_by_key(|row| row.place);
            }
            let changes: Vec<_> = match &inner.changes {
                game_lot_planning::Changes::Empty => Vec::new(),
                game_lot_planning::Changes::Flat(rows) => rows.par_iter().collect(),
                game_lot_planning::Changes::Runs(runs) => {
                    runs.par_iter().flat_map_iter(|run| run.iter()).collect()
                }
            };
            if changes.par_iter().any(|(index, row)| {
                containers
                    .get(*index)
                    .is_none_or(|old| old.place != row.place)
            }) {
                return Err("invalid item custody change".into());
            }
            let mut removed: Vec<_> = changes
                .par_iter()
                .filter(|(index, _)| containers[*index].lots.len() < 2048)
                .flat_map_iter(|(index, _)| {
                    containers[*index].lots.iter().filter_map(|lot| lot.item)
                })
                .chain(
                    changes
                        .par_iter()
                        .filter(|(index, _)| containers[*index].lots.len() >= 2048)
                        .flat_map(|(index, _)| {
                            containers[*index]
                                .lots
                                .par_iter()
                                .filter_map(|lot| lot.item)
                        }),
                )
                .collect();
            let mut added: Vec<_> = changes
                .par_iter()
                .filter(|(_, row)| row.lots.len() < 2048)
                .flat_map_iter(|(_, row)| {
                    row.lots
                        .iter()
                        .filter_map(|lot| lot.item.map(|id| (id, row.place)))
                })
                .chain(
                    changes
                        .par_iter()
                        .filter(|(_, row)| row.lots.len() >= 2048)
                        .flat_map(|(_, row)| {
                            row.lots
                                .par_iter()
                                .filter_map(|lot| lot.item.map(|id| (id, row.place)))
                        }),
                )
                .collect();
            rayon::join(
                || removed.par_sort_unstable(),
                || added.par_sort_unstable_by_key(|row| row.0),
            );
            if added.par_windows(2).any(|pair| pair[0].0 == pair[1].0)
                || added.par_iter().any(|(id, _)| {
                    self.items.binary_search_by_key(id, |row| row.0).is_ok()
                        && removed.binary_search(id).is_err()
                })
            {
                return Err("duplicate physical item".into());
            }
            item_updates = removed
                .par_iter()
                .filter_map(|&id| {
                    let next = added
                        .binary_search_by_key(&id, |row| row.0)
                        .ok()
                        .map(|i| added[i].1);
                    let previous = self
                        .items
                        .binary_search_by_key(&id, |row| row.0)
                        .ok()
                        .map(|i| self.items[i].1);
                    (next != previous).then_some((id, next))
                })
                .chain(
                    added
                        .par_iter()
                        .filter(|(id, _)| removed.binary_search(id).is_err())
                        .map(|&(id, place)| (id, Some(place))),
                )
                .collect();
            item_updates.par_sort_unstable_by_key(|row| row.0);
        }
        Ok(Draft {
            inner,
            base_elapsed_millis: self.state.expiry_millis,
            additions,
            retire: Vec::new(),
            item_updates,
            batch_next: None,
            temperatures: None,
        })
    }
    fn validate_batch_creations(
        &self,
        transactions: &[Transaction],
        allocation: Option<(&BatchAllocation, &[u32])>,
    ) -> Result<(), String> {
        let Some(opening) = self.state.next_batch else {
            return if allocation.is_some() {
                Err("batch allocator is not enabled".into())
            } else {
                Ok(())
            };
        };
        if let Some((plan, owners)) = allocation {
            if plan.instance != self.instance
                || plan.revision != self.state.revision
                || plan.opening != opening
                || owners.len() != transactions.len()
                || owners.par_iter().any(|owner| *owner == 0)
            {
                return Err("stale or invalid batch allocation".into());
            }
            if transactions
                .par_iter()
                .zip(owners.par_iter())
                .any(|(transaction, &owner)| {
                    transaction
                        .creations
                        .iter()
                        .filter_map(|creation| creation.lot.batch)
                        .any(|id| {
                            id >= opening
                                && plan.range(owner).is_none_or(|range| {
                                    id < range.start || id - range.start >= range.count
                                })
                        })
                })
            {
                return Err("new batch is outside its owner's allocation".into());
            }
        } else if transactions.par_iter().any(|transaction| {
            transaction
                .creations
                .iter()
                .any(|creation| creation.lot.batch.is_some_and(|id| id >= opening))
        }) {
            return Err("new batch requires an allocation".into());
        }
        Ok(())
    }
    fn check_creations(&self, transactions: &[Transaction]) -> Result<bool, String> {
        let large = transactions.len() < 64
            && transactions
                .par_iter()
                .any(|row| row.creations.len() >= 2048);
        let mut ids: Vec<_> = if large {
            transactions
                .par_iter()
                .flat_map(|row| row.creations.par_iter())
                .filter_map(|creation| creation.lot.item.map(|id| (id, &creation.lot)))
                .collect()
        } else {
            transactions
                .par_iter()
                .flat_map_iter(|row| &row.creations)
                .filter_map(|creation| creation.lot.item.map(|id| (id, &creation.lot)))
                .collect()
        };
        if ids.par_iter().any(|(id, lot)| {
            *id == 0
                || lot.quantity != 1
                || lot.expires_at.is_some()
                || self.items.binary_search_by_key(id, |row| row.0).is_ok()
        }) {
            return Err("invalid physical item creation".into());
        }
        ids.par_sort_unstable_by_key(|(id, _)| *id);
        if ids.par_windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("duplicate physical item creation".into());
        }
        Ok(!ids.is_empty()
            || transactions
                .par_iter()
                .any(|row| row.movements.iter().any(|movement| movement.item.is_some()))
            || (!self.item_places.is_empty()
                && transactions.par_iter().any(|row| {
                    row.movements
                        .iter()
                        .any(|movement| self.touches_item(movement))
                        || row
                            .creations
                            .iter()
                            .any(|creation| self.item_places.binary_search(&creation.to).is_ok())
                })))
    }
    pub fn prepare(&self, seed: u64, moves: &[Movement]) -> Result<Draft, String> {
        self.prepare_movements(seed, moves, true)
    }

    pub fn prepare_now(&self, seed: u64, moves: &[Movement]) -> Result<Draft, String> {
        self.prepare_movements(seed, moves, false)
    }

    fn prepare_movements(
        &self,
        seed: u64,
        moves: &[Movement],
        advance: bool,
    ) -> Result<Draft, String> {
        if moves.is_empty() {
            return self.prepare_idle(advance);
        }
        let time = self.transaction_time(advance)?;
        let inner = game_lot_planning::prepare_at(
            &self.state,
            self.instance,
            seed,
            moves,
            &[],
            None,
            time,
        )?;
        let touches = !self.item_places.is_empty()
            && moves.par_iter().any(|movement| self.touches_item(movement));
        self.item_draft(inner, Vec::new(), touches)
    }

    fn prepare_idle(&self, advance: bool) -> Result<Draft, String> {
        let inner =
            self.expiry
                .prepare(&self.state, self.instance, self.transaction_time(advance)?)?;
        self.item_draft(inner, Vec::new(), false)
    }
    /// Stage all legs of each physical action together. Contention is resolved
    /// conservatively: a failed leg rejects the entire action for this boundary.
    pub fn prepare_transactions(
        &self,
        seed: u64,
        transactions: &[Transaction],
    ) -> Result<Draft, String> {
        self.prepare_batch(seed, transactions, true, Vec::new(), None)
    }
    pub fn prepare_transactions_now(
        &self,
        seed: u64,
        transactions: &[Transaction],
    ) -> Result<Draft, String> {
        self.prepare_batch(seed, transactions, false, Vec::new(), None)
    }
    /// Attach a speculative allocation to one physical draft. Only commit
    /// advances the persisted high-water mark; stale or dropped drafts do not.
    pub fn prepare_transactions_with_batches(
        &self,
        seed: u64,
        transactions: &[Transaction],
        advance: bool,
        allocation: BatchAllocation,
        owners: &[u32],
    ) -> Result<Draft, String> {
        let mut draft = self.prepare_batch(
            seed,
            transactions,
            advance,
            Vec::new(),
            Some((&allocation, owners)),
        )?;
        draft.batch_next = Some(allocation.next);
        Ok(draft)
    }
    /// Prepare new empty custody and actions without mutating the store.
    pub fn prepare_with_empty(
        &self,
        seed: u64,
        transactions: &[Transaction],
        containers: Vec<Container>,
        advance: bool,
    ) -> Result<Draft, String> {
        self.prepare_batch(seed, transactions, advance, containers, None)
    }
    /// Suppress lot detail for selected consuming transactions; acceptance is retained.
    pub fn prepare_with_empty_compact(
        &self,
        seed: u64,
        transactions: &[Transaction],
        containers: Vec<Container>,
        compact: &[u64],
        advance: bool,
    ) -> Result<Draft, String> {
        self.prepare_compact_inner(seed, transactions, containers, compact, advance, None)
    }
    /// Prepare a composed boundary with staged empty custody, compact receipts,
    /// and one revision-bound allocation shared by its owners.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_with_empty_compact_and_batches(
        &self,
        seed: u64,
        transactions: &[Transaction],
        containers: Vec<Container>,
        compact: &[u64],
        advance: bool,
        allocation: BatchAllocation,
        owners: &[u32],
    ) -> Result<Draft, String> {
        let mut draft = self.prepare_compact_inner(
            seed,
            transactions,
            containers,
            compact,
            advance,
            Some((&allocation, owners)),
        )?;
        draft.batch_next = Some(allocation.next);
        Ok(draft)
    }
    #[allow(clippy::too_many_arguments)]
    fn prepare_compact_inner(
        &self,
        seed: u64,
        transactions: &[Transaction],
        containers: Vec<Container>,
        compact: &[u64],
        advance: bool,
        allocation: Option<(&BatchAllocation, &[u32])>,
    ) -> Result<Draft, String> {
        if transactions.is_empty()
            && containers.is_empty()
            && compact.is_empty()
            && allocation.is_none()
        {
            return self.prepare_idle(advance);
        }
        self.validate_batch_creations(transactions, allocation)?;
        let check_items = self.check_creations(transactions)?;
        let thermal = self.state.ages_with_temperature()
            && transactions
                .par_iter()
                .any(|action| self.state.thermal_transaction(action));
        if !thermal
            && check_items
            && containers.is_empty()
            && compact.is_empty()
            && let Some(inner) = game_lot_batches::prepare_local_creations(
                &self.state,
                self.instance,
                transactions,
                advance,
            )?
        {
            return self.item_draft(inner, containers, true);
        }
        if !thermal
            && check_items
            && containers.is_empty()
            && compact.is_empty()
            && let Some(inner) = game_lot_batches::prepare_independent_items(
                &self.state,
                self.instance,
                transactions,
                advance,
            )?
        {
            return self.item_draft(inner, containers, true);
        }
        let prepare = if check_items {
            game_lot_batches::prepare_unpartitioned_validated
        } else {
            game_lot_batches::prepare_fungible_validated
        };
        let (inner, additions) = prepare(
            &self.state,
            self.instance,
            seed,
            transactions,
            advance,
            containers,
            compact,
        )?;
        self.item_draft(inner, additions, check_items)
    }
    fn prepare_batch(
        &self,
        seed: u64,
        transactions: &[Transaction],
        advance: bool,
        additions: Vec<Container>,
        allocation: Option<(&BatchAllocation, &[u32])>,
    ) -> Result<Draft, String> {
        if transactions.is_empty() && additions.is_empty() && allocation.is_none() {
            return self.prepare_idle(advance);
        }
        self.validate_batch_creations(transactions, allocation)?;
        let check_items = self.check_creations(transactions)?;
        let thermal = self.state.ages_with_temperature()
            && transactions
                .par_iter()
                .any(|action| self.state.thermal_transaction(action));
        if !thermal
            && !check_items
            && !advance
            && additions.is_empty()
            && self
                .next_expiry()
                .is_none_or(|at| at > self.state.expiry_millis.unwrap_or(self.state.tick))
            && let Some(inner) =
                game_lot_batches::prepare_disjoint_swaps(&self.state, self.instance, transactions)?
        {
            return self.item_draft(inner, additions, false);
        }
        if !thermal
            && !check_items
            && !advance
            && additions.is_empty()
            && let Some(inner) = game_lot_batches::prepare_disjoint_transformations(
                &self.state,
                self.instance,
                transactions,
            )?
        {
            return self.item_draft(inner, additions, false);
        }
        if !thermal
            && check_items
            && additions.is_empty()
            && let Some(inner) = game_lot_batches::prepare_local_creations(
                &self.state,
                self.instance,
                transactions,
                advance,
            )?
        {
            return self.item_draft(inner, additions, true);
        }
        if !thermal
            && check_items
            && additions.is_empty()
            && let Some(inner) = game_lot_batches::prepare_independent_items(
                &self.state,
                self.instance,
                transactions,
                advance,
            )?
        {
            return self.item_draft(inner, additions, true);
        }
        let prepare = if check_items {
            game_lot_batches::prepare_unpartitioned_validated
        } else {
            game_lot_batches::prepare_fungible_validated
        };
        let (inner, additions) = prepare(
            &self.state,
            self.instance,
            seed,
            transactions,
            advance,
            additions,
            &[],
        )?;
        self.item_draft(inner, additions, check_items)
    }
    /// Attempt a disjoint flat transfer batch. A caller must use the general
    /// arbiter when this returns `None`, including for contested endpoints.
    pub fn prepare_flat_transfers(
        &self,
        transfers: &[SimpleTransfer],
        advance: bool,
    ) -> Result<Option<Draft>, String> {
        if (self.state.ages_with_temperature()
            && transfers
                .par_iter()
                .any(|row| self.state.thermal_move(&row.movement)))
            || transfers.par_iter().any(|row| row.movement.item.is_some())
            || (!self.item_places.is_empty()
                && transfers
                    .par_iter()
                    .any(|row| self.touches_item(&row.movement)))
        {
            return Ok(None);
        }
        Ok(game_lot_batches::prepare_flat_transfers_fungible(
            &self.state,
            self.instance,
            transfers,
            advance,
        )?
        .map(|inner| Draft {
            inner,
            base_elapsed_millis: self.state.expiry_millis,
            additions: Vec::new(),
            retire: Vec::new(),
            item_updates: Vec::new(),
            batch_next: None,
            temperatures: None,
        }))
    }
    /// Attempt a flat batch with exclusive and contested transfer partitions.
    /// Returns `None` when the complete batch needs the general arbiter.
    pub fn prepare_partitioned_flat(
        &self,
        seed: u64,
        transfers: &[SimpleTransfer],
        advance: bool,
    ) -> Result<Option<Draft>, String> {
        if (self.state.ages_with_temperature()
            && transfers
                .par_iter()
                .any(|row| self.state.thermal_move(&row.movement)))
            || transfers.par_iter().any(|row| row.movement.item.is_some())
            || (!self.item_places.is_empty()
                && transfers
                    .par_iter()
                    .any(|row| self.touches_item(&row.movement)))
        {
            return Ok(None);
        }
        Ok(game_lot_batches::prepare_partitioned_flat_fungible(
            &self.state,
            self.instance,
            seed,
            transfers,
            advance,
        )?
        .map(|inner| Draft {
            inner,
            base_elapsed_millis: self.state.expiry_millis,
            additions: Vec::new(),
            retire: Vec::new(),
            item_updates: Vec::new(),
            batch_next: None,
            temperatures: None,
        }))
    }
    /// Attempt a shared-source batch into newly staged empty custody.
    pub fn prepare_fan_out_flat_with_empty(
        &self,
        seed: u64,
        transfers: &[SimpleTransfer],
        additions: Vec<Container>,
        advance: bool,
    ) -> Result<Option<Draft>, String> {
        if (self.state.ages_with_temperature()
            && transfers
                .par_iter()
                .any(|row| self.state.thermal_move(&row.movement)))
            || transfers.par_iter().any(|row| row.movement.item.is_some())
            || (!self.item_places.is_empty()
                && transfers
                    .par_iter()
                    .any(|row| self.touches_item(&row.movement)))
        {
            return Ok(None);
        }
        Ok(game_lot_batches::prepare_fan_out_flat_with_empty_fungible(
            &self.state,
            self.instance,
            seed,
            transfers,
            additions,
            advance,
        )?
        .map(|(inner, additions)| Draft {
            inner,
            base_elapsed_millis: self.state.expiry_millis,
            additions,
            retire: Vec::new(),
            item_updates: Vec::new(),
            batch_next: None,
            temperatures: None,
        }))
    }
    /// Check this owner before publishing any part of a composed generation.
    pub fn validate_commit(&self, draft: &Draft) -> Result<(), String> {
        let inner = &draft.inner;
        if self.instance != inner.base_instance
            || self.state.tick != inner.base_tick
            || self.state.revision != inner.base_revision
            || self.state.expiry_millis != draft.base_elapsed_millis
            || (inner.next_tick != self.state.tick
                && self.state.tick.checked_add(1) != Some(inner.next_tick))
        {
            return Err("stale lot draft".into());
        }
        self.state
            .revision
            .checked_add(1)
            .ok_or("lot revision overflow")?;
        Ok(())
    }
    pub fn add_empty_in(
        &self,
        draft: &mut Draft,
        containers: Vec<Container>,
    ) -> Result<(), String> {
        self.validate_commit(draft)?;
        if containers.is_empty() {
            return Ok(());
        }
        game_lot_allocation::additions::add(
            &self.state,
            &mut draft.additions,
            draft.inner.changes.flat_mut(),
            containers,
        )
    }
    /// Retire containers only if their post-transaction state will be empty.
    pub fn retire_in(&self, draft: &mut Draft, mut places: Vec<Place>) -> Result<(), String> {
        self.validate_commit(draft)?;
        if places.is_empty() && draft.retire.is_empty() {
            return Ok(());
        }
        places.extend_from_slice(&draft.retire);
        places.par_sort_unstable();
        if places.par_windows(2).any(|pair| pair[0] == pair[1]) {
            return Err("duplicate retired custody".into());
        }
        let base = &self.state.containers;
        let additions = &draft.additions;
        let changes = draft.inner.changes.flat_mut();
        if places.par_iter().any(|&place| {
            let base_before = base.partition_point(|row| row.place < place);
            let added_before = additions.partition_point(|row| row.place < place);
            let holder = base.get(base_before).filter(|row| row.place == place)
                .or_else(|| additions.get(added_before).filter(|row| row.place == place));
            let index = base_before + added_before;
            holder.is_none_or(|holder| {
                changes.binary_search_by_key(&index, |row| row.0)
                    .map_or(holder.used != 0, |i| changes[i].1.used != 0)
            })
        }) {
            return Err("missing or nonempty retired custody".into());
        }
        draft.retire = places;
        Ok(())
    }
    pub fn commit(&mut self, draft: Draft) -> Result<(Vec<Outcome>, Vec<Spoilage>), String> {
        self.validate_commit(&draft)?;
        let Draft {
            inner: draft,
            base_elapsed_millis: _,
            mut additions,
            retire,
            item_updates,
            batch_next,
            temperatures,
        } = draft;
        let revision = self
            .state
            .revision
            .checked_add(1)
            .ok_or("lot revision overflow")?;
        if !additions.is_empty() {
            let interleaved = self.state.containers.last().is_some_and(|row| row.place > additions[0].place);
            self.state.containers.append(&mut additions);
            if interleaved {
                self.state.containers.par_sort_unstable_by_key(|row| row.place);
            }
        }
        match draft.changes {
            game_lot_planning::Changes::Empty => {}
            game_lot_planning::Changes::Flat(mut changes) => {
                self.expiry.update(&self.state.containers, &changes);
                publish(&mut self.state.containers, &mut changes, 0);
                changes.into_par_iter().for_each(drop);
            }
            game_lot_planning::Changes::Runs(mut runs) => {
                self.expiry.update_runs(&self.state.containers, &runs);
                publish_runs(&mut self.state.containers, &mut runs, 0);
                runs.into_par_iter().flat_map_iter(|run| run).for_each(drop);
            }
        }
        if let [place] = retire.as_slice() {
            let index = self.state.containers.binary_search_by_key(place, |row| row.place)
                .expect("retirement was validated");
            self.state.containers.remove(index);
        } else if !retire.is_empty() {
            self.state.containers = std::mem::take(&mut self.state.containers)
                .into_par_iter()
                .filter(|row| retire.binary_search(&row.place).is_err())
                .collect();
        }
        self.state.tick = draft.next_tick;
        self.state.revision = revision;
        if let Some(next) = batch_next {
            self.state.next_batch = Some(next);
        }
        if let Some(places) = temperatures {
            self.state.storage_climate.as_mut().expect("staged storage climate").places = places;
        }
        if !item_updates.is_empty() {
            self.items = merge_item_updates(&self.items, &item_updates);
            self.item_places = item_places(&self.items);
        }
        Ok((draft.outcomes.into_owned(), draft.spoiled))
    }
}

fn item_places(items: &[(u64, Place)]) -> Vec<Place> {
    let mut places: Vec<_> = items.par_iter().map(|row| row.1).collect();
    places.par_sort_unstable();
    places
        .par_chunk_by(|a, b| a == b)
        .map(|group| group[0])
        .collect()
}

fn merge_item_updates(
    items: &[(u64, Place)],
    updates: &[(u64, Option<Place>)],
) -> Vec<(u64, Place)> {
    if items.is_empty() {
        return updates
            .par_iter()
            .filter_map(|&(id, place)| place.map(|place| (id, place)))
            .collect();
    }
    const CHUNK: usize = 2048;
    items
        .par_chunks(CHUNK)
        .enumerate()
        .flat_map_iter(|(index, chunk)| {
            let start = if index == 0 {
                0
            } else {
                updates.partition_point(|row| row.0 < chunk[0].0)
            };
            let next = (index + 1) * CHUNK;
            let end = if next >= items.len() {
                updates.len()
            } else {
                updates.partition_point(|row| row.0 < items[next].0)
            };
            let mut output = Vec::with_capacity(chunk.len() + end - start);
            let mut cursor = start;
            for &(id, place) in chunk {
                while cursor < end && updates[cursor].0 < id {
                    if let Some(place) = updates[cursor].1 {
                        output.push((updates[cursor].0, place));
                    }
                    cursor += 1;
                }
                if cursor < end && updates[cursor].0 == id {
                    if let Some(place) = updates[cursor].1 {
                        output.push((id, place));
                    }
                    cursor += 1;
                } else {
                    output.push((id, place));
                }
            }
            while cursor < end {
                if let Some(place) = updates[cursor].1 {
                    output.push((updates[cursor].0, place));
                }
                cursor += 1;
            }
            output
        })
        .collect()
}

fn publish_runs(containers: &mut [Container], runs: &mut [Vec<(usize, Container)>], base: usize) {
    if runs.is_empty() {
        return;
    }
    if runs.len() == 1 {
        publish(containers, &mut runs[0], base);
        return;
    }
    let middle = runs.len() / 2;
    let split = runs[middle][0].0;
    let (left, right) = containers.split_at_mut(split - base);
    let (first, second) = runs.split_at_mut(middle);
    rayon::join(
        || publish_runs(left, first, base),
        || publish_runs(right, second, split),
    );
}

fn publish(containers: &mut [Container], changes: &mut [(usize, Container)], base: usize) {
    if changes.len() <= 128 {
        for (index, updated) in changes {
            std::mem::swap(&mut containers[*index - base], updated);
        }
        return;
    }
    let middle = changes.len() / 2;
    let split = changes[middle].0;
    let (left, right) = containers.split_at_mut(split - base);
    let (left_changes, right_changes) = changes.split_at_mut(middle);
    rayon::join(
        || publish(left, left_changes, base),
        || publish(right, right_changes, split),
    );
}

#[cfg(test)]
#[path = "../tests/support/behavior.rs"]
mod tests;
