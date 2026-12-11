# Consolidated simulation audit

This document collects the crate, content extensibility, and character autonomy
recommendations sent to the main session. It records verified representative
restoration through the elapsed host. Further variants and earlier
extensibility and autonomy reviews remain reference material. Whole-host
performance work is tracked in the
[mixed simulation scaling plan](../unimplemented/mixed-host-scaling.md).

Use the [feature restoration inventory](../../docs/research/legacy-feature-audit.md) to track
historical feature coverage and the [elapsed-time migration notes](../../docs/research/elapsed-time-migration.md)
to track rates, deadlines, and behavior under different advance sizes. The
[workspace and content notes](../../docs/research/workspace-and-content-followups.md) and
[autonomy notes](../../docs/research/autonomy-followups.md) record earlier reviews. Use the
[implementation plan](../../docs/plan.md) for confirmed design intent.

## Representative behavior coverage

The side review compared historic revision `eba0eb9` with `43b8903e`.
The historic inventory includes 192 early parallel crates and 169 other
crate directories. The counts describe the source tree. Feature coverage
depends on behavior through the normal host.

The December 11 replay covered the craft changes in `f5a833f5`, gift-based
signal learning in `1b9a3553`, waypoint decisions in `d1acb93a`, observed
exchanges and work succession in `f1619c02`, and grounded topics and food
inquiries in `960b89fc`. The checkpoint records below identify the exercised
host paths and measurements recorded at each milestone.

| Behavior | Historical evidence at `eba0eb9` | Current evidence | Status and remaining check |
| --- | --- | --- | --- |
| Inquiry about facts or categories | `game-inquiry/tests/learning.rs`, `a_capable_discoverer_can_explain_a_result_to_someone_unable_to_discover_it` and the comprehension cases. | [Food questions](../../crates/game-economy-cli/tests/stock_questions.rs) cover witnessed stock, false reports, withholding and refusal. [Mechanical testimony](../../crates/game-economy-cli/tests/core_scenario.rs) covers personally reported outcomes. The [personal inquiry scenario](../../crates/game-economy-cli/tests/personal_inquiry.rs) adds questions and claims about observed store temperatures. | **Covered.** The normal host replay verified firsthand store observations, a deliberately misstated answer, and different personal choices about retaining it, with a reload and one and six workers. Additional observation domains are an extension. |
| Reflection prompted by an unexplained contrast | `game-inquiry/tests/learning.rs`, `unrelated_single_experiences_do_not_make_reflection_compete_with_everyday_work`, and `game-reasoning/tests/behavior.rs`, `contextual_discovery_needs_attention_and_preserves_its_conditions`. | [Mechanical trial and reflection host](../../crates/game-economy/src/core_interval/host/mechanics/inquiry.rs) compares remembered trials and publishes forecasts. [Personal inquiry](../../crates/game-knowledge/src/inquiry/mod.rs) compares firsthand measurements or categories with a personally valued discrepancy. | **Covered.** Two actual store visits prompted a question when the person valued the contrast. Another version of the person chose silence. The replay agreed across workers and elapsed subdivisions. |
| Seek a remembered work by an interpretable title | `game-literacy/tests/records.rs`, `a_known_page_secretly_moved_to_another_pack_is_not_remotely_readable`, and `game-search/tests/search.rs`, `searches_visit_only_remembered_roads_and_replay_without_revealing_remote_positions`. | [Personal written works](../../crates/game-economy-cli/tests/personal_written_works.rs) and [written editions](../../crates/game-economy-cli/tests/written_editions.rs) cover choosing and consulting physical works. [Remembered title selection](../../crates/game-economy-cli/tests/remembered_work_title.rs) chooses from physical copies using a personally interpretable title. | **Covered.** The reader saw the title in an elapsed encounter, remembered it, and copied the work after receiving the original. They left the unrelated work alone, including when a different owner still held the desired original. Removing the title preference made the same reader copy the other work. Events and saved states agreed across one and six workers, irregular advances, and reloads. |
| Plan from a desired product through a missing component | `game-craft-planning/tests/journal.rs` and `game-livelihoods/tests/behavior.rs`, `a_person_gathers_and_crafts_a_chain_using_actual_time_and_supplies`. | The [bounded input planner](../../crates/game-goals/src/planning.rs) and [craft inquiry scenario](../../crates/game-economy-cli/tests/craft_inquiry.rs) connect a missing component, advice or a physical manual, and subsequent work. | **Covered.** The seven-case normal-host test passed with `f5a833f5` craft source, comparing one worker with four workers, uneven subdivisions and checkpoint reload. Peer advice led to burning lime and making mortar. The manual led to the same physical work. A known alternate recipe consumed barley and made flour. Refusal, unavailable or unreadable text, and reconsideration changed the resulting work or preserved stock. |
| Ongoing delivery, commitment or trip loses priority to another action | `game-livelihoods/tests/behavior.rs`, `cancellation_loses_paid_inputs_without_awarding_achievement`, and `game-missions/tests/behavior.rs`, `a_party_returns_to_a_world_that_continued_running`. | [Paused regional travel](../../crates/game-economy-cli/tests/paused_regional_travel.rs) covers a traveler choosing rest or resumption in flight and choosing to return as hunger rises. [Core interval tests](../../crates/game-economy/tests/core_interval.rs) exercise paused ordinary work. The [courier scenario](../../crates/game-economy-cli/tests/expedition_delivery_priority.rs) lets a courier compare a reachable handoff with eating. | **Covered.** After reaching the destination, different preferences led the courier to eat first or deliver first. The replay verified actual custody, both choices, and equivalent results across worker counts and reload. |
| Linked commitments across several people | `game-agreements/tests/behavior.rs`, `acceptance_and_default_do_not_teleport_payment`, and the multi-party lifecycle documented by that owner. | [Personal lending](../../crates/game-economy-cli/tests/personal_lending.rs) covers independent borrower and lender choices, defaults, and claim transfers. [Personal work requests](../../crates/game-economy-cli/tests/personal_work_requests.rs) shows four people weighing separate offers around work. [Related promises](../../crates/game-economy-cli/tests/related_promises.rs) lets a received payment change an independent promise decision. | **Covered.** In the three-person replay, an actual receipt motivated the next payment. Different preferences led the same person to pay independently or hold their goods. Outcomes agreed across workers and reload. |
| Consult a remembered precedent in a later dispute | `game-justice/tests/behavior.rs`, `different_personal_standards_can_produce_opposite_judgments_of_identical_evidence`, and `game-parallel-practices/tests/behavior.rs`, `personal_precedents_generalize_to_new_combinations_using_individual_weights`. | The [complaint tests](../../crates/game-economy-taking/tests/complaints.rs) show the assessor's own earlier case changing a later assessment at one and four workers. The [elapsed host](../../crates/game-economy/src/core_interval/host/taking.rs) carries earlier assessments into the same complaint owner. The [judgment scenario](../../content/scenarios/economy-judgment.toml) enables a personal weight. | **Covered.** The [composed case](../../crates/game-economy-cli/tests/personal_restitution.rs) recorded two actual takings, both noticed and reported by the victim. The second assessment changed from 6 to −6 when the assessor weighted their own remembered ruling. The result survived reload and equivalent outcomes at one and six workers. |
| Lasting cooperation through defection or leadership succession | `game-agreements/tests/behavior.rs`, `acceptance_and_default_do_not_teleport_payment`, and historic `game-history-society` observation. | [Network histories](../../crates/game-economy-cli/examples/history_support/networks.rs) test persistence across partial turnover. [Crew discovery](../../crates/game-economy-cli/tests/crew_discovery.rs) exercises continuing work after one helper leaves. [Elapsed succession](../../crates/game-economy-cli/tests/elapsed_succession.rs) exercises actual takeover of unfinished work. The inspector can name the outgoing and incoming worker from a timed receipt. | **Covered** for recurring cooperation through a departure and for a work takeover. The normal host verified elapsed succession at one and six workers, and the narrative test attributed the outgoing and incoming workers. A larger leadership transition remains an additional variant. |
| Coin a spoken form for a personally inferred need | `game-syntax/tests/learning.rs` covers individually acquired language from observed evidence. | [Need language](../../crates/game-economy-cli/tests/need_language.rs) verifies a signal can become a personally inferred need and motivate coining across elapsed encounters. | **Covered** for this scenario. Broader personal topic defaults remain a separate change. |
| Learn and transmit a construction across three generations | `game-syntax/tests/biological_transmission.rs`, `newborns_inherit_capacities_but_three_biological_generations_transmit_constructions_only_through_contact`. | [Personal language tests](../../crates/game-language/tests/learning.rs) exercise construction adoption. The [newborn vocabulary fixture](../../crates/game-economy-cli/tests/generational_language.rs) passed through the host with a listener who later speaks the learned word. [Language inheritance](../../crates/game-economy-cli/tests/language_inheritance.rs) adds an authored genetic contribution and a composed three-generation construction with a no-contact comparison. | **Covered.** A named inherited trait contributed to learning inclination. A parent and grandchild began with empty vocabularies. Each adopted the observed word order through contact, while a grandchild without contact retained no construction. Save and worker comparisons passed. |
| Foster, separate, and become independent with age-dependent capacity | `game-campaign/tests/behavior.rs` exercises Foster in separated care and Independent, and `game-campaign/tests/support/voluntary_care.rs` exercises independent living. | [Elapsed dependent care](../../crates/game-economy-cli/tests/elapsed_dependent_care.rs) shows a non-parent acting on their own interpretation and a child recognizing an unrelated caregiver. [Work capability](../../crates/game-work-capability/tests/behavior.rs) covers physical growth. | **Covered.** The composed case verified real food from an unrelated caregiver, growing familiarity, and a later choice to feed oneself. It exercised the child's change in capacity and care eligibility, with matching outcomes after reload and across worker counts. Geography and the history of long-lived households remain additional variants. |
| Withdraw, split and rejoin an expedition in progress | `game-missions/tests/behavior.rs`, `a_party_returns_to_a_world_that_continued_running`. | [Paused regional travel](../../crates/game-economy-cli/tests/paused_regional_travel.rs), [waypoint rendezvous](../../crates/game-economy-cli/tests/expedition_rendezvous.rs). | **Covered.** The normal host verified a party departing together, splitting by personal choice at a waypoint and later admitting a joint departure, with one and six workers, uneven advances and a reload. |

