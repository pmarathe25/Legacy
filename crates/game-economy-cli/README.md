# Legacy command line

Run Cargo commands from the repository root.

## Play

```text
cargo run -p game-economy-cli -- --player
cargo run -p game-economy-cli -- --person 1 content/scenarios/economy-core-player.toml
```

`--player` starts the campaign. `--person ID` starts from the perspective
of a controlled character in an authored scenario. Pass a scenario path to
choose a different world and provide `--seed N` or
`--population PATH` to apply either override at creation.

`stores` lists nearby store identities. After reaching one, use
`deposit STORE GOOD QUANTITY` or `take-from-store STORE GOOD QUANTITY`
to move goods by their catalog IDs. At a cold hearth, `fuel-hearth STORE`
spends carried fuel to heat its room. Use `wear GOOD` to choose a carried
garment, `unwear` to take it off, and `repair ITEM` to mend a worn garment
or tool with the material its condition rule requires.

`operations` lists a character's authored mechanical operations. Use
`operate OPERATION` to attempt one with the specified apparatus. An authored
material operation consumes the carried input and produces the intended
ingredient when the apparatus delivers enough force and travel.

Use `help` for available actions and `look` for the character's view.
`wait MILLISECONDS` advances time. `work`, `eat`, `rest`, `walk`,
and `move` are choices checked against actual supplies and reach. A traveler
can review or abandon their own `trip`. Invited travelers make separate
choices about whether to join and whether to return.

Through `word` and `form`, a character can choose personal spoken sounds
and written marks. `inscribe`, `read`, and `recall` work with real held
pages. Other people have their own vocabulary, interpretations, and
willingness to learn.

`campaign` shows the current incarnation and elapsed invocation state.
`invoke` and `recall-life` make selected past-life memories available.
`dismiss` ends the invocation. If a cost requires a choice, time stops at
its deadline until the player accepts or dismisses it.

## Observe

```text
cargo run -p game-economy-cli
```

Without a player option, the characters make their own choices while you
observe their world. `step` requests one simulated minute. Give `step` a
duration in milliseconds to request a different elapsed step. Use
`status`, `people`, `catalog`, `stock REGION`, and `goods PERSON` to
inspect the world. `help` lists the other available observations. Both
modes use the same elapsed checkpoints for `save PATH` and `load PATH`.

Use `catalog-additions CONTENT_ROOT` after loading a checkpoint to import
additional object and workshop packs from that root. The root must also
contain the original packs with unchanged definitions. Existing jobs,
knowledge, custody, and personal choices survive the update. Added goods
require actual storage or carriers before anyone can hold them. Saves made
before catalog manifests were introduced can still be loaded.

### Choosing to read

A personal choice profile can declare domain 25 to compare reading with
other available activities. The item ID is the action key for an individual
page. A person can read a text they actually hold and understand. An
`auto_read` literacy setting provides a standing inclination for people
without that personal choice domain.

### Choosing where to look for food

`[[food_search.travel_choices]]` lets each listed person weigh remembered
food, expected travel time, the age and source of the report, and their own
preference for a destination. `time_unit_millis` sets the unit for the
duration and age weights. A journey must score above `stay_value` and any
local evidence the traveler remembers. At a waypoint they can continue,
redirect, or stay, with `continuation_value` expressing their attachment to
the existing plan. See `economy-personal-food-travel.toml`.

## Record a history

Histories record authored aid and work proposals, individual responses, and
personally received claims of readiness when these practices are enabled.
The archive distinguishes outward adoption from private approval. A readiness
statement remains an attributed claim. The statements and responses can be
read alongside actual work and physical deliveries.


```text
cargo run -p game-economy-cli --profile simulation --example history -- content/scenarios/economy-history-integrated-minute.toml runs/history/world.ndjson 300 4 60000
cargo run -p game-economy-cli --example inspect_history -- summary runs/history/world.ndjson --narrative
cargo run -p game-economy-cli --example inspect_history -- person runs/history/world.ndjson 61 --narrative
```

