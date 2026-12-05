//! Parallel cultivation over real seed and dated harvest custody.
pub mod amendment;
pub mod elapsed_actions;
pub mod content;
pub mod elapsed_growth;
mod evaporation;
pub mod genetics;
pub mod irrigation;
pub mod opportunities;
pub mod provenance;
pub mod reproduction;
pub mod requests;
pub mod soil;
pub mod wild_plants;
use game_economy_person::Person;
use game_lot_content::Catalog;
use game_lot_runtime::Events;
use game_lots::{Movement, Place, Transaction, View};
use game_opinions::Opinions;
use game_production_model::{Amount, Good};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub id: u32,
    pub seed: u32,
    pub seed_quantity: u64,
    pub output: u32,
    pub output_quantity: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub byproducts: Vec<Amount>,
    pub growth_ticks: u32,
}
impl Crop {
    fn harvest_amounts(&self) -> impl Iterator<Item = Amount> + '_ {
        std::iter::once(Amount {
            good: self.output,
            quantity: self.output_quantity,
        }).chain(self.byproducts.iter().cloned())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Fallow,
    Growing,
    Ripe,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub id: u64,
    pub region: u64,
    pub crop: u32,
    pub phase: Phase,
    pub remaining: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub person: u64,
    pub willing: bool,
    /// Optional personal inclination to stop ordinary farming above this hunger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunger_limit: Option<u32>,
    #[serde(default)]
    pub pressured_by: Option<u64>,
    #[serde(default)]
    pub pressure_threshold: Option<u64>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agriculture {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_clock: Option<elapsed_actions::Clock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub growth_clock: Option<elapsed_growth::GrowthClock>,
    /// Optional physical seed history for currently planted fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<provenance::Provenance>,
    /// Founders may pass on a personal inclination, not social pressure.
    #[serde(default)]
    pub inherit_births: bool,
    /// Optional personal requests for specific cultivation actions.
    #[serde(default)]
    pub requests: Option<requests::Requests>,
    #[serde(default)]
    pub soil: Option<soil::Soil>,
    pub crops: Vec<Crop>,
    pub fields: Vec<Field>,
    pub policies: Vec<Policy>,
    /// Retained for loading older content; ordinary cultivation and requests
    /// no longer use a shared hunger cutoff.
    pub max_hunger: u32,
}
impl Clone for Agriculture {
    fn clone(&self) -> Self {
        Self {
            action_clock: self.action_clock,
            growth_clock: self.growth_clock.clone(),
            provenance: self.provenance.clone(),
            inherit_births: self.inherit_births,
            requests: self.requests.clone(),
            soil: self.soil.clone(),
            crops: self.crops.par_iter().cloned().collect(),
            fields: self.fields.par_iter().cloned().collect(),
            policies: self.policies.par_iter().cloned().collect(),
            max_hunger: self.max_hunger,
        }
    }
}

/// Actual newborns may inherit a parent's inclination, never another person's pressure.
pub fn enroll(
    owner: Option<&mut Agriculture>,
    family: Option<&game_families::Families>,
    batch: game_families::BirthBatch<'_>,
) {
    let Some((owner, family)) = owner
        .zip(family)
        .filter(|(owner, family)| owner.inherit_births && family.rules.enroll_births)
    else {
        return;
    };
    let newborns: Vec<_> = family
        .members
        .par_iter()
        .filter(|member| batch.contains(member))
        .collect();
    if newborns.is_empty() {
        return;
    }
    let mut policies: Vec<_> = owner.policies.par_iter().collect();
    policies.par_sort_unstable_by_key(|policy| policy.person);
    let newborns: Vec<_> = newborns
        .into_par_iter()
        .filter_map(|member| {
            if policies
                .binary_search_by_key(&member.id, |policy| policy.person)
                .is_ok()
            {
                return None;
            }
            let parent = member.parents.iter().find_map(|id| {
                policies
                    .binary_search_by_key(id, |policy| policy.person)
                    .ok()
                    .map(|i| policies[i])
            })?;
            Some(Policy {
                person: member.id,
                willing: parent.willing,
                hunger_limit: parent.hunger_limit,
                pressured_by: None,
                pressure_threshold: None,
            })
        })
        .collect();
    owner.policies.par_extend(newborns);
}

impl Agriculture {
    pub fn observes_planting_denials(&self, events: &Events) -> bool {
        self.provenance.as_ref().is_some_and(|owner| owner.observes_planting_denials(events))
    }

