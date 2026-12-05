# Local stores and carrying

Interval scenarios can set `local_transport.walking.elapsed.unit_millis`.
The authored duration of each route uses that elapsed unit. People begin or
resume a chosen leg, can stop in place, and reach the next endpoint when the
leg is complete. Between endpoints they retain their cargo. The remaining
duration and paused state survive saving. Local carrying checks the endpoint
the person has reached. The interval player can use `walk stock`,
`walk store ID`, `pause-walk`, and `resume-walk`.

An interval `[[local_transport.goal_fetchers]]` entry can enable a person's
own supply trips for their active craft goal. Its optional `search` defines
known stores, a bounded number of visits, a retry duration, and a maximum
search duration. `retry_ticks` and `max_ticks` count elapsed walking units.
The person observes a store's supply on arrival, may move on to another
known store, and can carry actual materials back to regional stock. The
chosen transfer can compete with the person's other decisions. A shortage
at a remote store becomes apparent only after they reach it.

Distinct named stores have their own capacity and dated physical custody. Individuals can choose to pick up goods and deposit them at another store or regional stock on separate boundaries. The actor retains custody between actions and may stop, while physical transactions resolve competing uses and preserve expiry. Fear or felt obligation may independently motivate a carrier; no organization or agreement compels them.

A policy can use `{ kind = "person" }` as its destination to express an
individual's preference to keep up to `quantity` of a good in their own
custody, or as its source to offer goods they carry for deposit. The other
endpoint is regional stock or a named store; movement and physical access
still apply. This expresses a possible choice rather than automatically
replenishing a person's supplies.

`[[local_transport.preservation]]` lets a carrier decide whether to
deposit a particular carried good. They compare the temperatures of
reachable stores on their own destination list. An individual can favor
cooling, favor warmth, or keep carrying the good. Storage capacity is
arbitrated by the physical lot owner, and accepted transfers keep the
lot's remaining age while changing how fast it ages.

A construction blueprint can specify a `storage` table with `capacity`,
`celsius`, and `walk_millis`. An accepted build opens a separate local
holder with that capacity and temperature. With local walking enabled,
people can travel between the new store and regional stock in the exact
authored duration. Destroying the site exposes the remaining goods to
ambient conditions and retains the holder, its contents, and its paths.

A preservation profile can set
`own_cellar = { value = 0, walking_cost_per_hour = 4 }`. The builder
remembers the design of their latest accepted cellar in this region. They
can choose to carry a good there using the intended cooling and walking
time. Capacity and the current temperature enter the deposit decision
after the carrier arrives. A cellar that lost its cooling during the trip
can therefore leave the carrier choosing to keep their goods.

Optional individual goal-fetching preferences allow people to seek missing inputs for their own active work goals in observed stores in their current region. They carry and deposit the actual goods across separate boundaries, can stop at any time, and do not gain knowledge of remote stores. Existing direct work choices take precedence.

When personal input planning is enabled, the search also follows bounded recipe dependencies to locate supplies for intermediate work. Cycles and the number of alternatives explored per person are bounded, and available alternatives rotate between reviews.

An optional stocking interest remembers recently understood advice about a
particular good and store. A person can assign signed weights to remembered
speakers and set a default for others. The optional `consultation` also lets
people give weight to their own trust, affinity, fear, or obligation. For
example, `consultation = { default_weight = 0, speakers = [{ speaker = 1, weight = 3 }] }`
lets an addressed listener consider speaker 1's position after hearing it.
The listener remains free to walk, carry, or do something else. The player
can change a remembered speaker's weight with `stock-weight STORE GOOD SPEAKER WEIGHT`
or restore the default weight with `stock-weight STORE GOOD SPEAKER default`.

An optional `walking` model adds directed, data-defined travel times between regional stock and named stores. A person has an individual position or a paused walking leg; goods stay in their actual carried custody while they walk. A carrying preference can independently motivate walking to its source and destination, and the transfer requires a later boundary after arrival. Changing willingness can pause the leg. A separate authored personal visit preference can also motivate a person to walk without a carrying task, including through their own fear or felt obligation. It does not reveal the destination contents, and a missing route leaves the person free to choose another activity. This first logistics slice conservatively pauses many autonomous discretionary activities while the person is away from stock; local carrying, food, goal-input and expedition-supply pickup from the current store, reading or writing carried pages, repairing carried tools, using carried medicine for wounds or disease, giving carried goods, asking for food, and encounters remain available; people on the same directed local leg at the same recorded progress can meet, while different legs or progress remain separate. A goal fetcher who has obtained an input can independently choose to carry it back to regional stock, then deposit it and pursue their work goal. Those planners cannot inspect or take from remote named stores while this model is enabled. At a store, a goal fetcher can choose direct inputs for their own goal from visible goods without consulting distant regional stock; recursive input planning still happens at regional stock. A traveler who personally wants to deliver and already carries the required supplies can choose to return to the regional exit before departing. An enabled personal work goal takes priority over a standing visit when its inputs are ready or can be deposited; explicit carrying choices remain separate. Regional departure requires reaching the stock node.

