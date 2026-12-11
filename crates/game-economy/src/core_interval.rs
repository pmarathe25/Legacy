//! Fractional progress for an explicitly limited physical, travel, and needs core.
//!
//! This coordinator does not run economic decisions or other world owners.
//! Its caller supplies already admitted work rates. Nonperishable work can be
//! published early, as can completed travel; periodic effects settle at the boundary.
pub use game_economy_person::{HungerRate, RecoveryRate, StarvationRate};
pub use game_pastimes::Heard as HeardPerformance;
use game_economy_person::{
    Person, Rules,
    travel::{self, Travel},
};
use game_lot_diet::Effects;
use game_lot_runtime::{Events, Runtime, Snapshot};
use game_nutrition::Nutrition;
pub use game_personal_conflict::{
    Defense as PersonalDefense, Strike as PersonalStrike, StrikeEvent as PersonalStrikeEvent,
};
use game_production_model::FoodEffect;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
mod digestion;
mod host;
mod vitals;
pub use digestion::{Digestion, Stomach};
use vitals::DeferredVitals;
pub use game_economy_agriculture::{
    Phase as CoreCropPhase, irrigation::Event as CoreWateringEvent,
};
pub use game_economy_campaign::InvocationWarningKind;
pub use game_economy_combat::Point as TacticalPoint;
pub use game_economy_combat::elapsed::{
    Choice as TacticalChoice, Event as TacticalEvent, EventKind as TacticalEventKind,
};
pub use game_economy_expeditions::elapsed_invitations::{
    Initiative as ExpeditionInvitationInitiative, Invitation as ExpeditionInvitation,
    Preference as ExpeditionInvitationPreference, Reply as ExpeditionReply,
    Response as ExpeditionReplyKind,
};
pub use game_economy_expeditions::provisions::ProvisionChoice as ExpeditionProvisions;
pub use game_economy_expeditions::rendezvous::Rendezvous as ExpeditionRendezvous;
pub use game_economy_expeditions::rendezvous::ReturnPreference as ExpeditionReturnRendezvous;
pub use game_economy_knowledge::episodes::{Cue as EpisodeCue, Recall as RecalledEpisode};
pub use game_mechanics::{
    Apparatus as MechanicalApparatus, Experiment as MechanicalExperiment,
    Observation as MechanicalObservation,
};
pub use game_mechanics::inquiry::{Comparison as MechanicalComparison, Conclusion as MechanicalConclusion};
pub use game_mechanics::DisassemblyOutcome as MechanicalDisassemblyOutcome;
pub use game_pastimes::Practice as PastimePractice;
pub use host::{
    BarrierAction, CoreAssistRecord, CoreAssistSession, CoreChoiceEvent, CoreChoiceIntent,
    CoreChoiceOutcome, CoreConfinement, CoreConstructionResults, CoreCrewStart,
    CoreDeliveryResults, CoreDynamicsResults, CoreFoodProvision, CoreFoodSearch,
    CoreHaulingResults, CoreHealth, CoreHistoryView, CoreHost, CoreHostSnapshot,
    CoreLocalTransportResults, CoreMarkInscription, CoreMarkObservation, CoreMarketResults,
    CoreMechanics, CorePersonalConflict, CorePlayerFatigue, CorePlayerField, CorePlayerJob, CorePlayerLanguage,
    CorePlayerMarkedPage, CorePlayerResource, CorePlayerSite, CorePlayerView, CorePlayerWound,
    CorePracticeWorkEvidence, CorePromiseReply, CorePromiseTransfer, CorePurpose, CoreRepairResults, CoreRequestResults,
    CoreRun, CoreRunEvent, CoreSchedule, CoreSeenPerson, CoreSharedApparatus, CoreSharedWork, CoreSiteChanges,
    CoreSites, CoreSkillCredit, CoreSkills, CoreSocial, CoreSocialResults, CoreStepper,
    CoreToolRepairResults, CoreTreatmentResults, CoreWorkIntent, CoreWritingPracticeResults,
    CoreWritingResults, CoreWorkEdition, CoreWorkInscription, CoreWorkObservation, DecisionPhase,
    Incapacitation, IncapacityCause, MechanicalCapability, NearbyStore,
    MechanicalCommunication, MechanicalDesignInput, MechanicalDesignPreferences,
    MechanicalExploration, MechanicalLoadMaterial, MechanicalLoadOutcome, MechanicalLoadPolicy,
    MechanicalLoadRequest, MechanicalLoadResult, MechanicalMaterial, MechanicalMemory,
    MechanicalPolicy, MechanicalProcess, MechanicalReactions, MechanicalRevisit, MechanicalTestimony, MechanicalTrialChange,
    MechanicalWatchPolicy, MechanicalWitnessRequest, PersonalAttackPolicy, PersonalDefensePolicy,
    PersonalHarm, PersonalStrikeReaction, StrikeCapability, StrikeFeeling, StrikeInterpretation,
    WitnessedMechanicalResult, WoundCarePolicy, WoundTreatment,
};
pub use host::{CoreCampaignView, CorePastLifeView};
pub use host::{CoreCareInterruption, CoreCareVisit, CoreExpeditionOffer};
pub use host::{MechanicalPreparation, MechanicalPreparationEvent, MechanicalPreparationOutcome};
pub use host::{RestitutionEvent, RestitutionOutcome};
pub use host::GroundCacheEvent;
pub use game_market::conventions::{Change as TradeUnitChange, Unit as TradeUnit};
pub use game_agreements::lending::{Event as LoanEvent, LendingChoice, LoanOffer, LoanTerms, Reply as LoanReply};
pub use game_agreements::endorsement::choices::Seller as ClaimSellerPreference;
pub use game_agreements::endorsement::{
    Endorsement as ClaimEndorsement, Event as ClaimEndorsementEvent, Outcome as ClaimEndorsementOutcome,
    Reply as ClaimEndorsementReply, Request as ClaimEndorsementRequest,
};
pub use game_economy_taking::restitution::Recommendation as RestitutionRecommendation;
pub use host::{CoreFaunaTransitions, CoreTacticalResult, EncounterClock};
pub use host::FarmReview;
pub use host::{CoreFoodTrip, CoreLocalTrip, FoodTripReceipt};
pub use host::{AidGift, AidGiftObservation, AidTransition};
pub use host::WorkTermsTransition;
pub use host::DirectGivingEvent;
pub use host::{ExpeditionEvent, ExpeditionEventKind, ExpeditionItinerary, ExpeditionStage};
pub use game_economy_expeditions::outbound_review::ReturnReview as ExpeditionReturnReview;
pub use game_economy_expeditions::waypoint_review::WaypointPreference as ExpeditionWaypointPreference;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSnapshot {
    pub seed: u64,
    pub physical: Snapshot,
    /// Absolute simulated milliseconds at the current physical boundary.
    /// Legacy snapshots derive this once from their tick and original quantum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary_millis: Option<u128>,
    pub people: Vec<Person>,
    pub rules: Rules,
    #[serde(default)]
    pub travel: Option<Travel>,
    #[serde(default)]
    pub nutrition: Option<Nutrition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digestion: Option<Digestion>,
    #[serde(default)]
    pub pending_food: Vec<FoodEffect>,
}