## Additional variants

- Investigating several distinct unknown inputs during one craft effort.
- Following a durable recurring group through more than one leadership change.
- Looking for a remembered title beyond personally accessible copies.

## Verified restoration checkpoints

- The grouped build matching `5f493d38` passed all 55 host cases in one run.
  Three benchmarks were excluded from that count. The remembered-title and
  foster cases passed alongside precedent, linked promises, courier choices,
  three-generation language, waypoint reunion, and the seven-case craft
  inquiry test. The year-184 minute checkpoint again produced the same 839
  events and saved-state and stream fingerprints across all five worker pools.
- The 20,000-record mixed checkpoint replay advanced two simulated hours at
  one minute per advance. Three interleaved repetitions at 1, 2, 4, 6, and 8
  workers matched all 173 events, stream fingerprint `f12b34533bca585c`, and
  saved-state fingerprint `3a51b23d735a6070`. Median wall times were 10.92,
  6.91, 5.79, 5.53, and 5.80 s. The six-worker peak was 1.97×. The run used
  the post-fatigue source manifest from `runs/scaling/20261210/`. The history
  run and other host activity continued during the comparison.
- The isolated year-184 baseline and batched builds matched the same 839
  events and fingerprints. Their two-worker median wall times were 3.64 and
  3.35 s. At eight workers, the three repetitions recorded 1,318 and 149 ms
  of fatigue work and 238 and 50 ms of physiology forecasting. The full
  replay at eight workers took 6.73 and 5.97 s, respectively.
- The post-batching year-184 replay produced the same 839 events and identical
  stream and checkpoint fingerprints as the earlier capture on all five
  worker counts. Across three repetitions, eight-worker fatigue time fell from
  847 to 153 ms and physiology forecasting from 103 to 52 ms. The total median
  at 1, 2, 4, 6, and 8 workers was 3.37, 3.66, 5.21, 5.53, and 6.24 s. Median
  process CPU time rose from 2.86 s on one worker to 8.67 s at eight. Decisions
  and settlement dominate the small world's remaining overhead. The larger
  checkpoint replay measures a world with 20,000 records.
- The post-batching grouped host run passed 53 of 55 exercised cases. The
  standalone validation passed 58 tests across goals, private knowledge,
  agreements, signal learning, care, work capability, and expeditions. Six
  owner timing fixtures and three host timing fixtures were deliberately skipped
  in these counts. The two corrected host fixtures subsequently passed with
  the same production libraries. The care fixture normalizes Windows line
  endings. The writing fixture reads the elapsed encounter receipt and gives
  the reader a free decision window by offsetting the social cadence.


- Elapsed fatigue now walks sorted personal state once per actor block for
  forecast and progress. Small batches avoid splitting. Ordered private
  outputs are published after the block calculations. At six workers, two
  interleaved owner comparisons measured 0.264 to 0.028 ms and 0.317 to
  0.100 ms for 418 records. The 180,000-record comparison measured 29.62 to
  7.90 ms and 69.87 to 25.04 ms across the same two shared-machine captures.
  All compared saved states and physical exhaustion outcomes agreed. The
  mixed host replay confirmed the fatigue improvement at the year-184 save.


- The December 11 grouped host replay ran 35 cases beyond two ignored timing
  fixtures. 34 passed, covering craft inquiry, waypoint reunion, newborn
  vocabulary, an observed work takeover, reciprocal exchange history, delayed
  signal interpretation, and food inquiries in the integrated minute world.
  The new precedent case failed to find a witness account and was corrected
  to make the affected person attentive. The revised case passed in the later
  grouped run and is recorded above.
- The frozen year-184 mixed checkpoint replay used 12 simulated hours divided
  into minute advances. Three interleaved repetitions returned the same
  839 events and matching checkpoint and event fingerprints at 1, 2, 4, 6,
  and 8 workers. Median wall times were 2.76, 3.35, 3.83, 3.76, and 3.70 s.
  This small world had 418 retained people records and 92 living people.
  Settlement and decisions dominated one worker, while fatigue progression
  and deadline preparation took more time at higher counts on this run.
  Measurement artifacts are under `runs/scaling/20261210/` and include the
  source and save hashes and per-phase times. This run establishes determinism
  through the host and measures a small mixed world under shared machine load.

- With 200,000 independent investigators, the craft choice and publication
  stage produced identical ordered events and investigation state at one, two,
  four, and six workers. Seven interleaved samples gave median times of
  31.21, 18.98, 11.76, and 9.91 ms. This isolates the decision owner and
  excludes host scheduling, custody, and competition for an adviser.

The architecture review found that the earlier 20,000-record world benefited
from more workers, while the small history replay spent more time preparing
the same small batches. The next replay records both process CPU time and wall
time. If the larger replay exposes a settlement limit, measure proposal
preparation, physical arbitration, and publication separately. Compare loads
with disjoint custody endpoints and loads with one shared endpoint. Record the
size of each connected conflict group to distinguish locally ordered work from
coordination that could run independently. Keep deadline and activity indexes
proportional to relevant people where source and replay evidence supports it.

- In the language owner, 32 participants in a world with 150,000 retained
  vocabularies produced identical events and final state using either the
  whole opening or a participant-only projection. The one-worker median
  fell from 55.95 ms to 0.097 ms. The projected path also preserved order
  when a participant had no previous vocabulary. This benchmark covers
  the language owner.

- Small batches of exchange offers read spendable balances for the
  participants and preserve the original carrying-capacity limit. For
  32 people among 150,000 inventories, the one-worker median fell from
  29.03 ms for a full view to 0.46 ms. The selected rows, exact expiry
  filtering and carrying limit agreed across tested worker counts.

- Independent reciprocal exchanges settle together in parallel over exclusive
  custody pairs. They preserve dated batches, apply simultaneous carrying
  limits, and publish both legs or neither. Shared endpoints use the general
  arbiter. Its custody and receipts agreed exactly with the new planner in a
  fixture of 25,000 exchanges. From one to six workers, median preparation
  ranged from 84 to 133 ms on the new path and 345 to 647 ms on the general
  path on the loaded host. The measurements do not establish near-linear
  scaling. Ordered custody changes publish expiry edits by index shard in
  one pass, and the market consumes its staged acceptance records without
  materializing movement receipts it has already reconciled.

- A borrower can compare acceptable loan offers using personal resale
  estimates for both the goods received and the goods promised. In the
  composed test, a completed exchange made the borrower choose timber.
  The same person chose grain when they ignored resale or their observation
  grew stale. One and six workers produced identical saved states across
  uneven advances and reloads.

- A person can ask a conversational partner about food in a region. The
  partner can answer later, decline aloud, or stay silent. They can also
  misreport what they remember. Accepted answers retain their observation's
  original witness and time. The composed test checks all three choices,
  a false answer, and the effect of incompatible words. Its events and
  saved state agreed across uneven advances on one and six workers.

- In the combined minute scenario, person 57 first traded timber to
  person 58 and later chose to buy timber from person 59. The archive
  recorded three sessions with spoken quotations. One-minute advances on
  four workers and ten-minute advances on one worker produced identical
  checkpoints after 48 simulated hours.

- Reaching adulthood preserves the person's existing meal inclination.
  An authored newborn can consider meals or decline the opportunity even
  when care is available. Both inclinations survive adulthood and reloads
  across uneven advances on one and six workers. A small batch of deaths
  updates the affected people directly.

- A character can choose to quote someone else's statement about supplying a
  store. The listener must interpret the name, statement, and report marker
  from their own vocabulary. A separately heard later statement can settle
  one remembered quotation. The listener's own relationship preferences
  determine their response. In the 16,384-listener fixture, remembering and
  comparing the quotations took 12.84 ms on one worker and 4.30 ms on six
  workers, with identical discrepancies.

- Social observations read a stock-only physical view. With 150,000
  personal inventories and 64 regional stocks, the median projection
  on one worker fell from 23.94 ms to 0.014 ms. The observed stock rows
  were identical at every tested worker count.

- Characters can value a good for resale based on counterparties who accepted
  it in their own trades. Each remembers up to 64 counterparties per good.
  Portability, expected shelf life, and the age of the evidence affect the
  estimate. In a fixture with 32,768 simultaneous bilateral exchanges,
  publishing 65,536 private observations took 15.47, 9.34, 6.31, and 4.61 ms
  on one, two, four, and six workers. The saved evidence agreed exactly.

