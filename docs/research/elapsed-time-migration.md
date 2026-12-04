# Elapsed-time migration

The interval host accepts millisecond advances, but its physical quantum still
acts as a rate denominator and settlement cadence for many owners. Splitting an
advance within one quantum is therefore different from changing the quantum.
Minute-sized calls alone do not make all behavior minute-resolution or preserve
behavior when the physical quantum changes.

Separate four concepts: an absolute simulated instant, a caller's advance
horizon, an owner's physical rate or event cadence, and the person's own
decision cadence. Persistent remainders and event deadlines must use stable
elapsed units. Owners should stage independent updates in parallel and resolve
simultaneous shared-resource requests under a stable phase order. Random events
need persistent entity/event occurrence counters and either fixed-time trials
or integrated hazard clocks; rescaling a per-tick probability preserves at most
a distribution, not an identical history under subdivision.

The first implementation slice adds an optional explicit `rules.hunger_rate` with
`units` and `per_millis` to an interval-host scenario. Hunger and its next
threshold then use that duration instead of the physical quantum. The saved
fractional remainder uses the same rate denominator. An optional
`decision_period_millis` separately specifies how often the interval host
opens autonomous decision rounds; it does not determine owner rates or
physical settlement. Renewable gathering nodes can also specify
`renewal_rate = { units = ..., per_millis = ... }`; their fractional renewal
is retained in the node rather than rounded separately at each boundary.
Production can specify `work_rate_period_millis`, a stable denominator for
work rates, fractional progress, and completion deadlines independent of the
physical quantum. Its absence retains the legacy per-boundary interpretation.
The scenario importer uses that same rate period when rounding authored
recipe durations up to whole units of work.
Scenarios can set `skill_practice_period_millis` and mark catalog or explicit
skill rules with `practice_from_work`. A job that advances during a practice
period contributes at that period's elapsed deadline, including unfinished
work. Its attribution and any new level retain the elapsed time. Saves
retain work already practiced during the open period.
Travel can specify `travel_unit_millis` for its route lengths and saved journey
progress, so travel and arrival deadlines no longer have to use the physical
quantum. A route closure can specify `unit_millis` to measure its start and
end from the simulation epoch. Departures, food searches, and hauling then
check whether it is open at the actual time of the attempt. Route observations
retain the time of the attempt through reporting and save/reload.
`food_search.retry_millis` sets the elapsed delay before reconsideration,
and `food_search.max_report_age_millis` limits the age of evidence the
search will use. `knowledge.retention.duration_millis` measures how long a
person can recall a report since hearing, reading, observing, or using it.
Evidence age still measures from the actual observation.
Legacy route reports and older saved review dates retain their original
boundary-based interpretation until replaced. The interval player view shows
the controlled person's remembered route reports and their dates.
`local_transport.walking.elapsed.unit_millis` gives within-region legs their
own unit. Departure follows an individual's choice. A paused leg retains
its remaining duration, and arrival changes physical reach at the exact
elapsed deadline.
Authored expeditions can set `expedition_visit_unit_millis` to interpret
their saved visit durations independently of the physical quantum. An
optional personal rendezvous waits for companions on the same first leg
until the individual's elapsed timeout. The route is attempted on a decision
review. Each itinerary stays independent after departure.
An optional `rules.starvation_rate` uses elapsed exposure after each person's
hunger crosses the starvation threshold. Fractional damage is saved, and the
interval coordinator stops at fatal deadlines before advancing work or travel
farther. Fatal helper withdrawals and family deaths are staged and saved. The elapsed host enforces the fatal deadline.
An immortal can also specify `recovery_rate = { units = ..., per_millis = ... }`.
Its fractional recovery is saved and the interval coordinator schedules the
return of physical capability, so work and travel cannot accrue while the
person remains incapacitated. Recovery itself does not decide whether they rest.
Ordinary healing can set `recovery.elapsed.period_millis` to schedule recovery
independently of settlement. Its optional bonus uses the exact time the
person rested since the previous recovery event. A save retains that time even
if the recovery period crosses one or more physical boundaries.
An interval-host scenario may set `fatigue_rate_period_millis` so saved
fatigue fractions use a stable rate period. Interval-host rest and resumption
are individual choices, evaluated from signed personal preferences and current
projected fatigue. Idle people compare rest with their other local options;
workers compare it with a continuation preference. A scenario can also set
`elapsed_fatigue = true` to integrate fatigue at activity transitions and
schedule exhaustion damage at elapsed deadlines. The integrated history
scenario selects this mode. Older elapsed saves may retain boundary settlement.
An environment can set `season_unit_millis` to give the authored calendar
durations a stable elapsed unit. Decisions observe the season at their actual
instant, including transitions inside a physical interval. Seasonal renewal
integrates the growth multiplier across the entire interval and retains
fractions across boundaries. In an interval scenario, `gathering.elapsed_renewal`
credits new stock as time passes, before any withdrawal at the later boundary.
Renewable nodes then require explicit rates and seasonal rates require an elapsed
calendar if seasons are configured. Older saves retain settlement-based renewal.
Set `gathering.elapsed_actions = true` alongside elapsed renewal to make local
gathering settle at each character decision round. Offers compete with other
personal choices. The gathering owner admits contenders per resource node
and deducts stock only for successful deliveries into personal custody.
The history records those transfers at their actual time. Scenes that omit
this setting retain their boundary gathering cadence. Crop scenarios can set
`cultivation.growth_unit_millis` to separate crop duration from settlement.
The host integrates fractional growth up to season changes and ripening
deadlines using the opening moisture and each seed cohort's seasonal traits.
Ripening and descendant batch allocation commit together. The optional
`irrigation.evaporation_period_millis` retains fractional water loss and pauses
growth at the exact drying deadline. In these worlds, people with a
cultivation choice profile can plant or harvest at their personal decision
instant. The field changes only when the dated seed withdrawal or harvest
output is accepted. Set `cultivation.action_clock` with
`period_millis` and `request_unit_millis` to give ordinary policies and
requests an elapsed review. People reconsider at the first decision round in a
new elapsed review window. Explicit choices and willing ordinary work share
custody arbitration. Request intervals, lifetimes, and retry delays use the
request unit. Offer valuation uses the agreement's own clock.
Set `irrigation.elapsed_actions = true` to put watering on the personal
decision clock. Each field admits one attempt per decision and water moves
from actual stock. The evaporation clock determines when it dries.
Soil can author `cultivation.soil.recovery_clock.period_millis` as a duration
for each `recovery_per_fallow` quantity. Only time spent fallow restores
fertility. Fractional recovery survives save/reload and planting; harvest
still depletes fertility when it succeeds.
Set `soil_amendment.elapsed_actions = true` to evaluate each person's chosen
soil treatment at their decision time. Contenders share field and stock
limits, and fertility increases only when the material leaves custody.
Archived outcomes carry the actual elapsed time.