pub struct CoreInterval {
    generation: u64,
    seed: u64,
    physical: Runtime,
    boundary_millis: u128,
    people: Vec<Person>,
    deferred_vitals: Option<DeferredVitals>,
    rules: Rules,
    travel: Option<Travel>,
    nutrition: Option<Nutrition>,
    digestion: Option<Digestion>,
    pending_food: Vec<FoodEffect>,
}
/// Detached boundary state; an item owner may stage metadata from its physical
/// changes before the host commits either owner.
pub struct CoreSettlementDraft {
    generation: u64,
    physical: game_lot_runtime::IntervalSettlementDraft,
    people: game_economy_person::Draft,
    travel: Option<Travel>,
}
/// A meal's physical and physiological effects, unpublished until commit.
pub struct CoreMealDraft {
    generation: u64,
    physical: game_lot_runtime::IntervalConsumptionDraft,
    relief: Vec<(usize, u32)>,
    intake: Vec<(u64, Stomach)>,
    nutrition_intake: Option<game_nutrition::Intake>,
    pending_food: Vec<FoodEffect>,
}

struct VitalsProgress {
    people: Vec<Person>,
    nutrition: Option<Nutrition>,
    pending_food: Option<Vec<FoodEffect>>,
    casualties: Vec<(u64, IncapacityCause)>,
}

struct PhysicalDeadlines {
    boundary: u128,
    work: Option<u128>,
    arrival: Option<u128>,
    food_health: Option<u128>,
    expiry: Option<u128>,
}

struct ElapsedBirths<'a> {
    children: &'a [game_economy_family::Birth],
    seek_meals: bool,
    work_preference: Option<bool>,
}
impl CoreMealDraft {
    pub fn transactions(&self) -> &[game_lots::TransactionOutcome] {
        self.physical.transactions()
    }
    pub fn item_updates(&self) -> &[(u64, Option<game_lots::Place>)] {
        self.physical.item_updates()
    }
}
impl CoreSettlementDraft {
    pub fn events(&self) -> &Events {
        self.physical.events()
    }
    pub fn produced_items(&self) -> &[game_lot_runtime::ProducedItem] {
        self.physical.produced_items()
    }
    pub fn next_produced_item(&self) -> Option<u64> {
        self.physical.next_produced_item()
    }
    pub fn item_updates(&self) -> &[(u64, Option<game_lots::Place>)] {
        self.physical.item_updates()
    }
}
/// Observed deadlines relative to the current interval position. Several
/// causes can share the earliest time; observation does not publish them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreDeadline {
    pub after_millis: u64,
    pub quantum: bool,
    pub expiry: bool,
    pub work: bool,
    pub arrival: bool,
    pub hunger: bool,
    pub death: bool,
    pub recovery: bool,
    pub nutrition: bool,
    pub exposure: bool,
    pub food_health: bool,
    pub purpose: bool,
    pub delivery: bool,
    pub conception: bool,
    pub dry_field: bool,
    pub disease: bool,
    pub local_arrival: bool,
    pub local_goal_search_expiry: bool,
    pub expedition: bool,
    pub tactical: bool,
    pub wounds: bool,
    pub invocation: bool,
    pub care: bool,
    pub fauna: bool,
    pub wild_plants: bool,
    pub social: bool,
    pub storage_temperature: bool,
    pub fear_relaxation: bool,
    pub agreement_expiry: bool,
    pub work_request_expiry: bool,
    pub succession_expiry: bool,
    pub hauling_request_expiry: bool,
    pub food_request_expiry: bool,
    pub farm_request_expiry: bool,
    pub pastime: bool,
    pub mechanical_trial: bool,
    pub construction_project: bool,
}
/// Travelers published at a partial-interval offset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreArrivals {
    pub tick: u64,
    pub offset_millis: u64,
    pub people: Vec<u64>,
}
fn earliest(left: Option<u128>, right: Option<u128>) -> Option<u128> {
    match (left, right) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) | (None, Some(a)) => Some(a),
        (None, None) => None,
    }
}
impl CoreInterval {
    /// Start a quantum after the caller has selected work and reserved inputs.
    pub fn begin(snapshot: CoreSnapshot, rates: &[(u64, u64)]) -> Result<Self, String> {
        if snapshot.physical.work_interval.is_some() {
            return Err("physical interval already active".into());
        }
        let mut core = Self::compile(snapshot)?;
        core.validate_rate_workers(rates)?;
        core.physical.begin_work_interval(rates)?;
        Ok(core)
    }
    /// Restore an in-flight interval, preserving frozen work rates and elapsed time.
    pub fn resume(snapshot: CoreSnapshot) -> Result<Self, String> {
        if snapshot.physical.work_interval.is_none() {
            return Err("missing physical interval".into());
        }
        let core = Self::compile(snapshot)?;
        core.validate_rate_workers(
            &core
                .physical
                .work_interval()
                .expect("checked interval")
                .rates,
        )?;
        Ok(core)
    }
    fn validate_rate_workers(&self, rates: &[(u64, u64)]) -> Result<(), String> {
        if rates.par_iter().any(|&(job, _)| {
            self.physical
                .work()
                .binary_search_by_key(&job, |work| work.job.id)
                .ok()
                .and_then(|i| {
                    self.people
                        .binary_search_by_key(&self.physical.work()[i].job.worker, |person| {
                            person.id
                        })
                        .ok()
                })
                .is_none_or(|i| {
                    self.people[i].health == 0
                        && self
                            .physical
                            .work()
                            .binary_search_by_key(&job, |work| work.job.id)
                            .ok()
                            .is_none_or(|index| self.physical.work()[index].job.remaining != 0)
                })
        }) {
            return Err("interval work rate has no living worker".into());
        }
        Ok(())
    }
    fn compile(snapshot: CoreSnapshot) -> Result<Self, String> {
        let CoreSnapshot {
            seed,
            physical,
            boundary_millis,
            people,
            rules,
            travel,
            mut nutrition,
            digestion,
            pending_food,
        } = snapshot;
        let physical = Runtime::compile(physical)?;
        let quantum = physical.tick_millis();
        let boundary_millis =
            boundary_millis.unwrap_or(u128::from(physical.tick()) * u128::from(quantum));
        if boundary_millis.checked_add(u128::from(quantum)).is_none() {
            return Err("simulation time overflow".into());
        }
        if let Some(expiry_time) = physical.elapsed_expiry_time() {
            let elapsed = physical.work_interval().map_or(0, |row| row.elapsed_millis);
            if u128::from(expiry_time) != boundary_millis + u128::from(elapsed) {
                return Err("custody clock does not match elapsed world time".into());
            }
        }
        let hunger_period = rules.hunger_rate.map_or(quantum, |rate| rate.per_millis);
        if people.par_windows(2).any(|p| p[0].id >= p[1].id)
            || hunger_period == 0
            || rules
                .starvation_rate
                .is_some_and(|rate| rate.per_millis == 0)
            || rules.max_health == 0
            || rules.carrying_capacity == 0
            || rules.starvation_threshold == 0
            || rules.meal_threshold == 0
            || people.par_iter().any(|p| {
                p.id == 0
                    || p.health > rules.max_health
                    || p.hunger_remainder >= hunger_period
                    || rules
                        .starvation_rate
                        .map_or(p.starvation_remainder != 0, |rate| {
                            rate.per_millis == 0 || p.starvation_remainder >= rate.per_millis
                        })
                    || (p.hunger == u32::MAX && p.hunger_remainder != 0)
                    || p.immortal.as_ref().is_some_and(|immortal| {
                        immortal.recovery_rate.map_or(
                            immortal.recovery_per_tick == 0 || immortal.recovery_remainder != 0,
                            |rate| {
                                rate.per_millis == 0
                                    || immortal.recovery_remainder >= rate.per_millis
                            },
                        ) || p.hunger != 0
                            || p.hunger_remainder != 0
                    })
            })
        {
            return Err("invalid interval people".into());
        }
        game_economy_person::next_starvation_death(&people, &rules, quantum)
            .map_err(str::to_owned)?;
        game_economy_person::next_recovery(&people).map_err(str::to_owned)?;
        let ids: HashSet<_> = people.par_iter().map(|p| p.id).collect();
        if physical.work().par_iter().any(|work| {
            work.phase == game_lot_runtime::Phase::Working
                && people
                    .binary_search_by_key(&work.job.worker, |p| p.id)
                    .ok()
                    .is_none_or(|i| people[i].region != Some(work.job.region))
        }) {
            return Err("interval work has no local worker".into());
        }
        let view = physical.view(physical.tick())?;
        if let Some(travel) = &travel {
            if travel
                .journeys
                .par_windows(2)
                .any(|pair| pair[0].person >= pair[1].person)
            {
                return Err("interval journeys must be ordered".into());
            }
            travel::validate_world(
                travel,
                &people,
                &view,
                physical.work(),
                physical.tick(),
                quantum,
            )?;
        } else {
            let regions: HashSet<_> = view
                .regions().iter().copied().collect();
            if people
                .par_iter()
                .any(|p| p.region.is_none_or(|region| !regions.contains(&region)))
            {
                return Err("interval person has no valid region".into());
            }
        }
        if let Some(nutrition) = &mut nutrition {
            nutrition.validate(&ids).map_err(str::to_owned)?;
            nutrition.people.par_sort_unstable_by_key(|row| row.person);
        }
        let now = boundary_millis
            + u128::from(
                physical
                    .work_interval()
                    .map_or(0, |interval| interval.elapsed_millis),
            );
        if travel.as_ref().is_some_and(|owner| {
            owner
                .observations
                .par_iter()
                .any(|row| row.observed_at_millis.is_some_and(|at| at > now))
        }) {
            return Err("route report is dated after the current simulated time".into());
        }
        if let Some(owner) = &digestion {
            owner.validate(&ids, now)?;
        }
        game_lot_diet::validate_pending_at(&pending_food, &ids, physical.tick(), Some(now))?;
        if pending_food.par_iter().any(|row| row.nutrient_source.is_some_and(|good| {
            physical.goods().binary_search_by_key(&good, |row| row.id).ok()
                .and_then(|index| physical.goods()[index].food.as_ref())
                .is_none_or(|food| !food.supplies_named_nutrients())
        })) {
            return Err("pending named nutrients require a consumed food profile".into());
        }
        Ok(Self {
            generation: 0,
            seed,
            physical,
            boundary_millis,
            people,
            deferred_vitals: None,
            rules,
            travel,
            nutrition,
            digestion,
            pending_food,
        })
    }
    pub fn snapshot(&self) -> CoreSnapshot {
        CoreSnapshot {
            seed: self.seed,
            physical: self.physical.snapshot(),
            boundary_millis: Some(self.boundary_millis),
            people: self.projected_people(),
            rules: self.rules.clone(),
            travel: self.travel.clone(),
            nutrition: self.nutrition.clone(),
            digestion: self.digestion.clone(),
            pending_food: self.pending_food.par_iter().copied().collect(),
        }
    }
    /// Inspect one committed person without materializing a world snapshot.
    pub fn person(&self, id: u64) -> Option<&game_economy_person::Person> {
        debug_assert!(self.deferred_vitals.is_none());
        self.people
            .binary_search_by_key(&id, |person| person.id)
            .ok()
            .map(|index| &self.people[index])
    }

