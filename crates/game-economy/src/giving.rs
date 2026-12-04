//! Personal help moves actual possessions; no institution or promise is required.
use game_economy_person::{Person, travel::Colocation};
use game_lot_runtime::Events;
use game_lots::{Movement, Place, Transaction, View};
use game_opinions::Opinions;
use game_production_model::Good;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub person: u64,
    pub recipient: u64,
    pub good: u32,
    pub quantity: u64,
    pub recipient_hunger_at_least: u32,
    pub willing: bool,
    #[serde(default)]
    pub requires_request: bool,
    #[serde(default)]
    pub pressured_by: Option<u64>,
    #[serde(default)]
    pub pressure_threshold: Option<u64>,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Giving {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_giving_unit_millis: Option<std::num::NonZeroU64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_aid_unit_millis: Option<std::num::NonZeroU64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_work_unit_millis: Option<std::num::NonZeroU64>,
    /// Private proposals and experiences; no institution owns or enforces them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practices: Option<game_practices::Practices>,
    /// Newborns may acquire general preferences, never another person's experiences.
    #[serde(default)]
    pub inherit_births: bool,
    pub policies: Arc<Vec<Policy>>,
    #[serde(default)]
    pub responses: Arc<Vec<Response>>,
    #[serde(default)]
    pub learning: Vec<SharingLearning>,
    #[serde(default)]
    pub asking: Vec<Asking>,
    #[serde(default)]
    pub requests: Vec<Request>,
    #[serde(default)]
    pub acquaintance_asking: Vec<crate::AcquaintanceAsking>,
}
/// Personal experience may develop an inclination to help, never a binding rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharingLearning {
    pub person: u64,
    pub enabled: bool,
    pub threshold: u32,
    pub capacity: u32,
    #[serde(default)]
    pub experiences: u32,
    /// A remembered actual helper, used only for this person's own decisions.
    #[serde(default)]
    pub last_helper: Option<u64>,
    /// Time of the most recent food receipt personally experienced by this person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_help_at: Option<u64>,
    /// Offer food to that helper if they are hungry, without waiting for a request.
    #[serde(default)]
    pub reciprocate_hunger: Option<u32>,
    /// A learned way to ask the last helper when personally hungry.
    #[serde(default)]
    pub ask_helper: Option<HelperAsking>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelperAsking {
    pub min_hunger: u32,
    pub retry_ticks: u64,
    pub request_lifetime: u64,
    #[serde(default)]
    pub next_review: u64,
}
/// A person's willingness to respond to requests from different individuals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    pub person: u64,
    pub good: u32,
    /// Other foods this person is willing to offer, in order of preference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<u32>,
    pub quantity: u64,
    pub recipient_hunger_at_least: u32,
    pub willing: bool,
    #[serde(default)]
    pub minimum_trust: Option<i32>,
    /// Directed affinity at or above this value can motivate help.
    #[serde(default)]
    pub affinity_threshold: Option<i32>,
    /// Directed affinity at or below this value can independently motivate help.
    #[serde(default)]
    pub affinity_at_most: Option<i32>,
    /// Signed weight for choosing between requesters; absent preserves weight 1.
    #[serde(default)]
    pub affinity_weight: Option<i32>,
    #[serde(default)]
    pub pressure_threshold: Option<u64>,
    /// Whole portions the giver prefers to keep across the foods they carry.
    #[serde(default)]
    pub reserve_portions: u64,
    /// A giver can choose to part with their reserve under personal pressure.
    #[serde(default)]
    pub pressure_overrides_reserve: bool,
}
impl Response {
    fn offer(
        &self,
        from: &game_lots::ContainerView,
        to: &game_lots::ContainerView,
        view: &View,
        portions: &HashMap<u32, u64>,
        pressured: bool,
    ) -> Option<u32> {
        let reserve = if pressured && self.pressure_overrides_reserve {
            0
        } else {
            self.reserve_portions
        };
        std::iter::once(self.good)
            .chain(self.alternatives.iter().copied())
            .find(|&good| {
                if !portions.contains_key(&good)
                    || from.quantity(good) < self.quantity
                    || to.quantity(good) >= self.quantity
                    || view.remaining_quantity(to, good) < self.quantity
                {
                    return false;
                }
                reserve == 0
                    || from.goods.iter().fold(0_u64, |total, lot| {
                        let Some(portion) = portions.get(&lot.good) else {
                            return total;
                        };
                        let left = lot.quantity - if lot.good == good { self.quantity } else { 0 };
                        total.saturating_add(left / portion)
                    }) >= reserve
            })
    }
}
/// A person's inclination to ask a particular acquaintance for food.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asking {
    pub person: u64,
    pub target: u64,
    /// Other known people to consider after an unanswered request.
    #[serde(default)]
    pub alternatives: Vec<u64>,
    #[serde(default)]
    pub next_target: usize,
    pub min_hunger: u32,
    pub enabled: bool,
    pub retry_ticks: u64,
    pub request_lifetime: u64,
    #[serde(default)]
    pub next_review: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub requester: u64,
    pub target: u64,
    pub expires_at: u64,
}
impl Clone for Giving {
    fn clone(&self) -> Self {
        let mut copy = self.clone_without_practices();
        copy.practices = self.practices.clone();
        copy
    }
}
impl Giving {
    pub(crate) fn clone_without_practices(&self) -> Self {
        #[cfg(feature = "profile")]
        let mut phase = game_diagnostics::span("giving.clone.policies");
        let policies = Arc::clone(&self.policies);
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("giving.clone.responses");
        }
        let responses = Arc::clone(&self.responses);
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("giving.clone.learning");
        }
        let learning = self.learning.par_iter().cloned().collect();
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("giving.clone.asking");
        }
        let asking = self.asking.par_iter().cloned().collect();
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("giving.clone.requests");
        }
        let requests = self.requests.par_iter().cloned().collect();
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("giving.clone.acquaintances");
        }
        let acquaintance_asking = self.acquaintance_asking.par_iter().cloned().collect();
        #[cfg(feature = "profile")]
        drop(phase);
        Self {
            practices: None,
            elapsed_giving_unit_millis: self.elapsed_giving_unit_millis,
            elapsed_aid_unit_millis: self.elapsed_aid_unit_millis,
            elapsed_work_unit_millis: self.elapsed_work_unit_millis,
            inherit_births: self.inherit_births,
            policies,
            responses,
            learning,
            asking,
            requests,
            acquaintance_asking,
        }
    }
    pub fn policies_mut(&mut self) -> &mut Vec<Policy> {
        detach(&mut self.policies)
    }
    pub fn responses_mut(&mut self) -> &mut Vec<Response> {
        detach(&mut self.responses)
    }
    pub fn validate(
        &self,
        people: &HashSet<u64>,
        catalog: &[Good],
        recipes: &[game_production_model::Recipe],
        now: u64,
        elapsed_millis: u128,
    ) -> Result<(), String> {
        crate::giving_discovery::validate(&self.acquaintance_asking, people)?;
        let giving_now = self.giving_clock(now, elapsed_millis)?;
        let goods: HashSet<_> = catalog.iter().map(|g| g.id).collect();
        let food: HashSet<_> = catalog
            .iter()
            .filter(|g| g.food.is_some())
            .map(|g| g.id)
            .collect();
        if let Some(practices) = &self.practices {
            let aid_time = if self.elapsed_aid_unit_millis.is_some() {
                u64::try_from(elapsed_millis).map_err(|_| "aid timestamp exhausted")?
            } else {
                now
            };
            let work_time = if self.elapsed_work_unit_millis.is_some() {
                u64::try_from(elapsed_millis).map_err(|_| "work practice timestamp exhausted")?
            } else {
                now
            };
            practices
                .validate_with_clocks(people, &food, &goods, (aid_time, work_time))
                .map_err(str::to_owned)?;
            if practices.minds.par_iter().any(|mind| {
                mind.work.as_ref().is_some_and(|work| {
                    work.authored
                        .iter()
                        .chain(work.engagement.iter().map(|entry| &entry.proposal))
                        .chain(work.experiences.iter().map(|entry| &entry.proposal))
                        .chain(work.inbox.iter().map(|row| &row.proposal))
                        .any(|proposal| !recipes.iter().any(|recipe| recipe.id == proposal.recipe))
                })
            }) {
                return Err("unknown work practice recipe".into());
            }
        }
        let mut ids: Vec<_> = self
            .policies
            .par_iter()
            .map(|p| p.person)
            .chain(self.responses.par_iter().map(|p| p.person))
            .collect();
        ids.par_sort_unstable();
        let mut learners: Vec<_> = self.learning.par_iter().map(|p| p.person).collect();
        learners.par_sort_unstable();
        let mut askers: Vec<_> = self.asking.par_iter().map(|p| p.person).collect();
        askers.par_sort_unstable();
        let mut requested: Vec<_> = self.requests.par_iter().map(|r| r.requester).collect();
        requested.par_sort_unstable();
        if ids.par_windows(2).any(|p| p[0] == p[1])
            || learners.par_windows(2).any(|p| p[0] == p[1])
            || self.learning.par_iter().any(|p| {
                !people.contains(&p.person)
                    || p.threshold == 0
                    || p.capacity < p.threshold
                    || p.experiences > p.capacity
                    || p.last_helper
                        .is_some_and(|id| id == p.person || !people.contains(&id))
                    || p.last_help_at
                        .is_some_and(|at| at > giving_now || p.last_helper.is_none())
                    || p.ask_helper
                        .as_ref()
                        .is_some_and(|a| a.retry_ticks == 0 || a.request_lifetime == 0)
                    || ids.binary_search(&p.person).is_err()
            })
            || askers.par_windows(2).any(|p| p[0] == p[1])
            || requested.par_windows(2).any(|p| p[0] == p[1])
            || self.asking.par_iter().any(|p| {
                !people.contains(&p.person)
                    || !people.contains(&p.target)
                    || p.person == p.target
                    || p.alternatives.len() > 15
                    || p.next_target > p.alternatives.len()
                    || p.alternatives.iter().enumerate().any(|(i, &id)| {
                        !people.contains(&id)
                            || id == p.person
                            || id == p.target
                            || p.alternatives[..i].contains(&id)
                    })
                    || p.retry_ticks == 0
                    || p.request_lifetime == 0
            })
            || self.requests.par_iter().any(|r| {
                !people.contains(&r.requester)
                    || !people.contains(&r.target)
                    || r.requester == r.target
            })
            || self.responses.par_iter().any(|p| {
                !people.contains(&p.person)
                    || !food.contains(&p.good)
                    || p.alternatives.len() > 15
                    || p.alternatives.iter().enumerate().any(|(i, good)| {
                        !food.contains(good)
                            || *good == p.good
                            || p.alternatives[..i].contains(good)
                    })
                    || p.quantity == 0
                    || p.pressure_threshold == Some(0)
            })
            || self.policies.par_iter().any(|p| {
                !people.contains(&p.person)
                    || !people.contains(&p.recipient)
                    || p.person == p.recipient
                    || !goods.contains(&p.good)
                    || (p.requires_request && !food.contains(&p.good))
                    || p.quantity == 0
                    || p.pressured_by
                        .is_some_and(|id| id == p.person || !people.contains(&id))
                    || p.pressure_threshold == Some(0)
                    || p.pressured_by.is_some() != p.pressure_threshold.is_some()
            })
        {
            return Err("invalid personal giving preference".into());
        }
        Ok(())
    }
    pub(crate) fn giving_clock(&self, tick: u64, now: u128) -> Result<u64, String> {
        if self.elapsed_giving_unit_millis.is_some() {
            u64::try_from(now).map_err(|_| "giving time exhausted".into())
        } else {
            Ok(tick)
        }
    }

    pub(crate) fn request_deadline(&self, now: u64, duration: u64) -> Option<u64> {
        let unit = self.elapsed_giving_unit_millis.map_or(1, std::num::NonZeroU64::get);
        duration.checked_mul(unit).and_then(|duration| now.checked_add(duration))
    }

    fn expired(&self, request: &Request, now: u64) -> bool {
        request.expires_at < now || (self.elapsed_giving_unit_millis.is_some() && request.expires_at == now)
    }

    pub(crate) fn normalize_food_requests(&mut self) {
        if self.elapsed_giving_unit_millis.is_some() {
            self.requests.par_sort_unstable_by_key(|request| (request.expires_at, request.requester));
        }
    }

    pub(crate) fn next_elapsed_food_request_expiry(&self) -> Option<u64> {
        self.elapsed_giving_unit_millis?;
        self.requests.first().map(|request| request.expires_at)
    }

    pub(crate) fn expire_requests(&mut self, now: u64) -> Vec<Request> {
        let expired: Vec<_> = if self.elapsed_giving_unit_millis.is_some() {
            let due = self.requests.partition_point(|row| row.expires_at <= now);
            self.requests.drain(..due).collect()
        } else {
            if self.requests.par_iter().all(|row| !self.expired(row, now)) {
                return Vec::new();
            }
            let requests = std::mem::take(&mut self.requests);
            let (active, expired) = requests.into_par_iter().partition(|row| !self.expired(row, now));
            self.requests = active;
            expired
        };
        if expired.is_empty() {
            return expired;
        }
        let expired_people: HashSet<_> = expired.par_iter().map(|row| row.requester).collect();
        self.asking.par_iter_mut().for_each(|p| {
            if expired_people.contains(&p.person) {
                p.next_target = (p.next_target + 1) % (p.alternatives.len() + 1);
            }
        });
        expired
    }

    /// Requests describe the speaker's wishes and leave the response to the recipient.
    pub fn ask(
        &mut self,
        people: &[Person],
        goods: &[Good],
        view: &View,
        (busy, practices, communication): (
            &[u64],
            Option<&game_practices::Practices>,
            &game_economy_confinement::Communication<'_>,
        ),
        tick: u64,
        (locations, walking): (
            &Colocation,
            Option<&game_economy_local_transport::walking::Walking>,
        ),
    ) -> Result<Vec<u64>, String> {
        if self.elapsed_giving_unit_millis.is_none() {
            self.expire_requests(tick);
        }
        let mut pending: Vec<_> = self.requests.par_iter().map(|r| r.requester).collect();
        pending.par_sort_unstable();
        let food: HashSet<_> = goods
            .iter()
            .filter_map(|g| g.food.as_ref().map(|f| (g.id, f.portion)))
            .collect();
        let choices: Vec<_> = self
            .asking
            .par_iter()
            .filter_map(|p| {
                let actor = people
                    .binary_search_by_key(&p.person, |x| x.id)
                    .ok()
                    .map(|i| &people[i])?;
                if !p.enabled
                    || tick < p.next_review
                    || actor.controlled
                    || actor.health == 0
                    || actor.hunger < p.min_hunger
                    || busy.binary_search(&actor.id).is_ok()
                    || pending.binary_search(&actor.id).is_ok()
                {
                    return None;
                }
                let holding = view.container(Place::Person(actor.id))?;
                if holding.goods.iter().any(|g| {
                    food.iter()
                        .any(|&(id, portion)| id == g.good && g.quantity >= portion)
                }) {
                    return None;
                }
                let count = p.alternatives.len() + 1;
                let (target_index, target) = (0..count).find_map(|offset| {
                    let index = (p.next_target + offset) % count;
                    let id = if index == 0 {
                        p.target
                    } else {
                        p.alternatives[index - 1]
                    };
                    let target = people
                        .binary_search_by_key(&id, |x| x.id)
                        .ok()
                        .map(|i| &people[i])?;
                    (target.health > 0
                        && communication.allows(actor.id, target.id)
                        && crate::local_walking::people_together(walking, actor, target)
                        && locations
                            .region((actor.id, actor.region), (target.id, target.region))
                            .is_some())
                    .then_some((index, target))
                })?;
                Some((
                    p.person,
                    target.id,
                    p.retry_ticks,
                    p.request_lifetime,
                    target_index,
                ))
            })
            .collect();
        let mut updates: Vec<_> = choices
            .into_par_iter()
            .map(|(person, target, retry, lifetime, target_index)| {
                Ok((
                    person,
                    target,
                    self.request_deadline(tick, retry)
                        .ok_or("food request review overflow")?,
                    self.request_deadline(tick, lifetime)
                        .ok_or("food request expiry overflow")?,
                    target_index,
                ))
            })
            .collect::<Result<_, String>>()?;
        updates.par_sort_unstable_by_key(|r| r.0);
        self.asking.par_iter_mut().for_each(|p| {
            if let Ok(i) = updates.binary_search_by_key(&p.person, |r| r.0) {
                p.next_review = updates[i].2;
                p.next_target = updates[i].4;
            }
        });
        // Construct a request from this person's own remembered helper; no target is authored.
        // An explicit personal asking preference takes priority, including an explicit refusal.
        let mut explicit: Vec<_> = self.asking.par_iter().map(|p| p.person).collect();
        explicit.par_sort_unstable();
        let helper_choices: Vec<_> = self
            .learning
            .par_iter()
            .filter_map(|learning| {
                let asking = learning.ask_helper.as_ref()?;
                let target_id = learning.last_helper?;
                let actor = people
                    .binary_search_by_key(&learning.person, |p| p.id)
                    .ok()
                    .map(|i| &people[i])?;
                let target = people
                    .binary_search_by_key(&target_id, |p| p.id)
                    .ok()
                    .map(|i| &people[i])?;
                if !learning.enabled
                    || learning.experiences < learning.threshold
                    || tick < asking.next_review
                    || actor.controlled
                    || actor.health == 0
                    || actor.hunger < asking.min_hunger
                    || target.health == 0
                    || !communication.allows(actor.id, target.id)
                    || !crate::local_walking::people_together(walking, actor, target)
                    || explicit.binary_search(&actor.id).is_ok()
                    || busy.binary_search(&actor.id).is_ok()
                    || pending.binary_search(&actor.id).is_ok()
                    || locations
                        .region((actor.id, actor.region), (target.id, target.region))
                        .is_none()
                {
                    return None;
                }
                let holding = view.container(Place::Person(actor.id))?;
                if holding.goods.iter().any(|g| {
                    food.iter()
                        .any(|&(id, portion)| id == g.good && g.quantity >= portion)
                }) {
                    return None;
                }
                Some((
                    actor.id,
                    target.id,
                    asking.retry_ticks,
                    asking.request_lifetime,
                ))
            })
            .collect();
        let mut helper_updates: Vec<_> = helper_choices
            .into_par_iter()
            .map(|(person, target, retry, lifetime)| {
                Ok((
                    person,
                    target,
                    self.request_deadline(tick, retry)
                        .ok_or("food request review overflow")?,
                    self.request_deadline(tick, lifetime)
                        .ok_or("food request expiry overflow")?,
                ))
            })
            .collect::<Result<_, String>>()?;
        helper_updates.par_sort_unstable_by_key(|r| r.0);
        self.learning.par_iter_mut().for_each(|p| {
            if let (Ok(i), Some(asking)) = (
                helper_updates.binary_search_by_key(&p.person, |r| r.0),
                &mut p.ask_helper,
            ) {
                asking.next_review = helper_updates[i].2;
            }
        });
        // An author may independently act on their own communicated proposal.
        let practice_requests: Vec<_> = practices
            .filter(|_| self.elapsed_aid_unit_millis.is_none())
            .map_or(&[][..], |p| p.minds.as_slice())
            .par_iter()
            .filter_map(|mind| {
                if !mind.ask_willing
                    || explicit.binary_search(&mind.person).is_ok()
                    || pending.binary_search(&mind.person).is_ok()
                    || updates.binary_search_by_key(&mind.person, |r| r.0).is_ok()
                    || helper_updates
                        .binary_search_by_key(&mind.person, |r| r.0)
                        .is_ok()
                    || busy.binary_search(&mind.person).is_ok()
                {
                    return None;
                }
                let actor = people
                    .binary_search_by_key(&mind.person, |p| p.id)
                    .ok()
                    .map(|i| &people[i])?;
                let holding = view.container(Place::Person(actor.id))?;
                if actor.controlled
                    || actor.health == 0
                    || holding.goods.iter().any(|g| {
                        food.iter()
                            .any(|&(id, portion)| id == g.good && g.quantity >= portion)
                    })
                {
                    return None;
                }
                let proposal = mind.authored.iter().rev().find(|proposal| {
                    proposal.expires >= tick
                        && actor.hunger >= proposal.ask_hunger
                        && (!mind.require_believed_ready
                            || mind.reports.iter().any(|report| {
                                report.statement.speaker == proposal.recipient
                                    && report.statement.sequence == proposal.sequence
                                    && report.statement.claimed_ready
                                    && report.belief == game_practices::Belief::Believes
                            }))
                        && people
                            .binary_search_by_key(&proposal.recipient, |p| p.id)
                            .ok()
                            .is_some_and(|i| {
                                let target = &people[i];
                                target.health > 0
                                    && communication.allows(actor.id, target.id)
                                    && crate::local_walking::people_together(walking, actor, target)
                                    && locations
                                        .region(
                                            (actor.id, actor.region),
                                            (target.id, target.region),
                                        )
                                        .is_some()
                            })
                })?;
                Some(Request {
                    requester: actor.id,
                    target: proposal.recipient,
                    expires_at: proposal.expires,
                })
            })
            .collect();
        self.requests
            .par_extend(helper_updates.par_iter().map(|r| Request {
                requester: r.0,
                target: r.1,
                expires_at: r.3,
            }));
        self.requests
            .par_extend(updates.par_iter().map(|r| Request {
                requester: r.0,
                target: r.1,
                expires_at: r.3,
            }));
        self.requests
            .par_extend(practice_requests.par_iter().cloned());
        if !updates.is_empty() || !helper_updates.is_empty() || !practice_requests.is_empty() {
            self.normalize_food_requests();
        }
        Ok(updates
            .into_par_iter()
            .map(|r| r.0)
            .chain(helper_updates.into_par_iter().map(|r| r.0))
            .chain(practice_requests.into_par_iter().map(|r| r.requester))
            .collect())
    }
}

