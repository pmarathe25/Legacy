//! Physical demolition and recovery of material left in debris.
use super::*;
use game_economy_building::{demolition, salvage};
use game_lots::Place;
use game_personal_choice::{Key, Person as ChoiceProfile};
use personal_choice::{DEMOLITION, SALVAGE};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreSiteChanges {
    pub demolished: Vec<demolition::Event>,
    pub salvaged: Vec<salvage::Event>,
    pub released: Vec<game_economy_confinement::Event>,
}

impl CoreSiteChanges {
    pub(super) fn is_empty(&self) -> bool {
        self.demolished.is_empty() && self.salvaged.is_empty() && self.released.is_empty()
    }

    pub(super) fn attempts(&self, domain: u32) -> Vec<((u64, u64), bool)> {
        let mut attempts: Vec<_> = if domain == DEMOLITION {
            self.demolished
                .par_iter()
                .map(|event| ((event.person, event.site), event.destroyed))
                .collect()
        } else {
            self.salvaged
                .par_iter()
                .map(|event| ((event.person, event.site), event.recovered))
                .collect()
        };
        if attempts.par_windows(2).any(|rows| rows[0].0 > rows[1].0) {
            attempts.par_sort_unstable_by_key(|row| row.0);
        }
        attempts
    }
}

impl CoreHost {
    pub(super) fn site_action_busy(&self, blocked: &[u64]) -> Result<Vec<u64>, String> {
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before acting at a site".into());
        }
        let busy = self.local_walk_exclusions(blocked);
        Ok(self.block_away_from_stock(&busy).unwrap_or(busy))
    }

    pub(super) fn change_sites_autonomously(
        &mut self,
        blocked: &[u64],
        profiles: &[ChoiceProfile],
    ) -> Result<(Vec<u64>, CoreSiteChanges), String> {
        let Some(owner) = &self.construction else {
            return Ok((Vec::new(), CoreSiteChanges::default()));
        };
        if owner.demolition.is_empty() && !owner.materials.par_iter().any(|row| row.debris) {
            return Ok((Vec::new(), CoreSiteChanges::default()));
        }
        let mut busy = self.site_action_busy(blocked)?;
        let fallback = |person, domain| {
            profiles
                .binary_search_by_key(&person, |profile| profile.id)
                .ok()
                .is_none_or(|index| {
                    profiles[index]
                        .preferences
                        .binary_search_by_key(&domain, |row| row.domain)
                        .is_err()
                })
        };
        let salvaged =
            self.recover_site_material(&busy, None, |person| fallback(person, SALVAGE))?;
        let mut actors: Vec<_> = salvaged.par_iter().map(|event| event.person).collect();
        busy.par_extend(actors.par_iter().copied());
        busy.par_sort_unstable();
        busy.dedup();
        let plan = self.demolition_plan(&busy, |person| fallback(person, DEMOLITION))?;
        let mut changes = self.commit_demolition(plan)?;
        actors.par_extend(changes.demolished.par_iter().map(|row| row.person));
        actors.par_sort_unstable();
        changes.salvaged = salvaged;
        Ok((actors, changes))
    }

    fn demolition_plan(
        &self,
        busy: &[u64],
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Result<demolition::Plan, String> {
        let sites = self
            .sites
            .as_ref()
            .ok_or("construction requires physical sites")?;
        let owner = self
            .construction
            .as_ref()
            .ok_or("construction is disabled")?;
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        Ok(demolition::Context {
            policies: &owner.demolition,
            sites: &sites.facilities,
            people: &self.core.people,
            opinions: self.opinions.as_ref(),
            claims: claims.as_ref(),
            busy,
            manual_site: None,
            repair_sites: &[],
            max_hunger: u32::MAX,
            seed: self.core.seed,
            tick: self.core.physical.tick(),
        }
        .prepare_for(self.core.decision_time_key(), allowed))
    }

    fn commit_demolition(&mut self, plan: demolition::Plan) -> Result<CoreSiteChanges, String> {
        if plan.actors.is_empty() {
            return Ok(CoreSiteChanges::default());
        }
        let sites = &self
            .sites
            .as_ref()
            .ok_or("construction requires physical sites")?
            .facilities;
        let mut facilities = sites.clone();
        let demolished = plan.publish(self.core.physical.tick(), sites, None, &mut facilities);
        let released = self.publish_site_demolition(facilities, &demolished)?;
        Ok(CoreSiteChanges {
            demolished,
            released,
            ..Default::default()
        })
    }

    pub(super) fn change_selected_sites(
        &mut self,
        busy: &[u64],
        selected: &[u64],
        domain: u32,
    ) -> Result<CoreSiteChanges, String> {
        if selected.is_empty() {
            return Ok(CoreSiteChanges::default());
        }
        let busy = self.site_action_busy(busy)?;
        let allowed = |person| selected.binary_search(&person).is_ok();
        if domain == DEMOLITION {
            let plan = self.demolition_plan(&busy, allowed)?;
            self.commit_demolition(plan)
        } else {
            let salvaged = self.recover_site_material(&busy, None, allowed)?;
            Ok(CoreSiteChanges {
                salvaged,
                ..Default::default()
            })
        }
    }

    pub(super) fn site_change_candidates(
        &self,
        busy: &[u64],
        include_demolition: bool,
        view_for_salvage: Option<&game_lots::View>,
    ) -> Result<Vec<CoreChoiceIntent>, String> {
        let Some(owner) = &self.construction else {
            return Ok(Vec::new());
        };
        let mut choices = Vec::new();
        if include_demolition && !owner.demolition.is_empty() {
            let plan = self.demolition_plan(busy, |_| true)?;
            let facilities = &self
                .sites
                .as_ref()
                .expect("demolition sites checked")
                .facilities;
            if !plan.actors.is_empty() {
                let bound: HashSet<_> =
                    facilities.bindings.par_iter().map(|row| row.site).collect();
                choices.par_extend(
                    plan.opportunities()
                        .filter(|(_, site)| !bound.contains(site))
                        .map(|(actor, site)| {
                            CoreChoiceIntent::site_action(
                                actor,
                                Key {
                                    domain: DEMOLITION,
                                    action: site,
                                },
                                None,
                            )
                        }),
                );
            }
        }
        if let Some(view) = view_for_salvage
            && !owner.salvaging.is_empty()
        {
            let plan = self.salvage_plan(busy, view, None, |_| true)?;
            choices.par_extend(plan.actions.into_par_iter().filter_map(|transaction| {
                let mut movement = transaction.movements.into_iter().next()?;
                let (Place::Site(site), Some(Place::Person(actor))) = (movement.from, movement.to)
                else {
                    return None;
                };
                movement.id = 0;
                Some(CoreChoiceIntent::site_action(
                    actor,
                    Key {
                        domain: SALVAGE,
                        action: site,
                    },
                    Some(movement),
                ))
            }));
        }
        Ok(choices)
    }

    fn recover_site_material(
        &mut self,
        busy: &[u64],
        manual: Option<salvage::Manual>,
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Result<Vec<salvage::Event>, String> {
        let owner = self
            .construction
            .as_ref()
            .ok_or("site recovery is disabled")?;
        if manual.is_none() && !owner.materials.par_iter().any(|row| row.debris) {
            return Ok(Vec::new());
        }
        let tick = self.core.physical.tick();
        let view = self.core.physical.view(tick)?;
        let plan = self.salvage_plan(busy, &view, manual, allowed)?;
        let mut draft = self
            .core
            .physical
            .prepare_interval_transfer(&plan.actions, self.core.seed)?;
        let outcomes: Vec<_> = draft.transactions().par_iter().copied().collect();
        let recovered = plan.publish_transactions(tick, &outcomes);
        let mut retired = salvage::exhausted(&owner.materials, &view, &recovered);
        if recovered.is_empty() && retired.is_empty() {
            return Ok(recovered);
        }
        retired.par_sort_unstable();
        self.core
            .physical
            .retire_interval_site_custody(&mut draft, retired.clone())?;
        self.core.physical.commit_interval_consumption(draft)?;
        let owner = self.construction.as_mut().expect("construction checked");
        owner
            .materials
            .retain(|row| retired.binary_search(&Place::Site(row.site)).is_err());
        owner.salvage_events = recovered.clone();
        self.work_checked_revision = None;
        Ok(recovered)
    }

    fn salvage_plan(
        &self,
        busy: &[u64],
        view: &game_lots::View,
        manual: Option<salvage::Manual>,
        allowed: impl Fn(u64) -> bool + Sync,
    ) -> Result<salvage::Plan, String> {
        let owner = self
            .construction
            .as_ref()
            .ok_or("construction is disabled")?;
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        salvage::Context {
            policies: if manual.is_some() {
                &[]
            } else {
                &owner.salvaging
            },
            materials: &owner.materials,
            people: &self.core.people,
            view,
            opinions: self.opinions.as_ref(),
            claims: claims.as_ref(),
            busy,
            max_hunger: u32::MAX,
            manual,
        }
        .prepare_for(1, allowed)
    }

    fn publish_site_demolition(
        &mut self,
        facilities: crate::WorkSites,
        events: &[demolition::Event],
    ) -> Result<Vec<game_economy_confinement::Event>, String> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let destroyed: HashSet<_> = events
            .par_iter()
            .filter_map(|event| event.destroyed.then_some(event.site))
            .collect();
        if let Some(exposure) = self.stage_storage_exposure(&destroyed)? {
            self.abandon_work_with_exposure(&[], Some(exposure))?;
        }
        let owner = self.construction.as_mut().expect("construction checked");
        owner.demolition_events = events.to_vec();
        Ok(self.publish_destroyed_sites(facilities, &destroyed))
    }

    pub(super) fn publish_destroyed_sites(
        &mut self,
        facilities: crate::WorkSites,
        destroyed: &HashSet<u64>,
    ) -> Vec<game_economy_confinement::Event> {
        if destroyed.is_empty() {
            return Vec::new();
        }
        if let Some(owner) = &mut self.construction {
            owner.materials.par_iter_mut().for_each(|row| {
                row.debris |= destroyed.contains(&row.site);
            });
        }
        if let Some(transport) = &mut self.local_transport {
            transport.stores.par_iter_mut().for_each(|store| {
                if let Some(structure) = &mut store.structure
                    && destroyed.contains(&structure.site)
                {
                    structure.intact = false;
                }
            });
        }
        let sites = self.sites.as_mut().expect("sites checked");
        if let Some(maintenance) = &mut sites.maintenance {
            maintenance.sync(&facilities);
        }
        sites.facilities = facilities;
        self.work_checked_revision = None;
        if let Some(tactical) = self
            .personal_conflict
            .as_mut()
            .and_then(|owner| owner.tactical.as_mut())
        {
            tactical.remove_structures(destroyed);
        }
        self.release_destroyed_barriers(destroyed)
    }

    pub fn demolish_controlled_site(&mut self, person: u64, site: u64) -> Result<bool, String> {
        let actor = self.controlled_person(person)?;
        let busy = self.site_action_busy(&[])?;
        if self.construction.is_none() {
            return Err("construction is disabled".into());
        }
        let sites = self.sites.as_ref().ok_or("no physical sites")?;
        let index = sites
            .facilities
            .sites
            .binary_search_by_key(&site, |row| row.id)
            .map_err(|_| "unknown physical site")?;
        if actor.region != Some(sites.facilities.sites[index].region)
            || actor.health == 0
            || busy.binary_search(&person).is_ok()
        {
            return Err("acting at a site requires a living available person within reach".into());
        }
        let mut facilities = sites.facilities.clone();
        let destroyed = facilities.destroy_idle(site);
        self.publish_site_demolition(
            facilities,
            &[demolition::Event {
                tick: self.core.physical.tick(),
                person,
                site,
                destroyed,
            }],
        )?;
        Ok(destroyed)
    }

    pub fn salvage_controlled_site(
        &mut self,
        person: u64,
        site: u64,
        good: u32,
        quantity: u64,
    ) -> Result<bool, String> {
        self.controlled_person(person)?;
        let busy = self.site_action_busy(&[])?;
        if busy.binary_search(&person).is_ok() {
            return Err("acting at a site requires an available person within reach".into());
        }
        let recovered = self.recover_site_material(
            &busy,
            Some(salvage::Manual {
                person,
                site,
                good,
                quantity,
            }),
            |_| true,
        )?;
        Ok(recovered[0].recovered)
    }
}