The final history arguments are simulated years, workers, and milliseconds
per advance. The example writes a fresh archive, selected observations, and
annual checkpoints. Use a `.ndjson.gz` output path to compress the archive
while retaining readable completed years and ordinary JSON checkpoints.
The integrated scenario settles physical state each
minute and gives decision and social reviews their own hourly cadence.
Independent deadlines and rates retain elapsed precision within a minute.
Use `history --resume CHECKPOINT OUTPUT`
with additional years and worker arguments to continue into a fresh file.

Use `history_probe SOURCE OUTPUT STEPS INTERVAL WORKERS STEP_MILLIS` for
shorter runs and more frequent checkpoints. The inspector accepts
`summary`, `person FILE ID`, and `animal FILE ID`. Without
`--narrative`, it returns structured JSON. Pass `--through-year YEAR` to
report through a complete annual snapshot while the archive is still growing.

The summary reports groups linked by recurring crew work, deliveries, gifts,
construction contributions, or journeys taken after an invitation. A link
must recur in consecutive complete years. It gives each observed membership
its first and last years and reports whether that group still appears in the
latest complete year.

## Trade units

In `[market]`, `unit_preferences` can give a character an `adopt_after`
threshold for repeated quantities from completed trades. Characters can choose
whether to share a unit, listen to a speaker they trust, or adapt the quantity
they hear. The player can inspect these memories with `units`, choose a quantity
with `unit GOOD QUANTITY`, and offer an explanation with `teach-unit PERSON GOOD`.

## Personal loans

Elapsed scenarios can add `[agreements.lending]` and individual
`[[loan_offering]]` entries. Authors name the principal and repayment goods
and specify elapsed offer and repayment durations. Each borrower may consider
an offer based on hunger, trust, fear, felt obligation, and repayment size.

The interval player's `loan` command lists offers that the player made or
received. Use `loan offer` to propose terms and `loan reply` to accept, decline,
or withdraw. An accepted transfer reports the promise ID for the existing
`deliver` command. The borrower chooses whether to deliver the repayment.

A holder can offer an outstanding claim with `loan endorse`. The purchaser
pays with carried goods and takes the risk that the borrower may refuse.
The borrower can acknowledge the new recipient after hearing about the sale.
Use `loan endorsements` to see offers, their promised repayment, and their
stated purchase price. Scenarios can give sellers, purchasers, and borrowers
separate preferences for these choices.

## Looking for food

A `frontier` preference in `[[food_search.travel_choices]]` lets a person
consider scouting when their current food prospects are poor. They compare
an accessible road, their hunger, and their own willingness to explore.
The trip has its own history receipt and can include a walk from a store
back to the regional stock before departure. In `[local_transport]`,
`store_meals` lets each person choose whether to eat from a named reachable
store. A meal consumes one physical portion from that store. The interval
player can use `eat-at STORE GOOD`.

## Ground caches

Each `[[local_transport.cache_preferences]]` entry gives a person a target
for free carrying space, a cache capacity, and a number of food portions to
keep. A person can leave surplus alongside the regional stock and use the
same cache on a later visit. Each cache has finite capacity.

The interval player can use `cache DESIRED_FREE_SPACE CAPACITY` to leave
surplus. `stores` shows the resulting cache ID and its current reachability.
`take-from-store` retrieves goods that are still present and fit in the pack.

## Content and implementation

Scenario TOML files live in `content/scenarios`. Object and recipe content
can use namespaced packs with stable identifiers. The normal CLI and history
examples compile authored data directly into the elapsed host. Game state
and validation live with the feature owners.

A scenario can assign capacity units per good with
`good_footprints = { timber = 3, tool = 2 }`. Unlisted goods occupy one unit
each. Storage and carrying capacities use these units. Recipes and commands
such as `deposit` count goods. Footprints are saved with the world, and initial
stock and holdings must fit their authored capacities.

See the [feature restoration audit](../../plans/unimplemented/consolidated-simulation-audit.md)
for current coverage and the [elapsed-time notes](../../docs/research/elapsed-time-migration.md)
for owner clocks.

A person can coin a name for someone they remember meeting. A spoken name can
be interpreted using the listener's existing vocabulary. To learn a new
mapping for someone outside the encounter, the listener needs their own
remembered contact with that person and must choose to adopt the form.

