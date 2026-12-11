# Long-running world history

The intended long-run use includes advancing a world for centuries, for example 300 simulated years, and examining how its people and living populations change. An exploratory runner now streams selected events and annual snapshots for a data-defined calendar, including a 300-year monthly scenario. It can inspect individuals, observed encounters, populations, and genetic samples; it does not yet provide a calibrated or complete civilization history. Do not infer a scenario’s calendar from a benchmark.

Use an output name ending in `.ndjson.gz` to compress an archive. The runner
finishes a gzip member at the end of each simulated year and writes annual
checkpoints as ordinary JSON. `inspect_history` reads both formats and can
report through a completed year while the run continues. To read a resumed
run as a single history, pass the opening archive followed by each continuation
in chronological order. The inspector checks that each new archive opens from
the exact saved state of the preceding archive. It reads the earlier archive
through that shared checkpoint.

```text
inspect_history summary world.ndjson.gz --continue resumed.ndjson.gz --narrative
```

The archive can recover a completed annual checkpoint when its separate JSON
file is missing. The inspector writes the saved state to standard output,
ready to use with `history --resume`.

```text
inspect_history checkpoint resumed.ndjson.gz 182 > recovered-year-182.json
```

A short scaling replay can start from the same annual save at every worker
count. Each repetition rotates the order of worker counts. The tool compares
final state and event fingerprints and reports total simulation times. A
build with the `profile` feature and `LEGACY_PROFILE` enabled also reports
phase timings.

```text
elapsed_scaling --checkpoint world.year-184.json 12 3
```

## Current limitations

The interval host supports physical confinement, local walking, subjective mating, individual expeditions, tactical rounds, and corporeal campaigns. Scheduled captures, releases, demolition, salvage, trips, encounters, and succession have elapsed timestamps in history. Tactical reinforcements and structural damage can change active play. Coordinating expeditions across multiple travelers remains open. The history runner records selected events and annual snapshots, including mechanical experiments and identifiable cultivated seed cohorts. Political and organizational histories still require analysis of the evidence. Scenario settings for conception, care, climate, and resource renewal are exploratory.

## People and collective patterns

Preserve searchable histories for individuals, including their actions, relationships, experiences, skills, changing circumstances, family links, and deaths where those facts are modeled. Support following an individual over time and finding people who became influential, without requiring the simulation to designate them as notable in advance.

Identify leaders, organizations, corporations, political formations, and civilizations as interpretations of persistent patterns in autonomous people, interactions, shared practices, and material activity. Their membership, boundaries, names, and periods may be uncertain or disputed. These descriptions must not confer authority, create automatic employment or payroll, bind agreements, or require cooperation to be consensual. People may follow, cooperate, resist, deceive, or change their behavior for their own reasons. Expose the underlying observations and the criteria used for a historical interpretation.

## Knowledge, technology, and living populations

Track modeled observations, claims, discoveries, skills, and practices as they are created, communicated, learned, revised, forgotten, or used. Support histories of scientific and technological change when mechanisms for discovery, testing, transmission, and application exist; a newly named concept alone is not evidence of progress. Historical views should distinguish a claim from a verified outcome and show whose knowledge changed.

Track ancestry, inherited traits, births, survival, and reproduction for people and other modeled organisms. Where character choices affect breeding or selection, record the relevant decisions and outcomes separately from differential survival and reproduction without those choices. Report population-level changes alongside individual lineages, and avoid inferring causation from trait frequencies alone.

## Storage and performance

Keep simulation state needed for decisions separate from an append-oriented historical record and derived indexes. Store durable, time-stamped causal events and periodic snapshots outside hot actor loops; build timelines and population summaries in parallel or incrementally. Avoid retaining every routine update in active memory indefinitely. Long-term storage, summaries, and interpretations must not change character decisions or invent authoritative institutions.

Before treating a centuries-long run as representative, define its initial conditions, calendar, scale, observation rules, and seed; record versioned content and configuration. Test save/resume, replay or equivalent reproducibility, bounded active memory, growing-history storage, and realistic throughput over long durations. Include mixed economic, social, demographic, ecological, and conflict workloads rather than extrapolating from isolated short benchmarks.