    pub fn set_choice(
        &self,
        people: &[Person],
        person: u64,
        willing: bool,
    ) -> Result<Self, String> {
        if people
            .binary_search_by_key(&person, |row| row.id)
            .ok()
            .is_none_or(|index| people[index].health == 0)
        {
            return Err("unknown or dead person".into());
        }
        let mut next = self.clone();
        if let Some(policy) = next.policies.iter_mut().find(|row| row.person == person) {
            policy.willing = willing;
        } else {
            next.policies.push(Policy {
                person,
                willing,
                hunger_limit: None,
                pressured_by: None,
                pressure_threshold: None,
            });
        }
        Ok(next)
    }
    pub fn validate(&self, people: &[Person], goods: &[Good], view: &View) -> Result<(), String> {
        if let Some(genetics) = self.provenance.as_ref().and_then(|owner| owner.genetics.as_ref())
            && !genetics.pollen_corridors.is_empty()
        {
            let regions: HashSet<_> = self.fields.iter().map(|field| field.region).collect();
            if genetics.pollen_corridors.iter().any(|path| {
                !regions.contains(&path.source) || !regions.contains(&path.destination)
            }) {
                return Err("pollen corridor requires cultivated regions at both ends".into());
            }
        }
        if let Some(clock) = self.action_clock {
            clock.validate()?;
            if self.growth_clock.is_none() {
                return Err("elapsed cultivation actions require elapsed crop growth".into());
            }
        }
        if let Some(clock) = &self.growth_clock {
            clock.validate(&self.fields)?;
        }
        let ids: HashSet<_> = people.par_iter().map(|p| p.id).collect();
        let goods: HashSet<_> = goods.par_iter().map(|g| g.id).collect();
        let mut crops: Vec<_> = self.crops.par_iter().collect();
        if crops.par_windows(2).any(|p| p[0].id > p[1].id) {
            crops.par_sort_unstable_by_key(|c| c.id);
        }
        let mut fields: Vec<_> = self.fields.par_iter().map(|f| f.id).collect();
        fields.par_sort_unstable();
        let mut policies: Vec<_> = self.policies.par_iter().map(|p| p.person).collect();
        policies.par_sort_unstable();
        if crops.first().is_some_and(|c| c.id == 0)
            || fields.first() == Some(&0)
            || crops.par_windows(2).any(|p| p[0].id == p[1].id)
            || fields.par_windows(2).any(|p| p[0] == p[1])
            || policies.par_windows(2).any(|p| p[0] == p[1])
            || self.crops.par_iter().any(|c| {
                !goods.contains(&c.seed)
                    || !goods.contains(&c.output)
                    || c.seed_quantity == 0
                    || c.output_quantity == 0
                    || c.growth_ticks == 0
                    || c.byproducts.windows(2).any(|pair| pair[0].good >= pair[1].good)
                    || c.byproducts.iter().any(|amount| {
                        amount.quantity == 0 || amount.good == c.seed || amount.good == c.output
                            || !goods.contains(&amount.good)
                    })
            })
            || self.policies.par_iter().any(|p| {
                !ids.contains(&p.person)
                    || p.pressured_by
                        .is_some_and(|id| id == p.person || !ids.contains(&id))
                    || p.pressure_threshold == Some(0)
                    || p.pressured_by.is_some() != p.pressure_threshold.is_some()
            })
            || self.fields.par_iter().any(|f| {
                let crop = crops
                    .binary_search_by_key(&f.crop, |c| c.id)
                    .ok()
                    .map(|i| crops[i]);
                crop.is_none_or(|c| {
                    view.container(Place::Stock {
                        region: f.region,
                        good: c.seed,
                    })
                    .is_none()
                        || c.harvest_amounts().any(|amount| {
                            view.container(Place::Stock { region: f.region, good: amount.good }).is_none()
                        })
                        || match f.phase {
                            Phase::Growing => {
                                f.remaining == 0
                                    || f.remaining
                                        > self
                                            .provenance
                                            .as_ref()
                                            .and_then(|owner| owner.genetics.as_ref())
                                            .map_or(c.growth_ticks, |genetics| {
                                                genetics.maximum_duration(c.growth_ticks)
                                            })
                            }
                            _ => f.remaining != 0,
                        }
                })
            })
        {
            return Err("invalid cultivation state".into());
        }
        if let Some(requests) = &self.requests {
            requests.validate(&ids, &fields)?;
            if let Some(clock) = self.action_clock {
                requests.validate_clock(clock)?;
            }
            if requests
                .offer_values
                .par_iter()
                .any(|row| !goods.contains(&row.good))
            {
                return Err("invalid cultivation offer good".into());
            }
        }
        if let Some(soil) = &self.soil {
            soil.validate(&fields)?;
            if let Some(amendment) = &soil.amendment {
                amendment.validate(&ids, &goods, soil)?;
            }
        }
        if let Some(provenance) = &self.provenance {
            provenance.validate(&self.fields, &self.crops, &ids, view.boundary)?;
        }
        Ok(())
    }
}
#[macro_export]
macro_rules! validate_world {
    ($state:expr, $physical:expr, $view:expr) => {
        if let Some(agriculture) = &$state.agriculture {
            agriculture.validate(&$state.people, $physical.goods(), &$view)?;
        }
    };
}
#[macro_export]
macro_rules! cultivation_methods {
    () => {
        /// Tell the addressed person that a prior personal request is withdrawn.
        pub fn withdraw_cultivation_request(
            &mut self,
            person: u64,
            request: u64,
        ) -> Result<(), String> {
            game_economy_campaign::preflight!(self);
            let draft = self.prepare_interaction(
                None,
                None,
                None,
                Some(
                    game_economy_interaction::PhysicalChoice::WithdrawCultivation {
                        person,
                        request,
                    },
                ),
            )?;
            self.commit(draft)?;
            Ok(())
        }
        /// Personally answer one received request; acceptance attempts the specified action.
        pub fn respond_cultivation_request(
            &mut self,
            person: u64,
            request: u64,
            accept: bool,
        ) -> Result<game_economy_agriculture::requests::Outcome, String> {
            game_economy_campaign::preflight!(self);
            let draft = self.prepare_interaction(
                None,
                None,
                None,
                Some(
                    game_economy_interaction::PhysicalChoice::RespondCultivation {
                        person,
                        request,
                        accept,
                    },
                ),
            )?;
            self.commit(draft)?;
            self.agriculture
                .as_ref()
                .and_then(|owner| owner.requests.as_ref())
                .and_then(|owner| owner.events.iter().find(|event| event.request == request))
                .map(|event| event.outcome)
                .ok_or_else(|| "missing cultivation request outcome".into())
        }
        pub fn set_farming_choice(&mut self, person: u64, willing: bool) -> Result<(), String> {
            let next = self
                .agriculture
                .as_ref()
                .ok_or("cultivation is disabled")?
                .set_choice(&self.people, person, willing)?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            self.agriculture = Some(next);
            self.epoch = epoch;
            Ok(())
        }
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harvest {
    pub person: u64,
    pub field: u64,
    pub products: Vec<Amount>,
}

pub struct Plan {
    boundary: bool,
    action_review: Option<elapsed_actions::Review>,
    pub actors: Vec<u64>,
    pub requesters: Vec<u64>,
    pub plant: Vec<Transaction>,
    pub harvest: Vec<Transaction>,
    pub uses: Vec<game_economy_claims::Use>,
    fields: Vec<Field>,
    pub changes: Vec<(u64, u64, Phase, u32)>,
    requests: Option<requests::Prepared>,
    track_seeds: bool,
    maturations: Option<reproduction::Maturations>,
}
impl Plan {
    pub fn advances_review(&self) -> bool {
        self.action_review.is_some()
    }
}
pub fn append_planting(plan: &mut Option<Plan>, actions: &mut Vec<Transaction>) -> Vec<u64> {
    plan.as_mut().map_or_else(Vec::new, |plan| {
        let compact = if plan.track_seeds {
            Vec::new()
        } else {
            plan.plant.par_iter().map(|row| row.id).collect()
        };
        actions.append(&mut plan.plant);
        compact
    })
}
pub fn physical_growth<'a>(
    plan: Option<&'a Plan>,
    compact: &'a [u64],
) -> game_lot_runtime::Growth<'a> {
    game_lot_runtime::Growth {
        harvest: plan.map_or(&[], |plan| plan.harvest.as_slice()),
        animal_yield: &[],
        animal_products: &[],
        writing: &[],
        gathered: &[],
        compact_consumption: compact,
    }
}
pub fn publish_optional(
    plan: Option<Plan>,
    owner: Option<&Agriculture>,
    events: &Events,
) -> Result<Option<Agriculture>, String> {
    plan.map(|plan| plan.publish(owner.ok_or("missing cultivation owner")?, events))
        .transpose()
}
pub struct Context<'a> {
    pub agriculture: &'a Agriculture,
    pub agreement_evidence: Option<(&'a game_agreements::Agreements, u64)>,
    pub people: &'a [Person],
    pub opinions: Option<&'a Opinions>,
    pub claims: Option<&'a game_economy_claims::Index<'a>>,
    pub busy: &'a [u64],
    pub contact_blocked: &'a [u64],
    pub catalog: &'a Catalog,
    pub view: &'a View,
    pub lot_instant: u64,
    pub tick: u64,
    pub manual: Option<(u64, u64)>,
    pub manual_response: Option<(u64, u64, bool)>,
    pub manual_withdrawal: Option<(u64, u64)>,
    pub reserved_field: Option<u64>,
    pub season: Option<&'a game_environment::Season>,
}
#[derive(Clone, Copy)]
enum Preparation {
    Boundary,
    PersonalChoice,
    ElapsedReview(elapsed_actions::Review),
}

impl Context<'_> {
    fn harvest_quantity(&self, field: u64, base: u64) -> u64 {
        self.agriculture.soil.as_ref().map_or(base, |soil| soil.yield_quantity(field, base))
    }

