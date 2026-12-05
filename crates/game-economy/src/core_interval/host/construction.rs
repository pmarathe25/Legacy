//! Individually chosen site construction from physical kits.
use super::*;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreConstructionResults {
    pub actors: Vec<u64>,
    pub events: Vec<game_economy_building::Event>,
}

impl CoreHost {
    pub(super) fn goal_building_needs(
        &self,
        owner: &game_economy_building::Construction,
    ) -> Vec<game_economy_building::GoalNeed> {
        let Some((goals, work)) = self.goals.as_ref().zip(self.autowork.as_ref()) else {
            return Vec::new();
        };
        if !owner
            .goal_builders
            .par_iter()
            .any(|builder| builder.enabled)
        {
            return Vec::new();
        }
        let planned = goals.policies_at(
            work,
            self.core.physical.tick(),
            Some(self.core.simulated_millis()),
        );
        planned.policies[work.policies.len()..]
            .par_iter()
            .filter(|policy| policy.enabled)
            .map(|policy| game_economy_building::GoalNeed {
                person: policy.person,
                recipe: policy.recipe,
            })
            .collect()
    }

    pub fn build_sites_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreConstructionResults, String> {
        self.build_sites_with_hunger_limit(blocked, u32::MAX)
    }

    pub(super) fn build_sites_with_hunger_limit(
        &mut self,
        blocked: &[u64],
        max_hunger: u32,
    ) -> Result<CoreConstructionResults, String> {
        self.build_sites(blocked, max_hunger, None)
    }

    pub fn build_controlled_site(
        &mut self,
        person: u64,
        blueprint: u32,
    ) -> Result<Option<u64>, String> {
        let person_state = self.controlled_person(person)?;
        let busy = self.site_action_busy(&[])?;
        if person_state.health == 0
            || person_state.region.is_none()
            || busy.binary_search(&person).is_ok()
        {
            return Err("acting at a site requires a living available person within reach".into());
        }
        let owner = self
            .construction
            .as_ref()
            .ok_or("construction is disabled")?;
        if owner.blueprint(blueprint).is_some_and(|blueprint| blueprint.assembly_millis.is_some()) {
            return Err("staged blueprint requires an unfinished project".into());
        }
        let blocked: Vec<_> = owner
            .policies
            .par_iter()
            .map(|policy| policy.person)
            .collect();
        let result = self.build_sites(
            &blocked,
            u32::MAX,
            Some(game_economy_building::Manual { person, blueprint }),
        )?;
        Ok(result.events.first().and_then(|event| event.site))
    }

    fn build_sites(
        &mut self,
        blocked: &[u64],
        max_hunger: u32,
        manual: Option<game_economy_building::Manual>,
    ) -> Result<CoreConstructionResults, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.construction.as_ref() else {
            return Ok(CoreConstructionResults::default());
        };
        let goal_needs = if manual.is_some() {
            Vec::new()
        } else {
            self.goal_building_needs(owner)
        };
        if owner.policies.is_empty() && goal_needs.is_empty() && manual.is_none() {
            return Ok(CoreConstructionResults::default());
        }
        let sites = self
            .sites
            .as_ref()
            .ok_or("construction requires work sites")?;
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis() || self.core.has_due_event()? {
            return Err("publish pending interval events before construction".into());
        }
        let off_stock = self.block_away_from_stock(blocked);
        let blocked = off_stock.as_deref().unwrap_or(blocked);
        let rest = self.blocked_with_rest(blocked);
        let mut busy = rest.as_deref().unwrap_or(blocked).to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .map(|work| work.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let view = self.core.physical.view(tick)?;
        let claims_index = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let plan = game_economy_building::Context {
            owner,
            sites: &sites.facilities,
            people: &self.core.people,
            view: &view,
            opinions: self.opinions.as_ref(),
            claims: claims_index.as_ref(),
            busy: &busy,
            max_hunger,
            tick,
            manual,
            goal_needs: &goal_needs,
            unwilling: &[],
        }
        .prepare(1)?;
        if plan.actions.is_empty() {
            return Ok(CoreConstructionResults::default());
        }
        let physical = self.core.physical.prepare_interval_construction(
            &plan.actions,
            &plan.custody,
            self.core.seed,
        )?;
        let events = game_lot_runtime::Events {
            tick,
            physical_actions: physical.transactions().par_iter().cloned().collect(),
            started: vec![],
            start_denied: vec![],
            abandoned: vec![],
            suspended: vec![],
            adopted: vec![],
            finished: vec![],
            delivered: vec![],
            output_lost: vec![],
            interrupted: vec![],
            returned: vec![],
            empty_returns: vec![],
            spoiled: vec![],
            physical_movements: Default::default(),
        };
        let mut claims = self.claims.clone();
        let mut opinions = claims.as_ref().map(|_| self.opinions.clone());
        if let Some(owner) = &mut claims {
            let old: Vec<_> = std::mem::take(&mut owner.events)
                .into_par_iter()
                .filter(|event| event.tick == tick)
                .collect();
            game_economy_claims::publish(
                owner,
                &plan.uses,
                &events,
                &self.core.people,
                opinions.as_mut().expect("claims stage opinions"),
                None,
            );
            owner.events.par_extend(old);
            owner
                .events
                .par_sort_unstable_by_key(|e| (e.tick, e.claimant, e.person, e.region, e.good));
        }
        let actors: Vec<_> = plan.actors.par_iter().copied().collect();
        let completed = plan.complete(&events);
        let (physical, storage) =
            self.stage_constructed_stores(physical, owner, &completed.sites, &completed.events)?;
        if let Some(claims) = &mut claims {
            let built: Vec<_> = completed
                .events
                .par_iter()
                .filter_map(|event| event.site.map(|site| (event.person, site)))
                .collect();
            game_economy_claims::publish_built_site_claims(claims, &built, &self.core.people);
        }
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let writing = self.stage_written_page_removals(physical.item_updates());
        self.core
            .physical
            .validate_interval_consumption(&physical)?;
        self.core.physical.commit_interval_consumption(physical)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        if let Some(opinions) = opinions {
            self.opinions = opinions;
        }
        self.claims = claims;
        if let Some(storage) = storage {
            self.local_transport = Some(storage);
        }
        let sites = self.sites.as_mut().expect("construction has work sites");
        if let Some(maintenance) = &mut sites.maintenance {
            maintenance.enroll_sites(&completed.sites);
        }
        let published = completed.events.clone();
        let owner = self.construction.as_mut().expect("construction checked");
        let old = std::mem::take(&mut owner.events);
        completed.publish(owner, &mut sites.facilities);
        owner
            .events
            .par_extend(old.into_par_iter().filter(|event| event.tick == tick));
        owner
            .events
            .par_sort_unstable_by_key(|event| (event.tick, event.person));
        self.enroll_built_barriers(&published);
        self.work_checked_revision = None;
        Ok(CoreConstructionResults {
            actors,
            events: published,
        })
    }
}
