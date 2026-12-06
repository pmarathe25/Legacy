//! Player-controlled actions on the interval host, without administrative events.
use game_economy::core_interval::{
    CoreHost, CoreMarkInscription, CoreMarkObservation, CorePlayerView, CorePromiseReply,
    CoreWorkInscription, CoreWorkObservation, EpisodeCue, MechanicalApparatus, MechanicalComparison,
    MechanicalDisassemblyOutcome, MechanicalExperiment, MechanicalObservation,
    MechanicalPreparation, MechanicalPreparationEvent, NearbyStore,
    LoanEvent, LoanOffer, LoanReply, LoanTerms, PastimePractice, RecalledEpisode, RestitutionEvent,
    RestitutionRecommendation, WoundTreatment,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advance {
    pub elapsed_millis: u64,
    pub boundaries: u64,
    /// Earlier elapsed time stays committed if a later stage fails.
    pub failure: Option<String>,
}

/// One explicitly controlled person; every action rechecks current control.
pub struct Player<'a> {
    host: &'a mut CoreHost,
    person: u64,
}

impl<'a> Player<'a> {
    pub fn new(host: &'a mut CoreHost, person: u64) -> Result<Self, String> {
        host.controlled_person(person)?;
        Ok(Self { host, person })
    }

    pub fn view(&self) -> Result<CorePlayerView, String> {
        self.host.player_view(self.person)
    }

    /// Advance time without exposing other people's private decision events.
    pub fn advance(&mut self, millis: u64) -> Result<Advance, String> {
        self.host.controlled_person(self.person)?;
        let run = self.host.advance_continuous(millis, &[])?;
        Ok(Advance {
            elapsed_millis: run.elapsed_millis,
            boundaries: run.boundaries,
            failure: run.failure,
        })
    }

    pub fn depart(&mut self, destination: u64) -> Result<bool, String> {
        self.host.controlled_person(self.person)?;
        let result = self.host.depart(
            &[game_economy::Departure {
                person: self.person,
                destination,
            }],
            &[],
        )?;
        Ok(result.first().is_some_and(|outcome| outcome.departed))
    }

    pub fn pause_travel(&mut self, paused: bool) -> Result<bool, String> {
        self.host.pause_controlled_regional_travel(self.person, paused)
    }

    pub fn move_apparatus(
        &mut self,
        apparatus: u64,
        store: u64,
        put_down: bool,
    ) -> Result<bool, String> {
        self.host
            .move_controlled_apparatus(self.person, apparatus, store, put_down)
    }

    pub fn hunt(&mut self, animal: u64) -> Result<Option<game_economy::HuntReceipt>, String> {
        self.host.hunt_controlled(self.person, animal)
    }

    pub fn gather(&mut self, node: u64) -> Result<Option<game_economy::GatheredResource>, String> {
        self.host.gather_controlled(self.person, node)
    }

    pub fn cultivate(
        &mut self,
        field: u64,
        carried_batch: Option<u64>,
    ) -> Result<Option<game_economy::core_interval::CoreCropPhase>, String> {
        self.host
            .cultivate_controlled(self.person, field, carried_batch)
    }

    pub fn amend(&mut self, field: u64) -> Result<bool, String> {
        self.host.amend_controlled(self.person, field)
    }

    pub fn water(
        &mut self,
        field: u64,
        quantity: u64,
    ) -> Result<Option<game_economy::core_interval::CoreWateringEvent>, String> {
        self.host.water_controlled(self.person, field, quantity)
    }

    pub fn available_pastimes(&self) -> Result<Vec<(u32, String)>, String> {
        self.host.available_pastimes(self.person)
    }

    pub fn pastime_practice(&self) -> Result<&[PastimePractice], String> {
        self.host.pastime_practice_controlled(self.person)
    }

    pub fn start_pastime(&mut self, activity: u32) -> Result<bool, String> {
        Ok(self.host.start_pastime_controlled(self.person, activity)?.is_some())
    }

    pub fn stop_pastime(&mut self) -> Result<bool, String> {
        Ok(self.host.stop_pastime_controlled(self.person)?.is_some())
    }

    pub fn memories(&self, other: Option<u64>) -> Result<Vec<RecalledEpisode>, String> {
        self.host.recall_episodes_controlled(self.person, other)
    }

    pub fn reflect_on_memory(&mut self, cue: EpisodeCue) -> Result<bool, String> {
        self.host.reflect_on_episode_controlled(self.person, cue)
    }

