# Mixed simulation scaling

The elapsed host reproduced identical events and checkpoints at one, two,
four, six, and eight workers. A 20,000-record mixed opening advanced two
simulated hours at one minute per advance on December 11, 2026. Speedup peaked
at 1.97× with six workers across three interleaved runs on the shared machine.
The small year-184 history
checkpoint has 92 living people among 418 retained records and is primarily a
replay check. Both runs used the post-fatigue source manifest in
`runs/scaling/20261210/`. The large replay produced 173 events, state
`3a51b23d735a6070`, and stream `f12b34533bca585c` at all worker counts.

The family settlement owner now reuses the delivery calendar on quiet
boundaries and clears only partnerships affected by death. A paired replay
of the 20,000-record opening compared this change with `55992d8c`. It
matched the complete family state, delivery deadlines, and deaths at all
five worker counts. The median owner step went from 10.57 to 9.12 ms on one
worker and from 7.67 to 6.37 ms on six. A separate branch kept a pregnancy
through a quiet boundary, then recorded its loss and cleared both partner
references when the parent died. Fourteen family tests passed.

The instrumented build matching `5f493d38` preserved the earlier mixed-world
fingerprints and produced the same 175 events and fingerprints at each worker
count in the 5,100-person shared-stock world. The latest wall times varied
substantially with machine conditions. Each value is the median of three
interleaved runs in seconds.

| Opening | 1 worker | 2 workers | 4 workers | 6 workers | 8 workers |
| --- | ---: | ---: | ---: | ---: | ---: |
| 20,000 people, profiling on | 16.77 | 22.27 | 125.96 | 14.90 | 16.55 |
| 20,000 people, profiling off | 15.10 | 9.43 | 85.98 | 15.45 | 15.88 |
| 5,100 people sharing stock, profiling on | 4.51 | 3.11 | 29.30 | 4.46 | 4.55 |

The four-worker 20,000-person run used about 9 seconds of process CPU time per
replay with profiling off. The other pools used 8 to 10 seconds. Investigate
the four-worker wait separately with one pool per process and repeat measurements
across machine conditions. The earlier four-worker median for the same opening
was 5.79 seconds.

At one worker, preparation for boundary proposals accounted for 10.91 s of
17.64 s of boundary time across the large replay's three repetitions. That
batch had zero external transactions. Family life progression accounted for
3.74 s. In the small year-184 replay, outcome resolution accounted for 3.99 s
of 5.99 s of boundary time. These spans identify work to inspect in addition to
custody arbitration. Logs are under `runs/scaling/20261210/`.

The targeted custody reads in `28df7a3d` remove two whole-store projections
from boundary preparation. On the 20,000-person opening with four authored
caregivers, the former views and scoped reads agreed on all medicine balances
and regional stocks at every worker count. At one worker the paired reads
went from 23.01 to 0.016 ms. The two normal-host tests covered medicine expiry,
voluntary treatment, real seed availability, and persistence through reload.
The mixed replay retained its 173 events and both fingerprints. Its median
process CPU time on one worker fell from 8.42 to 7.42 seconds. Wall time still
varied, and in this run the long delays appeared at six and eight workers.

Fresh-process runs of the same opening reproduced all 173 events and both
fingerprints. At one, four, and six workers, median wall time was 13.87, 5.91,
and 3.47 seconds. Median process CPU time was 7.28, 7.11, and 7.53 seconds.
The slowest standalone four-worker sample took 56.37 seconds of wall time
with 7.23 seconds of process CPU time in an unprofiled process with one pool.
The subsequent unprofiled run with all five pools reproduced the same state
and events as well.
The paired logs leave the role of scheduling and engine synchronization in
that wait unresolved.

1. Compare the separate boundary timers for proposal preparation, people and
   physical settlement preparation, outcome resolution, and publication. Use
   the total boundary timer for their combined cost and the action counter for
   the external transaction batch.
2. Compare independent custody endpoints with a concentrated shared stock.
   Preserve the ordering of operations that share a person, lot, or dependent
   action. Prepare proposals from a common opening and settle independent
   conflict groups concurrently where measurements justify the change.
3. Keep deadline and activity preparation proportional to relevant people
   when the rule supports it. Measure both retained and active counts before
   adding an index. Preserve exact time, decision order, and save compatibility.
4. Compare with a frozen build and input in interleaved runs. Report wall time,
   process CPU time, phase sizes, and replay fingerprints. Use both mixed and
   concentrated loads. Record concurrent machine activity when interpreting
   the results.

The `elapsed_scaling` example reads a normal host checkpoint. Run it with
`--checkpoint FILE HOURS REPEATS` and `--features profile`, and set
`LEGACY_PROFILE=1` to emit phase totals. Set `LEGACY_BENCH_WORKERS` to run a
single worker pool inside a fresh process. By default the example interleaves
1, 2, 4, 6, and 8 workers where available. Samples report their start time,
order, and wall time with paired process CPU time on Windows. The example
checks every replay against the same saved state and event fingerprint.

The [feature restoration audit](../implemented/consolidated-simulation-audit.md)
records the representative host tests and measured improvements by owner.
