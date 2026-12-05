# Simulation content

The `economy*.toml` starts are for the current runner. `campaign-population.toml` is an optional population profile.

`[construction.maintenance]` can define `[[construction.maintenance.rules]]` for a site kind, with `wear_limit`, `wear_per_slot`, a named `repair_good`, and `repair_quantity`. Each actual completed job adds wear based on its occupied slots. A site at its limit does not admit new work; ongoing jobs may finish. `[[construction.maintenance.policies]]` gives a person an individual inclination to repair one site, with optional fear or obligation pressure and a choice to disregard claims. A chosen repair uses material the person carries, requires the site to be idle, and reserves it against demolition and new work for that boundary. Rejected consumption leaves wear unchanged. Accepted repairs restore the site; no institution or obligation is created.

`economy.toml` and `economy-campaign.toml` are authored starts for the dated-goods simulation. Goods, recipes and crops are loaded by name from the existing object, workshop and agriculture content directories. `food_relief_divisor` converts authored food relief to this scenario's hunger scale; it should be tuned alongside the per-tick hunger rate and meal threshold.

Optional `environment`, `medical`, `giving`, `food_search`, `gathering`, `hauling`, `recovery`, `purpose`, `knowledge`, `skills`, `fatigue`, `family`, `care`, `cultivation`, `missions`, `campaign`, `agreements`, `work_requests`, `opinions` and `dynamics` sections configure separate owners. Work preferences and directed feelings describe individuals: an agreement records a promise but does not compel delivery, and fear or obligation can influence a response without granting an organization authority.

`[animal_products]` supplies `rules` with a species ID, named good, yield quantity, growth duration, minimum age and health, and maximum hunger. Growth is capped at one yield and pauses when the animal is ineligible. Optional individual `policies` name a person and animal and may use personal willingness or pressure. An animal's own handling response determines acceptance; an actor who already holds it can explicitly choose `force_if_held`, without changing the animal's refusal into consent. Collection, feeding, handling, restraint and hunting reserve actual animals, and capacity failure preserves the product.

A knowledge mind can set `remember_people = true` to remember firsthand local encounters, and independently set `people_reporting = { willing = true }` to share those memories during encounters. A reporting policy can instead set `willing = false` and `pressure_threshold` to respond to that speaker's personal fear and obligation. Recipients apply their report-reception judgment and retain bounded secondhand statements with the speaker and original observation time; these are not current locations.

Optional `[[taking.complaint_preferences]]` rows set an individual's `person`, `willing`, and optional `pressure_threshold` for requests to consider taking accounts. A request is an individual's bounded intention, delivered through an actual encounter; accepting it does not impose a duty or establish guilt.

`taking.inquiry_pursuit` can list people who choose to seek nearby contacts for their own pending requests or accepted inquiries. This is independent of their willingness to accept a request or report testimony, and it does not make them travel or override anyone's social choices.

`giving.learning` defines an individual's bounded experience of receiving food. Accepted food gifts increase only the recipient's experience; once their threshold is met, they may choose to give under their own existing preference, still subject to trust and pressure. An explicit choice to stop giving disables that personal inclination. With `reciprocate_hunger`, they may also offer food to a remembered helper who is locally hungry, without waiting for a request. An optional `ask_helper` rule lets a hungry person construct a new, expiring request to that remembered helper; it remains the helper's choice whether to respond. No promise or institution is created.

`hauling.policies` describes an individual's willingness to carry a named good between two regions with directed paths in both directions. The carrier takes real stock, travels with it, and deposits it into real destination capacity. `requires_request` lets an individual act only after a personal request; `request_pressure_threshold` lets fear or obligation toward that requester motivate action. `hauling.asking` configures an individual's own time-limited requests and retry interval, and the player can request help with `ask-haul PERSON SOURCE DEST GOOD LIFETIME`. Their inclination and feelings are reconsidered at each local step; the request does not bind them or prove a delivery occurred. Stock claims and spoilage still apply.

`fatigue.rules.travel_gain` adds exertion for each boundary spent traveling. It defaults to zero when omitted; people cannot recover by stationary rest during a journey and may suffer exhaustion before arriving.

The optional `combat` section contains damage, per-person reactions and map-generation rules. `combat.weapons` names carried goods and their strike bonuses; the largest carried bonus applies. `combat.protection` names carried goods and the amount by which they reduce each incoming strike; the most protective carried item applies after a defend order's reduction. Maps are generated once per region from the scenario seed and persisted in saves. Each `remedies` entry names an existing good, identifies a disease strain, and gives the quantity and personal treatment preferences for the listed people. Unknown goods, invalid strains and conflicting personal treatment definitions are rejected during loading.

