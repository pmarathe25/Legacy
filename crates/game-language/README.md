# Personal language

This owner models a small, bounded slice of language: personal sound sequences
associated with grounded referents. A host supplies actual disjoint encounters
and referents the participants can perceive. Each person independently has an
inclination to initiate or adopt, and may refuse, coin, copy or modify forms;
their phoneme subset and existing associations influence the result. No word or
vocabulary is inherited, and a listener can misunderstand an unfamiliar form.
Updates are prepared from an immutable opening view in parallel and committed
as a sorted, deterministic batch. Events preserve the heard and adopted forms.

Explicit word choices are staged per person and committed atomically. Each
person can choose or replace a form without changing anyone else's vocabulary;
the calling host is responsible for grounding the meaning in that person's
experience. The interval player can currently name their present place, a
nearby person, or a carried kind of object. Choosing a word does not teach it
to anyone else.

Optional `writing` state stores each person's chosen associations between
spoken forms and sequences of visible marks. Different people can choose
different forms, and one reader can associate the same marks with multiple
sounds. The interval host permits an explicit choice for a form already in
that person's vocabulary. With a domain 17 personal-choice preference, an
individual can also choose to invent a form for a word they know or remain
idle; other activities compete in the same choice round. A separate domain 18
preference lets a person choose whether to inscribe their known marks. The
interval host inscribes them on a physical page using carried paper and ink. A person who
actually carries the page can observe its marks and interpret them through
their own associations and vocabulary, including ambiguity. Optional personal
sharing policies allow a speaker to show a page they actually carry during a
meeting and state a sound, including a deliberately false one. A listener can
independently decline, adopt, or choose modified marks; hearing and an actual
meeting are required for adoption. Either choice can optionally respond to the
person's own directed fear or felt obligation; absent thresholds impose no
such motive. An optional personal retention capacity lets a listener remember
visible marks and, if heard, the stated sounds even when they decline adoption.
Older observations are evicted within that person's own bounded memory.
Explanation events are retained for the current social generation and can be
archived by the history runner. A domain 19 preference lets an individual
later choose whether to adopt a remembered mark-and-sound association, even
after the page is no longer present; an unheard sound is never invented.
`content/scenarios/economy-core-written-invention.toml` illustrates one
person choosing to invent marks and another preferring idleness after a real
conversation has established their spoken vocabulary.

`prepare_ungrounded` stages explicitly selected assertions whose referents are
not jointly observable. It lets the speaker use or coin a personal sound form
and records the listener's interpretation from their opening vocabulary, but
never teaches the listener the speaker's intended meaning. The caller supplies
actual disjoint contact and must treat the event's intended meaning as private
to the speaker. The interval host uses the same ungrounded semantics when a
personally offered mechanical claim wins the meeting's topic choice; the
listener's interpretation, rather than the speaker's intention, becomes any
received testimony. A retained jointly witnessed experiment can also ground an
outcome topic at a later meeting. A person's optional `mechanical_interest`
can make such a topic attractive without predefining a word for each apparatus;
they can still decline, coin, interpret differently, or decline adoption.

The ignored `parallel_ungrounded_utterance_benchmark` staged 100,000 proposals
in median times of 52.5, 32.1, 25.5 and 21.6 ms at one, two, four and six
workers. Results matched across worker counts; this is an isolated synthetic
workload with sublinear scaling.

The interval host supplies the shared location and objects each participant
personally carries. An optional personal topic policy lets each participant
propose a preferred topic or remain silent; choosing a carried object models
the speaker voluntarily demonstrating it to the listener. One speaker is
admitted per disjoint encounter, and the listener's hearing and learning
remain independent. Optional `[language.rules.topic_defaults]` gives people
without a personal override a starting preference for each configured topic
category. Each person can have different category scores and can prefer
silence. The host offers actual places, encountered people, carried objects
and personally observed or remembered signals. A privately inferred need can
be spoken about, and a listener needs their own evidence to ground the
intended meaning. Scenarios without defaults or a personal topic policy offer
places. A speaker may also choose a
present participant as a topic, coin a personal sound form for that person,
and share it; the listener can independently refuse or adopt the form. These
are personal associations, not mandatory or globally unique names. An optional
personal naming policy can value novel forms or reuse a known person's form,
weighted by the speaker's directed affinity and their own signed tolerance for
exact-form confusion. The optional `near_confusion_weight` applies separately
to familiar names one sound away by insertion, removal, or substitution.
A speaker may instead decline to coin a form. Namesake
forms must be in that speaker's vocabulary and within their phoneme inventory.
See `content/scenarios/economy-core-namesake.toml` for an authored example.
Naming absent people and transmission
of general factual claims remain incomplete.

A participant who previously noticed or personally remembers another
participant's nonverbal signal can choose that physical form as a topic in a
later encounter. The speaker demonstrates the form; speech associates sounds
with the observable signal, not the sender's private intention or the
observer's interpretation. The listener independently chooses whether to
learn. `content/scenarios/economy-core-signal-language.toml` illustrates the
numeric signal-form topic. A form that the speaker did not notice or remember
does not become an available topic merely because it exists in a catalog.

People can use their own name and an object word together while showing a
carried object. An optional `syntax` profile controls whether a person tries
a two-word construction, demonstrates it, or considers learning one. A
speaker chooses a personal word order. A listener interprets the words using
their own vocabulary and word order. A listener without an established order
may infer one from two distinct, independently understood demonstrations and
may adopt a modified order. Someone without an explicit syntax profile can
still learn according to their ordinary speech and adoption inclinations.
Constructions and their observed examples are personal and survive save/load.
`content/scenarios/economy-core-language-topics.toml` enables this path.

An optional `syntax.role_marking` policy lets a speaker choose a sound from
their own phonemes as a particle for the holder or the object. A listener with
this policy can infer a mapping from two distinct demonstrations after hearing
the phrase and recognizing its words. They can decline, reinterpret the sound
as marking the opposite role, or revise an existing mapping. A listener who
does learn the sound can use it independently of their own word order.
An optional `language.rules.birth_learning` profile uses a named family trait
to set a newborn's initial adoption inclination between two authored values.
Newborns begin with empty vocabularies. They can develop a construction after
observing another speaker demonstrate it, using their own words and evidence.
