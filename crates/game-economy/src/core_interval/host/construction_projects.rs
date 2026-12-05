//! Projects reserve real space as people contribute material and choose work.
use super::*;
use game_economy_building::{
    Blueprint, Material,
    projects::{Event, Outcome, Project},
};
use game_lots::{Container, Movement, Place, Transaction};
mod initiative;

fn material_quantity(container: Option<&Container>, good: u32) -> u64 {
    container
        .into_iter()
        .flat_map(|holder| &holder.lots)
        .filter(|lot| lot.good == good)
        .map(|lot| lot.quantity)
        .sum()
}

fn movement(action: u64, from: Place, to: Option<Place>, good: u32, quantity: u64) -> Transaction {
    Transaction {
        id: action,
        creations: Vec::new(),
        movements: vec![Movement {
            id: action,
            from,
            to,
            good,
            quantity,
            batch: None,
            item: None,
        }],
    }
}

impl CoreHost {
    pub fn construction_project(&self, site: u64) -> Option<&Project> {
        self.construction.as_ref()?.projects.get(&site)
    }

    pub fn inspect_controlled_project(&self, actor: u64, site: u64) -> Result<&Project, String> {
        self.controlled_person(actor)?;
        self.construction_project(site)
            .filter(|project| self.project_actor_can_reach(actor, project.region))
            .ok_or_else(|| "unfinished project is outside reach".into())
    }

    fn project_blueprint(&self, id: u32) -> Result<&Blueprint, String> {
        self.construction
            .as_ref()
            .and_then(|owner| owner.blueprint(id))
            .filter(|blueprint| blueprint.assembly_millis.is_some())
            .ok_or_else(|| "unknown staged construction blueprint".into())
    }

    fn project_actor_can_reach(&self, actor: u64, region: u64) -> bool {
        self.core
            .people
            .binary_search_by_key(&actor, |person| person.id)
            .ok()
            .is_some_and(|index| {
                let person = &self.core.people[index];
                person.health != 0 && person.region == Some(region)
            })
            && self.regional_stock_reachable(actor, region)
    }

    fn project_actor_available(&self, actor: u64, region: u64) -> Result<(), String> {
        if self.core.has_due_event()? {
            return Err("publish pending physical events before acting at a project".into());
        }
        if !self.project_actor_can_reach(actor, region)
            || self.construction_clock.site_of(actor).is_some()
            || self
                .decision_occupations(&[])
                .is_some_and(|people| people.binary_search(&actor).is_ok())
            || self.core.physical.work().iter().any(|work| {
                work.job.worker == actor && work.phase == game_lot_runtime::Phase::Working
            })
        {
            return Err("acting at a project requires an available person within reach".into());
        }
        Ok(())
    }

    pub fn propose_controlled_project(
        &mut self,
        actor: u64,
        blueprint: u32,
    ) -> Result<Event, String> {
        let region = self
            .controlled_person(actor)?
            .region
            .ok_or("person is away")?;
        self.propose_project(actor, region, blueprint)
    }

    fn propose_project(
        &mut self,
        actor: u64,
        region: u64,
        blueprint: u32,
    ) -> Result<Event, String> {
        self.project_actor_available(actor, region)?;
        let definition = self.project_blueprint(blueprint)?;
        let duration = definition.assembly_millis.expect("staged blueprint");
        let capacity = self
            .core
            .physical
            .footprints()
            .units(definition.kit)
            .checked_mul(definition.quantity)
            .ok_or("construction project storage overflow")?;
        let facilities = &self
            .sites
            .as_ref()
            .ok_or("construction requires work sites")?
            .facilities;
        let site = facilities.next_id;
        let next = site
            .checked_add(1)
            .ok_or("construction site identity overflow")?;
        let holder = Container::new(Place::Site(site), capacity, Vec::new())?;
        let physical = &mut self.core.physical;
        let mut draft = physical.prepare_interval_transfer(&[], self.core.seed)?;
        physical.add_interval_site_custody(&mut draft, vec![holder])?;
        physical.commit_interval_consumption(draft)?;
        let project = Project {
            site,
            region,
            blueprint,
            proposer: actor,
            remaining_millis: duration.get(),
            labor: None,
        };
        let event = project.event(self.core.simulated_millis(), actor, Outcome::Proposed);
        self.sites
            .as_mut()
            .expect("work sites checked")
            .facilities
            .next_id = next;
        self.construction_clock.add(&project);
        self.construction
            .as_mut()
            .expect("blueprint checked")
            .projects
            .insert(site, project);
        self.work_checked_revision = None;
        Ok(event)
    }

