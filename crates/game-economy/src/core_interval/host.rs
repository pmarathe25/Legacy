//! A saved host for the limited fractional-time core and its personal owners.
use super::*;
use game_autowork::Autowork;
use game_economy_work::tool_wear::ToolWear;
mod agriculture;
mod audience;
mod watering;
mod animal_care;
mod aid;
mod animal_handling;
mod animal_products;
mod animal_restraints;
mod campaign;
mod claims;
mod confinement;
mod conflict;
mod construction;
mod construction_storage;
mod construction_projects;
mod dependent_care;
mod direct_giving;
mod dreams;
mod expedition_invitations;
mod expedition_supply;
mod expeditions;
mod family;
mod fatigue;
mod hearth;
mod fauna;
mod fact_questions;
mod food_reports;
mod food_search;
mod gathering;
mod giving;
mod craft_inquiry;
mod goal_transport;
mod goals;
mod hauling;
mod hauling_requests;
mod hunting;
mod local_transport;
mod local_walking;
mod memory;
mod market;
mod mechanics;
mod medical;
mod offers;
mod past_lives;
mod pastimes;
mod personal_choice;
mod personality;
mod player;
mod purpose;
mod requests;
mod restitution;
mod lending;
mod endorsement;
mod ground_caches;
mod unit_conventions;
mod stocking_citations;
mod supply_questions;
mod store_meals;
mod scenario;
mod scheduler;
mod shared_work;
mod site_lifecycle;
mod sites;
mod temperature;
mod skills;
mod social;
mod soil_amendment;
mod storage;
mod tactical;
mod tactical_reinforcements;
mod tactical_sites;
mod taking;
mod tools;
mod treatment;
mod work_practices;
mod work_pause;
mod writing;
pub use aid::{AidGift, AidGiftObservation, AidTransition};
pub use restitution::{RestitutionEvent, RestitutionOutcome};
pub use ground_caches::GroundCacheEvent;
mod written_social;
pub use agriculture::FarmReview;
pub use campaign::CoreCampaignView;
pub use confinement::{BarrierAction, CoreConfinement};
pub use conflict::{
    CorePersonalConflict, PersonalAttackPolicy, PersonalDefensePolicy, PersonalHarm,
    PersonalStrikeReaction, StrikeCapability, StrikeFeeling, StrikeInterpretation, WoundCarePolicy,
    WoundTreatment,
};
pub use construction::CoreConstructionResults;
pub use dependent_care::{CoreCareInterruption, CoreCareVisit};
pub use expedition_invitations::CoreExpeditionOffer;
pub use fauna::CoreFaunaTransitions;
pub use food_search::{CoreFoodProvision, CoreFoodSearch, CoreFoodTrip, FoodTripReceipt};
pub use game_economy_expeditions::elapsed::{
    Event as ExpeditionEvent, EventKind as ExpeditionEventKind, Itinerary as ExpeditionItinerary,
    Stage as ExpeditionStage,
};
pub use giving::CorePracticeWorkEvidence;
pub use direct_giving::DirectGivingEvent;
pub use work_practices::WorkTermsTransition;
pub use hauling::CoreHaulingResults;
pub use local_transport::{CoreLocalTransportResults, NearbyStore};
pub use local_walking::CoreLocalTrip;
pub use market::{CoreMarketResults, SettledTrade};
pub use mechanics::{
    MechanicalPreparation, MechanicalPreparationEvent, MechanicalPreparationOutcome,
    CoreMechanics, CoreSharedApparatus, MechanicalCapability, MechanicalCommunication, MechanicalDesignInput,
    MechanicalDesignPreferences, MechanicalExploration, MechanicalLoadMaterial,
    MechanicalLoadOutcome, MechanicalLoadPolicy, MechanicalLoadRequest, MechanicalLoadResult,
    MechanicalMaterial, MechanicalMemory, MechanicalPolicy, MechanicalProcess, MechanicalReactions,
    MechanicalRevisit, MechanicalTestimony, MechanicalTrialChange, MechanicalWatchPolicy, MechanicalWitnessRequest,
    WitnessedMechanicalResult,
};
pub use offers::CoreSocialResults;
pub use past_lives::CorePastLifeView;
pub use personal_choice::{CoreChoiceEvent, CoreChoiceIntent, CoreChoiceOutcome, CoreWorkIntent};
pub use player::{
    CorePlayerFatigue, CorePlayerField, CorePlayerJob, CorePlayerLanguage, CorePlayerMarkedPage, CorePlayerResource,
    CorePlayerSite, CorePlayerView, CorePlayerWound, CorePromiseReply, CoreSeenPerson,
};
pub use purpose::CorePurpose;
pub use requests::{CoreDeliveryResults, CorePromiseTransfer, CoreRequestResults};
pub use scheduler::{
    CoreRun, CoreRunEvent, CoreSchedule, CoreStepper, DecisionPhase, Incapacitation, IncapacityCause,
};
pub use shared_work::{CoreAssistRecord, CoreAssistSession, CoreCrewStart, CoreSharedWork};
pub use site_lifecycle::CoreSiteChanges;
pub use sites::{CoreRepairResults, CoreSites};
pub use skills::{CoreSkillCredit, CoreSkills};
pub use social::{CoreDynamicsResults, CoreHealth, CoreSocial, EncounterClock};
pub use tactical::{CorePlayerTactics, CoreTacticalResult};
pub use tools::CoreToolRepairResults;
pub use treatment::CoreTreatmentResults;
pub use writing::{
    CoreMarkInscription, CoreMarkObservation, CoreWorkEdition, CoreWorkInscription, CoreWorkObservation,
    CoreWritingPracticeResults, CoreWritingResults,
};

/// Borrowed, latest-boundary observations for external history recorders.
/// Reading this view does not clone the world or change simulation state.
pub struct CoreHistoryView<'a> {
    pub tick: u64,
    pub elapsed_social: bool,
    pub signal_learning_time: u64,
    pub practices: Option<&'a game_practices::Practices>,
    pub language_events: &'a [game_language::Event],
    pub signal_events: &'a [game_signals::Event],
    pub signal_learning: &'a [game_signals::LearningEvent],
    pub recipe_learning: &'a [game_economy_skills::recipe_knowledge::Learned],
    pub family_events: &'a [game_economy_family::FamilyEvent],
    pub animals: &'a [game_fauna::Animal],
    pub animal_deaths: &'a [game_fauna::AnimalDeath],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreHostSnapshot {
    pub core: CoreSnapshot,
    #[serde(default)]
    pub mechanics: Option<CoreMechanics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_conflict: Option<CorePersonalConflict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expeditions: Option<game_economy_expeditions::elapsed::Expeditions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campaign: Option<game_economy_campaign::elapsed::ElapsedCampaign>,
    #[serde(default)]
    pub autowork: Option<Autowork>,
    #[serde(default)]
    pub tool_wear: Option<ToolWear>,
    #[serde(default)]
    pub tool_requirements: Vec<game_economy_work::tools::Requirement>,
    #[serde(default, alias = "tool_paused_rates")]
    pub paused_work_rates: Vec<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voluntarily_paused_work: Vec<u64>,
    /// Physiological deaths waiting for the family owner's next settlement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_vital_deaths: Vec<u64>,
    #[serde(default)]
    pub fatigue: Option<game_economy_fatigue::TimedFatigue>,
    #[serde(default)]
    pub activity: Vec<game_economy_fatigue::TimedActivity>,
    #[serde(default)]
    pub food_search: Option<CoreFoodSearch>,
    #[serde(default)]
    pub claims: Option<game_economy_claims::Claims>,
    #[serde(default)]
    pub social: Option<CoreSocial>,
    #[serde(default)]
    pub personality: Option<game_economy_dynamics::personality::Personality>,
    #[serde(default)]
    pub knowledge: Option<game_economy_knowledge::Knowledge>,
    #[serde(default)]
    pub health: Option<CoreHealth>,
    #[serde(default)]
    pub medical: Option<crate::Medical>,
    #[serde(default)]
    pub giving: Option<crate::Giving>,
    #[serde(default)]
    pub practice_work_asks: Vec<game_autowork::requests::Request>,
    #[serde(default)]
    pub practice_work_evidence: CorePracticeWorkEvidence,
    #[serde(default)]
    pub skills: Option<CoreSkills>,
    #[serde(default)]
    pub taking: Option<game_economy_taking::Taking>,
    #[serde(default)]
    pub agriculture: Option<game_economy_agriculture::Agriculture>,
    #[serde(default)]
    pub irrigation: Option<game_economy_agriculture::irrigation::Irrigation>,
    #[serde(default)]
    pub environment: Option<game_environment::Environment>,
    #[serde(default)]
    pub recovery: Option<crate::RecoveryRules>,
    #[serde(default)]
    pub purpose: Option<CorePurpose>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pastimes: Option<game_pastimes::Pastimes>,
    #[serde(default)]
    pub gathering: Option<crate::Gathering>,
    #[serde(default)]
    pub fauna: Option<game_fauna::Fauna>,
    #[serde(default)]
    pub hunting: Option<crate::Hunting>,
    #[serde(default)]
    pub animal_feelings: Option<crate::AnimalFeelings>,
    #[serde(default)]
    pub animal_care: Option<crate::AnimalCare>,
    #[serde(default)]
    pub animal_products: Option<crate::AnimalProducts>,
    #[serde(default)]
    pub animal_restraints: Option<crate::AnimalRestraints>,
    #[serde(default)]
    pub animal_handling: Option<crate::AnimalHandling>,
    #[serde(default)]
    pub family: Option<game_economy_family::Families>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_capabilities: Option<game_work_capability::Capabilities>,
    #[serde(default)]
    pub dependent_care: Option<crate::DependentCare>,
    #[serde(default)]
    pub opinions: Option<game_opinions::Opinions>,
    #[serde(default)]
    pub goals: Option<game_goals::Goals>,
    #[serde(default)]
    pub dreams: Option<game_economy_goals::Dreams>,
    #[serde(default)]
    pub shared_work: Option<CoreSharedWork>,
    #[serde(default)]
    pub market: Option<game_market::Market>,
    #[serde(default)]
    pub writing: Option<crate::Writing>,
    #[serde(default)]
    pub local_transport: Option<game_economy_local_transport::LocalTransport>,
    #[serde(default)]
    pub construction: Option<game_economy_building::Construction>,
    #[serde(default)]
    pub hauling: Option<crate::Hauling>,
    #[serde(default)]
    pub goal_setbacks: Vec<(u64, u32)>,
    #[serde(default)]
    pub agreements: Option<game_agreements::Agreements>,
    #[serde(default)]
    pub sites: Option<CoreSites>,
    #[serde(default)]
    pub schedule: Option<CoreSchedule>,
}

/// Due owners for a segment whose opening state has already been checked.
#[derive(Clone, Copy)]
struct PreparedDeadline {
    deadline: CoreDeadline,
    ordinary_recovery: bool,
    natural_death: bool,
}

/// This host composes only the owners listed in `CoreHostSnapshot`.
pub struct CoreHost {
    core: CoreInterval,
    mechanics: Option<mechanics::Runtime>,
    personal_conflict: Option<CorePersonalConflict>,
    expeditions: Option<game_economy_expeditions::elapsed::Expeditions>,
    campaign: Option<game_economy_campaign::elapsed::ElapsedCampaign>,
    autowork: Option<Autowork>,
    tool_wear: Option<ToolWear>,
    tool_requirements: Vec<game_economy_work::tools::Requirement>,
    paused_work_rates: Vec<(u64, u64)>,
    voluntarily_paused_work: Vec<u64>,
    pending_vital_deaths: Vec<u64>,
    fatigue: Option<game_economy_fatigue::TimedFatigue>,
    activity: Vec<game_economy_fatigue::TimedActivity>,
    goal_setbacks: Vec<(u64, u32)>,
    food_search: Option<CoreFoodSearch>,
    claims: Option<game_economy_claims::Claims>,
    social: Option<CoreSocial>,
    personality: Option<game_economy_dynamics::personality::Personality>,
    knowledge: Option<game_economy_knowledge::Knowledge>,
    health: Option<CoreHealth>,
    medical: Option<crate::Medical>,
    giving: Option<crate::Giving>,
    practice_work_asks: Vec<game_autowork::requests::Request>,
    practice_work_evidence: CorePracticeWorkEvidence,
    skills: Option<CoreSkills>,
    taking: Option<game_economy_taking::Taking>,
    agriculture: Option<game_economy_agriculture::Agriculture>,
    irrigation: Option<game_economy_agriculture::irrigation::Irrigation>,
    environment: Option<game_environment::Environment>,
    recovery: Option<crate::RecoveryRules>,
    purpose: Option<CorePurpose>,
    pastimes: Option<game_pastimes::Pastimes>,
    gathering: Option<crate::Gathering>,
    renewable_resource_slots: Vec<usize>,
    fauna: Option<game_fauna::Fauna>,
    hunting: Option<crate::Hunting>,
    animal_feelings: Option<crate::AnimalFeelings>,
    animal_care: Option<crate::AnimalCare>,
    animal_products: Option<crate::AnimalProducts>,
    animal_restraints: Option<crate::AnimalRestraints>,
    animal_handling: Option<crate::AnimalHandling>,
    family: Option<game_economy_family::Families>,
    work_capabilities: Option<game_work_capability::Capabilities>,
    dependent_care: Option<crate::DependentCare>,
    skill_rates: Option<game_economy_skills::Index>,
    skill_practice_recipes: HashSet<u32>,
    personality_refusal_round: Option<u64>,
    personality_refusals: Vec<u64>,
    work_checked_revision: Option<u64>,
    work_checked_blocked: Vec<u64>,
    opinions: Option<game_opinions::Opinions>,
    goals: Option<game_goals::Goals>,
    dreams: Option<game_economy_goals::Dreams>,
    shared_work: Option<CoreSharedWork>,
    market: Option<game_market::Market>,
    writing: Option<crate::Writing>,
    local_transport: Option<game_economy_local_transport::LocalTransport>,
    local_goal_search_expiries: std::collections::BTreeSet<(u128, u64)>,
    construction: Option<game_economy_building::Construction>,
    construction_clock: game_economy_building::projects::Clock,
    hauling: Option<crate::Hauling>,
    agreements: Option<game_agreements::Agreements>,
    agreement_deadlines: Option<game_agreements::runtime::Runtime>,
    sites: Option<CoreSites>,
    schedule: Option<CoreSchedule>,
}
struct CoreRuntimeOptions {
    mechanics: Option<CoreMechanics>,
    personal_conflict: Option<CorePersonalConflict>,
    expeditions: Option<game_economy_expeditions::elapsed::Expeditions>,
    campaign: Option<game_economy_campaign::elapsed::ElapsedCampaign>,
    sites: Option<CoreSites>,
    schedule: Option<CoreSchedule>,
    tool_requirements: Vec<game_economy_work::tools::Requirement>,
    paused_work_rates: Vec<(u64, u64)>,
    voluntarily_paused_work: Vec<u64>,
    pending_vital_deaths: Vec<u64>,
    fatigue: Option<game_economy_fatigue::TimedFatigue>,
    activity: Vec<game_economy_fatigue::TimedActivity>,
    goal_setbacks: Vec<(u64, u32)>,
    food_search: Option<CoreFoodSearch>,
    claims: Option<game_economy_claims::Claims>,
    social: Option<CoreSocial>,
    personality: Option<game_economy_dynamics::personality::Personality>,
    knowledge: Option<game_economy_knowledge::Knowledge>,
    health: Option<CoreHealth>,
    medical: Option<crate::Medical>,
    giving: Option<crate::Giving>,
    practice_work_asks: Vec<game_autowork::requests::Request>,
    practice_work_evidence: CorePracticeWorkEvidence,
    skills: Option<CoreSkills>,
    taking: Option<game_economy_taking::Taking>,
    agriculture: Option<game_economy_agriculture::Agriculture>,
    irrigation: Option<game_economy_agriculture::irrigation::Irrigation>,
    environment: Option<game_environment::Environment>,
    recovery: Option<crate::RecoveryRules>,
    purpose: Option<CorePurpose>,
    pastimes: Option<game_pastimes::Pastimes>,
    gathering: Option<crate::Gathering>,
    fauna: Option<game_fauna::Fauna>,
    hunting: Option<crate::Hunting>,
    animal_feelings: Option<crate::AnimalFeelings>,
    animal_care: Option<crate::AnimalCare>,
    animal_products: Option<crate::AnimalProducts>,
    animal_restraints: Option<crate::AnimalRestraints>,
    animal_handling: Option<crate::AnimalHandling>,
    family: Option<game_economy_family::Families>,
    work_capabilities: Option<game_work_capability::Capabilities>,
    dependent_care: Option<crate::DependentCare>,
    dreams: Option<game_economy_goals::Dreams>,
    shared_work: Option<CoreSharedWork>,
    market: Option<game_market::Market>,
    writing: Option<crate::Writing>,
    local_transport: Option<game_economy_local_transport::LocalTransport>,
    construction: Option<game_economy_building::Construction>,
    hauling: Option<crate::Hauling>,
}
struct EffectiveWork {
    policy: Option<Autowork>,
    goal_candidates: Vec<(u64, u32)>,
}

