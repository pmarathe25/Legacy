//! Mechanical apparatus tied to real identified parts and physical access.
use super::*;
mod design;
mod inquiry;
mod processing;
mod shared;
mod trials;
pub use processing::MechanicalProcess;
pub use shared::CoreSharedApparatus;
pub use trials::{MechanicalPreparation, MechanicalPreparationEvent, MechanicalPreparationOutcome};

fn indexed<T>(rows: &[T], id: u64, key: impl Fn(&T) -> u64) -> Option<&T> {
    rows.first()
        .and_then(|first| id.checked_sub(key(first)))
        .and_then(|offset| usize::try_from(offset).ok())
        .filter(|&index| rows.get(index).is_some_and(|row| key(row) == id))
        .or_else(|| rows.binary_search_by_key(&id, key).ok())
        .map(|index| &rows[index])
}

fn parts_present(
    container: Option<&game_lots::Container>,
    apparatus: &game_mechanics::Apparatus,
    materials: &[MechanicalMaterial],
    tick: u64,
) -> bool {
    let Some(container) = container else {
        return false;
    };
    present_parts(container, apparatus, materials, tick).all(|(_, present)| present)
}

fn part_good(part: &game_mechanics::Part, materials: &[MechanicalMaterial]) -> Option<u32> {
    materials.binary_search_by_key(&part.component, |row| row.component).ok()
        .map(|index| materials[index].good)
}

fn matching_part(container: &game_lots::Container, id: u64, good: u32, now: u64) -> bool {
    let start = container.lots.partition_point(|lot| lot.good < good);
    container.lots[start..].iter().take_while(|lot| lot.good == good).any(|lot| {
        lot.item == Some(id) && lot.expires_at.is_none_or(|expires| expires > now)
    })
}

fn present_parts<'a>(
    container: &'a game_lots::Container,
    apparatus: &'a game_mechanics::Apparatus,
    materials: &'a [MechanicalMaterial],
    now: u64,
) -> impl Iterator<Item = (u64, bool)> + 'a {
    let items = (apparatus.parts.len() > 16 && container.lots.len() > 32).then(|| {
        container.lots.iter()
            .filter(|lot| lot.expires_at.is_none_or(|expires| expires > now))
            .filter_map(|lot| lot.item.map(|item| (item, lot.good)))
            .collect::<std::collections::HashMap<_, _>>()
    });
    apparatus.parts.iter().map(move |part| {
        let present = part_good(part, materials).is_some_and(|good| {
            items.as_ref().map_or_else(|| matching_part(container, part.id, good, now), |items| {
                items.get(&part.id) == Some(&good)
            })
        });
        (part.id, present)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalMaterial {
    pub component: u32,
    pub good: u32,
}

/// Physical resistance per unit of an identified good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalLoadMaterial {
    pub good: u32,
    pub force_per_unit: u64,
}

/// A person's exact attempt to move a local physical load with an apparatus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalLoadRequest {
    pub actor: u64,
    pub apparatus: u64,
    pub output_part: u64,
    pub input_force: u64,
    pub input_distance: u64,
    pub required_travel: u64,
    pub movement: game_lots::Movement,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicalLoadOutcome {
    Unavailable,
    Contended,
    Stalled,
    Broken,
    InsufficientTravel,
    Moved,
    Processed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalLoadResult {
    pub actor: u64,
    pub outcome: MechanicalLoadOutcome,
    pub observation: Option<game_mechanics::Observation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
}

/// One person's optional inclination to attempt an exact physical load action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalLoadPolicy {
    pub id: u64,
    pub request: MechanicalLoadRequest,
    #[serde(default = "default_experiment_value")]
    pub value: i64,
    #[serde(default)]
    pub willing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalCapability {
    pub person: u64,
    pub max_force: u64,
    pub max_distance: u64,
}

/// A person's own standing inclination to try a particular apparatus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalPolicy {
    pub id: u64,
    pub experiment: game_mechanics::Experiment,
    /// This person's own signed assessment, not an objective utility.
    #[serde(default = "default_experiment_value")]
    pub value: i64,
    #[serde(default)]
    pub willing: bool,
}

fn default_experiment_value() -> i64 {
    1
}

/// A person's signed reaction to personally remembered trial outcomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalReactions {
    #[serde(default)]
    pub moved: i64,
    #[serde(default)]
    pub stalled: i64,
    #[serde(default)]
    pub broken: i64,
    #[serde(default)]
    pub contended: i64,
}

/// A person's signed changes to a remembered trial's physical conditions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MechanicalTrialChange {
    pub force: i64,
    pub distance: i64,
    pub load: i64,
}

impl MechanicalTrialChange {
    fn apply(
        self,
        experiment: &mut game_mechanics::Experiment,
        previous: &game_mechanics::Observation,
        capability: &MechanicalCapability,
    ) {
        experiment.input_force = previous.input_force
            .saturating_add_signed(self.force).clamp(1, capability.max_force);
        experiment.input_distance = previous.input_distance
            .saturating_add_signed(self.distance).clamp(1, capability.max_distance);
        experiment.load_force = previous.load_force.saturating_add_signed(self.load).max(1);
    }
}

/// An individual's value for reopening an old stalled result with a new trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalRevisit {
    pub after_millis: u64,
    pub change: MechanicalTrialChange,
    pub value: i64,
}

/// Personal, outcome-dependent exploration; no outcome has an inherent value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MechanicalExploration {
    pub moved: MechanicalTrialChange,
    pub stalled: MechanicalTrialChange,
    pub broken: MechanicalTrialChange,
    pub contended: MechanicalTrialChange,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revisit_stall: Option<MechanicalRevisit>,
}

/// An individual's choices about sharing and accepting mechanical testimony.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalCommunication {
    #[serde(default)]
    pub share: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_fear_at_least: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share_obligation_at_least: Option<u64>,
    #[serde(default)]
    pub receive: bool,
    #[serde(default)]
    pub use_testimony: bool,
    /// If set, deliberately report this result instead of the observed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misrepresent: Option<game_mechanics::Outcome>,
}

/// A received claim, kept distinct from the recipient's own observations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalTestimony {
    pub speaker: u64,
    pub tick: u64,
    pub apparatus: u64,
    pub claimed_outcome: game_mechanics::Outcome,
}

/// An actual result personally observed by someone other than the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessedMechanicalResult {
    pub actor: u64,
    pub tick: u64,
    pub apparatus: u64,
    pub outcome: game_mechanics::Outcome,
}

/// A person's explicit choice to watch one actor's experiment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalWitnessRequest {
    pub observer: u64,
    pub actor: u64,
}

/// One person's optional interest in watching a particular other person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalWatchPolicy {
    pub id: u64,
    pub observer: u64,
    pub actor: u64,
    #[serde(default)]
    pub willing: bool,
    #[serde(default = "default_experiment_value")]
    pub value: i64,
}

/// The value a person assigns to a recognizable component as the input of a design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalDesignInput {
    pub component: u32,
    pub value: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalDesignPreferences {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<MechanicalDesignInput>,
    #[serde(default)]
    pub extra_part_value: i64,
    /// Interest in rebuilding a design from a personally retained trial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_value: Option<i64>,
    /// Interest in designs that route force through successive parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain_value: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_geometry_value: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub travel_geometry_value: Option<i64>,
    /// Interest in rebuilding a design from a personally witnessed trial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub witnessed_copy_value: Option<i64>,
    /// Interest in recovering parts from an apparatus the person saw break.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disassemble_broken_value: Option<i64>,
}

/// A person's retained experiments and interests in potential designs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MechanicalMemory {
    pub person: u64,
    pub capacity: usize,
    #[serde(default)]
    pub retain: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<MechanicalDesignPreferences>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reactions: Option<MechanicalReactions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exploration: Option<MechanicalExploration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inquiry: Option<game_mechanics::inquiry::Study>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub communication: Option<MechanicalCommunication>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub testimony: Vec<MechanicalTestimony>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub witnessed: Vec<WitnessedMechanicalResult>,
    #[serde(default)]
    pub observations: Vec<game_mechanics::Observation>,
}

