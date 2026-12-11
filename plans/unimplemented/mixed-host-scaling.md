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
`LEGACY_PROFILE=1` to emit phase totals. Windows builds also report process
CPU time. The example compares every worker pool against the same saved state
and event fingerprint.

The [feature restoration audit](../implemented/consolidated-simulation-audit.md)
records the representative host tests and measured improvements by owner.