    pub fn mechanical_comparisons(&self) -> Result<Vec<MechanicalComparison>, String> {
        self.host.mechanical_comparisons_controlled(self.person)
    }

    pub fn promise(
        &mut self,
        recipient: u64,
        good: u32,
        quantity: u64,
        due_in_millis: u64,
    ) -> Result<u64, String> {
        self.host
            .promise_controlled(self.person, recipient, good, quantity, due_in_millis)
    }

    pub fn respond_to_promise(
        &mut self,
        contract: u64,
        reply: CorePromiseReply,
    ) -> Result<(), String> {
        self.host
            .respond_to_controlled_promise(self.person, contract, reply)
    }

    pub fn trade_units(&self) -> Result<&[game_economy::core_interval::TradeUnit], String> {
        self.host.controlled_trade_units(self.person)
    }

    pub fn choose_trade_unit(
        &mut self, good: u32, quantity: std::num::NonZeroU64,
    ) -> Result<game_economy::core_interval::TradeUnitChange, String> {
        self.host.choose_controlled_trade_unit(self.person, good, quantity)
    }

    pub fn teach_trade_unit(
        &mut self, listener: u64, good: u32, claimed: Option<std::num::NonZeroU64>,
    ) -> Result<Option<game_economy::core_interval::TradeUnitChange>, String> {
        self.host.explain_controlled_trade_unit(self.person, listener, good, claimed)
    }

    pub fn cache_surplus(
        &mut self,
        desired_free_space: std::num::NonZeroU64,
        capacity: std::num::NonZeroU64,
        keep_food_portions: u64,
    ) -> Result<Option<game_economy::core_interval::GroundCacheEvent>, String> {
        self.host.cache_controlled_surplus(self.person, game_economy::CachePreference {
            person: self.person, willing: true, desired_free_space, capacity, keep_food_portions,
        })
    }

    pub fn endorsements(&self) -> Result<Vec<game_economy::core_interval::ClaimEndorsement>, String> {
        self.host.controlled_endorsements(self.person)
    }

    pub fn endorse_claim(
        &mut self, request: game_economy::core_interval::ClaimEndorsementRequest,
    ) -> Result<game_economy::core_interval::ClaimEndorsementEvent, String> {
        self.host.propose_controlled_endorsement(self.person, request)
    }

    pub fn reply_to_endorsement(
        &mut self, id: u64, reply: game_economy::core_interval::ClaimEndorsementReply,
    ) -> Result<game_economy::core_interval::ClaimEndorsementEvent, String> {
        self.host.reply_to_controlled_endorsement(self.person, id, reply)
    }

    pub fn loan_offers(&self) -> Result<Vec<LoanOffer>, String> {
        self.host.controlled_loan_offers(self.person)
    }

    pub fn offer_loan(&mut self, terms: LoanTerms) -> Result<LoanEvent, String> {
        self.host.offer_controlled_loan(self.person, terms)
    }

    pub fn reply_to_loan(&mut self, offer: u64, reply: LoanReply) -> Result<LoanEvent, String> {
        self.host.reply_to_controlled_loan(self.person, offer, reply)
    }

    pub fn deliver_promise(&mut self, contract: u64, quantity: u64) -> Result<bool, String> {
        self.host
            .deliver_controlled_promise(self.person, contract, quantity)
    }

    pub fn assemble(&mut self, apparatus: MechanicalApparatus) -> Result<bool, String> {
        self.host
            .assemble_controlled_apparatus(self.person, apparatus)
    }

    pub fn disassemble(&mut self, apparatus: u64) -> Result<MechanicalDisassemblyOutcome, String> {
        self.host
            .disassemble_controlled_apparatus(self.person, apparatus)
    }

    pub fn mechanical_operations(
        &self,
    ) -> Result<&[game_economy::core_interval::MechanicalLoadPolicy], String> {
        self.host.controlled_mechanical_operations(self.person)
    }

    pub fn operate_mechanics(
        &mut self,
        operation: u64,
    ) -> Result<game_economy::core_interval::MechanicalLoadResult, String> {
        self.host.operate_controlled_mechanics(self.person, operation)
    }

    pub fn experiment(
        &mut self,
        request: MechanicalExperiment,
    ) -> Result<MechanicalObservation, String> {
        if request.actor != self.person {
            return Err("experiment actor is outside your control".into());
        }
        self.host.experiment_controlled_apparatus(request)
    }