- Repayment publication updates the touched contracts and live deadlines
  after custody approves the physical transfer. One repayment in a ledger
  of 150,000 contracts took 0.059 ms on one worker, compared with 21.36 ms
  to copy the ledger and rebuild its index. The outcomes and the next
  deadline agreed across one, two, four, and six workers.
- In a fixture with 32,768 completed swaps, publishing personal trade
  conventions took 156, 93, 64, and 52 ms on one, two, four, and six
  workers. All workers produced the same 65,536 personal records.

- People can choose to eat portions physically present at a store they
  can reach. A shared portion is consumed once, even when several people
  choose it. A person can decline or eat from their own pack. The history
  records the actual source, and the controlled player can choose a store
  meal without an automatic preference.
- A creditor can sell an outstanding claim for actual goods. A purchaser
  can accept the price before the borrower acknowledges a new recipient.
  The borrower remains free to refuse or fail to repay. In the six-hour
  minute scenario, person 56's first loan was redirected to person 54.
  One-minute advances on four workers and ten-minute advances on one worker
  produced identical saved state.

- People can form their own trade units after repeating a real exchange.
  Another person in the same trade may remember the quantity without using
  it as a unit. A speaker can explain a quantity, and the listener can
  adopt, adapt, or disregard the claim according to their own preferences.
  Exact replays verified the observations after reloads and across worker
  counts. An unfunded exchange creates no observation.

- The elapsed host puts directed relationship records in order when it loads
  them and reuses that order for subsequent lookups. With sixteen reads in
  150,000 retained relationships, the one-worker median fell from 4.37 ms to
  0.0038 ms. The result matched both the public lookup on reordered data and
  ordinary lookups across worker counts.

- A hungry person can choose a known road to look for food when their
  remembered food sources offer too little. The person weighs the duration,
  hunger, and their own willingness to explore. The choice does not use the
  destination's actual stock. An empty store can prompt a local walk back to
  stock before the person takes the road. Scouts use their actual load and
  injury at departure. The replay matches across workers and advances and
  confirms that a scout can arrive, acquire food, and eat.
- In the minute world, a character placed two real timber units in a cache
  and another paid four barley units to fund a separate promise. The mixed
  round now retains cache review alongside personally ranked carrying. In
  a single-region benchmark with 6,000 people and 2,000 successful caches,
  one-to-six-worker time fell from 59 to 31 ms with identical outcomes.

- A person can leave surplus in a finite ground cache beside the local
  stock. Their preference sets the amount of space they want and the food
  portions to keep. A person may decline, and a cache that cannot free the
  requested space receives nothing. The same cache is accessible on return
  and retains its actual lots across saves. One- and six-worker replays
  agree across different elapsed advance sizes.

- A person can offer a real loan in exchange for a future promise. The
  borrower acts on the heard offer and their own situation. Custody arbitration
  has to transfer the full principal before the promise opens. People can
  withdraw, decline, misstate what they can lend, repay, or let the promise
  default. A blocked transfer leaves both balances unchanged. The focused
  replay matches outcomes across saved advances and worker counts. In an
  8,192-offer fixture, one-to-six-worker time went from 125 to 42 ms for
  independent borrowers and 84 to 27 ms for a single borrower sorting offers.
  One new deadline was indexed in 0.0044 ms against 150,000 retained contracts,
  compared with 2.71 ms to rebuild the index on one worker.

- The historian traces recurring cooperation from delivered construction
  materials, completed stages, and departures after invitations, alongside
  crew work, deliveries, and gifts. It excludes empty transfers and people
  who receive an invitation and stay behind.
- Road travel can take longer when a character leaves with a heavy load or
  an injury. The recorded pace survives reloads and caller advance sizes.
  Advancing 16 journeys among 150,000 people took 3.68 ms before sparse
  progression and 0.0075 ms afterward on one worker.

- Elapsed thermal strain can increase fatigue before temperature causes
  injury. In the composed scenario, one person chooses shelter and stays
  comfortable. The other accumulates the same fatigue and fraction across
  separate physical quanta, caller advances, reloads, and worker counts.
- An empty birth placement avoids checking the order of every person and
  journey. In a quiet placement benchmark with 150,000 people, the former
  3.55 ms pass on one worker falls below one microsecond.
- Physical settlement reads ordered nutrient reserves directly and publishes
  separate person and nutrient rows in a single pass. In a 150,000-person
  fixture with full reserves, average preparation went from 74.2 to 44.7 ms
  on one worker and from 18.8 to 10.6 ms on six. The benchmark also exercised
  sparse and unsorted reserve input.
- Regional settlement looks up travelers directly when few people are on
  the road. Settling 16 journeys in a 150,000-person fixture took 5.06 ms
  before and 0.006 ms afterward on one worker.
- History groups JSON writes before passing them to the compressor and
  avoids rebuilding unchanged wildlife observations. A replay of 240 actual
  archive records produced byte-identical decompressed data. Compression and
  serialization together took 81–100 ms with buffering and 398–552 ms
  before buffering in that replay.
- Physiology deadline forecasting uses the earliest known physical event to
  bound its work. It skips exact starvation dates when even uninterrupted
  exposure could not be fatal that soon, and keeps events at the cutoff.
  In one-hour matched profiles, the forecast on one worker fell from 801 to
  599 ms for 20,000 people and from 196 to 155 ms for 5,100 people sharing
  stock. The state and ordered event fingerprints matched at every worker
  count. The 48-hour minute world retained its exact earlier checkpoint and
  matched event and decision counts across worker counts and advance sizes.
- The integrated minute scenario now exercises adjustable geometry and
  weighted advice. A 48-hour replay retained a listener's heard proposal and
  two physically adjusted parts. Its checkpoint and event and decision counts
  matched across one-minute and ten-minute advances on four and one workers.

- World generation can lay out a connected map, sample authored biomes, set
  local climates, and seed physical stocks in proportion to the people who
  actually start in each region. Generated renewable patches use the ordinary
  gathering action and elapsed renewal. Tests compare one and six workers,
  reload the generated world, and gather from a real patch. Habitat settings
  also seed living animals with individual genomes using authored species.
  The replay checks biome populations, distinct genomes, and the first
  ecological age advance after reloading.
- A person can use their own assessment of a disputed transfer to recommend
  restitution in a conversation. The respondent can later choose to move
  their own goods, with their own preferences and feelings as motives. The
  tests cover an independent refusal, an unavailable quantity, a controlled
  payment, and matching results after saving and changing worker counts.
- An individual can ask someone they meet to investigate a taking that they
  remember or heard about. The investigator chooses whether to answer and can
  hear the witness in a later encounter within the same physical interval.
  The tests compare irregular advances and worker counts and cover a choice
  to stay silent as well as an individual who lacks a remembered account.
- Experiments can occupy elapsed setup time before applying force. The
  operator can stop before the deadline, including by choosing to rest during
  a personal review. The parts have to be reachable when the trial ends, and
  a saved setup has the same completion time on reload. Actual trials on the
  same machine use the mechanical contest rules. A 20,000-person benchmark
  with independent trials reached 2.83× at six workers with identical state.
- Social encounters read the original population and publish health changes
  only for affected people. In a 50,000-person replay with the same state
  fingerprints, median encounter time without disease fell from 162 to 131 ms
  on one worker and from 45 to 40 ms on six. With disease it fell from 241 to
  201 ms on one worker and from 69 to 62 ms on six.
- Mechanical experiments update retained observations in place. A sparse
  batch visits only the participants' records. With 20,000 independent
  experiments and retained memories, median time fell from 72.7 to 55.7 ms on
  one worker and from 18.4 to 15.6 ms on six. A single experiment among 50,000
  apparatus completed in 0.176 ms on one worker.
- Disease contact checks can read just the people in the contact batch and
  the current cases. The contact replay gives the same infection and exposure
  times when 500 uninvolved people are added. Already sorted disease inputs
  are borrowed during preparation.
- A traveler can choose to return before reaching the expedition destination.
  The current physical leg finishes before the traveler can take a route home.
  Autonomous travelers can reconsider at their personal review, using their
  own valuations of hunger and fatigue. Tests cover continuing and returning,
  a save between the decision and the next arrival, and multiple worker counts.
- Expedition participants can choose individual ration reserves and replenish
  from local stocks or a known store. The tests cover a scarce stock, an
  unprovisioned companion, a physical store journey, eating on the road,
  save/load, and matching expedition receipts on one and six workers.
  Starting with 20,000 travelers, packing ran 3.59× faster on six workers
  across regional stocks and 3.38× faster with one contested stockpile.
  Each workload produced identical events and snapshots on one, two,
  four, and six workers.
- People can express support or opposition to stocking a local store. A
  listener can remember how they understood the words and use distinct,
  recent statements as a reason to carry real goods. The tests cover private
  reception, voluntary refusal, elapsed memory, and two willing carriers
  competing for space. The archive separates statements from physical moves.
- Travelers can pause movement and retain their fractional position through
  settlement and reload. People with rest preferences can decide to stop and
  later resume during a regional journey. Tests cover both controlled and
  autonomous pauses and compare irregular advances across worker counts.
- Immediate action checks use the physical deadlines shared with the full
  scheduler. Checks for a pending event skip forecasting future physiology.
  The one-meal benchmark among 50,000 people produced the same checkpoint
  fingerprint at 0.69 ms on one worker, compared with 11.79 ms after sparse
  meal publication and 14.51 ms before those changes.