impl MechanicalMemory {
    fn operated_design(&self, apparatus: u64) -> bool {
        self.observations.iter().any(|trial| {
            trial.apparatus == apparatus && trial.outcome != game_mechanics::Outcome::Contended
        })
    }

    fn witnessed_design(&self, apparatus: u64) -> bool {
        self.witnessed.iter().any(|trial| trial.apparatus == apparatus)
    }

    fn knows_design(&self, apparatus: u64) -> bool {
        self.operated_design(apparatus) || self.witnessed_design(apparatus)
    }

    fn replica_value(&self, apparatus: u64) -> Option<i64> {
        let preferences = self.design.as_ref()?;
        preferences.copy_value.filter(|_| self.operated_design(apparatus))
            .max(preferences.witnessed_copy_value.filter(|_| self.witnessed_design(apparatus)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreMechanics {
    pub world: game_mechanics::Snapshot,
    pub materials: Vec<MechanicalMaterial>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trial_setup_millis: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preparations: Vec<MechanicalPreparation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_materials: Vec<MechanicalLoadMaterial>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub processes: Vec<MechanicalProcess>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub load_policies: Vec<MechanicalLoadPolicy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watch_policies: Vec<MechanicalWatchPolicy>,
    pub capabilities: Vec<MechanicalCapability>,
    #[serde(default)]
    pub policies: Vec<MechanicalPolicy>,
    #[serde(default)]
    pub memories: Vec<MechanicalMemory>,
    #[serde(default)]
    pub observations: Vec<game_mechanics::Observation>,
}

pub(super) struct Runtime {
    world: game_mechanics::World,
    materials: Vec<MechanicalMaterial>,
    trial_setup_millis: Option<u64>,
    preparations: trials::Preparations,
    materials_by_good: Vec<MechanicalMaterial>,
    load_materials: Vec<MechanicalLoadMaterial>,
    processes: Vec<MechanicalProcess>,
    load_policies: Vec<MechanicalLoadPolicy>,
    watch_policies: Vec<MechanicalWatchPolicy>,
    capabilities: Vec<MechanicalCapability>,
    policies: Vec<MechanicalPolicy>,
    memories: Vec<MechanicalMemory>,
    observations: Vec<game_mechanics::Observation>,
}

impl CoreMechanics {
    pub(super) fn compile(
        self,
        core: &CoreInterval,
        pastimes: Option<&game_pastimes::Pastimes>,
    ) -> Result<Runtime, String> {
        if self
            .world
            .last_tick
            .is_some_and(|tick| tick > core.physical.tick())
            || self
                .materials
                .par_windows(2)
                .any(|rows| rows[0].component >= rows[1].component)
            || self
                .load_materials
                .par_windows(2)
                .any(|rows| rows[0].good >= rows[1].good)
            || self.processes.par_windows(2).any(|rows| rows[0].id >= rows[1].id)
            || self.processes.par_iter().any(|row| {
                row.id == 0
                    || row.input == row.output
                    || row.input_quantity == 0
                    || row.output_quantity == 0
                    || row.required_force == 0
                    || row.required_travel == 0
                    || [row.input, row.output].iter().any(|id| {
                        core.physical.goods().binary_search_by_key(id, |good| good.id).is_err()
                    })
            })
            || self.load_policies.par_windows(2).any(|rows| {
                (rows[0].request.actor, rows[0].id) >= (rows[1].request.actor, rows[1].id)
            })
            || self
                .watch_policies
                .par_windows(2)
                .any(|rows| (rows[0].observer, rows[0].id) >= (rows[1].observer, rows[1].id))
            || self.watch_policies.par_iter().any(|policy| {
                policy.id == 0
                    || policy.observer == 0
                    || policy.actor == 0
                    || policy.observer == policy.actor
                    || core
                        .people
                        .binary_search_by_key(&policy.observer, |person| person.id)
                        .is_err()
                    || core
                        .people
                        .binary_search_by_key(&policy.actor, |person| person.id)
                        .is_err()
            })
            || self.load_policies.par_iter().any(|policy| {
                let request = policy.request;
                policy.id == 0
                    || request.actor == 0
                    || request.apparatus == 0
                    || request.output_part == 0
                    || request.input_force == 0
                    || request.input_distance == 0
                    || request.required_travel == 0
                    || request.movement.id != 0
                    || request.movement.quantity == 0
                    || request.movement.to.is_none()
                    || (request.process.is_none() && request.movement.to == Some(request.movement.from))
                    || !request.movement.from.accepts(request.movement.good)
                    || request
                        .movement
                        .to
                        .is_some_and(|to| !to.accepts(request.movement.good))
                    || request.movement.item == Some(0)
                    || request.movement.batch == Some(0)
                    || (request.movement.item.is_some() && request.movement.quantity != 1)
                    || core
                        .people
                        .binary_search_by_key(&request.actor, |person| person.id)
                        .is_err()
                    || processing::load_force(&request, &self.load_materials, &self.processes).is_none()
                    || self
                        .world
                        .design_by_id(request.apparatus)
                        .is_none_or(|machine| {
                            machine.parts
                                .binary_search_by_key(&request.output_part, |row| row.id)
                                .is_err()
                        })
            })
            || self.load_materials.par_iter().any(|row| {
                row.force_per_unit == 0
                    || core
                        .physical
                        .goods()
                        .binary_search_by_key(&row.good, |good| good.id)
                        .is_err()
            })
            || self
                .capabilities
                .par_windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self.policies.par_windows(2).any(|rows| {
                (rows[0].experiment.actor, rows[0].id) >= (rows[1].experiment.actor, rows[1].id)
            })
            || self
                .memories
                .par_windows(2)
                .any(|rows| rows[0].person >= rows[1].person)
            || self.materials.par_iter().any(|row| {
                self.world
                    .catalog
                    .components
                    .binary_search_by_key(&row.component, |component| component.id)
                    .is_err()
                    || core
                        .physical
                        .goods()
                        .binary_search_by_key(&row.good, |good| good.id)
                        .is_err()
            })
            || self.capabilities.par_iter().any(|row| {
                row.person == 0
                    || row.max_force == 0
                    || row.max_distance == 0
                    || core
                        .people
                        .binary_search_by_key(&row.person, |person| person.id)
                        .is_err()
            })
            || self.policies.par_iter().any(|policy| {
                let request = policy.experiment;
                policy.id == 0
                    || request.actor == 0
                    || request.input_force == 0
                    || request.input_distance == 0
                    || core
                        .people
                        .binary_search_by_key(&request.actor, |person| person.id)
                        .is_err()
                    || self
                        .world
                        .design_by_id(request.apparatus)
                        .is_none_or(|machine| {
                            machine.parts
                                .binary_search_by_key(&request.output_part, |part| part.id)
                                .is_err()
                        })
            })
            || self.memories.par_iter().any(|memory| {
                memory.person == 0
                    || !(1..=64).contains(&memory.capacity)
                    || memory.inquiry.as_ref().is_some_and(|study| {
                        !study.validate(core.simulated_millis())
                            || study.trial_limit > memory.capacity
                            || !memory.retain
                            || pastimes.and_then(|owner| owner.activity(study.activity)).is_none()
                    })
                    || memory.design.as_ref().is_some_and(|policy| {
                        policy
                            .inputs
                            .windows(2)
                            .any(|pair| pair[0].component >= pair[1].component)
                            || policy.inputs.iter().any(|input| {
                                self.world
                                    .catalog
                                    .components
                                    .binary_search_by_key(&input.component, |row| row.id)
                                    .is_err()
                            })
                    })
                    || memory.observations.len() > memory.capacity
                    || memory.testimony.len() > memory.capacity
                    || memory.witnessed.len() > memory.capacity
                    || memory.communication.is_some_and(|policy| {
                        policy.share_fear_at_least == Some(0)
                            || policy.share_obligation_at_least == Some(0)
                    })
                    || core
                        .people
                        .binary_search_by_key(&memory.person, |person| person.id)
                        .is_err()
                    || memory
                        .observations
                        .iter()
                        .any(|row| row.actor != memory.person || row.tick > core.physical.tick())
                    || memory
                        .observations
                        .windows(2)
                        .any(|rows| rows[0].tick > rows[1].tick)
                    || memory
                        .testimony
                        .windows(2)
                        .any(|rows| rows[0].tick > rows[1].tick)
                    || memory
                        .witnessed
                        .windows(2)
                        .any(|rows| rows[0].tick > rows[1].tick)
                    || memory.witnessed.iter().any(|row| {
                        row.actor == memory.person
                            || row.tick > core.physical.tick()
                            || row.outcome == game_mechanics::Outcome::Contended
                            || core
                                .people
                                .binary_search_by_key(&row.actor, |person| person.id)
                                .is_err()
                            || self
                                .world
                                .design_by_id(row.apparatus)
                                .is_none()
                    })
                    || memory.testimony.iter().any(|report| {
                        report.speaker == memory.person
                            || report.tick > core.physical.tick()
                            || report.apparatus == 0
                            || core
                                .people
                                .binary_search_by_key(&report.speaker, |person| person.id)
                                .is_err()
                    })
            })
            || self.world.apparatus.par_iter().chain(&self.world.retired_apparatus).any(|apparatus| {
                apparatus.parts.iter().any(|part| {
                    self.materials
                        .binary_search_by_key(&part.component, |row| row.component)
                        .is_err()
                })
            })
            || self
                .observations
                .par_windows(2)
                .any(|rows| rows[0].actor >= rows[1].actor)
            || self.observations.par_iter().any(|row| {
                let apparatus = self.world.design_by_id(row.apparatus);
                row.tick > core.physical.tick()
                    || ((row.input_force == 0) != (row.input_distance == 0))
                    || core
                        .people
                        .binary_search_by_key(&row.actor, |person| person.id)
                        .is_err()
                    || apparatus.is_none_or(|machine| {
                        machine
                            .parts
                            .binary_search_by_key(&row.output_part, |part| part.id)
                            .is_err()
                            || row.broken_parts.iter().any(|id| {
                                machine
                                    .parts
                                    .binary_search_by_key(id, |part| part.id)
                                    .ok()
                                    .is_none_or(|index| !machine.parts[index].broken)
                            })
                    })
                    || match row.outcome {
                        game_mechanics::Outcome::Moved => {
                            row.travel == 0
                                || row.delivered_work
                                    > u128::from(row.available_force) * u128::from(row.travel)
                                || (row.input_force != 0
                                    && (row.available_force < row.load_force
                                        || row.delivered_work
                                            != u128::from(row.load_force) * u128::from(row.travel)
                                        || u128::from(row.available_force)
                                            * u128::from(row.travel)
                                            > u128::from(row.input_force)
                                                * u128::from(row.input_distance)))
                        }
                        game_mechanics::Outcome::Stalled | game_mechanics::Outcome::Broken => {
                            row.travel != 0 || row.delivered_work != 0
                        }
                        game_mechanics::Outcome::Contended => {
                            row.travel != 0
                                || row.delivered_work != 0
                                || row.available_force != 0
                                || !row.broken_parts.is_empty()
                        }
                    }
            })
        {
            return Err("invalid physical mechanics state".into());
        }
        let world = game_mechanics::World::compile(self.world)?;
        let preparations = trials::Preparations::compile(
            self.preparations, self.trial_setup_millis, core, &world,
        )?;
        let mut materials_by_good = self.materials.clone();
        materials_by_good.sort_unstable_by_key(|row| (row.good, row.component));
        Ok(Runtime {
            world,
            materials: self.materials,
            trial_setup_millis: self.trial_setup_millis,
            preparations,
            materials_by_good,
            load_materials: self.load_materials,
            processes: self.processes,
            load_policies: self.load_policies,
            watch_policies: self.watch_policies,
            capabilities: self.capabilities,
            policies: self.policies,
            memories: self.memories,
            observations: self.observations,
        })
    }
}

impl Runtime {
    fn trial_holder<'a>(
        &self,
        host: &'a CoreHost,
        actor: u64,
        machine: &game_mechanics::Apparatus,
        now: u64,
    ) -> Option<&'a game_lots::Container> {
        let input = self.world.input_part(machine.id)?;
        let part = indexed(&machine.parts, input, |row| row.id)?;
        let good = part_good(part, &self.materials)?;
        let holder = host.core.physical.custody(host.reachable_part_holder(actor, input)?)?;
        matching_part(holder, input, good, now).then_some(holder)
    }

    fn stage_trials(
        &self,
        host: &CoreHost,
        requests: &[game_mechanics::Experiment],
    ) -> Result<game_mechanics::Draft, String> {
        let tick = host.core.physical.tick();
        let instant = host.core.physical.lot_instant(tick);
        self.world.prepare_with_missing_parts(
            tick, Some(host.core.simulated_millis()), host.core.seed, requests, |request, machine| {
                let Some(holder) = self.trial_holder(host, request.actor, machine, instant) else {
                    return machine.parts.iter().map(|part| part.id).collect();
                };
                present_parts(holder, machine, &self.materials, instant)
                    .filter_map(|(id, present)| (!present).then_some(id)).collect()
            },
        )
    }

    pub(super) fn owns_part(&self, id: u64) -> bool {
        self.world.part_owner(id).is_some()
    }

    pub(super) fn tracks_part(&self, id: u64) -> bool {
        self.world.tracks_part(id)
    }

    fn apparatus_in<'a>(
        &'a self,
        holders: impl Iterator<Item = &'a game_lots::Container>,
    ) -> impl Iterator<Item = &'a game_mechanics::Apparatus> {
        let mut machines: Vec<_> = holders
            .flat_map(|holder| &holder.lots)
            .filter_map(|lot| self.world.part_owner(lot.item?))
            .collect();
        machines.sort_unstable();
        machines.dedup();
        machines
            .into_iter()
            .filter_map(|id| self.world.apparatus_by_id(id))
    }
    pub(super) fn snapshot(&self) -> CoreMechanics {
        CoreMechanics {
            world: self.world.snapshot(),
            materials: self.materials.clone(),
            trial_setup_millis: self.trial_setup_millis,
            preparations: self.preparations.snapshot(),
            load_materials: self.load_materials.clone(),
            processes: self.processes.clone(),
            load_policies: self.load_policies.clone(),
            watch_policies: self.watch_policies.clone(),
            capabilities: self.capabilities.clone(),
            policies: self.policies.clone(),
            memories: self.memories.clone(),
            observations: self.observations.clone(),
        }
    }

