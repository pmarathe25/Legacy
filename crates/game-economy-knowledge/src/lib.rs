//! Bounded personal observation and reporting over actual dated stock.
use game_economy_person::Person;
use game_families::Families;
use game_knowledge::Observation;
pub use game_knowledge::{
    Knowledge, Mind, Misreport, PersonReport, RecallIndex, RecallTrace, Record, Reporting, Retention, SeenPerson,
    StockSurvey, StockTime,
};
pub use game_knowledge::{episodes, inquiry, queries};
use game_lots::{Place, View};
use game_opinions::Opinions;
use game_production_model::Good;
use game_social::Social;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

fn regions(view: &View) -> HashSet<u64> {
    view.regions().iter().copied().collect()
}
pub fn validate(
    owner: Option<&Knowledge>,
    people: &HashSet<u64>,
    goods: &[Good],
    view: &View,
    now: StockTime,
) -> Result<(), String> {
    if let Some(owner) = owner {
        owner
            .validate_at(people, &regions(view), now)
            .map_err(str::to_owned)?;
        let food: HashSet<_> = goods.iter().filter(|good| good.food.is_some()).map(|good| good.id).collect();
        if owner.minds.par_iter().any(|mind| {
            mind.stock_survey.iter().chain(mind.records.iter().filter_map(|row| row.survey.as_ref()))
                .any(|survey| survey.goods.iter().any(|good| !food.contains(good)))
        }) {
            return Err("food survey refers to an unknown or inedible good".into());
        }
    }
    Ok(())
}
#[macro_export]
macro_rules! validate_world {
    ($state:expr, $ids:expr, $view:expr, $physical:expr) => {
        $crate::validate(
            $state.knowledge.as_ref(), &$ids, $physical.goods(), &$view, $physical.tick().into(),
        )?
    };
}
pub struct ObservationAccess<'a> {
    pub now: StockTime,
    pub not_at_stock: &'a [u64],
}