Run `cargo run -p game-economy-cli -- --player` for the ruler-bound campaign interface, or omit `--player` for administrative inspection. These starts exercise the implemented economic and campaign slice; they do not yet represent the complete game.

The `environment` section defines hazards, physical shelter capacity, and a repeating calendar. Stored units of a configured `shelter_good` add spaces; scenario files may identify that good by its content name. Available shelter rotates deterministically among residents; travelers remain exposed to their route source. Seasons scale exposure and crop growth and may prohibit planting, growth, or harvest.

`dynamics.personality` gives individual sociability values; `dynamics.social.needs` tracks isolation from actual encounters. Isolation increases the motivation to seek company. A person who does not seek a voluntary meeting can still respond to fear or obligation. Newborn dispositions are inherited only when configured. Diligence influences whether an individual starts self-directed work, without automatically canceling work already underway; personal reasons such as fear or obligation can still motivate requested work.

`purpose` tracks each configured person’s sense of agency: completed work relieves deprivation and blocked goal attempts increase it; prolonged deprivation may harm health. When family birth enrollment is enabled, actual newborns join this need at biological adulthood.

`recovery` configures periodic healing for living people who are not too hungry; an actual rest action adds its configured bonus. Healing cannot revive someone.

`gathering.nodes` describes local finite stocks of raw material, the quantity gathered per action, and per-tick regrowth. Zero regrowth represents an exhaustible deposit. `gathering.policies` are individual inclinations and may include pressure from a named person. The loader resolves good names against authored object content; admitted harvests enter physical local stock and cannot exceed the site or storage capacity.

`food_search` lets configured hungry individuals travel along connected routes based on their own recent food reports when they lack carried food and accessible local stock. Each person remembers their destination across intermediate legs and may stop when they find food en route. Reports can be stale, and actual arrival, food access, and consumption still use physical rules. A retry interval limits repeated searches. When birth enrollment and `inherit_births` are enabled, children inherit a parent’s inclination but never their reports or social pressure.

`giving` contains individual preferences to share carried goods with a specific nearby person when they are hungry. `asking` configures a person’s inclination to ask someone nearby, their hunger threshold, retry interval, and request lifetime. An optional bounded `alternatives` list contains other known people the requester can try when a request expires unanswered. A giving preference can set `requires_request`; alternatively, `responses` lets an individual consider requests from different nearby people using their own willingness, trust, fear, and obligation. Each helper selects at most one request per boundary. Requests are personal communications, and the recipient may decline. The player can use `ask-food PERSON LIFETIME` and see their own incoming and outgoing requests. Successful transfers consume actual custody and carrying capacity.

An individual's `dynamics.claims.preferences` may specify `desperate_hunger`. At that personal threshold they can consider food claimed by someone else, after considering available food they already regard as accessible. Any taking still goes through stock arbitration and may be witnessed by claimants.

`medical.policies` describe one individual’s willingness to treat a nearby patient with named medicine they carry; fear or obligation can motivate care. Actual supplies are consumed, only an appropriate treatment clears the infection, and contact can transmit disease.

`opinions.rules.affinity` configures bounded directed liking, separate from trust, fear, and felt obligation. Signed per-person sensitivity overrides determine how each person interprets received help, harm, voluntary encounters, and pressured encounters; an experience can raise, lower, or leave affinity unchanged. Optional `relationship_cases` on a person's sensitivity override those interpretations and felt obligation for particular other people. A food response's optional `affinity_threshold` lets affection motivate help, and when several requests qualify a giver prefers someone they like more. Fear or obligation can still motivate a response independently. `opinions.sensitivities.gratitude_gain = 0` means that person does not develop felt obligation from help, regardless of the default rate. A personal or relationship-specific `promise_obligation_gain` can make a person feel obligation when they make a promise; it defaults to no change. Agreements never compel behavior.

A person's optional `obligation_development` sensitivity can change their future tendency to feel obligation from help during childhood, based on actual caregiving or unattended periods. Its signed changes, age limit and bounds are personal, so the same upbringing can have different effects on different people; it never creates an obligation by itself.

An agreement policy may set `obligation_honor_threshold` to let that individual's felt obligation toward a recipient motivate physical delivery. The person can change this inclination, and the agreement itself neither generates a compulsory action nor guarantees payment.