    fn eligible(
        &self,
        host: &CoreHost,
        request: &game_mechanics::Experiment,
        occupied: &[u64],
        active: &HashSet<u64>,
    ) -> bool {
        let core = &host.core;
        let actor = indexed(&core.people, request.actor, |person| person.id);
        let capability = indexed(&self.capabilities, request.actor, |row| row.person);
        let apparatus = indexed(self.world.apparatus(), request.apparatus, |row| row.id);
        actor.is_some_and(|person| person.health > 0 && person.region.is_some())
            && occupied.binary_search(&request.actor).is_err()
            && !active.contains(&request.actor)
            && capability.is_some_and(|capability| {
                request.input_force <= capability.max_force
                    && request.input_distance <= capability.max_distance
            })
            && apparatus.is_some_and(|apparatus| {
                let now = core.physical.lot_instant(core.physical.tick());
                self.trial_holder(host, request.actor, apparatus, now).is_some_and(|holder| {
                    indexed(&apparatus.parts, request.output_part, |part| part.id)
                        .and_then(|part| part_good(part, &self.materials))
                        .is_some_and(|good| matching_part(holder, request.output_part, good, now))
                })
            })
    }
}

impl CoreHost {
    pub(super) fn carried_apparatus(&self, person: u64) -> Vec<game_mechanics::Apparatus> {
        let Some(owner) = &self.mechanics else {
            return Vec::new();
        };
        let custody = self.core.physical.custody(game_lots::Place::Person(person));
        let now = self.core.physical.lot_instant(self.core.physical.tick());
        owner
            .apparatus_in(custody.into_iter())
            .filter(|device| owner.trial_holder(self, person, device, now).is_some_and(|holder| {
                holder.place == game_lots::Place::Person(person)
            }))
            .cloned()
            .collect()
    }