    pub fn prepare(&self, base: u64) -> Result<Plan, String> {
        self.prepare_choices(base, &[], &[], &[])
    }

    /// Admit exact personal intentions alongside legacy and requested work.
    /// Choice-controlled people never receive an implicit substitute.
    pub fn prepare_choices(
        &self,
        base: u64,
        selected: &[opportunities::Opportunity],
        choice_people: &[u64],
        selected_blocked: &[u64],
    ) -> Result<Plan, String> {
        self.prepare_work(base, selected, choice_people, selected_blocked, Preparation::Boundary, None)
    }

    /// Stage the competing intentions that actually won their personal decision round.
    pub fn prepare_elapsed(
        &self,
        selected: &[opportunities::Opportunity],
        actors: &[u64],
    ) -> Result<Plan, String> {
        self.prepare_work(1, selected, actors, self.busy, Preparation::PersonalChoice, None)
    }

    /// Reconsider voluntary policies and requests alongside exact individual choices.
    pub fn prepare_elapsed_review(
        &self,
        selected: &[opportunities::Opportunity],
        choice_people: &[u64],
        selected_blocked: &[u64],
        review: elapsed_actions::Review,
    ) -> Result<Plan, String> {
        self.prepare_work(1, selected, choice_people, selected_blocked, Preparation::ElapsedReview(review), None)
    }

