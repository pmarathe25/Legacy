//! Low-priority staged construction choices from local physical opportunities.
use super::*;
use game_economy_building::projects::Initiative;
use game_lot_runtime::{IntervalConsumptionDraft, Phase};

const NEARBY_PROJECTS: usize = 8;

enum Choice {
    Propose { region: u64, blueprint: u32 },
    Contribute { site: u64, good: u32, amount: u64 },
    Labor { site: u64 },
}

impl CoreHost {
    pub(in super::super) fn choose_construction_projects(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<Event>, String> {
        let Some(owner) = self
            .construction
            .as_ref()
            .filter(|owner| !owner.project_initiatives.is_empty())
        else {
            return Ok(Vec::new());
        };
        let unavailable: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|work| work.phase == Phase::Working)
            .map(|work| work.job.worker)
            .collect();
        let opinions = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
        let chosen: Vec<_> = owner
            .project_initiatives
            .par_iter()
            .filter_map(|profile| {
                let actor = profile.person;
                if blocked.binary_search(&actor).is_ok() || unavailable.contains(&actor) {
                    return None;
                }
                let person = &self.core.people[self
                    .core
                    .people
                    .binary_search_by_key(&actor, |row| row.id)
                    .ok()?];
                let region = person.region?;
                (person.health != 0
                    && !person.controlled
                    && profile
                        .max_hunger
                        .is_none_or(|limit| person.hunger <= limit)
                    && self.regional_stock_reachable(actor, region))
                .then(|| self.project_choice(owner, profile, region, opinions.as_ref()))
                .flatten()
                .map(|choice| (actor, choice))
            })
            .collect();
        if chosen.is_empty() {
            return Ok(Vec::new());
        }
        self.apply_project_choices(chosen)
    }

    fn project_choice(
        &self,
        owner: &game_economy_building::Construction,
        profile: &Initiative,
        region: u64,
        opinions: Option<&game_opinions::Index<'_>>,
    ) -> Option<Choice> {
        let actor = profile.person;
        let definition = owner
            .blueprint(profile.blueprint)
            .expect("validated profile");
        if profile.propose && profile.proposed_site.is_none() {
            return Some(Choice::Propose {
                region,
                blueprint: definition.id,
            });
        }
        let carrying = material_quantity(
            self.core.physical.custody(Place::Person(actor)),
            definition.kit,
        );
        let own = profile
            .proposed_site
            .and_then(|site| owner.projects.get(&site))
            .filter(|project| project.region == region);
        own.into_iter()
            .map(|project| project.site)
            .chain(
                self.construction_clock
                    .nearby(region, definition.id)
                    .take(NEARBY_PROJECTS),
            )
            .find_map(|site| {
                let project = &owner.projects[&site];
                if project.proposer != actor
                    && profile.min_affinity.is_some_and(|minimum| {
                        opinions.map_or(0, |opinions| opinions.affinity(actor, project.proposer))
                            < minimum
                    })
                {
                    return None;
                }
                let stored = material_quantity(
                    self.core.physical.custody(Place::Site(site)),
                    definition.kit,
                );
                if profile.contribute && carrying != 0 && stored < definition.quantity {
                    Some(Choice::Contribute {
                        site,
                        good: definition.kit,
                        amount: carrying.min(definition.quantity - stored),
                    })
                } else if profile.labor && project.labor.is_none() && stored >= definition.quantity
                {
                    Some(Choice::Labor { site })
                } else {
                    None
                }
            })
    }