impl CoreHost {
    pub fn begin(snapshot: CoreHostSnapshot, rates: &[(u64, u64)]) -> Result<Self, String> {
        let CoreHostSnapshot {
            core,
            mechanics,
            personal_conflict,
            expeditions,
            campaign,
            autowork,
            tool_wear,
            tool_requirements,
            paused_work_rates,
            voluntarily_paused_work,
            pending_vital_deaths,
            fatigue,
            activity,
            goal_setbacks,
            food_search,
            claims,
            social,
            personality,
            knowledge,
            health,
            medical,
            giving,
            practice_work_asks,
            practice_work_evidence,
            skills,
            taking,
            agriculture,
            irrigation,
            environment,
            recovery,
            purpose,
            pastimes,
            gathering,
            fauna,
            hunting,
            animal_feelings,
            animal_care,
            animal_products,
            animal_restraints,
            animal_handling,
            family,
            work_capabilities,
            dependent_care,
            opinions,
            goals,
            dreams,
            shared_work,
            market,
            writing,
            local_transport,
            construction,
            hauling,
            agreements,
            sites,
            schedule,
        } = snapshot;
        let skill_rates = skills
            .as_ref()
            .map(|owner| owner.initial_rates(&core, rates))
            .transpose()?;
        let core = CoreInterval::begin(core, skill_rates.as_deref().unwrap_or(rates))?;
        Self::compile(
            core,
            autowork,
            tool_wear,
            opinions,
            goals,
            agreements,
            CoreRuntimeOptions {
                mechanics,
                personal_conflict,
                expeditions,
                campaign,
                dreams,
                shared_work,
                market,
                writing,
                local_transport,
                construction,
                hauling,
                sites,
                schedule,
                tool_requirements,
                paused_work_rates,
                voluntarily_paused_work,
                pending_vital_deaths,
                fatigue,
                activity,
                goal_setbacks,
                food_search,
                claims,
                social,
                personality,
                knowledge,
                health,
                medical,
                giving,
                practice_work_asks,
                practice_work_evidence,
                skills,
                taking,
                agriculture,
                irrigation,
                environment,
                recovery,
                purpose,
                pastimes,
                gathering,
                fauna,
                hunting,
                animal_feelings,
                animal_care,
                animal_products,
                animal_restraints,
                animal_handling,
                family,
                work_capabilities,
                dependent_care,
            },
        )
    }
    pub fn resume(snapshot: CoreHostSnapshot) -> Result<Self, String> {
        let CoreHostSnapshot {
            core,
            mechanics,
            personal_conflict,
            expeditions,
            campaign,
            autowork,
            tool_wear,
            tool_requirements,
            paused_work_rates,
            voluntarily_paused_work,
            pending_vital_deaths,
            fatigue,
            activity,
            goal_setbacks,
            food_search,
            claims,
            social,
            personality,
            knowledge,
            health,
            medical,
            giving,
            practice_work_asks,
            practice_work_evidence,
            skills,
            taking,
            agriculture,
            irrigation,
            environment,
            recovery,
            purpose,
            pastimes,
            gathering,
            fauna,
            hunting,
            animal_feelings,
            animal_care,
            animal_products,
            animal_restraints,
            animal_handling,
            family,
            work_capabilities,
            dependent_care,
            opinions,
            goals,
            dreams,
            shared_work,
            market,
            writing,
            local_transport,
            construction,
            hauling,
            agreements,
            sites,
            schedule,
        } = snapshot;
        let core = CoreInterval::resume(core)?;
        Self::compile(
            core,
            autowork,
            tool_wear,
            opinions,
            goals,
            agreements,
            CoreRuntimeOptions {
                mechanics,
                personal_conflict,
                expeditions,
                campaign,
                dreams,
                shared_work,
                market,
                writing,
                local_transport,
                construction,
                hauling,
                sites,
                schedule,
                tool_requirements,
                paused_work_rates,
                voluntarily_paused_work,
                pending_vital_deaths,
                fatigue,
                activity,
                goal_setbacks,
                food_search,
                claims,
                social,
                personality,
                knowledge,
                health,
                medical,
                giving,
                practice_work_asks,
                practice_work_evidence,
                skills,
                taking,
                agriculture,
                irrigation,
                environment,
                recovery,
                purpose,
                pastimes,
                gathering,
                fauna,
                hunting,
                animal_feelings,
                animal_care,
                animal_products,
                animal_restraints,
                animal_handling,
                family,
                work_capabilities,
                dependent_care,
            },
        )
    }
    fn compile(
        mut core: CoreInterval,
        autowork: Option<Autowork>,
        tool_wear: Option<ToolWear>,
        mut opinions: Option<game_opinions::Opinions>,
        goals: Option<game_goals::Goals>,
        mut agreements: Option<game_agreements::Agreements>,
        options: CoreRuntimeOptions,
    ) -> Result<Self, String> {
        let CoreRuntimeOptions {
            mechanics,
            mut personal_conflict,
            expeditions,
            campaign,
            dreams,
            shared_work,
            market,
            mut writing,
            mut local_transport,
            mut construction,
            mut hauling,
            mut sites,
            schedule,
            tool_requirements,
            paused_work_rates,
            voluntarily_paused_work,
            pending_vital_deaths,
            fatigue,
            mut activity,
            goal_setbacks,
            mut food_search,
            mut claims,
            mut social,
            personality,
            mut knowledge,
            health,
            medical,
            mut giving,
            practice_work_asks,
            practice_work_evidence,
            skills,
            taking,
            mut agriculture,
            irrigation,
            mut environment,
            recovery,
            mut purpose,
            pastimes,
            gathering,
            fauna,
            hunting,
            mut animal_feelings,
            animal_care,
            mut animal_products,
            mut animal_restraints,
            mut animal_handling,
            mut family,
            work_capabilities,
            dependent_care,
        } = options;
        if let Some(requests) = agriculture.as_mut()
            .filter(|farm| farm.action_clock.is_some())
            .and_then(|farm| farm.requests.as_mut())
        {
            requests.order_elapsed_deadlines();
        }
        if let Some(legacy) = food_search.as_mut().and_then(|owner| owner.claims.take()) {
            if claims.is_some() {
                return Err("duplicate personal claim owners".into());
            }
            claims = Some(legacy);
        }
        if let Some(legacy) = food_search
            .as_mut()
            .and_then(|owner| owner.knowledge.take())
        {
            if knowledge.is_some() {
                return Err("duplicate personal knowledge owners".into());
            }
            knowledge = Some(legacy);
        }
        let mechanics = mechanics.map(|owner| owner.compile(&core, pastimes.as_ref())).transpose()?;
        if campaign.as_ref().is_some_and(|owner| owner.costs.is_some()) {
            personal_conflict.get_or_insert_with(CorePersonalConflict::default);
        }
        if let Some(owner) = &personal_conflict {
            owner.validate(&core)?;
        }
        if let Some(owner) = &expeditions {
            if core.travel.is_none() && (!owner.itineraries.is_empty() || !owner.provisions.is_empty()) {
                return Err("expeditions require physical travel".into());
            }
            let people = core.people.par_iter().map(|row| row.id).collect();
            let goods = core.physical.goods().par_iter().map(|row| row.id).collect();
            let regions = core
                .physical
                .stock_view(core.physical.tick())?
                .regions().iter().copied().collect();
            owner.validate(&people, &regions, &goods, core.simulated_millis())?;
            if owner.provisions.par_iter().any(|row| {
                core.physical.goods().binary_search_by_key(&row.good, |good| good.id).ok()
                    .is_none_or(|index| core.physical.goods()[index].food.is_none())
                    || row.known_store.is_some_and(|store| local_transport.as_ref()
                        .filter(|transport| transport.walking.is_some())
                        .is_none_or(|transport| !transport.stores.iter().any(|row| row.id == store)))
            }) {
                return Err("expedition provisions require edible goods and reachable kinds of store".into());
            }
        }
        if let Some(owner) = &autowork {
            let people: Vec<_> = core
                .people
                .par_iter()
                .map(|p| (p.id, p.region, p.health, p.hunger))
                .collect();
            let view = core.physical.view(core.physical.tick())?;
            let production =
                game_lot_projection::production(&core.physical, &view, core.rules.max_work_hunger);
            owner.validate(&people, &production)?;
            if owner.next_id == 0 {
                return Err("invalid autonomous work identity".into());
            }
        }
        if let Some(owner) = &tool_wear {
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(&core.physical, &goods, &people, core.physical.tick())?;
        }
        if !tool_requirements.is_empty() {
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let recipes: HashSet<_> = core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| recipe.id)
                .collect();
            game_economy_work::tools::validate(&tool_requirements, &recipes, &goods)?;
        }
        let rates = &core
            .physical
            .work_interval()
            .ok_or("no physical interval")?
            .rates;
        if voluntarily_paused_work.par_windows(2).any(|jobs| jobs[0] >= jobs[1])
            || voluntarily_paused_work.par_iter().any(|job| {
                paused_work_rates.binary_search_by_key(job, |row| row.0).is_err()
            })
            || paused_work_rates
                .par_windows(2)
                .any(|rows| rows[0].0 >= rows[1].0)
            || paused_work_rates.par_iter().any(|&(job, rate)| {
                rate == 0
                    || rates.binary_search_by_key(&job, |row| row.0).is_ok()
                    || core
                        .physical
                        .work()
                        .binary_search_by_key(&job, |row| row.job.id)
                        .ok()
                        .is_none_or(|index| {
                            core.physical.work()[index].phase != game_lot_runtime::Phase::Working
                        })
            })
        {
            return Err("invalid paused work".into());
        }
        if let Some(owner) = &fatigue {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(&people, core.physical.tick_millis())?;
            let elapsed = core.elapsed_millis().ok_or("no physical interval")?;
            if activity.is_empty() && elapsed == 0 {
                activity = core
                    .people
                    .par_iter()
                    .map(|person| game_economy_fatigue::TimedActivity {
                        id: person.id,
                        ..Default::default()
                    })
                    .collect();
            }
            if activity.len() != core.people.len()
                || activity
                    .par_iter()
                    .zip(core.people.par_iter())
                    .any(|(row, person)| {
                        row.id != person.id
                            || row.alive_millis > elapsed
                            || u128::from(row.work_millis)
                                + u128::from(row.travel_millis)
                                + u128::from(row.rest_millis)
                                + u128::from(row.idle_millis)
                                > u128::from(row.alive_millis)
                    })
            {
                return Err("invalid saved fatigue activity".into());
            }
        } else if !activity.is_empty() {
            return Err("fatigue activity has no owner".into());
        }
        if let Some(owner) = &mut opinions {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner
                .validate(&people, core.physical.tick())
                .map_err(str::to_owned)?;
            owner.normalize_records();
        }
        if let Some(owner) = &knowledge {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            let now = game_economy_knowledge::StockTime::elapsed(
                core.physical.tick(), core.simulated_millis(), core.physical.tick_millis(),
            );
            game_economy_knowledge::validate(Some(owner), &people, core.physical.goods(), &view, now)?;
            if let Some(memory) = &owner.episodes {
                memory.validate_at(core.simulated_millis())?;
            }
        }
        if let Some(owner) = &food_search {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner
                .search
                .validate(&people, knowledge.as_ref(), core.travel.as_ref())?;
        }
        if let Some(claims) = &claims {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            claims.validate(&people, &view, core.physical.tick())?;
        }
        if let Some(owner) = &personality {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(&people).map_err(str::to_owned)?;
        }
        if let Some(social) = &mut social {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let tick = core.physical.tick();
            let now = core.simulated_millis();
            if social.elapsed.is_some_and(|clock| {
                !clock.valid_at(now)
                    || social.last_tick.is_some()
                    || social.owner.rules.interval != 1
            }) {
                return Err("invalid elapsed social clock".into());
            }
            let round = social.elapsed.map_or(tick, |clock| clock.completed);
            let last_round = social.elapsed.map_or(social.last_tick, |clock| {
                (clock.completed > 0).then_some(clock.completed)
            });
            if let Some(questions) = &social.stock_questions {
                let Some(observations) = knowledge.as_mut().filter(|_| social.elapsed.is_some()) else {
                    return Err("stock questions require personal knowledge and elapsed meetings".into());
                };
                observations.minds.par_sort_unstable_by_key(|row| row.person);
                let stocks = core.physical.stock_view(tick)?;
                let regions = stocks.regions().iter().copied().collect();
                questions.validate(&people, &regions, now).map_err(str::to_owned)?;
            }
            if let Some(inquiry) = &social.personal_inquiry
                && (social.elapsed.is_none() || !inquiry.validate(&people, now))
            {
                return Err("invalid personal inquiry for elapsed meetings".into());
            }
            let communication_time = social.communication_time(tick, now)?;
            let last_communication = social.elapsed.map_or(social.last_tick, |clock| {
                u64::try_from(clock.last_at()).ok().filter(|&at| at > 0)
            });
            social
                .owner
                .validate(&people, round)
                .map_err(str::to_owned)?;
            if let Some(wellbeing) = &mut social.wellbeing {
                if social.elapsed.is_none() {
                    return Err("wellbeing requires elapsed social encounters".into());
                }
                wellbeing.normalize(|person| people.contains(&person), now)?;
            }
            if let Some(language) = &social.language {
                language
                    .validate(&people, communication_time)
                    .map_err(str::to_owned)?;
                if let Some(profile) = language.rules.birth_learning
                    && family.as_ref().is_none_or(|family| {
                        !family.rules.enroll_births || family.traits.as_ref().is_none_or(|catalog| {
                            catalog.loci.binary_search_by_key(&profile.locus, |row| row.id).is_err()
                        })
                    })
                {
                    return Err("language birth learning requires an enrolled named family trait".into());
                }
            }
            if let Some(signals) = &social.signals {
                signals
                    .validate_at(&people, communication_time, Some(now))
                    .map_err(str::to_owned)?;
                let goods: HashSet<_> = core
                    .physical
                    .goods()
                    .par_iter()
                    .map(|good| good.id)
                    .collect();
                if signals.minds.par_iter().any(|mind| {
                    mind.gift_preferences
                        .iter()
                        .any(|preference| !goods.contains(&preference.good))
                        || mind
                            .learning_rules
                            .iter()
                            .any(|rule| !goods.contains(&rule.good))
                }) || signals
                    .learning_events
                    .par_iter()
                    .any(|event| !goods.contains(&event.good))
                {
                    return Err("unknown signal good".into());
                }
                if signals
                    .events
                    .par_iter()
                    .any(|event| Some(event.tick) != last_communication)
                {
                    return Err("invalid signal event time".into());
                }
            }
            if social
                .last_tick
                .is_some_and(|tick| tick == 0 || tick > core.physical.tick())
                || social
                    .owner
                    .events
                    .par_iter()
                    .any(|event| Some(event.tick) != last_round)
            {
                return Err("invalid social decision time".into());
            }
        }
        if let Some(health) = &health {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            health.owner.validate(&people, core.physical.tick())?;
            health.owner.validate_elapsed(core.simulated_millis())?;
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            if health
                .owner
                .treatments
                .par_iter()
                .any(|treatment| !goods.contains(&treatment.medicine))
                || health
                    .last_tick
                    .is_some_and(|tick| tick == 0 || tick > core.physical.tick())
            {
                return Err("invalid disease decision state".into());
            }
            game_economy_treatment::validate(
                &health.treatment,
                Some(&health.owner),
                &people,
                &goods,
            )?;
        }
        if let Some(owner) = &skills {
            owner.validate(&core)?;
        }
        if let Some(owner) = &mut giving {
            owner.normalize_food_requests();
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(
                &people,
                core.physical.goods(),
                core.physical.recipes(),
                core.physical.tick(),
                core.simulated_millis(),
            )?;
        }
        if !practice_work_asks.is_empty() {
            let Some(requests) = autowork.as_ref().and_then(|auto| auto.requests.as_ref()) else {
                return Err("practice work asks require work requests".into());
            };
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let recipes: HashSet<_> = core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| recipe.id)
                .collect();
            if giving
                .as_ref()
                .and_then(|owner| owner.practices.as_ref())
                .is_none()
                || practice_work_asks.par_iter().any(|ask| {
                    ask.id == 0
                        || ask.id >= requests.next_id
                        || !people.contains(&ask.requester)
                        || !people.contains(&ask.worker)
                        || ask.requester == ask.worker
                        || !recipes.contains(&ask.recipe)
                        || ask.created_at != core.physical.tick()
                        || ask.expires < ask.created_at
                })
                || practice_work_asks
                    .par_windows(2)
                    .any(|rows| rows[0].id >= rows[1].id)
            {
                return Err("invalid pending practice work asks".into());
            }
        }
        if practice_work_evidence != CorePracticeWorkEvidence::default() {
            if giving
                .as_ref()
                .and_then(|owner| owner.practices.as_ref())
                .is_none()
            {
                return Err("work evidence requires personal practices".into());
            }
            if practice_work_evidence.aid_reviewed_at.is_some_and(|when| {
                when > core.simulated_millis()
                    || giving.as_ref().is_none_or(|owner| owner.elapsed_aid_unit_millis.is_none())
            }) {
                return Err("invalid elapsed aid review date".into());
            }
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            if !practice_work_evidence.aid_gifts.is_empty()
                && (giving.as_ref().is_none_or(|owner| owner.elapsed_aid_unit_millis.is_none())
                    || practice_work_evidence.aid_gifts.par_windows(2).any(|rows| {
                        rows[0].sequence >= rows[1].sequence || rows[0].at_millis > rows[1].at_millis
                    })
                    || practice_work_evidence.aid_gifts.par_iter().any(|row| {
                        row.sequence == 0 || row.sequence > practice_work_evidence.aid_sequence
                            || row.at_millis > core.simulated_millis()
                            || row.gift.quantity == 0 || row.gift.giver == row.gift.recipient
                            || !people.contains(&row.gift.giver) || !people.contains(&row.gift.recipient)
                            || core.physical.goods().binary_search_by_key(&row.gift.good, |good| good.id)
                                .ok().is_none_or(|index| core.physical.goods()[index].food.is_none())
                    }))
            {
                return Err("invalid elapsed aid evidence".into());
            }
            let recipes: HashSet<_> = core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| recipe.id)
                .collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let elapsed = core.elapsed_millis().ok_or("no physical interval")?;
            let mut ordered_offsets: Vec<_> = practice_work_evidence
                .start_times
                .par_iter()
                .map(|&(_, _, offset, order)| (order, offset))
                .collect();
            ordered_offsets.par_extend(
                practice_work_evidence
                    .gifts
                    .par_iter()
                    .map(|&(_, _, _, _, offset, order)| (order, offset)),
            );
            ordered_offsets.par_sort_unstable_by_key(|row| row.0);
            let mut timed_jobs: Vec<_> = practice_work_evidence
                .start_times
                .par_iter()
                .map(|&(job, _, _, _)| job)
                .collect();
            timed_jobs.par_sort_unstable();
            let mut recorded_jobs: Vec<_> = practice_work_evidence
                .starts
                .par_iter()
                .map(|row| row.job)
                .collect();
            recorded_jobs.par_sort_unstable();
            let mut start_ids: Vec<_> = practice_work_evidence
                .starts
                .par_iter()
                .map(|row| row.request)
                .collect();
            start_ids.par_sort_unstable();
            if ordered_offsets
                .par_windows(2)
                .any(|rows| rows[0].1 > rows[1].1)
                || ordered_offsets
                    .par_iter()
                    .enumerate()
                    .any(|(index, &(order, _))| order != index as u64)
                || timed_jobs != recorded_jobs
                || timed_jobs.par_windows(2).any(|rows| rows[0] == rows[1])
                || practice_work_evidence
                    .start_times
                    .par_iter()
                    .any(|&(_, tick, offset, _)| {
                        tick != core.physical.tick()
                            || offset >= core.physical.tick_millis()
                            || offset > elapsed
                    })
                || start_ids.par_windows(2).any(|rows| rows[0] == rows[1])
                || practice_work_evidence.starts.par_iter().any(|row| {
                    row.request == 0
                        || row.job == 0
                        || row.requester == row.worker
                        || !people.contains(&row.requester)
                        || !people.contains(&row.worker)
                        || !recipes.contains(&row.recipe)
                })
                || practice_work_evidence
                    .finished
                    .par_windows(2)
                    .any(|rows| rows[0] >= rows[1])
                || practice_work_evidence
                    .failed
                    .par_windows(2)
                    .any(|rows| rows[0] >= rows[1])
                || practice_work_evidence
                    .finished
                    .par_iter()
                    .any(|id| *id == 0 || practice_work_evidence.failed.binary_search(id).is_ok())
                || practice_work_evidence.failed.par_iter().any(|id| *id == 0)
                || practice_work_evidence.gifts.par_iter().any(
                    |&(recipient, giver, good, quantity, offset, _)| {
                        recipient == giver
                            || !people.contains(&recipient)
                            || !people.contains(&giver)
                            || !goods.contains(&good)
                            || quantity == 0
                            || offset >= core.physical.tick_millis()
                            || offset > elapsed
                    },
                )
            {
                return Err("invalid pending work practice evidence".into());
            }
        }
        if let Some(owner) = &taking {
            if owner.policies.par_iter().any(|policy| policy.escalate) {
                return Err("taking escalation is not yet supported by the interval host".into());
            }
            if !owner.restitution.valid_at(core.simulated_millis()) {
                return Err("restitution refers to an event after the checkpoint".into());
            }
            if !owner.valid_inquiry_times(core.simulated_millis()) {
                return Err("inquiry refers to an event after the checkpoint".into());
            }
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(&people, &goods, core.physical.tick())?;
        }
        if let Some(owner) = &medical {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(
                &people,
                &goods,
                health.as_ref().map(|health| &health.owner),
                None,
                social.is_some(),
            )?;
        }
        if let Some(owner) = &agriculture {
            if owner.action_clock.and_then(|clock| clock.last_review_millis)
                .is_some_and(|at| u128::from(at) > core.simulated_millis())
            {
                return Err("cultivation review is in the future".into());
            }
            if owner.provenance.as_ref().is_some_and(|provenance| {
                provenance.plantings.par_iter().any(|record| {
                    record
                        .planted_at_millis
                        .is_some_and(|at| at > core.simulated_millis())
                })
            }) {
                return Err("crop planting is in the future".into());
            }
            if owner.growth_clock.is_some()
                && environment.as_ref().is_some_and(|owner| {
                    owner.season_unit_millis.is_none() && !owner.seasons.is_empty()
                })
            {
                return Err("elapsed crop growth requires an elapsed calendar".into());
            }
            let view = core.physical.view(core.physical.tick())?;
            owner.validate(&core.people, core.physical.goods(), &view)?;
            if let Some(genetics) = owner
                .provenance
                .as_ref()
                .and_then(|provenance| provenance.genetics.as_ref())
                && genetics.reproduction.is_some()
                && core.physical.next_batch().is_none_or(|next| {
                    genetics
                        .highest_batch()
                        .is_some_and(|highest| highest >= next)
                        || owner.provenance.as_ref().is_some_and(|provenance| {
                            provenance.plantings.par_iter().any(|record| {
                                record
                                    .seeds
                                    .iter()
                                    .any(|lot| lot.batch.is_some_and(|batch| batch >= next))
                            })
                        })
                })
            {
                return Err(
                    "seed reproduction requires a batch allocator above all retained lineages"
                        .into(),
                );
            }
        }
        if let Some(owner) = &irrigation {
            let agriculture = agriculture
                .as_ref()
                .ok_or("irrigation requires agriculture")?;
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(agriculture, &people, &goods, core.physical.tick())?;
        }
        if environment.is_some() {
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let view = core.physical.view(core.physical.tick())?;
            if let Some(owner) = &mut environment {
                owner.normalize_clothing(&goods, |id| {
                    core.people.binary_search_by_key(&id, |row| row.id).is_ok()
                })?;
            }
            if let Some(owner) = &environment {
                temperature::validate_garments(owner, tool_wear.as_ref(), core.simulated_millis())?;
            }
            if let Some(owner) = &mut environment
                && let Some(hearths) = &mut owner.hearths
            {
                let transport = local_transport.as_ref()
                    .filter(|transport| transport.walking.as_ref().and_then(|walking| walking.elapsed.as_ref()).is_some())
                    .ok_or("named hearths require elapsed local walking")?;
                if owner.thermal.is_none() {
                    return Err("hearths require thermal exposure".into());
                }
                let people = core.people.par_iter().map(|person| person.id).collect();
                let stores: HashSet<_> = transport.stores.par_iter().map(|store| store.id).collect();
                hearths.normalize();
                hearths.validate(&people, &goods, |store| stores.contains(&store))?;
            }
            crate::environment::validate(environment.as_ref(), &view, &goods)?;
            if environment.as_ref().and_then(|owner| owner.thermal.as_ref())
                .is_some_and(|thermal| thermal.strain.is_some())
                && fatigue.as_ref().and_then(|owner| owner.elapsed_view()).is_none()
            {
                return Err("thermal strain requires elapsed fatigue".into());
            }
            if let Some(hardiness) = environment.as_ref()
                .and_then(|owner| owner.thermal.as_ref())
                .and_then(|thermal| thermal.hardiness)
                && family.as_ref().and_then(|family| family.traits.as_ref())
                    .is_none_or(|catalog| catalog.loci.iter().all(|row| row.id != hardiness.locus))
            {
                return Err("unknown inherited thermal hardiness locus".into());
            }
            let now = core.simulated_millis();
            if let Some(owner) = &environment
                && let Some(active) = owner.seasonal_storage_at(now)
            {
                let stored = core
                    .physical
                    .ambient_storage_celsius()
                    .ok_or("seasonal storage requires an elapsed storage climate")?;
                if stored != active
                    && (now == 0 || owner.seasonal_storage_at(now - 1) != Some(stored))
                {
                    return Err(
                        "stored ambient temperature disagrees with the elapsed season".into(),
                    );
                }
            }
        }
        if let Some(owner) = &gathering {
            if owner.elapsed_renewal
                && environment.as_ref().is_some_and(|environment| {
                    environment.season_unit_millis.is_none() && !environment.seasons.is_empty()
                })
                && owner
                    .nodes
                    .par_iter()
                    .any(|node| node.seasonal && node.renewal_rate.is_some())
            {
                return Err("elapsed seasonal renewal requires an elapsed calendar".into());
            }
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let view = core.physical.view(core.physical.tick())?;
            owner.validate(&people, &goods, &view)?;
            owner.validate_wild_plants(core.simulated_millis(), core.physical.next_batch())?;
            if owner.wild_plants.is_some() && environment.as_ref().is_some_and(|calendar| {
                !calendar.seasons.is_empty() && calendar.season_unit_millis.is_none()
            }) {
                return Err("wild plant ecology requires an elapsed calendar".into());
            }
        }
        if let Some(owner) = &fauna {
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            let view = core.physical.view(core.physical.tick())?;
            let regions: HashSet<_> = view
                .regions().iter().copied().collect();
            owner
                .validate(
                    &regions,
                    &goods,
                    owner
                        .lifecycle_ordinal(core.simulated_millis(), core.physical.tick())
                        .map_err(str::to_owned)?,
                )
                .map_err(str::to_owned)?;
        }
        if let Some(owner) = &mut animal_feelings {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.normalize_and_validate(&people, fauna.as_ref())?;
        }
        if let Some(owner) = &dependent_care {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            game_economy_work::care::validate(
                owner,
                family.as_ref(),
                &people,
                core.physical.tick(),
            )?;
            if !owner.signal_responses.is_empty() {
                let signals = social.as_ref().and_then(|social| social.signals.as_ref())
                    .ok_or("care responses require a signal catalog")?;
                if owner.signal_responses.par_iter().any(|response| {
                    !signals.catalog.meanings.iter().any(|meaning| meaning.id == response.meaning)
                }) {
                    return Err("care response references an unknown signal meaning".into());
                }
            }
            let now = core.simulated_millis();
            if owner.events.par_iter().any(|row| row.signal.is_some_and(|signal| signal.noticed_at > now)) {
                return Err("care visit references a future signal".into());
            }
            if let Some(clock) = owner.elapsed {
                clock
                    .validate(core.simulated_millis())
                    .map_err(str::to_owned)?;
            }
        }
        if pending_vital_deaths
            .par_windows(2)
            .any(|rows| rows[0] >= rows[1])
            || pending_vital_deaths.par_iter().any(|id| {
                core.people
                    .binary_search_by_key(id, |person| person.id)
                    .ok()
                    .is_none_or(|index| {
                        core.people[index].health != 0 || core.people[index].immortal.is_some()
                    })
            })
        {
            return Err("invalid pending vital deaths".into());
        }
        if let Some(owner) = &mut family {
            let mut pending = pending_vital_deaths.clone();
            if let Some(conflict) = &personal_conflict {
                pending.extend_from_slice(&conflict.pending_deaths);
                pending.par_sort_unstable();
                pending.dedup();
            }
            if pending.par_iter().any(|id| {
                owner
                    .members
                    .binary_search_by_key(id, |member| member.id)
                    .ok()
                    .is_none_or(|index| !owner.members[index].alive)
            }) {
                return Err("invalid pending family deaths".into());
            }
            let mut staged_people = if pending.is_empty() {
                None
            } else {
                Some(core.people.clone())
            };
            if let Some(people) = &mut staged_people {
                people
                    .par_iter_mut()
                    .filter(|person| pending.binary_search(&person.id).is_ok())
                    .for_each(|person| person.health = 1);
            }
            game_economy_family::validate(
                owner,
                staged_people.as_deref().unwrap_or(&core.people),
                core.physical.tick(),
                core.rules.max_health,
            )?;
            if owner
                .members
                .par_windows(2)
                .any(|members| members[0].id > members[1].id)
            {
                owner.members.par_sort_unstable_by_key(|member| member.id);
            }
            if let Some(familiarity) = &mut owner.familiarity {
                let familiarity = std::sync::Arc::make_mut(familiarity);
                familiarity.normalize();
                familiarity.validate(
                    owner.rules.adult_age,
                    core.simulated_millis(),
                    |id| owner.members.binary_search_by_key(&id, |row| row.id).is_ok(),
                    |id| core.people.binary_search_by_key(&id, |row| row.id).is_ok(),
                )?;
            }
            if let Some(calendar) = &mut owner.elapsed_lifetimes {
                let now = core.simulated_millis();
                calendar.initialize(&owner.rules, &owner.members, now)?;
                calendar.validate(&owner.members, &pending, now)?;
            }
            owner.initialize_elapsed_gestation(core.simulated_millis())?;
        } else if !pending_vital_deaths.is_empty()
            || personal_conflict
                .as_ref()
                .is_some_and(|owner| !owner.pending_deaths.is_empty())
        {
            return Err("pending family deaths require a family owner".into());
        }
        if let Some(capabilities) = &work_capabilities {
            if capabilities.vigor_locus.is_some_and(|id| {
                family.as_ref().and_then(|family| family.traits.as_ref())
                    .is_none_or(|traits| traits.loci.binary_search_by_key(&id, |row| row.id).is_err())
            }) {
                return Err("work vigor requires a known family locus".into());
            }
            let recipes: Vec<_> = core
                .physical
                .recipes()
                .iter()
                .map(|recipe| recipe.id)
                .collect();
            capabilities.validate(&recipes).map_err(str::to_owned)?;
        }
        if let Some(owner) = &mut animal_handling {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(&people, fauna.as_ref(), core.physical.tick())?;
        }
        if let Some(owner) = &mut animal_restraints {
            owner.normalize_and_validate(&core.people, fauna.as_ref(), core.physical.tick())?;
        }
        if let Some(owner) = &mut animal_products {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(&people, &goods, fauna.as_ref(), core.physical.tick())?;
        }
        if let Some(owner) = &animal_care {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(&people, &goods, fauna.as_ref())?;
        }
        if let Some(owner) = &hunting {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate(&people, &goods, fauna.as_ref())?;
        }
        if let Some(owner) = &goals {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let recipes: HashSet<_> = core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| recipe.id)
                .collect();
            owner
                .validate(&people, &recipes, core.physical.tick())
                .map_err(str::to_owned)?;
            if let Some(investigation) = &owner.investigation {
                investigation
                    .validate_obstacles(core.physical.recipes(), core.simulated_millis())
                    .map_err(str::to_owned)?;
            }
        }
        if let Some(owner) = &mut hauling {
            owner.normalize_requests();
            let people: HashSet<_> = core.people.par_iter().map(|p| p.id).collect();
            let goods: HashSet<_> = core.physical.goods().par_iter().map(|g| g.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            owner.validate(&people, &goods, &view, core.travel.as_ref())?;
        }
        if let Some(owner) = &mut local_transport {
            if goals.is_none()
                && owner
                    .goal_fetchers
                    .iter()
                    .any(|preference| preference.enabled)
            {
                return Err("goal-directed carrying requires personal goals".into());
            }
            owner.normalize();
            let people: HashSet<_> = core.people.par_iter().map(|p| p.id).collect();
            let goods: HashSet<_> = core.physical.goods().par_iter().map(|g| g.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            owner.validate(&people, &goods, &view, core.physical.tick(), core.simulated_millis())?;
            if let Some(walking) = &owner.walking {
                if walking.elapsed.is_none() {
                    return Err("local walking requires an elapsed walking unit".into());
                }
                let regions: HashSet<_> = view
                    .regions().iter().copied().collect();
                walking.validate(&core.people, &owner.stores, &regions, core.physical.tick())?;
            }
            construction_storage::validate_stores(owner, sites.as_ref(), &core.physical)?;
        }
        if let Some(owner) = &mut writing {
            if !owner.compositions.is_empty()
                && social.as_ref().and_then(|owner| owner.language.as_ref())
                    .and_then(|language| language.writing.as_ref()).is_none()
            {
                return Err("authored compositions require personal writing forms".into());
            }
            if owner.pages.par_iter().any(|page| page.work.as_ref()
                .is_some_and(|work| work.created_at_millis > core.simulated_millis()))
            {
                return Err("written work is ahead of the simulation clock".into());
            }
            if (!owner.authors.is_empty()
                || owner.pages.par_iter().any(|page| page.claim.is_some()))
                && knowledge.is_none()
            {
                return Err("written claims require personal knowledge".into());
            }
            let people: HashSet<_> = core.people.par_iter().map(|p| p.id).collect();
            let goods: HashSet<_> = core.physical.goods().par_iter().map(|g| g.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            let regions: HashSet<_> = view
                .regions().iter().copied().collect();
            owner.normalize_and_validate(&people, &goods, &regions, &core.physical.snapshot())?;
        }
        if let Some(owner) = &market {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner.validate_elapsed(&people, &goods, core.physical.tick(), core.simulated_millis())?;
        }
        if let Some(owner) = &shared_work {
            owner.validate(&core, sites.as_ref())?;
        }
        if let Some(owner) = &dreams {
            if goals.is_none() {
                return Err("aspirations require personal goals".into());
            }
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let recipes: HashSet<_> = core
                .physical
                .recipes()
                .par_iter()
                .map(|recipe| recipe.id)
                .collect();
            owner
                .validate(&people, &recipes, core.physical.tick())
                .map_err(str::to_owned)?;
        }
        if let Some(owner) = &mut agreements {
            owner
                .instant(core.simulated_millis(), core.physical.tick())
                .map_err(str::to_owned)?;
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            let goods: HashSet<_> = core
                .physical
                .goods()
                .par_iter()
                .map(|good| good.id)
                .collect();
            owner
                .validate(&people, &goods, core.physical.tick())
                .map_err(str::to_owned)?;
            if owner.contracts.par_windows(2).any(|pair| pair[0].id > pair[1].id) {
                owner.contracts.par_sort_unstable_by_key(|row| row.id);
            }
            if let Some(lending) = &owner.lending {
                if owner.time_unit_millis.is_none() {
                    return Err("personal lending requires elapsed agreements".into());
                }
                let now = owner.instant(core.simulated_millis(), core.physical.tick())?.now;
                lending.validate(&people, &goods, now)?;
                lending.endorsements.validate(&people, &goods, &owner.contracts, now)?;
            }
        }
        if let Some(owner) = &pastimes {
            let people = core.people.par_iter().map(|row| row.id).collect();
            let goods = core.physical.goods().par_iter().map(|row| row.id).collect();
            let regions = core.physical.stock_view(core.physical.tick())?.regions().iter().copied().collect();
            owner.validate(&people, &regions, &goods, core.simulated_millis())?;
        }
        if let Some(owner) = &mut purpose {
            let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
            owner.validate(&people)?;
            if owner
                .owner
                .people
                .par_windows(2)
                .any(|rows| rows[0].person > rows[1].person)
            {
                owner
                    .owner
                    .people
                    .par_sort_unstable_by_key(|row| row.person);
            }
        }
        if !goal_setbacks.is_empty()
            && (goals.is_none()
                || goal_setbacks.par_windows(2).any(|rows| rows[0] >= rows[1])
                || goal_setbacks.par_iter().any(|&(person, recipe)| {
                    core.people
                        .binary_search_by_key(&person, |row| row.id)
                        .is_err()
                        || core
                            .physical
                            .recipes()
                            .binary_search_by_key(&recipe, |row| row.id)
                            .is_err()
                }))
        {
            return Err("invalid pending goal setbacks".into());
        }
        if let Some(rules) = &recovery {
            rules.validate_elapsed(core.simulated_millis(), &core.people)?;
        }
        if let Some(owner) = &mut sites {
            owner.validate(&core)?;
            if let Some(maintenance) = &mut owner.maintenance {
                maintenance.enroll(&owner.facilities);
            }
        }
        tactical_sites::validate_targets(
            personal_conflict
                .as_ref()
                .and_then(|owner| owner.tactical.as_ref()),
            sites.as_ref(),
        )?;
        if let Some(state) = personal_conflict
            .as_ref()
            .and_then(|owner| owner.confinement.as_ref())
        {
            let sites = &sites
                .as_ref()
                .ok_or("confinement requires physical sites")?
                .facilities;
            state.validate(
                &core,
                sites,
                local_transport
                    .as_ref()
                    .and_then(|owner| owner.walking.as_ref()),
            )?;
        }
        if let Some(owner) = &mut construction {
            if owner.maintenance.is_some() {
                return Err("interval maintenance belongs with the physical sites".into());
            }
            if owner.blueprints.par_iter().any(|row| row.storage.is_some())
                && (core.physical.elapsed_expiry_time().is_none()
                    || core.physical.ambient_storage_celsius().is_none())
            {
                return Err("cooled construction requires elapsed storage and a climate".into());
            }
            owner.normalize();
            let facilities = &sites
                .as_ref()
                .ok_or("construction requires work sites")?
                .facilities;
            let people: HashSet<_> = core.people.par_iter().map(|p| p.id).collect();
            let goods: HashSet<_> = core.physical.goods().par_iter().map(|g| g.id).collect();
            let view = core.physical.view(core.physical.tick())?;
            owner.validate(&people, &goods, facilities, &view, core.physical.tick())?;
        }
        if let Some(owner) = &campaign {
            let now =
                u64::try_from(core.simulated_millis()).map_err(|_| "campaign time overflow")?;
            owner.validate(
                family.as_ref().ok_or("campaign requires family")?,
                &core.people,
                now,
            )?;
            if let Some(current) = owner.current()
                && let Ok(index) = core
                    .people
                    .binary_search_by_key(&current, |person| person.id)
            {
                core.people[index].controlled = owner.controlled() == Some(current);
            }
        }
        if let Some(schedule) = &schedule {
            schedule.validate(&core)?;
        }
        let renewable_resource_slots = gathering.as_ref()
            .map_or_else(Vec::new, crate::Gathering::renewal_slots);
        let skill_rates = skills.as_ref().map(|owner| owner.owner.index());
        let skill_practice_recipes = skills
            .as_ref()
            .map_or_else(HashSet::new, CoreSkills::practice_recipes);
        let construction_clock = construction.as_ref().map(|owner| {
            game_economy_building::projects::Clock::compile(&owner.projects, core.simulated_millis())
        }).transpose()?.unwrap_or_default();
        let local_goal_search_expiries =
            goal_transport::search_expiries(local_transport.as_ref(), core.simulated_millis())?;
        Ok(Self {
            core,
            mechanics,
            personal_conflict,
            expeditions,
            campaign,
            autowork,
            tool_wear,
            tool_requirements,
            paused_work_rates,
            voluntarily_paused_work,
            pending_vital_deaths,
            fatigue,
            activity,
            goal_setbacks,
            food_search,
            claims,
            social,
            personality,
            knowledge,
            health,
            medical,
            giving,
            practice_work_asks,
            practice_work_evidence,
            skills,
            taking,
            agriculture,
            irrigation,
            environment,
            recovery,
            purpose,
            pastimes,
            gathering,
            renewable_resource_slots,
            fauna,
            hunting,
            animal_feelings,
            animal_care,
            animal_products,
            animal_restraints,
            animal_handling,
            family,
            work_capabilities,
            dependent_care,
            skill_rates,
            skill_practice_recipes,
            personality_refusal_round: None,
            personality_refusals: Vec::new(),
            work_checked_revision: None,
            work_checked_blocked: Vec::new(),
            opinions,
            goals,
            dreams,
            shared_work,
            market,
            writing,
            local_transport,
            local_goal_search_expiries,
            construction,
            construction_clock,
            hauling,
            agreement_deadlines: agreements
                .as_ref()
                .filter(|owner| owner.time_unit_millis.is_some())
                .map(game_agreements::runtime::Runtime::compile),
            agreements,
            sites,
            schedule,
        })
    }
    /// Extract recorded opinion-change events for archival by the caller.
    /// Directed opinions and the rules used for future decisions are unchanged.
    pub fn take_opinion_events(&mut self) -> Vec<game_opinions::Event> {
        self.opinions
            .as_mut()
            .map_or_else(Vec::new, |owner| std::mem::take(&mut owner.events))
    }

    /// Borrow only the latest history inputs; callers may stream them before
    /// advancing again, without materializing a full checkpoint every tick.
    pub fn history_view(&self) -> CoreHistoryView<'_> {
        let social = self.social.as_ref();
        let language = social.and_then(|owner| owner.language.as_ref());
        let signals = social.and_then(|owner| owner.signals.as_ref());
        CoreHistoryView {
            tick: self.core.physical.tick(),
            elapsed_social: social.is_some_and(|owner| owner.elapsed.is_some()),
            signal_learning_time: social
                .and_then(|owner| {
                    owner
                        .communication_time(self.core.physical.tick(), self.core.simulated_millis())
                        .ok()
                })
                .unwrap_or(self.core.physical.tick()),
            practices: self
                .giving
                .as_ref()
                .and_then(|owner| owner.practices.as_ref()),
            language_events: language.map_or(&[], |owner| owner.events.as_slice()),
            signal_events: signals.map_or(&[], |owner| owner.events.as_slice()),
            signal_learning: signals.map_or(&[], |owner| owner.learning_events.as_slice()),
            recipe_learning: self
                .skills
                .as_ref()
                .and_then(|skills| skills.owner.recipe_knowledge.as_ref())
                .map_or(&[], |knowledge| knowledge.events.as_slice()),
            family_events: self
                .family
                .as_ref()
                .map_or(&[], |owner| owner.events.as_slice()),
            animals: self
                .fauna
                .as_ref()
                .map_or(&[], |owner| owner.animals.as_slice()),
            animal_deaths: self
                .fauna
                .as_ref()
                .map_or(&[], |owner| owner.recent_deaths.as_slice()),
        }
    }

    pub fn snapshot(&self) -> CoreHostSnapshot {
        CoreHostSnapshot {
            core: self.core.snapshot(),
            mechanics: self.mechanics.as_ref().map(mechanics::Runtime::snapshot),
            personal_conflict: self.personal_conflict.clone(),
            expeditions: self.expeditions.clone(),
            campaign: self.campaign.clone(),
            autowork: self.autowork.clone(),
            tool_wear: self.tool_wear.clone(),
            tool_requirements: self.tool_requirements.clone(),
            paused_work_rates: self.paused_work_rates.clone(),
            voluntarily_paused_work: self.voluntarily_paused_work.clone(),
            pending_vital_deaths: self.pending_vital_deaths.clone(),
            fatigue: self.fatigue.clone(),
            activity: self.activity.clone(),
            goal_setbacks: self.goal_setbacks.clone(),
            food_search: self.food_search.clone(),
            claims: self.claims.clone(),
            social: self.social.clone(),
            personality: self.personality.clone(),
            knowledge: self.knowledge.clone(),
            health: self.health.clone(),
            medical: self.medical.clone(),
            giving: self.giving.clone(),
            practice_work_asks: self.practice_work_asks.clone(),
            practice_work_evidence: self.practice_work_evidence.clone(),
            skills: self.skills.clone(),
            taking: self.taking.clone(),
            agriculture: self.agriculture.clone(),
            irrigation: self.irrigation.clone(),
            environment: self.environment.clone(),
            recovery: self.recovery.clone(),
            purpose: self.purpose.clone(),
            pastimes: self.pastimes.clone(),
            gathering: self.gathering.clone(),
            fauna: self.fauna.clone(),
            hunting: self.hunting.clone(),
            animal_feelings: self.animal_feelings.clone(),
            animal_care: self.animal_care.clone(),
            animal_products: self.animal_products.clone(),
            animal_restraints: self.animal_restraints.clone(),
            animal_handling: self.animal_handling.clone(),
            family: self.family.clone(),
            work_capabilities: self.work_capabilities.clone(),
            dependent_care: self.dependent_care.clone(),
            opinions: self.opinions.clone(),
            goals: self.goals.clone(),
            dreams: self.dreams.clone(),
            shared_work: self.shared_work.clone(),
            market: self.market.clone(),
            writing: self.writing.clone(),
            local_transport: self.local_transport.clone(),
            construction: self.construction.clone(),
            hauling: self.hauling.clone(),
            agreements: self.agreements.clone(),
            sites: self.sites.clone(),
            schedule: self.schedule.clone(),
        }
    }
    pub fn core(&self) -> &CoreInterval {
        &self.core
    }
    pub fn progress(&mut self, millis: u64) -> Result<u64, String> {
        if self.schedule.is_some() {
            return Err("use scheduled advancement while a schedule is active".into());
        }
        if self
            .core
            .elapsed_millis()
            .is_some_and(|offset| offset < self.core.physical.tick_millis())
        {
            self.sync_work_rates(&[])?;
        }
        if self.next_local_goal_search_expiry() == Some(0) {
            self.expire_local_goal_searches();
        }
        if self.next_succession_expiry() == Some(0)
            && self
                .core
                .elapsed_millis()
                .is_some_and(|offset| offset < self.core.physical.tick_millis())
        {
            self.expire_succession_vacancies()?;
        }
        let millis = [
            self.next_local_goal_search_expiry(),
            self.next_succession_expiry(),
        ]
        .into_iter()
        .flatten()
        .fold(millis, u64::min);
        let progress = self
            .progress_with_activity(millis, &[], None, None, false)?
            .millis;
        if self.next_succession_expiry() == Some(0)
            && self
                .core
                .elapsed_millis()
                .is_some_and(|offset| offset < self.core.physical.tick_millis())
        {
            self.expire_succession_vacancies()?;
        }
        if self.next_local_goal_search_expiry() == Some(0) {
            self.expire_local_goal_searches();
        }
        Ok(progress)
    }
    pub fn next_deadline(&mut self, hunger: Option<u32>) -> Result<CoreDeadline, String> {
        if self
            .core
            .elapsed_millis()
            .is_some_and(|offset| offset < self.core.physical.tick_millis())
        {
            self.sync_work_rates(&[])?;
        }
        Ok(self.host_deadline(hunger)?.deadline)
    }

    fn host_deadline(&self, hunger: Option<u32>) -> Result<PreparedDeadline, String> {
        let mut deadline = self.core.next_deadline(hunger)?;
        let recovery = self.next_ordinary_recovery();
        let exposure = self.next_environment_exposure();
        let natural_death = self
            .next_natural_death()
            .and_then(|after| u64::try_from(after).ok());
        let purpose = self.next_purpose();
        let delivery = self
            .next_delivery()
            .and_then(|after| u64::try_from(after).ok());
        let conception = self
            .next_conception()
            .and_then(|after| u64::try_from(after).ok());
        let dry_field = self.next_dry_field();
        let disease = self.next_disease_deadline();
        let local_arrival = self.next_local_arrival();
        let local_goal_search_expiry = self.next_local_goal_search_expiry();
        let expedition = self.next_expedition_deadline();
        let tactical = self.next_tactical_deadline();
        let wounds = self.next_wound_deadline();
        let invocation = self.next_invocation_deadline();
        let care = self.next_elapsed_care();
        let fauna = self.next_fauna_lifecycle();
        let wild_plants = self.next_wild_plant_cycle();
        let social = self.next_social_encounter();
        let storage_temperature = self.next_storage_temperature();
        let fear_relaxation = self.next_fear_relaxation();
        let agreement_expiry = self.next_agreement_expiry();
        let work_request_expiry = self.next_work_request_expiry();
        let succession_expiry = self.next_succession_expiry();
        let hauling_request_expiry = self.next_hauling_request_expiry();
        let food_request_expiry = self.next_elapsed_food_request_expiry();
        let farm_request_expiry = self.next_farm_request_expiry();
        let pastime = self.next_pastime_finish();
        let mechanical_trial = self.next_mechanical_trial();
        let construction_project = self.next_construction_project();
        let first = [
            recovery,
            exposure,
            natural_death,
            purpose,
            delivery,
            conception,
            dry_field,
            disease,
            local_arrival,
            local_goal_search_expiry,
            expedition,
            tactical,
            wounds,
            invocation,
            care,
            fauna,
            wild_plants,
            social,
            storage_temperature,
            fear_relaxation,
            agreement_expiry,
            work_request_expiry,
            succession_expiry,
            hauling_request_expiry,
            food_request_expiry,
            farm_request_expiry,
            pastime,
            mechanical_trial,
            construction_project,
        ]
        .into_iter()
        .flatten()
        .min();
        if let Some(after_millis) = first {
            if after_millis < deadline.after_millis {
                deadline = CoreDeadline {
                    after_millis,
                    quantum: false,
                    expiry: false,
                    work: false,
                    arrival: false,
                    hunger: false,
                    death: natural_death == Some(after_millis),
                    nutrition: false,
                    food_health: false,
                    purpose: purpose == Some(after_millis),
                    delivery: delivery == Some(after_millis),
                    conception: conception == Some(after_millis),
                    dry_field: dry_field == Some(after_millis),
                    disease: disease == Some(after_millis),
                    local_arrival: local_arrival == Some(after_millis),
                    local_goal_search_expiry: local_goal_search_expiry == Some(after_millis),
                    expedition: expedition == Some(after_millis),
                    tactical: tactical == Some(after_millis),
                    wounds: wounds == Some(after_millis),
                    invocation: invocation == Some(after_millis),
                    care: care == Some(after_millis),
                    fauna: fauna == Some(after_millis),
                    wild_plants: wild_plants == Some(after_millis),
                    social: social == Some(after_millis),
                    storage_temperature: storage_temperature == Some(after_millis),
                    fear_relaxation: fear_relaxation == Some(after_millis),
                    agreement_expiry: agreement_expiry == Some(after_millis),
                    work_request_expiry: work_request_expiry == Some(after_millis),
                    succession_expiry: succession_expiry == Some(after_millis),
                    hauling_request_expiry: hauling_request_expiry == Some(after_millis),
                    food_request_expiry: food_request_expiry == Some(after_millis),
                    farm_request_expiry: farm_request_expiry == Some(after_millis),
                    pastime: pastime == Some(after_millis),
                    mechanical_trial: mechanical_trial == Some(after_millis),
                    construction_project: construction_project == Some(after_millis),
                    recovery: recovery == Some(after_millis),
                    exposure: exposure == Some(after_millis),
                };
            } else if after_millis == deadline.after_millis {
                deadline.death |= natural_death == Some(after_millis);
                deadline.recovery |= recovery == Some(after_millis);
                deadline.exposure = exposure == Some(after_millis);
                deadline.purpose = purpose == Some(after_millis);
                deadline.delivery = delivery == Some(after_millis);
                deadline.conception = conception == Some(after_millis);
                deadline.dry_field = dry_field == Some(after_millis);
                deadline.disease = disease == Some(after_millis);
                deadline.local_arrival = local_arrival == Some(after_millis);
                deadline.local_goal_search_expiry = local_goal_search_expiry == Some(after_millis);
                deadline.expedition = expedition == Some(after_millis);
                deadline.tactical = tactical == Some(after_millis);
                deadline.wounds = wounds == Some(after_millis);
                deadline.invocation = invocation == Some(after_millis);
                deadline.care = care == Some(after_millis);
                deadline.fauna = fauna == Some(after_millis);
                deadline.wild_plants = wild_plants == Some(after_millis);
                deadline.social = social == Some(after_millis);
                deadline.storage_temperature = storage_temperature == Some(after_millis);
                deadline.fear_relaxation = fear_relaxation == Some(after_millis);
                deadline.agreement_expiry = agreement_expiry == Some(after_millis);
                deadline.work_request_expiry = work_request_expiry == Some(after_millis);
                deadline.succession_expiry = succession_expiry == Some(after_millis);
                deadline.hauling_request_expiry = hauling_request_expiry == Some(after_millis);
                deadline.food_request_expiry = food_request_expiry == Some(after_millis);
                deadline.farm_request_expiry = farm_request_expiry == Some(after_millis);
                deadline.pastime = pastime == Some(after_millis);
                deadline.mechanical_trial = mechanical_trial == Some(after_millis);
                deadline.construction_project = construction_project == Some(after_millis);
            }
        }
        Ok(PreparedDeadline {
            ordinary_recovery: recovery == Some(deadline.after_millis),
            natural_death: natural_death == Some(deadline.after_millis),
            deadline,
        })
    }

    fn next_fear_relaxation(&self) -> Option<u64> {
        self.opinions
            .as_ref()?
            .next_fear_relaxation(self.core.simulated_millis())
    }

    fn next_ordinary_recovery(&self) -> Option<u64> {
        self.recovery
            .as_ref()?
            .next_elapsed(self.core.simulated_millis())
    }

    fn next_environment_exposure(&self) -> Option<u64> {
        self.environment
            .as_ref()?
            .next_exposure(self.core.simulated_millis())
    }
    pub fn publish_arrivals(&mut self) -> Result<Option<CoreArrivals>, String> {
        self.core.publish_arrivals()
    }
    /// Start journeys selected by the enclosing decision owner.
    pub fn depart(
        &mut self,
        requests: &[travel::Departure],
        occupied: &[u64],
    ) -> Result<Vec<travel::DepartureOutcome>, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        let project_blocked = self.construction_clock.next().map(|_| {
            let mut blocked = occupied.to_vec();
            blocked.extend(self.construction_clock.people());
            blocked.par_sort_unstable();
            blocked.dedup();
            blocked
        });
        let occupied = project_blocked.as_deref().unwrap_or(occupied);
        let stock_blocked = self.block_away_from_stock(occupied);
        let occupied = stock_blocked.as_deref().unwrap_or(occupied);
        let blocked = self.blocked_with_rest(occupied);
        let outcomes = self.core.depart(
            tick,
            offset,
            requests,
            blocked.as_deref().unwrap_or(occupied),
        )?;
        self.finish_regional_departures(&outcomes);
        self.work_checked_revision = None;
        Ok(outcomes)
    }

    fn finish_regional_departures(&mut self, outcomes: &[travel::DepartureOutcome]) {
        if self.walking().is_some() || self.core.travel.as_ref().is_some_and(|owner| owner.pace.is_some()) {
            let departed: Vec<_> = outcomes
                .par_iter()
                .filter_map(|outcome| outcome.departed.then_some(outcome.person))
                .collect();
            self.apply_regional_departure_pace(&departed);
            if self.walking().is_some() {
                self.clear_local_positions(&departed);
            }
        }
    }

    fn apply_regional_departure_pace(&mut self, departed: &[u64]) {
        let Some(owner) = &mut self.core.travel else {
            return;
        };
        let Some(pace) = owner.pace else {
            return;
        };
        let unit = owner.travel_unit_millis.and_then(std::num::NonZeroU64::new)
            .expect("validated unit for personal travel pace");
        let people = &self.core.people;
        let physical = &self.core.physical;
        let maximum_health = self.core.rules.max_health;
        let durations: Vec<_> = departed.par_iter().map(|&person| {
            let index = people.binary_search_by_key(&person, |row| row.id)
                .expect("accepted traveler is present");
            let health = people[index].health;
            let load = physical.custody(game_lots::Place::Person(person))
                .map_or((0, 0), |holder| (holder.used, holder.capacity));
            (person, pace.duration(unit, load, (health, maximum_health)))
        }).collect();
        owner.apply_departure_pace(&durations);
    }

    /// Let each eligible person pursue their own configured destination.
    pub fn depart_autonomously(
        &mut self,
        occupied: &[u64],
    ) -> Result<Vec<travel::DepartureOutcome>, String> {
        if occupied.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(travel) = &self.core.travel else {
            return Ok(Vec::new());
        };
        if travel.destinations.is_empty() {
            return Ok(Vec::new());
        }
        let occupied_rest = self.blocked_with_rest(occupied);
        let occupied = occupied_rest.as_deref().unwrap_or(occupied);
        let mut busy = occupied.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working)
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let mut routes: Vec<_> = travel
            .routes
            .par_iter()
            .map(|r| (r.source, r.destination))
            .collect();
        routes.par_sort_unstable();
        let mut requests: Vec<_> = travel
            .destinations
            .par_iter()
            .filter_map(|choice| {
                if !choice.enabled || busy.binary_search(&choice.person).is_ok() {
                    return None;
                }
                let person = self
                    .core
                    .people
                    .binary_search_by_key(&choice.person, |p| p.id)
                    .ok()
                    .map(|i| &self.core.people[i])?;
                let source = person.region?;
                (person.health > 0
                    && !person.controlled
                    && self.regional_stock_reachable(person.id, source)
                    && routes.binary_search(&(source, choice.destination)).is_ok())
                .then_some(travel::Departure {
                    person: choice.person,
                    destination: choice.destination,
                })
            })
            .collect();
        requests.par_sort_unstable_by_key(|choice| choice.person);
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        self.depart(&requests, occupied)
    }
    pub fn defer_work(&mut self, tick: u64, offset: u64, jobs: &[u64]) -> Result<(), String> {
        self.core.defer_work(tick, offset, jobs)
    }
    /// Admit actions selected by an enclosing owner, including work motivated
    /// by pressure rather than willingness. Physical eligibility still applies.
    pub fn start_chosen_work(
        &mut self,
        requests: &[(game_production_model::Start, u64)],
    ) -> Result<Vec<(u64, bool)>, String> {
        let helpers = self.assisting_people();
        if requests
            .par_iter()
            .any(|(start, _)| helpers.binary_search(&start.worker).is_ok())
        {
            return Err("an assisting person cannot start other work".into());
        }
        self.start_with_sites_hunger_limit(requests, u32::MAX, true, None)
    }
    /// A worker may independently stop work; inputs return at the boundary.
    pub fn abandon_work(&mut self, requests: &[(u64, u64)]) -> Result<(), String> {
        self.abandon_work_with_exposure(requests, None)
    }

    fn abandon_work_with_exposure(
        &mut self,
        requests: &[(u64, u64)],
        exposure: Option<game_lot_runtime::StorageExposureDraft>,
    ) -> Result<(), String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if requests.is_empty() && exposure.is_some() {
            self.core.abandon_work_with_exposure(tick, offset, requests, exposure)?;
            self.work_checked_revision = None;
            return Ok(());
        }
        let stopped: Vec<_> = requests.par_iter().map(|&(job, _)| (job, false)).collect();
        let next = self.stage_request_resolution(&stopped, tick, &self.core.people, false);
        let mut ended: Vec<_> = requests.par_iter().map(|&(job, _)| job).collect();
        ended.par_sort_unstable();
        let sites = self.stage_sites(&[], &ended, false);
        self.core.abandon_work_with_exposure(tick, offset, requests, exposure)?;
        self.finished_shared_jobs(&ended, &[]);
        self.prune_successions();
        self.record_early_work_outcomes(&[], &ended);
        self.paused_work_rates
            .retain(|row| ended.binary_search(&row.0).is_err());
        self.voluntarily_paused_work
            .retain(|job| ended.binary_search(job).is_err());
        self.work_checked_revision = None;
        self.publish_request_resolution(next);
        if let Some(sites) = sites {
            self.sites = Some(sites);
        }
        Ok(())
    }
    /// Physical transfers do not imply any social consent or ownership rule.
    pub fn transfer_goods(
        &mut self,
        actions: &[game_lots::Transaction],
    ) -> Result<game_lot_runtime::PhysicalOutcomes, String> {
        use game_lots::Place;
        if (self.walking().is_some() || self.confinement().is_some())
            && actions.par_iter().any(|action| {
                action
                    .movements
                    .iter()
                    .any(|movement| match (movement.from, movement.to) {
                        (Place::Person(a), Some(Place::Person(b))) => {
                            !self.same_local_endpoint(a, b)
                        }
                        (Place::Stock { region, .. }, Some(Place::Person(person)))
                        | (Place::Person(person), Some(Place::Stock { region, .. })) => {
                            !self.regional_stock_reachable(person, region)
                        }
                        _ => false,
                    })
            })
        {
            return Err("transfer source or recipient is outside physical reach".into());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        self.core.transfer_goods(tick, offset, actions)
    }

    fn stage_tools(
        &self,
        items: &[game_lot_runtime::ProducedItem],
        next: Option<u64>,
        updates: &[(u64, Option<game_lots::Place>)],
    ) -> Result<Option<ToolWear>, String> {
        let page_updates = self
            .writing
            .as_ref()
            .filter(|owner| {
                updates.par_iter().any(|(id, _)| {
                    owner
                        .pages
                        .binary_search_by_key(id, |page| page.item)
                        .is_ok()
                })
            })
            .map(|owner| {
                updates
                    .par_iter()
                    .filter(|(id, _)| {
                        owner
                            .pages
                            .binary_search_by_key(id, |page| page.item)
                            .is_err()
                    })
                    .copied()
                    .collect::<Vec<_>>()
            });
        let updates = page_updates.as_deref().unwrap_or(updates);
        // Mechanics tracks part condition by identity; custody changes stay in
        // the lot owner. A part also tracked as a tool still reaches that owner.
        let mechanical_updates = self
            .mechanics
            .as_ref()
            .filter(|mechanics| updates.par_iter().any(|(id, _)| mechanics.tracks_part(*id)))
            .map(|mechanics| {
                updates
                    .par_iter()
                    .filter(|(id, _)| {
                        !mechanics.tracks_part(*id)
                            || self.tool_wear.as_ref().is_some_and(|tools| {
                                tools
                                    .conditions
                                    .binary_search_by_key(id, |condition| condition.item)
                                    .is_ok()
                            })
                    })
                    .copied()
                    .collect::<Vec<_>>()
            });
        let updates = mechanical_updates.as_deref().unwrap_or(updates);
        let Some(owner) = &self.tool_wear else {
            if !updates.is_empty() || !items.is_empty() {
                return Err("identified changes require an item owner".into());
            }
            return Ok(None);
        };
        if items.is_empty() && updates.is_empty() && next.is_none_or(|id| id == owner.next_item) {
            return Ok(None);
        }
        if updates.par_iter().any(|(id, place)| {
            place.is_none()
                && owner
                    .conditions
                    .binary_search_by_key(id, |row| row.item)
                    .is_err()
        }) {
            return Err("identified removal has no tool owner".into());
        }
        Ok(Some(owner.stage_identified_outputs(
            items,
            next.unwrap_or(owner.next_item),
            updates,
        )?))
    }
    fn stage_written_page_removals(
        &self,
        updates: &[(u64, Option<game_lots::Place>)],
    ) -> Option<crate::Writing> {
        let owner = self.writing.as_ref()?;
        if !updates.par_iter().any(|(id, place)| {
            place.is_none()
                && owner
                    .pages
                    .binary_search_by_key(id, |page| page.item)
                    .is_ok()
        }) {
            return None;
        }
        let mut next = owner.clone();
        next.retire(updates);
        Some(next)
    }
    /// Publish completed work and its staged tool conditions.
    pub fn publish_early_work(
        &mut self,
    ) -> Result<Option<game_lot_runtime::EarlyWorkEvents>, String> {
        let goods: Vec<_> = self.tool_wear.as_ref().map_or_else(Vec::new, |owner| {
            owner.rules.iter().map(|rule| rule.good).collect()
        });
        let config = self
            .tool_wear
            .as_ref()
            .map(|owner| game_lot_runtime::IdentifiedProduction {
                goods: &goods,
                next_item: owner.next_item,
            });
        let Some(draft) = self.core.prepare_early_work(config)? else {
            return Ok(None);
        };
        let purpose_progress = self.stage_purpose_progress(&draft.events().finished);
        let skill_completions = self.plan_skill_completions(&draft.events().finished);
        let tools = self.stage_tools(
            draft.produced_items(),
            draft.next_produced_item(),
            draft.item_updates(),
        )?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        let mut outcomes: Vec<_> = draft
            .events()
            .finished
            .par_iter()
            .map(|&job| (job, true))
            .collect();
        outcomes.par_extend(
            draft
                .events()
                .interrupted
                .par_iter()
                .map(|&job| (job, false)),
        );
        let requests =
            self.stage_request_resolution(&outcomes, draft.events().tick, &self.core.people, false);
        let mut ended: Vec<_> = outcomes.par_iter().map(|&(job, _)| job).collect();
        ended.par_sort_unstable();
        let sites = self.stage_sites(&draft.events().finished, &ended, false);
        let goals = self.stage_goals(
            &draft.events().finished,
            draft.events().tick,
            &self.core.people,
            false,
        )?;
        let dreams = self.stage_aspiration_observations(
            requests.as_ref(),
            &self.core.people,
            draft.events().tick,
        );

        self.core.validate_early_work(&draft)?;
        let events = self.core.commit_early_work(draft)?;
        self.finished_shared_jobs(&ended, &events.finished);
        self.prune_successions();
        self.remember_skill_completions(skill_completions);
        self.record_early_work_outcomes(&events.finished, &events.interrupted);
        if let Some(progress) = purpose_progress {
            self.purpose.as_mut().expect("purpose owner").progress = progress;
        }
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        self.publish_request_resolution(requests);
        if let Some(dreams) = dreams {
            self.dreams = Some(dreams);
        }
        if let Some(sites) = sites {
            self.sites = Some(sites);
        }
        if let Some(goals) = goals {
            self.goals = Some(goals);
        }
        Ok(Some(events))
    }
    /// Stage and commit carried meals selected by individuals. Active workers
    /// and the host-provided occupied people are excluded.
    pub fn eat_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<game_lot_diet::Meal>, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let mut busy = occupied.as_deref().unwrap_or(blocked).to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working)
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let Some((meals, draft)) = self.core.prepare_autonomous_meals(&busy)? else {
            return Ok(Vec::new());
        };
        let tools = self.stage_tools(&[], None, draft.item_updates())?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        self.core.validate_meals(&draft)?;
        self.core.commit_meals(draft)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        Ok(meals)
    }
    /// Commit only the meals already selected by individuals.
    fn eat_selected(
        &mut self,
        selected: &[(game_lot_diet::Meal, game_lots::Movement)],
    ) -> Result<Vec<game_lots::TransactionOutcome>, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if selected
            .par_windows(2)
            .any(|rows| rows[0].0.person >= rows[1].0.person)
        {
            return Err("selected meals must be ordered by person".into());
        }
        let meals: Vec<_> = selected.par_iter().map(|(meal, _)| *meal).collect();
        let source = |meal: &game_lot_diet::Meal| {
            let index = selected
                .binary_search_by_key(&meal.person, |row| row.0.person)
                .expect("selected meal");
            selected[index].1.from
        };
        let Some(draft) = self
            .core
            .prepare_meals_with_source(tick, offset, &meals, source)?
        else {
            return Ok(Vec::new());
        };
        let tools = self.stage_tools(&[], None, draft.item_updates())?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        let claims = if self.claims.is_some() {
            let uses: Vec<_> = selected
                .par_iter()
                .filter_map(|(meal, movement)| {
                    let game_lots::Place::Stock { region, good } = movement.from else {
                        return None;
                    };
                    Some(game_economy_claims::Use {
                        person: meal.person,
                        action: meal.action,
                        region,
                        good,
                        quantity: movement.quantity,
                        job: false,
                    })
                })
                .collect();
            self.stage_food_claims(&uses, draft.physical.transactions())
        } else {
            None
        };
        self.core.validate_meals(&draft)?;
        let outcomes = self.core.commit_meals(draft)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        if let Some((owner, opinions)) = claims {
            self.claims = Some(owner);
            self.opinions = opinions;
        }
        Ok(outcomes.transactions)
    }
    /// Inspect individual work opportunities before shared-stock admission.
    /// Site, tool and physical resource admission can still deny an attempt.
    pub fn preview_autonomous_work(
        &self,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Vec<game_autowork::Opportunity>, String> {
        self.preview_work_with_hunger_limit(
            blocked,
            rate,
            self.ordinary_work_hunger_limit(),
            false,
            None,
        )
    }

    fn ordinary_work_hunger_limit(&self) -> u32 {
        if self.work_capabilities.is_some() {
            u32::MAX
        } else {
            self.core.rules.max_work_hunger
        }
    }

    pub(super) fn preview_work_with_hunger_limit(
        &self,
        blocked: &[u64],
        rate: u64,
        max_hunger: u32,
        personal: bool,
        actors: Option<&[u64]>,
    ) -> Result<Vec<game_autowork::Opportunity>, String> {
        if rate == 0 || blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people or work rate".into());
        }
        let Some(owner) = &self.autowork else {
            return Ok(Vec::new());
        };
        let off_stock = self.block_away_from_stock(blocked);
        let blocked = off_stock.as_deref().unwrap_or(blocked);
        let rest = self.blocked_with_rest(blocked);
        let mut busy = rest.as_deref().unwrap_or(blocked).to_vec();
        let tick = self.core.physical.tick();
        let round = self.core.decision_time_key();
        if self.personality_refusal_round == Some(round) {
            busy.par_extend(self.personality_refusals.par_iter().copied());
        } else if let Some(personality) = &self.personality {
            busy.par_extend(personality.work_refusals(self.core.seed, round));
        }
        if !personal
            && self.work_capabilities.is_none()
            && let Some(family) = &self.family
        {
            busy.par_extend(game_economy_work::underage_at(
                family,
                Some(self.core.simulated_millis()),
            ));
        }
        busy.par_sort_unstable();
        busy.dedup();
        let selected = |person| actors.is_none_or(|ids| ids.binary_search(&person).is_ok());
        let scoped = actors.map(|_| Autowork {
            next_id: owner.next_id,
            policies: owner
                .policies
                .par_iter()
                .filter(|row| selected(row.person))
                .cloned()
                .collect(),
            requests: None,
        });
        let base = scoped.as_ref().unwrap_or(owner);
        let effective = self.work_goal_policies(base, selected);
        let effective = self.plan_work_goal_inputs(base, effective)?;
        let effective = effective.as_ref().unwrap_or(base);
        // Learned recipes add opportunities only to the personal chooser. An
        // existing explicit policy, including a disabled one, takes precedence.
        let expanded = if personal {
            self.skills
                .as_ref()
                .and_then(|skills| skills.owner.recipe_knowledge.as_ref())
                .and_then(|knowledge| {
                    let existing: std::collections::HashSet<_> = effective
                        .policies
                        .par_iter()
                        .map(|row| (row.person, row.recipe))
                        .collect();
                    let additions: Vec<_> = knowledge
                        .minds
                        .par_iter()
                        .filter(|mind| selected(mind.person))
                        .flat_map_iter(|mind| {
                            mind.known.iter().filter_map(|&recipe| {
                                (!existing.contains(&(mind.person, recipe))).then_some(
                                    game_autowork::Policy {
                                        person: mind.person,
                                        recipe,
                                        enabled: true,
                                        disregard_claims: false,
                                    },
                                )
                            })
                        })
                        .collect();
                    if additions.is_empty() {
                        return None;
                    }
                    let mut result = effective.clone();
                    result.policies.extend(additions);
                    Some(result)
                })
        } else {
            None
        };
        let effective = expanded.as_ref().unwrap_or(effective);
        let filtered = self.claim_aware_work_policies(effective);
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        let opportunities = self.core.autonomous_work_opportunities_with_hunger_limit(
            tick,
            offset,
            filtered.as_ref().unwrap_or(effective),
            &busy,
            rate,
            max_hunger,
        )?;
        if self.work_capabilities.is_none() {
            return Ok(opportunities);
        }
        let permitted = self.work_capability_checks(
            &opportunities
                .par_iter()
                .map(|row| (row.person, row.recipe))
                .collect::<Vec<_>>(),
        );
        Ok(opportunities
            .into_par_iter()
            .zip(permitted)
            .filter_map(|(row, allowed)| allowed.then_some(row))
            .collect())
    }

    fn work_capability_checks(&self, attempts: &[(u64, u32)]) -> Vec<bool> {
        if attempts.is_empty() {
            return Vec::new();
        }
        let techniques = self.skills.as_ref()
            .and_then(|skills| skills.owner.recipe_knowledge.as_ref())
            .filter(|knowledge| !knowledge.required.is_empty());
        let capabilities = self.work_capabilities.as_ref();
        if capabilities.is_none() && techniques.is_none() {
            return vec![true; attempts.len()];
        }
        let recalled = techniques.and_then(|_| {
            let campaign = self.campaign.as_ref()?;
            let person = campaign.controlled()?;
            let owner = &campaign.costs.as_ref()?.owner;
            (owner.owner == Some(person)).then_some((person, &owner.active))
        });
        let family = self.family.as_ref();
        let now = self.core.simulated_millis();
        let vigor = family
            .and_then(|family| family.traits.as_deref())
            .zip(capabilities.and_then(|owner| owner.vigor_locus));
        let members = capabilities.and(family).map(|family| {
            game_family_index::MemberIndex::new(&family.members).expect("validated family")
        });
        let wounds = self
            .personal_conflict
            .as_ref()
            .and_then(|owner| owner.wounds.as_ref());
        attempts
            .par_iter()
            .map(|&(person, recipe)| {
                if techniques.is_some_and(|knowledge| {
                    knowledge.required.binary_search(&recipe).is_ok()
                        && !knowledge.knows(person, recipe)
                        && !recalled.is_some_and(|(actor, lives)| {
                            person == actor && lives.iter().any(|&life| knowledge.knows(life, recipe))
                        })
                }) {
                    return false;
                }
                let Some(capabilities) = capabilities else { return true };
                let body = members
                    .as_ref()
                    .and_then(|members| members.get(&person))
                    .map(|member| game_work_capability::Body {
                        person: member.id,
                        age: family
                            .expect("member index has a family")
                            .age_at(member, now),
                        vigor: vigor
                            .and_then(|(traits, locus)| traits.expression(&member.genome, locus))
                            .unwrap_or_else(|| member.genome.expressed(1)),
                    });
                let loss = wounds.map_or(0, |wounds| wounds.work_strength_loss(person));
                capabilities.permits_with_loss(body, recipe, loss)
            })
            .collect()
    }

    /// Admit personally chosen work. Other owners' activity, claim, site and
    /// tool restrictions must be supplied in `blocked` by the enclosing host.
    pub fn start_autonomous_work(
        &mut self,
        blocked: &[u64],
        rate: u64,
    ) -> Result<Vec<(u64, bool)>, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        self.refresh_personality_work_refusals();
        let reluctant = (!self.personality_refusals.is_empty()).then(|| {
            let mut rows = blocked.to_vec();
            rows.par_extend(self.personality_refusals.par_iter().copied());
            rows.par_sort_unstable();
            rows.dedup();
            rows
        });
        let blocked = reluctant.as_deref().unwrap_or(blocked);
        let mut effective = self.effective_autonomous_work(blocked)?;
        if self.work_capabilities.is_some()
            && let Some(owner) = effective.policy.as_ref().or(self.autowork.as_ref())
        {
            let attempts: Vec<_> = owner
                .policies
                .par_iter()
                .map(|row| (row.person, row.recipe))
                .collect();
            let permitted = self.work_capability_checks(&attempts);
            if permitted.par_iter().any(|&allowed| !allowed) {
                let policies = owner
                    .policies
                    .par_iter()
                    .zip(permitted)
                    .filter(|(row, allowed)| !row.enabled || *allowed)
                    .map(|(row, _)| row.clone())
                    .collect();
                effective.policy = Some(Autowork {
                    next_id: owner.next_id,
                    policies,
                    requests: owner.requests.clone(),
                });
            }
        }
        let outcomes =
            self.start_autonomous_work_inner(blocked, rate, effective.policy.as_mut())?;
        self.record_goal_setbacks(&effective.goal_candidates, &outcomes)?;
        Ok(outcomes)
    }

    fn work_goal_policies(
        &self,
        base: &Autowork,
        selected: impl Fn(u64) -> bool + Sync,
    ) -> Option<Autowork> {
        let goals = self.goals.as_ref()?;
        Some(goals.policies_for(
            base,
            self.core.physical.tick(),
            Some(self.core.simulated_millis()),
            selected,
        ))
    }

    fn plan_work_goal_inputs(
        &self,
        base: &Autowork,
        mut effective: Option<Autowork>,
    ) -> Result<Option<Autowork>, String> {
        if let (Some(goals), Some(planned)) = (self.goals.as_ref(), effective.as_mut()) {
            let investigation = goals.investigation.as_deref();
            let mut scoped_inputs = false;
            if let Some(investigation) = investigation {
                let direct: std::collections::HashSet<_> =
                    base.policies.par_iter().map(|row| row.person).collect();
                for policy in &mut planned.policies {
                    if !direct.contains(&policy.person)
                        && let Some(technique) = investigation.technique(policy.person, policy.recipe)
                    {
                        if technique.substitutes {
                            policy.recipe = technique.recipe;
                        } else {
                            scoped_inputs = true;
                        }
                    }
                }
            }
            if !goals.plan_inputs && !scoped_inputs {
                return Ok(effective);
            }
            let tick = self.core.physical.tick();
            let view = self.core.physical.view(tick)?;
            let production = game_lot_projection::production(
                &self.core.physical,
                &view,
                self.core.rules.max_work_hunger,
            );
            let people: Vec<_> = self
                .core
                .people
                .par_iter()
                .map(|person| (person.id, person.region, person.health, person.hunger))
                .collect();
            let knowledge = self.skills.as_ref()
                .and_then(|skills| skills.owner.recipe_knowledge.as_ref());
            game_goals::planning::plan_known(
                planned,
                base,
                &production,
                &people,
                goals.review_ordinal(self.core.simulated_millis(), tick),
                |person, goal, candidate| {
                    if candidate == goal {
                        return true;
                    }
                    if let Some(owner) = investigation
                        && owner.people.binary_search_by_key(&person, |row| row.person).is_ok()
                    {
                        return owner.technique(person, goal).is_some_and(|recipe| recipe.recipe == candidate)
                            || (goals.plan_inputs && knowledge.is_some_and(|mind| mind.knows(person, candidate)));
                    }
                    goals.plan_inputs
                },
            );
        }
        Ok(effective)
    }

    fn effective_autonomous_work(&self, blocked: &[u64]) -> Result<EffectiveWork, String> {
        let Some(base) = &self.autowork else {
            return Ok(EffectiveWork {
                policy: None,
                goal_candidates: Vec::new(),
            });
        };
        let effective = self.work_goal_policies(base, |_| true);
        let goal_candidates = self.goal_work_candidates(blocked, effective.as_ref());
        let policy = self.plan_work_goal_inputs(base, effective)?;
        Ok(EffectiveWork {
            policy,
            goal_candidates,
        })
    }
    fn start_autonomous_work_inner(
        &mut self,
        blocked: &[u64],
        rate: u64,
        effective: Option<&mut Autowork>,
    ) -> Result<Vec<(u64, bool)>, String> {
        if blocked.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let off_stock = self.block_away_from_stock(blocked);
        let blocked = off_stock.as_deref().unwrap_or(blocked);
        let occupied = self.blocked_with_rest(blocked);
        let blocked = occupied.as_deref().unwrap_or(blocked);
        let underage = self.family.as_ref().filter(|_| self.work_capabilities.is_none())
            .map(|family| game_economy_work::underage_at(family, Some(self.core.simulated_millis())));
        let unavailable = underage.filter(|rows| !rows.is_empty()).map(|mut rows| {
            rows.par_extend(blocked.par_iter().copied());
            rows.par_sort_unstable();
            rows.dedup();
            rows
        });
        let blocked = unavailable.as_deref().unwrap_or(blocked);
        if let Some(result) = self.start_claim_aware_work(blocked, rate, effective.as_deref())? {
            return Ok(result);
        }
        if self.sites.is_some() || !self.tool_requirements.is_empty() || self.skills.is_some() || self.work_capabilities.is_some() {
            let Some(owner) = &self.autowork else {
                return Ok(Vec::new());
            };
            let tick = self.core.physical.tick();
            let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
            let Some(plan) = self.core.plan_autonomous_work_with_hunger_limit(
                tick,
                offset,
                effective.as_deref().unwrap_or(owner),
                blocked,
                rate,
                self.ordinary_work_hunger_limit(),
            )?
            else {
                return Ok(Vec::new());
            };
            let requests: Vec<_> = plan
                .requests
                .par_iter()
                .map(|start| (*start, rate))
                .collect();
            let outcomes = self.start_with_sites(&requests)?;
            self.autowork.as_mut().expect("checked work owner").next_id = plan.next_id;
            return Ok(outcomes);
        }
        let Some(owner) = &mut self.autowork else {
            return Ok(Vec::new());
        };
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if let Some(effective) = effective {
            let result = self
                .core
                .start_autonomous_work(tick, offset, effective, blocked, rate)?;
            owner.next_id = effective.next_id;
            Ok(result)
        } else {
            self.core
                .start_autonomous_work(tick, offset, owner, blocked, rate)
        }
    }
    /// Settle the completed quantum after staging tool conditions.
    pub fn settle(&mut self) -> Result<Events, String> {
        self.settle_with_occupied(&[])
    }
    /// Settle while excluding people occupied by owners outside this host.
    pub fn settle_with_occupied(&mut self, occupied: &[u64]) -> Result<Events, String> {
        self.settle_with_schedule(occupied, None)
    }

    fn settle_with_schedule(
        &mut self,
        occupied: &[u64],
        next_schedule: Option<&mut CoreSchedule>,
    ) -> Result<Events, String> {
        #[cfg(feature = "profile")]
        let proposals_phase = game_diagnostics::span("elapsed.settlement.proposals");
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let external = occupied;
        if next_schedule.is_none()
            && self.schedule.as_ref().is_some_and(|schedule| {
                !schedule.pending_cultivation.is_empty() || !schedule.pending_gathering.is_empty()
            })
        {
            return Err("pending cultivation requires scheduled settlement".into());
        }
        let pending_busy = self
            .schedule
            .as_ref()
            .filter(|schedule| {
                !schedule.pending_cultivation.is_empty() || !schedule.pending_gathering.is_empty()
            })
            .map(|schedule| {
                let mut busy = occupied.to_vec();
                busy.par_extend(
                    schedule
                        .pending_cultivation
                        .par_iter()
                        .map(|row| row.person),
                );
                busy.par_extend(schedule.pending_gathering.par_iter().map(|row| row.person));
                busy.par_sort_unstable();
                busy.dedup();
                busy
            });
        let occupied = pending_busy.as_deref().unwrap_or(occupied);
        let mut dependent = self.plan_dependent_care(occupied)?;
        let mut actions = dependent
            .as_mut()
            .map_or_else(Vec::new, |plan| std::mem::take(&mut plan.actions));
        let active = dependent.as_ref().map(|plan| {
            let mut active = occupied.to_vec();
            active.par_extend(plan.actors.par_iter().copied());
            active.par_extend(game_economy_work::care::dependents_at(
                self.dependent_care.as_ref().expect("care owner"),
                self.family.as_ref().expect("care family"),
                Some(self.core.simulated_millis()),
            ));
            active.par_sort_unstable();
            active.dedup();
            active
        });
        let occupied = active.as_deref().unwrap_or(occupied);
        let dependents = if self.medical.is_some() || self.giving.is_some() {
            self.dependent_care
                .as_ref()
                .zip(self.family.as_ref())
                .map_or_else(Vec::new, |(care, family)| {
                    game_economy_work::care::dependents_at(
                        care,
                        family,
                        Some(self.core.simulated_millis()),
                    )
                })
        } else {
            Vec::new()
        };
        let medical_base = u64::try_from(actions.len())
            .map_err(|_| "medical action overflow")?
            .checked_add(1)
            .ok_or("medical action overflow")?;
        let mut medical = self.plan_medical(external, occupied, &dependents, medical_base)?;
        let medical_busy = medical
            .as_mut()
            .filter(|plan| !plan.actors.is_empty())
            .map(|plan| {
                let mut busy = occupied.to_vec();
                busy.par_extend(plan.actors.par_iter().copied());
                busy.par_sort_unstable();
                busy.dedup();
                actions.par_extend(std::mem::take(&mut plan.actions).into_par_iter());
                busy
            });
        let occupied = medical_busy.as_deref().unwrap_or(occupied);
        let giving_base = u64::try_from(actions.len())
            .map_err(|_| "sharing action overflow")?
            .checked_add(1)
            .ok_or("sharing action overflow")?;
        let mut giving = self.plan_giving(
            external,
            occupied,
            &dependents,
            medical.as_ref(),
            giving_base,
        )?;
        let giving_busy = giving
            .as_mut()
            .filter(|frame| !frame.actors.is_empty())
            .map(|frame| {
                let mut busy = occupied.to_vec();
                busy.par_extend(frame.actors.par_iter().copied());
                busy.par_sort_unstable();
                busy.dedup();
                actions.par_extend(std::mem::take(&mut frame.plan.actions).into_par_iter());
                busy
            });
        let occupied = giving_busy.as_deref().unwrap_or(occupied);
        let taking_base = u64::try_from(actions.len())
            .map_err(|_| "taking action overflow")?
            .checked_add(1)
            .ok_or("taking action overflow")?;
        let mut taking = self.plan_taking(occupied, taking_base)?;
        let taking_busy = taking.as_mut().map(|frame| {
            let mut busy = occupied.to_vec();
            busy.par_extend(frame.plan.actors.par_iter().copied());
            busy.par_sort_unstable();
            busy.dedup();
            actions.par_extend(frame.plan.take_actions().into_par_iter().map(|row| {
                game_lots::Transaction {
                    id: row.action,
                    movements: vec![row.movement],
                    creations: vec![],
                }
            }));
            busy
        });
        let occupied = taking_busy.as_deref().unwrap_or(occupied);
        let stock_occupied = self.block_away_from_stock(occupied);
        let occupied = stock_occupied.as_deref().unwrap_or(occupied);
        let base = u64::try_from(actions.len())
            .map_err(|_| "care action overflow")?
            .checked_add(1)
            .ok_or("care action overflow")?;
        let mut cultivation = self.plan_cultivation(occupied, external, base)?;
        let compact = game_economy_agriculture::append_planting(&mut cultivation, &mut actions);
        let irrigation_plan = self.plan_irrigation(occupied, &mut cultivation, &mut actions)?;
        let amendment_plan = self.plan_soil_amendment(
            occupied,
            &mut cultivation,
            irrigation_plan.as_ref(),
            &mut actions,
        )?;
        let amendment_busy = amendment_plan
            .as_ref()
            .filter(|plan| !plan.is_empty())
            .map(|plan| {
                let mut busy = occupied.to_vec();
                busy.par_extend(plan.parallel_actors());
                busy.par_sort_unstable();
                busy.dedup();
                busy
            });
        let occupied = amendment_busy.as_deref().unwrap_or(occupied);
        let mut seed_allocation = None;
        if let (Some(plan), Some(owner)) = (&mut cultivation, &self.agriculture)
            && let Some(maturation) = plan.prepare_maturation(owner, self.core.seed)?
        {
            let count = maturation.count();
            let start = if count == 0 {
                None
            } else {
                let allocation = self.core.physical.plan_batches(&[game_lots::BatchCount {
                    owner: game_economy_agriculture::reproduction::BATCH_OWNER,
                    count,
                }])?;
                let start = allocation
                    .range(game_economy_agriculture::reproduction::BATCH_OWNER)
                    .ok_or("missing seed batch range")?
                    .start;
                seed_allocation = Some(allocation);
                Some(start)
            };
            plan.stage_maturation(maturation, start)?;
        }
        let gathering_base = if self.gathering.is_some() {
            let changes = cultivation
                .as_ref()
                .map_or(&[][..], |plan| plan.changes.as_slice());
            actions
                .par_iter()
                .map(|action| action.id)
                .chain(changes.par_iter().map(|row| row.1))
                .max()
                .map_or(Ok(1), |id| {
                    id.checked_add(1).ok_or("gathering action overflow")
                })?
        } else {
            1
        };
        let gathering = self.plan_gathering(
            occupied,
            external,
            cultivation.as_ref(),
            irrigation_plan.as_ref(),
            gathering_base,
        )?;
        let goods: Vec<_> = self.tool_wear.as_ref().map_or_else(Vec::new, |owner| {
            owner.rules.iter().map(|rule| rule.good).collect()
        });
        let config = self
            .tool_wear
            .as_ref()
            .map(|owner| game_lot_runtime::IdentifiedProduction {
                goods: &goods,
                next_item: owner.next_item,
            });
        let mut growth = game_economy_agriculture::physical_growth(cultivation.as_ref(), &compact);
        growth.gathered = gathering
            .as_ref()
            .map_or(&[], |(_, outputs)| outputs.as_slice());
        let (care, restraints, handling, hunting) = if self.hunting.is_some()
            || self.animal_care.is_some()
            || self.animal_handling.is_some()
            || self.animal_restraints.is_some()
        {
            let mut next_action = if self.hunting.is_some() || self.animal_care.is_some() {
                actions
                    .par_iter()
                    .map(|row| row.id)
                    .chain(growth.harvest.par_iter().map(|row| row.id))
                    .chain(growth.gathered.par_iter().map(|row| row.action))
                    .max()
                    .map_or(Ok(1), |id| {
                        id.checked_add(1).ok_or("animal action overflow")
                    })?
            } else {
                1
            };
            let mut care = self.plan_animal_care(
                occupied,
                cultivation.as_ref(),
                irrigation_plan.as_ref(),
                gathering.as_ref().map(|(plan, _)| plan),
                next_action,
            )?;
            if let Some(plan) = &mut care {
                next_action = next_action
                    .checked_add(plan.actions.len() as u64)
                    .ok_or("animal action overflow")?;
                actions.par_extend(std::mem::take(&mut plan.actions).into_par_iter());
            }
            let restraints = self.plan_animal_restraints(
                occupied,
                (
                    cultivation.as_ref(),
                    irrigation_plan.as_ref(),
                    gathering.as_ref().map(|(plan, _)| plan),
                    care.as_ref(),
                ),
            )?;
            let handling = self.plan_animal_handling(
                occupied,
                cultivation.as_ref(),
                irrigation_plan.as_ref(),
                gathering.as_ref().map(|(plan, _)| plan),
                care.as_ref(),
                restraints.as_ref(),
            )?;
            let hunting = self.plan_hunting(
                occupied,
                cultivation.as_ref(),
                irrigation_plan.as_ref(),
                gathering.as_ref().map(|(plan, _)| plan),
                (care.as_ref(), restraints.as_ref(), handling.as_ref()),
                next_action,
            )?;
            (care, restraints, handling, hunting)
        } else {
            (None, None, None, None)
        };
        growth.animal_yield = hunting.as_ref().map_or(&[], |plan| plan.yields.as_slice());
        let products = if self.animal_products.is_some() {
            let product_base = actions
                .par_iter()
                .map(|row| row.id)
                .chain(growth.harvest.par_iter().map(|row| row.id))
                .chain(growth.gathered.par_iter().map(|row| row.action))
                .chain(growth.animal_yield.par_iter().map(|row| row.action))
                .max()
                .map_or(Ok(1), |id| {
                    id.checked_add(1).ok_or("animal product action overflow")
                })?;
            self.plan_animal_products(
                occupied,
                (
                    cultivation.as_ref(),
                    irrigation_plan.as_ref(),
                    gathering.as_ref().map(|(plan, _)| plan),
                    care.as_ref(),
                    restraints.as_ref(),
                    handling.as_ref(),
                    hunting.as_ref(),
                ),
                product_base,
            )?
        } else {
            None
        };
        growth.animal_products = products.as_ref().map_or(&[], |plan| plan.yields.as_slice());
        #[cfg(feature = "profile")]
        {
            game_diagnostics::count("elapsed.settlement.actions", actions.len() as u64);
            drop(proposals_phase);
        }
        let mut draft = self
            .core
            .prepare_settlement_with_growth(&actions, growth, config)?;
        #[cfg(feature = "profile")]
        let resolve_phase = game_diagnostics::span("elapsed.settlement.resolve");
        if let Some(allocation) = seed_allocation {
            self.core
                .physical
                .attach_interval_batch_allocation(&mut draft.physical, allocation)?;
        }
        let tick = draft.events().tick;
        let finished_for_purpose = self
            .purpose
            .as_ref()
            .map(|_| draft.events().finished.clone());
        let mut purpose = finished_for_purpose
            .as_ref()
            .and_then(|finished| self.stage_purpose(finished, &mut draft.people.people, tick));
        let fatigue = self.stage_fatigue(&mut draft.people.people)?;
        if self.environment.as_ref().is_some_and(|owner| {
            owner.exposure_period_millis.is_none() && !owner.regions.is_empty()
        }) {
            let tick = draft.events().tick;
            let view = self.core.physical.view(tick)?;
            crate::environment::apply(
                self.environment.as_ref(),
                &view,
                self.core.travel.as_ref(),
                &mut draft.people.people,
                tick,
                Some(self.core.simulated_millis().saturating_sub(1)),
            );
        }
        if let Some(rules) = self.recovery.as_ref().filter(|rules| {
            rules.elapsed.is_none() && draft.events().tick.is_multiple_of(rules.interval)
        }) {
            let quantum = self.core.physical.tick_millis();
            draft.people.people.par_iter_mut().for_each(|person| {
                if person.health == 0 || person.hunger > rules.max_hunger {
                    return;
                }
                let rest = self
                    .activity
                    .binary_search_by_key(&person.id, |row| row.id)
                    .ok()
                    .map_or(0, |index| self.activity[index].rest_millis);
                let bonus = ((u128::from(rules.rest_bonus) * u128::from(rest))
                    / u128::from(quantum)) as u32;
                person.health = person
                    .health
                    .saturating_add(rules.health_per_interval.saturating_add(bonus))
                    .min(self.core.rules.max_health);
            });
        }
        if let Some(plan) = &dependent {
            plan.apply_health(
                self.dependent_care
                    .as_ref()
                    .expect("care owner")
                    .rules
                    .neglect_damage,
                &mut draft.people.people,
            );
        }
        let next_wounds = self
            .personal_conflict
            .as_ref()
            .filter(|owner| owner.wound_recovery_millis.is_none())
            .and_then(|owner| owner.wounds.as_ref())
            .map(|wounds| {
                wounds
                    .injured(&[], draft.events().tick)
                    .map_err(str::to_owned)
            })
            .transpose()?;
        let skills = self.stage_skills(&draft.events().finished, draft.events().tick);
        let family = self.stage_family(&mut draft)?;
        if family.is_none() {
            let mut deceased: Vec<_> = self
                .core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .filter_map(|work| {
                    let id = work.job.worker;
                    let current = draft
                        .people
                        .people
                        .binary_search_by_key(&id, |person| person.id)
                        .ok()?;
                    (draft.people.people[current].health == 0).then_some(id)
                })
                .collect();
            deceased.par_sort_unstable();
            deceased.dedup();
            if !deceased.is_empty() {
                let (eligible, until) =
                    self.succession_death_suspensions(&deceased, draft.events().tick)?;
                self.core.physical.stage_interval_people_with_suspension(
                    &mut draft.physical,
                    &[],
                    &deceased,
                    &eligible,
                    until,
                )?;
            }
        }
        let personality = self.stage_personality_births(family.as_ref());
        let skills = self.stage_skill_births(skills, family.as_ref(), draft.events().tick)?;
        if let Some(frame) = &family {
            crate::purpose::enroll(
                purpose.as_mut().map(|owner| &mut owner.owner),
                Some(&frame.owner),
                game_economy_family::BirthBatch::for_people(draft.events().tick, &frame.newborns),
            )?;
        }
        let medical_resolved = medical.as_ref().map(|plan| plan.resolve(draft.events()));
        let birth_health = self.stage_birth_health(family.as_ref(), draft.events().tick);
        let birth_health =
            self.stage_care_health(birth_health, dependent.as_ref(), draft.events().tick)?;
        let giving_help = giving
            .as_ref()
            .map_or_else(Vec::new, |frame| frame.plan.help(draft.events()));
        let elapsed_practice_gifts = if self.tracks_elapsed_aid() || self.elapsed_work_unit().is_some() {
            giving.as_ref().map_or_else(Vec::new, |frame| {
                frame.plan.practice_gifts(draft.events()).into_par_iter()
                    .map(|(_, giver, recipient, good, quantity)| AidGift { giver, recipient, good, quantity })
                    .collect()
            })
        } else {
            Vec::new()
        };
        let signal_learning = if let (Some((social, signals)), Some(frame)) = (
            self.social
                .as_ref()
                .and_then(|social| Some((social, social.signals.as_ref()?))),
            giving.as_ref(),
        ) {
            if signals
                .minds
                .par_iter()
                .any(|mind| !mind.learning_rules.is_empty())
            {
                let gifts: Vec<_> = frame
                    .plan
                    .practice_gifts(draft.events())
                    .into_par_iter()
                    .map(|(_, actor, observer, good, _)| game_signals::GiftEvidence {
                        actor,
                        observer,
                        good,
                    })
                    .collect();
                let at = social.communication_time(
                    draft.events().tick,
                    self.core.simulated_millis(),
                )?;
                if social.elapsed.is_some() {
                    signals.prepare_elapsed_gift_learning(&gifts, at)
                } else {
                    signals.prepare_gift_learning(&gifts, at)
                }
                .map_err(str::to_owned)?
            } else {
                None
            }
        } else {
            None
        };
        let mut contacts = medical_resolved
            .as_ref()
            .map_or_else(Vec::new, |resolved| resolved.contacts());
        contacts.par_extend(giving_help.par_iter().copied());
        if let Some(frame) = &giving {
            contacts.par_extend(frame.contacts.par_iter().copied());
        }
        let mut taking_changes = if let Some(frame) = &mut taking {
            frame.owner.events = frame.plan.publish(draft.events(), &[]);
            contacts.par_extend(
                frame
                    .owner
                    .events
                    .par_iter()
                    .filter(|event| event.outcome == game_economy_taking::Outcome::Transferred)
                    .map(|event| (event.actor, event.target)),
            );
            let mut changes = self.stage_taking_reactions(&mut frame.owner);
            changes.par_extend(self.stage_taking_contacts(
                &mut frame.owner,
                &contacts,
                draft.events().tick,
            ));
            changes
        } else {
            Vec::new()
        };
        let birth_health =
            self.stage_contact_health(birth_health, &contacts, draft.events().tick)?;
        let birth_health =
            self.stage_medical_health(birth_health, medical_resolved.as_ref(), draft.events().tick);
        if let Some(frame) = &mut giving {
            taking_changes.par_extend(self.stage_practices(
                frame,
                &contacts,
                draft.events(),
                draft.events().tick,
            )?);
            frame.plan.learn_sharing(
                &mut frame.owner,
                draft.events(),
                self.core.physical.goods(),
                draft.events().tick,
            );
            frame.plan.clear_fulfilled_requests(
                &mut frame.owner,
                draft.events(),
                self.core.physical.goods(),
            );
        }
        let irrigation = self
            .irrigation
            .as_ref()
            .zip(irrigation_plan)
            .map(|(owner, plan)| owner.advance(plan, draft.events(), draft.events().tick));
        let care_uses = dependent
            .as_ref()
            .map_or(&[][..], |plan| plan.uses.as_slice());
        let mut cultivation_actions: Vec<_> = cultivation
            .as_ref()
            .filter(|_| {
                self.schedule
                    .as_ref()
                    .is_some_and(|schedule| !schedule.pending_cultivation.is_empty())
            })
            .map_or_else(Vec::new, |plan| {
                plan.actors
                    .par_iter()
                    .zip(plan.changes.par_iter())
                    .map(|(&actor, &(_, action, _, _))| (actor, action))
                    .collect()
            });
        cultivation_actions.par_sort_unstable_by_key(|row| row.0);
        let settled_cultivation: Vec<_> =
            self.schedule.as_ref().map_or_else(Vec::new, |schedule| {
                schedule
                    .pending_cultivation
                    .par_iter()
                    .map(|intent| {
                        let outcome = cultivation_actions
                            .binary_search_by_key(&intent.person, |row| row.0)
                            .ok()
                            .map_or(CoreChoiceOutcome::Stale, |index| {
                                let action = cultivation_actions[index].1;
                                if draft
                                    .events()
                                    .physical_actions
                                    .binary_search_by_key(&action, |row| row.id)
                                    .ok()
                                    .is_some_and(|i| draft.events().physical_actions[i].accepted)
                                {
                                    CoreChoiceOutcome::Accepted
                                } else {
                                    CoreChoiceOutcome::Denied
                                }
                            });
                        CoreChoiceEvent {
                            tick: self.core.physical.tick(),
                            offset_millis: self.core.physical.tick_millis(),
                            actor: intent.person,
                            key: Some(game_personal_choice::Key {
                                domain: personal_choice::CULTIVATION,
                                action: intent.field,
                            }),
                            outcome,
                        }
                    })
                    .collect()
            });
        let gathering_outcomes = gathering.as_ref().map_or_else(Vec::new, |(plan, _)| {
            plan.outcomes(&draft.events().physical_actions)
        });
        let settled_gathering: Vec<_> = self.schedule.as_ref().map_or_else(Vec::new, |schedule| {
            schedule
                .pending_gathering
                .par_iter()
                .map(|intent| {
                    let outcome = gathering_outcomes
                        .binary_search_by_key(&intent.person, |row| row.0)
                        .ok()
                        .map_or(CoreChoiceOutcome::Stale, |index| {
                            if gathering_outcomes[index].1 {
                                CoreChoiceOutcome::Accepted
                            } else {
                                CoreChoiceOutcome::Denied
                            }
                        });
                    CoreChoiceEvent {
                        tick: self.core.physical.tick(),
                        offset_millis: self.core.physical.tick_millis(),
                        actor: intent.person,
                        key: Some(game_personal_choice::Key {
                            domain: personal_choice::GATHERING,
                            action: intent.node,
                        }),
                        outcome,
                    }
                })
                .collect()
        });
        let (mut agriculture, mut claims) =
            self.stage_cultivation(cultivation, draft.events(), care_uses)?;
        if let Some(plan) = amendment_plan {
            let soil = agriculture
                .as_mut()
                .and_then(|farm| farm.soil.as_mut())
                .ok_or("missing staged soil")?;
            let amendment = self
                .agriculture
                .as_ref()
                .and_then(|farm| farm.soil.as_ref())
                .and_then(|soil| soil.amendment.as_ref())
                .ok_or("missing soil amendment owner")?;
            amendment.publish(soil, plan, draft.events(), draft.events().tick);
        }
        let mut medical_opinions = None;
        let mut help = medical_resolved
            .as_ref()
            .map_or_else(Vec::new, |resolved| resolved.help());
        help.par_extend(giving_help.into_par_iter());
        if !help.is_empty() {
            if let Some((_, opinions)) = &mut claims {
                if let Some(opinions) = opinions.as_mut().filter(|owner| owner.tracks_help()) {
                    opinions.learn_help(&help);
                }
            } else if let Some(mut opinions) =
                self.opinions.clone().filter(|owner| owner.tracks_help())
            {
                opinions.learn_help(&help);
                medical_opinions = Some(opinions);
            }
        }
        if !taking_changes.is_empty() {
            if let Some((_, Some(opinions))) = &mut claims {
                opinions.apply_personal_changes(&taking_changes, draft.events().tick);
            } else if let Some(opinions) = medical_opinions.as_mut() {
                opinions.apply_personal_changes(&taking_changes, draft.events().tick);
            } else if let Some(mut opinions) = self.opinions.clone() {
                opinions.apply_personal_changes(&taking_changes, draft.events().tick);
                medical_opinions = Some(opinions);
            }
        }
        let mut gathering = gathering
            .map(|(plan, _)| {
                plan.publish(
                    self.gathering.as_ref().expect("gathering owner"),
                    draft.events(),
                    self.settlement_season(draft.events().tick),
                    self.environment.as_ref().and_then(|environment| {
                        let duration = self.core.physical.tick_millis();
                        let start = self.core.simulated_millis() - u128::from(duration);
                        environment.food_growth_exposure(start, duration)
                    }),
                )
            })
            .transpose()?;
        let hunted = hunting
            .as_ref()
            .map_or_else(Vec::new, |plan| plan.accepted(&draft.events().physical_actions));
        let feeding = care
            .as_ref()
            .map_or_else(Vec::new, |plan| plan.accepted(&draft.events().physical_actions));
        let (products, product_handling) = products.map_or((None, Vec::new()), |plan| {
            let (events, handling) = plan.publish(draft.events());
            let owner = self.animal_products.as_ref().expect("product owner");
            let fauna = self.fauna.as_ref().expect("product fauna");
            (Some(owner.advance(fauna, events)), handling)
        });
        let animal_feelings = self.stage_animal_feelings(
            hunting.as_ref(),
            &hunted,
            &feeding,
            handling.as_ref(),
            &product_handling,
            restraints.as_ref(),
        );
        let fauna = self.stage_fauna(&mut gathering, &hunted, &feeding, draft.events().tick)?;
        let (mut next_restraints, restraint_reactions) =
            restraints.map_or((None, Vec::new()), |plan| (plan.state, plan.reactions));
        if let (Some(owner), Some(fauna)) = (&mut next_restraints, &fauna) {
            let available = |_person| true;
            match fauna {
                fauna::CoreFaunaDraft::Quiet(lifecycle) => owner.reconcile_with_deaths(
                    &draft.people.people,
                    self.fauna.as_ref().expect("staged fauna"),
                    &available,
                    draft.events().tick,
                    lifecycle.deaths(),
                ),
                fauna::CoreFaunaDraft::Encounters(encounters) => {
                    let mut deaths: Vec<_> = encounters.deaths().collect();
                    deaths.par_sort_unstable();
                    owner.reconcile_with_deaths(
                        &draft.people.people,
                        self.fauna.as_ref().expect("staged fauna"),
                        &available,
                        draft.events().tick,
                        &deaths,
                    );
                }
                fauna::CoreFaunaDraft::Complete(fauna) => {
                    owner.reconcile(&draft.people.people, fauna, &available, draft.events().tick)
                }
            }
        }
        let mut tools = self.stage_tools(
            draft.produced_items(),
            draft.next_produced_item(),
            draft.item_updates(),
        )?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        if tools.is_none() {
            tools = self
                .tool_wear
                .as_ref()
                .filter(|owner| !owner.events.is_empty())
                .cloned();
        }
        if let Some(tools) = &mut tools {
            tools.events.clear();
        }
        let mut outcomes: Vec<_> = draft
            .events()
            .finished
            .par_iter()
            .map(|&job| (job, true))
            .collect();
        outcomes.par_extend(
            draft
                .events()
                .interrupted
                .par_iter()
                .chain(draft.events().abandoned.par_iter())
                .chain(draft.events().suspended.par_iter())
                .map(|&job| (job, false)),
        );
        outcomes.par_sort_unstable_by_key(|&(job, success)| (job, !success));
        outcomes.dedup_by_key(|row| row.0);
        let requests = self.stage_request_resolution(
            &outcomes,
            draft.events().tick,
            &draft.people.people,
            true,
        );
        let mut goals = self.stage_goals(
            &draft.events().finished,
            draft.events().tick,
            &draft.people.people,
            true,
        )?;
        let dreams = self.stage_aspirations(
            &mut goals,
            requests.as_ref(),
            &draft.people.people,
            family.as_ref(),
            draft.events().tick,
        )?;
        let mut interrupted: Vec<_> = draft
            .events()
            .interrupted
            .par_iter()
            .chain(draft.events().suspended.par_iter())
            .chain(draft.events().abandoned.par_iter())
            .copied()
            .collect();
        interrupted.par_sort_unstable();
        let helpers = next_schedule.is_some().then_some((draft.people.people.as_slice(), external));
        let shared_work = self.stage_shared_boundary(&draft.events().finished, &interrupted, helpers);
        let new_vacancy_deadline = self.shared_work.as_ref()
            .and_then(|work| work.owner.succession.as_ref())
            .filter(|_| !draft.events().suspended.is_empty())
            .map(|succession| succession.retention_deadline(self.core.simulated_millis()))
            .transpose()?.flatten();
        let market = self.stage_market_boundary();
        let mut ended = draft.events().finished.clone();
        ended.par_extend(draft.events().interrupted.par_iter().copied());
        ended.par_extend(draft.events().abandoned.par_iter().copied());
        ended.par_extend(self.core.physical.work().par_iter().filter(|work| matches!(work.phase, game_lot_runtime::Phase::Suspended { until } if until <= draft.events().tick)).map(|work| work.job.id));
        let sites = self.stage_sites(&draft.events().finished, &ended, true);
        let agreements = self
            .agreements
            .as_ref()
            .filter(|owner| owner.time_unit_millis.is_none())
            .and_then(|owner| {
                (!owner.events.is_empty()
                    || owner.contracts.par_iter().any(|contract| {
                        contract.due < draft.events().tick
                            && matches!(
                                contract.status,
                                game_agreements::Status::Active | game_agreements::Status::Proposed
                            )
                    }))
                .then(|| owner.advance(draft.events().tick))
            });
        #[cfg(feature = "profile")]
        drop(resolve_phase);
        #[cfg(feature = "profile")]
        let _publish_phase = game_diagnostics::span("elapsed.settlement.publish");
        self.core.validate_settlement(&draft)?;
        let events = self.core.commit_settlement(draft)?;
        self.remove_deceased_holds();
        if let Some(learning) = signal_learning {
            learning.apply_validated(
                self.social
                    .as_mut()
                    .expect("signal owner")
                    .signals
                    .as_mut()
                    .expect("signal state"),
            );
        }
        if let Some(owner) = &mut self.local_transport {
            owner.events.clear();
        }
        if let Some(owner) = &mut self.construction {
            owner.events.clear();
        }
        self.goal_setbacks.clear();
        self.practice_work_asks.clear();
        self.practice_work_evidence.clear_work();
        if let Some(owner) = personality {
            self.personality = Some(owner);
        }
        if let Some(owner) = skills {
            if !owner.owner.events.is_empty() {
                self.skill_rates = Some(owner.owner.index());
            }
            self.skills = Some(owner);
        }
        if let Some(owner) = purpose {
            self.purpose = Some(owner);
        }
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        self.publish_request_resolution(requests);
        if let Some(shared_work) = shared_work {
            self.publish_shared_boundary(shared_work, &interrupted);
        }
        if !events.interrupted.is_empty() || !events.abandoned.is_empty() {
            self.prune_elapsed_vacancies();
        }
        if let Some(closes_at) = new_vacancy_deadline {
            self.open_succession_vacancies(&events.suspended, closes_at);
        }
        if let Some(owner) = market {
            self.market = Some(owner);
        }
        self.prune_successions();
        if let Some(dreams) = dreams {
            self.dreams = Some(dreams);
        }
        if let Some(sites) = sites {
            self.sites = Some(sites);
        }
        if let Some(goals) = goals {
            self.goals = Some(goals);
        }
        if let Some(owner) = agriculture {
            self.agriculture = Some(owner);
        }
        if let Some(owner) = irrigation {
            self.irrigation = Some(owner);
        }
        if let Some(owner) = gathering {
            self.gathering = Some(owner);
        }
        let newborns = if let Some(family) = family {
            self.enroll_confined_births(&family.births);
            if let Some(care) = &mut self.dependent_care {
                game_economy_work::care::inherit(care, &family.owner, &family.newborns);
            }
            self.family = Some(family.owner);
            self.pending_vital_deaths.clear();
            if let Some(conflict) = &mut self.personal_conflict {
                conflict.pending_deaths.clear();
            }
            family.newborns
        } else {
            Vec::new()
        };
        if let Some(wounds) = next_wounds {
            self.personal_conflict.as_mut().expect("wound owner").wounds = Some(wounds);
        }
        if let Some(health) = birth_health {
            self.health = Some(health);
        }
        if let Some(frame) = giving {
            self.giving = Some(frame.owner);
        }
        if let Some(frame) = taking {
            self.taking = Some(frame.owner);
        }
        let committed_care = dependent.is_some();
        if let Some(plan) = dependent {
            plan.publish(self.dependent_care.as_mut().expect("care owner"));
        }
        self.publish_fauna(fauna);
        if !restraint_reactions.is_empty() {
            game_fauna::restraint::apply_reactions(
                self.fauna.as_mut().expect("restraint fauna"),
                &restraint_reactions,
            );
        }
        if let Some(owner) = next_restraints {
            self.animal_restraints = Some(owner);
        }
        if let Some(plan) = handling {
            game_fauna::handling::apply(self.fauna.as_mut().expect("handling fauna"), &plan.events);
            self.animal_handling
                .as_mut()
                .expect("handling owner")
                .events = plan.events;
        }
        if let Some(owner) = products {
            self.animal_products = Some(owner);
        }
        if !product_handling.is_empty() {
            game_fauna::handling::apply(
                self.fauna.as_mut().expect("product fauna"),
                &product_handling,
            );
        }
        if let Some(feelings) = animal_feelings {
            self.animal_feelings = Some(feelings);
        }
        if let Some((owner, opinions)) = claims {
            self.claims = Some(owner);
            self.opinions = opinions;
        } else if let Some(opinions) = medical_opinions {
            self.opinions = Some(opinions);
        }
        if self.elapsed_work_unit().is_some()
            && (!elapsed_practice_gifts.is_empty() || !events.finished.is_empty()
                || !events.interrupted.is_empty() || !events.abandoned.is_empty() || !events.suspended.is_empty())
        {
            let mut failed = events.interrupted.clone();
            failed.par_extend(events.abandoned.par_iter().chain(events.suspended.par_iter()).copied());
            self.observe_elapsed_work(&[], &events.finished, &failed, &elapsed_practice_gifts);
        }
        self.record_aid_gifts(elapsed_practice_gifts);
        if let Some(agreements) = agreements {
            Self::learn_agreement_outcomes(&self.core.people, self.opinions.as_mut(), &agreements);
            self.agreements = Some(agreements);
        }
        self.inherit_birth_preferences(&newborns, events.tick);
        if committed_care {
            self.develop_after_care();
        }
        if let Some(fatigue) = fatigue {
            self.fatigue = Some(fatigue);
            self.activity = self
                .core
                .people
                .par_iter()
                .map(|person| game_economy_fatigue::TimedActivity {
                    id: person.id,
                    ..Default::default()
                })
                .collect();
        }
        self.paused_work_rates.retain(|(job, _)| {
            self.core
                .physical
                .work()
                .binary_search_by_key(job, |row| row.job.id)
                .ok()
                .is_some_and(|index| {
                    self.core.physical.work()[index].phase == game_lot_runtime::Phase::Working
                })
        });
        self.voluntarily_paused_work.retain(|job| {
            self.paused_work_rates.binary_search_by_key(job, |row| row.0).is_ok()
        });
        self.work_checked_revision = None;
        if let (Some(next), Some(current)) = (next_schedule, &self.schedule) {
            next.personal_choices = current.personal_choices.clone();
            next.pending_cultivation.clear();
            next.settled_cultivation = settled_cultivation;
            next.pending_gathering.clear();
            next.settled_gathering = settled_gathering;
        }
        self.schedule = None;
        Ok(events)
    }
}
