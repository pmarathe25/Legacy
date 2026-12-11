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
