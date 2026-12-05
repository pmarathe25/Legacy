//! Absolute deadlines for deliberate work on a mechanical experiment.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalPreparation {
    pub request: game_mechanics::Experiment,
    pub started_at_millis: u128,
    pub finishes_at_millis: u128,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub witnesses: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicalPreparationOutcome {
    Started,
    Cancelled,
    Interrupted,
    Tested,
    Contended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicalPreparationEvent {
    pub actor: u64,
    pub apparatus: u64,
    pub at_millis: u128,
    pub finishes_at_millis: u128,
    pub outcome: MechanicalPreparationOutcome,
}

impl MechanicalPreparation {
    fn event(
        &self,
        now: u128,
        outcome: MechanicalPreparationOutcome,
    ) -> MechanicalPreparationEvent {
        MechanicalPreparationEvent {
            actor: self.request.actor,
            apparatus: self.request.apparatus,
            at_millis: now,
            finishes_at_millis: self.finishes_at_millis,
            outcome,
        }
    }
}

#[derive(Default)]
pub(super) struct Preparations {
    by_time: BTreeMap<(u128, u64), MechanicalPreparation>,
    by_actor: BTreeMap<u64, u128>,
}

impl Preparations {
    pub(super) fn compile(
        rows: Vec<MechanicalPreparation>,
        duration: Option<u64>,
        core: &CoreInterval,
        world: &game_mechanics::World,
    ) -> Result<Self, String> {
        if duration == Some(0) || (!rows.is_empty() && duration.is_none()) {
            return Err("mechanical preparation needs a positive duration".into());
        }
        let now = core.simulated_millis();
        let exists = |id| indexed(&core.people, id, |person| person.id).is_some();
        let mut queue = Self::default();
        for row in rows {
            let request = row.request;
            let known_output = world.design_by_id(request.apparatus).is_some_and(|design| {
                indexed(&design.parts, request.output_part, |part| part.id).is_some()
            });
            if row.started_at_millis > now
                || row.finishes_at_millis < now
                || row
                    .started_at_millis
                    .checked_add(u128::from(duration.unwrap_or(0)))
                    != Some(row.finishes_at_millis)
                || !exists(request.actor)
                || !known_output
                || !valid_trial(request)
                || row.witnesses.windows(2).any(|pair| pair[0] >= pair[1])
                || row
                    .witnesses
                    .iter()
                    .any(|&id| id == request.actor || !exists(id))
                || queue.by_actor.contains_key(&request.actor)
            {
                return Err("invalid pending mechanical preparation".into());
            }
            queue.insert(row);
        }
        Ok(queue)
    }

    fn insert(&mut self, row: MechanicalPreparation) {
        let key = (row.finishes_at_millis, row.request.actor);
        self.by_actor.insert(key.1, key.0);
        self.by_time.insert(key, row);
    }

    fn remove(&mut self, actor: u64) -> Option<MechanicalPreparation> {
        let finish = self.by_actor.remove(&actor)?;
        self.by_time.remove(&(finish, actor))
    }

    fn get(&self, actor: u64) -> Option<&MechanicalPreparation> {
        self.by_time.get(&(*self.by_actor.get(&actor)?, actor))
    }

    pub(super) fn people(&self) -> impl Iterator<Item = u64> + '_ {
        self.by_actor.keys().copied()
    }

    pub(super) fn snapshot(&self) -> Vec<MechanicalPreparation> {
        self.by_time.values().cloned().collect()
    }
}

fn valid_trial(request: game_mechanics::Experiment) -> bool {
    request.input_force != 0 && request.input_distance != 0
}

pub(in super::super) struct SettledPreparations {
    pub events: Vec<MechanicalPreparationEvent>,
    pub observations: Vec<game_mechanics::Observation>,
}