    /// Assemble the controlled person's chosen arrangement of reachable parts.
    pub fn assemble_controlled_apparatus(
        &mut self,
        person: u64,
        apparatus: game_mechanics::Apparatus,
    ) -> Result<bool, String> {
        self.controlled_person(person)?;
        let assisting = self.assisting_people();
        let outcomes = self.assemble_mechanical_apparatus(
            &[game_mechanics::Assembly {
                actor: person,
                apparatus,
                replica: None,
            }],
            &assisting,
        )?;
        Ok(outcomes.first().is_some_and(|row| row.accepted))
    }

    /// Apply a controlled person's trial through the ordinary mechanical owner.
    pub fn experiment_controlled_apparatus(
        &mut self,
        request: game_mechanics::Experiment,
    ) -> Result<game_mechanics::Observation, String> {
        self.controlled_person(request.actor)?;
        let assisting = self.assisting_people();
        self.experiment_mechanics(&[request], &assisting)?
            .into_iter()
            .next()
            .ok_or_else(|| "the chosen experiment produced no receipt".to_owned())
    }

    /// A person may consider watching another person even if that person later
    /// chooses not to experiment; no activity is reserved by this preview.
    pub fn preview_mechanical_watching(
        &self,
        occupied: &[u64],
    ) -> Result<Vec<MechanicalWatchPolicy>, String> {
        self.preview_mechanical_watching_for(occupied, None)
    }

    pub(super) fn preview_mechanical_watching_for(
        &self,
        occupied: &[u64],
        actors: Option<&[u64]>,
    ) -> Result<Vec<MechanicalWatchPolicy>, String> {
        let selected = |actor| actors.is_none_or(|ids| ids.binary_search(&actor).is_ok());
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = &self.mechanics else {
            return Ok(Vec::new());
        };
        if owner.watch_policies.is_empty() {
            return Ok(Vec::new());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| {
                row.phase == game_lot_runtime::Phase::Working
                    && selected(row.job.worker)
                    && !self.work_is_voluntarily_paused(row.job.id)
            })
            .map(|row| row.job.worker)
            .collect();
        let locations = game_economy_person::travel::Colocation::new(self.core.travel.as_ref());
        Ok(owner
            .watch_policies
            .par_iter()
            .filter(|policy| {
                if !selected(policy.observer) {
                    return false;
                }
                let observer = indexed(&self.core.people, policy.observer, |row| row.id);
                let actor = indexed(&self.core.people, policy.actor, |row| row.id);
                policy.willing
                    && observer.is_some_and(|person| {
                        !person.controlled && person.health > 0 && person.region.is_some()
                    })
                    && actor.is_some_and(|person| person.health > 0 && person.region.is_some())
                    && occupied.binary_search(&policy.observer).is_err()
                    && !active.contains(&policy.observer)
                    && observer.zip(actor).is_some_and(|(observer, actor)| {
                        locations
                            .region((observer.id, observer.region), (actor.id, actor.region))
                            .is_some()
                            && self.same_local_endpoint(observer.id, actor.id)
                    })
            })
            .copied()
            .collect())
    }

    pub(super) fn mechanical_claim_offers(
        &self,
        meetings: &[game_social::Encounter],
    ) -> Option<
        Vec<(
            Option<game_language::Meaning>,
            Option<game_language::Meaning>,
        )>,
    > {
        let owner = self.mechanics.as_ref()?;
        if meetings.is_empty()
            || !owner.memories.par_iter().any(|memory| {
                memory.communication.is_some_and(|policy| {
                    policy.share
                        || policy.share_fear_at_least.is_some()
                        || policy.share_obligation_at_least.is_some()
                })
            })
        {
            return None;
        }
        let pressured = owner.memories.par_iter().any(|memory| {
            memory.communication.is_some_and(|policy| {
                policy.share_fear_at_least.is_some() || policy.share_obligation_at_least.is_some()
            })
        });
        let feelings = pressured
            .then(|| self.opinions.as_ref().map(game_opinions::Opinions::ordered_index))
            .flatten();
        let offer = |speaker, recipient| {
            let speaker_person = indexed(&self.core.people, speaker, |row| row.id)?;
            let recipient_person = indexed(&self.core.people, recipient, |row| row.id)?;
            if speaker_person.controlled
                || recipient_person.controlled
                || speaker_person.health == 0
                || recipient_person.health == 0
            {
                return None;
            }
            let source = indexed(&owner.memories, speaker, |memory| memory.person)?;
            let policy = source.communication?;
            let (fear, obligation) = feelings
                .as_ref()
                .map_or((0, 0), |index| index.feelings(speaker, recipient));
            if !policy.share
                && !policy
                    .share_fear_at_least
                    .is_some_and(|limit| fear >= limit)
                && !policy
                    .share_obligation_at_least
                    .is_some_and(|limit| obligation >= limit)
            {
                return None;
            }
            let observation = source.observations.last()?;
            let outcome = match policy.misrepresent.unwrap_or(observation.outcome) {
                game_mechanics::Outcome::Moved => 0,
                game_mechanics::Outcome::Stalled => 1,
                game_mechanics::Outcome::Broken => 2,
                game_mechanics::Outcome::Contended => 3,
            };
            Some(game_language::Meaning::MechanicalResult {
                apparatus: observation.apparatus,
                outcome,
            })
        };
        Some(
            meetings
                .par_iter()
                .map(|meeting| (offer(meeting.a, meeting.b), offer(meeting.b, meeting.a)))
                .collect(),
        )
    }

    pub(super) fn stage_mechanical_testimony(
        &self,
        events: &[game_language::Event],
        meetings: &[game_social::Encounter],
        offers: &[(
            Option<game_language::Meaning>,
            Option<game_language::Meaning>,
        )],
        tick: u64,
    ) -> Option<Vec<MechanicalMemory>> {
        let owner = self.mechanics.as_ref()?;
        let mut allowed: Vec<_> = meetings
            .par_iter()
            .zip(offers.par_iter())
            .flat_map_iter(|(meeting, offer)| {
                [
                    (offer.0, meeting.a, meeting.b),
                    (offer.1, meeting.b, meeting.a),
                ]
                .into_iter()
                .filter_map(|(meaning, speaker, listener)| {
                    meaning.map(|meaning| (speaker, listener, meaning))
                })
            })
            .collect();
        allowed.par_sort_unstable();
        let mut reports: Vec<_> = events
            .par_iter()
            .filter_map(|event| {
                if !matches!(
                    event.meaning,
                    game_language::Meaning::MechanicalResult { .. }
                ) || allowed
                    .binary_search(&(event.speaker, event.listener, event.meaning))
                    .is_err()
                {
                    return None;
                }
                let game_language::Meaning::MechanicalResult { apparatus, outcome } =
                    event.interpreted?
                else {
                    return None;
                };
                let claimed_outcome = match outcome {
                    0 => game_mechanics::Outcome::Moved,
                    1 => game_mechanics::Outcome::Stalled,
                    2 => game_mechanics::Outcome::Broken,
                    3 => game_mechanics::Outcome::Contended,
                    _ => return None,
                };
                let destination = indexed(&owner.memories, event.listener, |memory| memory.person)?;
                if !destination
                    .communication
                    .is_some_and(|policy| policy.receive)
                {
                    return None;
                }
                Some((
                    event.listener,
                    MechanicalTestimony {
                        speaker: event.speaker,
                        tick,
                        apparatus,
                        claimed_outcome,
                    },
                ))
            })
            .collect();
        if reports.is_empty() {
            return None;
        }
        reports.par_sort_unstable_by_key(|(recipient, report)| {
            (*recipient, report.speaker, report.apparatus)
        });
        let mut memories: Vec<_> = owner.memories.par_iter().cloned().collect();
        memories.par_iter_mut().for_each(|memory| {
            let begin = reports.partition_point(|row| row.0 < memory.person);
            let end = reports.partition_point(|row| row.0 <= memory.person);
            memory
                .testimony
                .extend(reports[begin..end].iter().map(|row| row.1));
            if memory.testimony.len() > memory.capacity {
                memory
                    .testimony
                    .drain(..memory.testimony.len() - memory.capacity);
            }
        });
        Some(memories)
    }