    pub fn prepare_trial(&mut self, request: MechanicalExperiment) -> Result<MechanicalPreparationEvent, String> {
        if request.actor != self.person {
            return Err("experiment actor is outside your control".into());
        }
        self.host.begin_controlled_mechanical_trial(request)
    }

    pub fn cancel_trial(&mut self) -> Result<MechanicalPreparationEvent, String> {
        self.host.cancel_controlled_mechanical_trial(self.person)
    }

    pub fn pending_trial(&self) -> Result<Option<&MechanicalPreparation>, String> {
        self.host.controlled_mechanical_trial(self.person)
    }

    pub fn restitution_requests(&self) -> Result<Vec<RestitutionRecommendation>, String> {
        self.host.controlled_restitution_requests(self.person)
    }

    pub fn recommend_restitution(&mut self, lifetime_millis: u64) -> Result<RestitutionEvent, String> {
        let lifetime = std::num::NonZeroU64::new(lifetime_millis).ok_or("recommendation lifetime must be positive")?;
        self.host.recommend_controlled_restitution(self.person, lifetime)
    }

    pub fn pay_restitution(&mut self, speaker: u64) -> Result<RestitutionEvent, String> {
        self.host.pay_controlled_restitution(self.person, speaker)
    }

    pub fn request_inquiry(&mut self, recipient: u64, witness: u64, subject: u64, lifetime_millis: u64) -> Result<(), String> {
        self.host.controlled_person(self.person)?;
        let lifetime = std::num::NonZeroU64::new(lifetime_millis).ok_or("inquiry lifetime must be positive")?;
        self.host.request_taking_inquiry_elapsed(self.person, recipient, witness, subject, lifetime)
    }

    pub fn walk(
        &mut self,
        destination: game_economy::LocalEndpoint,
    ) -> Result<game_economy::LocalWalkOutcome, String> {
        self.host.walk_controlled(self.person, destination)
    }

    pub fn fuel_hearth(&mut self, store: u64) -> Result<game_economy::FuelBurned, String> {
        self.host.fuel_controlled_hearth(self.person, store)
    }

    pub fn set_stocking_weight(
        &mut self, store: u64, good: u32, speaker: u64, weight: Option<i32>,
    ) -> Result<(), String> {
        self.host.set_controlled_stocking_weight(self.person, store, good, speaker, weight)
    }

    pub fn pause_walk(&mut self, paused: bool) -> Result<bool, String> {
        self.host.pause_controlled_walk(self.person, paused)
    }

    pub fn plan_expedition(
        &mut self,
        destination: u64,
        visit_millis: u64,
        objective: Option<game_economy::MissionObjective>,
    ) -> Result<game_economy::core_interval::ExpeditionEvent, String> {
        self.host
            .plan_controlled_expedition(self.person, destination, visit_millis, objective)
    }

    pub fn expedition_invitations(
        &self,
    ) -> Result<Vec<game_economy::core_interval::ExpeditionInvitation>, String> {
        self.host.expedition_invitations(self.person)
    }

    pub fn invite_expedition(
        &mut self,
        target: u64,
    ) -> Result<game_economy::core_interval::CoreExpeditionOffer, String> {
        self.host.invite_controlled_expedition(self.person, target)
    }

    pub fn reply_to_expedition(
        &mut self,
        invitation: u64,
        join: bool,
    ) -> Result<game_economy::core_interval::ExpeditionReply, String> {
        self.host
            .reply_controlled_expedition(self.person, invitation, join)
    }

    pub fn withdraw_expedition_invitation(
        &mut self,
        invitation: u64,
    ) -> Result<game_economy::core_interval::ExpeditionReply, String> {
        self.host
            .withdraw_controlled_expedition_invitation(self.person, invitation)
    }

    pub fn schedule_expedition_departure(
        &mut self,
        delay_millis: u64,
    ) -> Result<game_economy::core_interval::ExpeditionEvent, String> {
        self.host
            .schedule_controlled_departure(self.person, delay_millis)
    }

    pub fn continue_expedition(
        &mut self,
    ) -> Result<Vec<game_economy::core_interval::ExpeditionEvent>, String> {
        self.host.continue_controlled_expedition(self.person)
    }