impl CoreHost {
    pub(in super::super) fn mechanical_preparation_people(&self) -> impl Iterator<Item = u64> + '_ {
        self.mechanics
            .iter()
            .flat_map(|owner| owner.preparations.people())
    }

    pub(in super::super) fn next_mechanical_trial(&self) -> Option<u64> {
        let ((finish, _), _) = self
            .mechanics
            .as_ref()?
            .preparations
            .by_time
            .first_key_value()?;
        u64::try_from(finish.saturating_sub(self.core.simulated_millis())).ok()
    }

    pub(in super::super) fn uses_mechanical_preparation(&self) -> bool {
        self.mechanics
            .as_ref()
            .is_some_and(|owner| owner.trial_setup_millis.is_some())
    }

    pub(in super::super) fn pending_mechanical_trial(
        &self,
        actor: u64,
    ) -> Option<&MechanicalPreparation> {
        self.mechanics.as_ref()?.preparations.get(actor)
    }

    /// Inspect only the controlled person's own current preparation.
    pub fn controlled_mechanical_trial(
        &self,
        actor: u64,
    ) -> Result<Option<&MechanicalPreparation>, String> {
        self.controlled_person(actor)?;
        Ok(self.pending_mechanical_trial(actor))
    }

    pub(in super::super) fn cancel_mechanical_trials_for_rest(
        &mut self,
        actors: &[u64],
    ) -> Vec<MechanicalPreparationEvent> {
        let now = self.core.simulated_millis();
        let Some(owner) = self.mechanics.as_mut() else {
            return Vec::new();
        };
        let events: Vec<_> = actors
            .iter()
            .filter_map(|&actor| {
                owner
                    .preparations
                    .remove(actor)
                    .map(|row| row.event(now, MechanicalPreparationOutcome::Cancelled))
            })
            .collect();
        if !events.is_empty() {
            self.work_checked_revision = None;
        }
        events
    }

    /// Begin a controlled person's chosen experiment with the authored setup time.
    pub fn begin_controlled_mechanical_trial(
        &mut self,
        request: game_mechanics::Experiment,
    ) -> Result<MechanicalPreparationEvent, String> {
        self.controlled_person(request.actor)?;
        let blocked = self.decision_occupations(&[]).unwrap_or_default();
        self.begin_mechanical_trials(&[request], &[], &blocked)?
            .into_iter()
            .next()
            .ok_or_else(|| "trial needs time, available effort, and reachable parts".into())
    }

    /// End a controlled person's setup at its current elapsed time.
    pub fn cancel_controlled_mechanical_trial(
        &mut self,
        actor: u64,
    ) -> Result<MechanicalPreparationEvent, String> {
        self.controlled_person(actor)?;
        let now = self.core.simulated_millis();
        let owner = self.mechanics.as_mut().ok_or("mechanics is not enabled")?;
        let row = owner
            .preparations
            .remove(actor)
            .ok_or("no trial is being prepared")?;
        self.work_checked_revision = None;
        Ok(row.event(now, MechanicalPreparationOutcome::Cancelled))
    }

    pub(in super::super) fn begin_mechanical_trials(
        &mut self,
        requests: &[game_mechanics::Experiment],
        witnesses: &[MechanicalWitnessRequest],
        blocked: &[u64],
    ) -> Result<Vec<MechanicalPreparationEvent>, String> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let now = self.core.simulated_millis();
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        let duration = owner
            .trial_setup_millis
            .ok_or("elapsed trial setup is disabled")?;
        let finish = now
            .checked_add(u128::from(duration))
            .ok_or("trial deadline overflow")?;
        if self.core.has_due_event()? || self.next_mechanical_trial() == Some(0) {
            return Err("publish pending interval events before beginning a trial".into());
        }
        if requests
            .windows(2)
            .any(|pair| pair[0].actor >= pair[1].actor)
        {
            return Err("mechanical trial actors must be unique and sorted".into());
        }
        let mut watchers = witnesses.to_vec();
        watchers.par_sort_unstable_by_key(|watch| (watch.actor, watch.observer));
        watchers.dedup();
        let working = self.mechanical_trial_workers();
        let preparations: Vec<_> = requests
            .par_iter()
            .filter_map(|&request| {
                if !valid_trial(request)
                    || owner.preparations.by_actor.contains_key(&request.actor)
                    || !owner.eligible(self, &request, blocked, &working)
                {
                    return None;
                }
                let start = watchers.partition_point(|watch| watch.actor < request.actor);
                let end = watchers.partition_point(|watch| watch.actor <= request.actor);
                Some(MechanicalPreparation {
                    request,
                    started_at_millis: now,
                    finishes_at_millis: finish,
                    witnesses: watchers[start..end]
                        .iter()
                        .map(|watch| watch.observer)
                        .collect(),
                })
            })
            .collect();
        let events = preparations
            .par_iter()
            .map(|row| row.event(now, MechanicalPreparationOutcome::Started))
            .collect();
        let owner = self.mechanics.as_mut().expect("mechanics checked");
        for row in preparations {
            owner.preparations.insert(row);
        }
        self.work_checked_revision = None;
        Ok(events)
    }

    pub(in super::super) fn settle_mechanical_trials(
        &mut self,
        external: &[u64],
    ) -> Result<SettledPreparations, String> {
        let now = self.core.simulated_millis();
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        let due: Vec<_> = owner
            .preparations
            .by_time
            .range(..=(now, u64::MAX))
            .map(|(_, row)| row)
            .collect();
        let busy = self.blocked_with_rest(external);
        let busy = busy.as_deref().unwrap_or(external);
        let working = self.mechanical_trial_workers();
        let mut requests: Vec<_> = due
            .par_iter()
            .filter_map(|row| {
                owner
                    .eligible(self, &row.request, busy, &working)
                    .then_some(row.request)
            })
            .collect();
        requests.par_sort_unstable_by_key(|row| row.actor);
        let working = &working;
        let host = &*self;
        let witnesses: Vec<_> = due
            .par_iter()
            .flat_map_iter(|row| {
                let actor = row.request.actor;
                row.witnesses.iter().filter_map(move |&observer| {
                    (busy.binary_search(&observer).is_err()
                        && !working.contains(&observer)
                        && indexed(&host.core.people, observer, |person| person.id)
                            .is_some_and(|person| person.health != 0 && person.region.is_some())
                        && host.same_local_endpoint(actor, observer))
                    .then_some(MechanicalWitnessRequest { observer, actor })
                })
            })
            .collect();
        let ready: Vec<_> = due.into_iter().map(|row| row.request.actor).collect();
        let observations = self.commit_chosen_mechanics(&requests)?;
        self.remember_mechanical_witnesses(&witnesses, &observations);
        let owner = self.mechanics.as_mut().expect("mechanics checked");
        let mut events: Vec<_> = ready
            .into_iter()
            .map(|actor| {
                let row = owner.preparations.remove(actor).expect("trial is due");
                let outcome = indexed(&observations, actor, |row| row.actor).map_or(
                    MechanicalPreparationOutcome::Interrupted,
                    |observation| match observation.outcome {
                        game_mechanics::Outcome::Contended => {
                            MechanicalPreparationOutcome::Contended
                        }
                        _ => MechanicalPreparationOutcome::Tested,
                    },
                );
                row.event(now, outcome)
            })
            .collect();
        events.par_sort_unstable_by_key(|event| event.actor);
        self.work_checked_revision = None;
        Ok(SettledPreparations {
            events,
            observations,
        })
    }

    fn mechanical_trial_workers(&self) -> HashSet<u64> {
        self.core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect()
    }
}