    pub fn contribute_controlled_project(
        &mut self,
        actor: u64,
        site: u64,
        requested: u64,
    ) -> Result<Event, String> {
        self.controlled_person(actor)?;
        self.contribute_project(actor, site, requested)
    }

    fn contribute_project(
        &mut self,
        actor: u64,
        site: u64,
        requested: u64,
    ) -> Result<Event, String> {
        let project = self
            .construction_project(site)
            .ok_or("unknown unfinished project")?;
        self.project_actor_available(actor, project.region)?;
        let blueprint = self.project_blueprint(project.blueprint)?;
        let from = Place::Person(actor);
        let to = Place::Site(site);
        let good = blueprint.kit;
        let physical = &self.core.physical;
        let quantity = requested
            .min(material_quantity(physical.custody(from), good))
            .min(
                blueprint
                    .quantity
                    .saturating_sub(material_quantity(physical.custody(to), good)),
            );
        if quantity == 0 {
            return Err("contribution requires carried material and room at the project".into());
        }
        let mut event = project.event(self.core.simulated_millis(), actor, Outcome::Contributed);
        let action = movement(site, from, Some(to), good, quantity);
        let draft = physical.prepare_interval_transfer(&[action], self.core.seed)?;
        if !draft
            .transactions()
            .iter()
            .any(|row| row.id == site && row.accepted)
        {
            return Err("project contribution could not be transferred".into());
        }
        self.commit_project_material_transfer(draft)?;
        event.contributed = Some(quantity);
        self.work_checked_revision = None;
        Ok(event)
    }

    pub fn start_controlled_project_labor(
        &mut self,
        actor: u64,
        site: u64,
    ) -> Result<Event, String> {
        self.controlled_person(actor)?;
        self.start_project_labor(actor, site)
    }

    fn start_project_labor(&mut self, actor: u64, site: u64) -> Result<Event, String> {
        let project = self
            .construction_project(site)
            .ok_or("unknown unfinished project")?;
        self.project_actor_available(actor, project.region)?;
        let now = self.core.simulated_millis();
        let owner = self.construction.as_mut().expect("project checked");
        let project = owner.projects.get_mut(&site).expect("project checked");
        let work = project.begin(actor, now)?;
        self.construction_clock.insert(site, work);
        self.work_checked_revision = None;
        Ok(project.event(now, actor, Outcome::WorkStarted))
    }

    /// Vacant unfinished space can be cleared by its proposer. Deposits remain
    /// in reachable debris and can be recovered through physical salvage.
    pub fn abandon_controlled_project(&mut self, actor: u64, site: u64) -> Result<Event, String> {
        self.controlled_person(actor)?;
        let project = self
            .construction_project(site)
            .ok_or("unknown unfinished project")?;
        if project.proposer != actor || project.labor.is_some() {
            return Err("clearing the project requires its proposer and a vacant site".into());
        }
        self.project_actor_available(actor, project.region)?;
        let place = Place::Site(site);
        let has_material = self
            .core
            .physical
            .custody(place)
            .is_some_and(|holder| !holder.lots.is_empty());
        let event = project.event(self.core.simulated_millis(), actor, Outcome::Abandoned);
        if !has_material {
            let mut draft = self
                .core
                .physical
                .prepare_interval_transfer(&[], self.core.seed)?;
            self.core
                .physical
                .retire_interval_site_custody(&mut draft, vec![place])?;
            self.core.physical.commit_interval_consumption(draft)?;
        }
        let owner = self.construction.as_mut().expect("known project");
        let project = owner.projects.remove(&site).expect("known project");
        self.construction_clock.finish(&project);
        if has_material {
            publish_by_site(
                &mut owner.materials,
                vec![Material {
                    site,
                    region: project.region,
                    debris: true,
                }],
                |material| material.site,
            );
        }
        self.work_checked_revision = None;
        Ok(event)
    }