    /// Topics grounded by both an actor's own retained experiment and another
    /// person's retained observation of that exact result.
    pub(super) fn joint_mechanical_topics(
        &self,
    ) -> Option<Vec<(u64, u64, game_language::Meaning)>> {
        let owner = self.mechanics.as_ref()?;
        if !owner
            .memories
            .par_iter()
            .any(|memory| !memory.witnessed.is_empty())
        {
            return None;
        }
        let mut topics: Vec<_> = owner
            .memories
            .par_iter()
            .flat_map_iter(|memory| {
                memory.witnessed.iter().filter_map(move |witnessed| {
                    let actor = indexed(&owner.memories, witnessed.actor, |row| row.person)?;
                    if !actor.observations.iter().any(|observation| {
                        observation.tick == witnessed.tick
                            && observation.apparatus == witnessed.apparatus
                            && observation.outcome == witnessed.outcome
                    }) {
                        return None;
                    }
                    let outcome = match witnessed.outcome {
                        game_mechanics::Outcome::Moved => 0,
                        game_mechanics::Outcome::Stalled => 1,
                        game_mechanics::Outcome::Broken => 2,
                        game_mechanics::Outcome::Contended => return None,
                    };
                    Some((
                        memory.person.min(witnessed.actor),
                        memory.person.max(witnessed.actor),
                        game_language::Meaning::MechanicalResult {
                            apparatus: witnessed.apparatus,
                            outcome,
                        },
                    ))
                })
            })
            .collect();
        topics.par_sort_unstable();
        topics.dedup();
        Some(topics)
    }

    pub(super) fn publish_mechanical_testimony(&mut self, memories: Vec<MechanicalMemory>) {
        self.mechanics
            .as_mut()
            .expect("testimony requires mechanics")
            .memories = memories;
    }

