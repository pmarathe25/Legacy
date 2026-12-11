//! Personal investigation of an observed shortage at a work site.
use super::*;
use game_economy_local_transport::{Endpoint, walking::Location};
use game_goals::{
    Goal,
    inquiry::{Attempt, Choice, Event, Evidence, Investigation, Outcome, Preference, Technique},
};
use game_lots::Place;
use game_production_model::Recipe;
use std::{cmp::Reverse, sync::Arc};

impl CoreHost {
    pub(super) fn investigate_craft_goals(&mut self, blocked: &[u64]) -> Vec<Event> {
        let Some(goals) = &self.goals else {
            return Vec::new();
        };
        let Some(investigation) = &goals.investigation else {
            return Vec::new();
        };
        let now = self.core.simulated_millis();
        let tick = self.core.physical.tick();
        let busy = self.blocked_with_rest(blocked);
        let blocked = busy.as_deref().unwrap_or(blocked);
        let mut active: Vec<_> = goals
            .people
            .par_iter()
            .filter_map(|goal| {
                if !goal.enabled
                    || goal.progress >= goal.target
                    || !goals.ready_at(goal, tick, Some(now))
                    || blocked.binary_search(&goal.person).is_ok()
                {
                    return None;
                }
                let slot = investigation
                    .people
                    .binary_search_by_key(&goal.person, |row| row.person)
                    .ok()?;
                Some((goal, investigation.people[slot]))
            })
            .collect();
        if active.is_empty() {
            return Vec::new();
        }
        active.par_sort_unstable_by_key(|(goal, _)| {
            (goal.person, Reverse(goal.priority), goal.recipe)
        });
        let work = self.core.physical.work();
        let mut working: Vec<_> = work
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        working.par_sort_unstable();
        let available = |person| {
            blocked.binary_search(&person).is_err() && working.binary_search(&person).is_err()
        };
        let mut actions: Vec<_> = active
            .par_chunk_by(|a, b| a.0.person == b.0.person)
            .filter_map(|rows| {
                let (goal, preference) = rows[0];
                if !available(goal.person) {
                    return None;
                }
                self.craft_inquiry(goal, preference, investigation, now)
            })
            .collect();
        actions.par_sort_unstable_by_key(|row| row.1.person);
        // An adviser can spend their attention on one question per decision.
        // A mature question precedes newer questions from the same opening state.
        let mut answers: Vec<_> = actions
            .par_iter()
            .enumerate()
            .filter_map(|(index, &(asked, event))| {
                let Outcome::Learned {
                    evidence: Evidence::Advice { peer },
                    ..
                } = event.attempt.outcome
                else {
                    return None;
                };
                Some((peer, asked, event.person, index))
            })
            .collect();
        answers.par_sort_unstable();
        let mut accepted: Vec<_> = answers
            .par_chunk_by(|a, b| a.0 == b.0)
            .filter_map(|rows| {
                let (peer, _, _, index) = rows[0];
                let doing_own_action = actions
                    .binary_search_by_key(&peer, |row| row.1.person)
                    .ok()
                    .is_some_and(|slot| actions[slot].1.attempt.outcome != Outcome::Unanswered);
                (available(peer) && !doing_own_action).then_some(index)
            })
            .collect();
        accepted.par_sort_unstable();
        let events: Vec<_> = actions
            .into_iter()
            .enumerate()
            .filter_map(|(index, (_, event))| match event.attempt.outcome {
                Outcome::Learned {
                    evidence: Evidence::Advice { .. },
                    ..
                } if accepted.binary_search(&index).is_err() => None,
                _ => Some(event),
            })
            .collect();
        if events.is_empty() {
            return events;
        }
        let goals = self.goals.as_mut().expect("active work goals");
        let investigation =
            Arc::make_mut(goals.investigation.as_mut().expect("known investigation"));
        investigation.publish(&events);
        if let Some(knowledge) = self
            .skills
            .as_mut()
            .and_then(|skills| skills.owner.recipe_knowledge.as_mut())
        {
            let instructions: Vec<_> = events
                .par_iter()
                .filter_map(|event| {
                    let Outcome::Learned { plan, .. } = event.attempt.outcome else {
                        return None;
                    };
                    Some((event.person, plan.recipe))
                })
                .collect();
            knowledge.retain_instructions(&instructions);
        }
        if events
            .iter()
            .any(|row| row.attempt.outcome == Outcome::Reconsidered)
        {
            goals.people.par_iter_mut().for_each(|goal| {
                if let Ok(slot) = events.binary_search_by_key(&goal.person, |event| event.person) {
                    let attempt = events[slot].attempt;
                    if attempt.goal == goal.recipe && attempt.outcome == Outcome::Reconsidered {
                        goal.enabled = false;
                    }
                }
            });
        }
        events
    }

