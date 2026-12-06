//! Personal skill credits from actual work, retained across interval saves.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSkillCredit {
    pub job: u64,
    pub worker: u64,
    pub recipe: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSkills {
    pub owner: game_economy_skills::Skills,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice_period_millis: Option<std::num::NonZeroU64>,
    /// Jobs with actual progress in the current practice period.
    #[serde(default)]
    pub practiced: Vec<CoreSkillCredit>,
    /// Jobs whose completion was published before this boundary.
    #[serde(default)]
    pub completed: Vec<CoreSkillCredit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoked_work: Option<InvokedWork>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvokedWork {
    pub job: u64,
    pub person: u64,
    pub recipe: u32,
    pub raw_rate: u64,
    pub own_factor: u64,
    pub bonus_rate: u64,
}

impl InvokedWork {
    pub(super) fn effective_rate(self) -> Option<u64> {
        self.raw_rate
            .checked_mul(self.own_factor)?
            .checked_add(self.bonus_rate)
    }
}

pub(super) struct TeachingFrame {
    pub skills: CoreSkills,
    pub lessons: Vec<(u64, u64)>,
    pub rate_changed: bool,
}

fn skill_credits(
    rows: &[CoreSkillCredit],
    recipes: &HashSet<u32>,
    tick: u64,
) -> Vec<game_economy_skills::Completion> {
    rows.par_iter()
        .filter(|row| recipes.contains(&row.recipe))
        .map(|row| game_economy_skills::Completion {
            job: row.job,
            worker: row.worker,
            recipe: row.recipe,
            finished_at: tick,
        })
        .collect()
}

impl CoreSkills {
    fn parallel_copy(&self) -> Self {
        let original = &self.owner;
        Self {
            owner: game_economy_skills::Skills {
                rules: original.rules.clone(),
                aliases: original.aliases.clone(),
                catalog_training: original.catalog_training.clone(),
                records: original.records.par_iter().cloned().collect(),
                events: original.events.par_iter().cloned().collect(),
                lessons: original.lessons.par_iter().cloned().collect(),
                teachers: original.teachers.par_iter().cloned().collect(),
                recipe_knowledge: original
                    .recipe_knowledge
                    .as_ref()
                    .map(game_economy_skills::recipe_knowledge::Knowledge::parallel_copy),
                inherit_teachers: original.inherit_teachers,
            },
            practiced: self.practiced.par_iter().copied().collect(),
            practice_period_millis: self.practice_period_millis,
            completed: self.completed.par_iter().copied().collect(),
            invoked_work: self.invoked_work,
        }
    }
    pub(super) fn initial_rates(
        &self,
        core: &CoreSnapshot,
        rates: &[(u64, u64)],
    ) -> Result<Vec<(u64, u64)>, String> {
        let people: HashSet<_> = core.people.par_iter().map(|person| person.id).collect();
        let recipes: HashSet<_> = core
            .physical
            .recipes
            .par_iter()
            .map(|recipe| recipe.id)
            .collect();
        self.owner
            .validate(&people, &recipes, core.physical.custody.tick)?;
        let index = self.owner.index();
        rates
            .par_iter()
            .map(|&(id, base)| {
                let factor = core
                    .physical
                    .work
                    .binary_search_by_key(&id, |row| row.job.id)
                    .ok()
                    .map_or(1, |position| {
                        let job = &core.physical.work[position].job;
                        index.rate(job.worker, job.recipe)
                    });
                Ok((
                    id,
                    base.checked_mul(factor).ok_or("skill work rate overflow")?,
                ))
            })
            .collect()
    }
    pub(super) fn practice_recipes(&self) -> HashSet<u32> {
        let owner = &self.owner;
        let mut recipes: HashSet<_> = owner
            .rules
            .par_iter()
            .filter(|rule| rule.practice_each_tick)
            .map(|rule| rule.recipe)
            .collect();
        if recipes.is_empty() {
            return recipes;
        }
        let aliases: Vec<_> = owner
            .aliases
            .par_iter()
            .filter(|alias| recipes.contains(&alias.canonical))
            .map(|alias| alias.recipe)
            .collect();
        recipes.extend(aliases);
        recipes
    }
    pub(super) fn validate(&self, core: &CoreInterval) -> Result<(), String> {
        let people: HashSet<_> = core.people.par_iter().map(|row| row.id).collect();
        let recipes: HashSet<_> = core
            .physical
            .recipes()
            .par_iter()
            .map(|row| row.id)
            .collect();
        self.owner
            .validate(&people, &recipes, core.physical.tick())?;
        if self.owner.records.par_iter().any(|record| {
            record.credited_jobs.iter().any(|credit| {
                credit.at_millis.is_some_and(|at| at > core.simulated_millis())
            })
        }) {
            return Err("skill attribution is from the future".into());
        }
        if self.invoked_work.is_some_and(|work| {
            work.job == 0
                || work.raw_rate == 0
                || work.own_factor == 0
                || work.effective_rate().is_none()
                || !people.contains(&work.person)
                || !recipes.contains(&work.recipe)
        }) {
            return Err("invalid recalled work expertise".into());
        }
        for rows in [&self.practiced, &self.completed] {
            if rows
                .par_windows(2)
                .any(|pair| (pair[0].job, pair[0].worker) >= (pair[1].job, pair[1].worker))
                || rows.par_iter().any(|row| {
                    row.job == 0 || !people.contains(&row.worker) || !recipes.contains(&row.recipe)
                })
            {
                return Err("invalid pending skill credit".into());
            }
        }
        Ok(())
    }
}

impl CoreHost {
    /// Set a job's work rate from the person's own skill at the time it starts.
    pub(super) fn skill_start_rates(
        &self,
        starts: &[(game_production_model::Start, u64)],
    ) -> Result<Option<Vec<(game_production_model::Start, u64)>>, String> {
        let Some(index) = &self.skill_rates else {
            return Ok(None);
        };
        if starts.is_empty() {
            return Ok(None);
        }
        starts
            .par_iter()
            .map(|&(start, base)| {
                let rate = base
                    .checked_mul(index.rate(start.worker, start.recipe))
                    .ok_or("skill work rate overflow")?;
                Ok((start, rate))
            })
            .collect::<Result<Vec<_>, String>>()
            .map(Some)
    }
    pub(super) fn plan_skill_practice(&self, millis: u64) -> Vec<CoreSkillCredit> {
        if millis == 0 {
            return Vec::new();
        }
        let recipes = &self.skill_practice_recipes;
        if recipes.is_empty() {
            return Vec::new();
        }
        let Some(interval) = self.core.physical.work_interval() else {
            return Vec::new();
        };
        let practiced = &self.skills.as_ref().expect("practice recipes have an owner").practiced;
        let uncredited = |job, worker| {
            practiced.binary_search_by_key(&(job, worker), |row| (row.job, row.worker)).is_err()
        };
        let mut credits: Vec<_> = interval
            .rates
            .par_iter()
            .filter(|(_, rate)| *rate > 0)
            .filter_map(|&(job, _)| {
                let index = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&job, |row| row.job.id)
                    .ok()?;
                let work = &self.core.physical.work()[index];
                (work.job.remaining > 0 && recipes.contains(&work.job.recipe)
                    && uncredited(job, work.job.worker)).then_some(
                    CoreSkillCredit {
                        job,
                        worker: work.job.worker,
                        recipe: work.job.recipe,
                    },
                )
            })
            .collect();
        if let Some(shared) = &self.shared_work {
            credits.par_extend(
                shared
                    .sessions
                    .par_iter()
                    .filter(|session| {
                        recipes.contains(&session.event.recipe)
                            && uncredited(session.event.job, session.event.person)
                            && self
                                .core
                                .physical
                                .work()
                                .binary_search_by_key(&session.event.job, |row| row.job.id)
                                .ok()
                                .is_some_and(|i| self.core.physical.work()[i].job.remaining > 0)
                    })
                    .map(|session| CoreSkillCredit {
                        job: session.event.job,
                        worker: session.event.person,
                        recipe: session.event.recipe,
                    }),
            );
        }
        credits
    }
    pub(super) fn remember_skill_practice(&mut self, rows: Vec<CoreSkillCredit>) {
        if rows.is_empty() {
            return;
        }
        let owner = self.skills.as_mut().expect("planned skill owner");
        owner.practiced.par_extend(rows);
        owner
            .practiced
            .par_sort_unstable_by_key(|row| (row.job, row.worker));
        owner.practiced.dedup_by_key(|row| (row.job, row.worker));
    }

    pub(super) fn next_skill_practice(&self) -> Option<u64> {
        let owner = self.skills.as_ref()?;
        let period = owner.practice_period_millis?.get();
        if self.skill_practice_recipes.is_empty()
            || (owner.practiced.is_empty() && self.core.physical.work().is_empty())
        {
            return None;
        }
        Some(period - (self.core.simulated_millis() % u128::from(period)) as u64)
    }

    pub(super) fn publish_skill_practice(
        &mut self,
        due: bool,
    ) -> Vec<game_economy_skills::SkillEvent> {
        let Some(owner) = self.skills.as_mut().filter(|owner| due && !owner.practiced.is_empty()) else {
            return Vec::new();
        };
        let tick = self.core.physical.tick();
        let credits = skill_credits(&owner.practiced, &self.skill_practice_recipes, tick);
        let mut next = owner
            .owner
            .prepare_at(&credits, tick, Some(self.core.simulated_millis()));
        let events = std::mem::take(&mut next.events);
        if !events.is_empty() {
            self.skill_rates = Some(next.index());
        }
        owner.owner = next;
        owner.practiced.clear();
        events
    }
    pub(super) fn plan_skill_completions(&self, finished: &[u64]) -> Vec<CoreSkillCredit> {
        if self.skills.is_none() || finished.is_empty() {
            return Vec::new();
        }
        let mut credits: Vec<_> = finished
            .par_iter()
            .filter_map(|&job| {
                let index = self
                    .core
                    .physical
                    .work()
                    .binary_search_by_key(&job, |row| row.job.id)
                    .ok()?;
                let work = &self.core.physical.work()[index];
                Some(CoreSkillCredit {
                    job,
                    worker: work.job.worker,
                    recipe: work.job.recipe,
                })
            })
            .collect();
        if let Some(shared) = &self.shared_work {
            let jobs: HashSet<_> = finished.par_iter().copied().collect();
            credits.par_extend(
                shared
                    .sessions
                    .par_iter()
                    .filter(|session| {
                        jobs.contains(&session.event.job) && session.elapsed_millis > 0
                    })
                    .map(|session| CoreSkillCredit {
                        job: session.event.job,
                        worker: session.event.person,
                        recipe: session.event.recipe,
                    }),
            );
        }
        credits
    }
    pub(super) fn remember_skill_completions(&mut self, rows: Vec<CoreSkillCredit>) {
        if rows.is_empty() {
            return;
        }
        let owner = self.skills.as_mut().expect("planned skill owner");
        owner.completed.par_extend(rows);
        owner
            .completed
            .par_sort_unstable_by_key(|row| (row.job, row.worker));
        owner.completed.dedup_by_key(|row| (row.job, row.worker));
    }
    pub(super) fn stage_skills(&self, finished: &[u64], tick: u64) -> Option<CoreSkills> {
        let owner = self.skills.as_ref()?;
        let practiced = &self.skill_practice_recipes;
        let mut completed = owner.completed.clone();
        completed.par_extend(self.plan_skill_completions(finished));
        let mut credits: Vec<_> = completed
            .into_par_iter()
            .filter(|row| !practiced.contains(&row.recipe))
            .map(|row| game_economy_skills::Completion {
                job: row.job,
                worker: row.worker,
                recipe: row.recipe,
                finished_at: tick,
            })
            .collect();
        if owner.practice_period_millis.is_none() {
            credits.par_extend(skill_credits(&owner.practiced, practiced, tick));
        }
        if credits.is_empty()
            && owner.owner.events.is_empty()
            && (owner.practice_period_millis.is_some() || owner.practiced.is_empty())
            && owner.completed.is_empty()
        {
            return None;
        }
        Some(CoreSkills {
            owner: owner.owner.prepare(&credits, tick),
            practice_period_millis: owner.practice_period_millis,
            practiced: if owner.practice_period_millis.is_some() {
                owner.practiced.clone()
            } else {
                Vec::new()
            },
            completed: vec![],
            invoked_work: owner.invoked_work,
        })
    }
    /// A real meeting can become a lesson through the teacher's and student's choices.
    pub(super) fn stage_skill_teaching(
        &self,
        social: &game_social::Social,
        tick: u64,
    ) -> Option<TeachingFrame> {
        let owner = self.skills.as_ref()?;
        if owner.owner.teachers.is_empty() || social.events.is_empty() {
            return None;
        }
        let pairs: Vec<_> = social
            .events
            .par_iter()
            .filter(|event| {
                [event.a, event.b].into_iter().all(|person| {
                    self.core
                        .people
                        .binary_search_by_key(&person, |row| row.id)
                        .ok()
                        .is_some_and(|index| {
                            !self.core.people[index].controlled
                                && self.core.people[index].health > 0
                        })
                })
            })
            .map(|event| (event.a, event.b))
            .collect();
        if pairs.is_empty() {
            return None;
        }
        let mut pressured: Vec<_> = social
            .events
            .par_iter()
            .flat_map_iter(|event| {
                event
                    .pressured_people()
                    .map(|person| (event.a, event.b, person))
            })
            .collect();
        if let Some(opinions) = self
            .opinions
            .as_ref()
            .filter(|_| social.pressures.par_iter().any(|policy| policy.enabled))
        {
            let mut policies: Vec<_> = social
                .pressures
                .par_iter()
                .filter(|policy| policy.enabled)
                .collect();
            policies.par_sort_unstable_by_key(|policy| policy.person);
            let feelings = opinions.ordered_index();
            pressured.par_extend(
                pairs
                    .par_iter()
                    .flat_map_iter(|&(a, b)| [(a, b), (b, a)])
                    .filter_map(|(teacher, student)| {
                        let policy = policies
                            .binary_search_by_key(&teacher, |policy| policy.person)
                            .ok()
                            .map(|index| policies[index])?;
                        let (fear, obligation) = feelings.feelings(teacher, student);
                        policy.responds(fear, obligation).then_some((
                            teacher.min(student),
                            teacher.max(student),
                            teacher,
                        ))
                    }),
            );
        }
        pressured.par_sort_unstable();
        pressured.dedup();
        let profiles = self
            .schedule
            .as_ref()
            .and_then(|schedule| schedule.personal_choices.as_deref());
        let plan = owner.owner.plan_teaching_with_index(
            &pairs,
            None,
            tick,
            self.skill_rates.as_ref()?,
            |teacher, student, enabled| {
                enabled
                    || pressured
                        .binary_search(&(teacher.min(student), teacher.max(student), teacher))
                        .is_ok()
            },
            |student, _, recipe, gap| {
                let Some(profiles) = profiles else {
                    return Some(0);
                };
                let index = profiles.binary_search_by_key(&student, |row| row.id).ok()?;
                let person = &profiles[index];
                let key = game_personal_choice::Key {
                    domain: personal_choice::PRACTICE_LESSON,
                    action: u64::from(recipe),
                };
                let value = game_personal_choice::score(
                    person,
                    key,
                    i64::try_from(gap).unwrap_or(i64::MAX),
                )?;
                (value > i128::from(person.idle)
                    || (value == i128::from(person.idle) && person.act_on_tie))
                    .then_some(value)
            },
        )?;
        let mut next = owner.parallel_copy();
        next.owner.events = owner
            .owner
            .events
            .par_iter()
            .filter(|event| event.tick == tick)
            .cloned()
            .collect();
        let previous = next.owner.lessons.len();
        let previous_events = next.owner.events.len();
        plan.commit(&mut next.owner);
        let rate_changed = next.owner.events.len() != previous_events;
        let learned = next.owner.lessons[previous..]
            .par_iter()
            .map(|lesson| (lesson.teacher, lesson.student))
            .collect();
        Some(TeachingFrame {
            skills: next,
            lessons: learned,
            rate_changed,
        })
    }
    pub(super) fn stage_skill_births(
        &self,
        staged: Option<CoreSkills>,
        family: Option<&super::family::FamilyFrame>,
        tick: u64,
    ) -> Result<Option<CoreSkills>, String> {
        let Some(family) =
            family.filter(|family| family.owner.rules.enroll_births && !family.newborns.is_empty())
        else {
            return Ok(staged);
        };
        let Some(original) = self.skills.as_ref().filter(|owner| {
            owner.owner.inherit_teachers
                || owner
                    .owner
                    .recipe_knowledge
                    .as_ref()
                    .is_some_and(|knowledge| knowledge.birth_profile.is_some())
        }) else {
            return Ok(staged);
        };
        let mut next = staged.unwrap_or_else(|| original.parallel_copy());
        if let Some(knowledge) = &mut next.owner.recipe_knowledge {
            knowledge.enroll_births(&family.newborns);
        }
        if !next.owner.inherit_teachers {
            return Ok(Some(next));
        }
        let mut owner = Some(next.owner);
        game_economy_skills::inherit(&mut owner, &family.owner, &family.newborns, tick)?;
        next.owner = owner.expect("staged skill owner");
        Ok(Some(next))
    }
}
