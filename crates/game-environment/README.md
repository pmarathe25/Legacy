# Environmental exposure

> Historical note: references below to removed experimental hosts and their fixtures describe the previous implementation. See the [current runner](../game-economy-cli/README.md) for supported scenarios and commands.

Region-defined exposure and finite shelter are applied by the physical owner before conflict, medical care, and family mortality.

Optional `[[environment.seasons]]` entries define a repeating calendar with positive durations and per-thousand food growth and exposure factors. Tick one starts the first season. Food growth and net exposure after shelter use that tick's season; factors of 1000 preserve the usual rules and an empty calendar leaves them unchanged. The calendar is deterministic across save/load and the current ruler can observe its name. See `content/scenarios/seasons.toml`.

Seasons can independently disable planting, tending, or harvesting (`planting_allowed`, `tending_allowed`, `harvest_allowed`); each defaults to true. Disabled field operations consume neither seed nor labor and existing fields retain their progress until the operation is allowed again.

Interval scenarios can set `season_unit_millis` for the elapsed calendar and
`exposure_period_millis` for regional damage and shelter rotation. At a due
exposure the host uses the season in effect just before that instant and the
available shelter. Health changes commit alongside physical progress.

An authored clothing definition gives a good an insulation value. Personal clothing
choices weigh the available protection, hunger, and effort at each exposure event.
A person can choose a garment they carry or leave it unworn. The exposure owner
deducts the selected garment's protection from the physical damage. Named goods
are resolved through the scenario catalog, including garments made by recipes.

A local store can contain a hearth with an authored fuel good, quantity, heat,
and burn duration in milliseconds. Characters can choose to spend their own
fuel while present, and room occupants experience its warmth until the fuel
runs out. The history records who lit the hearth, what they spent, and when
the heat expired.

Clothing may block rain through `rain_protection_per_thousand`. To track
condition, give the good a tool wear rule and set `wear_period_millis` on its
clothing definition. Elapsed exposure samples account for time in use.
Damage reduces warmth and rain protection in proportion to remaining
condition. Damage follows the item through transfers. A wearer can switch
or remove a garment. Repairs require the configured material in the person's
own custody.

Optional `environment.thermal.strain` lets heat or cold add fatigue before it
causes injury. The comfortable offset and the number of millidegrees per
fatigue unit are authored. The sampled body temperature and inherited
tolerance determine the rate. Elapsed fatigue applies that rate until the
next exposure and combines it with actual rest, work, or travel.