`promise_offering` configures a person's own recurring inclination to propose a future delivery, with the good resolved by content name. An optional `after_work_recipe` names a recipe and makes this individual consider an offer only after personally observing a new successful completion by the recipient of work they requested. Bounded `work_requests` memories must be enabled; a refusal or an unseen completion does not trigger an offer, and an old success does not repeatedly trigger offers. The recipient separately chooses whether to accept, and the maker can refuse delivery later. An individual `accept_pressure_threshold` can also produce outward acceptance from fear or felt obligation without implying private approval. A `pressure_threshold` can motivate a proposal through that person's directed fear or obligation; no organization or payroll entity is created.

Optional `opinions.rules.newborn_obligation_development` supplies a developmental disposition to actual newborns when family enrollment is enabled. It copies no other person's relationship records or felt obligations. The optional `cared_promise_change` and `unattended_promise_change` can independently change the child's tendency to feel obligation when making promises.

`[[work_tools]]` can name a recipe, a required good, and its quantity. A worker must carry each required tool to start or continue that work; the tool is not consumed, and work pauses if it is lost or expires. Equipped workers are considered before competing for inputs. An idle person pursuing a personal work preference or goal may first take a missing tool from local stock; someone choosing to continue an existing job can similarly replace a missing tool. A person may also fetch tools to respond to a request when their own willingness, fear, or felt obligation motivates that response. These are physical actions using shared arbitration and the person's own choice about competing claims, and work resumes on a later boundary.

`[work_sites]` defines physical sites with a region, named kind, and finite capacity. Recipe requirements specify slots per accepted job. A paused job retains its reservation. Completion, abandonment, and interruption can release it. Individuals can build from actual local or carried kits. A blueprint can retain part of its material as debris after demolition. Recovery requires a later choice, nearby debris, and carrying capacity.

`[construction]` defines named building blueprints and optional personal builder preferences. Each successful build consumes the specified kit and creates one physical site; willingness, fear, obligation, and personal claim choices remain independent. A ruler can inspect blueprints in `catalog` and choose `build-site BLUEPRINT`.

Optional `[[construction.demolition]]` entries name a `person` and `site`. `[[construction.salvaging]]` also specifies a `quantity`. Both support `willing` and the optional `pressured_by` and `pressure_threshold` pair. Personal choice domains `37` and `38` let these activities compete with the person's other opportunities and with idleness. A controlled person can use `demolish SITE` or `salvage SITE GOOD QUANTITY`.

`[dynamics.claims]` can also contain `[[dynamics.claims.site_claims]]` entries with `person` and `site`. Each is an individual's assertion, not a title enforced by the simulation. Workers and demolishers decide whether to respect it, and a ruler can use `claim-site SITE` or `withdraw-site-claim SITE`. Demolition preferences can set `disregard_claims = true` independently of their willingness or pressure.

An individual's `[[dynamics.claims.preferences]]` row can set `assert_built_sites = true` to claim sites they actually build. The ruler can change this preference with `claim-built-sites on|off`; it defaults to false and does not alter other people's choices.

When affinity is enabled, an `[[opinions.sensitivities]]` row can set signed `affinity_site_use` and `affinity_site_destruction` values for its person. Optional `relationship_cases` can override them for a particular target with `site_use` and `site_destruction`. Only locally witnessed events affect affinity; absent settings impose no change and do not create obligation.

Optional `[[construction.goal_builders]]` entries contain `person`, `enabled`, and optional `disregard_claims`. A person can choose an available blueprint and physical kit when their active planned work needs a site that does not yet exist locally. With goal input planning enabled, they may also produce missing kits and build prerequisite sites through bounded recipe and site planning.

For example:

```toml
[work_sites]
sites = []
requirements = [{ recipe = "fixture-tool", kind = "workshop", slots = 1 }]

[construction]
blueprints = [{ id = 1, name = "workshop", kind = "workshop", capacity = 2, kit = "tool", quantity = 1 }]
policies = [{ person = 2, blueprint = 1, target_sites = 1, willing = true }]
```

`economy-core.toml` is a small authored interval-host scenario loaded through `game_economy_cli::core_scenario`. It combines an imminent birth, dependent care, gathering, and a wild grazer. Optional `[[care.work_interruptions]]` rows let caregivers give their current job a signed value using `keep_work_value`. They may leave work when they choose a more valuable care visit.

`economy-core-personality.toml` adds authored dispositions to the interval-host birth scenario, including optional inheritance from the parents.

`economy-core-aspirations.toml` adds a named personal aspiration and an inheritable inclination to learn from witnessed work.

`economy-core-work-capabilities.toml` shows physical requirements by recipe and strength based on age and inherited vigor. When this owner is enabled, ordinary work, assistance, and taking over an unfinished job use actual capability and personal willingness. A resident or population cohort can supply `carrying_capacity` in occupied capacity units. Omitted values use the scenario default. Custody applies each person's own limit to actual transfers.