`fauna.lifecycle_period_millis` gives wildlife a fixed ecological cadence.
At each deadline the wildlife owner stages age, hunger, finite grazing, climate
damage, mate choice, births, and mortality against the resources available at
that instant. It saves the completed ecological event ordinal, which provides
the random trials' input and is independent of the physical settlement index.
Accepted hunts and offerings affect animals when the physical actions settle.
When using a seasonal calendar with a wildlife clock, configure
`season_unit_millis` to give climate an independent elapsed cadence as well.
The integrated history scenario defines both clocks. The report retains exact
birth and death times from the wildlife owner.

Set `hunting.elapsed_actions = true` to let hunters reconsider on their
ordinary personal decision clock. Selection and outcome draws use the
elapsed decision instant. A successful hunt changes the animal and puts
the yield into actual personal custody at that same instant. A full bag
leaves the animal alive. History retains that physical cause and the
hunter's identity, and the player can attempt `hunt ANIMAL` directly.

With `animal_products.elapsed_actions = true`, products such as fleece
accumulate over the configured wildlife lifecycle. The `grow_cycles` field
defines how many eligible ecological cycles are needed. The wildlife's
opening condition governs that cycle. Handlers reconsider on the personal
decision clock. A refusal or insufficient cargo space keeps the product
available for another attempt. Only a transfer into actual custody resets
the growth.

With `animal_care.elapsed_actions = true`, a person can choose to offer
carried feed on their own decision clock. An accepted physical consumption
debits the food and updates the animal's condition at the same instant.
The selected encounter reserves the animal against another hunt or product
collection in the same decision round. Scenarios with the older policy
continue to handle feed offers at settlement.