- Speakers can coin a sound and choose where to put a report introduction
  around a holding clause. Listeners interpret the reporter and the inner
  clause using their own words and construction. Tests cover a listener who
  needs two distinct demonstrations, one who chooses a different placement,
  one who declines to learn, and save and resume with irregular advances.

- Missing mechanical parts interrupt their own transmission paths. A trial
  still requires the actor to reach both its input and its chosen output.
  Tests cover a missing intermediate link, a usable neighboring branch, and
  returning the same physical part without changing the design.
- The narrative archive tracks the physical clock and skips settlement records
  with empty observed fields. The first 1,500 lines sampled from the minute
  archive contained 35,952 such rows and about 4 MB of boundary payload. A
  focused test checks that a settlement finishing a job is still recorded.

- Stomach contents clear in elapsed time without a scheduled system pass.
  People with the same hunger can choose differently when they anticipate
  different discomfort. Only accepted meals add contents. Meal drafts update
  the people who ate, and nutrient intake updates those who gained reserves.
  The minute scenario with digestion enabled produced byte-identical
  48-hour checkpoints and 62 ordered observed event batches when comparing
  minute advances on four workers with ten-minute advances on one worker.
  Sixty people had recorded intake in the final state.
  The 20,000-person mixed workload took 14.79 seconds on one worker and
  5.22 seconds on six for two simulated hours at minute resolution. The
  5,100-person shared-stock workload took 3.56 and 1.76 seconds. Each workload
  produced matching states and ordered event streams on one, two, four, six,
  and eight workers. These are development-build timings on a shared machine.
  With one identified meal in a world of 50,000 people, the focused benchmark
  went from 14.51 ms to 11.79 ms on one worker and from 4.19 ms to 3.14 ms on
  six. The before and after checkpoints had identical fingerprints.

- People can choose to disassemble a reachable apparatus. The whole design
  and earlier observations survive save and resume. The sound components are
  available for later assemblies, while broken components stay in custody
  as material. A person can prefer recovering parts after seeing a break or
  can leave the machine in place. Tests exercise both motives, a visitor
  outside reach, reuse of exact items after reload, and competing requests.

- Mechanical assembly tracks physical part ownership in the mechanics owner.
  Assembly prepares only its additions, and contention marks losing bids on
  the actors involved. Personal trials find machines through reachable items.
  In the development benchmark, one assembly among 50,000 existing machines
  took about 0.44 ms on one worker versus about 38 ms previously. A batch of
  100,000 independent assemblies took 340 ms on one worker and 177 ms on six,
  compared with 538 ms and 266 ms previously. The new run produced identical
  apparatus state across worker counts.

- Work inclinations use the elapsed decision instant as the randomness key.
  The focused test compares a person who chooses through the general
  activity chooser with one who uses ordinary work planning. Both wait and
  then start at the same decision after changing the physical settlement
  interval, worker count, caller partitions, and save boundary.

- Ongoing helpers can keep or leave a crew on their personal decision clock.
  A physical settlement preserves their assignment and actual contribution.
  A voluntary departure ends just that person's help. Real practice can change
  the future rate without changing the recorded earlier effort. The tests
  cover a continuing and a departing helper on the same job, a saved
  assignment, and identical job progress under two settlement intervals.
  A helper can weigh affection, fear, and obligation as separate reasons to
  stay. The focused pressure case starts with fear, continues while the helper
  feels obligated, and ends when both motives are gone.

- Production rechecks scope authored policies, goal-derived policies, and
  learned recipes to the people whose choices need validation. Focused tests
  cover competing work and carrying, a goal that needs a physical workshop,
  and exact saved intentions across worker counts.

- Selected planting, harvest, irrigation, and soil amendment rechecks prepare
  options for the people whose choices need validation. Cultivation builds
  regional field groups and proposal buffers from eligible actors. The
  100,000-person cultivation discovery measurement produced identical
  options across one, two, four, and six workers. It reached 3.45× at six
  workers in a development build.

- A character can reconsider a stalled mechanical trial after an elapsed
  wait. They can try changed conditions or choose another activity according
  to their own judgment. The test exercises both decisions across worker
  counts, save boundaries, and settlement intervals. A separate test produces
  an identified tool through ordinary work, transfers that exact item into
  personal custody, and uses it as the physical part in a new apparatus.

- An authored elapsed vacancy can retain an unfinished job at a workshop until
  its own deadline. Before expiry a person can choose to take it over. Otherwise
  the slot is released at the elapsed instant and reserved materials enter the
  physical return queue. The test crosses a settlement boundary and changes
  worker counts and advance partitions without moving the expiry.
  Two people who compete for one vacancy also receive the same result at the
  same elapsed instant under different physical settlement intervals.

- Crew discovery considers active jobs in the relevant region and recipe. A
  second review of just-opened jobs looks them up by identity. The focused
  test gives a helper forty older jobs and checks that a new opening can still
  be noticed and accepted under that person's own fear response. Results
  match across one and six workers.
- Mechanical, construction, maintenance, and carrying validation recheck
  selected people against current physical prerequisites. Goal-directed carrying
  also skips people with valid direct carrying plans. Empty selections skip
  candidate rebuilding. Some other owners still rebuild opportunities for an
  entire domain during validation.
- With the additional work and expedition preferences enabled, the minute
  scenario produced identical checkpoint bytes and 62 ordered observed event
  batches after 48 hours, using one-minute advances with four workers and
  ten-minute advances with one worker. The projected physiology and saved
  interval tests also passed.
  Revision `6ac6d211` repeated this result with the field and mechanics
  changes enabled. A separate replay changed physical settlement from one
  minute to ten minutes while keeping the one-minute caller advances. Its
  62 ordered event batches and its world state matched after excluding the
  settlement counters and their recorded dates. The comparison preserved
  the exact values of large numeric identities.
  A replay on revision `6aea9941` also matched the full checkpoint bytes and
  62 ordered event batches using ten-minute caller advances on one worker.

- Ordinary work, assistance, and takeover of unfinished jobs use recipe-specific
  physical capabilities when that owner is enabled. A younger but stronger individual can perform work
  that a weaker adult cannot do. Carrying limits belong to individual custody
  holders. The same load can be denied for one person and accepted for another.
- Workers can pause without spending their reserved inputs or losing progress.
  A paused worker can resume by choice, stay idle, or leave. A caregiver can
  choose a break to make a visit. A paused lead releases helpers and preserves
  their recorded contributions. Tests exercise player and autonomous choices,
  exact custody and work rate, saved breaks, and different caller partitions
  and worker counts.

- A trip invitation can mention a return rendezvous. Each recipient can choose
  the outbound and return appointments separately and use their own minimum
  group size and maximum wait. Tests compare a single advance with irregular
  advances, restored state, and different worker counts.
- A caregiver can compare a visit with their personally stated value for
  continuing a current job. The test uses the same child and job and changes
  only the caregiver’s value. When the caregiver leaves to make the visit,
  the physical job returns unused material at settlement. Narrative history
  records the choice with its caregiver and job.
- Name learning at meetings looks up the actual encountered relationship
  directly in the sorted relationship state. The lookup preserves existing
  recall and avoids materializing a second copy of the entire relationship graph.

- Ordinary resource taking in the integrated scenario uses a review interval
  measured in elapsed hours. A person can attempt a transfer at the next eligible
  decision. The target can notice and resist, and a successful transfer still
  requires physical custody and capacity. Tests compare differing physical
  intervals, worker counts, and restored saves. The integrated one-minute
  preflight recorded the same target resisting at 12 and 24 simulated hours.

- Yearly history follows work and transfer networks through partial turnover
  when consecutive observed cohorts share a strict mutual majority. An even
  split leaves separate observed histories. The report derives its groups from
  recurring physical cooperation and records founding and last membership.

- A three-word holding phrase can include a place known to the speaker.
  Two distinguishable demonstrations can lead the listener to adopt its
  placement, reverse it, or leave it unlearned. Interpretation uses the
  listener's own sound associations and order. Tests compare saved utterances
  and learned placements across worker counts and advance partitions.

- A character can copy a work from a page they physically hold or rephrase it
  using their own associations and remembered explanations. Either choice
  consumes real materials and identifies its source in the artifact and
  history. A saved individual inscription that specifies a previous glyph
  lapses if the person has since changed their mapping. Another writer's
  selected inscription can still proceed.

- A character can tell someone about a store they visited, including giving a
  misleading temperature. The listener judges the claim and can remember it
  separately from a visit. A trusted, inaccurate report motivates a walk in
  the composed test. Physical temperature governs whether the person leaves
  their food when they reach the store.

- At an encounter a learner can ask for a specific recipe and pass on
  unsolicited instruction. The prospective teacher can decline or help
  voluntarily or under personally felt pressure. An answered question records
  an actual lesson and can make the relevant work available at the next choice.

- A failed physical sowing can change the planter's own value for that exact
  seed batch. The test gives two planters opposed interpretations of the
  same failure. One switches to a reachable batch and plants at the next
  decision. The other tries the preferred batch again. This uses observed
  transaction outcomes and never looks up hidden genetic traits for the
  decision.

- Selected meals recheck the exact actor, remembered hunger, intended
  source, and physical portion. The physical owner still arbitrates
  contenders for shared food. A saved meal becomes stale if the actor's
  hunger changes before execution, while another selected meal can proceed.

- An inscription competes with other activities when the author has the
  selected surface, pigment, and enough capacity after consuming the materials.
  The focused test gives two authors the same preferences and different
  materials. One writes while the other eats. After the first uses their ink,
  they can also choose a meal. The outcome survives repartitioning, save and
  resume, and a change in worker count.