    /// A controlled character may plant a specifically chosen batch from their own cargo.
    pub fn prepare_controlled_elapsed(&self, carried_batch: Option<u64>) -> Result<Plan, String> {
        if self.manual.is_none() || carried_batch == Some(0) {
            return Err("invalid controlled cultivation choice".into());
        }
        self.prepare_work(1, &[], &[], self.busy, Preparation::PersonalChoice, carried_batch)
    }

    fn prepare_work(
        &self,
        base: u64,
        selected: &[opportunities::Opportunity],
        choice_people: &[u64],
        selected_blocked: &[u64],
        preparation: Preparation,
        carried_batch: Option<u64>,
    ) -> Result<Plan, String> {
        let boundary = matches!(preparation, Preparation::Boundary);
        let action_review = match preparation {
            Preparation::ElapsedReview(review) => Some(review),
            _ => None,
        };
        let ordinary = action_review.is_some() || (boundary && self.agriculture.action_clock.is_none());
        if selected.par_windows(2).any(|p| p[0].person >= p[1].person)
            || choice_people.par_windows(2).any(|p| p[0] >= p[1])
            || selected_blocked.par_windows(2).any(|p| p[0] >= p[1])
        {
            return Err("invalid selected cultivation intentions".into());
        }
        let mut selected_fields: Vec<_> = selected.par_iter().map(|row| row.field).collect();
        selected_fields.par_sort_unstable();
        if selected_fields.par_windows(2).any(|p| p[0] == p[1]) {
            return Err("duplicate selected cultivation field".into());
        }
        #[cfg(feature = "profile")]
        let mut phase = game_diagnostics::span("agriculture.workers");
        let manual = if let Some((actor, field)) = self.manual {
            let person = self
                .people
                .binary_search_by_key(&actor, |p| p.id)
                .ok()
                .map(|i| &self.people[i])
                .ok_or("unknown person")?;
            let field = self
                .agriculture
                .fields
                .iter()
                .find(|f| f.id == field)
                .ok_or("unknown field")?;
            if !person.controlled
                || person.health == 0
                || person.region != Some(field.region)
                || field.phase == Phase::Growing
                || (carried_batch.is_some() && field.phase != Phase::Fallow)
                || self.season.is_some_and(|season| match field.phase {
                    Phase::Fallow => !season.planting_allowed,
                    Phase::Ripe => !season.harvest_allowed,
                    Phase::Growing => false,
                })
            {
                return Err("person cannot cultivate this field now".into());
            }
            Some((field, actor))
        } else {
            None
        };
        let mut crops: Vec<_> = self.agriculture.crops.par_iter().collect();
        if crops.par_windows(2).any(|p| p[0].id > p[1].id) {
            crops.par_sort_unstable_by_key(|c| c.id);
        }
        let mut policies: Vec<_> = if ordinary {
            self.agriculture.policies.par_iter().collect()
        } else {
            Vec::new()
        };
        if policies.par_windows(2).any(|p| p[0].person > p[1].person) {
            policies.par_sort_unstable_by_key(|p| p.person);
        }
        let opinions = self.opinions.filter(|_| ordinary).map(Opinions::index);
        if (self.manual_response.is_some() || self.manual_withdrawal.is_some())
            && self.agriculture.requests.is_none()
        {
            return Err("cultivation requests are disabled".into());
        }
        let requested = self
            .agriculture
            .requests
            .as_ref()
            .filter(|_| ordinary)
            .map(|owner| requests::prepare(owner, self, opinions.as_ref(), &selected_fields, action_review))
            .transpose()?;
        let ordinary_people = if policies.is_empty() {
            &[]
        } else {
            self.people
        };
        let mut workers: Vec<_> = ordinary_people
            .par_iter()
            .filter_map(|person| {
                if person.controlled
                    || person.health == 0
                    || choice_people.binary_search(&person.id).is_ok()
                    || self.busy.binary_search(&person.id).is_ok()
                    || requested
                        .as_ref()
                        .is_some_and(|plan| plan.reserved.binary_search(&person.id).is_ok())
                {
                    return None;
                }
                let policy = policies
                    .binary_search_by_key(&person.id, |p| p.person)
                    .ok()
                    .map(|i| policies[i])?;
                if policy
                    .hunger_limit
                    .is_some_and(|limit| person.hunger > limit)
                {
                    return None;
                }
                let pressured = policy
                    .pressured_by
                    .zip(policy.pressure_threshold)
                    .is_some_and(|(other, threshold)| {
                        opinions.as_ref().is_some_and(|index| {
                            let (fear, obligation) = index.feelings(person.id, other);
                            fear.saturating_add(obligation) >= threshold
                        })
                    });
                (policy.willing || pressured).then_some((person.region?, person.id))
            })
            .collect();
        if workers.par_windows(2).any(|p| p[0] > p[1]) {
            workers.par_sort_unstable();
        }
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("agriculture.fields");
        }
        let ordinary_fields = if workers.is_empty() {
            &[][..]
        } else {
            self.agriculture.fields.as_slice()
        };
        let mut candidates: Vec<_> = ordinary_fields
            .par_iter()
            .filter(|field| {
                if manual.is_some_and(|(chosen, _)| chosen.id == field.id) {
                    return false;
                }
                if self.reserved_field == Some(field.id) {
                    return false;
                }
                if selected_fields.binary_search(&field.id).is_ok() {
                    return false;
                }
                if requested
                    .as_ref()
                    .is_some_and(|plan| plan.fields.binary_search(&field.id).is_ok())
                {
                    return false;
                }
                let crop = crops
                    .binary_search_by_key(&field.crop, |row| row.id)
                    .ok()
                    .map(|i| crops[i]);
                crop.is_some_and(|crop| match field.phase {
                    Phase::Growing => false,
                    Phase::Fallow if self.season.is_some_and(|s| !s.planting_allowed) => false,
                    Phase::Ripe if self.season.is_some_and(|s| !s.harvest_allowed) => false,
                    Phase::Fallow => self
                        .view
                        .container(Place::Stock {
                            region: field.region,
                            good: crop.seed,
                        })
                        .is_some_and(|stock| stock.quantity(crop.seed) >= crop.seed_quantity),
                    Phase::Ripe => crop.harvest_amounts().all(|amount| {
                        self.view.container(Place::Stock { region: field.region, good: amount.good })
                            .is_some_and(|stock| {
                                let quantity = self.harvest_quantity(field.id, amount.quantity);
                                self.view.remaining_quantity(stock, amount.good) >= quantity
                            })
                    }),
                })
            })
            .collect();
        let key = |f: &&Field| (f.region, f.phase != Phase::Ripe, f.id);
        if candidates.par_windows(2).any(|p| key(&p[0]) > key(&p[1])) {
            candidates.par_sort_unstable_by_key(key);
        }
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("agriculture.match");
        }
        let mut picked: Vec<_> = candidates
            .par_chunk_by(|a, b| a.region == b.region)
            .flat_map(|group| {
                let first = workers.partition_point(|row| row.0 < group[0].region);
                let last = workers.partition_point(|row| row.0 <= group[0].region);
                if let Some(claims) = self.claims {
                    return game_economy_claims::match_pairs(
                        group,
                        &workers[first..last],
                        |field, worker| {
                            if !claims.allows_field(worker.1, field.id, None) {
                                return false;
                            }
                            if field.phase != Phase::Fallow {
                                return true;
                            }
                            let crop = crops[crops
                                .binary_search_by_key(&field.crop, |c| c.id)
                                .expect("validated crop")];
                            claims.allows(worker.1, field.region, crop.seed)
                        },
                    )
                    .into_par_iter()
                    .map(|(field, worker)| (field, worker.1))
                    .collect::<Vec<_>>()
                    .into_par_iter();
                }
                group
                    .par_iter()
                    .zip(workers[first..last].par_iter())
                    .map(|(field, worker)| (*field, worker.1))
                    .collect::<Vec<_>>()
                    .into_par_iter()
            })
            .collect();
        picked.extend(manual);
        if let Some(requested) = &requested {
            let mut fields: Vec<_> = self.agriculture.fields.par_iter().collect();
            fields.par_sort_unstable_by_key(|field| field.id);
            picked.par_extend(requested.attempts.par_iter().map(|attempt| {
                let field = fields[fields
                    .binary_search_by_key(&attempt.field, |field| field.id)
                    .expect("validated field")];
                (field, attempt.worker)
            }));
        }
        let mut by_id: Vec<_> = if selected.is_empty() {
            Vec::new()
        } else {
            self.agriculture.fields.par_iter().collect()
        };
        if by_id.par_windows(2).any(|p| p[0].id > p[1].id) {
            by_id.par_sort_unstable_by_key(|field| field.id);
        }
        picked.par_extend(selected.par_iter().filter_map(|intent| {
            if choice_people.binary_search(&intent.person).is_err()
                || selected_blocked.binary_search(&intent.person).is_ok()
                || self
                    .manual
                    .is_some_and(|(person, field)| person == intent.person || field == intent.field)
                || self.reserved_field == Some(intent.field)
                || requested.as_ref().is_some_and(|plan| {
                    plan.reserved.binary_search(&intent.person).is_ok()
                        || plan.fields.binary_search(&intent.field).is_ok()
                })
            {
                return None;
            }
            let person = self
                .people
                .binary_search_by_key(&intent.person, |person| person.id)
                .ok()
                .map(|i| &self.people[i])?;
            let field = by_id
                .binary_search_by_key(&intent.field, |field| field.id)
                .ok()
                .map(|i| by_id[i])?;
            let crop = crops
                .binary_search_by_key(&field.crop, |crop| crop.id)
                .ok()
                .map(|i| crops[i])?;
            if person.controlled
                || person.health == 0
                || person.region != Some(intent.region)
                || field.region != intent.region
                || field.crop != intent.crop
                || field.phase != intent.phase
                || self.season.is_some_and(|season| match field.phase {
                    Phase::Fallow => !season.planting_allowed,
                    Phase::Ripe => !season.harvest_allowed,
                    Phase::Growing => true,
                })
                || self
                    .claims
                    .is_some_and(|claims| !claims.allows_field(person.id, field.id, None))
            {
                return None;
            }
            match (field.phase, intent.planting) {
                (Phase::Fallow, Some(seed))
                    if seed.good == crop.seed
                        && seed.quantity == crop.seed_quantity
                        && self.claims.is_none_or(|claims| {
                            claims.allows(person.id, field.region, seed.good)
                        }) => {}
                (Phase::Ripe, None) => {}
                _ => return None,
            }
            Some((field, person.id))
        }));
        // An authored personal profile can choose a particular batch or
        // decline an ordinary planting. Controlled and requested actions
        // retain their existing independent response paths.
        let seed_choice = |field: &Field, worker: u64| {
            if field.phase != Phase::Fallow
                || manual.is_some_and(|(_, person)| person == worker)
                || requested
                    .as_ref()
                    .is_some_and(|plan| plan.fields.binary_search(&field.id).is_ok())
            {
                return None;
            }
            self.agriculture
                .provenance
                .as_ref()
                .and_then(|owner| owner.choose(worker))
        };
        picked = picked
            .into_par_iter()
            .filter(|(field, worker)| {
                selected
                    .binary_search_by_key(worker, |row| row.person)
                    .is_ok()
                    || seed_choice(field, *worker) != Some(None)
            })
            .collect();
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("agriculture.actions");
        }
        let count = u64::try_from(picked.len()).map_err(|_| "cultivation action overflow")?;
        base.checked_add(count)
            .ok_or("cultivation action overflow")?;
        let plans: Vec<_> = picked
            .par_iter()
            .enumerate()
            .map(|(index, &(field, worker))| -> Result<_, String> {
                let action = base + index as u64;
                let crop = crops[crops
                    .binary_search_by_key(&field.crop, |row| row.id)
                    .map_err(|_| "unknown crop")?];
                let chosen_batch =
                    carried_batch.filter(|_| manual.is_some_and(|(_, person)| person == worker));
                let (plant, harvest, phase, remaining) = match field.phase {
                    Phase::Fallow => (
                        Some(Transaction {
                            id: action,
                            movements: vec![Movement {
                                batch: chosen_batch.or_else(|| {
                                    selected
                                        .binary_search_by_key(&worker, |row| row.person)
                                        .ok()
                                        .map(|index| {
                                            selected[index].planting.and_then(|seed| seed.batch)
                                        })
                                        .unwrap_or_else(|| seed_choice(field, worker).flatten())
                                }),
                                item: None,
                                id: action,
                                from: chosen_batch.map_or(
                                    Place::Stock {
                                        region: field.region,
                                        good: crop.seed,
                                    },
                                    |_| Place::Person(worker),
                                ),
                                to: None,
                                good: crop.seed,
                                quantity: crop.seed_quantity,
                            }],
                            creations: vec![],
                        }),
                        None,
                        Phase::Growing,
                        crop.growth_ticks,
                    ),
                    Phase::Ripe => {
                        let mut creations = crop.harvest_amounts().map(|amount| {
                            self.catalog.creation(
                                action,
                                Place::Stock { region: field.region, good: amount.good },
                                amount.good,
                                self.harvest_quantity(field.id, amount.quantity),
                                self.lot_instant,
                            )
                        }).collect::<Result<Vec<_>, _>>()?;
                        if let Some(owner) = &self.agriculture.provenance
                            && owner
                                .genetics
                                .as_ref()
                                .is_some_and(|genetics| genetics.reproduction.is_some())
                        {
                            let planting = owner
                                .plantings
                                .binary_search_by_key(&field.id, |row| row.field)
                                .ok()
                                .map(|index| &owner.plantings[index])
                                .ok_or("missing mature seed provenance")?;
                            let offspring = planting
                                .offspring
                                .as_ref()
                                .ok_or("missing mature seed offspring")?;
                            for child in offspring {
                                let mut creation = self.catalog.creation(
                                    action,
                                    Place::Stock {
                                        region: field.region,
                                        good: crop.seed,
                                    },
                                    crop.seed,
                                    child.quantity,
                                    self.lot_instant,
                                )?;
                                creation.lot.batch = Some(child.batch);
                                creations.push(creation);
                            }
                        }
                        (
                            None,
                            Some(Transaction {
                                id: action,
                                movements: vec![],
                                creations,
                            }),
                            Phase::Fallow,
                            0,
                        )
                    }
                    Phase::Growing => return Err("growing field selected".into()),
                };
                Ok((worker, field.id, action, phase, remaining, plant, harvest))
            })
            .collect::<Result<_, _>>()?;
        let uses = if self.claims.is_some() {
            plans
                .par_iter()
                .filter_map(|(worker, _, action, _, _, plant, _)| {
                    let movement = plant.as_ref()?.movements.first()?;
                    let Place::Stock { region, good } = movement.from else {
                        return None;
                    };
                    Some(game_economy_claims::Use {
                        action: *action,
                        person: *worker,
                        region,
                        good,
                        quantity: movement.quantity,
                        job: false,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("agriculture.growth");
        }
        let mut fields: Vec<_> = self.agriculture.fields.par_iter().cloned().collect();
        fields
            .par_iter_mut()
            .filter(|f| {
                boundary && self.agriculture.growth_clock.is_none() && f.phase == Phase::Growing
            })
            .for_each(|f| {
                let factor = self.season.map_or(1000, |s| {
                    if s.tending_allowed {
                        s.food_growth_per_thousand
                    } else {
                        0
                    }
                });
                let genetic_factor = self
                    .season
                    .and_then(|season| {
                        let provenance = self.agriculture.provenance.as_ref()?;
                        let genetics = provenance.genetics.as_ref()?;
                        let index = provenance
                            .plantings
                            .binary_search_by_key(&f.id, |row| row.field)
                            .ok()?;
                        Some(
                            genetics
                                .seasonal_factor(&season.name, &provenance.plantings[index].seeds),
                        )
                    })
                    .unwrap_or(1000);
                let factor = u64::from(factor) * u64::from(genetic_factor) / 1000;
                let tick = u128::from(self.tick);
                let growth = ((tick * u128::from(factor) / 1000)
                    - (tick.saturating_sub(1) * u128::from(factor) / 1000))
                    as u32;
                f.remaining = f.remaining.saturating_sub(growth);
                if f.remaining == 0 {
                    f.phase = Phase::Ripe;
                }
            });
        #[cfg(feature = "profile")]
        drop(phase);
        #[cfg(feature = "profile")]
        let _assembly = game_diagnostics::span("agriculture.assemble");
        let (actors, changes): (Vec<_>, Vec<_>) = plans
            .par_iter()
            .map(|(worker, field, action, phase, remaining, _, _)| {
                (*worker, (*field, *action, *phase, *remaining))
            })
            .unzip();
        let (plant, harvest): (Vec<_>, Vec<_>) =
            plans
                .into_par_iter()
                .partition_map(|(_, _, _, _, _, plant, harvest)| match (plant, harvest) {
                    (Some(plant), None) => rayon::iter::Either::Left(plant),
                    (None, Some(harvest)) => rayon::iter::Either::Right(harvest),
                    _ => unreachable!("each cultivation action has exactly one transaction"),
                });
        Ok(Plan {
            boundary,
            action_review,
            track_seeds: self.agriculture.provenance.is_some(),
            maturations: None,
            actors,
            requesters: requested
                .as_ref()
                .map_or_else(Vec::new, |plan| plan.requesters.clone()),
            plant,
            harvest,
            uses,
            changes,
            fields,
            requests: requested,
        })
    }
}
impl Plan {
    /// Preview maturing seed cohorts without allocating or publishing IDs.
    pub fn prepare_maturation(
        &self,
        owner: &Agriculture,
        seed: u64,
    ) -> Result<Option<reproduction::MaturationDraft>, String> {
        let Some(provenance) = &owner.provenance else {
            return Ok(None);
        };
        reproduction::prepare_maturation(&self.fields, provenance, seed)
    }
    /// Attach the identity range reserved by the physical boundary owner.
    pub fn stage_maturation(
        &mut self,
        draft: reproduction::MaturationDraft,
        start: Option<u64>,
    ) -> Result<(), String> {
        if self.maturations.is_some() {
            return Err("seed maturation already staged".into());
        }
        self.maturations = Some(reproduction::assign(draft, start)?);
        Ok(())
    }
    /// Growth uses committed opening moisture; watering takes effect next boundary.
    pub fn gate_dry_growth(&mut self, owner: &Agriculture, irrigation: &irrigation::Irrigation) {
        let mut opening: Vec<_> = owner.fields.par_iter().collect();
        if opening.par_windows(2).any(|pair| pair[0].id > pair[1].id) {
            opening.par_sort_unstable_by_key(|field| field.id);
        }
        self.fields.par_iter_mut().for_each(|field| {
            if irrigation.dry(field.id)
                && let Ok(index) = opening.binary_search_by_key(&field.id, |row| row.id)
                && opening[index].phase == Phase::Growing
            {
                field.phase = opening[index].phase;
                field.remaining = opening[index].remaining;
            }
        });
    }
    pub fn publish(self, owner: &Agriculture, events: &Events) -> Result<Agriculture, String> {
        self.publish_at(owner, events, None)
    }

    pub fn publish_at(
        self,
        owner: &Agriculture,
        events: &Events,
        planted_at_millis: Option<u128>,
    ) -> Result<Agriculture, String> {
        #[cfg(feature = "profile")]
        let _phase = game_diagnostics::span("agriculture.publish");
        self.plant
            .into_par_iter()
            .chain(self.harvest.into_par_iter())
            .for_each(drop);
        let mut decisions: Vec<_> = events.physical_actions.par_iter().collect();
        if decisions.par_windows(2).any(|p| p[0].id > p[1].id) {
            decisions.par_sort_unstable_by_key(|r| r.id);
        }
        if decisions
            .par_windows(2)
            .any(|pair| pair[0].id == pair[1].id)
        {
            return Err("duplicate cultivation outcome".into());
        }
        let provenance = owner
            .provenance
            .as_ref()
            .map(|provenance| {
                let mut next = provenance.stage(
                    &self.changes,
                    &self.actors,
                    events,
                    &decisions,
                    planted_at_millis,
                )?;
                next.reconsider_rejected_plantings(&self.changes, &self.actors, events);
                Ok::<_, String>(next)
            })
            .transpose()?;
        let provenance = match (provenance, self.maturations) {
            (Some(owner), Some(maturations)) => Some(owner.mature(maturations)?),
            (None, Some(_)) => return Err("missing seed provenance owner".into()),
            (owner, None) => owner,
        };
        let mut changes = self.changes;
        if changes.par_windows(2).any(|p| p[0].0 > p[1].0) {
            changes.par_sort_unstable_by_key(|row| row.0);
        }
        let harvested: Vec<_> = if owner.soil.is_some() {
            changes
                .par_iter()
                .filter_map(|&(field, action, phase, _)| {
                    (phase == Phase::Fallow
                        && decisions
                            .binary_search_by_key(&action, |row| row.id)
                            .ok()
                            .is_some_and(|i| decisions[i].accepted))
                    .then_some(field)
                })
                .collect()
        } else {
            Vec::new()
        };
        let fallow = if self.boundary {
            &owner.fields[..]
        } else {
            &[]
        };
        let soil = owner
            .soil
            .as_ref()
            .map(|soil| soil.advance(fallow, &harvested));
        let rows: Vec<_> = self
            .fields
            .into_par_iter()
            .map(|mut field| -> Result<_, String> {
                if let Ok(i) = changes.binary_search_by_key(&field.id, |row| row.0) {
                    let (_, action, phase, remaining) = changes[i];
                    let decision = decisions
                        .binary_search_by_key(&action, |r| r.id)
                        .ok()
                        .map(|i| decisions[i])
                        .ok_or("missing cultivation outcome")?;
                    if decision.accepted {
                        field.phase = phase;
                        field.remaining = remaining;
                        if phase == Phase::Growing
                            && let Some(owner) = &provenance
                            && let Some(genetics) = &owner.genetics
                        {
                            let planting = owner
                                .plantings
                                .binary_search_by_key(&field.id, |row| row.field)
                                .ok()
                                .map(|index| &owner.plantings[index])
                                .ok_or("missing planted seed provenance")?;
                            field.remaining = genetics.duration(remaining, &planting.seeds);
                        }
                    }
                }
                Ok(field)
            })
            .collect::<Result<_, _>>()?;
        let requests = if let Some(prepared) = self.requests {
            Some(prepared.publish(&changes, &decisions)?)
        } else {
            owner.requests.clone()
        };
        Ok(Agriculture {
            action_clock: self.action_review.map(elapsed_actions::Review::committed_clock)
                .or(owner.action_clock),
            growth_clock: owner.growth_clock.clone(),
            provenance,
            inherit_births: owner.inherit_births,
            requests,
            soil,
            crops: owner.crops.par_iter().cloned().collect(),
            fields: rows,
            policies: owner.policies.par_iter().cloned().collect(),
            max_hunger: owner.max_hunger,
        })
    }
}