`animal_handling.elapsed_actions = true` schedules approaches on the
person's decision clock. The animal can accept or refuse each approach
based on its own preferences and memories. Both parties' interpretations
apply immediately. A selected approach reserves the physical encounter
against hunting or product collection in the same round.

An optional `fauna.dispersal` defines directed wildlife corridors and policies
by species. At each lifecycle event, a surviving animal can explore one
corridor after grazing and reproduction. Its hunger, age, inherited drive,
and perceived effort affect that decision. A restrained animal stays where
it is, and newborns stay at their delivery site. Crossing adds the authored
hunger cost. The animal can graze and mate in the destination at subsequent
opportunities. The history includes crossings with the actual elapsed time.
An optional `gathering.wild_plants` defines a lifecycle period and seed-bank
stands behind specific resource nodes. Stands update independently at elapsed
deadlines. Heritable strains compete for the same adult capacity, and a
strain's fit to the local habitat affects survival and establishment. Plants
and viable seeds can disappear without any human action. A successful
gathering withdrawal removes the identified strain from its seed bank and
puts that same batch into the gatherer's custody. History retains changes to
adults and viable seeds separately.

Set `elapsed_spoilage = true` to date newly created physical lots in elapsed
milliseconds. Preparation, travel, or storage transfer retains an existing lot\'s
deadline. Spoilage wakes from an index of active deadlines and removes the due
lots before work or consumption at the same instant, including when a deadline
coincides with settlement. Prepared work dates fresh output on completion and places it directly into
regional custody when capacity permits. The job holds output when the stock is
full.
Older saves without an elapsed custody clock retain their archived boundary
dates.

Prepared recipes can define `matures:`, `maturation-days:`, and Celsius bounds
on their inedible object. Maturation uses the same deadline index. Moving
a preparation preserves its due time. The physical holder determines its
temperature when it is ready. Acceptable conditions transform the actual
cohort into food, and its shelf life begins at that instant.

A scenario can supply `storage_climate` with an `ambient_celsius` temperature
and optional `places` overrides for particular physical holders. Its
`aging_rates` list defines lower Celsius bounds and a positive
`per_thousand` rate at each bound. A rate of 1000 is standard and 500
consumes shelf life at half speed. Food retains exact fractional age
when moved across different thermal rates, including when only part of
a batch moves. The index follows its new projected deadline. Curing
continues on its own clock. To vary exposed storage by season, give every
elapsed season a `storage_celsius` and set the initial ambient temperature
to the first season. Seasonal changes keep the exact accumulated age of
exposed lots. A holder with an explicit temperature is insulated from the
seasonal ambient change. Lots due at the change finish under the closing
conditions. New work output uses the opening season's temperature.

Set `social_period_millis` to schedule opportunities to meet independently of
physical settlement. At an opportunity, people can initiate, participate or
decline according to existing personal conditions, inclinations, and social
pressures. Speech, gesture, written explanations, and recipe teaching are
recorded at the actual opportunity. History preserves each observation when
several encounters arise in one physical interval. The optional familiarity
retention count is measured in encounter opportunities. The elapsed scenario
can omit `dynamics.social.rules.interval`, which defaults to one.

`knowledge.episodes` sets each character's attention and retention by kind of
event. Actual meetings and completed creative activities supply first-hand
episodes. Recollection fades in elapsed milliseconds and may lose its precise
date. Deliberate reflection and sufficient time spent in the person's chosen
rest state can extend accessibility without altering the original date.

Set `agreements.time_unit_millis` to measure each authored offer's
`due_after` and `retry_ticks` as durations in that fixed unit. Saved due and
review instants are absolute elapsed milliseconds in this mode. A person
can accept before the due instant, deliver through the due instant, or
choose to withdraw while delivery is still possible. Expiry records a lapse
or an unfulfilled agreement without triggering a transfer. Offer reviews
remain personal decisions. An accepted final delivery or an unfulfilled
agreement gives its living recipient private evidence for their own signed
trust response, which informs later choices. A lapsed offer has no such result.
Elapsed acceptance and delivery decisions use the open-agreement index.
Physical evidence keeps its original tick provenance.

