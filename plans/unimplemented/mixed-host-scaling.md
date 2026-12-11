# Mixed simulation scaling

The elapsed host reproduces identical events and checkpoints at one through
eight workers. A 20,000-record mixed opening advanced two simulated hours at
one minute per advance on December 11, 2026. Three interleaved runs peaked at
1.97× at six workers on the shared machine. The small year-184 history
checkpoint has 92 living people among 418 retained records and is primarily a
replay check. Both runs used the post-fatigue source manifest in
`runs/scaling/20261210/`. The large replay produced 173 events, state
`3a51b23d735a6070`, and stream `f12b34533bca585c` at all worker counts.

1. Measure boundary proposal preparation, physical settlement, and feature
   publication separately. Track proposal counts and input rows. The current
   boundary timer covers all three and can conceal copying and quiet passes.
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

The [feature restoration audit](../implemented/consolidated-simulation-audit.md)
records the representative host tests and measured improvements by owner.