- Personal aspirations use elapsed time in the integrated scenario. Each
  author supplies a duration unit, and people reconsider at their own decision
  opportunity once their review is due. Fulfillment from actual work uses the
  completion instant. The elapsed test compares irregular advances, different
  physical intervals and worker counts, and saved decision state.
- The integrated scenario credits skill practice at authored elapsed
  deadlines. Actual work counts before a job completes. Physical settlements,
  advance sizes, and save boundaries leave the timing of practice unchanged.

- Writing practice, authored reports, and authored texts can set elapsed
  retry delays after a failed attempt to use materials. Supplying paper and
  ink during the delay leaves the retry in place, and each writer can act at
  their next opportunity. Tests compare different physical quanta, worker
  counts, partitions, and a checkpoint during the wait.
- Authored climates model heat, cold, and rain on elapsed exposure dates.
  Core temperature changes gradually, wetness persists, and clothing can
  worsen heat. People can weigh shelter and choose among garments they
  carry. A named inherited trait can change physical tolerance. The archive
  dates thermal injuries, and the composed tests cover worker count,
  physical settlement size, saved moisture, and coincident boundaries. A hearth
  burns a character's carried fuel and changes conditions only for occupants
  of its room until its elapsed expiration. Characters individually decide
  when to pay for fuel. Contested rooms spend just one fuel allocation.
  An identified garment can lose insulation and rain protection through
  elapsed wear. Its condition stays with it when traded or gifted. Repair
  uses the person's carried material and is a personal choice. Tests cover
  rain, selective use, ownership changes, material exhaustion, reload, and
  matching results on one and six workers.
- People can react differently to the same encounter. Their own directed
  affinity, trust, fear, obligation, and response to pressure can contribute to
  stress or satisfaction. Elapsed recovery has no observation cadence, and
  an authored personal choice can account for the expected reaction before
  meeting. Tests cover a refusal, opposite reactions to pressure, and a
  reload between the meeting and recovery.
- Local food pickup weighs the meal portions a person can already eat from
  their belongings. A composed scenario gives two hungry people identical
  food and access. One eats and the other chooses to build a reserve. Both
  choices survive changes to elapsed advances, worker counts, and save/load.
- Watering can compete with meals and other personal choices. A crop needs
  room for water and a reachable supply before that option is offered.
  Shared fields and stocks still arbitrate only actual attempts. The composed
  test shows two people prioritize the same opportunities differently and both
  can eat after the water is used.
- A cultivation request lapses at its own elapsed deadline between field
  reviews. The test retains a pending request through checkpoint reload and
  checks the expiry receipt both inside and at a physical boundary.
- Local walking can compete with meals for the same person's time. A chosen
  trip uses its actual route duration, and restoring a save during the late
  review preserves a departure that the person already chose in that round.
- Personal meetings, language, signals, written explanations, and recipe
  lessons can share an elapsed encounter opportunity. History records the
  actual times. Irregular advances, save/reload, and different settlement
  intervals and worker counts are covered by composed tests.
- Individuals can refuse ordinary meetings according to their own directed
  feelings. Opposite weights can lead two versions of a character to make
  opposite choices in the same encounter. Fear or felt obligation can
  still motivate a refused approach to turn into a pressured meeting.
  Actor claims allow only one physical slot per participant in a round.
- Physical storage projects shelf life from the local ambient calendar or a
  holder's explicit temperature. Exact age survives movement and season
  changes. Preparations can mature in custody and stock can spoil before a
  same-time use. Carriers can weigh reachable temperatures and decide
  whether to retain their goods. The composed scenario checks that people
  can choose opposite temperatures, that competing deposits respect one
  cellar's capacity, and that an accepted deposit changes actual shelf life.
  A chosen build can create cooled storage after actual materials are spent.
  A new store has its own capacity and elapsed walking routes. If the site
  is demolished or collapses during a tactical engagement, the store keeps
  its contents and switches to ambient conditions at that instant. Tests
  cover competing builders, reach, stored food age, and both destruction paths.
  A builder can remember the design of their own cellar, weigh the cooling
  against the elapsed walk, and reconsider whether to deposit after arrival.
  Different preferences led two builders to choose differently. The builder
  who reached a demolished cellar instead kept their food. A visitor can
  ignore local storage conditions or remember the observed temperature for
  a personal duration. The observation can inform a later choice to return.
  The deposit still depends on physical conditions at arrival. Sharing store
  reports can influence another person's travel and storage choices.
- Mechanical designs use actual identified parts. Each character can rank
  alternative input components or a branched design. The mechanical owner
  computes force and travel in physical connection order and records which
  parts break. A character can mount an apparatus in a reachable workshop.
  Other people can then choose to test those same physical parts after reaching
  it. Simultaneous trials arbitrate per apparatus, use the actual decision
  instant, and publish only changed apparatus. Broader parts selection and
  learning remain open.
- Designs can route force through successive parts or split it across
  branches. Authored motion types govern which parts can connect. A person
  can rebuild a design they personally tested or chose to watch, using other
  identified objects. The archive dates the assembly and identifies the
  source design.
- A person can operate a real apparatus to convert carried material into
  an ingredient. Tests cover contested access, stalls, short travel, and
  ordinary work that uses the resulting paper. The minute history scenario
  recorded the processing stroke at simulated hour two.
- Successful construction, site repair, demolition, collapse, and recovery
  add attributed events to the narrative for that site. Construction and
  repair receipts use their actual simulated instants.
- Demolition and recovery use the personal activity chooser. People can
  decline either action. For simultaneous attempts, one person can remove a
  site and transaction admission prevents recovery of the same debris twice.
- A person can spend an elapsed interval reflecting on their own retained
  trials. Comparing load outcomes holds measured apparatus, output, input
  force, and input travel constant. Results are provisional and contradictory
  evidence stays visible. Interrupted reflection produces no finding. A
  character can weigh their own provisional forecast when choosing a trial.
- People can give their own signed value to a completed care visit or
  a newly reached finding. The appraisal changes deprivation according to
  that person's preference. A missed visit or interrupted investigation
  produces no completion for the prospective actor.
- People can discover active local crews by recipe and independently weigh
  trust and affinity toward their leads, or accept out of fear or obligation.
  Tests cover a changed preference for the same work, a refusal when fear
  subsides, worksite capacity, and equivalent results with one or six workers.
  A new job can prompt another choice from nearby people who had remained idle.
  Tests cover both initial admission and the later choice to keep helping.
- When speaking about a remembered person, characters can express approval,
  disapproval, or deliberate misrepresentation with their own sounds. A
  listener's private vocabulary can change what they hear. Trust and a signed
  personal reaction determine whether a spoken judgment changes their affinity.
- Actual childhood meetings can create personal familiarity with a peer.
  Recognition can be one-way, and the same remembered peer can affect adult
  attraction in either direction through the person's preferences.
- Each traveler can make a separate appointment for the return trip. The visit
  deadline opens their personal wait, and common departures depend on actual
  route admission. Tests include a late companion and changing the physical
  quantum from 701 to 3,001 milliseconds.
- Wildlife selects local mates through personal attraction and inherited
  desire. An authored inherited flexibility can give different animals
  different selectivity within one species. The earlier elapsed history lost
  its grazer population after hunting removed six founders. The last two
  mutually compatible pairs found in the annual checkpoints shared one male.
  The remaining animals died without enough offspring to replace them.
  With elapsed hunting, each person's attempts follow their decision clock.
  A successful kill requires room for the actual yield, and the archive
  records the hunter and the elapsed time.
- Feed offers use the person's decision time and actual carried stock.
  A competing hunt cannot also claim an animal selected for feeding in
  that round. A renewable yield can grow on the elapsed wildlife cycle
  and stay available after an animal refuses handling or the collector's
  cargo cannot accept it. The archive records accepted feed and collections.
  Person and animal can interpret an approach differently. Elapsed contact
  records both an acceptance and a subsequent refusal, with independent signed
  feelings. A simultaneous hunt cannot claim the same encounter.
- Wild stands support heritable plant strains, viable seed banks, finite
  adult capacity, and local habitat selection without human activity.
  Competing local variants and physical seed withdrawals are tested
  across worker counts, elapsed partitions, and save/reload.
- Directed pollen corridors let ripe crops contribute actual parent
  lineages across regions. Candidate fields reuse regional pollen pools.
  The elapsed growth test records offspring with an allele from the
  linked region and compares save/reload, partitions, and worker counts.
- Conditional aid and work practices arise through individual proposals and
  responses. History preserves attributed proposals, claimed readiness,
  beliefs, and outward adoption with or without approval. Aid discussions
  and choices to give can run on personal decision times. Two otherwise
  identical transfers count as separate observations, and the archive dates
  accepted transfers. An adopted practice still leaves later physical
  transfers to individual choice and available custody. A donor with no
  food can report readiness, and the test confirms the claim carries no
  food transfer. Conditional work terms can emerge from actually observed
  completions and transfers. Elapsed requests connect chosen work to the
  relevant terms. The proposer can reconsider giving after the work and
  the worker can interpret what they actually received.
- Ordinary food requests can expire between personal choices, including
  when a prospective giver lacks supplies. Requesters can choose another
  acquaintance at a later review. The direct giving test records requests,
  expiry, accepted transfers, and the recipient's remembered helper.