    pub fn stomach_fullness_per_mille(&self, person: u64) -> Option<u64> {
        self.person(person)?;
        Some(self.digestion.as_ref()?.fullness_per_mille(person, self.simulated_millis()))
    }

    fn journey(&self, person: u64) -> Option<&travel::Journey> {
        let travel = self.travel.as_ref()?;
        let slot = travel.journeys.binary_search_by_key(&person, |row| row.person).ok()?;
        Some(&travel.journeys[slot])
    }

    fn meal_value(&self, person: &Person, portion: u64) -> i64 {
        self.digestion.as_ref().map_or(i64::from(person.hunger), |owner| {
            owner.meal_value(person.id, person.hunger, portion, self.simulated_millis())
        })
    }
    pub fn elapsed_millis(&self) -> Option<u64> {
        self.physical
            .work_interval()
            .map(|interval| interval.elapsed_millis)
    }
    /// Absolute simulated time, independent of the caller's advance partitions.
    pub fn simulated_millis(&self) -> u128 {
        self.boundary_millis + u128::from(self.elapsed_millis().unwrap_or(0))
    }
    /// Stable key for a decision at this absolute instant, independent of the
    /// physical quantum and of how the caller partitioned its advances.
    fn decision_time_key(&self) -> u64 {
        let instant = self.simulated_millis();
        (instant as u64) ^ ((instant >> 64) as u64).rotate_left(29)
    }
    fn physical_deadlines(&self) -> Result<PhysicalDeadlines, String> {
        debug_assert!(self.deferred_vitals.is_none());
        let interval = self
            .physical
            .work_interval()
            .ok_or("no physical interval")?;
        let quantum = self.physical.tick_millis();
        let remaining = quantum
            .checked_sub(interval.elapsed_millis)
            .ok_or("invalid interval elapsed time")?;
        let work = interval
            .rates
            .par_iter()
            .map(|&(id, rate)| {
                let index = self
                    .physical
                    .work()
                    .binary_search_by_key(&id, |row| row.job.id)
                    .map_err(|_| "missing interval work")?;
                self.physical.work()[index]
                    .completion_after(rate, self.physical.work_rate_period_millis())
            })
            .try_reduce(|| None, |left, right| Ok(earliest(left, right)))
            .map_err(str::to_owned)?;
        let arrival = self
            .travel
            .as_ref()
            .map_or(Ok(None), |travel| {
                travel
                    .journeys
                    .par_iter()
                    .filter(|journey| {
                        !journey.paused && self.people
                            .binary_search_by_key(&journey.person, |person| person.id)
                            .ok()
                            .is_some_and(|i| self.people[i].health > 0)
                    })
                    .map(|journey| journey.arrival_after(travel.unit_millis(quantum)).map(Some))
                    .try_reduce(|| None, |left, right| Ok(earliest(left, right)))
            })
            .map_err(str::to_owned)?;
        Ok(PhysicalDeadlines {
            boundary: u128::from(remaining),
            work,
            arrival,
            food_health: self.next_food_health(),
            expiry: self.physical.next_expiry_after().map(u128::from),
        })
    }

