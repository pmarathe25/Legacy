# social owner

> Historical note: references below to removed experimental hosts and their fixtures describe the previous implementation. See the [current runner](../game-economy-cli/README.md) for supported scenarios and commands.

This owner prepares local, mutually willing encounters from an immutable boundary snapshot. People who are traveling, dead, too ill, too hungry, or unwilling do not participate. Within each region, seeded identity priorities form disjoint pairs; each person participates at most once per eligible tick. Encounters increment a capped, undirected familiarity value and a checked counter. Sorted sparse relationship records and the latest tick's receipts are saved; older receipts must be streamed by a host if history is needed.

Participation is explicit per person. With `inherit_births = true` and family birth enrollment enabled, the interval host can initialize a newborn with a parent's general willingness; relationships and pressures are not inherited. This is a narrow social mechanism, not a model of friendship, subjective beliefs, speech, relationships with asymmetric opinions, family care, institutions, or player perception. It uses a pre-tick snapshot, so travel departures already in transit cannot meet; people who arrive in a tick first become eligible on the following tick. Prepared social changes publish only if the rest of the tick succeeds. Social-state validation, cloning, and accumulated relationship history still add cost each tick; no whole-game scaling claim follows from the parallel matching stage.

Optional `social.needs` rules model isolation per participant. Isolation rises while a person is alive and falls after a consenting local encounter; when contact is limited, the most isolated willing participants are considered first. Missing personal rows start at zero, and existing scenarios without this owner retain their prior matching behavior.

In the elapsed host, `[social_wellbeing]` sets `capacity` and
`recovery_millis_per_point`. Each entry in `[[social_wellbeing.people]]`
can weigh its person's directed trust, affinity, fear, felt obligation, and
pressure when they actually meet someone. Either participant can find the
same conversation satisfying or stressful. Changes recover over elapsed
time, and an optional `choice_weight` lets a character weigh their expected
reaction when comparing a meeting against other activities. The character's
`look` view can show their current stress and satisfaction.

`social.rules.relationship_retention` optionally limits how many ticks a relationship may go without an encounter before it is forgotten. Forgetting is evaluated every tick, including ticks with no social matching. A later meeting creates a fresh relationship. The default is unlimited for previously authored content. With a finite window and at most one encounter per participant per social generation, retained new relationships are bounded by the number of participants times the window.

In the fused host, `talk PERSON TARGET` attempts a player-directed conversation and advances one tick. The target can decline, but their own optional fear or obligation preference can lead them to participate despite their normal willingness or personality. Physical availability is still required. A pressured encounter identifies the affected person; it does not automatically improve their trust or relieve their isolation. Preferences can be changed using `social-pressure PERSON enable|disable`. `social PERSON` shows the current ruler's own relationships in player mode. See `content/scenarios/conversation.toml` and `content/scenarios/social_pressure.toml`.