    pub fn stop_controlled_project_labor(&mut self, actor: u64) -> Result<Event, String> {
        self.controlled_person(actor)?;
        self.stop_project_labor(actor)
            .ok_or_else(|| "person has no active construction labor".into())
    }

    pub(super) fn stop_project_labor(&mut self, actor: u64) -> Option<Event> {
        let site = self.construction_clock.site_of(actor)?;
        let now = self.core.simulated_millis();
        let project = self.construction.as_mut()?.projects.get_mut(&site)?;
        project.stop(now)?;
        self.construction_clock.remove(actor);
        self.work_checked_revision = None;
        Some(project.event(now, actor, Outcome::WorkStopped))
    }

    pub(super) fn interrupt_project_labor(
        &mut self,
        people: impl IntoIterator<Item = u64>,
    ) -> Vec<Event> {
        if self.construction_clock.next().is_none() {
            return Vec::new();
        }
        people
            .into_iter()
            .filter_map(|actor| self.stop_project_labor(actor))
            .collect()
    }

    pub(super) fn next_construction_project(&self) -> Option<u64> {
        let finish = self.construction_clock.next()?;
        u64::try_from(finish.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(super) fn settle_construction_projects(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<Event>, String> {
        let now = self.core.simulated_millis();
        let mut due: Vec<_> = self.construction_clock.due(now).collect();
        if due.is_empty() {
            return Ok(Vec::new());
        }
        due.par_sort_unstable();
        let owner = self
            .construction
            .as_ref()
            .expect("active projects have an owner");
        let site_ready = |id: &u64| {
            let project = &owner.projects[id];
            let labor = project.labor.expect("due project has a worker");
            let definition = owner.blueprint(project.blueprint).expect("valid blueprint");
            let place = Place::Site(*id);
            let outcome = if blocked.binary_search(&labor.person).is_ok()
                || !self.project_actor_can_reach(labor.person, project.region)
            {
                Outcome::WorkStopped
            } else if material_quantity(self.core.physical.custody(place), definition.kit)
                < definition.quantity
            {
                Outcome::MaterialsMissing
            } else {
                Outcome::Completed
            };
            (
                project.event(now, labor.person, outcome),
                project,
                definition,
            )
        };
        let ready: Vec<_> = due.par_iter().map(site_ready).collect();
        let actions: Vec<_> = ready
            .par_iter()
            .filter(|(event, _, blueprint)| {
                event.outcome == Outcome::Completed && blueprint.quantity > blueprint.salvage
            })
            .map(|(event, _, blueprint)| {
                movement(
                    event.site,
                    Place::Site(event.site),
                    None,
                    blueprint.kit,
                    blueprint.quantity - blueprint.salvage,
                )
            })
            .collect();
        let tick = self.core.physical.tick();
        let mut resolutions: Vec<_> = ready.iter().map(|row| row.0).collect();
        if resolutions
            .iter()
            .any(|event| event.outcome == Outcome::Completed)
        {
            let physical = self
                .core
                .physical
                .prepare_interval_project_materials(&actions, self.core.seed)?;
            let (sites, events, materials) = ready
                .iter()
                .filter_map(|(event, project, definition)| {
                    if event.outcome != Outcome::Completed {
                        return None;
                    }
                    let keeps_material = definition.salvage != 0;
                    if definition.quantity > definition.salvage
                        && !physical
                            .transactions()
                            .binary_search_by_key(&event.site, |row| row.id)
                            .ok()
                            .is_some_and(|index| physical.transactions()[index].accepted)
                    {
                        return None;
                    }
                    let site = crate::WorkSite {
                        id: event.site,
                        region: project.region,
                        kind: definition.kind.clone(),
                        capacity: definition.capacity,
                    };
                    let receipt = game_economy_building::Event {
                        tick,
                        person: event.actor,
                        blueprint: event.blueprint,
                        site: Some(event.site),
                    };
                    let material = keeps_material.then_some(Material {
                        site: event.site,
                        region: project.region,
                        debris: false,
                    });
                    Some((site, receipt, material))
                })
                .fold(
                    (Vec::new(), Vec::new(), Vec::new()),
                    |(mut sites, mut receipts, mut materials), (site, receipt, material)| {
                        sites.push(site);
                        receipts.push(receipt);
                        materials.extend(material);
                        (sites, receipts, materials)
                    },
                );
            let emptied = sites
                .iter()
                .filter(|site| {
                    materials
                        .binary_search_by_key(&site.id, |row| row.site)
                        .is_err()
                })
                .map(|site| Place::Site(site.id))
                .collect();
            let mut physical = physical;
            self.core
                .physical
                .retire_interval_site_custody(&mut physical, emptied)?;
            let (physical, storage) =
                self.stage_constructed_stores(physical, owner, &sites, &events)?;
            let tools = self.stage_tools(&[], None, physical.item_updates())?;
            let writing = self.stage_written_page_removals(physical.item_updates());
            self.core.physical.commit_interval_consumption(physical)?;
            if let Some(tools) = tools {
                self.tool_wear = Some(tools);
            }
            if let Some(writing) = writing {
                self.writing = Some(writing);
            }
            if let Some(storage) = storage {
                self.local_transport = Some(storage);
            }
            for event in &mut resolutions {
                if event.outcome == Outcome::Completed
                    && sites
                        .binary_search_by_key(&event.site, |site| site.id)
                        .is_err()
                {
                    event.outcome = Outcome::MaterialsMissing;
                }
            }
            let facilities = self.sites.as_mut().expect("projects require work sites");
            if let Some(maintenance) = &mut facilities.maintenance {
                maintenance.enroll_sites(&sites);
            }
            publish_by_site(&mut facilities.facilities.sites, sites, |site| site.id);
            let owner = self
                .construction
                .as_mut()
                .expect("active projects have an owner");
            publish_by_site(&mut owner.materials, materials, |row| row.site);
            owner.events.retain(|event| event.tick == tick);
            owner.events.extend(events.iter().cloned());
            owner
                .events
                .par_sort_unstable_by_key(|event| (event.tick, event.person, event.site));
            if let Some(claims) = &mut self.claims {
                let built: Vec<_> = events
                    .iter()
                    .filter_map(|event| event.site.map(|site| (event.person, site)))
                    .collect();
                game_economy_claims::publish_built_site_claims(claims, &built, &self.core.people);
            }
            self.enroll_built_barriers(&events);
        }
        let owner = self
            .construction
            .as_mut()
            .expect("active projects have an owner");
        for event in &resolutions {
            self.construction_clock.remove(event.actor);
            if event.outcome == Outcome::Completed {
                let project = owner.projects.remove(&event.site).expect("active project");
                self.construction_clock.finish(&project);
            } else {
                owner
                    .projects
                    .get_mut(&event.site)
                    .expect("active project")
                    .stop(now);
            }
        }
        self.work_checked_revision = None;
        Ok(resolutions)
    }
}

fn publish_by_site<T: Send>(
    existing: &mut Vec<T>,
    mut completed: Vec<T>,
    site: impl Fn(&T) -> u64 + Sync,
) {
    let needs_sort = existing
        .last()
        .zip(completed.first())
        .is_some_and(|(old, new)| site(old) > site(new));
    if needs_sort && completed.len() == 1 {
        let position = existing.partition_point(|row| site(row) < site(&completed[0]));
        existing.insert(position, completed.pop().expect("one finished site"));
    } else {
        existing.append(&mut completed);
        if needs_sort {
            existing.par_sort_unstable_by_key(site);
        }
    }
}