pub fn advance(
    owner: Option<&Knowledge>,
    people: &[Person],
    goods: &[Good],
    view: &View,
    social: Option<&Social>,
    opinions: Option<&Opinions>,
    access: ObservationAccess<'_>,
) -> Result<Option<Knowledge>, String> {
    let Some(owner) = owner else {
        return Ok(None);
    };
    let edible: HashSet<_> = goods
        .iter()
        .filter(|g| g.food.is_some())
        .map(|g| g.id)
        .collect();
    let known_regions = regions(view);
    let stocks: Vec<_> = view
        .containers
        .par_iter()
        .filter_map(|c| match c.place {
            Place::Stock { region, good } => Some((
                region,
                good,
                if edible.contains(&good) {
                    c.quantity(good)
                } else {
                    0
                },
            )),
            _ => None,
        })
        .collect();
    let food: Vec<_> = stocks
        .par_chunk_by(|a, b| a.0 == b.0)
        .map(|group| {
            let total: u128 = group.par_iter().map(|row| u128::from(row.2)).sum();
            (group[0].0, total, group)
        })
        .collect();
    let surveys: HashMap<_, _> = owner
        .minds
        .par_iter()
        .filter_map(|mind| mind.stock_survey.as_ref().map(|survey| (mind.person, survey)))
        .collect();
    let observations: Vec<_> = people
        .par_iter()
        .map(|p| {
            let survey = surveys.get(&p.id).copied();
            let local = p
                .region
                .filter(|_| access.not_at_stock.binary_search(&p.id).is_err())
                .map(|region| {
                    if !known_regions.contains(&region) {
                        return Err("unknown observation region");
                    }
                    let Ok(index) = food.binary_search_by_key(&region, |row| row.0) else {
                        return Ok((region, 0));
                    };
                    let (_, total, group) = food[index];
                    let amount = survey.map_or(total, |survey| {
                        let amount = if survey.goods.is_empty() {
                            total
                        } else {
                            survey
                                .goods
                                .iter()
                                .filter_map(|good| {
                                    let at = group.binary_search_by_key(good, |row| row.1).ok()?;
                                    Some(u128::from(group[at].2))
                                })
                                .sum()
                        };
                        let step = u128::from(survey.count_step.get());
                        amount / step * step
                    });
                    Ok((region, amount.min(u128::from(u32::MAX)) as u32))
                })
                .transpose()?;
            Ok(Observation {
                person: p.id,
                health: p.health,
                local,
                survey: local.and(survey).cloned(),
            })
        })
        .collect::<Result<_, &str>>()
        .map_err(str::to_owned)?;
    let trust = opinions.and_then(Opinions::report_filter);
    let pressure = owner
        .minds
        .par_iter()
        .any(|mind| {
            mind.reporting
                .is_some_and(|policy| !policy.willing && policy.pressure_threshold.is_some())
                || mind
                    .people_reporting
                    .is_some_and(|policy| !policy.willing && policy.pressure_threshold.is_some())
        })
        .then(|| opinions.map(Opinions::index))
        .flatten();
    let events = social.map_or(&[][..], |s| s.events.as_slice());
    owner
        .prepare_at(
            &observations,
            &known_regions,
            events,
            access.now,
            |receiver, sender| {
                trust
                    .as_ref()
                    .is_none_or(|filter| filter.accepts(receiver, sender))
            },
            |speaker, listener| {
                pressure.as_ref().map_or(0, |index| {
                    let (fear, obligation) = index.feelings(speaker, listener);
                    fear.saturating_add(obligation)
                })
            },
        )
        .map(Some)
        .map_err(str::to_owned)
}
pub fn inherit(knowledge: &mut Option<Knowledge>, family: &Families, births: &[u64]) {
    let Some(owner) = knowledge
        .as_mut()
        .filter(|_| family.rules.enroll_births && !births.is_empty())
    else {
        return;
    };
    owner
        .minds
        .par_extend(births.par_iter().map(|&person| Mind {
            person,
            reporting: None,
            remember_people: false,
            people_reporting: None,
            people_reports: vec![],
            people_seen: vec![],
            stock_survey: None, misreport: None,
            records: vec![],
        }));
}
/// Reclaim independent personal record allocations as part of the committed boundary.
pub fn reclaim(owner: Option<Knowledge>) {
    if let Some(owner) = owner {
        owner.minds.into_par_iter().for_each(drop);
    }
}
/// Compare only each living person's direct local observation with their own earlier report.
pub fn discrepancies(
    before: &Knowledge,
    after: &Knowledge,
    people: &[Person],
    now: u64,
    not_at_stock: &[u64],
) -> Vec<(u64, u64)> {
    let recall = before.recall_index();
    let dense = people.first().zip(people.last()).and_then(|(first, last)| {
        (last.id.checked_sub(first.id) == Some((people.len() - 1) as u64)).then_some(first.id)
    });
    before
        .minds
        .par_iter()
        .zip(&after.minds)
        .filter_map(|(old, next)| {
            let index = if let Some(first) = dense {
                old.person
                    .checked_sub(first)
                    .and_then(|i| usize::try_from(i).ok())
                    .filter(|&i| i < people.len())
            } else {
                people.binary_search_by_key(&old.person, |p| p.id).ok()
            }?;
            let person = &people[index];
            if person.health == 0 || not_at_stock.binary_search(&person.id).is_ok() {
                return None;
            }
            let region = person.region?;
            let current = next.records.iter().find(|r| {
                r.region == region && r.learned_from.is_none() && r.witness == person.id
            })?;
            let remembered = if before.retention.is_empty() {
                std::borrow::Cow::Borrowed(old.records.as_slice())
            } else {
                std::borrow::Cow::Owned(
                    old.records
                        .iter()
                        .filter(|record| recall.remembers(old.person, record, now.into()))
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            };
            game_knowledge::report_discrepancy(
                &remembered,
                Observation {
                    person: person.id,
                    health: person.health,
                    local: Some((region, current.food)),
                    survey: current.survey.clone(),
                },
            )
        })
        .collect()
}
#[macro_export]
macro_rules! prepare_world {
    ($world:expr, $dynamics:expr, $not_at_stock:expr) => {{
        if $world.knowledge.is_some() {
            let view = $world.physical.stock_view($world.tick())?;
            $crate::advance(
                $world.knowledge.as_ref(),
                &$world.people,
                $world.physical.goods(),
                &view,
                $dynamics.as_ref().and_then(|d| d.social.as_ref()),
                $world.opinions.as_ref(),
                $crate::ObservationAccess {
                    now: $world.tick().into(),
                    not_at_stock: &$not_at_stock,
                },
            )?
        } else {
            None
        }
    }};
}
#[macro_export]
macro_rules! knowledge_methods {
    () => {
        /// Set only this person's inclination to remember new local encounters.
        pub fn set_remember_people(&mut self, person: u64, enabled: bool) -> Result<(), String> {
            if !self.people.iter().any(|p| p.id == person && p.health > 0) {
                return Err("unknown or deceased person".into());
            }
            let owner = self.knowledge.as_mut().ok_or("knowledge is disabled")?;
            let mind = owner
                .minds
                .iter_mut()
                .find(|mind| mind.person == person)
                .ok_or("person has no mind")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            mind.remember_people = enabled;
            self.epoch = epoch;
            Ok(())
        }
        pub fn known_people(&self, person: u64) -> Result<Vec<$crate::SeenPerson>, String> {
            self.knowledge
                .as_ref()
                .ok_or("knowledge is disabled")?
                .minds
                .iter()
                .find(|mind| mind.person == person)
                .map(|mind| mind.people_seen.clone())
                .ok_or("person has no mind".into())
        }
        /// Choose independently whether to share firsthand encounter memories.
        pub fn set_people_reporting(
            &mut self,
            person: u64,
            choice: Option<$crate::Reporting>,
        ) -> Result<(), String> {
            if !self.people.iter().any(|p| p.id == person && p.health > 0) {
                return Err("unknown or deceased person".into());
            }
            let mind = self
                .knowledge
                .as_mut()
                .ok_or("knowledge is disabled")?
                .minds
                .iter_mut()
                .find(|mind| mind.person == person)
                .ok_or("person has no mind")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            mind.people_reporting = choice;
            self.epoch = epoch;
            Ok(())
        }
        pub fn people_reports(&self, person: u64) -> Result<Vec<$crate::PersonReport>, String> {
            self.knowledge
                .as_ref()
                .ok_or("knowledge is disabled")?
                .minds
                .iter()
                .find(|mind| mind.person == person)
                .map(|mind| mind.people_reports.clone())
                .ok_or("person has no mind".into())
        }
        /// Set this person's own willingness and pressure response for future reports.
        pub fn set_food_reporting(
            &mut self,
            person: u64,
            choice: Option<$crate::Reporting>,
        ) -> Result<(), String> {
            if !self.people.iter().any(|p| p.id == person && p.health > 0) {
                return Err("unknown or deceased person".into());
            }
            let owner = self.knowledge.as_mut().ok_or("knowledge is disabled")?;
            let mind = owner
                .minds
                .iter_mut()
                .find(|m| m.person == person)
                .ok_or("person has no mind")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            mind.reporting = choice;
            self.epoch = epoch;
            Ok(())
        }
        pub fn food_reporting(&self, person: u64) -> Result<Option<$crate::Reporting>, String> {
            self.knowledge
                .as_ref()
                .ok_or("knowledge is disabled")?
                .minds
                .iter()
                .find(|mind| mind.person == person)
                .map(|mind| mind.reporting)
                .ok_or("person has no mind".into())
        }
        /// Change only this person's future statements; their own memories stay intact.
        pub fn set_food_misreport(
            &mut self,
            person: u64,
            choice: Option<$crate::Misreport>,
        ) -> Result<(), String> {
            if !self.people.iter().any(|p| p.id == person && p.health > 0) {
                return Err("unknown or deceased person".into());
            }
            if choice.and_then(|c| c.target).is_some_and(|target| {
                target == person || !self.people.iter().any(|p| p.id == target)
            }) {
                return Err("invalid report target".into());
            }
            let owner = self.knowledge.as_mut().ok_or("knowledge is disabled")?;
            let mind = owner
                .minds
                .iter_mut()
                .find(|m| m.person == person)
                .ok_or("person has no mind")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            mind.misreport = choice;
            self.epoch = epoch;
            Ok(())
        }
        pub fn food_misreport(&self, person: u64) -> Result<Option<$crate::Misreport>, String> {
            self.knowledge
                .as_ref()
                .ok_or("knowledge is disabled")?
                .minds
                .iter()
                .find(|m| m.person == person)
                .map(|m| m.misreport)
                .ok_or("person has no mind".into())
        }
        pub fn known_food(&self, person: u64) -> Result<Vec<$crate::Record>, String> {
            self.knowledge
                .as_ref()
                .ok_or("knowledge is disabled")?
                .recall_at(person, self.tick())
                .ok_or("person has no mind".into())
        }
        /// Access a past mind only while its life is actively invoked and the player has control.
        pub fn invoked_knowledge(&self, life: u64) -> Result<Vec<$crate::Record>, String> {
            let campaign = self.campaign.as_ref().ok_or("campaign is disabled")?;
            let current = campaign
                .lineage
                .current
                .ok_or("there is no current ruler")?;
            if campaign.lineage.controlled_person(self.tick()) != Some(current) {
                return Err("player control is suspended".into());
            }
            let invocation = campaign
                .lineage
                .invocation
                .as_ref()
                .ok_or("invocation is disabled")?;
            if !invocation.active.contains(&life) {
                return Err("past life is not invoked".into());
            }
            self.known_food(life)
        }
    };
}