With `goals.review_clock.unit_millis` configured, a failed attempt to
start work for a personal goal delays its next eligible review by
`goals.retry_interval` of those units. The delay starts at the actual
choice. Another attempt depends on the character's next decision.
Supply planning and work requests use the same goal readiness.
Scenarios without this clock keep the older settlement-based review dates.

`work_requests.elapsed.unit_millis` gives ordinary discretionary requests
an elapsed review and lifetime. Each asker's `interval` sets how often a
scheduled personal round can consider making a request. The `lifetime`
starts when the request is posted and expiry has its own elapsed deadline,
even without further contact. A person can choose to respond during that
window. `giving.elapsed_work_unit_millis` also puts review, engagement
retention, and expectations about completed work on elapsed time. The
remembered request expires on the elapsed work request clock.

`giving.elapsed_giving_unit_millis` uses a fixed duration unit for ordinary
food requests. Requests expire even in between personal decisions. The
requester can reconsider whom to ask next, and the prospective giver decides
with their own preferences and available possessions. Accepted gifts record
the actual elapsed date for later learning.
Food response profiles can set `reserve_portions` across the whole edible
portions they carry. A profile with `pressure_overrides_reserve` can give from
its reserve when its own fear or felt obligation reaches its pressure threshold.
The recipient's actual carrying capacity applies to the food selected.
Personal choice domain `34` compares an offered gift with idleness and
available local activities. Its action key is the intended recipient's
person ID. The preference applies after a person has found a feasible gift
and before the physical transfer.

Writing retries use `writing.retry_millis` when configured. Hauling can
use `hauling.elapsed_unit_millis` for a request's review, lifetime, and an
empty carrier's return delay.

Set `taking.review_unit_millis` to interpret each standing policy's
`interval` as elapsed time. People can reconsider at their first decision
in the new window. Proposals and resistance still use personal preferences
and local reach. Actual transfer outcomes are stamped with the decision time.

An elapsed environment can set `exposure_period_millis` to schedule personal
hazard damage and shelter rotation at fixed simulated times. The host uses
the season just before each exposure event and applies it before new choices
and ordinary healing at that instant. Legacy exposure still uses settlement.

An optional `environment.thermal` supplies ambient weather for each region
and overrides for particular seasons. On each elapsed exposure event, a
person's body temperature approaches the current local equilibrium by the
authored amount. Rain wets people outdoors. Wetness takes time to dry and
adds cooling. Carried garments add warmth, which can protect against cold
or make heat worse. A person can choose from the shelter spaces and
garments they can access. A named inherited locus can widen their physical
tolerance. Saves retain body temperature and wetness. History attributes
actual cold and heat injuries at the elapsed instant.
`dynamics.disease.time_unit_millis` measures case stages and recurring damage
from the exact exposure time. The interval host stops at damage, recovery, and
immunity expiry deadlines. Meetings and other contact opportunities follow
their respective decision schedules. Social encounter ordinals are kept in
social history. Direct-contact exposure uses the current physical generation
for custody and the actual elapsed instant for disease progression and draws.
The minute-quantum preflight now crosses the first hourly encounter and
completes the full day. It still exercises legacy settlement owners, so
matching whole-world histories across different quanta remains open.
Optional `nutrition.rules.interval_millis` sets absolute metabolism deadlines
and applies deficiency damage at those times. A meal credits nutrients at
successful consumption in this mode. An explicit
`nutrition.rules.health_effect_delay_millis` schedules food health effects
relative to the actual consumption time. They survive settlement and
save/reload. The integrated history scenario uses both elapsed modes.
Author additional nutrients under `nutrition.rules.named` using names such
as `leafy-produce:folate`. Each entry supplies an ID and its capacity,
initial reserve, amount metabolized per interval, and minimum reserve.
Food catalogs use the same qualified name in the portion's nutrient table.
A successful meal credits the matching reserve at the time of consumption.
The ordinary elapsed metabolism deadline applies depletion and deficiency.
`family.elapsed_lifetimes.unit_millis` schedules natural mortality from a
person's inherited lifespan and starting age, or from their actual birth
instant. The saved calendar stops work and travel at the fatal instant.
Scheduled runs emit timestamped incapacitations and identify natural deaths.
Work capability and care use age at the actual instant when the calendar is
enabled. `family.elapsed_lifetimes.elapsed_gestation` also schedules deliveries
and maternal recovery independently. Delivery events carry exact elapsed times
in the history stream. `conception_period_millis` gives subjective conception
opportunities their own configured cadence. Set `review_partnerships = true`
to evaluate personal partnerships and choices to separate at those elapsed
opportunities. Family history with legacy timing and succession still use
physical settlement.
`care.elapsed.period_millis` schedules visits and neglect at independent elapsed
deadlines. Each visit reevaluates personal preferences, current age, and physical
reach. Food moves through custody when the transfer succeeds. Saves retain the
last visit deadline. Scenarios without this clock retain their settlement cadence.
Purpose can set `purpose.rules.elapsed_period_millis`. Deprivation and its
physical consequences then apply at multiples of that period. A physical
settlement applies work outcomes without charging for elapsed time again.
An authored pastime has its own duration in milliseconds. Consumed materials
leave personal custody when the activity starts. Required instruments remain
in custody. Only completion produces the signed personal purpose appraisal
under `actions = [{ domain = 27, completed = ... }]`. An interruption or
voluntary stop ends the active session.
Older saves without these explicit rates retain their original quantum-based
semantics. Interval snapshots also
retain absolute milliseconds at the current boundary; an older snapshot
derives this value from its original tick and quantum when loaded. This clock
does not by itself convert other owners' tick-based state when a quantum
changes. This does not yet convert
all fatigue decision opportunities, family
and animal clocks, other ecological processes, or social randomness. In
particular, a short physical quantum must not be advertised as a faithful
minute-world until those owners have independent elapsed-time rules.