- A worker compares the requests they can respond to at their own location.
  Hunger can increase or decrease the appeal of work for different people.
  The same physical capability requirements apply to requested and
  self-directed work. An unfulfilled offer can still motivate a worker.
  Ordinary work requests can expire at an elapsed deadline even if the
  recipient is away or chooses to ignore them. The archive retains expiry.
- Hauling requests and retry waits can use authored durations, and an
  empty trip changes a carrier's retry time only after departure. The
  elapsed case records expiry between personal decisions and shows two
  carriers make different choices under the same physical conditions.
- Voluntary gathering can publish at the personal decision instant. The
  gathered yield enters physical custody before later decisions. The node
  owner arbitrates competing requests and charges only accepted transfers.
  A composed test covers renewal, competing gatherers, exact receipts, and
  save/resume across worker counts and physical settlement intervals.
- Authored regions can register only the stock endpoints they support.
  The sparse demonstration loads 334 goods across three regions with two
  stock containers. A stockless region still supports travel and local
  observations. A missing input holder rejects only the affected start.
  Finished output remains in job custody when its destination is absent.
- A save remembers the source pack identities, versions, dependencies, and
  conversion settings for its object and recipe catalogs. Additional packs
  can be loaded through the command line after resuming a save. The update
  checks existing compiled definitions before publishing, preserves live
  work and custody, and creates no stock endpoints. A test crafts an
  actual newly loaded item and checks rejection of changed old definitions.
- People with a cultivation choice profile can plant or harvest on their
  decision clock when the crop owner uses elapsed growth. Shared-field
  competition, actual seed-batch withdrawal, offspring custody, and the
  freedom to decline are covered across save/reload and worker counts.
- Fallow soil recovers from actual elapsed time. A soil treatment only adds
  fertility when its material leaves physical custody. The player's action
  and ordinary personal choices are exercised across worker counts and
  different physical intervals.
- Watering draws from reachable stock and arbitrates by field on the decision
  clock. Ordinary cultivation and requests have an independent elapsed
  review. An individual can refuse a request. The review still records the
  refusal when it consumes no material. Focused tests cover exact review
  times, conservation, saved rounds, and different worker counts.
- Private lexicons support remembered acquaintances. A speaker can name
  someone from their own experience. A listener needs their own grounding
  and can decline or adapt the form. Annual reports count the living people
  who share exact spoken or written forms and show competing forms. A
  one-year integrated archive records adoption, adaptation, and explanations
  that did not result in an immediate adoption.
  Speakers can weigh a namesake's personal significance against exact
  and similar known names. One added, missing, or changed phoneme qualifies
  as similar. Directed affection can outweigh the speaker's confusion cost.
- Speakers can coin a particle from their own phonemes to mark the holder or
  object in a phrase. Two distinct demonstrations can lead a listener to
  adopt or reinterpret the marker. A listener with a learned marker can
  understand its role independently of ordinary word order. Archived events
  distinguish a particle spoken from a mapping actually adopted.
- Works can consist of several of a person's own marked forms on an
  identified object. A person can choose among authored surfaces, including
  paper, incised clay, and charcoal on bark. Creation consumes only the
  chosen materials and can fail atomically. Readers keep the work's material
  identity and interpret the marks through their own sound and meaning
  associations. Characters can choose authorship over a competing creative
  activity, and the archive records completed works and surface IDs.
- Authored pastime catalogs provide song composition, instrument practice,
  and material-based painting. Characters can take up or stop an activity.
  Completion is dated by elapsed time and people can assign it different
  meaning. Completed practice can carry across activities using the same
  authored skill, with signed personal effects on subsequent interest.
  Tests cover materials, instruments, interruption, and deterministic
  decisions for 4,096 individual participants.
- Performers can choose whether to share a pastime. Listeners can compare
  an active performance with their own leisure preferences, join partway
  through, or leave. Elapsed attention belongs to one person and one local
  performance. Walking away breaks continuity even if they return before
  the ending. Hearing receipts give the actual listening duration when
  known, and memory can change later interest in the activity. Worker
  determinism covers 4,096 listeners both in one venue and in separate
  venues. Musicians can now compose and replay phrases within their own
  instrumental palette. Sustained listeners may adopt the same phrase, vary it,
  or disregard it. The musical-phrases fixture follows one performed phrase
  through all three choices and its later replay, with matching behavior across
  worker counts, time partitions, and save boundaries. The main history includes
  optional musical preferences and its archive can narrate transmission.
- Bounded private episodes come from actual meetings and completed creative
  activities. Attention and memory length can differ across people. Recall
  fades by elapsed time and precise dates can become uncertain. Explicit
  reflection and sufficient chosen rest can reinforce accessibility. Tests
  compare save/reload, irregular time partitions, and independent and
  concentrated observations at different worker counts.
- Reading and joining a reserved crew can compete with other personal
  choices. An individual can decline to help even with free crew space.
  Crew capacity is applied after choices. An accepted helper contributes
  only their actual elapsed effort.
- Players can assemble actual carried parts and choose mechanical trials. The
  host rejects missing parts and excessive force. History identifies lead
  workers and helpers from accepted crew starts.
- Agreements can use elapsed deadlines and retry periods. A person can
  offer goods they do not hold, refuse terms, or explicitly withdraw.
  Delivery still needs physical custody and can occur at the last valid
  millisecond. Expiration changes the agreement without moving goods. The
  recipient can change their trust using their own view of fulfillment or
  default. Recipients with opposite responses make different choices after
  the same outcome. Elapsed decision rounds consider only open agreements.
  A debtor can condition delivery on their own hunger. Personal fear or
  obligation may still motivate them. History dates accepted transfers and
  identifies the actual participants, goods, and quantity.
- An individual can set their own hunger limit for proposing or accepting
  promises. In the same situation, another individual can negotiate
  willingly or under pressure. Recipients can value the stated quantity
  and their directed affinity differently. Explicit refusals carry an
  elapsed date in the archive. Negotiation changes no physical custody.
- The archive can identify when at least two of the same helpers joined a
  different lead most often in consecutive years. It uses accepted crew
  starts and excludes people whose most frequent lead was tied.
- Stock observations carry their elapsed dates. Hearing a report and using
  it for a chosen action can refresh memory without changing the original
  evidence date. Authored retention, search retry, and acceptable report age
  can be measured in milliseconds. A focused test checks expiration after
  an actual meeting across different physical intervals and save/reload.
- Two people inspecting the same stock can count different goods or count
  in different group sizes. Statements retain the scope and precision of the
  original observation. A composed test checks that a third person can
  accept that partial count with its original evidence still attached.
- Food seekers can weigh their own remembered amounts, route estimates,
  testimony, and the option of staying. At an intermediate region they
  can compare the next leg with newly observed supplies. A composed
  scenario gives four people the same reports and observes a long trip,
  a short trip, a decision to stay, and a decision to stop midway.
- Elapsed incapacity receipts identify the physical effect that reduced
  a person's remaining health to zero. The archive dates and attributes
  those receipts and preserves uncertainty when reading older histories.
  Existing starvation, illness, natural death, and deprivation tests
  compare exact deadlines, and the history test checks personal attribution.
- A target's active defense follows their explicit personal response.
  Unspecified, prevented, and deliberately passive reactions can wait.
  Physical protection remains effective according to actual equipment.
- On the elapsed family clock either participant can seek a mating
  encounter. The other participant evaluates it independently, and a
  separately chosen partnership can form or end at its review instant.
  An authored diploid locus can influence individual courtship desire.
  Inherited variants survive saves, and annual history measures allele
  values among living characters.
- A named inherited trait can supply physical work vigor. Two people of
  the same age with the same supplies can make the same work request
  and differ in whether their bodies can carry it out. The feature uses
  actual recipe requirements and reserves inputs only for admitted work.
- Wildlife species can bind named loci to their courtship and climate
  responses. Tests cover exposure deaths, offspring inheriting real parental
  alleles, worker-count invariance, and the elapsed host across saves. The
  archive tracks each species separately and dates the first checkpoint
  with no living members after a recorded population.
- After an actual visit, children can independently gain or lose affinity
  and trust, feel fear, or feel no obligation toward the identified
  caregiver. A missed visit can affect developmental outlook without
  attributing the absence to a specific person.
- An empirical investigator can value expected motion, stall, or uncertainty
  differently when choosing a trial. Expedition invitations can offer a
  rendezvous alongside the trip. The recipient can choose whether to accept
  the trip or wait for company.
- Annual histories follow the calendar even when the annual checkpoint falls
  inside a physical interval. The resumed state matches the uninterrupted
  run when the caller partitions time differently and changes worker count.
- Two 31-day histories with minute-sized advances and one and six workers
  produced byte-identical checkpoint state. The same experiment still needs
  timed measurements under controlled CPU load and on larger mixed worlds.
- In the 5,100-person minute observation test, deferred physiology staged
  10,200 vital rows versus 306,000 with dense progress. Exact single-person
  observations gave the same count. Saved state and 21 ordered receipts agree
  across one through eight workers. Whole-simulation scaling under mixed,
  sustained workloads remains open.