    fn apply_project_choices(&mut self, chosen: Vec<(u64, Choice)>) -> Result<Vec<Event>, String> {
        let now = self.core.simulated_millis();
        let owner = self
            .construction
            .as_ref()
            .expect("choices require construction");
        let facilities = &self
            .sites
            .as_ref()
            .ok_or("construction requires work sites")?
            .facilities;
        let first_id = facilities.next_id;
        let mut proposals = Vec::new();
        let mut contributions = Vec::new();
        let mut workers = Vec::new();
        for (actor, choice) in chosen {
            match choice {
                Choice::Propose { region, blueprint } => proposals.push((actor, region, blueprint)),
                Choice::Contribute { site, good, amount } => {
                    contributions.push((actor, site, good, amount))
                }
                Choice::Labor { site } => workers.push((site, actor)),
            }
        }
        let next_id = first_id
            .checked_add(proposals.len() as u64)
            .ok_or("construction site identity overflow")?;
        let new_sites: Vec<_> = proposals
            .par_iter()
            .enumerate()
            .map(|(offset, &(actor, region, blueprint))| {
                let definition = owner.blueprint(blueprint).expect("validated profile");
                let site = first_id + offset as u64;
                let capacity = self
                    .core
                    .physical
                    .footprints()
                    .units(definition.kit)
                    .checked_mul(definition.quantity)
                    .ok_or("construction project storage overflow")?;
                let holder = Container::new(Place::Site(site), capacity, Vec::new())?;
                let project = Project {
                    site,
                    region,
                    blueprint,
                    proposer: actor,
                    remaining_millis: definition.assembly_millis.expect("staged blueprint").get(),
                    labor: None,
                };
                Ok::<_, String>((project, holder))
            })
            .collect::<Result<_, _>>()?;
        workers.par_sort_unstable();
        workers.dedup_by_key(|(site, _)| *site);
        if workers.iter().any(|(site, _)| {
            now.checked_add(u128::from(owner.projects[site].remaining_millis))
                .is_none()
        }) {
            return Err("construction deadline overflow".into());
        }
        let actions: Vec<_> = contributions
            .par_iter()
            .map(|&(actor, site, good, quantity)| {
                movement(
                    actor,
                    Place::Person(actor),
                    Some(Place::Site(site)),
                    good,
                    quantity,
                )
            })
            .collect();
        let (projects, holders): (Vec<_>, Vec<_>) = new_sites.into_iter().unzip();
        let mut events = Vec::new();
        if !actions.is_empty() || !holders.is_empty() {
            let mut draft = self
                .core
                .physical
                .prepare_interval_transfer(&actions, self.core.seed)?;
            if !holders.is_empty() {
                self.core
                    .physical
                    .add_interval_site_custody(&mut draft, holders)?;
            }
            contributions.par_sort_unstable_by_key(|&(actor, ..)| actor);
            events.par_extend(draft.transactions().par_iter().filter_map(|row| {
                if !row.accepted {
                    return None;
                }
                let index = contributions
                    .binary_search_by_key(&row.id, |&(actor, ..)| actor)
                    .ok()?;
                let (actor, site, _, quantity) = contributions[index];
                let mut event = owner.projects[&site].event(now, actor, Outcome::Contributed);
                event.contributed = Some(quantity);
                Some(event)
            }));
            self.commit_project_material_transfer(draft)?;
        }
        let owner = self
            .construction
            .as_mut()
            .expect("choices require construction");
        self.sites
            .as_mut()
            .expect("work sites checked")
            .facilities
            .next_id = next_id;
        for project in projects {
            let index = owner
                .project_initiatives
                .binary_search_by_key(&project.proposer, |row| row.person)
                .expect("known builder");
            owner.project_initiatives[index].proposed_site = Some(project.site);
            events.push(project.event(now, project.proposer, Outcome::Proposed));
            self.construction_clock.add(&project);
            owner.projects.insert(project.site, project);
        }
        for (site, actor) in workers {
            let project = owner.projects.get_mut(&site).expect("known project");
            let labor = project.begin(actor, now)?;
            self.construction_clock.insert(site, labor);
            events.push(project.event(now, actor, Outcome::WorkStarted));
        }
        events.par_sort_unstable_by_key(|event| (event.site, event.actor));
        if !events.is_empty() {
            self.work_checked_revision = None;
        }
        Ok(events)
    }

    pub(super) fn commit_project_material_transfer(
        &mut self,
        draft: IntervalConsumptionDraft,
    ) -> Result<(), String> {
        let tools = self.stage_tools(&[], None, draft.item_updates())?;
        let writing = self.stage_written_page_removals(draft.item_updates());
        self.core.physical.commit_interval_consumption(draft)?;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        Ok(())
    }
}
