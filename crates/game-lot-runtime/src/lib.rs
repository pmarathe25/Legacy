//! Dated physical production; callers own character decisions and observation.
mod advance;
mod early_work;
mod identified_output;
mod interval_settlement;
mod maturation;
mod receipts;
pub use advance::{Adoption, AdvanceDraft, Events, Suspension, WorkTransitions};
pub use early_work::{EarlyWorkDraft, EarlyWorkEvents, IntervalConsumptionDraft, StorageExposureDraft};
use game_lot_content::Catalog;
pub use game_lot_content::{Gathered, Growth, WritingPage};
pub use game_lot_work::{Phase, Snapshot, Work, WorkInterval};
use game_lots::{Outcome, Place, Spoilage, Store, Transaction, TransactionOutcome};
use game_production_model::{Good, JobPhase, Recipe, Start};
pub use identified_output::{IdentifiedProduction, ProducedItem};
pub use interval_settlement::IntervalSettlementDraft;
pub use maturation::{MaturationEvent, MaturationOutcome};
use rayon::prelude::*;
pub use receipts::{
    ExternalReceipt, ExternalReceiptBatch, ExternalReceiptHeader, ExternalReceiptRef,
};
use std::collections::HashSet;
use std::sync::Arc;

pub struct PhysicalOutcomes {
    pub transactions: Vec<TransactionOutcome>,
    pub movements: Vec<Outcome>,
    pub spoiled: Vec<Spoilage>,
}

/// Owner-staged custody changes at the endpoint of elapsed work.
#[derive(Default)]
pub struct ElapsedCustody<'a> {
    pub new_people: &'a [(u64, u64)],
    pub batches: Option<game_lots::BatchAllocation>,
}

#[derive(Default)]
pub struct ElapsedExpiryEvents {
    pub spoilage: Vec<Spoilage>,
    pub maturation: Vec<MaturationEvent>,
}

pub struct Runtime {
    store: Store,
    region_ids: Option<Arc<[u64]>>,
    catalog_manifest: Option<Arc<game_production_model::catalog::CatalogManifest>>,
    complete_stock: bool,
    catalog: Catalog,
    goods: Vec<Good>,
    recipes: Vec<Recipe>,
    tick_millis: u64,
    work_rate_period_millis: Option<u64>,
    work: Vec<Work>,
    work_interval: Option<WorkInterval>,
    epoch: u64,
    elapsed_expiry: ElapsedExpiryEvents,
}

enum CustodyProgress {
    None,
    Boundary(game_lots::Draft),
    Elapsed(game_lots::ExpiryDraft, Vec<MaturationEvent>),
}
impl Runtime {
    fn ensure_no_work_interval(&self) -> Result<(), String> {
        if self.work_interval.is_some() {
            Err("physical work interval is active".into())
        } else {
            Ok(())
        }
    }

