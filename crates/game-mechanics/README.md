# Mechanics

This owner stages explicit experiments on independent apparatus in parallel.
Each apparatus is an acyclic graph of distinct parts, with data-defined force
ratios, efficiency and strength. Branches divide the available input force;
integer rounding and losses never create work. An overloaded part breaks and
remains broken. Competing experiments on one apparatus have a deterministic
winner; the rest receive contention outcomes. Preparing a batch does not mutate
state, and a stale draft cannot be published.

A source component with `load_feedback = true` adjusts applied effort to the
selected outlet's load, up to the operator's chosen limit. The owner calculates
that effort by following the outlet path in reverse, preserving the same force
sharing, efficiency, and integer rounding used in the forward calculation.
Observations keep both the supplied limit and the applied force. A component
can also specify `max_output_force` in addition to its input strength. An
overloaded branch breaks at the physical part that exceeded its limit.

The owner can also stage explicit assembly proposals, validating each proposed
graph and arbitrating competing apparatus identifiers and parts in parallel.
A proposal succeeds only if it wins every resource; it may lose resources to a
proposal that itself loses another resource. The interval host verifies that an
available actor can reach each correctly typed identified part in the same
container before it commits. Parts can stay in a workshop throughout assembly.
An opted-in person at the workshop can compare generated designs with other
activities and idleness. The host retains the exact selected parts and
revalidates before assembly. Assembly itself is instantaneous.

People can choose to disassemble a reachable machine. The parts remain where
they are. Sound parts can be used in a different machine, and broken parts
remain physical material. Old trial results and design copies can refer to the
archived machine while its old assembly is unavailable for new trials.

When an attached item leaves the container holding the input, force stops at
that missing link. Other branches can still transmit force to their available
outputs. Returning the same identified part restores the connection. Existing
overload damage persists.

The ignored `assembly_scaling` benchmark stages and commits 100,000 proposals.
Median times at one, two, four and six workers were 86.1, 59.3, 44.9 and
40.3 ms for independent parts, and 57.4, 31.9, 20.7 and 17.3 ms when all
proposals competed for the same parts. Results matched across worker counts;
these timings exclude physical-custody and personal-choice processing.
Set `LEGACY_ASSEMBLY_EXISTING` to include an established apparatus population
and `LEGACY_ASSEMBLIES` to specify the number of new proposals. Part ownership
is indexed at runtime and each draft stages only its accepted additions.

The caller supplies actual chosen experiments and is responsible for verifying
people's locations, effort, part custody and access. The interval host offers an
explicit experiment API that checks reachable identified items and effort
limits. A person without authored trial policies can consider one generated
trial for each carried or workshop apparatus. Their remembered outcomes can influence
the value of each candidate. Optional `exploration` on a person's mechanical
memory adjusts the next trial's force, distance, and load from their latest
personally observed trial of that apparatus. Adjustments are signed and chosen
per outcome, with effort limited by the person's physical capability. They do
not guarantee improvement or cause the person to experiment. For example:

```toml
[[mechanics.memories]]
person = 1
capacity = 4
retain = true
exploration = { stalled = { force = 10, load = -1 }, moved = { load = 2 } }
```

The interval host can offer personally willing experiment policies in
its opt-in choice round. The interval host also offers an explicit chosen-load
action using data-defined force per unit of a real good. It stages physical
access, evaluates the apparatus, and transfers the actual lot only when the
calculated travel is sufficient. Short travel, stalled or broken apparatus,
and unavailable stock do not transfer the whole load. Resistance and required
travel are still scalar inputs; partial positions, fatigue, invention and
scientific discovery are not yet modelled by this action. Optional personal
load policies participate in the interval host's shared choice round; a person
can prefer another activity or idleness, and an unavailable load can fail.

The ignored benchmarks compare complete state and observations across worker
counts. On one development machine, 50,000 independent apparatus took 14.4,
8.40, 6.15 and 5.18 ms with one, two, four and six workers. With 50,000
experiments competing for one apparatus, the corresponding times were 2.12,
1.21, 0.78 and 0.84 ms. These measurements cover this owner alone, not item
custody or the full simulation.

Apparatus use stable physical part IDs. The mechanical owner compiles a
parent-before-child solve order from actual connections. Separately assembled
apparatus can be evaluated concurrently, and overloads affect the identified
physical parts that received the load.

A component with `adjustment_span` accepts separate positive drive and driven
settings up to that span. The chosen setting changes both force and travel.
Settings belong to the identified part in an assembly and can be copied with a
personally known design. The player can add `DRIVE:DRIVEN` to a part's assembly
specification. Optional `force_geometry_value` and `travel_geometry_value`
let people weigh a bounded set of alternate settings in their own design
choices.

Components can describe their input and output motion as `linear` or `rotary`.
Design previews and the assembly owner require compatible connections. A
conversion component, such as a crank or winding drum, can connect the two
kinds of movement. A catalog or save can omit either motion field to use an
unspecified connection there. See [the ported catalog](../../content/mechanics/ported.toml).

In scenarios, a person's optional `mechanics.memories.design` preferences let
them rank recognizable input components with `inputs = [{ component = 1,
value = 5 }]` and value larger visible assemblies with `extra_part_value`.
They can compare those alternatives with other local choices. Trials reveal
the actual force, travel, and breakage.