    pub fn set_expedition_rendezvous(
        &mut self,
        choice: Option<(u64, u32, u64)>,
    ) -> Result<game_economy::core_interval::ExpeditionEvent, String> {
        self.host.set_controlled_rendezvous(self.person, choice)
    }

    pub fn return_from_expedition(
        &mut self,
    ) -> Result<Vec<game_economy::core_interval::ExpeditionEvent>, String> {
        self.host.return_controlled_expedition(self.person)
    }

    pub fn survey_expedition(
        &mut self,
    ) -> Result<Vec<game_economy::core_interval::ExpeditionEvent>, String> {
        self.host.survey_controlled_expedition(self.person)
    }

    pub fn abandon_expedition(
        &mut self,
    ) -> Result<game_economy::core_interval::ExpeditionEvent, String> {
        self.host.abandon_controlled_expedition(self.person)
    }

    pub fn confine(&mut self, target: u64, site: u64) -> Result<bool, String> {
        self.host
            .confine_controlled_target(self.person, target, site)
    }

    pub fn confront(
        &mut self,
        target: u64,
    ) -> Result<game_economy::core_interval::TacticalEvent, String> {
        self.host.start_controlled_engagement(self.person, target)
    }

    pub fn choose_tactics(
        &mut self,
        choice: game_economy::core_interval::TacticalChoice,
    ) -> Result<(), String> {
        self.host.choose_controlled_tactics(self.person, choice)
    }

    pub fn guard(&mut self, site: u64) -> Result<(), String> {
        self.host.guard_controlled_cell(self.person, site)
    }

    pub fn release(&mut self, target: u64) -> Result<bool, String> {
        self.host.release_controlled_target(self.person, target)
    }

    pub fn escape(&mut self) -> Result<bool, String> {
        self.host.attempt_controlled_escape(self.person)
    }

    pub fn build(&mut self, blueprint: u32) -> Result<Option<u64>, String> {
        self.host.build_controlled_site(self.person, blueprint)
    }

    pub fn propose_project(&mut self, blueprint: u32) -> Result<game_economy::construction_projects::Event, String> {
        self.host.propose_controlled_project(self.person, blueprint)
    }

    pub fn contribute_project(&mut self, site: u64, quantity: u64) -> Result<game_economy::construction_projects::Event, String> {
        self.host.contribute_controlled_project(self.person, site, quantity)
    }

    pub fn work_on_project(&mut self, site: u64) -> Result<game_economy::construction_projects::Event, String> {
        self.host.start_controlled_project_labor(self.person, site)
    }

    pub fn stop_project_work(&mut self) -> Result<game_economy::construction_projects::Event, String> {
        self.host.stop_controlled_project_labor(self.person)
    }

    pub fn abandon_project(&mut self, site: u64) -> Result<game_economy::construction_projects::Event, String> {
        self.host.abandon_controlled_project(self.person, site)
    }

    pub fn inspect_project(&self, site: u64) -> Result<&game_economy::construction_projects::Project, String> {
        self.host.inspect_controlled_project(self.person, site)
    }

    pub fn demolish(&mut self, site: u64) -> Result<bool, String> {
        self.host.demolish_controlled_site(self.person, site)
    }

    pub fn stores(&self) -> Result<Vec<NearbyStore>, String> {
        self.host.controlled_local_stores(self.person)
    }

    pub fn carry_store(
        &mut self,
        store: u64,
        good: u32,
        quantity: u64,
        deposit: bool,
    ) -> Result<bool, String> {
        self.host.carry_at_controlled_store(self.person, store, good, quantity, deposit)
    }

    pub fn salvage(&mut self, site: u64, good: u32, quantity: u64) -> Result<bool, String> {
        self.host
            .salvage_controlled_site(self.person, site, good, quantity)
    }

    pub fn eat_at_store(&mut self, store: u64, good: u32) -> Result<bool, String> {
        self.host.eat_controlled_at_store(self.person, store, good)
    }

    pub fn eat(&mut self, good: u32) -> Result<bool, String> {
        self.host.controlled_person(self.person)?;
        self.host.eat_controlled(self.person, good)
    }

    pub fn choose_clothing(&mut self, good: Option<u32>) -> Result<(), String> {
        self.host.choose_controlled_clothing(self.person, good)
    }

    pub fn item_condition(&self, item: u64) -> Option<(u64, u64)> {
        self.host.carried_item_condition(self.person, item)
    }