`economy-core-shared-work.toml` demonstrates individually chosen assistance on a job with physically reserved workshop capacity.

An ordinary worker can compare continuing with a voluntary break (domain `39`) or abandonment (domain `41`). A paused worker can choose to resume at the site (domain `40`). Each action uses the job ID. A break keeps the current progress, inputs, and site reservation. In `[[care.work_interruptions]]`, `retain_job = true` lets a caregiver pause when they choose a visit over work. The CLI commands `pause-work JOB` and `resume-work JOB` let a controlled person make these decisions.

A helper with a preference for domains `42` through `45` can carry an accepted crew commitment across physical settlements. At each personal decision, domain `42` values leaving from the helper's hunger and domain `43` values continuing from the helper's directed affinity toward the lead. The job ID allows a specific preference. An explicit choice to leave releases only that person's contribution and is dated in history. The lead's job, reservations, and other contributions can continue.

Continuing can also draw on the helper's own fear (domain `44`) or felt obligation (domain `45`) toward the lead. Each preference can assign a different weight. The helper compares their strongest reason to stay with their desire to leave at that decision, so a change in what they feel can change whether they stay.

`economy-crew-discovery.toml` shows how `[[shared_work.discovery]]` lets a person consider nearby crews for a recipe. The person can weigh directed trust and affinity toward the lead and can respond to fear or obligation. Domain `26` compares helping with the person's other activities. When a job opens, a person who stayed idle can consider it at the same decision instant. A crew still needs enough reserved workshop slots for its lead and helpers.

`economy-spoken-judgments.toml` shows personal judgments expressed with separate name and stance forms. An `[[opinions.sensitivities]]` row can set an `assessment_speech` threshold and optionally `misrepresent` the speaker's actual view. A listener with `assessment_affinity` may react once they recognize the forms and accept the report under their trust policy.

`economy-childhood-peers.toml` shows `[family.familiarity.peers]` and preferences with a personal learning age and minimum number of real meetings. `childhood_peer_weight` determines how an adult's own memory of a particular peer affects attraction.

`economy-expedition-rendezvous.toml` shows `[[expedition_return_rendezvous]]`. Each traveler specifies a group, minimum number of companions, and maximum wait in milliseconds that begins when their visit ends. A shared departure requires matching routes and actual physical admission. An invitation can mention a return group, and each responder may select that group independently of their outbound choice.

`economy-core-succession.toml` adds a personal takeover preference to the shared-work scenario. Use `retention_millis` under `[shared_work.succession]` to specify how long an open job and its site reservation remain available. The deadline starts when the job is set aside. At expiry the site opens and unused inputs enter the physical return queue.

A `[[mechanics.memories]]` entry can set `exploration.revisit_stall` with `after_millis`, signed `change` values for force, distance or load, and a signed `value`. Once a personally observed stall is old enough, the character can weigh a changed trial against their usual approach and other activities. Trying it still requires reachable apparatus and the character's physical ability.

With `[mechanics].trial_setup_millis`, a chosen experiment takes time. Setup occupies the operator and uses the work exertion rate when elapsed fatigue is enabled. The parts and the person's ability are checked again when setup ends. `prepare-trial APPARATUS OUTPUT FORCE DISTANCE LOAD` starts this activity for a controlled person, and `cancel-trial` ends it. A save made during setup preserves its absolute completion time.

A person can assemble identified parts together in their cargo or a reachable local store. With local walking enabled, people at a store can consider designs from its unassigned parts through personal choice domain `13`. The parts stay in that store. A design cannot mix parts from separate holders.

An optional `mechanics.memories.design.disassemble_broken_value` lets a person consider taking apart an apparatus after experiencing or witnessing a break. The person weighs this value against designs, other activities, and idleness. A controlled person can choose `disassemble APPARATUS` when all parts are within reach. Disassembly keeps the parts in place and releases sound parts for use in different apparatus.

An optional `[digestion]` section sets `capacity` in food portion units, `clearing_units`, `clearing_millis`, and the `discomfort` applied per capacity of excess food. `individual_capacity = { "2" = 8 }` gives person 2 a different capacity. Elapsed digestion reduces stomach contents between meals, and anticipated discomfort can lower a meal's value. An eaten portion fills the stomach only after custody confirms consumption.

Language minds can use `syntax.report = { initiative = 1000, inference = 1000 }` to introduce a holding clause as a report or learn a convention during demonstrations. The speaker can coin the introductory sound from their phonemes. A listener can decline learning, adopt the placement, or choose a different placement with `reverse_on_adoption = true`.