fn detach<T: Clone + Send + Sync>(rows: &mut Arc<Vec<T>>) -> &mut Vec<T> {
    if Arc::get_mut(rows).is_none() {
        *rows = Arc::new(rows.par_iter().cloned().collect());
    }
    Arc::get_mut(rows).expect("exclusive giving generation")
}
#[derive(Default)]
pub struct Plan {
    pub actors: Vec<u64>,
    pub actions: Vec<Transaction>,
    records: Vec<(u64, u64, u64, u32, u64)>,
    work_gifts: Vec<(u64, u64, u64, u64)>,
}

pub(crate) struct GiftOpportunity {
    pub transaction: u64,
    pub giver: u64,
    pub recipient: u64,
    pub quantity: u64,
}
pub struct Context<'a> {
    pub owner: Option<&'a Giving>,
    pub missions: Option<&'a game_economy_expeditions::Missions>,
    pub people: &'a [Person],
    pub opinions: Option<&'a Opinions>,
    pub work_requests: Option<&'a game_autowork::requests::Requests>,
    pub goods: &'a [Good],
    pub view: &'a View,
    pub busy: &'a [u64],
    pub communication: &'a game_economy_confinement::Communication<'a>,
    pub manual: Option<(u64, u64, u32, u64)>,
    pub signal_gifts: &'a [game_signals::GiftOpportunity],
    pub tick: u64,
    pub seed: u64,
    pub locations: &'a Colocation,
    pub walking: Option<&'a game_economy_local_transport::walking::Walking>,
}
impl Context<'_> {
    pub(crate) fn locally_together(&self, a: &Person, b: &Person) -> bool {
        crate::local_walking::people_together(self.walking, a, b)
    }

    pub fn prepare(&self, base: u64) -> Result<Plan, String> {
        #[cfg(feature = "profile")]
        let mut profile_phase = game_diagnostics::span("giving.prepare.setup");
        let last_person = self.people.last().map(|p| p.id);
        let find = |id| {
            let suffix = last_person
                .and_then(|last| last.checked_sub(id))
                .and_then(|distance| usize::try_from(distance).ok())
                .and_then(|distance| distance.checked_add(1))
                .and_then(|distance| self.people.len().checked_sub(distance))
                .filter(|&index| self.people[index].id == id);
            suffix
                .or_else(|| self.people.binary_search_by_key(&id, |p| p.id).ok())
                .map(|i| &self.people[i])
        };
        let person_end = self
            .view
            .containers
            .partition_point(|row| row.place < Place::Site(0));
        let last_holder =
            person_end
                .checked_sub(1)
                .and_then(|index| match self.view.containers[index].place {
                    Place::Person(id) => Some(id),
                    _ => None,
                });
        let holder = |id| {
            let suffix = last_holder
                .and_then(|last| last.checked_sub(id))
                .and_then(|distance| usize::try_from(distance).ok())
                .and_then(|distance| distance.checked_add(1))
                .and_then(|distance| person_end.checked_sub(distance))
                .filter(|&index| self.view.containers[index].place == Place::Person(id));
            suffix
                .map(|index| &self.view.containers[index])
                .or_else(|| self.view.container(Place::Person(id)))
        };
        let opinions = self.opinions.map(Opinions::index);
        let food_portions: HashMap<_, _> = self
            .goods
            .iter()
            .filter_map(|g| g.food.as_ref().map(|food| (g.id, food.portion)))
            .collect();
        let mut learners: Vec<_> = self
            .owner
            .map_or(&[][..], |o| o.learning.as_slice())
            .par_iter()
            .filter(|p| p.enabled && p.experiences >= p.threshold)
            .map(|p| p.person)
            .collect();
        learners.par_sort_unstable();
        let policies = self.owner.map_or(&[][..], |o| o.policies.as_slice());
        let live_request = |request: &Request| self.owner.is_some_and(|owner| !owner.expired(request, self.tick));
        let mut requests: Vec<_> = self
            .owner
            .map_or(&[][..], |o| o.requests.as_slice())
            .par_iter()
            .filter(|r| live_request(r))
            .map(|r| (r.requester, r.target))
            .collect();
        if requests.par_windows(2).any(|pair| pair[0] > pair[1]) {
            requests.par_sort_unstable();
        }
        let last_requester = requests.last().map(|row| row.0);
        let requested = |requester, target| {
            let direct = last_requester
                .and_then(|last| last.checked_sub(requester))
                .and_then(|distance| usize::try_from(distance).ok())
                .and_then(|distance| distance.checked_add(1))
                .and_then(|distance| requests.len().checked_sub(distance))
                .is_some_and(|index| requests[index] == (requester, target));
            direct || requests.binary_search(&(requester, target)).is_ok()
        };
        #[cfg(feature = "profile")]
        {
            drop(profile_phase);
            profile_phase = game_diagnostics::span("giving.prepare.policies");
        }
        let mut chosen: Vec<_> = policies
            .par_iter()
            .filter_map(|policy| {
                let sender = find(policy.person)?;
                let recipient = find(policy.recipient)?;
                let pressured = policy
                    .pressured_by
                    .zip(policy.pressure_threshold)
                    .is_some_and(|(other, threshold)| {
                        opinions.as_ref().is_some_and(|index| {
                            let (fear, obligation) = index.feelings(sender.id, other);
                            fear.saturating_add(obligation) >= threshold
                        })
                    });
                let from = holder(sender.id)?;
                let to = holder(recipient.id)?;
                (!sender.controlled
                    && sender.health > 0
                    && recipient.health > 0
                    && self.communication.allows(sender.id, recipient.id)
                    && self.locally_together(sender, recipient)
                    && self
                        .locations
                        .region((sender.id, sender.region), (recipient.id, recipient.region))
                        .is_some()
                    && recipient.hunger >= policy.recipient_hunger_at_least
                    && self.busy.binary_search(&sender.id).is_err()
                    && (policy.willing || pressured || learners.binary_search(&sender.id).is_ok())
                    && (!policy.requires_request
                        || (food_portions.contains_key(&policy.good)
                            && requested(recipient.id, sender.id)))
                    && from.quantity(policy.good) >= policy.quantity
                    && to.quantity(policy.good) < policy.quantity
                    && self.view.remaining_quantity(to, policy.good) >= policy.quantity)
                    .then_some((sender.id, recipient.id, policy.good, policy.quantity))
            })
            .collect();
        #[cfg(feature = "profile")]
        {
            drop(profile_phase);
            profile_phase = game_diagnostics::span("giving.prepare.responses");
        }
        let mut responses: Vec<_> = self
            .owner
            .map_or(&[][..], |o| o.responses.as_slice())
            .par_iter()
            .collect();
        responses.par_sort_unstable_by_key(|p| p.person);
        let direct_givers: HashSet<_> = chosen.par_iter().map(|row| row.0).collect();
        let mut candidates: Vec<_> = self
            .owner
            .map_or(&[][..], |o| o.requests.as_slice())
            .par_iter()
            .filter_map(|request| {
                if !live_request(request) {
                    return None;
                }
                let policy = responses
                    .binary_search_by_key(&request.target, |p| p.person)
                    .ok()
                    .map(|i| responses[i])?;
                let sender = find(policy.person)?;
                let recipient = find(request.requester)?;
                let from = holder(sender.id)?;
                let to = holder(recipient.id)?;
                let trust = opinions
                    .as_ref()
                    .map_or(0, |index| index.trust(sender.id, recipient.id));
                let affinity = opinions
                    .as_ref()
                    .map_or(0, |index| index.affinity(sender.id, recipient.id));
                let affinity_motivated = policy
                    .affinity_threshold
                    .is_some_and(|threshold| affinity >= threshold)
                    || policy
                        .affinity_at_most
                        .is_some_and(|threshold| affinity <= threshold);
                let pressured = policy.pressure_threshold.is_some_and(|threshold| {
                    opinions.as_ref().is_some_and(|index| {
                        let (fear, obligation) = index.feelings(sender.id, recipient.id);
                        fear.saturating_add(obligation) >= threshold
                    })
                });
                let eligible = !sender.controlled
                    && sender.health > 0
                    && recipient.health > 0
                    && self.communication.allows(sender.id, recipient.id)
                    && self.locally_together(sender, recipient)
                    && self
                        .locations
                        .region((sender.id, sender.region), (recipient.id, recipient.region))
                        .is_some()
                    && recipient.hunger >= policy.recipient_hunger_at_least
                    && self.busy.binary_search(&sender.id).is_err()
                    && (policy.reserve_portions == 0 || !direct_givers.contains(&sender.id))
                    && (pressured
                        || ((policy.willing
                            || affinity_motivated
                            || learners.binary_search(&sender.id).is_ok())
                            && policy.minimum_trust.is_none_or(|minimum| trust >= minimum)));
                if !eligible {
                    return None;
                }
                let good = policy.offer(from, to, self.view, &food_portions, pressured)?;
                Some((
                        sender.id,
                        std::cmp::Reverse(
                            i64::from(affinity) * i64::from(policy.affinity_weight.unwrap_or(1)),
                        ),
                        game_genetics::random(self.seed ^ sender.id, recipient.id, self.tick),
                        recipient.id,
                        good,
                        policy.quantity,
                    ))
            })
            .collect();
        candidates.par_sort_unstable();
        chosen.par_extend(
            candidates
                .par_chunk_by(|a, b| a.0 == b.0)
                .map(|group| (group[0].0, group[0].3, group[0].4, group[0].5)),
        );
        #[cfg(feature = "profile")]
        {
            drop(profile_phase);
            profile_phase = game_diagnostics::span("giving.prepare.other_choices");
        }
        let mut practice_minds: Vec<_> = self
            .owner
            .and_then(|o| o.practices.as_ref())
            .map_or(&[][..], |p| p.minds.as_slice())
            .par_iter()
            .collect();
        if !practice_minds.is_empty()
            && self.owner.is_none_or(|owner| owner.elapsed_aid_unit_millis.is_none())
        {
            let mut occupied: Vec<_> = chosen.par_iter().map(|row| row.0).collect();
            occupied.par_sort_unstable();
            if practice_minds
                .par_windows(2)
                .any(|pair| pair[0].person > pair[1].person)
            {
                practice_minds.par_sort_unstable_by_key(|mind| mind.person);
            }
            let mut practice_choices: Vec<_> = self
                .owner
                .map_or(&[][..], |o| o.requests.as_slice())
                .par_iter()
                .filter_map(|request| {
                    if !live_request(request)
                        || occupied.binary_search(&request.target).is_ok()
                    {
                        return None;
                    }
                    let mind = practice_minds
                        .binary_search_by_key(&request.target, |m| m.person)
                        .ok()
                        .map(|i| practice_minds[i])?;
                    let sender = find(mind.person)?;
                    let recipient = find(request.requester)?;
                    let from = holder(sender.id)?;
                    let to = holder(recipient.id)?;
                    let pressured = mind.pressure_threshold.is_some_and(|threshold| {
                        opinions.as_ref().is_some_and(|index| {
                            let (fear, obligation) = index.feelings(sender.id, recipient.id);
                            fear.saturating_add(obligation) >= threshold
                        })
                    });
                    if sender.controlled
                        || sender.health == 0
                        || recipient.health == 0
                        || !self.communication.allows(sender.id, recipient.id)
                        || !(mind.willing || pressured)
                        || self.busy.binary_search(&sender.id).is_ok()
                        || self
                            .locations
                            .region((sender.id, sender.region), (recipient.id, recipient.region))
                            .is_none()
                    {
                        return None;
                    }
                    let item = mind.inbox.iter().rev().find(|item| {
                        let proposal = &item.proposal;
                        (item.decision == game_practices::Decision::Adopted || pressured)
                            && proposal.author == recipient.id
                            && proposal.expires >= self.tick
                            && proposal
                                .quantity
                                .checked_add(proposal.reserve)
                                .is_some_and(|needed| from.quantity(proposal.good) >= needed)
                            && self.view.remaining_quantity(to, proposal.good) >= proposal.quantity
                    })?;
                    Some((
                        sender.id,
                        recipient.id,
                        item.proposal.good,
                        item.proposal.quantity,
                    ))
                })
                .collect();
            practice_choices.par_sort_unstable();
            chosen.par_extend(
                practice_choices
                    .par_chunk_by(|a, b| a.0 == b.0)
                    .map(|group| group[0]),
            );
        }
        // A witnessed completion may inspire a separate, freely chosen real gift.
        let work_choices: Vec<_> = if self.owner.is_some_and(|owner| owner.elapsed_work_unit_millis.is_none()) && practice_minds.par_iter().any(|person| {
            person
                .work
                .as_ref()
                .is_some_and(|work| work.engagement.is_some())
        }) {
            let mut occupied: Vec<_> = chosen.par_iter().map(|row| row.0).collect();
            occupied.par_sort_unstable();
            let mut memories: Vec<_> = self
                .work_requests
                .map_or(&[][..], |owner| owner.memories.as_slice())
                .par_iter()
                .collect();
            memories
                .par_sort_unstable_by_key(|memory| (memory.observer, memory.worker, memory.recipe));
            practice_minds
                .par_iter()
                .filter_map(|person| {
                    let work = person.work.as_ref()?;
                    let entry = work.engagement.as_ref()?;
                    let proposal = &entry.proposal;
                    let remaining = proposal.quantity.checked_sub(entry.delivered)?;
                    let sender = find(person.person)?;
                    let recipient = find(proposal.worker)?;
                    let from = holder(sender.id)?;
                    let to = holder(recipient.id)?;
                    let memory = memories
                        .binary_search_by_key(
                            &(sender.id, recipient.id, proposal.recipe),
                            |memory| (memory.observer, memory.worker, memory.recipe),
                        )
                        .ok()
                        .map(|i| memories[i])?;
                    let pressured = work.pressure_threshold.is_some_and(|threshold| {
                        opinions.as_ref().is_some_and(|index| {
                            let (fear, obligation) = index.feelings(sender.id, recipient.id);
                            fear.saturating_add(obligation) >= threshold
                        })
                    });
                    (memory
                        .last_success
                        .is_some_and(|receipt| receipt.request == entry.request)
                        && !sender.controlled
                        && sender.health > 0
                        && recipient.health > 0
                        && self.communication.allows(sender.id, recipient.id)
                        && (work.willing || pressured)
                        && occupied.binary_search(&sender.id).is_err()
                        && self.busy.binary_search(&sender.id).is_err()
                        && self
                            .locations
                            .region((sender.id, sender.region), (recipient.id, recipient.region))
                            .is_some()
                        && remaining
                            .checked_add(work.reserve)
                            .is_some_and(|needed| from.quantity(proposal.good) >= needed)
                        && self.view.remaining_quantity(to, proposal.good) >= remaining)
                        .then_some((
                            sender.id,
                            recipient.id,
                            proposal.good,
                            remaining,
                            entry.request,
                        ))
                })
                .collect()
        } else {
            Vec::new()
        };
        chosen.par_extend(
            work_choices
                .par_iter()
                .map(|row| (row.0, row.1, row.2, row.3)),
        );
        let mission_choices = crate::mission_deliveries::choices(self, &chosen, opinions.as_ref());
        chosen.par_extend(mission_choices);
        // A remembered helper can become the target of an unsolicited personal offer.
        // Existing requested help takes priority, so each person still chooses one action.
        let mut already_chosen: Vec<_> = chosen.par_iter().map(|row| row.0).collect();
        already_chosen.par_sort_unstable();
        let reciprocal: Vec<_> = self
            .owner
            .map_or(&[][..], |o| o.learning.as_slice())
            .par_iter()
            .filter_map(|learning| {
                if !learning.enabled
                    || learning.experiences < learning.threshold
                    || already_chosen.binary_search(&learning.person).is_ok()
                {
                    return None;
                }
                let minimum = learning.reciprocate_hunger?;
                let sender = find(learning.person)?;
                let recipient = find(learning.last_helper?)?;
                let policy = responses
                    .binary_search_by_key(&sender.id, |p| p.person)
                    .ok()
                    .map(|i| responses[i])?;
                let from = holder(sender.id)?;
                let to = holder(recipient.id)?;
                let trust = opinions
                    .as_ref()
                    .map_or(0, |index| index.trust(sender.id, recipient.id));
                let good = policy.offer(from, to, self.view, &food_portions, false)?;
                (!sender.controlled
                    && sender.health > 0
                    && recipient.health > 0
                    && self.communication.allows(sender.id, recipient.id)
                    && self.locally_together(sender, recipient)
                    && recipient.hunger >= minimum
                    && self.busy.binary_search(&sender.id).is_err()
                    && self
                        .locations
                        .region((sender.id, sender.region), (recipient.id, recipient.region))
                        .is_some()
                    && policy.minimum_trust.is_none_or(|min| trust >= min))
                    .then_some((sender.id, recipient.id, good, policy.quantity))
            })
            .collect();
        chosen.par_extend(reciprocal);
        if !self.signal_gifts.is_empty() {
            let mut occupied: Vec<_> = chosen.par_iter().map(|row| row.0).collect();
            occupied.par_sort_unstable();
            let mut opportunities: Vec<_> = self
                .signal_gifts
                .par_iter()
                .filter_map(|offer| {
                    let giver = find(offer.giver)?;
                    let recipient = find(offer.recipient)?;
                    let from = holder(giver.id)?;
                    let to = holder(recipient.id)?;
                    (!giver.controlled
                        && giver.health > 0
                        && recipient.health > 0
                        && self.busy.binary_search(&giver.id).is_err()
                        && occupied.binary_search(&giver.id).is_err()
                        && self.communication.allows(giver.id, recipient.id)
                        && self
                            .locations
                            .region((giver.id, giver.region), (recipient.id, recipient.region))
                            .is_some()
                        && self.locally_together(giver, recipient)
                        && from.quantity(offer.good) >= offer.quantity
                        && self.view.remaining_quantity(to, offer.good) >= offer.quantity)
                        .then_some((
                            giver.id,
                            std::cmp::Reverse(offer.value),
                            recipient.id,
                            offer.good,
                            offer.quantity,
                        ))
                })
                .collect();
            opportunities.par_sort_unstable();
            chosen.par_extend(opportunities.par_chunk_by(|a, b| a.0 == b.0).map(|group| {
                let row = group[0];
                (row.0, row.2, row.3, row.4)
            }));
        }
        if let Some((sender, recipient, good, quantity)) = self.manual {
            let a = find(sender).ok_or("unknown person")?;
            let b = find(recipient).ok_or("unknown recipient")?;
            if !a.controlled
                || a.health == 0
                || b.health == 0
                || sender == recipient
                || !self.communication.allows(sender, recipient)
                || !self.locally_together(a, b)
                || self
                    .locations
                    .region((a.id, a.region), (b.id, b.region))
                    .is_none()
                || quantity == 0
                || !self.goods.iter().any(|g| g.id == good)
            {
                return Err(
                    "giving requires a living controlled person and a local recipient".into(),
                );
            }
            chosen.push((sender, recipient, good, quantity));
        }
        if self.walking.is_some() {
            chosen = chosen
                .into_par_iter()
                .filter(|&(sender, recipient, _, _)| {
                    find(sender)
                        .zip(find(recipient))
                        .is_some_and(|(a, b)| self.locally_together(a, b))
                })
                .collect();
        }
        #[cfg(feature = "profile")]
        {
            drop(profile_phase);
            profile_phase = game_diagnostics::span("giving.prepare.materialize");
        }
        chosen.par_sort_unstable();
        base.checked_add(chosen.len() as u64)
            .ok_or("giving action overflow")?;
        let actions = chosen
            .par_iter()
            .enumerate()
            .map(|(i, &(sender, recipient, good, quantity))| {
                let id = base + i as u64;
                Transaction {
                    id,
                    movements: vec![Movement {
                        batch: None,
                        item: None,
                        id,
                        from: Place::Person(sender),
                        to: Some(Place::Person(recipient)),
                        good,
                        quantity,
                    }],
                    creations: vec![],
                }
            })
            .collect();
        let actors = chosen.par_iter().map(|row| row.0).collect();
        let records = chosen
            .par_iter()
            .enumerate()
            .map(|(i, row)| (base + i as u64, row.0, row.1, row.2, row.3))
            .collect();
        let mut work_gifts: Vec<_> = work_choices
            .par_iter()
            .filter_map(|row| {
                chosen
                    .binary_search(&(row.0, row.1, row.2, row.3))
                    .ok()
                    .map(|index| (base + index as u64, row.0, row.4, row.3))
            })
            .collect();
        if let Some((sender, recipient, good, quantity)) = self.manual
            && let Some(entry) = practice_minds
                .iter()
                .find(|person| person.person == sender)
                .and_then(|person| person.work.as_ref())
                .and_then(|work| work.engagement.as_ref())
            && entry.proposal.worker == recipient
            && entry.proposal.good == good
            && self.work_requests.is_some_and(|requests| {
                requests.memories.iter().any(|memory| {
                    memory.observer == sender
                        && memory.worker == recipient
                        && memory.recipe == entry.proposal.recipe
                        && memory
                            .last_success
                            .is_some_and(|receipt| receipt.request == entry.request)
                })
            })
            && let Ok(index) = chosen.binary_search(&(sender, recipient, good, quantity))
        {
            work_gifts.push((base + index as u64, sender, entry.request, quantity));
        }
        #[cfg(feature = "profile")]
        drop(profile_phase);
        Ok(Plan {
            actors,
            actions,
            records,
            work_gifts,
        })
    }
}
impl Plan {
    pub(crate) fn gift_opportunities(&self) -> impl ParallelIterator<Item = GiftOpportunity> + '_ {
        self.records.par_iter().map(|&(transaction, giver, recipient, _, quantity)| {
            GiftOpportunity { transaction, giver, recipient, quantity }
        })
    }

    pub(crate) fn retain_gift_transactions(&mut self, allow: impl Fn(u64, u64) -> bool + Sync) {
        self.records = std::mem::take(&mut self.records)
            .into_par_iter().filter(|row| allow(row.1, row.0)).collect();
        let retained: HashSet<_> = self.records.par_iter().map(|row| row.0).collect();
        self.actions = std::mem::take(&mut self.actions)
            .into_par_iter().filter(|transaction| retained.contains(&transaction.id)).collect();
        self.work_gifts = std::mem::take(&mut self.work_gifts)
            .into_par_iter().filter(|row| retained.contains(&row.0)).collect();
        self.actors = self.records.par_iter().map(|row| row.1).collect();
    }

    pub(crate) fn completed_work_gifts(&self, events: &Events) -> Vec<(u64, u64, u64)> {
        let accepted: HashSet<_> = events
            .physical_actions
            .par_iter()
            .filter(|event| event.accepted)
            .map(|event| event.id)
            .collect();
        self.work_gifts
            .par_iter()
            .filter(|row| accepted.contains(&row.0))
            .map(|row| (row.1, row.2, row.3))
            .collect()
    }
    pub(crate) fn practice_gifts(&self, events: &Events) -> Vec<(u64, u64, u64, u32, u64)> {
        if let Some(first) = self.records.first()
            && let Ok(start) = events
                .physical_actions
                .binary_search_by_key(&first.0, |row| row.id)
            && let Some(end) = start.checked_add(self.records.len())
            && let Some(outcomes) = events.physical_actions.get(start..end)
            && self
                .records
                .par_iter()
                .zip(outcomes.par_iter())
                .all(|(record, outcome)| record.0 == outcome.id)
        {
            return self
                .records
                .par_iter()
                .zip(outcomes.par_iter())
                .filter_map(|(record, outcome)| outcome.accepted.then_some(*record))
                .collect();
        }
        let accepted: HashSet<_> = events
            .physical_actions
            .par_iter()
            .filter(|event| event.accepted)
            .map(|event| event.id)
            .collect();
        self.records
            .par_iter()
            .filter(|record| accepted.contains(&record.0))
            .copied()
            .collect()
    }
    /// Learn only from food that was actually received in this boundary.
    pub fn learn_sharing(&self, giving: &mut Giving, events: &Events, goods: &[Good], tick: u64) {
        if giving.learning.is_empty() || self.records.is_empty() {
            return;
        }
        let accepted: HashSet<_> = events
            .physical_actions
            .par_iter()
            .filter(|e| e.accepted)
            .map(|e| e.id)
            .collect();
        let food: HashSet<_> = goods
            .iter()
            .filter(|g| g.food.is_some())
            .map(|g| g.id)
            .collect();
        let mut recipients: Vec<_> = self
            .records
            .par_iter()
            .filter(|r| accepted.contains(&r.0) && food.contains(&r.3))
            .map(|r| (r.2, r.0, r.1))
            .collect();
        recipients.par_sort_unstable();
        giving
            .learning
            .par_iter_mut()
            .filter(|p| p.enabled)
            .for_each(|p| {
                let start = recipients.partition_point(|row| row.0 < p.person);
                let end = recipients.partition_point(|row| row.0 <= p.person);
                let count = u32::try_from(end - start).unwrap_or(u32::MAX);
                p.experiences = p.experiences.saturating_add(count).min(p.capacity);
                if end > start {
                    p.last_helper = Some(recipients[end - 1].2);
                    p.last_help_at = Some(tick);
                }
            });
    }
    pub fn clear_fulfilled_requests(&self, giving: &mut Giving, events: &Events, goods: &[Good]) {
        if giving.requests.is_empty() || self.records.is_empty() {
            return;
        }
        let accepted: HashSet<_> = events
            .physical_actions
            .par_iter()
            .filter(|e| e.accepted)
            .map(|e| e.id)
            .collect();
        let food: HashSet<_> = goods
            .iter()
            .filter(|g| g.food.is_some())
            .map(|g| g.id)
            .collect();
        let fulfilled: HashSet<_> = self
            .records
            .par_iter()
            .filter(|r| accepted.contains(&r.0) && food.contains(&r.3))
            .map(|r| (r.2, r.1))
            .collect();
        giving.requests = giving
            .requests
            .par_iter()
            .filter(|r| !fulfilled.contains(&(r.requester, r.target)))
            .cloned()
            .collect();
    }
    /// Each recipient personally interprets an accepted gift.
    pub fn help(&self, events: &Events) -> Vec<(u64, u64)> {
        let accepted: HashSet<_> = events
            .physical_actions
            .par_iter()
            .filter(|event| event.accepted)
            .map(|event| event.id)
            .collect();
        self.records
            .par_iter()
            .filter(|record| accepted.contains(&record.0))
            .map(|record| (record.2, record.1))
            .collect()
    }
}

#[cfg(test)]
#[path = "../tests/support/giving_receipts.rs"]
mod receipt_tests;