    pub fn repair_item(&mut self, item: u64) -> Result<game_economy::ToolRepairEvent, String> {
        self.host.repair_controlled_item(self.person, item)
    }

    pub fn set_rest(&mut self, resting: bool) -> Result<(), String> {
        self.host.set_controlled_rest(self.person, resting)
    }

    pub fn choose_written_form(&mut self, sounds: Vec<u8>, marks: Vec<u32>) -> Result<(), String> {
        self.host.controlled_person(self.person)?;
        self.host.choose_written_form(
            self.person,
            game_language::writing::Association { sounds, marks },
        )
    }

    pub fn choose_word(
        &mut self,
        meaning: game_language::Meaning,
        sounds: Vec<u8>,
    ) -> Result<(), String> {
        self.host
            .choose_controlled_word(self.person, game_language::Word { meaning, sounds })
    }

    pub fn writing_surfaces(&self) -> Result<(u32, Vec<u32>), String> {
        self.host.controlled_writing_surfaces(self.person)
    }

    pub fn choose_writing_surface(&mut self, page: Option<u32>) -> Result<(), String> {
        self.host.choose_controlled_writing_surface(self.person, page)
    }

    pub fn inscribe(&mut self, sounds: Vec<u8>) -> Result<Option<u64>, String> {
        self.host.controlled_person(self.person)?;
        let result = self.host.inscribe_marks(&[CoreMarkInscription {
            person: self.person,
            sounds,
        }])?;
        Ok(result.first().and_then(|row| row.1))
    }

    pub fn observe_marked_page(&self, item: u64) -> Result<CoreMarkObservation, String> {
        self.host.controlled_person(self.person)?;
        self.host.observe_marked_page(self.person, item)
    }

    pub fn compose(&mut self, words: Vec<Vec<u8>>) -> Result<Option<u64>, String> {
        self.host.controlled_person(self.person)?;
        let rows = self.host.inscribe_work(&[CoreWorkInscription { person: self.person, words }])?;
        Ok(rows.first().and_then(|row| row.1))
    }

    pub fn observe_written_work(&self, item: u64) -> Result<CoreWorkObservation, String> {
        self.host.controlled_person(self.person)?;
        self.host.observe_written_work(self.person, item)
    }

    pub fn adopt_remembered_form(&mut self, page: u64) -> Result<(), String> {
        let view = self.view()?;
        let memory = view
            .language
            .as_ref()
            .and_then(|language| language.observations.iter().find(|row| row.page == page))
            .ok_or("the controlled person has no such observation")?;
        let sounds = memory
            .heard
            .clone()
            .ok_or("the controlled person did not hear a sound")?;
        let form = game_language::writing::Association {
            sounds,
            marks: memory.marks.clone(),
        };
        self.host
            .choose_remembered_forms(&[(self.person, page, form)])
    }

    pub fn start_work(&mut self, recipe: u32, units: u32) -> Result<Option<u64>, String> {
        self.host.controlled_person(self.person)?;
        let (job, accepted) = self
            .host
            .start_controlled_work(self.person, recipe, units)?;
        Ok(accepted.then_some(job))
    }

    pub fn pause_work(&mut self, job: u64) -> Result<(), String> {
        self.host.set_controlled_work_paused(self.person, job, true)
    }

    pub fn resume_work(&mut self, job: u64) -> Result<(), String> {
        self.host.set_controlled_work_paused(self.person, job, false)
    }

    pub fn stop_work(&mut self, job: u64) -> Result<(), String> {
        let person = self.host.controlled_person(self.person)?;
        if person.health == 0 {
            return Err("the controlled person cannot stop work while incapacitated".into());
        }
        self.host.abandon_work(&[(job, self.person)])
    }

    pub fn stop_assisting(&mut self) -> Result<(), String> {
        let person = self.host.controlled_person(self.person)?;
        if person.health == 0 {
            return Err("the controlled person cannot stop assisting while incapacitated".into());
        }
        self.host.withdraw_shared_helpers(&[self.person])
    }

    pub fn treat_wound(&mut self, good: u32) -> Result<bool, String> {
        self.host.controlled_person(self.person)?;
        let result = self.host.treat_wounds(
            &[WoundTreatment {
                person: self.person,
                good,
            }],
            &[],
        )?;
        Ok(result
            .outcomes
            .first()
            .is_some_and(|outcome| outcome.accepted))
    }
}