A language topic can set `stocking = { store = 1, good = "grain", support = true }` to express a position on supplying a local store. Entries in `[[local_transport.stocking_interests]]` specify `person`, `store`, `good`, `retain_millis`, and `support_at_least`. A listener remembers how they understood the statements they heard. Each distinct speaker contributes their latest position, and opposition reduces remembered support. Enough support can motivate an existing carrying policy. The person can still prefer another activity or idleness, and the transfer requires real goods and room in the store.

Controlled travelers can use `pause-travel` and `resume-travel` along a regional route. An autonomous traveler with personal rest and resume preferences in domains `21` and `22` can choose to stop and rest during a journey. A pause preserves the traveler's fractional progress while simulation time and their physical needs continue.

A controlled traveler can also choose to return from an expedition during the outbound leg. They finish that physical leg, then can continue the expedition toward home from the place they reached.

An autonomous traveler with `[[expedition_return_reviews]]` compares `return_value` against `continue_value` while outbound. Their own `hunger_weight` and `fatigue_weight` can make turning back more or less appealing. A return decision preserves the current leg and changes the route they plan at the next waypoint.

In `[taking.restitution]`, `recommend` profiles can ask someone they actually meet to return goods from a privately assessed taking. A profile names `person` and `valid_for_millis` and can set either bound on the investigator's own assessment. Each `respond` profile gives a person a signed `value` and optional signed `trust_weight`, `fear_weight`, and `obligation_weight`. A positive combined value can motivate the recipient to try a later transfer from their own custody. The transaction requires available goods and space with the original holder. A controlled respondent can inspect their heard recommendations with `restitution` and choose `restitution pay SPEAKER`.

An optional `[[taking.inquiry_initiatives]]` profile gives a person their own value for asking a particular investigator about a subject and witness. A request requires the person's remembered observation or report and an actual conversation. The investigator can decline or later listen to testimony in a separate encounter. The request's lifetime is elapsed milliseconds. The controlled player can ask through `inquire INVESTIGATOR WITNESS SUBJECT MILLISECONDS`.

`economy-core-exchange.toml` describes personal exchange policies and offers using named goods. Each `[[market.policies]]` entry has a person, `enabled`, `propose`, and `request_help` choices, optional minimum gain and help value, a `values` table keyed by good name, and optional personal influences. `[[market.offers]]` entries name a proposer and recipient and use `give` and `receive` tables keyed by good name. Offers do not reserve the stated goods.

`economy-core-writing.toml` demonstrates a personal text author, a reader, script knowledge, text retention preferences, and physical paper and ink. Writing creates an identified page in the author's custody; reading depends on a person's own script knowledge and possession. Another person independently practices the known script using their own supplies.

`economy-core-written-claim.toml` demonstrates an author writing a deliberately altered food report while retaining the original personal memory.

`economy-core-local-carry.toml` demonstrates a person carrying named goods from regional stock to a local store, with pickup into personal custody before the later delivery.

`economy-core-construction.toml` demonstrates a personal building choice, a named kit, and recoverable material retained in the new site's physical custody.

`economy-core-hauling.toml` demonstrates a personal choice to carry named goods between regions via physical pickup, travel, and delivery.

`economy-core-hauling-request.toml` demonstrates a personal request and a carrier who chooses to act on it; the request does not compel the carrier.

`economy-history-pilot.toml` is a coarse annual demographic experiment with modeled family and animal populations. Its disabled hunger and food scarcity, annual action resolution, founder-only social participation, and missing scientific, organizational, and artificial-selection mechanics make it an exploratory pilot rather than a calibrated civilization.

`economy-generated-world.toml` uses `[worldgen]` in place of authored regions and routes. The same seed produces the same connected map, biome stocks, and climates across worker counts. Route limits are elapsed milliseconds and align with `travel_unit_millis`, which defaults to one millisecond for generated worlds. Each `[[worldgen.biomes]]` entry can set base `stock`, `stock_per_founder`, a `climate` using the scenario's thermal model, and `resources` that a person may gather. Generated resources can renew at a rate measured in elapsed time. A population profile with no region list can start anywhere on the generated map. Initial goods, resources, and climate are part of the physical save.

Biome `wildlife` entries give a species ID and a founding count. The species' physical rules and named loci come from `[fauna]`. The seed determines each founder's individual alleles, and the animals join the ordinary elapsed ecological lifecycle after generation.

`economy-history-pilot-social.toml` uses the same exploratory annual setup but opts into inheriting a parent's personal willingness to meet. Newborns do not inherit their parents' relationships or obligations. Its annual clock, disabled hunger and scarcity, and missing science and institutional history remain major limitations.