- The integrated scenario defaults to one-minute physical settlement and can
  accept larger caller advances. Two-hour mixed and concentrated experiments
  used 5,100 people at 1, 2, 4, 6, and 8 workers and produced the same state
  and event hashes. The mixed two-region run reached 1.94 times the one-worker
  throughput at six workers. The concentrated-meal run with direct meal
  revalidation reached 2.01 times at six, with the same hashes as its control.
  These development-profile timings ran under competing machine load.
  A separate two-day run of the integrated language and writing revision
  produced identical saves and 62 identical retained events using one-minute
  advances with six workers and ten-minute advances with one worker.
  The later revision 9c73083b reached 2.03 times at six workers for the
  5,100-person two-region case and 2.06 times at six for the shared-stock
  case. A 20,000-person mixed run reached 3.09 times at eight workers.
  Each workload produced identical state and ordered event hashes across
  all five worker counts.

- The 300-year integrated history on revision d783554c is running with
  one-minute physical settlement and retains annual checkpoints. It reported
  five starvation deaths in year one. An earlier integrated revision reported
  ten. An isolated 60-day comparison from a shared day-36 checkpoint recorded
  56 survivors with acquaintance food sharing and 52 without it.
  The same 300-year run reached 60 living people and 14 living animals by
  year four. The year-four report followed a 20-person cooperation network
  through year four and counted 59 links recurring across the final two years.
  By year eight it recorded 66 living people, 15 living animals, 13 human
  births, and seven human deaths from starvation. The extended narrative
  dates a site built by person 3 and that person's measured load findings.
  Year nine ended with 67 living people after one birth and no deaths.

- A separate 300-year history on revision `8ba04327` reached year seven
  with 66 living people, twelve births, and six starvation deaths. Six
  grazers and eight browsers remained alive. One observed network of recurring
  deliveries, gifts, or crew work continued from year one through year seven
  with partial membership turnover. Person 3 recorded 621 mechanical
  trials before their inquiry stopped after a stall. The first annual
  checkpoint retains an original component in their custody, records another
  at a construction site, and contains no custody record for the third.

- The workspace library suite and focused minute-engine integration tests on
  revision 7d8683c9 recorded 392 passes and no failures. The individual
  technique tests cover explicit recipe requirements, lessons, and borrowed
  instructions during an invocation.

- The full workspace suite on revision f6f68c01 recorded 1,084 passes, 111
  ignored tests, and no failures.

- The full workspace suite on `c74e9277` recorded 1,107 passes, 111
  ignored tests, and no failures across 348 test binaries and doc-test
  suites.

- An integration run on `6aea9941` passed 169 tests, including 146 composed
  scenarios. Elapsed work, agency, engineering, and cultivation cases passed
  together. Strict Clippy passed for the affected host and CLI targets.

## Working constraints

- Restore missing high-level features through the elapsed host and its normal
  simulation, player and history entry points. Track unsupported authored
  options alongside feature coverage.
- Separate what an actor perceives and chooses from what a physical owner can
  execute. Physical force, scarce supplies, fatigue, illness, and other
  involuntary consequences can constrain choices. Standing plans can express a
  choice, with the ability to reconsider as circumstances change.
- Cooperation can come from affection, fear, obligation, or other motives.
  Approaches and force can be unwanted. A promise creates a record, and its
  participants can break it. Offices, employment, payroll, institutions, and
  other collective patterns emerge from individual actions and recognition.
- Author content in data. Keep typed requests, events, and validation with their
  feature owners, and keep hot simulation state compact. Evaluate bounded
  alternatives concurrently from immutable views. Resolve only real conflicts
  through the owners of the contended resource, with stable ordering where needed.

## Workspace consolidation

The earlier dependency pass found 103 packages reachable through the CLI's
declared normal or optional path dependencies. It found no obvious orphan on
that basis. These 11 changes are candidates for moving code into a clear owner.
The suggested module names are illustrative.

| Current crate | Candidate owner |
| --- | --- |
| `game-skill-model` | `game-skills::model` |
| `game-opinions-model` | `game-opinions::model` |
| `game-missions-model` | `game-missions::model` |
| `game-tactical-map` | `game-tactics::map` |
| `game-matching` | `game-families::matching` |
| `game-social-pressure` | `game-social::pressure` |
| `game-conflict-receipts` | `game-conflict-packed` |
| `game-production-output` | `game-production` |
| `game-lot-work` | `game-lot-runtime` |
| `game-economy-read` | A read/view module in `game-economy` |
| `game-content-import` and `game-skill-catalog` | One content compiler, with separate modules for their responsibilities |

Recheck current dependency edges and public consumers before each move. Keep
genuinely shared production, lot, and family models separate where they prevent
cycles, and retain independent feature owners, typed APIs, receipts, tests, and
performance characteristics. Crate count is a diagnostic, not a target.
Keep the [feature ownership index](../../docs/design/feature-ownership.md) current as
boundaries change.

One execution path handles elapsed simulation, player actions, and history.
The host now handles personal expedition invitations, independently revisable
departure plans, sourcing, collapsing structures, local tactical reinforcement,
guardian bodies, past-life memories and practiced work rates, and unattended
succession. Travelers can choose to wait for companions before their first
leg, split or rejoin at a waypoint, or arrange to return together. They can
depart after their own deadline. An invitation can report an appointment.
The recipient can take up the trip and independently decide whether to wait
for company. Larger formations and learning about appointments by other
social routes are additional variants.
The removed runner remains available in Git history.

The interval host loads site demolition, recovery, and construction for a
person's active recipe goal. The goal kit planner can identify missing inputs
for construction. Profiled demolition and salvage compete with other personal
opportunities. Narrative reports attribute completed construction and recovered
material. Opt-in blueprints can begin as unfinished projects with physical
material custody. People choose separately whether to propose, contribute, and
perform labor. Labor can be interrupted, saved, and resumed by another person.
Only a completed site provides capacity and storage. A cleared project leaves
its deposits available for salvage. Tests cover independent contributions,
partial work, blocked completion, and matching elapsed replays across workers. A 48-hour integrated replay produced the same checkpoint and five attributed project receipts from one-minute advances on four workers and ten-minute advances on one. Two people each deposited one timber unit, then person 6 completed the workbench after 150 simulated minutes of labor. In the independent 20,000-project replay, one, two, four, and six workers took 923, 640, 412, and 354 ms respectively, with identical events and checkpoints. The concentrated replay had 20,000 people competing to contribute to one project. It completed one build with identical receipts and checkpoints and took 775 ms on one worker and 216 ms on six.

Construction publishes accepted sites and their maintenance and storage rows without copying existing facilities. On the shared machine, the 20,000-person construction benchmark kept its checkpoint fingerprint and moved from 356 to 347 ms on one worker and from 121 to 127 ms on six. One builder among 50,000 existing sites took 4.5 ms on one worker and 2.6 ms on six, with equal checkpoints. Adding and removing one empty holder at the end of 150,000 existing holders now uses their existing order. In a 21-iteration native replay, the one-worker medians went from 9.4 ms to 2 μs for addition and from 15.4 ms to 2 μs for retirement. Both builds ended at revision 42 with all 150,000 original holders.

Local searches for a personal crafting goal can use exact elapsed retry
and expiry times. An expiry ends only the search and a walking leg still
motivated by it. A standing visit preference can continue the same leg.
The test compares different physical quanta, irregular advances, checkpoint
reloads, and worker counts.
Work goals can back off after an unsuccessful start. Their optional duration
counts from the blocked attempt, with the next review on the person's
decision clock. Production, supply planning, and requests use the same
readiness.

## Content extensibility

| Area | Follow-up and acceptance example |
| --- | --- |
| Content identity and compatibility | Namespaced objects and recipes accept stable runtime IDs. The loader validates pack versions and dependencies and rejects duplicate identities. Saves with manifests accept compatible object and recipe additions. Additional content owners still need compatible overlay rules. |
| Import and storage | The [catalog importer](../../crates/game-content-import/src/lib.rs) preserves authored capacities independently of recipe size. Explicit regional storage stays sparse as catalog goods are added. Older regions without explicit storage still use the scenario capacity for each good. Migrate more representative worlds and exercise additional transfer and production paths with sparse storage. |
| Quantities and lot identity | Optional authored good footprints distinguish occupied capacity units from inventory quantities. Carrying, storage, stock contention, work reservations, and spoilage use the same physical rule. The weighted tests cover mixed goods, identified items, self-funded swaps, expiry, rollback, save validation, and deterministic concentration. Joint mass and volume constraints and individually identified perishable goods remain open. |
| Production, knowledge, and work | Workshop recipes support several outputs or byproducts. Multiple recipes per character, specific recipe teaching, and practice across creative activities have interval slices. Extend choice and practice across work, and keep exact recipe knowledge distinct from skill and personal preferences. |
| Reach and apparatus | People can assemble and operate equipment using identified parts that remain together in a reachable workshop. Assembly choices use a bounded set of available parts prepared for each visited store. Regional colocation remains the coarse default without local walking. Broaden design generation beyond the first compatible component mapping. Preserve identity, wear, breakage, loads, and separate judgments about claims, permission, and cooperation. |
| Nutrition, diets, and crops | Content packs can add named nutrients with stable identities and authored reserve capacities, metabolism, and deficiency thresholds. An actual consumed portion credits the matching reserve immediately. The folate scenario checks that a refused meal creates no reserve, and verifies decay and physical deficiency across elapsed advances, settlement, and saves. Crops may yield several physical goods in one harvest. Long-straw grain yields both grain and straw, which can be woven into a mat. A denied output leaves the field ripe and produces nothing. The history records accepted bundles. Further dietary preferences and seed selection remain open. |
| Genetics and expressive traits | Human families and wildlife support named diploid loci, with bindings for courtship desire, physical work vigor, and wildlife hardiness. Broaden expression to other abilities and developmental outcomes. Keep inheritance, mutation, and selection reproducible and retain compact storage and provenance. |
| Time and system registration | Use explicit units and distinguish simulated time, the caller's advance size, physical deadlines, and decision cadence. Follow the [elapsed-time notes](../../docs/research/elapsed-time-migration.md) for save compatibility and hazard clocks. Reduce central enumerations and fixed-width domain masks where they make independent owner additions costly. Keep typed, batched owner boundaries and use efficient declared schedules or dispatch where useful. |