    /// Propose one simple trial per carried apparatus for opted-in people who
    /// have no authored experiment policy. No component strength is consulted.
    pub fn preview_personal_device_trials(
        &self,
        people: &[u64],
        occupied: &[u64],
    ) -> Result<Vec<MechanicalPolicy>, String> {
        if people.par_windows(2).any(|row| row[0] >= row[1])
            || occupied.par_windows(2).any(|row| row[0] >= row[1])
        {
            return Err("invalid mechanical trial people".into());
        }
        if people.is_empty() {
            return Ok(Vec::new());
        }
        let Some(owner) = &self.mechanics else {
            return Ok(Vec::new());
        };
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| {
                row.phase == game_lot_runtime::Phase::Working
                    && !self.work_is_voluntarily_paused(row.job.id)
            })
            .map(|row| row.job.worker)
            .collect();
        let now = self.core.simulated_millis();
        let lot_instant = self.core.physical.lot_instant(self.core.physical.tick());
        Ok(people
            .par_iter()
            .flat_map_iter(|&actor| {
                (|| -> Option<Vec<MechanicalPolicy>> {
                    let person = indexed(&self.core.people, actor, |row| row.id)?;
                    let index = owner
                        .policies
                        .partition_point(|row| row.experiment.actor < actor);
                    if person.controlled
                        || owner
                            .policies
                            .get(index)
                            .is_some_and(|row| row.experiment.actor == actor)
                    {
                        return None;
                    }
                    let capability = indexed(&owner.capabilities, actor, |row| row.person)?;
                    let container = self
                        .core
                        .physical
                        .custody(game_lots::Place::Person(actor))?;
                    let shared = match self.local_location(actor) {
                        Some(game_economy_local_transport::walking::Location::At {
                            endpoint: game_economy_local_transport::Endpoint::Store { id },
                            ..
                        }) => self.core.physical.custody(game_lots::Place::Inventory(id)),
                        _ => None,
                    };
                    let trials = owner
                        .apparatus_in(std::iter::once(container).chain(shared))
                        .filter_map(|machine| {
                            let holder = owner.trial_holder(self, actor, machine, lot_instant)?;
                            let default = owner.world.terminal_part(machine.id)?;
                            let output_part = std::iter::once(default)
                                .chain(machine.parts.iter().rev().map(|part| part.id))
                                .find(|&id| {
                                    indexed(&machine.parts, id, |part| part.id)
                                        .and_then(|part| part_good(part, &owner.materials))
                                        .is_some_and(|good| matching_part(holder, id, good, lot_instant))
                                })?;
                            let mut experiment = game_mechanics::Experiment {
                                actor,
                                apparatus: machine.id,
                                output_part,
                                input_force: capability.max_force.min(100),
                                input_distance: capability.max_distance.min(100),
                                load_force: 1,
                            };
                            let memory = indexed(&owner.memories, actor, |row| row.person);
                            let previous = memory.and_then(|memory| {
                                memory.observations.iter().rev().find(|row| row.apparatus == machine.id)
                            });
                            let exploration = memory.and_then(|memory| memory.exploration);
                            if let Some((exploration, previous)) = exploration.zip(previous) {
                                let change = match previous.outcome {
                                    game_mechanics::Outcome::Moved => exploration.moved,
                                    game_mechanics::Outcome::Stalled => exploration.stalled,
                                    game_mechanics::Outcome::Broken => exploration.broken,
                                    game_mechanics::Outcome::Contended => exploration.contended,
                                };
                                change.apply(&mut experiment, previous, capability);
                            }
                            let reaction = memory
                                .and_then(|memory| {
                                    let reactions = memory.reactions?;
                                    let outcome = previous.map(|row| row.outcome)
                                        .or_else(|| {
                                            memory
                                                .communication
                                                .filter(|policy| policy.use_testimony)
                                                .and_then(|_| {
                                                    memory
                                                        .testimony
                                                        .iter()
                                                        .rev()
                                                        .find(|row| row.apparatus == machine.id)
                                                        .map(|row| row.claimed_outcome)
                                                })
                                        })?;
                                    Some(match outcome {
                                        game_mechanics::Outcome::Moved => reactions.moved,
                                        game_mechanics::Outcome::Stalled => reactions.stalled,
                                        game_mechanics::Outcome::Broken => reactions.broken,
                                        game_mechanics::Outcome::Contended => reactions.contended,
                                    })
                                })
                                .unwrap_or_default();
                            let value_for = |trial| 1i64.saturating_add(reaction).saturating_add(
                                memory.and_then(|row| row.inquiry.as_ref()).map_or(0, |study| study.appeal(trial)),
                            );
                            let mut value = value_for(&experiment);
                            if let Some((revisit, previous)) = exploration
                                .and_then(|policy| policy.revisit_stall)
                                .zip(previous)
                                .filter(|(policy, previous)| {
                                    previous.outcome == game_mechanics::Outcome::Stalled
                                        && previous.at_millis.and_then(|at| now.checked_sub(at))
                                            .is_some_and(|elapsed| elapsed >= u128::from(policy.after_millis))
                                })
                            {
                                let mut candidate = experiment;
                                revisit.change.apply(&mut candidate, previous, capability);
                                let candidate_value = value_for(&candidate).saturating_add(revisit.value);
                                if candidate != experiment && candidate_value > value {
                                    experiment = candidate;
                                    value = candidate_value;
                                }
                            }
                            owner
                                .eligible(self, &experiment, occupied, &active)
                                .then_some(MechanicalPolicy {
                                    id: machine.id,
                                    experiment,
                                    value,
                                    willing: true,
                                })
                        })
                        .collect();
                    Some(trials)
                })()
                .unwrap_or_default()
            })
            .collect())
    }

    /// Assemble chosen designs from identified parts held together in a person's
    /// cargo or a reachable workshop. Existing custody stays with the holder.
    pub fn assemble_mechanical_apparatus(
        &mut self,
        requests: &[game_mechanics::Assembly],
        occupied: &[u64],
    ) -> Result<Vec<game_mechanics::AssemblyOutcome>, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before assembly".into());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        if requests.par_iter().any(|request| {
            indexed(&self.core.people, request.actor, |row| row.id)
                .is_none_or(|person| person.health == 0 || person.region.is_none())
                || occupied.binary_search(&request.actor).is_ok()
                || active.contains(&request.actor)
                || !parts_present(
                    self.mechanical_holder(request.actor, &request.apparatus)
                        .and_then(|holder| self.core.physical.custody(holder)),
                    &request.apparatus,
                    &owner.materials,
                    self.core.physical.lot_instant(tick),
                )
        }) {
            return Err("assembly requires an available actor and identified parts together within reach".into());
        }
        if requests.par_iter().any(|request| {
            request.replica.as_ref().is_some_and(|replica| {
                !indexed(&owner.memories, request.actor, |row| row.person)
                    .is_some_and(|memory| memory.knows_design(replica.source))
            })
        }) {
            return Err("replication requires a personally experienced design".into());
        }
        let draft = owner
            .world
            .prepare_assemblies_at(tick, self.core.decision_time_key(), self.core.seed, requests)?;
        let now = self.core.simulated_millis();
        let owner = self.mechanics.as_mut().expect("mechanics checked");
        let mut results = owner.world.commit_assemblies(draft)?;
        results.par_iter_mut().for_each(|result| result.at_millis = Some(now));
        Ok(results)
    }

    /// Inspect each person's willing local load policies without reserving stock.
    pub fn preview_mechanical_loads(
        &self,
        occupied: &[u64],
    ) -> Result<Vec<MechanicalLoadPolicy>, String> {
        self.preview_mechanical_loads_for(occupied, None)
    }

    pub(super) fn preview_mechanical_loads_for(
        &self,
        occupied: &[u64],
        actors: Option<&[u64]>,
    ) -> Result<Vec<MechanicalLoadPolicy>, String> {
        let selected = |actor| actors.is_none_or(|ids| ids.binary_search(&actor).is_ok());
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = &self.mechanics else {
            return Ok(Vec::new());
        };
        if owner.load_policies.is_empty() {
            return Ok(Vec::new());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| {
                row.phase == game_lot_runtime::Phase::Working
                    && selected(row.job.worker)
                    && !self.work_is_voluntarily_paused(row.job.id)
            })
            .map(|row| row.job.worker)
            .collect();
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let mut sources: Vec<_> = owner
            .load_policies
            .par_iter()
            .filter(|policy| selected(policy.request.actor) && policy.request.movement.item.is_none())
            .map(|policy| (policy.request.movement.from, policy.request.movement.good))
            .collect();
        sources.par_sort_unstable();
        sources.dedup();
        let unsafe_sources: HashSet<_> = sources
            .into_par_iter()
            .filter(|(place, good)| {
                self.core.physical.custody(*place).is_some_and(|container| {
                    container.lots.par_iter().any(|lot| {
                        lot.good == *good && lot.item.is_some_and(|item| owner.owns_part(item))
                    })
                })
            })
            .collect();
        Ok(owner
            .load_policies
            .par_iter()
            .filter(|policy| {
                let request = policy.request;
                if !selected(request.actor) {
                    return false;
                }
                let Some(person) = indexed(&self.core.people, request.actor, |row| row.id)
                    .filter(|person| !person.controlled)
                else {
                    return false;
                };
                let Some(region) = person.region else {
                    return false;
                };
                let Some(destination) = request.movement.to else {
                    return false;
                };
                let local = |place| match place {
                    game_lots::Place::Person(id) => id == request.actor,
                    game_lots::Place::Stock {
                        region: place_region,
                        ..
                    } => place_region == region && self.regional_stock_reachable(request.actor, region),
                    game_lots::Place::Inventory(id) => self.mechanical_store_reachable(request.actor, id),
                    _ => false,
                };
                let Some(force) = processing::load_force(
                    &request,
                    &owner.load_materials,
                    &owner.processes,
                ) else {
                    return false;
                };
                let experiment = game_mechanics::Experiment {
                    actor: request.actor,
                    apparatus: request.apparatus,
                    output_part: request.output_part,
                    input_force: request.input_force,
                    input_distance: request.input_distance,
                    load_force: force,
                };
                policy.willing
                    && local(request.movement.from)
                    && local(destination)
                    && request
                        .movement
                        .item
                        .is_none_or(|item| !owner.owns_part(item))
                    && !(request.movement.item.is_none()
                        && unsafe_sources.contains(&(request.movement.from, request.movement.good)))
                    && (!matches!(request.movement.from, game_lots::Place::Stock { .. })
                        || claims.as_ref().is_none_or(|index| {
                            index.allows(request.actor, region, request.movement.good)
                        }))
                    && owner.eligible(self, &experiment, occupied, &active)
                    && (request.process.is_none() || processing::available(self, request.movement))
            })
            .copied()
            .collect())
    }

    pub fn controlled_mechanical_operations(
        &self,
        person: u64,
    ) -> Result<&[MechanicalLoadPolicy], String> {
        self.controlled_person(person)?;
        let Some(owner) = &self.mechanics else {
            return Ok(&[]);
        };
        let first = owner.load_policies.partition_point(|row| row.request.actor < person);
        let last = owner.load_policies.partition_point(|row| row.request.actor <= person);
        Ok(&owner.load_policies[first..last])
    }

    pub fn operate_controlled_mechanics(
        &mut self,
        person: u64,
        operation: u64,
    ) -> Result<MechanicalLoadResult, String> {
        let policies = self.controlled_mechanical_operations(person)?;
        let index = policies.binary_search_by_key(&operation, |row| row.id)
            .map_err(|_| "unknown personal mechanical operation")?;
        let request = policies[index].request;
        let occupied = self.choice_busy(&self.assisting_people());
        let mut results = self.move_mechanical_loads(&[request], &occupied)?;
        Ok(results.remove(0))
    }

    /// Inspect personally willing experiment opportunities without executing them.
    pub fn preview_mechanical_experiments(
        &self,
        occupied: &[u64],
    ) -> Result<Vec<MechanicalPolicy>, String> {
        self.preview_mechanical_experiments_for(occupied, None)
    }

    pub(super) fn preview_mechanical_experiments_for(
        &self,
        occupied: &[u64],
        actors: Option<&[u64]>,
    ) -> Result<Vec<MechanicalPolicy>, String> {
        let selected = |actor| actors.is_none_or(|ids| ids.binary_search(&actor).is_ok());
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = &self.mechanics else {
            return Ok(Vec::new());
        };
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|work| {
                work.phase == game_lot_runtime::Phase::Working
                    && selected(work.job.worker)
                    && !self.work_is_voluntarily_paused(work.job.id)
            })
            .map(|work| work.job.worker)
            .collect();
        Ok(owner
            .policies
            .par_iter()
            .filter(|policy| {
                selected(policy.experiment.actor)
                    && policy.willing
                    && indexed(&self.core.people, policy.experiment.actor, |person| {
                        person.id
                    })
                    .is_some_and(|person| !person.controlled)
                    && owner.eligible(self, &policy.experiment, occupied, &active)
            })
            .map(|policy| {
                let mut policy = *policy;
                if let Some(study) = indexed(&owner.memories, policy.experiment.actor, |row| row.person)
                    .and_then(|row| row.inquiry.as_ref())
                {
                    policy.value = policy.value.saturating_add(study.appeal(&policy.experiment));
                }
                policy
            })
            .collect())
    }

    /// Install the owner at a clean decision boundary; this does not grant
    /// anyone possessions, access, or an intention to experiment.
    pub fn enable_mechanics(&mut self, owner: CoreMechanics) -> Result<(), String> {
        if self
            .schedule
            .as_ref()
            .is_some_and(|schedule| !matches!(schedule.phase, DecisionPhase::Meals))
        {
            return Err("finish the pending decision before changing mechanics".into());
        }
        self.mechanics = Some(owner.compile(&self.core, self.pastimes.as_ref())?);
        Ok(())
    }

    /// Execute selected experiments at the physical input. Disconnected branches
    /// cannot transmit force. Callers own the decision to try.
    pub fn experiment_mechanics(
        &mut self,
        requests: &[game_mechanics::Experiment],
        occupied: &[u64],
    ) -> Result<Vec<game_mechanics::Observation>, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before experiments".into());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|work| work.phase == game_lot_runtime::Phase::Working)
            .map(|work| work.job.worker)
            .collect();
        if requests
            .par_iter()
            .any(|request| !owner.eligible(self, request, occupied, &active))
        {
            return Err("experiment requires an available person with capable effort and reachable matching parts".into());
        }
        self.commit_chosen_mechanics(requests)
    }

    /// Execute chosen experiments while explicitly chosen observers watch.
    /// A watcher must be available and at the actor's local endpoint; watching does not
    /// require the actor's consent. Only real, uncontended outcomes can be kept.
    pub fn experiment_mechanics_witnessed(
        &mut self,
        requests: &[game_mechanics::Experiment],
        witnesses: &[MechanicalWitnessRequest],
        occupied: &[u64],
    ) -> Result<Vec<game_mechanics::Observation>, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let mut actors: Vec<_> = requests.par_iter().map(|row| row.actor).collect();
        actors.par_sort_unstable();
        let mut watchers: Vec<_> = witnesses.par_iter().map(|row| row.observer).collect();
        watchers.par_sort_unstable();
        if watchers.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("overlapping mechanical witnesses".into());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        let locations = game_economy_person::travel::Colocation::new(self.core.travel.as_ref());
        if witnesses.par_iter().any(|witness| {
            let observer = indexed(&self.core.people, witness.observer, |row| row.id);
            let actor = indexed(&self.core.people, witness.actor, |row| row.id);
            witness.observer == witness.actor
                || actors.binary_search(&witness.actor).is_err()
                || actors.binary_search(&witness.observer).is_ok()
                || occupied.binary_search(&witness.observer).is_ok()
                || active.contains(&witness.observer)
                || observer.is_none_or(|person| person.health == 0 || person.region.is_none())
                || actor.is_none_or(|person| person.region.is_none())
                || observer.zip(actor).is_none_or(|(observer, actor)| {
                    locations
                        .region((observer.id, observer.region), (actor.id, actor.region))
                        .is_none()
                        || !self.same_local_endpoint(observer.id, actor.id)
                })
        }) {
            return Err(
                "mechanical witnessing requires an available local observer and chosen actor"
                    .into(),
            );
        }
        let outcomes = self.experiment_mechanics(requests, occupied)?;
        self.remember_mechanical_witnesses(witnesses, &outcomes);
        Ok(outcomes)
    }

    fn remember_mechanical_witnesses(
        &mut self,
        witnesses: &[MechanicalWitnessRequest],
        outcomes: &[game_mechanics::Observation],
    ) {
        if witnesses.is_empty() || outcomes.is_empty() {
            return;
        }
        let mut witnessed: Vec<_> = witnesses
            .par_iter()
            .filter_map(|witness| {
                let result = indexed(outcomes, witness.actor, |row| row.actor)?;
                (result.outcome != game_mechanics::Outcome::Contended).then_some((
                    witness.observer,
                    WitnessedMechanicalResult {
                        actor: witness.actor,
                        tick: result.tick,
                        apparatus: result.apparatus,
                        outcome: result.outcome,
                    },
                ))
            })
            .collect();
        witnessed.par_sort_unstable_by_key(|row| row.0);
        if let Some(owner) = self.mechanics.as_mut() {
            owner.memories.par_iter_mut().for_each(|memory| {
                if memory.retain
                    && let Some((_, result)) = indexed(&witnessed, memory.person, |row| row.0)
                {
                    if memory.witnessed.len() == memory.capacity {
                        memory.witnessed.remove(0);
                    }
                    memory.witnessed.push(*result);
                }
            });
        }
    }

    /// Execute personally chosen apparatus attempts against real local loads.
    /// Physical access is staged first; unavailable loads never create a
    /// mechanical observation. Successful travel transfers the exact lot.
    pub fn move_mechanical_loads(
        &mut self,
        requests: &[MechanicalLoadRequest],
        occupied: &[u64],
    ) -> Result<Vec<MechanicalLoadResult>, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let processing = requests.par_iter().any(|request| request.process.is_some());
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before mechanical loads".into());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        let mut actors: Vec<_> = requests.par_iter().map(|row| row.actor).collect();
        actors.par_sort_unstable();
        if actors.par_windows(2).any(|rows| rows[0] == rows[1]) {
            return Err("overlapping mechanical load actors".into());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let active: HashSet<_> = self
            .core
            .physical
            .work()
            .par_iter()
            .filter(|row| row.phase == game_lot_runtime::Phase::Working)
            .map(|row| row.job.worker)
            .collect();
        let claims = self.claims.as_ref().map(game_economy_claims::Claims::index);
        let local = |place: game_lots::Place, actor: u64, region: u64| match place {
            game_lots::Place::Person(id) => id == actor,
            game_lots::Place::Stock {
                region: place_region,
                ..
            } => place_region == region && self.regional_stock_reachable(actor, region),
            game_lots::Place::Inventory(id) => self.mechanical_store_reachable(actor, id),
            _ => false,
        };
        let prepared: Vec<_> = requests
            .par_iter()
            .enumerate()
            .map(|(index, request)| -> Result<_, String> {
                let person = indexed(&self.core.people, request.actor, |row| row.id)
                    .ok_or("unknown mechanical load actor")?;
                let region = person
                    .region
                    .ok_or("mechanical load requires a local actor")?;
                let movement = request.movement;
                let destination = movement
                    .to
                    .ok_or("mechanical load requires a destination")?;
                let force = processing::load_force(request, &owner.load_materials, &owner.processes)
                    .ok_or("invalid mechanical load or processing operation")?;
                if movement.id != 0
                    || movement.quantity == 0
                    || request.required_travel == 0
                    || (request.process.is_none() && movement.from == destination)
                    || !local(movement.from, request.actor, region)
                    || !local(destination, request.actor, region)
                    || (matches!(movement.from, game_lots::Place::Stock { .. })
                        && claims.as_ref().is_some_and(|claims| {
                            !claims.allows(request.actor, region, movement.good)
                        }))
                {
                    return Err("invalid or inaccessible mechanical load".into());
                }
                let experiment = game_mechanics::Experiment {
                    actor: request.actor,
                    apparatus: request.apparatus,
                    output_part: request.output_part,
                    input_force: request.input_force,
                    input_distance: request.input_distance,
                    load_force: force,
                };
                if !owner.eligible(self, &experiment, occupied, &active) {
                    return Err(
                        "mechanical load requires an available capable actor and carried parts"
                            .into(),
                    );
                }
                let action = u64::try_from(index)
                    .map_err(|_| "too many mechanical loads")?
                    .checked_add(1)
                    .ok_or("mechanical load action overflow")?;
                let mut movement = movement;
                movement.id = if processing {
                    action.checked_mul(2).and_then(|id| id.checked_sub(1))
                        .ok_or("mechanical operation leg overflow")?
                } else {
                    action
                };
                let creations = request.process
                    .and_then(|id| processing::find(&owner.processes, id))
                    .map(|operation| processing::stage(self, operation, &mut movement))
                    .transpose()?
                    .into_iter().collect();
                Ok((
                    experiment,
                    game_lots::Transaction {
                        id: action,
                        movements: vec![movement],
                        creations,
                    },
                    region,
                    request.required_travel,
                ))
            })
            .collect::<Result<_, String>>()?;
        let actions: Vec<_> = prepared.par_iter().map(|row| row.1.clone()).collect();
        let stage = |actions: &[game_lots::Transaction]| {
            if processing {
                self.core.physical.prepare_interval_transformations(actions, self.core.seed)
            } else {
                self.core.physical.prepare_interval_transfer(actions, self.core.seed)
            }
        };
        let access = stage(&actions)?;
        if access
            .item_updates()
            .par_iter()
            .any(|(item, _)| owner.owns_part(*item))
        {
            return Err("mechanical loads cannot move attached apparatus parts".into());
        }
        let admitted: Vec<_> = prepared
            .par_iter()
            .filter(|row| {
                access
                    .transactions()
                    .binary_search_by_key(&row.1.id, |outcome| outcome.id)
                    .ok()
                    .is_some_and(|index| access.transactions()[index].accepted)
            })
            .map(|row| row.0)
            .collect();
        if admitted.is_empty() {
            return Ok(requests
                .par_iter()
                .map(|request| MechanicalLoadResult {
                    actor: request.actor,
                    outcome: MechanicalLoadOutcome::Unavailable,
                    observation: None,
                    process: request.process,
                })
                .collect());
        }
        let mechanical = owner.stage_trials(self, &admitted)?;
        let mut by_actor: Vec<_> = prepared.par_iter().map(|row| (row.0.actor, row)).collect();
        by_actor.par_sort_unstable_by_key(|row| row.0);
        let moved: Vec<_> = mechanical
            .observations()
            .par_iter()
            .filter_map(|observation| {
                let index = by_actor
                    .binary_search_by_key(&observation.actor, |row| row.0)
                    .ok()?;
                let row = by_actor[index].1;
                (observation.outcome == game_mechanics::Outcome::Moved
                    && observation.travel >= row.3)
                    .then(|| row.1.clone())
            })
            .collect();
        let physical = if moved.is_empty() {
            None
        } else {
            let draft = stage(&moved)?;
            if draft
                .item_updates()
                .par_iter()
                .any(|(item, _)| owner.owns_part(*item))
            {
                return Err("mechanical loads cannot move attached apparatus parts".into());
            }
            if draft.transactions().par_iter().any(|row| !row.accepted) {
                return Err("mechanical load reservation changed during staging".into());
            }
            Some(draft)
        };
        let uses: Vec<_> = moved
            .par_iter()
            .filter_map(|action| {
                let index = usize::try_from(action.id.checked_sub(1)?).ok()?;
                let (experiment, _, region, _) = &prepared[index];
                let movement = action.movements.first()?;
                matches!(movement.from, game_lots::Place::Stock { .. }).then_some(
                    game_economy_claims::Use {
                        action: action.id,
                        person: experiment.actor,
                        region: *region,
                        good: movement.good,
                        quantity: movement.quantity,
                        job: false,
                    },
                )
            })
            .collect();
        let mut claims_state = self.claims.clone().filter(|_| !uses.is_empty());
        let mut opinions = claims_state.as_ref().map(|_| self.opinions.clone());
        if let (Some(claims), Some(physical)) = (&mut claims_state, &physical) {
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
            let prior: Vec<_> = std::mem::take(&mut claims.events)
                .into_par_iter()
                .filter(|event| event.tick == tick)
                .collect();
            game_economy_claims::publish(
                claims,
                &uses,
                &events,
                &self.core.people,
                opinions.as_mut().expect("claims stage opinions"),
                None,
            );
            claims.events.par_extend(prior);
            claims.events.par_sort_unstable_by_key(|event| {
                (
                    event.tick,
                    event.claimant,
                    event.person,
                    event.region,
                    event.good,
                )
            });
        }
        let results: Vec<_> = requests
            .par_iter()
            .map(|request| {
                let observation =
                    indexed(mechanical.observations(), request.actor, |row| row.actor).cloned();
                let outcome = match observation.as_ref() {
                    None => MechanicalLoadOutcome::Unavailable,
                    Some(row) => match row.outcome {
                        game_mechanics::Outcome::Contended => MechanicalLoadOutcome::Contended,
                        game_mechanics::Outcome::Stalled => MechanicalLoadOutcome::Stalled,
                        game_mechanics::Outcome::Broken => MechanicalLoadOutcome::Broken,
                        game_mechanics::Outcome::Moved if row.travel < request.required_travel => {
                            MechanicalLoadOutcome::InsufficientTravel
                        }
                        game_mechanics::Outcome::Moved if request.process.is_some() => {
                            MechanicalLoadOutcome::Processed
                        }
                        game_mechanics::Outcome::Moved => MechanicalLoadOutcome::Moved,
                    },
                };
                MechanicalLoadResult {
                    actor: request.actor,
                    outcome,
                    observation,
                    process: request.process,
                }
            })
            .collect();
        let memories = (!owner.memories.is_empty()).then(|| {
            owner
                .memories
                .par_iter()
                .cloned()
                .map(|mut memory| {
                    if memory.retain
                        && let Some(observation) =
                            indexed(mechanical.observations(), memory.person, |row| row.actor)
                    {
                        if memory.observations.len() == memory.capacity {
                            memory.observations.remove(0);
                        }
                        memory.observations.push(observation.clone());
                    }
                    memory
                })
                .collect::<Vec<_>>()
        });
        let tools = physical
            .as_ref()
            .map(|draft| self.stage_tools(&[], None, draft.item_updates()))
            .transpose()?
            .flatten();
        owner.world.validate_draft(&mechanical)?;
        if let Some(draft) = &physical {
            self.core.physical.validate_interval_consumption(draft)?;
        }
        if let Some(draft) = physical {
            self.core.physical.commit_interval_consumption(draft)?;
        }
        let owner = self.mechanics.as_mut().expect("owner checked");
        let observations = owner.world.commit(mechanical)?;
        if let Some(memories) = memories {
            owner.memories = memories;
        }
        owner.observations = observations;
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        if let Some(claims) = claims_state {
            self.claims = Some(claims);
        }
        if let Some(opinions) = opinions {
            self.opinions = opinions;
        }
        self.work_checked_revision = None;
        Ok(results)
    }

    /// The scheduler calls this immediately after exact-intent and physical
    /// access revalidation, without an intervening mutation.
    pub(super) fn commit_chosen_mechanics(
        &mut self,
        requests: &[game_mechanics::Experiment],
    ) -> Result<Vec<game_mechanics::Observation>, String> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let owner = self.mechanics.as_ref().ok_or("mechanics is not enabled")?;
        let draft = owner.stage_trials(self, requests)?;
        let owner = self.mechanics.as_mut().expect("owner checked");
        let observations = owner.world.commit(draft)?;
        let remember = |memory: &mut MechanicalMemory, observation: &game_mechanics::Observation| {
            if memory.retain {
                if memory.observations.len() == memory.capacity {
                    memory.observations.remove(0);
                }
                memory.observations.push(observation.clone());
            }
        };
        if observations.len() < owner.memories.len() / 4 {
            for observation in &observations {
                if let Ok(slot) = owner.memories.binary_search_by_key(&observation.actor, |row| row.person) {
                    remember(&mut owner.memories[slot], observation);
                }
            }
        } else {
            owner.memories.par_iter_mut().for_each(|memory| {
                if let Some(observation) = indexed(&observations, memory.person, |row| row.actor) {
                    remember(memory, observation);
                }
            });
        }
        owner.observations = observations.par_iter().cloned().collect();
        Ok(observations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_carried_assemblies_require_every_matching_item() {
        let apparatus = game_mechanics::Apparatus {
            id: 1,
            parts: std::sync::Arc::new(
                (1..=40)
                    .map(|id| game_mechanics::Part {
                        id,
                        component: 1,
                        parent: None,
                        share_per_mille: 1000,
                        adjustment: None,
                        broken: false,
                    })
                    .collect(),
            ),
        };
        let lot = |id| game_lots::Lot {
            batch: None,
            item: Some(id),
            good: 1,
            quantity: 1,
            freshness: Default::default(),
            expires_at: None,
        };
        let bag = game_lots::Container::new(
            game_lots::Place::Person(1),
            100,
            (1..=40).map(lot).collect(),
        )
        .unwrap();
        let missing =
            game_lots::Container::new(game_lots::Place::Person(1), 100, (1..40).map(lot).collect())
                .unwrap();
        assert!(parts_present(
            Some(&bag),
            &apparatus,
            &[MechanicalMaterial {
                component: 1,
                good: 1
            }],
            0
        ));
        assert!(!parts_present(
            Some(&missing),
            &apparatus,
            &[MechanicalMaterial {
                component: 1,
                good: 1
            }],
            0
        ));
        assert!(!parts_present(
            Some(&bag),
            &apparatus,
            &[MechanicalMaterial {
                component: 1,
                good: 2
            }],
            0
        ));
        assert!(!parts_present(Some(&bag), &apparatus, &[], 0));
    }
}