A personal visit can optionally specify `meal_hunger = 5`. This makes the visit a meal-seeking choice, requiring the person's own meal-seeking inclination and hunger threshold. A person who already carries a meal, or can access one at their current stock or store, does not initiate that visit. The person cannot inspect the named store until arrival; actual food acquisition and eating happen on later boundaries, with normal custody and claim checks. An empty store does not create food or force the person home.

Set `LEGACY_FOOD_VISITS=1` on the existing concentrated named-food benchmark to measure meal-seeking departures. On a Ryzen 5 7600 with 100,000 hungry people, one and six workers measured 48.0 and 16.8 ms, with identical state fingerprints. The measurement is workload-specific and sublinear.

The ignored `local_walking_and_contended_pickup_benchmark` exercises a full boundary for 100,000 people and a subsequent shared-store pickup. On a Ryzen 5 7600, one and six workers measured 46.0 and 17.6 ms for walking, and 136.1 and 53.5 ms for pickup; both runs produced the same state fingerprint. These are workload-specific measurements, not a linear-scaling guarantee.

The existing concentrated goal-fetch and expedition-acquisition benchmarks accept `LEGACY_AT_STORE=1` to place actors at a contested named store. On a Ryzen 5 7600 with 100,000 people, one and six workers measured 150.8 and 58.4 ms for goal fetching, and 122.3 and 45.1 ms for expedition acquisition; each pair produced identical state fingerprints.

The existing tool-repair and autonomous-wound-care benchmarks also accept `LEGACY_AT_STORE=1`; set `LEGACY_TOOL_REPAIRS=1` for the tool workload. On a Ryzen 5 7600 with 100,000 people, one and six workers measured 208.5 and 69.6 ms for repairs, and 204.6 and 90.7 ms for wound care. Each pair produced identical state fingerprints.

The existing concentrated giving and disease benchmarks accept `LEGACY_AT_STORE=1`; add `LEGACY_SELF_TREATMENT=1` to exercise disease self-treatment. On a Ryzen 5 7600 with 100,000 people, one and six workers measured 111.2 and 54.0 ms for one giving boundary and 283.4 and 112.1 ms for three disease boundaries. Each pair produced identical state fingerprints.

After adding local co-location checks, the same store-local giving boundary measured 120.9 and 52.7 ms with one and six workers and matching fingerprints.

The concentrated food-request benchmark accepts `LEGACY_AT_STORE=1`. On a Ryzen 5 7600 with 100,000 people, the one- and six-worker medians were 50.2 and 18.3 ms, with identical state fingerprints.

After adding endpoint checks for care and food requests, the same 100,000-person wound-care workload measured 228.0 and 97.5 ms, and food requests measured 53.0 and 20.3 ms, with one and six workers respectively. Each pair produced matching fingerprints.

With `LEGACY_AT_STORE=1 LEGACY_GOAL_RETURN=1`, the concentrated goal-fetch benchmark first acquires inputs and then times the return-walking boundary. For 100,000 people on a Ryzen 5 7600, one and six workers measured 90.4 and 31.0 ms with the same state fingerprint. The preceding contested pickup measured 161.1 and 60.7 ms.

A goal fetcher may optionally define `search = { store = 1, alternatives = [2, 3], max_visits = 3, willing = true, retry_ticks = 8, max_ticks = 16 }`. When its own work goal lacks an input at regional stock, the person can choose to visit the ordered known stores without observing their contents remotely. The bounded visit count defaults to one; at most 32 distinct stores in the same region may be listed. The person may use an authored direct route or travel through regional stock. A paused choice retains the current leg until its expiry, with departure counting toward `max_ticks`; exhausting the choices does not force a return. A successful local pickup can motivate the existing return-to-stock path. Explicit carrying and visit choices take priority over starting a search.

An elapsed search uses
`elapsed = { retry_millis = 28800000, max_millis = 57600000 }` inside that
table in place of the two tick fields. A person can reconsider at a
decision opportunity after the retry time. The active search ends at its
exact deadline and pauses only a walking leg still motivated by that
search. Someone walking for a separate reason can continue.

Set `LEGACY_GOAL_SEARCH=1` in the existing concentrated goal-fetch benchmark to measure outbound searches, and add `LEGACY_GOAL_EMPTY=1` to measure the boundary after arrival at an empty store. On a Ryzen 5 7600 with 100,000 people, one and six workers measured 98.2 and 34.2 ms outbound, and 100.9 and 33.4 ms after empty arrivals. Each pair produced identical state fingerprints.

Add `LEGACY_GOAL_MULTI=1` to measure the same people continuing from an empty first store toward a second. One and six workers measured 131.0 and 52.8 ms with identical fingerprints on the same machine. These figures are workload-specific and sublinear.

Add `LEGACY_MISSION_RETURN=1` to the existing at-store expedition acquisition benchmark to time travelers returning with acquired supplies. On a Ryzen 5 7600 with 100,000 travelers and 50,000 supplied, one and six workers measured 84.7 and 29.9 ms with identical state fingerprints.