    fn craft_inquiry(
        &self,
        goal: &Goal,
        preference: Preference,
        investigation: &Investigation,
        now: u128,
    ) -> Option<(u128, Event)> {
        let person = self.core.person(goal.person)?;
        let region = person.region?;
        if person.controlled
            || person.health == 0
            || !person.willing_to_work
            || person.hunger > self.ordinary_work_hunger_limit()
            || self.held_at(person.id).is_some()
            || self.local_location(person.id).is_some_and(|at| {
                !matches!(
                    at,
                    Location::At {
                        endpoint: Endpoint::Stock,
                        ..
                    }
                )
            })
        {
            return None;
        }
        let recipe = self.craft_recipe(goal.recipe)?;
        let attempt = investigation.attempt(person.id, goal.recipe);
        if matches!(
            attempt.map(|row| row.outcome),
            Some(Outcome::Learned { .. })
        ) {
            return None;
        }
        let instant = self.core.physical.lot_instant(self.core.physical.tick());
        let missing = game_goals::planning::missing_input(recipe, |good| {
            self.core
                .physical
                .custody(Place::Stock { region, good })
                .map_or(0, |stock| {
                    stock
                        .lots
                        .iter()
                        .filter(|lot| {
                            lot.good == good && lot.expires_at.is_none_or(|end| end > instant)
                        })
                        .fold(0u64, |sum, lot| sum.saturating_add(lot.quantity))
                })
        })?;
        let component = missing.good;
        let contact = |peer| {
            self.core.person(peer).is_some_and(|other| {
                other.region == Some(region)
                    && other.health > 0
                    && !other.controlled
                    && self.same_local_endpoint(person.id, peer)
            })
        };
        let event = |outcome| Event {
            person: person.id,
            at_millis: now,
            attempt: Attempt {
                goal: goal.recipe,
                component,
                outcome,
            },
        };

        if let Some(Attempt {
            component: previous,
            outcome:
                Outcome::Asked {
                    peer,
                    at_millis,
                    expires_at,
                },
            ..
        }) = attempt
            && previous == component
        {
            if now >= expires_at {
                return Some((at_millis, event(Outcome::Unanswered)));
            }
            let plan = (now > at_millis && contact(peer))
                .then(|| self.craft_advice(person.id, peer, recipe, component))
                .flatten()?;
            return Some((
                at_millis,
                event(Outcome::Learned {
                    evidence: Evidence::Advice { peer },
                    plan,
                }),
            ));
        }

        let manual = preference
            .consult
            .filter(|&value| value > preference.idle)
            .and_then(|_| self.craft_manual(person.id, investigation, recipe, component));
        let already_asked = attempt
            .is_some_and(|row| row.component == component && row.outcome == Outcome::Unanswered);
        let peer_present = !already_asked && preference.ask.is_some_and(|ask| contact(ask.peer));
        let outcome = match preference.choose(peer_present, manual.map(|row| row.0))? {
            Choice::Ask(question) => Outcome::Asked {
                peer: question.peer,
                at_millis: now,
                expires_at: now.checked_add(u128::from(question.lifetime_millis.get()))?,
            },
            Choice::Consult(item) => Outcome::Learned {
                evidence: Evidence::Text { item },
                plan: manual.expect("selected accessible manual").1,
            },
            Choice::Reconsider => Outcome::Reconsidered,
        };
        Some((now, event(outcome)))
    }

    fn craft_recipe(&self, recipe: u32) -> Option<&Recipe> {
        let recipes = self.core.physical.recipes();
        recipes
            .binary_search_by_key(&recipe, |row| row.id)
            .ok()
            .map(|index| &recipes[index])
    }

    fn craft_advice(
        &self,
        person: u64,
        peer: u64,
        recipe: &Recipe,
        component: u32,
    ) -> Option<Technique> {
        let knowledge = self.skills.as_ref()?.owner.recipe_knowledge.as_ref()?;
        let relevant = |candidate| {
            self.craft_recipe(candidate)
                .and_then(|candidate| Technique::for_component(recipe, candidate, component))
        };
        let candidate = knowledge.requested_technique(peer, person, |id| relevant(id).is_some())?;
        relevant(candidate)
    }

    fn craft_manual(
        &self,
        person: u64,
        investigation: &Investigation,
        recipe: &Recipe,
        component: u32,
    ) -> Option<(u64, Technique)> {
        let writing = self.writing.as_ref()?;
        let knowledge = self
            .skills
            .as_ref()
            .and_then(|skills| skills.owner.recipe_knowledge.as_ref());
        writing
            .remembered_readable(person, &self.core.physical)
            .filter_map(|memory| {
                let start = investigation
                    .manuals
                    .partition_point(|manual| manual.text.as_str() < memory.text.as_ref());
                let plan = investigation.manuals[start..]
                    .iter()
                    .take_while(|manual| manual.text.as_str() == memory.text.as_ref())
                    .filter(|manual| {
                        knowledge.is_none_or(|owner| owner.can_retain(person, manual.recipe))
                    })
                    .find_map(|manual| {
                        Technique::for_component(
                            recipe,
                            self.craft_recipe(manual.recipe)?,
                            component,
                        )
                    })?;
                Some((memory.read_at, memory.item, plan))
            })
            .max_by_key(|&(seen, item, _)| (seen, Reverse(item)))
            .map(|(_, item, plan)| (item, plan))
    }
}