Personal-choice tie breaking, cultivation opportunity ranking, and their
intra-round ordering use the saved absolute decision instant rather than the
physical tick number. This makes those particular random choices stable under
a different quantum when the available opportunities are the same. Other
owners still key random events to ticks and require their own persistent event
clocks before whole-world outcomes can have that property.

Personal choice domain `29` evaluates an offered meeting. Use a partner's
person ID as the action key for a directed preference. When a social deadline
coincides with a personal decision, an offered meeting competes with
physically available local activities. The participant can weigh the same
partner differently under pressure according to their own fear or felt
obligation. Social matching still uses bounded local opportunities.

Cultivation requests expire at their recorded elapsed deadline even when
personal decision and field-work reviews fall later. Expiry records that the
request lapsed. Field changes still follow actual work.

Personal choice domain `30` lets a person rank available soil treatment
against other local activity. The field ID identifies the opportunity.
Fertility increases only after material is consumed from accessible custody.

Personal choice domains `31` and `32` let a local walk compete with other
activities. The action key identifies the region for its shared stock or
the individual store. The selected walk records its origin, destination,
and motive. Admission at the decision instant reserves the person for that
round. Walking takes the route's elapsed duration, and arrival opens physical
access to the destination. A supply attempt or search associated with a
selected trip begins when the trip is admitted.

Personal choice domain `33` lets a character compare a food-seeking
departure with other local activities. The key identifies the next region.
The action carries the personally remembered report and intended destination
through admission. Rejected alternatives leave the retry clock available.
A physically blocked attempt can still shape the person's route knowledge.

Acceptance for each migrated owner includes exact state and event-order
equivalence across one advance and irregular partitions, checkpoint/resume in
the middle of an interval, and worker-count independence. Test threshold and
event crossings, not only final totals. Rate and hazard state must survive
save/load; changing the denominator of an existing nonzero remainder requires
an explicit conversion rather than silently reinterpreting it.

The probe accepts a final step duration in milliseconds. For example,
`cargo run -p game-economy-cli --example history_probe -- content/scenarios/economy-history-integrated-minute.toml runs/history/minute.ndjson 180 15 4 60000`
advances in one-minute calls and checkpoints every 15 calls. The scenario
uses a one-minute physical quantum. The probe de-duplicates retained events
across steps and uses absolute simulated time in checkpoint names for explicit
step sizes. The older three-hour archive at
`runs/history/integrated-20261116/minute-steps.ndjson` used one-hour physical
settlement and one-minute advances.