    /// Check the events that can already be due at an action's current instant.
    /// On valid state, the next metabolism, starvation, and recovery dates are
    /// strictly in the future. An optional hunger threshold belongs to planning.
    pub fn has_due_event(&self) -> Result<bool, String> {
        let PhysicalDeadlines { boundary, work, arrival, food_health, expiry } = self.physical_deadlines()?;
        Ok(boundary == 0 || [work, arrival, food_health, expiry].contains(&Some(0)))
    }

    /// Inspect the earliest work, travel, or optional hunger threshold.
    pub fn next_deadline(&self, hunger_threshold: Option<u32>) -> Result<CoreDeadline, String> {
        let PhysicalDeadlines { boundary, work, arrival, food_health, expiry } = self.physical_deadlines()?;
        let nutrition = self.next_metabolism().map(u128::from);
        let horizon = [work, arrival, food_health, expiry, nutrition]
            .into_iter().flatten().fold(boundary, u128::min);
        #[cfg(feature = "profile")]
        let forecast_phase = game_diagnostics::span("elapsed.prepare.physiology_deadlines");
        #[cfg(feature = "profile")]
        game_diagnostics::count("elapsed.rows.physiology_deadlines", self.people.len() as u64);
        let game_economy_person::PhysiologyDeadlines {
            hunger,
            fatal_starvation: death,
            recovery,
        } = game_economy_person::next_physiology_within(
            &self.people,
            &self.rules,
            hunger_threshold,
            self.physical.tick_millis(),
            horizon as u64,
        )
        .map_err(str::to_owned)?;
        #[cfg(feature = "profile")]
        drop(forecast_phase);
        let after = [
            Some(boundary),
            work,
            arrival,
            hunger,
            death,
            recovery,
            nutrition,
            food_health,
            expiry,
        ]
        .into_iter()
        .flatten()
        .min()
        .expect("quantum deadline");
        Ok(CoreDeadline {
            after_millis: after as u64,
            quantum: after == boundary,
            expiry: expiry == Some(after),
            work: work == Some(after),
            arrival: arrival == Some(after),
            hunger: hunger == Some(after),
            death: death == Some(after),
            recovery: recovery == Some(after),
            nutrition: nutrition == Some(after),
            exposure: false,
            purpose: false,
            delivery: false,
            conception: false,
            dry_field: false,
            disease: false,
            local_arrival: false,
            local_goal_search_expiry: false,
            expedition: false,
            tactical: false,
            wounds: false,
            invocation: false,
            care: false,
            fauna: false,
            wild_plants: false,
            social: false,
            storage_temperature: false,
            fear_relaxation: false,
            agreement_expiry: false,
            work_request_expiry: false,
            succession_expiry: false,
            hauling_request_expiry: false,
            food_request_expiry: false,
            farm_request_expiry: false,
            pastime: false,
            mechanical_trial: false,
            construction_project: false,
            food_health: food_health == Some(after),
        })
    }
    /// Progress no farther than the next observed deadline. A zero result
    /// means a deadline is already pending and needs explicit handling.
    pub fn progress_to_deadline(
        &mut self,
        requested_millis: u64,
        hunger_threshold: Option<u32>,
    ) -> Result<u64, String> {
        let deadline = self.next_deadline(hunger_threshold)?;
        self.progress(requested_millis.min(deadline.after_millis))
    }
    /// Publish admitted nonperishable work that has reached its deadline.
    /// No other world decisions or periodic effects run at this offset.
    /// The caller must exclude work whose outputs require identified items.
    pub fn publish_early_work(
        &mut self,
    ) -> Result<Option<game_lot_runtime::EarlyWorkEvents>, String> {
        let Some(draft) = self.physical.prepare_early_work(self.seed)? else {
            return Ok(None);
        };
        if !draft.item_updates().is_empty() {
            return Err("identified work requires a staged item owner".into());
        }
        self.physical.commit_early_work(draft).map(Some)
    }
    /// Stage early production so an item owner can prepare metadata before it
    /// is published. Elapsed custody also supports perishable output.
    pub fn prepare_early_work(
        &self,
        identified: Option<game_lot_runtime::IdentifiedProduction<'_>>,
    ) -> Result<Option<game_lot_runtime::EarlyWorkDraft>, String> {
        self.physical
            .prepare_early_work_with_identified(self.seed, identified)
    }
    pub fn validate_early_work(
        &self,
        draft: &game_lot_runtime::EarlyWorkDraft,
    ) -> Result<(), String> {
        self.physical.validate_early_work(draft)
    }
    pub fn commit_early_work(
        &mut self,
        draft: game_lot_runtime::EarlyWorkDraft,
    ) -> Result<game_lot_runtime::EarlyWorkEvents, String> {
        self.physical.commit_early_work(draft)
    }
    /// Defer selected completed jobs to ordinary physical boundary settlement.
    /// Outputs requiring identified-item owners still need a broader host.
    pub fn defer_work(
        &mut self,
        tick: u64,
        offset_millis: u64,
        jobs: &[u64],
    ) -> Result<(), String> {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis == 0
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("completion deferral has a stale or invalid interval time".into());
        }
        self.physical.defer_interval_completions(jobs)
    }
    /// Publish completed living travelers without running other world effects.
    pub fn publish_arrivals(&mut self) -> Result<Option<CoreArrivals>, String> {
        let offset = self.elapsed_millis().ok_or("no physical interval")?;
        if offset == 0 || offset >= self.physical.tick_millis() {
            return Err("early arrival requires a partial interval".into());
        }
        let next_generation = self
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let Some(travel) = &mut self.travel else {
            return Ok(None);
        };
        let people = travel.publish_arrivals(&mut self.people);
        if !people.is_empty() {
            self.generation = next_generation;
        }
        Ok((!people.is_empty()).then_some(CoreArrivals {
            tick: self.physical.tick(),
            offset_millis: offset,
            people,
        }))
    }
    /// Start personally chosen journeys at the current offset. Work and other
    /// caller-supplied occupations exclude departure; closures resolve per route.
    pub fn depart(
        &mut self,
        tick: u64,
        offset_millis: u64,
        requests: &[travel::Departure],
        occupied: &[u64],
    ) -> Result<Vec<travel::DepartureOutcome>, String> {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("departure has a stale or invalid interval time".into());
        }
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before departure".into());
        }
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let mut busy = occupied.to_vec();
        busy.par_extend(
            self.physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working)
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let travel = self.travel.as_ref().ok_or("travel is disabled")?;
        let (travel, people, outcomes) = travel.attempt_at(
            &self.people,
            requests,
            &busy,
            tick,
            Some(self.simulated_millis()),
        )?;
        self.travel = Some(travel);
        self.people = people;
        self.generation = generation;
        Ok(outcomes)
    }
    /// Start explicitly chosen work at the current partial-interval offset.
    /// Due arrivals and work completions must be published first.
    pub fn start_work(
        &mut self,
        tick: u64,
        offset_millis: u64,
        requests: &[(game_production_model::Start, u64)],
    ) -> Result<Vec<(u64, bool)>, String> {
        self.start_work_with_hunger_limit(tick, offset_millis, requests, self.rules.max_work_hunger)
    }

    pub(crate) fn start_work_with_hunger_limit(
        &mut self,
        tick: u64,
        offset_millis: u64,
        requests: &[(game_production_model::Start, u64)],
        max_hunger: u32,
    ) -> Result<Vec<(u64, bool)>, String> {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("work start has a stale or invalid interval time".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before starting work".into());
        }
        if requests.par_iter().any(|(start, _)| {
            self.people
                .binary_search_by_key(&start.worker, |person| person.id)
                .ok()
                .is_none_or(|index| {
                    let person = &self.people[index];
                    person.health == 0
                        || person.hunger > max_hunger
                        || person.region != Some(start.region)
                })
        }) {
            return Err("work start requires an able local person".into());
        }
        self.physical.start_interval_work(requests, self.seed)
    }
    /// Let enabled personal work policies select and physically reserve work.
    /// The host excludes people occupied by other activities or blocked by
    /// owners absent from this limited core, such as sites, tools and claims.
    pub fn start_autonomous_work(
        &mut self,
        tick: u64,
        offset_millis: u64,
        owner: &mut game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Vec<(u64, bool)>, String> {
        let Some(plan) = self.plan_autonomous_work(tick, offset_millis, owner, blocked, rate)?
        else {
            return Ok(Vec::new());
        };
        let requests: Vec<_> = plan
            .requests
            .par_iter()
            .map(|start| (*start, rate))
            .collect();
        let results = self.start_work(tick, offset_millis, &requests)?;
        owner.next_id = plan.next_id;
        Ok(results)
    }
    /// Prepare personal choices without admitting physical work yet.
    pub fn plan_autonomous_work(
        &self,
        tick: u64,
        offset_millis: u64,
        owner: &game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Option<game_autowork::Plan>, String> {
        self.plan_autonomous_work_with_hunger_limit(tick, offset_millis, owner, blocked, rate, self.rules.max_work_hunger)
    }

    pub(crate) fn plan_autonomous_work_with_hunger_limit(
        &self,
        tick: u64,
        offset_millis: u64,
        owner: &game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
        max_hunger: u32,
    ) -> Result<Option<game_autowork::Plan>, String> {
        let (people, production, busy) = self.autonomous_work_opening(
            tick,
            offset_millis,
            owner,
            blocked,
            rate,
            max_hunger,
        )?;
        let max_job = self.physical.work().last().map(|row| row.job.id);
        owner.plan(&people, &production, &busy, max_job)
    }

    /// Inspect work intentions before stock allocation. Host-owned claims,
    /// goals, tools and site restrictions still need to be applied by the caller.
    pub fn autonomous_work_opportunities(
        &self,
        tick: u64,
        offset_millis: u64,
        owner: &game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Vec<game_autowork::Opportunity>, String> {
        self.autonomous_work_opportunities_with_hunger_limit(
            tick,
            offset_millis,
            owner,
            blocked,
            rate,
            self.rules.max_work_hunger,
        )
    }

    pub(crate) fn autonomous_work_opportunities_with_hunger_limit(
        &self,
        tick: u64,
        offset_millis: u64,
        owner: &game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
        max_hunger: u32,
    ) -> Result<Vec<game_autowork::Opportunity>, String> {
        let (people, production, busy) =
            self.autonomous_work_opening(tick, offset_millis, owner, blocked, rate, max_hunger)?;
        owner.opportunities(&people, &production, &busy, None)
    }

    fn autonomous_work_opening(
        &self,
        tick: u64,
        offset_millis: u64,
        owner: &game_autowork::Autowork,
        blocked: &[u64],
        rate: u64,
        max_hunger: u32,
    ) -> Result<
        (
            Vec<game_production_model::PersonSnapshot>,
            game_production::Production,
            Vec<u64>,
        ),
        String,
    > {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis >= self.physical.tick_millis()
            || rate == 0
            || owner.next_id == 0
            || blocked.par_windows(2).any(|rows| rows[0] >= rows[1])
        {
            return Err("invalid autonomous work request".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before starting work".into());
        }
        let mut busy = blocked.to_vec();
        busy.par_extend(
            self.people
                .par_iter()
                .filter(|person| person.controlled || !person.willing_to_work)
                .map(|person| person.id),
        );
        busy.par_extend(
            self.physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working)
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let people: Vec<_> = self
            .people
            .par_iter()
            .map(|person| (person.id, person.region, person.health, person.hunger))
            .collect();
        let view = self.physical.view(tick)?;
        let production = game_lot_projection::production(&self.physical, &view, max_hunger);
        Ok((people, production, busy))
    }
    /// Stop chosen jobs at this offset. Inputs stay in job custody until the
    /// boundary, where their return can succeed or remain blocked.
    pub fn abandon_work(
        &mut self,
        tick: u64,
        offset_millis: u64,
        requests: &[(u64, u64)],
    ) -> Result<(), String> {
        self.abandon_work_with_exposure(tick, offset_millis, requests, None)
    }

    fn abandon_work_with_exposure(
        &mut self,
        tick: u64,
        offset_millis: u64,
        requests: &[(u64, u64)],
        exposure: Option<game_lot_runtime::StorageExposureDraft>,
    ) -> Result<(), String> {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("work abandonment has a stale or invalid interval time".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before abandoning work".into());
        }
        self.physical.abandon_interval_work_with_exposure(requests, exposure)
    }
    /// Transfer goods between local people or between a person and local stock.
    /// The host decides who acts and whether their social choices permit it.
    pub fn transfer_goods(
        &mut self,
        tick: u64,
        offset_millis: u64,
        actions: &[game_lots::Transaction],
    ) -> Result<game_lot_runtime::PhysicalOutcomes, String> {
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis == 0
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("transfer has a stale or invalid interval time".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before transferring goods".into());
        }
        let region = |place| match place {
            game_lots::Place::Person(id) => self
                .people
                .binary_search_by_key(&id, |p| p.id)
                .ok()
                .and_then(|index| self.people[index].region),
            game_lots::Place::Stock { region, .. } => Some(region),
            _ => None,
        };
        if actions.par_iter().any(|action| {
            action.movements.iter().any(|movement| {
                let Some(to) = movement.to else {
                    return true;
                };
                !(matches!(movement.from, game_lots::Place::Person(_))
                    || matches!(to, game_lots::Place::Person(_)))
                    || region(movement.from).is_none_or(|source| region(to) != Some(source))
            })
        }) {
            return Err("interval transfer requires local personal custody".into());
        }
        self.physical.transfer_interval(actions, self.seed)
    }
    /// Stage chosen meals and expose item removals for other owners.
    pub fn prepare_meals(
        &self,
        tick: u64,
        offset_millis: u64,
        meals: &[game_lot_diet::Meal],
    ) -> Result<Option<CoreMealDraft>, String> {
        self.prepare_meals_with_source(tick, offset_millis, meals, |meal| {
            game_lots::Place::Person(meal.person)
        })
    }

    fn prepare_meals_with_source(
        &self,
        tick: u64,
        offset_millis: u64,
        meals: &[game_lot_diet::Meal],
        source: impl Fn(&game_lot_diet::Meal) -> game_lots::Place + Sync,
    ) -> Result<Option<CoreMealDraft>, String> {
        #[cfg(feature = "profile")]
        let mut phase = game_diagnostics::span("core.meal.validate");
        if self.physical.tick() != tick
            || self.elapsed_millis() != Some(offset_millis)
            || offset_millis >= self.physical.tick_millis()
        {
            return Err("meal has a stale or invalid interval time".into());
        }
        if self.has_due_event()? {
            return Err("publish pending interval events before eating".into());
        }
        if meals.is_empty() {
            return Ok(None);
        }
        if meals.par_iter().any(|meal| {
            self.people
                .binary_search_by_key(&meal.person, |p| p.id)
                .ok()
                .is_none_or(|index| {
                    let person = &self.people[index];
                    person.health == 0
                        || match source(meal) {
                            game_lots::Place::Person(id) => id != person.id,
                            game_lots::Place::Stock { region, good } => {
                                person.region != Some(region) || meal.good != good
                            }
                            game_lots::Place::Inventory(id) => person.region.is_none()
                                || self.physical.custody(game_lots::Place::Inventory(id)).is_none(),
                            _ => true,
                        }
                })
        }) {
            return Err("meal requires a living person with physical access".into());
        }
        let effect_tick = tick.checked_add(1).ok_or("food effect tick overflow")?;
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("core.meal.plan");
        }
        let plan = game_lot_diet::plan_from(meals, self.physical.goods(), source)?;
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("core.meal.custody");
        }
        let draft = self
            .physical
            .prepare_interval_food_consumption(plan.actions(), self.seed)?;
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("core.meal.effects");
        }
        let mut effects =
            plan.interval_effects(draft.transactions(), &draft.movements(), effect_tick)?;
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("core.meal.people");
        }
        let relief = effects.hunger_relief.par_iter().map(|&(person, amount)| {
            let slot = self.people.binary_search_by_key(&person, |row| row.id)
                .expect("validated meal recipient");
            (slot, amount)
        }).collect();
        let intake = self.digestion.as_ref().map_or_else(Vec::new, |owner| {
            let now = self.simulated_millis();
            meals.par_iter().filter(|meal| {
                effects.hunger_relief.binary_search_by_key(&meal.person, |row| row.0).is_ok()
            }).map(|meal| {
                (meal.person, owner.swallow(meal.person, meal.good, self.physical.goods(), now))
            }).collect()
        });
        let nutrition_intake = self
            .nutrition
            .as_ref()
            .filter(|owner| owner.rules.interval_millis.is_some())
            .filter(|_| {
                effects
                    .pending
                    .par_iter()
                    .any(FoodEffect::has_nutrients)
            })
            .map(|owner| {
                let next = owner.prepare_intake(&effects.pending, self.physical.goods());
                effects.pending.retain(|row| row.health != 0);
                effects
                    .pending
                    .par_iter_mut()
                    .for_each(|row| {
                        row.nutrients = [0; 6];
                        row.nutrient_source = None;
                    });
                next
            });
        if let Some(delay) = self
            .nutrition
            .as_ref()
            .and_then(|owner| owner.rules.health_effect_delay_millis)
            && !effects.pending.is_empty()
        {
            let due = self
                .simulated_millis()
                .checked_add(u128::from(delay))
                .ok_or("food health time overflow")?;
            effects.pending.par_iter_mut().for_each(|row| {
                if row.health != 0 {
                    row.at_millis = Some(due);
                }
            });
        }
        #[cfg(feature = "profile")]
        drop(phase);
        Ok(Some(CoreMealDraft {
            generation: self.generation,
            physical: draft,
            relief,
            intake,
            nutrition_intake,
            pending_food: effects.pending,
        }))
    }
    /// Stage meals independently chosen by hungry people from their own food.
    /// The host supplies sorted, unique people occupied by other activities.
    pub fn prepare_autonomous_meals(
        &self,
        blocked: &[u64],
    ) -> Result<Option<(Vec<game_lot_diet::Meal>, CoreMealDraft)>, String> {
        let offset = self.elapsed_millis().ok_or("no physical interval")?;
        let score = |person: &Person, portion| self.meal_value(person, portion);
        let meals = game_economy_person::meal::choose_now_with(
            &self.people,
            &self.rules,
            self.physical.goods(),
            &self.physical,
            blocked,
            self.digestion.as_ref().map(|_| score),
        )?;
        let Some(draft) = self.prepare_meals(self.physical.tick(), offset, &meals)? else {
            return Ok(None);
        };
        Ok(Some((meals, draft)))
    }
    pub fn validate_meals(&self, draft: &CoreMealDraft) -> Result<(), String> {
        if self.generation != draft.generation {
            return Err("stale meal draft".into());
        }
        self.physical.validate_interval_consumption(&draft.physical)
    }
    /// Commit only after any item owner has staged its metadata changes.
    pub fn commit_meals(
        &mut self,
        draft: CoreMealDraft,
    ) -> Result<game_lot_runtime::PhysicalOutcomes, String> {
        #[cfg(feature = "profile")]
        let _phase = game_diagnostics::span("core.meal.commit");
        self.validate_meals(&draft)?;
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let result = self.physical.commit_interval_consumption(draft.physical)?;
        for (slot, relief) in draft.relief {
            let person = &mut self.people[slot];
            if relief > person.hunger {
                person.hunger_remainder = 0;
            }
            person.hunger = person.hunger.saturating_sub(relief);
        }
        if let (Some(owner), Some(intake)) = (&mut self.nutrition, draft.nutrition_intake) {
            owner.commit_intake(intake);
        }
        if let Some(owner) = &mut self.digestion {
            owner.stomachs.extend(draft.intake);
        }
        self.pending_food.extend(draft.pending_food);
        self.generation = generation;
        Ok(result)
    }
    /// Eat ordinary fungible food; identified consumption needs a staged owner.
    pub fn eat(
        &mut self,
        tick: u64,
        offset_millis: u64,
        meals: &[game_lot_diet::Meal],
    ) -> Result<game_lot_runtime::PhysicalOutcomes, String> {
        let Some(draft) = self.prepare_meals(tick, offset_millis, meals)? else {
            return Ok(game_lot_runtime::PhysicalOutcomes {
                transactions: vec![],
                movements: vec![],
                spoiled: vec![],
            });
        };
        if !draft.item_updates().is_empty() {
            return Err("identified meals require a staged item owner".into());
        }
        self.commit_meals(draft)
    }
    fn next_metabolism(&self) -> Option<u64> {
        self.nutrition
            .as_ref()?
            .next_metabolism(self.simulated_millis())
    }

    fn next_food_health(&self) -> Option<u128> {
        let now = self.simulated_millis();
        self.pending_food
            .par_iter()
            .filter_map(|row| row.at_millis)
            .min()
            .map(|due| due - now)
    }

    /// Limit progress to the physical boundary or the next elapsed physiology event.
    pub fn progress_limit(&self, requested_millis: u64) -> Result<u64, String> {
        debug_assert!(self.deferred_vitals.is_none());
        let elapsed = self.elapsed_millis().ok_or("no physical interval")?;
        let quantum = self.physical.tick_millis();
        let remaining = quantum
            .checked_sub(elapsed)
            .ok_or("invalid interval elapsed time")?;
        let limit = requested_millis.min(remaining);
        let deadlines =
            game_economy_person::next_physiology_within(&self.people, &self.rules, None, quantum, limit)
                .map_err(str::to_owned)?;
        Ok([
            deadlines.fatal_starvation,
            deadlines.recovery,
            self.next_metabolism().map(u128::from),
            self.next_food_health(),
            self.physical.next_expiry_after().map(u128::from),
        ]
        .into_iter()
        .flatten()
        .min()
        .map_or(limit, |deadline| deadline.min(u128::from(limit)) as u64))
    }

    /// Progress without repeating decisions, publishing arrivals, or completing work.
    /// Failed validation leaves all owners unchanged.
    pub fn progress(&mut self, requested_millis: u64) -> Result<u64, String> {
        let consumed = self.progress_limit(requested_millis)?;
        self.progress_checked_segment(consumed, &[], None, None, None, false)
    }

    /// Execute a duration already capped at the relevant deadlines by the host.
    fn progress_checked_segment(
        &mut self,
        consumed: u64,
        reductions: &[(u64, u64)],
        staged_vitals: Option<VitalsProgress>,
        batches: Option<game_lots::BatchAllocation>,
        births: Option<ElapsedBirths<'_>>,
        quiet_observation: bool,
    ) -> Result<u64, String> {
        let quantum = self.physical.tick_millis();
        if consumed == 0 {
            return Ok(0);
        }
        let remaining = self
            .elapsed_millis()
            .and_then(|elapsed| quantum.checked_sub(elapsed))
            .ok_or("no physical time remaining")?;
        if consumed > remaining {
            return Err("prepared progress crosses the physical boundary".into());
        }
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let deferred = if quiet_observation && staged_vitals.is_none() && births.is_none() {
            self.defer_quiet_vitals(consumed)?
        } else {
            None
        };
        let mut vitals = if deferred.is_some() {
            None
        } else {
            debug_assert!(staged_vitals.is_none() || self.deferred_vitals.is_none());
            self.materialize_vitals();
            Some(match staged_vitals {
                Some(vitals) => vitals,
                None => self.preview_people_progress(consumed, &[])?,
            })
        };
        #[cfg(feature = "profile")]
        let travel_phase = game_diagnostics::span("elapsed.progress.travel_and_placement");
        let mut travel = self.travel.clone();
        if let Some(travel) = &mut travel {
            travel
                .progress_elapsed_ordered(&self.people, consumed, quantum)
                .map_err(str::to_owned)?;
        }
        let dead: Vec<_> = vitals.as_ref().map_or_else(Vec::new, |vitals| {
            self.people
                .par_iter()
                .zip(vitals.people.par_iter())
                .filter_map(|(before, after)| {
                    (before.health > 0 && after.health == 0).then_some(before.id)
                })
                .collect()
        });
        let (placement, holders) =
            if let Some(births) = births.filter(|births| !births.children.is_empty()) {
                let placement = game_economy_family::BirthPlacement::prepare(
                    births.children,
                    &vitals.as_ref().expect("births require exact physiology").people,
                    travel.as_ref(),
                    births.seek_meals,
                    births.work_preference,
                )
                .map_err(str::to_owned)?;
                let holders = births
                    .children
                    .par_iter()
                    .map(|birth| (birth.id, self.rules.carrying_capacity))
                    .collect();
                (Some(placement), holders)
            } else {
                (None, Vec::new())
            };
        #[cfg(feature = "profile")]
        drop(travel_phase);
        #[cfg(feature = "profile")]
        let physical_phase = game_diagnostics::span("elapsed.progress.physical");
        let advanced = if dead.is_empty()
            && reductions.is_empty()
            && batches.is_none()
            && holders.is_empty()
        {
            self.physical.progress_work_interval(consumed)?
        } else {
            let interval = self
                .physical
                .work_interval()
                .ok_or("no physical interval")?;
            let paused: Vec<_> = interval
                .rates
                .par_iter()
                .filter_map(|&(job, _)| {
                    let work = self
                        .physical
                        .work()
                        .binary_search_by_key(&job, |work| work.job.id)
                        .ok()?;
                    dead.binary_search(&self.physical.work()[work].job.worker)
                        .ok()
                        .map(|_| job)
                })
                .collect();
            self.physical
                .progress_work_interval_with_custody(
                    consumed,
                    &paused,
                    reductions,
                    game_lot_runtime::ElapsedCustody {
                        new_people: &holders,
                        batches,
                    },
                )?
                .0
        };
        #[cfg(feature = "profile")]
        drop(physical_phase);
        debug_assert_eq!(advanced, consumed);
        if let Some(vitals) = &mut vitals
            && let Some(placement) = placement
        {
            placement.publish(&mut vitals.people, &mut travel);
        }
        if let Some(vitals) = vitals {
            self.people = vitals.people;
            if let Some(nutrition) = vitals.nutrition {
                self.nutrition = Some(nutrition);
            }
            if let Some(pending_food) = vitals.pending_food {
                self.pending_food = pending_food;
            }
        }
        self.deferred_vitals = deferred;
        self.travel = travel;
        self.generation = generation;
        Ok(consumed)
    }

    /// Stage elapsed physiology and injuries before advancing the physical owner.
    fn preview_people_progress(
        &self,
        consumed: u64,
        injuries: &[game_economy_fatigue::Consequence],
    ) -> Result<VitalsProgress, String> {
        if injuries.par_windows(2).any(|pair| pair[0].id >= pair[1].id)
            || injuries.par_iter().any(|injury| {
                self.people
                    .binary_search_by_key(&injury.id, |person| person.id)
                    .is_err()
            })
        {
            return Err("invalid elapsed injuries".into());
        }
        debug_assert!(self.deferred_vitals.is_none());
        let mut people = self.stage_vital_rows(consumed)?;
        let mut casualties: Vec<_> = self
            .people
            .par_iter()
            .zip(&people)
            .filter_map(|(before, after)| {
                (before.health > 0 && after.health == 0)
                    .then_some((after.id, IncapacityCause::Starvation))
            })
            .collect();
        if !injuries.is_empty() {
            casualties.par_extend(people.par_iter_mut().filter_map(|person| {
                let index = injuries.binary_search_by_key(&person.id, |injury| injury.id).ok()?;
                let before = person.health;
                person.health = before.saturating_sub(injuries[index].damage);
                (before > 0 && person.health == 0).then_some((person.id, IncapacityCause::Exhaustion))
            }));
        }
        let nutrition = self.nutrition.as_ref().and_then(|nutrition| {
            (self.next_metabolism() == Some(consumed)).then(|| {
                let eligible: Vec<_> = self
                    .people
                    .par_iter()
                    .map(|person| (person.id, person.health > 0 && person.immortal.is_none()))
                    .collect();
                let (state, deficient) = nutrition.metabolize(&eligible);
                if !deficient.is_empty() {
                    casualties.par_extend(people.par_iter_mut().filter_map(|person| {
                        if deficient.binary_search(&person.id).is_err() {
                            return None;
                        }
                        let before = person.health;
                        person.health = before.saturating_sub(nutrition.rules.deficiency_damage);
                        (before > 0 && person.health == 0)
                            .then_some((person.id, IncapacityCause::NutrientDeficiency))
                    }));
                }
                state
            })
        });
        let pending_food = if self.next_food_health() == Some(u128::from(consumed)) {
            let now = self.simulated_millis() + u128::from(consumed);
            let (mut due, pending): (Vec<_>, Vec<_>) = self
                .pending_food
                .par_iter()
                .copied()
                .partition(|row| row.at_millis == Some(now));
            due.par_sort_unstable_by_key(|row| (row.person, row.health));
            casualties.par_extend(people.par_iter_mut().filter_map(|person| {
                let before = person.health;
                let start = due.partition_point(|effect| effect.person < person.id);
                let end = due.partition_point(|effect| effect.person <= person.id);
                for effect in &due[start..end] {
                    game_economy_person::apply_food_health(
                        person,
                        effect.health,
                        self.rules.max_health,
                    );
                }
                (before > 0 && person.health == 0)
                    .then_some((person.id, IncapacityCause::FoodReaction))
            }));
            Some(pending)
        } else {
            None
        };
        Ok(VitalsProgress {
            people,
            nutrition,
            pending_food,
            casualties,
        })
    }
    /// Stage the full quantum without publishing physical or personal changes.
    /// An enclosing item owner retains its own rules, allocator and metadata.
    pub fn prepare_settlement(
        &mut self,
        identified: Option<game_lot_runtime::IdentifiedProduction<'_>>,
    ) -> Result<CoreSettlementDraft, String> {
        self.prepare_settlement_with_growth(&[], game_lot_runtime::Growth::default(), identified)
    }

    /// Stage boundary actions alongside the physical and personal settlement.
    pub fn prepare_settlement_with_growth(
        &mut self,
        actions: &[game_lots::Transaction],
        growth: game_lot_runtime::Growth<'_>,
        identified: Option<game_lot_runtime::IdentifiedProduction<'_>>,
    ) -> Result<CoreSettlementDraft, String> {
        let quantum = self.physical.tick_millis();
        if self.elapsed_millis() != Some(quantum) {
            return Err("interval is not complete".into());
        }
        let tick = self.physical.tick().checked_add(1).ok_or("tick overflow")?;
        #[cfg(feature = "profile")]
        let people_phase = game_diagnostics::span("elapsed.settlement.prepare_people");
        let mut draft = game_economy_person::settle_elapsed(
            &self.people,
            &self.rules,
            self.nutrition.as_ref(),
            &self.pending_food,
            Effects {
                hunger_relief: vec![],
                pending: vec![],
            },
            tick,
        );
        let travel = self
            .travel
            .as_ref()
            .map(|travel| travel.settle_elapsed(&mut draft.people));
        #[cfg(feature = "profile")]
        drop(people_phase);
        #[cfg(feature = "profile")]
        let _physical_phase = game_diagnostics::span("elapsed.settlement.prepare_physical");
        let physical = self
            .physical
            .prepare_interval_settlement_with_growth(actions, growth, self.seed, identified)?;
        Ok(CoreSettlementDraft {
            generation: self.generation,
            physical,
            people: draft,
            travel,
        })
    }
    /// Validate the physical generation after other owners have staged changes.
    pub fn validate_settlement(&mut self, draft: &CoreSettlementDraft) -> Result<(), String> {
        if self.generation != draft.generation {
            return Err("stale core settlement draft".into());
        }
        self.physical.validate_interval_settlement(&draft.physical)
    }
    /// Publish after all other owners have validated their own staged state.
    pub fn commit_settlement(&mut self, draft: CoreSettlementDraft) -> Result<Events, String> {
        self.validate_settlement(&draft)?;
        let boundary_millis = self
            .boundary_millis
            .checked_add(u128::from(self.physical.tick_millis()))
            .ok_or("simulation time overflow")?;
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("core revision overflow")?;
        let events = self.physical.commit_interval_settlement(draft.physical)?;
        self.people = draft.people.people;
        self.nutrition = draft.people.nutrition;
        self.pending_food = draft.people.pending;
        self.travel = draft.travel;
        self.boundary_millis = boundary_millis;
        self.generation = generation;
        Ok(events)
    }
    /// Settle without identified production; callers with an item owner must
    /// use the staged API with that owner's persistent configuration.
    pub fn settle(&mut self) -> Result<Events, String> {
        let draft = self.prepare_settlement(None)?;
        if draft.item_updates().iter().any(|row| row.1.is_none()) {
            return Err("identified consumption requires a staged item owner".into());
        }
        self.commit_settlement(draft)
    }
}