With elapsed gathering enabled, `look` lists reachable resource nodes.
`cultivate FIELD` plants from accessible regional stock or harvests a ripe
field. To plant from an identified seed batch in the character's own cargo,
use `cultivate FIELD CARRIED_SEED_BATCH`. `look` shows accessible fields, their
known fertility and moisture, and the batch identities of carried seed. With elapsed soil
amendments enabled, `amend FIELD` applies the configured material from
reachable stock.
With elapsed irrigation enabled, `water FIELD QUANTITY` draws water
from reachable regional stock.

In a scenario with a pastime catalog, `look` lists activities the character
has the materials and instruments to do. Use `pastime ACTIVITY` to start
and `pastime stop` to stop. The activity takes its authored elapsed duration,
uses the carried materials when it starts, and leaves reusable instruments in
custody. The [pastime scenario](../../content/scenarios/economy-pastimes.toml)
includes song composition, instrument practice, and painting.

Use `present ACTIVITY on|off` to share or withdraw a performance.
`performances` lists audible sessions and the person's memories.
`attend PERFORMER MINIMUM_MILLISECONDS` starts listening, and `attend leave`
ends their attention. Crossing to another endpoint breaks continuous
attendance, even if the person returns before the performance ends.
Optional personal music profiles add playable notes and separate preferences for
composing, replaying, adopting, and varying a phrase. Characters who meet their
own listening threshold can choose how to remember the phrase. `repertoire`
lists the selected character's remembered phrases and their sources.

`compose SOUNDS SOUNDS ...` writes an ordered sequence of personal forms on
one carried object. Each form must have marks the character already chose.
`writing-surfaces` lists the configured output good IDs and the current choice.
`writing-surface GOOD` selects a surface, or use `writing-surface default`
to return to paper. Materials are consumed only when the object can be created.
`read-work PAGE` shows the actual marks and the meanings this character
can recognize while carrying it. The same marks can have different
meanings for different readers.

In a scenario with personal episodes, `memories` recalls the controlled
character's experiences. `memories PERSON` limits the view to encounters
with that person. Faint recollections can lose their precise dates.
`reflect-memory PERSON` or `reflect-memory activity ACTIVITY` deliberately
rehearses a surviving recollection without changing when it happened.
The [episodic-memory scenario](../../content/scenarios/economy-episodic-memory.toml)
includes a musician whose memory can consolidate after sufficient chosen rest.

With a ready personal itinerary, `trip meet GROUP MINIMUM WAIT_MILLISECONDS`
chooses an appointment for the first leg. The character waits for their
minimum number of nearby travelers on that appointment and route. After
the wait expires they can depart on their next review even if fewer travel.
Use `trip meet off` to clear the appointment or `trip go` to attempt the
leg yourself. Each traveler can separately change their plans.

`gather NODE` takes one yield into personal custody if stock and carrying space
permit. For an engineering scenario, `look` lists carried items and apparatus.
`assemble 7 1001:1:0:1000 1002:2:1001:1000` connects item 1002 to item
1001. The fields are item ID, component ID, parent item ID, and force share
per thousand. A parent ID of zero marks the input. `experiment 7 1002 100 100
10` tests apparatus 7 at part 1002 using 100 units of input force, 100 units
of input travel, and 10 units of resistance.
In the [empirical mechanics scenario](../../content/scenarios/economy-empirical-mechanics.toml),
`pastime 1` is a reflection on previously observed trials. After it completes,
`findings` shows what the controlled character inferred under the recorded
conditions, including comparisons with contradictory results.
Use `mount APPARATUS STORE` to place all parts at a reachable store and `unmount APPARATUS STORE`
to pick them back up. People at that store can choose to use the same
assembled apparatus. A machine serves one trial at a time, and a move
commits only if the destination can take every part.


With elapsed agreements enabled, `promise PERSON GOOD QUANTITY DUE_IN_MILLISECONDS`
offers a future transfer. Parties can see their promises with `look`.
`respond PROMISE accept` and `respond PROMISE decline` are recipient choices.
The person who made the promise can use `deliver PROMISE QUANTITY` or
`respond PROMISE withdraw`. Custody changes when a delivery succeeds.