    pub fn compile(mut state: Snapshot) -> Result<Self, String> {
        if let Some(catalog) = &state.catalog_manifest {
            catalog.validate().map_err(str::to_owned)?;
        }
        if let Some(regions) = &mut state.region_ids {
            let regions = Arc::make_mut(regions);
            regions.sort_unstable();
            if regions.first().is_none_or(|&region| region == 0)
                || regions.windows(2).any(|pair| pair[0] == pair[1])
                || state.custody.containers.par_iter().any(|row| {
                    matches!(row.place, Place::Stock { region, .. } if regions.binary_search(&region).is_err())
                })
            {
                return Err("invalid physical region registry".into());
            }
        }
        let complete_stock = state.region_ids.as_ref().is_none_or(|regions| {
            regions.len().checked_mul(state.goods.len()) == Some(
                state.custody.containers.par_iter().filter(|row| matches!(row.place, Place::Stock { .. })).count()
            )
        });
        state.recipes.par_sort_unstable_by_key(|recipe| recipe.id);
        let catalog = if state.custody.expiry_millis.is_some() {
            Catalog::from_elapsed_millis(&state.goods)?
        } else {
            Catalog::from_tick_millis(&state.goods, state.tick_millis)?
        };
        state.work.par_sort_unstable_by_key(|row| row.job.id);
        if state
            .custody
            .footprints
            .entries()
            .iter()
            .any(|row| !catalog.contains(row.good))
            || state.goods.iter().any(|good| {
                good.maturation.is_some_and(|profile| {
                    state.custody.footprints.units(profile.product)
                        > state.custody.footprints.units(good.id)
                })
            })
        {
            return Err(
                "unknown good footprint or maturation expands beyond its reserved space".into(),
            );
        }
        game_lot_work::validate(&state, &catalog)?;
        let store = Store::compile(state.custody)?;
        let mut workers: Vec<_> = state
            .work
            .par_iter()
            .filter(|row| row.phase == Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        workers.par_sort_unstable();
        let recipes: HashSet<_> = state.recipes.iter().map(|row| row.id).collect();
        if recipes.len() != state.recipes.len()
            || state
                .work
                .par_windows(2)
                .any(|pair| pair[0].job.id == pair[1].job.id)
            || workers.par_windows(2).any(|pair| pair[0] == pair[1])
            || state.work.par_iter().any(|row| {
                let job = &row.job;
                job.id == 0
                    || job.worker == 0
                    || job.region == 0
                    || !recipes.contains(&job.recipe)
                    || match row.phase {
                        Phase::Working | Phase::Returning | Phase::Suspended { .. } => {
                            job.phase != JobPhase::Working
                                || store.container(Place::JobInput(job.id)).is_none()
                                || store.container(Place::JobOutput(job.id)).is_none()
                        }
                        Phase::Waiting => {
                            job.phase != JobPhase::Waiting
                                || store.container(Place::JobOutput(job.id)).is_none()
                        }
                    }
            })
        {
            return Err("invalid physical production state".into());
        }
        Ok(Self {
            region_ids: state.region_ids,
            catalog_manifest: state.catalog_manifest,
            complete_stock,
            store,
            catalog,
            goods: state.goods,
            recipes: state.recipes,
            tick_millis: state.tick_millis,
            work_rate_period_millis: state.work_rate_period_millis,
            work: state.work,
            work_interval: state.work_interval,
            epoch: 0,
            elapsed_expiry: ElapsedExpiryEvents::default(),
        })
    }
    pub fn ambient_storage_celsius(&self) -> Option<i16> {
        self.store.ambient_celsius()
    }

    pub fn storage_celsius(&self, place: Place) -> i16 {
        self.store.storage_celsius(place)
    }

    pub fn storage_override_celsius(&self, place: Place) -> Option<i16> {
        self.store.storage_override_celsius(place)
    }

    /// Reproject exposed lots from their exact age at the committed custody instant.
    pub fn change_ambient_temperature(&mut self, celsius: i16) -> Result<bool, String> {
        if self.store.ambient_celsius() == Some(celsius) {
            return Ok(false);
        }
        let epoch = self.epoch.checked_add(1).ok_or("physical epoch overflow")?;
        self.store.change_ambient_temperature(celsius)?;
        if let Some(interval) = &mut self.work_interval {
            interval.custody_revision = self.store.revision();
        }
        self.epoch = epoch;
        Ok(true)
    }

    pub fn elapsed_expiry_time(&self) -> Option<u64> {
        self.store.elapsed_millis()
    }
    pub fn next_expiry_after(&self) -> Option<u64> {
        self.store
            .next_expiry()?
            .checked_sub(self.elapsed_expiry_time()?)
    }
    /// Take deadline receipts published with the most recent elapsed work segment.
    pub fn take_elapsed_expiry(&mut self) -> ElapsedExpiryEvents {
        std::mem::take(&mut self.elapsed_expiry)
    }
    pub fn lot_instant(&self, boundary: u64) -> u64 {
        self.elapsed_expiry_time().unwrap_or(boundary)
    }
    pub fn tick(&self) -> u64 {
        self.store.tick()
    }
    pub fn next_batch(&self) -> Option<u64> {
        self.store.next_batch()
    }
    /// Enable durable batch allocation at an idle physical boundary.
    pub fn enable_batch_allocator(&mut self, minimum: u64) -> Result<u64, String> {
        self.ensure_no_work_interval()?;
        let epoch = self.epoch.checked_add(1).ok_or("physical epoch overflow")?;
        let next = self.store.enable_batch_allocator(minimum)?;
        self.epoch = epoch;
        Ok(next)
    }
    /// Plan disjoint owner ranges without changing physical state.
    pub fn plan_batches(
        &self,
        counts: &[game_lots::BatchCount],
    ) -> Result<game_lots::BatchAllocation, String> {
        self.store.plan_batches(counts)
    }
    /// Current custody of a unique physical item.
    pub fn item_place(&self, id: u64) -> Option<Place> {
        self.store.item_place(id)
    }
    pub fn highest_item(&self) -> Option<u64> {
        self.store.highest_item()
    }
    pub fn next_unused_item(&self, start: u64) -> Option<u64> {
        self.store.next_unused_item(start)
    }
    pub fn next_unused_items(&self, start: u64, count: usize) -> Option<Vec<u64>> {
        self.store.next_unused_items(start, count)
    }
    pub fn tick_millis(&self) -> u64 {
        self.tick_millis
    }
    /// Stable denominator of work rates and saved fractional work.
    pub fn work_rate_period_millis(&self) -> u64 {
        self.work_rate_period_millis.unwrap_or(self.tick_millis)
    }
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    pub fn goods(&self) -> &[Good] {
        &self.goods
    }
    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            custody: self.store.export(),
            region_ids: self.region_ids.clone(),
            catalog_manifest: self.catalog_manifest.clone(),
            goods: self.goods.clone(),
            recipes: self.recipes.clone(),
            tick_millis: self.tick_millis,
            work_rate_period_millis: self.work_rate_period_millis,
            work: self.work.clone(),
            work_interval: self.work_interval.clone(),
        }
    }
    /// Register real people as independent physical holders.
    pub fn add_people(&mut self, people: &[(u64, u64)]) -> Result<(), String> {
        self.ensure_no_work_interval()?;
        let containers = people
            .par_iter()
            .map(|&(person, capacity)| {
                game_lots::Container::new(Place::Person(person), capacity, Vec::new())
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.store.add_empty(containers)
    }
    pub fn view(&self, boundary: u64) -> Result<game_lots::View, String> {
        let mut view = self.store.view(boundary)?;
        view.region_ids = self.region_ids.clone();
        Ok(view)
    }
    pub fn stock_view(&self, boundary: u64) -> Result<game_lots::View, String> {
        let mut view = self.store.stock_view(boundary)?;
        view.region_ids = self.region_ids.clone();
        Ok(view)
    }
    /// Read balances for specific people and the aggregate capacity limit.
    pub fn personal_view(
        &self,
        boundary: u64,
        people: &[u64],
    ) -> Result<(game_lots::View, Option<u64>), String> {
        let (mut view, capacity) = self.store.personal_view(boundary, people)?;
        view.region_ids = self.region_ids.clone();
        Ok((view, capacity))
    }
    pub fn footprints(&self) -> &game_lots::Footprints {
        self.store.footprints()
    }

    pub fn last_inventory_id(&self) -> u64 {
        let rows = self.store.containers();
        let end = rows.partition_point(|row| matches!(row.place, Place::Inventory(_)));
        match rows[..end].last().map(|row| row.place) {
            Some(Place::Inventory(id)) => id,
            _ => 0,
        }
    }

    pub fn custody(&self, place: Place) -> Option<&game_lots::Container> {
        self.store.container(place)
    }

    fn starts_with_storage(&self, starts: &[Start]) -> Option<Vec<Start>> {
        if self.complete_stock {
            return None;
        }
        let available = |start: &Start| {
            self.recipes.binary_search_by_key(&start.recipe, |recipe| recipe.id).ok()
                .is_none_or(|index| self.recipes[index].inputs.iter().all(|input| {
                    self.store.container(Place::Stock { region: start.region, good: input.good }).is_some()
                }))
        };
        (!starts.par_iter().all(available))
            .then(|| starts.par_iter().copied().filter(available).collect())
    }

    fn include_unavailable_starts(results: &mut Vec<(u64, bool)>, requests: &[Start]) {
        let missing: Vec<_> = requests.par_iter().filter_map(|request| {
            results.binary_search_by_key(&request.id, |receipt| receipt.0).is_err()
                .then_some((request.id, false))
        }).collect();
        if !missing.is_empty() {
            results.extend(missing);
            results.par_sort_unstable_by_key(|row| row.0);
        }
    }
    /// Possessions remain in custody until physically removed.
    pub fn retire_person(&mut self, person: u64) -> Result<(), String> {
        self.ensure_no_work_interval()?;
        self.store.remove_empty(vec![Place::Person(person)])
    }
    pub fn work(&self) -> &[Work] {
        &self.work
    }
    pub fn work_revision(&self) -> u64 {
        self.epoch
    }

    pub fn work_interval(&self) -> Option<&WorkInterval> {
        self.work_interval.as_ref()
    }

    /// Freeze one boundary's work rates. Custody and other work mutations are
    /// blocked until this interval is closed or cancelled.
    pub fn begin_work_interval(&mut self, rates: &[(u64, u64)]) -> Result<(), String> {
        self.ensure_no_work_interval()?;
        let rates = self.checked_work_rates(rates)?;
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        self.work_interval = Some(WorkInterval {
            tick: self.tick(),
            custody_revision: self.store.revision(),
            elapsed_millis: 0,
            rates,
        });
        self.epoch = epoch;
        Ok(())
    }

    /// Replace active rates at the current offset without granting past progress.
    pub fn replace_interval_rates(&mut self, rates: &[(u64, u64)]) -> Result<(), String> {
        let interval = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?;
        if interval.tick != self.tick()
            || interval.custody_revision != self.store.revision()
            || interval.elapsed_millis >= self.tick_millis
        {
            return Err("stale physical work interval".into());
        }
        let next = self.checked_work_rates(rates)?;
        if interval.rates == next {
            return Ok(());
        }
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        self.work_interval.as_mut().expect("checked interval").rates = next;
        self.epoch = epoch;
        Ok(())
    }

    /// Consume at most the remaining interval and retain progress for saving.
    pub fn progress_work_interval(&mut self, requested_millis: u64) -> Result<u64, String> {
        if self.elapsed_expiry_time().is_some() {
            return self
                .progress_work_interval_adjusting(requested_millis, &[], &[])
                .map(|(consumed, _)| consumed);
        }
        let interval = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?;
        if interval.tick != self.tick()
            || interval.custody_revision != self.store.revision()
            || interval.elapsed_millis > self.tick_millis
        {
            return Err("stale physical work interval".into());
        }
        let consumed = requested_millis.min(self.tick_millis - interval.elapsed_millis);
        if consumed == 0 {
            return Ok(0);
        }
        let mut interval = self.work_interval.take().expect("checked interval");
        let result = self.apply_work_progress(&interval.rates, consumed);
        if result.is_ok() {
            interval.elapsed_millis += consumed;
        }
        self.work_interval = Some(interval);
        result.map(|()| consumed)
    }

    /// Advance work and pause selected unfinished jobs at the resulting instant.
    /// Jobs that finish at that instant retain their rate until completion is
    /// published. All validation happens before any physical state changes.
    pub fn progress_work_interval_pausing(
        &mut self,
        requested_millis: u64,
        pause_jobs: &[u64],
    ) -> Result<(u64, Vec<(u64, u64)>), String> {
        self.progress_work_interval_adjusting(requested_millis, pause_jobs, &[])
    }

    /// Also remove specified helper-rate contributions at the same instant.
    /// Rates and job IDs must be sorted and unique; completed jobs retain their
    /// original rates until their completion is published.
    pub fn progress_work_interval_adjusting(
        &mut self,
        requested_millis: u64,
        pause_jobs: &[u64],
        reductions: &[(u64, u64)],
    ) -> Result<(u64, Vec<(u64, u64)>), String> {
        self.progress_work_interval_with_batches(requested_millis, pause_jobs, reductions, None)
    }

    /// Publish reserved batch identities for another staged physical owner
    /// at the same time as elapsed work and rate changes.
    pub fn progress_work_interval_with_batches(
        &mut self,
        requested_millis: u64,
        pause_jobs: &[u64],
        reductions: &[(u64, u64)],
        allocation: Option<game_lots::BatchAllocation>,
    ) -> Result<(u64, Vec<(u64, u64)>), String> {
        self.progress_work_interval_with_custody(
            requested_millis,
            pause_jobs,
            reductions,
            ElapsedCustody {
                batches: allocation,
                ..ElapsedCustody::default()
            },
        )
    }

    /// Commit new personal holders and reserved batch IDs with elapsed work.
    /// All custody validation precedes publication of elapsed time and rates.
    pub fn progress_work_interval_with_custody(
        &mut self,
        requested_millis: u64,
        pause_jobs: &[u64],
        reductions: &[(u64, u64)],
        effects: ElapsedCustody<'_>,
    ) -> Result<(u64, Vec<(u64, u64)>), String> {
        let interval = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?;
        if interval.tick != self.tick()
            || interval.custody_revision != self.store.revision()
            || interval.elapsed_millis > self.tick_millis
            || pause_jobs.par_windows(2).any(|pair| pair[0] >= pair[1])
            || pause_jobs.par_iter().any(|job| {
                interval
                    .rates
                    .binary_search_by_key(job, |rate| rate.0)
                    .is_err()
            })
            || reductions.par_windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || reductions.par_iter().any(|&(job, amount)| {
                amount == 0
                    || interval
                        .rates
                        .binary_search_by_key(&job, |rate| rate.0)
                        .ok()
                        .is_none_or(|index| amount >= interval.rates[index].1)
            })
        {
            return Err("invalid physical work interruption".into());
        }
        let consumed = requested_millis.min(self.tick_millis - interval.elapsed_millis);
        let changes_custody = effects.batches.is_some() || !effects.new_people.is_empty();
        if consumed == 0 {
            if changes_custody {
                return Err("elapsed custody changes require positive elapsed time".into());
            }
            return Ok((0, Vec::new()));
        }
        let people = effects
            .new_people
            .par_iter()
            .map(|&(id, capacity)| {
                game_lots::Container::new(Place::Person(id), capacity, Vec::new())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let custody = if let Some(now) = self.elapsed_expiry_time() {
            let at = now
                .checked_add(consumed)
                .ok_or("elapsed custody clock overflow")?;
            let mut draft = self.store.prepare_expiry_at(at)?;
            let maturation = self.prepare_maturation(&mut draft, at)?;
            self.store
                .stage_expiry_custody(&mut draft, people, effects.batches)?;
            self.store.validate_expiry_at(&draft)?;
            CustodyProgress::Elapsed(draft, maturation)
        } else if changes_custody {
            let mut draft = self.store.prepare_transactions_now(0, &[])?;
            self.store.add_empty_in(&mut draft, people)?;
            if let Some(allocation) = effects.batches {
                self.store.attach_batch_allocation(&mut draft, allocation)?;
            }
            self.store.validate_commit(&draft)?;
            CustodyProgress::Boundary(draft)
        } else {
            CustodyProgress::None
        };
        let period = self.work_rate_period_millis();
        let paused: Vec<_> = interval
            .rates
            .par_iter()
            .filter_map(|&(job, rate)| {
                if pause_jobs.binary_search(&job).is_err() {
                    return None;
                }
                let index = self
                    .work
                    .binary_search_by_key(&job, |row| row.job.id)
                    .ok()?;
                let deadline = self.work[index]
                    .completion_after(rate, period)
                    .expect("validated interval work");
                deadline
                    .is_none_or(|after| after > u128::from(consumed))
                    .then_some((job, rate))
            })
            .collect();
        let mut interval = self.work_interval.take().expect("checked interval");
        let result = self.apply_work_progress(&interval.rates, consumed);
        if result.is_ok() {
            self.elapsed_expiry = match custody {
                CustodyProgress::None => ElapsedExpiryEvents::default(),
                CustodyProgress::Boundary(draft) => ElapsedExpiryEvents {
                    spoilage: self
                        .store
                        .commit(draft)
                        .expect("validated custody unchanged by work progress")
                        .1,
                    maturation: Vec::new(),
                },
                CustodyProgress::Elapsed(draft, maturation) => ElapsedExpiryEvents {
                    spoilage: self
                        .store
                        .commit_expiry_at(draft)
                        .expect("validated expiry unchanged by work progress"),
                    maturation,
                },
            };
            interval.custody_revision = self.store.revision();
            interval.elapsed_millis += consumed;
            interval.rates.retain(|rate| {
                paused
                    .binary_search_by_key(&rate.0, |entry| entry.0)
                    .is_err()
            });
            interval.rates.par_iter_mut().for_each(|row| {
                if let Ok(reduction) = reductions.binary_search_by_key(&row.0, |entry| entry.0) {
                    let work = self
                        .work
                        .binary_search_by_key(&row.0, |work| work.job.id)
                        .expect("validated interval work");
                    if self.work[work].job.remaining > 0 {
                        row.1 -= reductions[reduction].1;
                    }
                }
            });
        }
        self.work_interval = Some(interval);
        result.map(|()| (consumed, paused))
    }

    /// Release the interval lock after the full quantum has elapsed. The
    /// caller must then settle completion with no additional work rates.
    pub fn close_work_interval(&mut self) -> Result<(), String> {
        let interval = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?;
        if interval.tick != self.tick()
            || interval.custody_revision != self.store.revision()
            || interval.elapsed_millis != self.tick_millis
        {
            return Err("physical work interval is not complete".into());
        }
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        self.work_interval = None;
        self.epoch = epoch;
        Ok(())
    }

    /// Settle a completed physical-only interval without applying work twice.
    /// If settlement fails, the completed interval remains available to retry.
    pub fn settle_work_interval(&mut self, seed: u64) -> Result<Events, String> {
        let interval = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?;
        if interval.tick != self.tick()
            || interval.custody_revision != self.store.revision()
            || interval.elapsed_millis != self.tick_millis
        {
            return Err("physical work interval is not complete".into());
        }
        let interval = self.work_interval.take().expect("checked interval");
        match self.advance(&[], seed) {
            Ok(events) => Ok(events),
            Err(error) => {
                self.work_interval = Some(interval);
                Err(error)
            }
        }
    }

    /// Release the lock after interruption, retaining completed work. The
    /// caller must account for the returned elapsed time before rescheduling.
    pub fn cancel_work_interval(&mut self) -> Result<u64, String> {
        let elapsed = self
            .work_interval
            .as_ref()
            .ok_or("no physical work interval")?
            .elapsed_millis;
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        self.work_interval = None;
        self.epoch = epoch;
        Ok(elapsed)
    }
    /// Advance reserved work counters without publishing completion or advancing
    /// the boundary. The caller owns interval admission, frozen rates and time.
    /// Invalid batches leave both counters and the draft generation unchanged.
    pub fn progress_work(
        &mut self,
        rates: &[(u64, u64)],
        elapsed_millis: u64,
    ) -> Result<(), String> {
        self.ensure_no_work_interval()?;
        let rates = self.checked_work_rates(rates)?;
        self.apply_work_progress(&rates, elapsed_millis)
    }

    fn checked_work_rates(&self, rates: &[(u64, u64)]) -> Result<Vec<(u64, u64)>, String> {
        let mut rates = rates.to_vec();
        if rates.par_windows(2).any(|pair| pair[0].0 > pair[1].0) {
            rates.par_sort_unstable_by_key(|row| row.0);
        }
        if rates.par_windows(2).any(|pair| pair[0].0 == pair[1].0)
            || rates.par_iter().any(|&(job, rate)| {
                rate == 0
                    || self
                        .work
                        .binary_search_by_key(&job, |row| row.job.id)
                        .map_or(true, |index| self.work[index].phase != Phase::Working)
            })
        {
            return Err("invalid work rate".into());
        }
        Ok(rates)
    }

    // Rates are checked on direct entry or when an interval is opened or loaded.
    fn apply_work_progress(
        &mut self,
        rates: &[(u64, u64)],
        elapsed_millis: u64,
    ) -> Result<(), String> {
        if rates.is_empty() || elapsed_millis == 0 {
            return Ok(());
        }
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        let quantum = self.work_rate_period_millis();
        self.work.par_iter_mut().for_each(|row| {
            if let Ok(index) = rates.binary_search_by_key(&row.job.id, |rate| rate.0) {
                row.advance_elapsed(rates[index].1, elapsed_millis, quantum)
                    .expect("validated work progress");
            }
        });
        self.epoch = epoch;
        Ok(())
    }
    /// Reserve physical materials at the current time, after the caller's actor checks.
    pub fn start(&mut self, requests: &[Start], seed: u64) -> Result<Vec<(u64, bool)>, String> {
        self.ensure_no_work_interval()?;
        game_lot_work::validate_starts(&self.work, requests)?;
        let admitted = self.starts_with_storage(requests);
        let starts = admitted.as_deref().unwrap_or(requests);
        if starts.is_empty() {
            let mut results = Vec::new();
            Self::include_unavailable_starts(&mut results, requests);
            return Ok(results);
        }
        let plan =
            game_lot_work::start_with_capacity(starts, &self.recipes, self.store.footprints())?;
        let mut draft =
            self.store
                .prepare_with_empty(seed, &plan.transactions, plan.containers, false)?;
        let mut result: Vec<_> = draft
            .transactions()
            .iter()
            .map(|row| (row.id, row.accepted))
            .collect();
        if admitted.is_some() {
            Self::include_unavailable_starts(&mut result, requests);
        }
        let retire: Vec<_> = plan
            .jobs
            .par_iter()
            .filter(|job| {
                !result
                    .binary_search_by_key(&job.id, |row| row.0)
                    .is_ok_and(|index| result[index].1)
            })
            .flat_map_iter(|job| [Place::JobInput(job.id), Place::JobOutput(job.id)])
            .collect();
        let accepted: Vec<_> = plan
            .jobs
            .into_par_iter()
            .filter(|job| {
                result
                    .binary_search_by_key(&job.id, |row| row.0)
                    .is_ok_and(|index| result[index].1)
            })
            .map(|job| Work {
                job,
                phase: Phase::Working,
                progress_remainder: 0,
            })
            .collect();
        self.store.retire_in(&mut draft, retire)?;
        self.store.validate_commit(&draft)?;
        self.store.commit(draft)?;
        self.work.extend(accepted);
        self.work.par_sort_unstable_by_key(|row| row.job.id);
        Ok(result)
    }
    /// Apply physical exchanges, gifts or consumption now. Social decisions remain
    /// with their characters; this owner checks custody and capacity only.
    pub fn actions_now(
        &mut self,
        actions: &[Transaction],
        seed: u64,
    ) -> Result<PhysicalOutcomes, String> {
        self.ensure_no_work_interval()?;
        game_lot_work::validate_actions(&self.catalog, actions)?;
        let draft = self.store.prepare_transactions_now(seed, actions)?;
        let decisions = draft.transactions().to_vec();
        self.store.validate_commit(&draft)?;
        let (outcomes, spoiled) = self.store.commit(draft)?;
        Ok(PhysicalOutcomes {
            transactions: decisions,
            movements: outcomes,
            spoiled,
        })
    }
    /// A worker may stop without requiring a successful materials return.
    pub fn abandon(&mut self, job: u64, worker: u64) -> Result<(), String> {
        self.ensure_no_work_interval()?;
        let index = self
            .work
            .binary_search_by_key(&job, |row| row.job.id)
            .map_err(|_| "unknown job")?;
        let row = &mut self.work[index];
        if row.phase != Phase::Working || row.job.worker != worker {
            return Err("worker is not doing this job".into());
        }
        let epoch = self
            .epoch
            .checked_add(1)
            .ok_or("physical work revision overflow")?;
        row.phase = Phase::Returning;
        self.epoch = epoch;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/support/behavior.rs"]
mod tests;