## Autonomy follow-ups

| Area | Behavior to review and intended direction |
| --- | --- |
| Scheduler and ongoing work | Reading, starting to help, watering, soil amendment, profiled gifts, and profiled meetings have personal-choice paths. Available local activities can take precedence over an offered meeting or gift according to each person's preferences. Ordinary jobs can be paused, resumed, left, or kept. Ongoing helpers can keep or end their own contribution at an elapsed review. Extend activity comparisons to other voluntary deliveries and longer activities. Prior commitments can be motives, and an interruption can have setup and material costs. |
| Rest and capability | Rest, resumption, negotiation, and promised delivery support personal choices, and elapsed fatigue and exhaustion are physical effects in the integrated path. Workers with personal continuation and meal preferences can eat carried food without losing a job or its reserved inputs. The optional work-capability owner checks actual strength in ordinary work and help. Authored residents and cohorts can carry different loads. Other activity gates and richer comparisons while occupied remain open. |
| Meetings and pressure | Bounded contact candidates use personal, directed affinity, with optional refusal thresholds and a separate pressure response. Profiled characters rank an offered partner against idleness and coincident local opportunities using domain and partner preferences. Fear or felt obligation can change their ranking when responding to personal pressure. Broaden deliberate approaches and choices about departures. Preserve incidental contact, refusal, compliance under pressure, and physical coercion. |
| Teaching and language | Personal choice profiles can independently decline or rank practice lessons during encounters. Extend this to competition with other activities, comprehension, and incidental learning. Preserve exact recipe knowledge separately. Keep phoneme mappings and written marks personal and revisable, with choices about whether to explain, adopt, or modify them. |
| Interpretation and relationships | Ordinary and pressured encounters support signed trust and affinity responses by person and directed relationship. People can ask acquaintances for food, and prospective donors can keep different reserves or part with them under their own pressure preferences. Promise outcomes and help have shared fallbacks and personal and directed overrides. Extend signed and neutral interpretation to more actions, preserving the ability to enjoy harm, feel no obligation, distrust a helpful person, and help from affection, fear, or obligation. |
| Family and learned inclinations | Either participant can initiate a subjective mating opportunity using inherited desire. Each person weighs their own feelings and circumstances. A match can occur outside a partnership. Legacy automatic pairing still uses pedigree exclusions. Personal childhood familiarity comes from actual meetings with peers or visits from caregivers. Signed preferences can change adult choices in opposite directions. Other ways of learning family relationships remain open. Review the single reciprocal partner field and the feature policies copied from a parent, retaining genetic dispositions while allowing experience and upbringing to change behavior. |
| Dependent care | Directed personal preferences let parents and non-parents choose care based on affinity, fear, felt obligation, and hunger. A recent, personally interpreted signal can also motivate a visit and a real food transfer to a child with no prior care relationship. The receipt attributes the sound and the caregiver's interpretation. Visits, food transfers, and neglect can run on independent elapsed deadlines. Each child can develop a different disposition to feeling obligated from the care they experience. An optional personal work value lets a caregiver compare the visit with continuing their current job. They can leave the job or keep it paused for a later choice. Broader casual discovery and comparisons beyond work remain open. |
| Trade and agreements | Recipients rank physically feasible offers using their own values and social incentives before arbitration. Personal incentives can assign signed weights to affinity, fear, trust, and obligation. Expand bounded known counterparties and decisions based on perceived feasibility. Refusal and withdrawal are available. An actor can claim to have goods or make a promise without verified custody. Actual settlement requires the goods and respects capacity and conservation. |
| Observation and testimony | A remembered food estimate can remain private. A person can choose to share it or respond to their own pressure threshold. They may deliberately misstate a quantity for an individual listener. The receiver can apply their own trust policy. Records preserve the witness, observation time, counting scope, and immediate speaker. Extend comparable perception and evidence to other resources and physical situations. |
| Meals, search, and travel | The personal choice round ranks foods, profiled local walks, and profiled food-seeking departures. Optional on-site meals let people choose accessible stock portions that their cargo cannot fit. Food seekers can weigh personal evidence and reconsider at waypoints. Extend activity competition to other regional motives and exposure risks. Older meal and search policies still have shared defaults. Keep physical progress, route closures, and observations of failures. |
| Purpose | Signed appraisals can interpret completed work and the outcomes of individual choice domains. Deprivation and its physical effects support an elapsed clock. Expand receipt coverage to care, discoveries, and social activities as those move into personal evaluation. Add appraisal development through experience. |
| Animals | Keep individual handling, affinity, restraint, and escape responses. Animal mate selection uses inherited desire, individual preferences, and circumstances. Age, hunger, grazing, and births can follow a separate elapsed ecological cadence. Model physical separation within regions. Preserve ecological pressure, conception, and inheritance. |
| Expeditions, campaign, and tactical reactions | During migration, replace general sociability as the proxy for joining a mission with each participant's mission-specific judgment. Preserve choices to coordinate, split, stop, stay, or return. Keep authored guardian loyalty, supernatural sensing, and player reincarnation mechanics. Make pursuing, mentoring, judging readiness, and responding to requests individual actions. Player lineage does not confer political authority. Review default tactical defense on being targeted as an active decision, while preserving physical defenses, surrender, and withdrawal. |

Source entry points for rechecking these behaviors include the
[interval scheduler](../../crates/game-economy/src/core_interval/host/scheduler.rs),
[rest and fatigue](../../crates/game-economy/src/core_interval/host/fatigue.rs),
[social pairing](../../crates/game-social/src/lib.rs),
[skills](../../crates/game-skills/src/automatic.rs),
[opinions](../../crates/game-opinions/src/lib.rs),
[family phases](../../crates/game-families/src/phase.rs),
[dependent care](../../crates/game-dependent-care/src/lib.rs),
[trade selection](../../crates/game-market-auto/src/lib.rs),
[reporting and memory](../../crates/game-knowledge/src/lib.rs),
[food search](../../crates/game-economy/src/food_search.rs),
[purpose](../../crates/game-economy/src/core_interval/host/purpose.rs),
[fauna](../../crates/game-fauna/src/lib.rs),
[expeditions](../../crates/game-economy-expeditions/src/lib.rs),
[guardians](../../crates/game-economy-campaign/src/embodied.rs), and
[tactical confrontation](../../crates/game-economy-combat/src/confrontation.rs).

## Integration and evidence

1. Migrate by feature slice. Follow the path from authored data through the
   normal host and player/history surface to saved state. Compare with the
   historical feature inventory before removing a runner or owner.
2. Exercise decisions where two individuals in the same circumstances choose
   differently. Include a preferred later offer, an unrelated caregiver,
   opting out of a specific expedition, a recipient refusing an explanation,
   and a character finding purpose outside production. Include a refusal, a
   pressure-motivated action, and a physically prevented action.
3. Check rollback, conservation, save/resume, and deterministic state and event
   ordering across worker counts. For elapsed owners, compare one advance with
   irregular partitions of the same duration, including deadlines and a save
   between them. Test compatibility with older saves where a migration is
   supported.
4. Measure representative mixed worlds as well as independent and concentrated
   workloads. Keep proposals and transient buffers bounded, partition by actual
   contention, and avoid all-pairs searches or shared mutation in actor loops.
   Prefer near-linear scaling in the parallel work and report the remaining
   serial costs or noisy measurements. Keep numeric kernels separable where
   that helps optional future acceleration. With revision `8ba04327`, two simulated
   hours in one-minute advances preserved identical state and event digests at
   one, two, four, six, and eight workers. The mixed 20,000-person workload
   reached 2.28× at eight workers. The 5,100-person shared-stock workload
   peaked at 1.58× at six workers. Revision `07e961d6` preserved identical state
   and event digests within each of those workloads as well. Its development
   build reached 2.90× at eight workers for the mixed world and 2.05× at six
   for the shared stock. Timings were measured on a loaded host. The
   simulation and development profiles have different compiler settings.
   A later development run on `01c33316` peaked at 2.05× for the mixed and
   2.03× for the concentrated 5,100-person case, both at six workers. The
   exact saved state and ordered events agreed across worker counts again.
   On 2,304 people organized across 48 localities, sparse crew settlement
   preserved the state and event hashes of `01c33316` across one through
   eight workers. The follow-up peaked at 1.92× at six workers in that
   workload. The list of continuing assignments survived physical
   settlement without copying the crew owner's rules and preferences.
   Revision `6ac6d211` again preserved exact state and event digests at
   one, two, four, six, and eight workers in all three workloads. The
   20,000-person mixed case reached 2.93× at eight workers. At six workers
   the 5,100-person mixed and concentrated cases reached 1.97× and 2.07×.
5. Keep the long-running milestone integrated. Run a representative scenario
   with the available features and suitable tick granularity before interpreting
   centuries of output. Stream causal events for narrative histories of people,
   leadership, collective patterns, discovery, and ecological change. Attribute
   observations and claims and preserve uncertainty in the historical view.

