use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn work_inclinations_follow_the_decision_instant_across_settlements() {
    use game_economy::core_interval::CoreHost;
    let content = root().join("content");
    let mut opening = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    opening.shared_work = None;
    opening.personality = Some(serde_json::from_value(serde_json::json!({
        "social_urgency_per_isolation":0,
        "people":[
            {"person":1,"sociability":500,"diligence":500},
            {"person":2,"sociability":500,"diligence":500}
        ]
    })).unwrap());
    let profiles = opening.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap();
    // One person's work goes through the personal chooser, the other through
    // the ordinary production phase.
    std::sync::Arc::make_mut(profiles).retain(|person| person.id != 2);

    let run = |workers, quantum, before: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                state.core.physical.tick_millis = quantum;
                let mut host = CoreHost::resume(state).unwrap();
                for &span in before {
                    let result = host.advance_continuous(span, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    let state = host.snapshot();
                    assert!(state.core.physical.work.is_empty());
                    let bytes = serde_json::to_vec(&state).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&bytes).unwrap()).unwrap();
                }
                assert_eq!(host.core().simulated_millis(), 299_999);
                assert_eq!(host.advance_continuous(2, &[]).unwrap().failure, None);
                let mut jobs = host.snapshot().core.physical.work;
                jobs.sort_unstable_by_key(|row| row.job.worker);
                assert_eq!(
                    jobs.iter().map(|row| row.job.worker).collect::<Vec<_>>(),
                    [1, 2]
                );
                jobs
            })
    };
    assert_eq!(
        run(1, 60_000, &[299_999]),
        run(6, 223_003, &[1, 223_002, 76_996])
    );
}

#[test]
fn directed_nonverbal_signals_are_personal_and_need_no_meeting() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let path = root.join("content/scenarios/economy-core-signals.toml");
                let mut host =
                    game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
                let initial = host.snapshot();
                assert_eq!(initial.family.as_ref().unwrap().members[0].age, 0);
                let mut silent = initial.clone();
                silent
                    .social
                    .as_mut()
                    .unwrap()
                    .signals
                    .as_mut()
                    .unwrap()
                    .minds[0]
                    .expressions[0]
                    .enabled = false;
                let mut silent = CoreHost::resume(silent).unwrap();
                assert_eq!(
                    silent.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                assert!(
                    silent
                        .snapshot()
                        .social
                        .unwrap()
                        .signals
                        .unwrap()
                        .events
                        .is_empty()
                );
                let mut distracted = initial.clone();
                distracted
                    .social
                    .as_mut()
                    .unwrap()
                    .signals
                    .as_mut()
                    .unwrap()
                    .minds[1]
                    .attention = 0;
                let mut distracted = CoreHost::resume(distracted).unwrap();
                assert_eq!(
                    distracted.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                let ignored = distracted.snapshot().social.unwrap().signals.unwrap();
                assert_eq!(ignored.events.len(), 1);
                assert!(!ignored.events[0].noticed);
                assert!(ignored.minds[1].observations.is_empty());
                assert_eq!(
                    distracted
                        .snapshot()
                        .opinions
                        .unwrap()
                        .index()
                        .affinity(2, 1),
                    0
                );
                let mut distant = initial.clone();
                distant.core.people[1].region = Some(2);
                let mut distant = CoreHost::resume(distant).unwrap();
                assert_eq!(
                    distant.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                assert!(
                    distant
                        .snapshot()
                        .social
                        .unwrap()
                        .signals
                        .unwrap()
                        .events
                        .is_empty()
                );
                let mut controlled = initial;
                controlled.core.people[0].controlled = true;
                let mut controlled = CoreHost::resume(controlled).unwrap();
                assert_eq!(
                    controlled.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                assert!(
                    controlled
                        .snapshot()
                        .social
                        .unwrap()
                        .signals
                        .unwrap()
                        .events
                        .is_empty()
                );
                let run = host.advance_continuous(900_001, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(!run.events.iter().any(
                    |event| matches!(event, CoreRunEvent::Meetings(rows) if !rows.is_empty())
                ));
                let snapshot = host.snapshot();
                assert_eq!(
                    snapshot.opinions.as_ref().unwrap().index().affinity(2, 1),
                    -3
                );
                assert_eq!(
                    snapshot.opinions.as_ref().unwrap().index().obligation(2, 1),
                    0
                );
                let signals = snapshot.social.as_ref().unwrap().signals.as_ref().unwrap();
                assert_eq!(signals.events.len(), 1);
                let event = signals.events[0];
                assert_eq!(
                    (event.actor, event.observer, event.form, event.interpreted),
                    (1, 2, 1, Some(2))
                );
                assert!(event.noticed);
                assert_eq!(signals.minds[0].expressions[0].intended, Some(1));
                assert_eq!(signals.minds[1].observations[0].interpreted, Some(2));
                assert!(
                    serde_json::to_value(signals.minds[1].observations[0])
                        .unwrap()
                        .get("intended")
                        .is_none()
                );
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), restored.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn observed_signal_and_real_gift_can_lead_to_a_personal_inference() {
    use game_economy::core_interval::CoreHost;
    use game_lots::{Container, Lot, Place};
    fn run(workers: usize, attention: u16, stock: u64, learn: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut initial = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-signal-learning.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let listener = &mut initial
                    .social
                    .as_mut()
                    .unwrap()
                    .signals
                    .as_mut()
                    .unwrap()
                    .minds[1];
                listener.attention = attention;
                listener.learning_rules[0].enabled = learn;
                let mut host = CoreHost::resume(initial).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let mut opening = host.snapshot();
                let good = opening
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "bread")
                    .unwrap()
                    .id;
                let bag = opening
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(1))
                    .unwrap();
                *bag = Container::new(
                    Place::Person(1),
                    100,
                    if stock == 0 {
                        vec![]
                    } else {
                        vec![Lot {
                            batch: None,
                            item: None,
                            good,
                            quantity: stock,
                            freshness: Default::default(),
                            expires_at: None,
                        }]
                    },
                )
                .unwrap();
                opening.giving = Some(
                    serde_json::from_value(serde_json::json!({"policies":[{
                        "person":1, "recipient":2, "good":good, "quantity":1,
                        "recipient_hunger_at_least":0, "willing":true
                    }]}))
                    .unwrap(),
                );
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&opening).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                assert_eq!(state, restored.snapshot());
                let signals = state.social.as_ref().unwrap().signals.as_ref().unwrap();
                let learned = attention == 1000 && stock > 0 && learn;
                assert_eq!(
                    signals.minds[1]
                        .interpretations
                        .iter()
                        .any(|row| row.form == 1 && row.meaning == 2),
                    learned
                );
                assert_eq!(signals.learning_events.len(), usize::from(learned));
                if learned {
                    let event = signals.learning_events[0];
                    assert_eq!(
                        (
                            event.observer,
                            event.actor,
                            event.form,
                            event.good,
                            event.meaning
                        ),
                        (2, 1, 1, good, 2)
                    );
                    assert!(
                        serde_json::to_value(event)
                            .unwrap()
                            .get("intended")
                            .is_none()
                    );
                    assert_eq!(signals.minds[0].expressions[0].intended, Some(1));
                }
                serde_json::to_value(state).unwrap()
            })
    }
    for (attention, stock, learn) in [
        (1000, 1, true),
        (0, 1, true),
        (1000, 0, true),
        (1000, 1, false),
    ] {
        assert_eq!(
            run(1, attention, stock, learn),
            run(4, attention, stock, learn)
        );
    }
}

#[test]
fn perceived_signals_can_motivate_voluntary_physical_gifts() {
    use game_economy::core_interval::CoreHost;
    use game_lots::{Container, Lot, Place};
    fn run(workers: usize, value: i64, attention: u16, stock: u64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut snapshot = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-signals.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let good = snapshot
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "bread")
                    .unwrap()
                    .id;
                let holder = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                *holder = Container::new(
                    Place::Person(2),
                    100,
                    if stock == 0 {
                        vec![]
                    } else {
                        vec![Lot {
                            batch: None,
                            item: None,
                            good,
                            quantity: stock,
                            freshness: Default::default(),
                            expires_at: None,
                        }]
                    },
                )
                .unwrap();
                snapshot.giving =
                    Some(serde_json::from_value(serde_json::json!({"policies":[]})).unwrap());
                let mind = &mut snapshot
                    .social
                    .as_mut()
                    .unwrap()
                    .signals
                    .as_mut()
                    .unwrap()
                    .minds[1];
                mind.attention = attention;
                assert_eq!(
                    (
                        mind.gift_preferences[0].meaning,
                        mind.gift_preferences[0].good
                    ),
                    (2, good)
                );
                mind.gift_preferences[0].value = value;
                let mut host = CoreHost::resume(snapshot).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let midway = host.snapshot();
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&midway).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                assert_eq!(result, restored.snapshot());
                let quantity = result
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(1))
                    .unwrap()
                    .lots
                    .iter()
                    .filter(|lot| lot.good == good)
                    .map(|lot| lot.quantity)
                    .sum::<u64>();
                assert_eq!(
                    quantity,
                    u64::from(value > 0 && attention == 1000 && stock > 0)
                );
                serde_json::to_value(result).unwrap()
            })
    }
    for (value, attention, stock) in [(1, 1000, 2), (0, 1000, 2), (1, 0, 2), (1, 1000, 0)] {
        assert_eq!(
            run(1, value, attention, stock),
            run(4, value, attention, stock)
        );
    }
}

#[test]
fn language_topics_arise_from_personally_chosen_physical_demonstrations() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_language::Meaning;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let path = root.join("content/scenarios/economy-core-language-topics.toml");
                let mut host =
                    game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
                let grain = host
                    .snapshot()
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "grain")
                    .unwrap()
                    .id;
                let run = host.advance_continuous(900_001, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(
                    |event| matches!(event, CoreRunEvent::Meetings(rows) if !rows.is_empty())
                ));
                let state = host.snapshot();
                let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
                assert_eq!(language.events.len(), 1);
                let event = &language.events[0];
                assert_eq!(
                    (event.speaker, event.listener, event.meaning),
                    (1, 2, Meaning::Object(grain))
                );
                assert!(event.learned);
                assert_eq!(language.minds[0].words[0].meaning, Meaning::Object(grain));
                assert_eq!(language.minds[1].words[0].meaning, Meaning::Object(grain));
                let mut resumed = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                let mut private = state.clone();
                let source = private
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == game_lots::Place::Person(1))
                    .unwrap();
                let lots = source.lots.clone();
                *source = game_lots::Container::new(source.place, source.capacity, vec![]).unwrap();
                let other = private
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == game_lots::Place::Person(2))
                    .unwrap();
                *other = game_lots::Container::new(other.place, other.capacity, lots).unwrap();
                let mut private = CoreHost::resume(private).unwrap();
                let private_run = private.advance_continuous(900_000, &[]).unwrap();
                assert_eq!(private_run.failure, None);
                assert!(private_run.events.iter().any(
                    |event| matches!(event, CoreRunEvent::Meetings(rows) if !rows.is_empty())
                ));
                assert!(
                    private
                        .snapshot()
                        .social
                        .unwrap()
                        .language
                        .unwrap()
                        .events
                        .is_empty()
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    resumed.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), resumed.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn absent_names_can_be_coined_privately_and_explained_to_a_familiar_listener() {
    use game_economy::core_interval::CoreHost;
    use game_language::{Meaning, TopicPreference};
    use game_social::{Participant, Relationship};
    fn run(workers: usize, speaker_knows: bool, listener_knows: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let base = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut state = base.snapshot();
                let mut absent = state.core.people[1].clone();
                absent.id = 3;
                state.core.people.push(absent);
                state.core.physical.custody.containers.push(
                    game_lots::Container::new(game_lots::Place::Person(3), 10, vec![]).unwrap(),
                );
                let social = state.social.as_mut().unwrap();
                social.owner.participants.push(Participant {
                    person: 3,
                    willing: false,
                });
                let mut remember = |person| {
                    social.owner.relationships.push(Relationship {
                        a: person,
                        b: 3,
                        encounters: 1,
                        familiarity: 1,
                        last_met: 0,
                    })
                };
                if speaker_knows {
                    remember(1);
                }
                if listener_knows {
                    remember(2);
                }
                let language = social.language.as_mut().unwrap();
                let subject = Meaning::Person(3);
                language.minds[0].topic_policy.as_mut().unwrap().preferences =
                    vec![TopicPreference {
                        meaning: subject,
                        enabled: true,
                        value: 10,
                    }];
                let mut host = CoreHost::resume(state).unwrap();
                let run = host.advance_continuous(900_001, &[3]).unwrap();
                assert_eq!(run.failure, None);
                let end = host.snapshot();
                let language = end.social.as_ref().unwrap().language.as_ref().unwrap();
                assert_eq!(language.events.len(), usize::from(speaker_knows));
                if let Some(event) = language.events.first() {
                    assert_eq!(
                        (event.speaker, event.listener, event.meaning),
                        (1, 2, subject)
                    );
                    assert_eq!(event.interpreted, None);
                    assert_eq!(event.learned, listener_knows);
                    assert!(
                        language.minds[0]
                            .words
                            .iter()
                            .any(|word| word.meaning == subject)
                    );
                    assert_eq!(
                        language.minds[1]
                            .words
                            .iter()
                            .any(|word| word.meaning == subject),
                        listener_knows
                    );
                }
                serde_json::to_value(end).unwrap()
            })
    }
    for (speaker, listener) in [(false, true), (true, false), (true, true)] {
        assert_eq!(run(1, speaker, listener), run(4, speaker, listener));
    }
}

#[test]
fn cultivation_is_a_personal_choice_saved_until_physical_settlement() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_lots::{Container, Place};
    use game_personal_choice::{Person, Preference};
    fn run(enabled: bool, remove_stock: bool, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-seed-choice.toml"), &root.join("content")).unwrap();
            host.enable_personal_choices(vec![Person { id: 1, idle: 0, act_on_tie: false, preferences: vec![Preference { domain: 11, enabled, bias: 10, weight: 0 }], actions: vec![] }]).unwrap();
            let preview = host.preview_personal_choices(&[]).unwrap();
            assert_eq!(preview.0.len(), usize::from(enabled));
            let first = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(first.failure, None);
            let pending_event = first.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Pending)));
            assert_eq!(pending_event, enabled);
            let mut saved = host.snapshot();
            assert_eq!(saved.schedule.as_ref().unwrap().pending_cultivation.len(), usize::from(enabled));
            if enabled { assert_eq!(saved.schedule.as_ref().unwrap().pending_cultivation[0].planting.unwrap().batch, Some(12)); }
            if remove_stock {
                let farm = saved.agriculture.as_ref().unwrap();
                let seed = farm.crops.iter().find(|crop| crop.id == farm.fields[0].crop).unwrap().seed;
                let stock = saved.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: seed }).unwrap();
                *stock = Container::new(stock.place, stock.capacity, vec![]).unwrap();
            }
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap()).unwrap();
            let result = restored.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(result.failure, None);
            let expected = if remove_stock { CoreChoiceOutcome::Denied } else { CoreChoiceOutcome::Accepted };
            assert_eq!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == expected))), enabled, "enabled={enabled} removed={remove_stock} events={:?}", result.events);
            let state = restored.snapshot();
            // A failed attempt can lead to a fresh choice at the next tick.
            assert_eq!(state.schedule.as_ref().unwrap().pending_cultivation.len(), usize::from(enabled && remove_stock));
            assert_eq!(state.agriculture.as_ref().unwrap().fields[0].phase, if enabled && !remove_stock { Phase::Growing } else { Phase::Fallow });
            serde_json::to_value(state).unwrap()
        })
    }
    for (enabled, removed) in [(true, false), (true, true), (false, false)] {
        assert_eq!(run(enabled, removed, 1), run(enabled, removed, 4));
    }
}

#[test]
fn saved_mechanical_load_intention_never_substitutes_changed_parameters() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-loads.toml"),
        &root.join("content"),
    )
    .unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    let selected: Vec<_> = intents
        .into_iter()
        .filter(|row| row.actor == 1 && row.key.domain == 12)
        .collect();
    assert_eq!(selected.len(), 1);
    let mut state = host.snapshot();
    state.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenMechanicalLoad {
        meal_people: vec![],
        intents: std::sync::Arc::new(selected),
        remaining: 0,
    };
    state.mechanics.as_mut().unwrap().load_policies[0]
        .request
        .required_travel += 1;
    let mut host =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap();
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
    assert!(
        !result
            .events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::MechanicalLoads(_)))
    );
    assert!(host.snapshot().mechanics.unwrap().observations.is_empty());
}

#[test]
fn personal_strikes_are_simultaneous_and_targets_need_not_consent() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    fn run(workers: usize, case: &str) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personal-conflict.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                if case == "one_idle" {
                    std::sync::Arc::make_mut(
                        state
                            .schedule
                            .as_mut()
                            .unwrap()
                            .personal_choices
                            .as_mut()
                            .unwrap(),
                    )[0]
                    .idle = 100;
                }
                if case == "no_defense" {
                    state.personal_conflict.as_mut().unwrap().defenses[0].willing = false;
                }
                if case == "mutual" {
                    state.core.people[0].health = 5;
                    state.core.people[2].health = 5;
                    state.personal_conflict.as_mut().unwrap().attacks[0].target = 3;
                    state.personal_conflict.as_mut().unwrap().attacks[1].target = 1;
                }
                let mut host = CoreHost::resume(state).unwrap();
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let (events, harm) = result
                    .events
                    .iter()
                    .find_map(|event| match event {
                        CoreRunEvent::PersonalStrikes { events, harm } => Some((events, harm)),
                        _ => None,
                    })
                    .unwrap();
                let state = host.snapshot();
                match case {
                    "both" => {
                        assert_eq!(events.len(), 2);
                        assert_eq!(harm[0].after, 1);
                        assert_eq!(state.core.people[1].health, 1);
                    }
                    "one_idle" => {
                        assert_eq!(events.len(), 1);
                        assert_eq!(state.core.people[1].health, 7);
                    }
                    "no_defense" => {
                        assert_eq!(state.core.people[1].health, 0);
                    }
                    "mutual" => {
                        assert_eq!(state.core.people[0].health, 0);
                        assert_eq!(state.core.people[2].health, 0);
                        assert_eq!(events.len(), 2);
                    }
                    _ => unreachable!(),
                }
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for case in ["both", "one_idle", "no_defense", "mutual"] {
        assert_eq!(run(1, case), run(4, case));
    }
}

#[test]
fn strike_reactions_follow_each_person_and_the_physical_outcome() {
    use game_economy::core_interval::{CoreHost, PersonalStrike};
    fn run(workers: usize, blocked: bool, reactions: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-personal-conflict.toml"),
                &root.join("content"),
            ).unwrap().snapshot();
            state.opinions = Some(serde_json::from_value(serde_json::json!({
                "rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}
            })).unwrap());
            let conflict = state.personal_conflict.as_mut().unwrap();
            if blocked { conflict.defenses[0].reduction = 100; }
            if reactions {
                conflict.reactions = serde_json::from_value(serde_json::json!([
                    {"person":1,"as_actor":{"penetrated":{"affinity":3},"blocked":{"affinity":-2}}},
                    {"person":2,"as_target":{"penetrated":{"affinity":4},"blocked":{"fear":2}}}
                ])).unwrap();
            }
            let mut host = CoreHost::resume(state).unwrap();
            let before = host.snapshot();
            let invalid = [PersonalStrike { actor: 1, target: 2, force: 8 }, PersonalStrike { actor: 1, target: 2, force: 8 }];
            assert!(host.strike_people(&invalid, &[], &[]).is_err());
            assert_eq!(host.snapshot(), before);
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            let state = host.snapshot();
            let opinion = state.opinions.as_ref().unwrap().index();
            assert_eq!(opinion.affinity(1, 2), if reactions { if blocked { -2 } else { 3 } } else { 0 });
            assert_eq!(opinion.affinity(2, 1), if reactions && !blocked { 4 } else { 0 });
            assert_eq!(opinion.affinity(2, 3), if reactions && !blocked { 4 } else { 0 });
            assert_eq!(opinion.affinity(3, 2), 0);
            assert_eq!(opinion.fear(2, 1), if reactions && blocked { 2 } else { 0 });
            let restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(state, restored.snapshot());
            serde_json::to_value(state).unwrap()
        })
    }
    for (blocked, reactions) in [(false, false), (false, true), (true, true)] {
        assert_eq!(run(1, blocked, reactions), run(4, blocked, reactions));
    }
}

#[test]
fn physical_wounds_record_actual_group_harm_and_recover_after_reload() {
    use game_economy::core_interval::{CoreHost, PersonalAttackPolicy, PersonalStrike};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-wounds.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                let before = host.snapshot();
                let strike = PersonalStrike {
                    actor: 2,
                    target: 1,
                    force: 2,
                };
                assert!(host.strike_people(&[strike], &[], &[]).is_err());
                assert_eq!(host.snapshot(), before);
                let mut state = host.snapshot();
                let wounds = state
                    .personal_conflict
                    .as_ref()
                    .unwrap()
                    .wounds
                    .as_ref()
                    .unwrap();
                assert_eq!(wounds.cases.len(), 1);
                assert_eq!(wounds.cases[0].person, 2);
                assert_eq!(wounds.cases[0].severity, 9);
                assert_eq!(wounds.cases[0].heals_at, 2);
                for attack in &mut state.personal_conflict.as_mut().unwrap().attacks {
                    attack.willing = false;
                }
                state
                    .personal_conflict
                    .as_mut()
                    .unwrap()
                    .attacks
                    .push(PersonalAttackPolicy {
                        id: 2,
                        actor: 2,
                        target: 1,
                        force: 2,
                        willing: true,
                        value: 10,
                    });
                state
                    .personal_conflict
                    .as_mut()
                    .unwrap()
                    .attacks
                    .sort_unstable_by_key(|row| (row.actor, row.id));
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert!(
                    !host
                        .preview_personal_attacks(&[])
                        .unwrap()
                        .iter()
                        .any(|row| row.actor == 2)
                );
                assert_eq!(
                    host.advance_continuous(1_799_999, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                assert!(
                    state
                        .personal_conflict
                        .as_ref()
                        .unwrap()
                        .wounds
                        .as_ref()
                        .unwrap()
                        .cases
                        .is_empty()
                );
                assert!(
                    host.preview_personal_attacks(&[])
                        .unwrap()
                        .iter()
                        .any(|row| row.actor == 2)
                );
                assert!(host.strike_people(&[strike], &[], &[]).is_ok());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn chosen_wound_treatment_requires_real_supplies_and_can_be_declined() {
    use game_economy::core_interval::{CoreHost, WoundTreatment};
    use game_lots::{Container, Lot, Place};
    fn run(workers: usize, stocked: bool, chosen: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-wounds.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let good = state.core.physical.goods[0].id;
                state
                    .personal_conflict
                    .as_mut()
                    .unwrap()
                    .wounds
                    .as_mut()
                    .unwrap()
                    .remedies = serde_json::from_value(
                    serde_json::json!([{"good":good,"quantity":2,"severity_relief":4}]),
                )
                .unwrap();
                let holder = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                *holder = Container::new(
                    holder.place,
                    holder.capacity,
                    if stocked {
                        vec![Lot {
                            batch: None,
                            item: None,
                            good,
                            quantity: 2,
                            freshness: Default::default(),
                            expires_at: None,
                        }]
                    } else {
                        vec![]
                    },
                )
                .unwrap();
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                let before = host.snapshot();
                assert!(
                    host.treat_wounds(&[WoundTreatment { person: 2, good: 0 }], &[])
                        .is_err()
                );
                assert_eq!(host.snapshot(), before);
                if chosen {
                    let result = host
                        .treat_wounds(&[WoundTreatment { person: 2, good }], &[])
                        .unwrap();
                    assert_eq!(result.outcomes.len(), 1);
                    assert_eq!(result.outcomes[0].accepted, stocked);
                }
                let state = host.snapshot();
                let wound = &state
                    .personal_conflict
                    .as_ref()
                    .unwrap()
                    .wounds
                    .as_ref()
                    .unwrap()
                    .cases[0];
                assert_eq!(wound.severity, if chosen && stocked { 5 } else { 9 });
                let holder = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                assert_eq!(
                    holder
                        .lots
                        .iter()
                        .filter(|lot| lot.good == good)
                        .map(|lot| lot.quantity)
                        .sum::<u64>(),
                    if stocked && !chosen { 2 } else { 0 }
                );
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for (stocked, chosen) in [(true, true), (false, true), (true, false)] {
        assert_eq!(run(1, stocked, chosen), run(4, stocked, chosen));
    }
}

#[test]
fn local_walking_changes_reach_at_the_elapsed_arrival_after_a_saved_pause() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_economy::{LocalEndpoint, LocalLocation, LocalWalkOutcome};
    use game_lots::{Movement, Place, Transaction};

    let root = root();
    let mut source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-local-carry.toml"))
            .unwrap()
            .replacen("[[people]]", "[[people]]\ncontrolled = true", 1)
            .replace(
                "[local_transport]",
                r#"
[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[local_transport]"#,
            );
    source.push_str(
        r#"
[local_transport.walking.elapsed]
unit_millis = 100

[[local_transport.walking.routes]]
region = 1
from = { kind = "stock" }
to = { kind = "store", id = 1 }
ticks = 3

[[local_transport.walking.positions]]
person = 2
location = { kind = "at", region = 1, endpoint = { kind = "store", id = 1 } }
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-local-elapsed-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    let grain = opening
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "grain")
        .unwrap()
        .id;
    let fetch = Transaction {
        id: 1,
        movements: vec![Movement {
            id: 1,
            batch: None,
            item: None,
            from: Place::Stock {
                region: 1,
                good: grain,
            },
            to: Some(Place::Person(1)),
            good: grain,
            quantity: 1,
        }],
        creations: Vec::new(),
    };
    let run = |quantum, workers| {
        let mut state = opening.clone();
        state.core.physical.tick_millis = quantum;
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(state).unwrap();
                let destination = LocalEndpoint::Store { id: 1 };
                assert!(host.player_view(1).unwrap().nearby.is_empty());
                assert_eq!(
                    host.walk_controlled(1, destination).unwrap(),
                    LocalWalkOutcome::Progressed
                );
                assert_eq!(host.advance_continuous(51, &[]).unwrap().failure, None);
                assert!(host.pause_controlled_walk(1, true).unwrap());
                let transient = host.snapshot();
                assert!(host.transfer_goods(std::slice::from_ref(&fetch)).is_err());
                assert_eq!(host.snapshot(), transient);
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&transient).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(181, &[]).unwrap().failure, None);
                assert!(matches!(
                    host.local_location(1),
                    Some(LocalLocation::Walking { remaining: 249, .. })
                ));
                assert!(host.player_view(1).unwrap().nearby.is_empty());
                assert!(host.pause_controlled_walk(1, false).unwrap());
                if quantum == 1000 {
                    let deadline = host.next_deadline(None).unwrap();
                    assert!(deadline.local_arrival);
                    assert_eq!(deadline.after_millis, 249);
                }
                assert_eq!(host.advance_continuous(248, &[]).unwrap().failure, None);
                assert!(host.player_view(1).unwrap().nearby.is_empty());
                let arrival = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(arrival.failure, None);
                assert!(arrival.events.iter().any(|event| matches!(event,
                CoreRunEvent::LocalWalking { at_millis: 481, events }
                if events[0].person == 1 && events[0].outcome == LocalWalkOutcome::Arrived)));
                assert_eq!(
                    host.local_location(1),
                    Some(LocalLocation::At {
                        region: 1,
                        endpoint: destination
                    })
                );
                assert_eq!(host.player_view(1).unwrap().nearby[0].id, 2);
            })
    };
    run(1000, 1);
    run(180, 4);

    let mut autonomous = opening;
    autonomous.core.people[0].controlled = false;
    autonomous.schedule.as_mut().unwrap().period_millis = 100;
    let mut host = CoreHost::resume(autonomous).unwrap();
    let opening = host.advance_continuous(399, &[]).unwrap();
    assert_eq!(opening.failure, None);
    assert!(matches!(
        host.local_location(1),
        Some(LocalLocation::Walking { remaining: 1, .. })
    ));
    let carrying = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(carrying.failure, None);
    let arrived = carrying.events.iter().position(|event| matches!(event,
        CoreRunEvent::LocalWalking { at_millis: 400, events } if events[0].outcome == LocalWalkOutcome::Arrived
    )).unwrap();
    assert!(
        carrying.events[arrived + 1..]
            .iter()
            .any(|event| matches!(event, CoreRunEvent::LocalCarries(events) if !events.is_empty()))
    );
    let state = host.snapshot();
    let store = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Inventory(1))
        .unwrap();
    assert_eq!(store.used, 2);
}

#[test]
fn a_person_visits_known_stores_for_their_own_goal_and_returns_with_actual_supplies() {
    use game_economy::LocalLocation;
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_lots::Place;

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-local-carry.toml"))
            .unwrap();
    let mut source = template
        .split_once("[[local_transport.policies]]")
        .unwrap()
        .0
        .replacen("seed = 7", "seed = 7\ndecision_period_millis = 100", 1);
    source.push_str(r#"
[[local_transport.stores]]
id = 2
region = 1
name = "Wood store"
capacity = 10
goods = { timber = 5 }

[[local_transport.goal_fetchers]]
person = 1
enabled = true
max_quantity = 5
search = { store = 1, alternatives = [2], max_visits = 2, willing = true, retry_ticks = 10, max_ticks = 30 }

[local_transport.walking.elapsed]
unit_millis = 100

[[local_transport.walking.routes]]
region = 1
from = { kind = "stock" }
to = { kind = "store", id = 1 }
ticks = 2

[[local_transport.walking.routes]]
region = 1
from = { kind = "store", id = 1 }
to = { kind = "store", id = 2 }
ticks = 1

[[local_transport.walking.routes]]
region = 1
from = { kind = "store", id = 2 }
to = { kind = "stock" }
ticks = 2

[goals]
retry_interval = 3
[[goals.people]]
person = 1
recipe = "fixture-tool"
priority = 1
target = 1
"#);
    let path = std::env::temp_dir().join(format!(
        "legacy-interval-goal-carry-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    let timber = opening
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "timber")
        .unwrap()
        .id;
    let run = |quantum, workers| {
        let mut state = opening.clone();
        state.core.physical.tick_millis = quantum;
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(199, &[]).unwrap().failure, None);
                assert!(matches!(
                    host.local_location(1),
                    Some(LocalLocation::Walking {
                        to: game_economy::LocalEndpoint::Store { id: 1 },
                        remaining: 1,
                        ..
                    })
                ));
                let stock = host.advance_continuous(101, &[]).unwrap();
                assert_eq!(stock.failure, None);
                assert!(
                    stock
                        .events
                        .iter()
                        .any(|event| matches!(event, CoreRunEvent::LocalCarries(rows)
                if rows.iter().any(|row| row.good == timber && row.moved)))
                );
                let saved = host.snapshot();
                let carried = saved
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(1))
                    .unwrap()
                    .used;
                assert!(carried > 0);
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(300, &[]).unwrap().failure, None);
                let saved = host.snapshot();
                let containers = &saved.core.physical.custody.containers;
                assert_eq!(
                    containers
                        .iter()
                        .find(|row| row.place == Place::Person(1))
                        .unwrap()
                        .used,
                    0
                );
                let stock = containers
                    .iter()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: timber,
                            }
                    })
                    .unwrap()
                    .used;
                let store = containers
                    .iter()
                    .find(|row| row.place == Place::Inventory(2))
                    .unwrap()
                    .used;
                assert_eq!(stock, carried);
                assert_eq!(stock + store, 5);
                stock
            })
    };
    assert_eq!(run(900_000, 1), run(270, 4));
}

#[test]
fn confinement_records_capture_and_guarded_escape_and_preserves_physical_reach() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_lots::{Movement, Place, Transaction};
    use game_personal_choice::{Person, Preference};

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-local-carry.toml"))
            .unwrap();
    let mut source = template.split_once("[[people]]").unwrap().0.replacen(
        "seed = 7",
        "seed = 7\ndecision_period_millis = 100",
        1,
    );
    for id in 1..=3 {
        source.push_str(&format!("\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = false\n"));
    }
    source.push_str(
        r#"
[work_sites]
sites = [{ id = 1, region = 1, kind = "cell", capacity = 2 }]
requirements = []

[confinement]
cells = [{ site = 1, resistance = 3 }]
escape = [
    { person = 1, willing = false, effort = 3 },
    { person = 2, willing = true, effort = 2 },
    { person = 3, willing = false, effort = 2 },
]
capture_policies = [{ person = 1, target = 2, site = 1, willing = true }]
guard_policies = [{ person = 3, site = 1, willing = true, oppose_opening = true }]
"#,
    );
    let path = std::env::temp_dir().join(format!(
        "legacy-core-confinement-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let first = host.advance_continuous(100, &[]).unwrap();
                assert_eq!(first.failure, None);
                assert!(first.events.iter().any(
                    |event| matches!(event, CoreRunEvent::Confinement {at_millis: 0, events}
                if events.iter().any(|row| row.person == 2 && row.actor == Some(1)))
                ));
                assert_eq!(host.held_at(2), Some(1));
                let saved = host.snapshot();
                let grain = saved
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "grain")
                    .unwrap()
                    .id;
                let attempt = Transaction {
                    id: 1,
                    movements: vec![Movement {
                        id: 1,
                        batch: None,
                        item: None,
                        from: Place::Stock {
                            region: 1,
                            good: grain,
                        },
                        to: Some(Place::Person(2)),
                        good: grain,
                        quantity: 1,
                    }],
                    creations: Vec::new(),
                };
                assert!(host.transfer_goods(&[attempt]).is_err());
                assert_eq!(host.snapshot(), saved);
                let mut saved = saved;
                let confinement = saved
                    .personal_conflict
                    .as_mut()
                    .unwrap()
                    .confinement
                    .as_mut()
                    .unwrap();
                assert_eq!(confinement.owner.cells[0].resistance, 3);
                confinement.owner.guard_policies[0].willing = false;
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                for step in [83, 17, 29, 71] {
                    assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                }
                assert_eq!(host.held_at(2), None);
                host.snapshot()
            })
    };
    assert_eq!(run(1), run(4));

    for (enabled, idle, chooses_capture) in [(false, 0, false), (true, 20, false), (true, 0, true)]
    {
        let mut host = CoreHost::resume(opening.clone()).unwrap();
        host.enable_personal_choices(vec![Person {
            id: 1,
            idle,
            act_on_tie: false,
            preferences: vec![Preference {
                domain: 24,
                enabled,
                bias: 10,
                weight: 0,
            }],
            actions: Vec::new(),
        }])
        .unwrap();
        let first = host.advance_continuous(100, &[]).unwrap();
        assert_eq!(first.failure, None);
        assert_eq!(host.held_at(2), chooses_capture.then_some(1));
        assert_eq!(
            first.events.iter().any(
                |event| matches!(event, CoreRunEvent::PersonalChoices(choices)
                    if choices.iter().any(|choice| choice.actor == 1
                        && choice.key.is_some_and(|key| key.domain == 24)
                        && choice.outcome == CoreChoiceOutcome::Accepted)
                )
            ),
            chooses_capture
        );
    }

    let mut controlled = opening;
    controlled
        .core
        .people
        .iter_mut()
        .for_each(|person| person.controlled = true);
    let mut host = CoreHost::resume(controlled).unwrap();
    assert!(host.confine_controlled_target(1, 2, 1).unwrap());
    assert_eq!(host.player_view(2).unwrap().held_at, Some(1));
    assert!(host.player_view(2).unwrap().nearby.is_empty());
    assert!(host.attempt_controlled_escape(2).is_err());
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    host.guard_controlled_cell(3, 1).unwrap();
    assert!(!host.attempt_controlled_escape(2).unwrap());
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    assert!(host.release_controlled_target(1, 2).unwrap());
    assert_eq!(host.held_at(2), None);
}

#[test]
fn elapsed_lineage_uses_actual_births_and_warns_before_past_life_costs() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent, InvocationWarningKind};

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-succession.toml"))
            .unwrap();
    let mut source = template
        .split_once("[care]")
        .unwrap()
        .0
        .replace(
            "tick_millis = 3600000",
            "tick_millis = 1000\ndecision_period_millis = 50\ninvocation_period_millis = 80",
        )
        .replacen("age = 18", "age = 51", 1)
        .replace("father = 1, due = 1", "father = 1, due = 3");
    source.push_str(
        r#"
[family.elapsed_lifetimes]
unit_millis = 100
elapsed_gestation = true

[campaign.lineage]
current = 1
started = 0

[campaign.lineage.invocation]
owner = 1

[campaign.lineage.invocation.rules]
rate_per_life = 2
recovery_per_tick = 1
strain_threshold = 2
loss_threshold = 4
strain_consent_ticks = 2
control_loss_ticks = 1
strain_damage_per_tick = 1

[skills]
rules = []

[skills.recipe_knowledge]
required = ["fixture-tool"]
[[skills.recipe_knowledge.minds]]
person = 1
known = ["fixture-tool"]
share = []
willing_to_learn = false
capacity = 1
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-core-lineage-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut opening = loaded.unwrap().snapshot();
    let known_recipe = opening
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    let techniques = opening.skills.as_mut().unwrap().owner.recipe_knowledge.as_mut().unwrap();
    assert_eq!(techniques.required, [known_recipe]);
    techniques.required.clear();
    let run = |workers, time: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                assert_eq!(host.campaign_view().unwrap().controlled, Some(1));
                let mut events = Vec::new();
                for &step in time {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::Campaign(changes) = event {
                            events.extend(
                                changes
                                    .into_iter()
                                    .map(|event| (event.person, event.at_millis)),
                            );
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(events, [(1, 100), (3, 300)]);
                let view = host.campaign_view().unwrap();
                assert_eq!(view.controlled, Some(3));
                assert_eq!(view.past_lives[0].person, 1);
                assert_eq!(view.past_lives[0].ended, 100);
                assert!(host.player_view(3).unwrap().possessions.is_empty());
                host.snapshot()
            })
    };
    let whole = run(1, &[350]);
    assert_eq!(whole, run(4, &[99, 1, 199, 1, 50]));
    let mut experienced = whole.clone();
    let skills = &mut experienced.skills.as_mut().unwrap().owner;
    skills.rules.push(game_economy_skills::Rule {
        recipe: known_recipe,
        completions_per_level: 1,
        max_level: 4,
        work_per_level: 2,
        practice_each_tick: false,
    });
    skills.records.push(
        serde_json::from_value(serde_json::json!({
        "person": 1, "recipe": known_recipe, "completions": 10, "credited_jobs": []
        }))
        .unwrap(),
    );
    let current_rate = |host: &CoreHost, job| {
        host.snapshot()
            .core
            .physical
            .work_interval
            .unwrap()
            .rates
            .into_iter()
            .find(|row| row.0 == job)
            .unwrap()
            .1
    };
    let work_remaining = |host: &CoreHost, job| {
        let physical = host.snapshot().core.physical;
        let period = physical
            .work_rate_period_millis
            .unwrap_or(physical.tick_millis);
        let row = physical
            .work
            .into_iter()
            .find(|row| row.job.id == job)
            .unwrap();
        u128::from(row.job.remaining) * u128::from(period) - u128::from(row.progress_remainder)
    };
    let mut trainee = CoreHost::resume(experienced.clone()).unwrap();
    let (job, started) = trainee.start_controlled_work(3, known_recipe, 1).unwrap();
    assert!(started);
    let own = current_rate(&trainee, job);
    let opening_work = work_remaining(&trainee, job);
    assert_eq!(trainee.advance_continuous(11, &[]).unwrap().failure, None);
    let before_invocation = work_remaining(&trainee, job);
    assert_eq!(opening_work - before_invocation, u128::from(own) * 11);
    trainee.activate_past_lives(3, &[1]).unwrap();
    assert_eq!(current_rate(&trainee, job), own * 9);
    assert_eq!(work_remaining(&trainee, job), before_invocation);
    assert_eq!(trainee.advance_continuous(27, &[]).unwrap().failure, None);
    assert_eq!(
        before_invocation - work_remaining(&trainee, job),
        u128::from(own) * 9 * 27
    );
    let mut recovered = CoreHost::resume(
        serde_json::from_value(serde_json::to_value(trainee.snapshot()).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(current_rate(&recovered, job), own * 9);
    recovered.dismiss_past_lives(3).unwrap();
    assert_eq!(current_rate(&recovered, job), own);
    assert_eq!(
        work_remaining(&recovered, job),
        work_remaining(&trainee, job)
    );
    assert_eq!(recovered.snapshot().skills.unwrap().owner.records.len(), 1);

    let mut already_invoked = CoreHost::resume(experienced).unwrap();
    already_invoked.activate_past_lives(3, &[1]).unwrap();
    let (next_job, started) = already_invoked
        .start_controlled_work(3, known_recipe, 1)
        .unwrap();
    assert!(started);
    assert_eq!(current_rate(&already_invoked, next_job), own * 9);
    already_invoked.dismiss_past_lives(3).unwrap();
    assert_eq!(current_rate(&already_invoked, next_job), own);

    let mut specialized = whole.clone();
    let techniques = specialized.skills.as_mut().unwrap().owner.recipe_knowledge.as_mut().unwrap();
    techniques.required = vec![known_recipe];
    let mut practitioner = CoreHost::resume(specialized).unwrap();
    assert!(!practitioner.start_controlled_work(3, known_recipe, 1).unwrap().1);
    practitioner.activate_past_lives(3, &[1]).unwrap();
    let invoked = practitioner.snapshot();
    let mut dismissed = CoreHost::resume(invoked.clone()).unwrap();
    dismissed.dismiss_past_lives(3).unwrap();
    assert!(!dismissed.start_controlled_work(3, known_recipe, 1).unwrap().1);
    let mut practitioner = CoreHost::resume(invoked).unwrap();
    assert!(practitioner.start_controlled_work(3, known_recipe, 1).unwrap().1);
    assert!(!practitioner.snapshot().skills.unwrap().owner.recipe_knowledge.unwrap().knows(3, known_recipe));

    let mut host = CoreHost::resume(whole).unwrap();
    assert!(host.consult_past_life(3, 1).is_err());
    host.activate_past_lives(3, &[1]).unwrap();
    assert_eq!(
        host.consult_past_life(3, 1).unwrap().known_recipes,
        [known_recipe]
    );
    assert!(host.consult_past_life(3, 2).is_err());
    let opening_health = host.player_view(3).unwrap().person.health;
    let due = host.advance_continuous(500, &[]).unwrap();
    assert_eq!(due.elapsed_millis, 80);
    assert_eq!(
        due.failure.as_deref(),
        Some("invocation warning needs a choice")
    );
    assert_eq!(host.player_view(3).unwrap().person.health, opening_health);
    let warning = host.campaign_view().unwrap().warning.unwrap();
    let mut host = CoreHost::resume(
        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(host.campaign_view().unwrap().warning, Some(warning.clone()));
    host.accept_past_life_warning(3, warning.revision).unwrap();
    let accepted = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(accepted.failure, None);
    assert!(accepted.events.iter().any(|event| matches!(
        event,
        CoreRunEvent::InvocationCost {
            at_millis: 430,
            person: 3,
            damage: 1,
            ..
        }
    )));
    assert_eq!(
        host.player_view(3).unwrap().person.health,
        opening_health - 1
    );
    let due = host.advance_continuous(500, &[]).unwrap();
    assert_eq!(due.elapsed_millis, 79);
    let warning = host.campaign_view().unwrap().warning.unwrap();
    assert_eq!(warning.kind, InvocationWarningKind::ControlLoss);
    assert_eq!(warning.duration, 1);
    host.accept_past_life_warning(3, warning.revision).unwrap();
    host.advance_continuous(1, &[]).unwrap();
    assert_eq!(host.campaign_view().unwrap().controlled, None);
    assert!(host.consult_past_life(3, 1).is_err());
    assert!(host.dismiss_past_lives(3).is_err());
    let mut host = CoreHost::resume(
        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap()).unwrap(),
    )
    .unwrap();
    host.advance_continuous(78, &[]).unwrap();
    assert_eq!(host.campaign_view().unwrap().controlled, None);
    host.advance_continuous(1, &[]).unwrap();
    assert_eq!(host.campaign_view().unwrap().controlled, Some(3));
    assert_eq!(
        host.consult_past_life(3, 1).unwrap().known_recipes,
        [known_recipe]
    );
    host.dismiss_past_lives(3).unwrap();
    assert!(host.consult_past_life(3, 1).is_err());
}

#[test]
fn tactical_rounds_share_health_and_allow_individual_responses_at_exact_times() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent, TacticalChoice, TacticalEventKind};

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-player.toml")).unwrap();
    let mut source = template.split_once("[hauling]").unwrap().0.replace(
        "tick_millis = 1000",
        "tick_millis = 274\ndecision_period_millis = 100\ncombat_round_millis = 137",
    );
    for id in 2..=4 {
        source.push_str(&format!("\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = false\ncontrolled = {}\n", id == 3));
    }
    source.push_str(
        r#"
[combat]
damage = 6
reactions = [{ person = 2, response = "defend" }]

[combat.map_rules]
width = 20
height = 20
obstacle_count = 0
max_obstacle_size = 1
movement = 3
attack_range = 3

[combat.injuries]
minimum_damage = 1
recovery_ticks = 1
work_percent = 75
medicine = "grain"
medicine_quantity = 1
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-core-tactical-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut host = loaded.unwrap();
    assert_eq!(
        host.start_controlled_engagement(1, 2).unwrap().engagement,
        1
    );
    assert_eq!(
        host.start_controlled_engagement(3, 4).unwrap().engagement,
        2
    );
    assert!(host.start_controlled_engagement(1, 4).is_err());
    assert_eq!(
        host.player_view(1).unwrap().tactics.unwrap().visible[0].0,
        2
    );
    let active = host.snapshot();
    let run = |workers, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(active.clone()).unwrap();
                let mut rounds = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    rounds.extend(run.events.into_iter().filter_map(|event| match event {
                        CoreRunEvent::Tactical(result) => Some(result),
                        _ => None,
                    }));
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(rounds.len(), 2);
                for (index, round) in rounds.iter().enumerate() {
                    let at = (index as u128 + 1) * 137;
                    assert!(round.events.iter().all(|event| event.at_millis == at));
                    assert_eq!(
                        round
                            .strikes
                            .iter()
                            .map(|row| (row.actor, row.target, row.defended, row.harm))
                            .collect::<Vec<_>>(),
                        [(1, 2, 3, 3), (3, 4, 0, 6)]
                    );
                }
                let state = host.snapshot();
                assert_eq!(
                    state
                        .core
                        .people
                        .iter()
                        .map(|row| row.health)
                        .collect::<Vec<_>>(),
                    [100, 94, 100, 88]
                );
                (rounds, state)
            })
    };
    let (_, fought) = run(1, &[274]);
    assert_eq!(run(1, &[274]), run(4, &[39, 100, 135]));

    let mut host = CoreHost::resume(fought).unwrap();
    host.choose_controlled_tactics(1, TacticalChoice::Retreat)
        .unwrap();
    host.choose_controlled_tactics(3, TacticalChoice::Wait)
        .unwrap();
    let run = host.advance_continuous(600, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Tactical(round)
        if round.events.iter().any(|row| row.person == Some(1) && row.kind == TacticalEventKind::Withdrew))));
    assert!(host.tactical_engagement(1).is_none());
    assert!(host.tactical_engagement(3).is_some());
    assert!(run.events.iter().any(
        |event| matches!(event, CoreRunEvent::WoundRecovery {at_millis: 548, people}
        if people == &[2, 4])
    ));
    assert_eq!(host.snapshot().core.people[3].health, 88);
}

#[test]
fn expedition_arrival_observation_visit_and_return_use_elapsed_time() {
    use game_economy::MissionObjective;
    use game_economy::core_interval::{
        CoreHost, CoreRunEvent, ExpeditionEventKind, ExpeditionStage,
    };

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-player.toml")).unwrap();
    let mut source = template
        .split_once("[hauling]")
        .unwrap()
        .0
        .replace("seed = 7", "seed = 7\ndecision_period_millis = 100")
        .replace("stock = { grain = 0 }", "stock = { grain = 6 }");
    source.push_str(
        r#"
[missions]
next_id = 2
[[missions.entries]]
id = 1
person = 1
origin = 1
destination = 2
visit_ticks = 1
phase = "ready"
objective = { kind = "observe_food" }
"#,
    );
    let path = std::env::temp_dir().join(format!(
        "legacy-core-expeditions-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut opening = loaded.unwrap().snapshot();
    opening.core.people[0].controlled = false;
    let run = |workers, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut travel = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::Expeditions(events) = event {
                            travel.extend(events);
                        }
                    }
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                use ExpeditionEventKind::*;
                assert_eq!(
                    travel
                        .iter()
                        .map(|event| (event.at_millis, event.kind))
                        .collect::<Vec<_>>(),
                    [
                        (0, OutboundLeg),
                        (1000, ReachedDestination),
                        (1000, ObjectiveMet),
                        (2000, VisitElapsed),
                        (2000, ReturnLeg),
                        (3000, ReachedOrigin)
                    ]
                );
                assert_eq!(travel[2].food_observed, Some(6));
                assert_eq!(host.expedition(1), None);
                let state = host.snapshot();
                assert_eq!(state.core.people[0].region, Some(1));
                assert!(state.expeditions.as_ref().unwrap().itineraries[0].objective_met);
                (travel, state)
            })
    };
    assert_eq!(run(1, &[3001]), run(4, &[251, 750, 137, 725, 1138]));

    opening.core.people[0].controlled = true;
    opening.expeditions.as_mut().unwrap().itineraries.clear();
    let mut host = CoreHost::resume(opening).unwrap();
    let plan = host
        .plan_controlled_expedition(1, 2, 173, Some(MissionObjective::ObserveFood))
        .unwrap();
    assert_eq!(plan.kind, ExpeditionEventKind::Planned);
    assert_eq!(
        host.continue_controlled_expedition(1).unwrap()[0].kind,
        ExpeditionEventKind::OutboundLeg
    );
    assert_eq!(host.advance_continuous(1137, &[]).unwrap().failure, None);
    assert_eq!(
        host.expedition(1).unwrap().stage,
        ExpeditionStage::Visiting { until_millis: 1173 }
    );
    assert_eq!(
        host.survey_controlled_expedition(1).unwrap()[0].food_observed,
        Some(6)
    );
    let mut host = CoreHost::resume(host.snapshot()).unwrap();
    let visit = host.advance_continuous(63, &[]).unwrap();
    assert_eq!(visit.failure, None);
    assert!(visit.events.iter().any(|event| matches!(event, CoreRunEvent::Expeditions(rows) if rows.iter().any(|row| row.at_millis == 1173 && row.kind == ExpeditionEventKind::VisitElapsed))));
    assert_eq!(
        host.expedition(1).unwrap().stage,
        ExpeditionStage::ReadyToReturn
    );
    assert_eq!(host.player_view(1).unwrap().person.region, Some(2));
    assert_eq!(
        host.return_controlled_expedition(1).unwrap()[0].kind,
        ExpeditionEventKind::ReturnLeg
    );
    assert_eq!(
        host.abandon_controlled_expedition(1).unwrap().kind,
        ExpeditionEventKind::Abandoned
    );
    assert_eq!(host.advance_continuous(1001, &[]).unwrap().failure, None);
    assert_eq!(host.player_view(1).unwrap().person.region, Some(1));
    assert!(host.expedition(1).is_none());
}

#[test]
fn a_goal_builder_can_choose_to_make_the_missing_site_for_their_own_recipe() {
    use game_personal_choice::{Person, Preference};

    let root = root();
    let source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-construction.toml"))
            .unwrap();
    let mut source = source.split_once("[[construction.policies]]").unwrap().0
        .replace("sites = []", "sites = []\nrequirements = [{ recipe = \"fixture-tool\", kind = \"shelter\", slots = 1 }]");
    source.push_str(
        r#"
[[construction.goal_builders]]
person = 1
enabled = true

[goals]
retry_interval = 3
[[goals.people]]
person = 1
recipe = "fixture-tool"
priority = 1
target = 1
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-core-goal-site-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    for (idle, built) in [(20, false), (0, true)] {
        let mut host = game_economy::core_interval::CoreHost::resume(opening.clone()).unwrap();
        host.enable_personal_choices(vec![Person {
            id: 1,
            idle,
            act_on_tie: false,
            preferences: vec![Preference {
                domain: 1,
                enabled: true,
                bias: 10,
                weight: 0,
            }],
            actions: Vec::new(),
        }])
        .unwrap();
        let run = host.advance_continuous(1, &[]).unwrap();
        assert_eq!(run.failure, None);
        let state = host.snapshot();
        assert_eq!(
            state.sites.as_ref().unwrap().facilities.sites.len(),
            usize::from(built)
        );
        game_economy::core_interval::CoreHost::resume(state).unwrap();
    }
}

#[test]
fn demolished_cells_release_occupants_and_leave_only_real_recoverable_material() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_lots::Place;

    let root = root();
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-construction.toml"))
            .unwrap();
    let (prefix, rest) = template.split_once("[[people]]").unwrap();
    let (_, project) = rest.split_once("[work_sites]").unwrap();
    let mut source = prefix.replace("seed = 7", "seed = 7\ndecision_period_millis = 100");
    for id in 1..=5 {
        source.push_str(&format!("\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = false\n"));
    }
    source.push_str("[work_sites]");
    source.push_str(project);
    source.push_str(
        r#"
[[construction.demolition]]
person = 2
site = 1
willing = false

[[construction.salvaging]]
person = 3
site = 1
quantity = 1
willing = true

[[construction.salvaging]]
person = 5
site = 1
quantity = 1
willing = false

[confinement]
cells = []
cell_kinds = [{ kind = "shelter", resistance = 3 }]
escape = [{ person = 4, willing = false, effort = 3 }]
"#,
    );
    let path = std::env::temp_dir().join(format!(
        "legacy-core-demolition-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    let mut host = CoreHost::resume(opening.clone()).unwrap();
    let initial = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(initial.failure, None);
    let mut built = host.snapshot();
    built.core.people[3].controlled = true;
    let grain = built
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "grain")
        .unwrap()
        .id;
    let mut host = CoreHost::resume(built).unwrap();
    assert!(host.confine_controlled_target(4, 5, 1).unwrap());
    let mut captive = host.snapshot();
    captive.construction.as_mut().unwrap().demolition[0].willing = true;
    let run = |workers, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(captive.clone()).unwrap();
                let mut changes = Vec::new();
                for &step in steps {
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    changes.extend(run.events.into_iter().filter_map(|event| match event {
                        CoreRunEvent::SiteChanges { at_millis, changes } => {
                            Some((at_millis, changes))
                        }
                        _ => None,
                    }));
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                let [(100, destroyed), (200, recovered)] = changes.as_slice() else {
                    panic!("unexpected site events {changes:?}");
                };
                assert!(destroyed.demolished[0].destroyed);
                assert_eq!(destroyed.released[0].person, 5);
                assert_eq!(host.held_at(5), None);
                assert_eq!(recovered.salvaged.len(), 1);
                assert!(recovered.salvaged[0].recovered);
                assert_eq!(recovered.salvaged[0].person, 3);
                let state = host.snapshot();
                let contents = |place| {
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == place)
                };
                assert!(contents(Place::Site(1)).is_none());
                assert_eq!(contents(Place::Person(3)).unwrap().used, 1);
                assert_eq!(contents(Place::Person(5)).unwrap().used, 0);
                assert_eq!(
                    contents(Place::Stock {
                        region: 1,
                        good: grain
                    })
                    .unwrap()
                    .used,
                    6
                );
                state
            })
    };
    assert_eq!(run(1, &[240]), run(4, &[107, 7, 126]));

    let mut opening = opening;
    opening.core.people[3].controlled = true;
    let mut host = CoreHost::resume(opening).unwrap();
    assert_eq!(host.build_controlled_site(4, 1).unwrap(), Some(1));
    assert!(host.demolish_controlled_site(4, 1).unwrap());
    let before = host.snapshot();
    assert!(!host.salvage_controlled_site(4, 1, grain, 2).unwrap());
    let after = host.snapshot();
    assert_eq!(
        after.core.physical.custody.containers,
        before.core.physical.custody.containers
    );
    assert!(host.salvage_controlled_site(4, 1, grain, 1).unwrap());
    assert!(host.salvage_controlled_site(4, 1, grain, 1).is_err());
}

#[test]
fn people_can_choose_to_eat_at_stock_with_full_cargo_and_compete_for_one_portion() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_lots::Place;

    let root = root();
    let source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-exchange.toml")).unwrap();
    let mut source = source
        .split_once("[family]")
        .unwrap()
        .0
        .replacen("seed = 7", "seed = 7\non_site_meals = true", 1)
        .replace(
            "stock = { grain = 100, bread = 20 }",
            "stock = { bread = 4 }",
        )
        .replace("hunger = 0", "hunger = 75")
        .replace("seek_meals = false", "seek_meals = true")
        .replace("goods = { grain = 2 }", "goods = { timber = 100 }")
        .replace("goods = { bread = 1 }", "goods = { timber = 100 }");
    source.push_str(
        r#"
[[personal_choices]]
id = 1
idle = 0
preferences = [{ domain = 7, enabled = true, bias = 0, weight = 1000 }]

[[personal_choices]]
id = 2
idle = 0
preferences = [{ domain = 7, enabled = true, bias = 0, weight = 1000 }]
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-meals-at-stock-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = loaded.unwrap().snapshot();
    let bread = opening
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "bread")
        .unwrap();
    let good = bread.id;
    let relief = bread.food.as_ref().unwrap().hunger_relief;
    let run = |workers: usize, enabled: bool| {
        let mut state = opening.clone();
        state.schedule.as_mut().unwrap().on_site_meals = enabled;
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                let meals: Vec<_> = run
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::Meals(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .copied()
                    .collect();
                let choices: Vec<_> = run
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .filter(|row| row.key.is_some_and(|key| key.domain == 7))
                    .collect();
                let final_state = host.snapshot();
                let containers = &final_state.core.physical.custody.containers;
                let stock = containers
                    .iter()
                    .find(|entry| entry.place == Place::Stock { region: 1, good })
                    .unwrap();
                assert!(
                    containers
                        .iter()
                        .filter(|entry| matches!(entry.place, Place::Person(_)))
                        .all(|row| row.used == 100)
                );
                if enabled {
                    assert_eq!(stock.used, 0);
                    assert_eq!(meals.len(), 1);
                    assert_eq!(choices.len(), 2);
                    assert_eq!(
                        choices
                            .iter()
                            .filter(|row| row.outcome == CoreChoiceOutcome::Accepted)
                            .count(),
                        1
                    );
                    assert_eq!(
                        choices
                            .iter()
                            .filter(|row| row.outcome == CoreChoiceOutcome::Denied)
                            .count(),
                        1
                    );
                    assert_eq!(
                        final_state.core.people[(meals[0].0 - 1) as usize].hunger,
                        75 - relief
                    );
                } else {
                    assert_eq!(stock.used, 4);
                    assert!(meals.is_empty());
                    assert!(
                        final_state
                            .core
                            .people
                            .iter()
                            .all(|person| person.hunger == 75)
                    );
                }
                meals
            })
    };
    assert_eq!(run(1, true), run(4, true));
    assert!(run(4, false).is_empty());
}

#[test]
fn an_unrelated_caregiver_can_act_from_fear_and_disregard_a_food_claim() {
    use game_economy::core_interval::CoreHost;
    use game_lots::Place;

    let root = root();
    let source = std::fs::read_to_string(root.join("content/scenarios/economy-core-exchange.toml"))
        .unwrap()
        .replace("\r\n", "\n");
    let mut source = source
        .split_once("[gathering]")
        .unwrap()
        .0
        .replace(
            "stock = { grain = 100, bread = 20 }",
            "stock = { bread = 20 }",
        )
        .replace("next_id = 3", "next_id = 5")
        .replace(
            "[family]",
            r#"
[[people]]
id = 3
region = 1
health = 100
hunger = 25
willing_to_work = false
seek_meals = false

[[people]]
id = 4
region = 1
health = 100
hunger = 5
willing_to_work = false
seek_meals = false

[family]"#,
        )
        .replace(
            "pregnancy = { father = 1, due = 1 }",
            r#"
[[family.members]]
id = 3
age = 18
genome = { sex = "Male", alleles = [[200,200], [200,200], [200,200], [200,200]] }

[[family.members]]
id = 4
age = 1
parents = [2, 1]
genome = { sex = "Male", alleles = [[200,200], [200,200], [200,200], [200,200]] }"#,
        )
        .replace(
            "policies = [{ person = 2, willing = true }]",
            r#"policies = []
preferences = [{ person = 3, child = 4, value = -2, fear_weight = 1, disregard_claims = true }]"#,
        );
    source.push_str(
        r#"
[opinions.rules]
minimum = -100
maximum = 100
initial = 0
fulfilled_gain = 1
default_loss = 2

[[opinions.records]]
observer = 3
target = 4
trust = 0
fear = 3
"#,
    );
    let path =
        std::env::temp_dir().join(format!("legacy-directed-care-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut opening = loaded.unwrap().snapshot();
    let bread = opening
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "bread")
        .unwrap();
    let portion = bread.food.as_ref().unwrap().portion;
    let stock = Place::Stock {
        region: 1,
        good: bread.id,
    };
    opening.claims = Some(
        serde_json::from_value(serde_json::json!({
            "claims":[{"person":1,"region":1,"good":bread.id}]
        }))
        .unwrap(),
    );
    let run = |fear, disregard_claims, workers| {
        let mut state = opening.clone();
        state.opinions.as_mut().unwrap().records[0].fear = fear;
        state.dependent_care.as_mut().unwrap().preferences[0].disregard_claims = disregard_claims;
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(state).unwrap();
                let mut remaining = 3_600_000;
                for step in [123, 85_601, 3_514_276] {
                    assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
                    remaining -= step;
                }
                assert_eq!(remaining, 0);
                let saved = host.snapshot();
                let child = saved.core.people.iter().find(|row| row.id == 4).unwrap();
                let care = saved.dependent_care.as_ref().unwrap();
                assert_eq!(care.events.len(), 1);
                assert_eq!(care.events[0].child, 4);
                let stock = saved
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == stock)
                    .unwrap();
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), saved);
                (care.events[0].caregiver, stock.used, child.health)
            })
    };
    assert_eq!(run(3, true, 1), (Some(3), 20 - portion, 100));
    assert_eq!(run(3, true, 1), run(3, true, 4));
    assert_eq!(run(3, false, 4), (Some(3), 20, 100));
    assert_eq!(run(0, true, 4), (None, 20, 99));
}

#[test]
fn autonomous_wound_care_follows_personal_choice_and_felt_pressure() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    use game_lots::{Container, Lot, Place};
    fn run(
        workers: usize,
        willing: bool,
        fear: u64,
        obligation: u64,
        idle: i64,
        stocked: bool,
    ) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-wounds.toml"), &root.join("content")).unwrap().snapshot();
            let mut host = CoreHost::resume(state).unwrap();
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let mut state = host.snapshot();
            let good = state.core.physical.goods[0].id;
            let owner = state.personal_conflict.as_mut().unwrap();
            for attack in &mut owner.attacks { attack.willing = false; }
            owner.wounds.as_mut().unwrap().remedies = serde_json::from_value(serde_json::json!([{"good":good,"quantity":2,"severity_relief":4}])).unwrap();
            owner.wound_care = serde_json::from_value(serde_json::json!([{"person":2,"good":good,"willing":willing,"pressured_by":1,"pressure_threshold":1}])).unwrap();
            state.opinions = Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":1,"trust":0,"fear":fear,"obligation":obligation}]})).unwrap());
            let holder = state.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Person(2)).unwrap();
            *holder = Container::new(holder.place, holder.capacity, if stocked { vec![Lot { batch:None,item:None,good,quantity:2,freshness: Default::default(), expires_at:None }] } else { vec![] }).unwrap();
            let profiles = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            profiles.push(serde_json::from_value(serde_json::json!({"id":2,"idle":idle,"preferences":[{"domain":16,"enabled":true,"bias":10}]})).unwrap());
            profiles.sort_unstable_by_key(|row| row.id);
            let mut host = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            if willing && fear == 0 && obligation == 0 && idle == 0 && stocked {
                let (intents, _) = host.preview_personal_choices(&[]).unwrap();
                let selected: Vec<_> = intents.into_iter().filter(|intent| intent.actor == 2 && intent.key.domain == 16).collect();
                assert_eq!(selected.len(), 1);
                let mut stale = host.snapshot();
                let schedule = stale.schedule.as_mut().unwrap();
                schedule.next_decision_millis = Some(1);
                schedule.phase = DecisionPhase::ChosenWoundCare { meal_people: vec![], intents: std::sync::Arc::new(selected), remaining: 0 };
                stale.personal_conflict.as_mut().unwrap().wounds.as_mut().unwrap().remedies[0].quantity = 1;
                let mut stale = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&stale).unwrap()).unwrap()).unwrap();
                let result = stale.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == CoreChoiceOutcome::Stale))));
                assert_eq!(stale.snapshot().personal_conflict.unwrap().wounds.unwrap().cases[0].severity, 9);
            }
            let result = host.advance_continuous(900_000, &[]).unwrap();
            assert_eq!(result.failure, None);
            let state = host.snapshot();
            let severity = state.personal_conflict.as_ref().unwrap().wounds.as_ref().unwrap().cases[0].severity;
            let expected = stocked && idle == 0 && (willing || fear > 0 || obligation > 0);
            assert_eq!(severity, if expected { 5 } else { 9 });
            serde_json::to_value(state).unwrap()
        })
    }
    for (willing, fear, obligation, idle, stocked) in [
        (true, 0, 0, 0, true),
        (false, 0, 0, 0, true),
        (false, 2, 0, 0, true),
        (false, 0, 2, 0, true),
        (true, 0, 0, 100, true),
        (true, 0, 0, 0, false),
    ] {
        assert_eq!(
            run(1, willing, fear, obligation, idle, stocked),
            run(4, willing, fear, obligation, idle, stocked)
        );
    }
}

#[test]
fn conflict_alone_still_opens_the_personal_choice_round() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-conflict.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    state.construction = None;
    state.local_transport = None;
    state.sites = None;
    state.autowork = None;
    state.mechanics = None;
    state.tool_wear = None;
    state.food_search = None;
    state.health = None;
    let mut host = CoreHost::resume(state).unwrap();
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(
        |event| matches!(event, CoreRunEvent::PersonalStrikes { events, .. } if events.len() == 2)
    ));
}

#[test]
fn interval_player_sees_only_local_people_and_rechecks_control() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    use game_lots::{Container, Place};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personal-conflict.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                state.core.people[0].controlled = true;
                state.core.people[2].region = Some(2);
                let good = state.core.physical.goods[0].id;
                state.core.physical.region_ids = Some([1, 2].into());
                state
                    .core
                    .physical
                    .custody
                    .containers
                    .push(Container::new(Place::Stock { region: 2, good }, 10, vec![]).unwrap());
                state
                    .core
                    .physical
                    .custody
                    .containers
                    .sort_unstable_by_key(|row| row.place);
                let mut host = CoreHost::resume(state).unwrap();
                assert!(Player::new(&mut host, 2).is_err());
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    let view = player.view().unwrap();
                    assert_eq!(view.person.id, 1);
                    assert_eq!(
                        view.nearby
                            .iter()
                            .map(|person| person.id)
                            .collect::<Vec<_>>(),
                        vec![2]
                    );
                    assert!(view.journey.is_none());
                    assert_eq!(view.offset_millis, 0);
                    let advanced = player.advance(1).unwrap();
                    assert_eq!(advanced.elapsed_millis, 1);
                    assert_eq!(advanced.failure, None);
                    assert_eq!(player.view().unwrap().offset_millis, 1);
                }
                let state = host.snapshot();
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    Player::new(&mut restored, 1)
                        .unwrap()
                        .view()
                        .unwrap()
                        .nearby[0]
                        .id,
                    2
                );
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn interval_player_can_choose_self_care_without_other_control() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    use game_lots::{Container, Lot, Place};
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-wounds.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    state.core.people[1].controlled = true;
    state.core.people[1].health = 30;
    let good = state.core.physical.goods[0].id;
    state
        .personal_conflict
        .as_mut()
        .unwrap()
        .wounds
        .as_mut()
        .unwrap()
        .remedies =
        serde_json::from_value(serde_json::json!([{"good":good,"quantity":2,"severity_relief":4}]))
            .unwrap();
    let holder = state
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Person(2))
        .unwrap();
    *holder = Container::new(
        holder.place,
        holder.capacity,
        vec![Lot {
            batch: None,
            item: None,
            good,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let mut host = CoreHost::resume(state).unwrap();
    assert!(Player::new(&mut host, 1).is_err());
    let mut player = Player::new(&mut host, 2).unwrap();
    assert_eq!(player.advance(1).unwrap().failure, None);
    let wound = player.view().unwrap().wound.unwrap();
    assert_eq!(wound.severity, 13);
    assert!(!format!("{wound:?}").contains("heals_at"));
    assert!(player.treat_wound(good).unwrap());
    assert_eq!(player.view().unwrap().wound.unwrap().severity, 9);
    assert!(!player.treat_wound(good).unwrap());
}

#[test]
fn interval_player_can_choose_to_eat_carried_food_at_any_hunger() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    use game_lots::{Container, Lot, Place};
    fn run(workers: usize, hunger: u32) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-player.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                state.core.people[0].hunger = hunger;
                let food = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| {
                        good.food
                            .as_ref()
                            .is_some_and(|profile| profile.portion <= 10)
                    })
                    .unwrap();
                let good = food.id;
                let quantity = food.food.as_ref().unwrap().portion;
                let holder = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(1))
                    .unwrap();
                *holder = Container::new(
                    holder.place,
                    holder.capacity,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good,
                        quantity,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut host = CoreHost::resume(state).unwrap();
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    assert!(player.eat(good).unwrap());
                    assert!(player.view().unwrap().person.hunger <= hunger);
                    assert!(
                        player
                            .view()
                            .unwrap()
                            .possessions
                            .iter()
                            .all(|lot| lot.good != good)
                    );
                    assert!(!player.eat(good).unwrap());
                }
                let state = host.snapshot();
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for hunger in [0, 100] {
        assert_eq!(run(1, hunger), run(4, hunger));
    }
}

#[test]
fn interval_player_can_rest_and_resume_a_chosen_job() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-player.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut state = host.snapshot();
                let recipe = state
                    .core
                    .physical
                    .recipes
                    .iter()
                    .find(|row| row.name == "fixture-tool")
                    .unwrap()
                    .id;
                let bread = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == "bread")
                    .unwrap()
                    .id;
                state.core.people[0].hunger = 21;
                let mut host = CoreHost::resume(state).unwrap();
                let job;
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    job = player.start_work(recipe, 1).unwrap().unwrap();
                    let before = player.view().unwrap().job.unwrap().remaining;
                    player.set_rest(true).unwrap();
                    assert!(player.view().unwrap().fatigue.unwrap().resting);
                    assert!(player.eat(bread).is_err());
                    assert_eq!(player.advance(500).unwrap().failure, None);
                    assert_eq!(player.view().unwrap().job.unwrap().remaining, before);
                }
                let saved = host.snapshot();
                assert_eq!(saved.core.physical.work[0].progress_remainder, 0);
                host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    assert!(player.view().unwrap().fatigue.unwrap().resting);
                    player.set_rest(false).unwrap();
                    assert!(!player.view().unwrap().fatigue.unwrap().resting);
                    assert_eq!(player.advance(1250).unwrap().failure, None);
                }
                assert!(host.snapshot().core.physical.work[0].progress_remainder > 0);
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    player.stop_work(job).unwrap();
                    assert!(player.eat(bread).unwrap());
                }
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn incapacitated_interval_player_can_wait_but_cannot_observe() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-conflict.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    state.core.people[0].controlled = true;
    state.core.people[0].health = 0;
    let mut host = CoreHost::resume(state).unwrap();
    let mut player = Player::new(&mut host, 1).unwrap();
    assert!(player.view().is_err());
    assert_eq!(player.advance(1).unwrap().failure, None);
    assert!(player.view().is_err());
}

#[test]
fn saved_strike_intentions_are_not_retargeted() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-conflict.toml"),
        &root.join("content"),
    )
    .unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    let mut state = host.snapshot();
    state.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenAttack {
        meal_people: vec![],
        intents: std::sync::Arc::new(intents),
        remaining: 0,
    };
    state.personal_conflict.as_mut().unwrap().attacks[0].target = 3;
    let mut host =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap();
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
    assert_eq!(host.snapshot().core.people[2].health, 100);
    assert_eq!(host.snapshot().core.people[1].health, 7);
}

#[test]
fn scheduled_watching_matches_explicit_validated_execution() {
    use game_economy::core_interval::{CoreHost, MechanicalWitnessRequest};
    let root = root();
    let initial = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-mechanical-watching.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    for overload in [false, true] {
        let mut state = initial.clone();
        if overload {
            state.mechanics.as_mut().unwrap().policies[0]
                .experiment
                .input_force = 1001;
            state.mechanics.as_mut().unwrap().capabilities[0].max_force = 2000;
        }
        let mut scheduled = CoreHost::resume(state.clone()).unwrap();
        let chosen = scheduled.preview_personal_choices(&[]).unwrap().0;
        let experiment = chosen
            .iter()
            .find(|row| row.actor == 1)
            .unwrap()
            .experiment
            .unwrap();
        let mut explicit = CoreHost::resume(state).unwrap();
        let observations = explicit
            .experiment_mechanics_witnessed(
                &[experiment],
                &[MechanicalWitnessRequest {
                    observer: 2,
                    actor: 1,
                }],
                &[],
            )
            .unwrap();
        assert_eq!(
            observations[0].outcome == game_mechanics::Outcome::Broken,
            overload
        );
        assert_eq!(scheduled.advance_continuous(1, &[]).unwrap().failure, None);
        assert_eq!(
            scheduled.snapshot().mechanics,
            explicit.snapshot().mechanics
        );
    }
}

#[test]
fn saved_watching_intention_becomes_stale_when_willingness_changes() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-mechanical-watching.toml"),
        &root.join("content"),
    )
    .unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    let mut state = host.snapshot();
    state.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenExperiment {
        meal_people: vec![],
        intents: std::sync::Arc::new(intents),
        remaining: 0,
    };
    state.mechanics.as_mut().unwrap().watch_policies[0].willing = false;
    let mut host =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap();
    let run = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == CoreChoiceOutcome::Stale))));
    assert!(
        host.snapshot().mechanics.unwrap().memories[1]
            .witnessed
            .is_empty()
    );
}

#[test]
fn people_choose_whether_to_watch_actual_experiments() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    fn run(workers: usize, case: &str) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-mechanical-watching.toml"), &root.join("content")).unwrap().snapshot();
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            if case == "actor_idle" { people[0].idle = 100; }
            if case == "watcher_idle" { people[1].idle = 100; }
            let mut host = CoreHost::resume(state).unwrap();
            let selected = host.preview_personal_choices(&[]).unwrap().0;
            assert_eq!(selected.iter().find(|row| row.actor == 2).map(|row| row.key.domain), if case == "watcher_idle" { None } else { Some(14) });
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            let state = host.snapshot();
            let observed = &state.mechanics.as_ref().unwrap().memories[1].witnessed;
            assert_eq!(observed.len(), usize::from(case == "watch"));
            if case != "watcher_idle" {
                let expected = if case == "watch" { CoreChoiceOutcome::Accepted } else { CoreChoiceOutcome::Denied };
                assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == expected))));
            }
            assert_eq!(CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap().snapshot(), state);
            serde_json::to_value(state).unwrap()
        })
    }
    for case in ["watch", "actor_idle", "watcher_idle"] {
        assert_eq!(run(1, case), run(4, case));
    }
}

#[test]
fn witnessed_experiments_can_ground_personal_outcome_words() {
    use game_economy::core_interval::{CoreHost, CoreSocial, MechanicalWitnessRequest};
    fn run(workers: usize, watch: bool, actor_remembers: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-mechanical-loads.toml"),
                    &root.join("content"),
                )
                .unwrap();
                if !actor_remembers {
                    let mut state = host.snapshot();
                    state.mechanics.as_mut().unwrap().memories[0].retain = false;
                    host = CoreHost::resume(state).unwrap();
                }
                let experiment = game_mechanics::Experiment {
                    actor: 1,
                    apparatus: 1,
                    output_part: 1002,
                    input_force: 100,
                    input_distance: 100,
                    load_force: 1,
                };
                let witness = MechanicalWitnessRequest {
                    observer: 2,
                    actor: 1,
                };
                let opening = host.snapshot();
                assert!(
                    host.experiment_mechanics_witnessed(&[experiment], &[witness], &[2])
                        .is_err()
                );
                assert_eq!(opening, host.snapshot());
                host.experiment_mechanics_witnessed(
                    &[experiment],
                    if watch {
                        std::slice::from_ref(&witness)
                    } else {
                        &[]
                    },
                    &[],
                )
                .unwrap();
                assert_eq!(
                    host.snapshot().mechanics.as_ref().unwrap().memories[1]
                        .witnessed
                        .len(),
                    usize::from(watch)
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let mut state = host.snapshot();
                let meaning = game_language::Meaning::MechanicalResult {
                    apparatus: 1,
                    outcome: 0,
                };
                let mut language = game_language::Language {
                    writing: None,
                    rules: game_language::Rules {
                        sounds: vec!["a".into()],
                        word_length: 1,
                        capacity: 4,
                        topic_defaults: None,
                        birth_learning: None,
                    },
                    minds: vec![],
                    events: vec![],
                };
                language
                    .configure_topics(&[
                        (
                            1,
                            game_language::TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![],
                            },
                        ),
                        (
                            2,
                            game_language::TopicPolicy {
                                idle: 0,
                                act_on_tie: false,
                                preferences: vec![],
                            },
                        ),
                    ])
                    .unwrap();
                language.minds[0].initiative = 1000;
                language.minds[0].mechanical_interest = Some(10);
                language.minds[1].adoption = 1000;
                state.social = Some(CoreSocial {
                    stock_questions: None,
                    personal_inquiry: None,
                    wellbeing: None,
                    elapsed: None,
                    owner: game_social::Social {
                        rules: game_social::Rules {
                            interval: 1,
                            min_health: 1,
                            max_hunger: 100,
                            familiarity_gain: 1,
                            familiarity_max: 10,
                            relationship_retention: None,
                        },
                        inherit_births: false,
                        participants: vec![
                            game_social::Participant {
                                person: 1,
                                willing: true,
                            },
                            game_social::Participant {
                                person: 2,
                                willing: true,
                            },
                        ],
                        pressures: vec![],
                        relationships: vec![],
                        events: vec![],
                        needs: None,
                    },
                    last_tick: None,
                    language: Some(language),
                    signals: None,
                });
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.meet_autonomously(&[]).unwrap().len(), 1);
                let state = host.snapshot();
                let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
                assert_eq!(
                    language.minds[1]
                        .words
                        .iter()
                        .any(|word| word.meaning == meaning),
                    watch && actor_remembers
                );
                assert_eq!(
                    language
                        .events
                        .iter()
                        .any(|event| event.meaning == meaning && event.learned),
                    watch && actor_remembers
                );
                assert!(
                    state.mechanics.as_ref().unwrap().memories[1]
                        .testimony
                        .is_empty()
                );
                serde_json::to_value(state).unwrap()
            })
    }
    for (watch, actor_remembers) in [(false, true), (true, false), (true, true)] {
        assert_eq!(
            run(1, watch, actor_remembers),
            run(4, watch, actor_remembers)
        );
    }
}

#[test]
fn mechanical_testimony_follows_individual_choices_and_can_be_false() {
    use game_economy::core_interval::{CoreHost, CoreSocial, MechanicalCommunication};
    fn run(
        workers: usize,
        share: bool,
        receive: bool,
        lie: bool,
        pressure: Option<(u64, u64)>,
        mapping: u8,
    ) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-mechanical-loads.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let experiment = game_mechanics::Experiment {
                    actor: 1,
                    apparatus: 1,
                    output_part: 1002,
                    input_force: 100,
                    input_distance: 100,
                    load_force: 1,
                };
                assert_eq!(
                    host.experiment_mechanics(&[experiment], &[]).unwrap()[0].outcome,
                    game_mechanics::Outcome::Moved
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let mut state = host.snapshot();
                state.social = Some(CoreSocial {
                    stock_questions: None,
                    personal_inquiry: None,
                    wellbeing: None,
                    elapsed: None,
                    owner: game_social::Social {
                        rules: game_social::Rules {
                            interval: 1,
                            min_health: 1,
                            max_hunger: 100,
                            familiarity_gain: 1,
                            familiarity_max: 10,
                            relationship_retention: None,
                        },
                        inherit_births: false,
                        participants: vec![
                            game_social::Participant {
                                person: 1,
                                willing: true,
                            },
                            game_social::Participant {
                                person: 2,
                                willing: true,
                            },
                        ],
                        pressures: vec![],
                        relationships: vec![],
                        events: vec![],
                        needs: None,
                    },
                    last_tick: None,
                    language: None,
                    signals: None,
                });
                let claim = game_language::Meaning::MechanicalResult { apparatus: 1, outcome: u8::from(lie) };
                if mapping != 3 {
                    let mut language = game_language::Language {
                        writing: None,
                        rules: game_language::Rules {
                            sounds: vec!["a".into()],
                            word_length: 1,
                            capacity: 4,
                            topic_defaults: None,
                            birth_learning: None,
                        },
                        minds: vec![], events: vec![],
                    };
                    language.configure_topics(&[(1, game_language::TopicPolicy { idle: 0, act_on_tie: false,
                        preferences: vec![game_language::TopicPreference { meaning: claim, enabled: true, value: 10 }] }),
                        (2, game_language::TopicPolicy { idle: 0, act_on_tie: false, preferences: vec![] })]).unwrap();
                    language.minds[0].initiative = 1000;
                    if mapping == 6 {
                        language.minds[0].topic_policy.as_mut().unwrap().preferences.insert(0, game_language::TopicPreference { meaning: game_language::Meaning::Place(1), enabled: true, value: 20 });
                    }
                    language.minds[0].words.push(game_language::Word { meaning: claim, sounds: vec![0] });
                    if mapping != 1 {
                        language.minds[1].words.push(game_language::Word { meaning: if mapping == 5 { game_language::Meaning::Object(1) } else if mapping == 2 {
                            game_language::Meaning::MechanicalResult { apparatus: 2, outcome: 1 }
                        } else { claim }, sounds: vec![0] });
                        if mapping == 4 {
                            language.minds[1].words.push(game_language::Word { meaning: game_language::Meaning::MechanicalResult { apparatus: 2, outcome: 1 }, sounds: vec![0] });
                        }
                    }
                    state.social.as_mut().unwrap().language = Some(language);
                }
                let memories = &mut state.mechanics.as_mut().unwrap().memories;
                memories[0].communication = Some(MechanicalCommunication {
                    share,
                    share_fear_at_least: pressure.map(|_| 1),
                    share_obligation_at_least: pressure.map(|_| 1),
                    receive: false,
                    use_testimony: false,
                    misrepresent: lie.then_some(game_mechanics::Outcome::Stalled),
                });
                memories[1].communication = Some(MechanicalCommunication {
                    share: false,
                    share_fear_at_least: None,
                    share_obligation_at_least: None,
                    receive,
                    use_testimony: false,
                    misrepresent: None,
                });
                if let Some((fear, obligation)) = pressure {
                    state.opinions = Some(serde_json::from_value(serde_json::json!({
                        "rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}},
                        "records":[{"observer":1,"target":2,"trust":0,"fear":fear,"obligation":obligation}]
                    })).unwrap());
                }
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.meet_autonomously(&[]).unwrap().len(), 1);
                let state = host.snapshot();
                if let Some(language) = &state.social.as_ref().unwrap().language {
                    assert!(language.events.iter().filter(|event| matches!(event.meaning, game_language::Meaning::MechanicalResult { .. })).all(|event| !event.learned));
                }
                let memories = &state.mechanics.as_ref().unwrap().memories;
                let sent = mapping != 1 && mapping != 3 && mapping != 4 && mapping != 5 && mapping != 6 && receive && (share || pressure.is_some_and(|(fear, obligation)| fear > 0 || obligation > 0));
                assert_eq!(memories[1].testimony.len(), usize::from(sent));
                assert!(memories[1].observations.is_empty());
                if sent {
                    assert_eq!(memories[1].testimony[0].speaker, 1);
                    assert_eq!(memories[1].testimony[0].apparatus, if mapping == 2 { 2 } else { 1 });
                    assert_eq!(
                        memories[1].testimony[0].claimed_outcome,
                        if lie || mapping == 2 {
                            game_mechanics::Outcome::Stalled
                        } else {
                            game_mechanics::Outcome::Moved
                        }
                    );
                    if mapping == 0 {
                    let mut recipient = state.clone();
                    let containers = &mut recipient.core.physical.custody.containers;
                    let source = containers
                        .iter()
                        .position(|row| row.place == game_lots::Place::Person(1))
                        .unwrap();
                    let destination = containers
                        .iter()
                        .position(|row| row.place == game_lots::Place::Person(2))
                        .unwrap();
                    let parts = containers[source].lots.clone();
                    let mut all = containers[destination].lots.clone();
                    all.extend(parts);
                    containers[source] = game_lots::Container::new(
                        game_lots::Place::Person(1),
                        containers[source].capacity,
                        vec![],
                    )
                    .unwrap();
                    containers[destination] = game_lots::Container::new(
                        game_lots::Place::Person(2),
                        containers[destination].capacity,
                        all,
                    )
                    .unwrap();
                    let memory = &mut recipient.mechanics.as_mut().unwrap().memories[1];
                    memory.reactions = Some(game_economy::core_interval::MechanicalReactions {
                        moved: 100,
                        stalled: -100,
                        ..Default::default()
                    });
                    let unpersuaded = CoreHost::resume(recipient.clone()).unwrap();
                    assert_eq!(
                        unpersuaded
                            .preview_personal_device_trials(&[2], &[])
                            .unwrap()[0]
                            .value,
                        1
                    );
                    recipient.mechanics.as_mut().unwrap().memories[1]
                        .communication
                        .as_mut()
                        .unwrap()
                        .use_testimony = true;
                    let persuaded = CoreHost::resume(recipient).unwrap();
                    assert_eq!(
                        persuaded.preview_personal_device_trials(&[2], &[]).unwrap()[0].value,
                        if lie { -99 } else { 101 }
                    );
                    }
                }
                assert_eq!(
                    CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                    )
                    .unwrap()
                    .snapshot(),
                    state
                );
                serde_json::to_value(state).unwrap()
            })
    }
    for (share, receive, lie, pressure, mapping) in [
        (true, true, false, None, 0),
        (true, true, true, None, 0),
        (false, true, false, None, 0),
        (true, false, false, None, 0),
        (false, true, false, Some((0, 0)), 0),
        (false, true, false, Some((2, 0)), 0),
        (false, true, true, Some((2, 0)), 0),
        (false, true, false, Some((0, 2)), 0),
        (true, true, false, None, 1),
        (true, true, false, None, 2),
        (true, true, false, None, 3),
        (true, true, false, None, 4),
        (true, true, false, None, 5),
        (true, true, false, None, 6),
    ] {
        assert_eq!(
            run(1, share, receive, lie, pressure, mapping),
            run(4, share, receive, lie, pressure, mapping)
        );
    }
}

#[test]
fn people_can_choose_to_design_and_assemble_carried_parts() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-design.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let mut idle = state.clone();
    std::sync::Arc::make_mut(
        idle.schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    )[0]
    .idle = 100;
    let idle = CoreHost::resume(idle).unwrap();
    assert!(idle.preview_personal_choices(&[]).unwrap().0.is_empty());
    let mut host = CoreHost::resume(state).unwrap();
    let preview = host.preview_personal_choices(&[]).unwrap();
    assert_eq!(preview.0[0].key.domain, 13);
    let mut stale = host.snapshot();
    stale.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenMechanicalDesign {
        meal_people: vec![],
        intents: std::sync::Arc::new(preview.0.clone()),
        remaining: 0,
    };
    let carried = stale
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == game_lots::Place::Person(1))
        .unwrap();
    *carried = game_lots::Container::new(carried.place, carried.capacity, vec![]).unwrap();
    let mut stale =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&stale).unwrap()).unwrap())
            .unwrap();
    let stale_run = stale.advance_continuous(1, &[]).unwrap();
    assert!(stale_run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.outcome == CoreChoiceOutcome::Stale))));
    assert!(
        stale
            .snapshot()
            .mechanics
            .unwrap()
            .world
            .apparatus
            .is_empty()
    );
    let run = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::MechanicalAssemblies(rows) if rows.len() == 1 && rows[0].accepted)));
    let state = host.snapshot();
    assert_eq!(state.mechanics.as_ref().unwrap().world.apparatus.len(), 1);
    assert_eq!(
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap()
            .snapshot(),
        state
    );
    let mut declined = state.clone();
    std::sync::Arc::make_mut(
        declined
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    )[0]
    .preferences
    .iter_mut()
    .find(|row| row.domain == 6)
    .unwrap()
    .enabled = false;
    assert!(
        CoreHost::resume(declined)
            .unwrap()
            .preview_personal_choices(&[])
            .unwrap()
            .0
            .is_empty()
    );
    let mut failure = CoreHost::resume(state.clone()).unwrap();
    let apparatus = &state.mechanics.as_ref().unwrap().world.apparatus[0];
    let failed_trial = game_mechanics::Experiment {
        actor: 1,
        apparatus: apparatus.id,
        output_part: apparatus.parts.last().unwrap().id,
        input_force: 100,
        input_distance: 100,
        load_force: 10_000,
    };
    assert_eq!(
        failure.experiment_mechanics(&[failed_trial], &[]).unwrap()[0].outcome,
        game_mechanics::Outcome::Stalled
    );
    let mut failed_memory = failure.snapshot();
    failed_memory.mechanics.as_mut().unwrap().memories[0].reactions =
        Some(game_economy::core_interval::MechanicalReactions {
            stalled: 100,
            moved: -100,
            ..Default::default()
        });
    assert_eq!(
        CoreHost::resume(failed_memory)
            .unwrap()
            .preview_personal_choices(&[])
            .unwrap()
            .0[0]
            .key
            .domain,
        6
    );
    let mut trial = CoreHost::resume(state).unwrap();
    let preview = trial.preview_personal_choices(&[]).unwrap();
    assert_eq!(preview.0[0].key.domain, 6);
    let run = trial.advance_continuous(900_000, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::MechanicalExperiments(rows) if rows.iter().any(|row| row.actor == 1))));
    let learned = trial.snapshot();
    assert!(
        !learned.mechanics.as_ref().unwrap().memories[0]
            .observations
            .is_empty()
    );
    assert_eq!(
        learned.mechanics.as_ref().unwrap().memories[0]
            .observations
            .last()
            .unwrap()
            .outcome,
        game_mechanics::Outcome::Moved
    );
    let mut disliked = learned.clone();
    disliked.mechanics.as_mut().unwrap().memories[0].reactions =
        Some(game_economy::core_interval::MechanicalReactions {
            moved: -100,
            ..Default::default()
        });
    let mut forgotten = disliked.clone();
    forgotten.mechanics.as_mut().unwrap().memories[0]
        .observations
        .clear();
    assert_eq!(
        CoreHost::resume(forgotten)
            .unwrap()
            .preview_personal_choices(&[])
            .unwrap()
            .0[0]
            .key
            .domain,
        6
    );
    assert!(
        CoreHost::resume(disliked)
            .unwrap()
            .preview_personal_choices(&[])
            .unwrap()
            .0
            .is_empty()
    );
    let mut enjoyed = learned;
    enjoyed.mechanics.as_mut().unwrap().memories[0].reactions =
        Some(game_economy::core_interval::MechanicalReactions {
            moved: 100,
            ..Default::default()
        });
    assert_eq!(
        CoreHost::resume(enjoyed)
            .unwrap()
            .preview_personal_choices(&[])
            .unwrap()
            .0[0]
            .key
            .domain,
        6
    );
}

#[test]
fn explicit_apparatus_assembly_uses_carried_parts_and_survives_reload() {
    use game_economy::core_interval::CoreHost;
    use game_mechanics::{Assembly, Experiment};
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-mechanics.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let mechanics = state.mechanics.as_mut().unwrap();
    let apparatus = mechanics.world.apparatus.remove(0);
    mechanics.policies.clear();
    mechanics.load_policies.clear();
    let request = Assembly {
        actor: 1,
        apparatus: apparatus.clone(),
        replica: None,
    };
    let mut host = CoreHost::resume(state).unwrap();
    let opening = host.snapshot();
    assert!(
        host.assemble_mechanical_apparatus(std::slice::from_ref(&request), &[1])
            .is_err()
    );
    let mut absent = request.clone();
    absent.actor = 2;
    assert!(host.assemble_mechanical_apparatus(&[absent], &[]).is_err());
    assert_eq!(opening, host.snapshot());
    let outcomes = host.assemble_mechanical_apparatus(&[request], &[]).unwrap();
    assert!(outcomes[0].accepted);
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(restored.snapshot(), host.snapshot());
    let experiment = Experiment {
        actor: 1,
        apparatus: apparatus.id,
        output_part: apparatus.parts[1].id,
        input_force: 100,
        input_distance: 100,
        load_force: 20,
    };
    assert_eq!(
        restored
            .experiment_mechanics(&[experiment], &[])
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn physical_mechanical_loads_compete_with_personal_activities() {
    use game_economy::core_interval::{
        CoreChoiceOutcome, CoreHost, CoreRunEvent, MechanicalLoadOutcome,
    };
    use game_lots::{Container, Place};
    fn run(choice: &str, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-personal-loads.toml"), &root.join("content")).unwrap().snapshot();
            let good = state.core.physical.goods.iter().find(|good| good.name == "timber").unwrap().id;
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            if choice == "carry" { people[0].preferences.iter_mut().find(|row| row.domain == 2).unwrap().bias = 100; }
            if choice == "idle" { people[0].idle = 100; }
            if choice == "empty" {
                let stock = state.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good }).unwrap();
                *stock = Container::new(stock.place, stock.capacity, vec![]).unwrap();
            }
            let mut host = CoreHost::resume(state).unwrap();
            let preview = host.preview_personal_choices(&[]).unwrap();
            let selected = preview.0.iter().find(|row| row.actor == 1).map(|row| row.key.domain);
            assert_eq!(selected, match choice { "carry" => Some(2), "idle" => None, _ => Some(12) });
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            let load = result.events.iter().find_map(|event| match event { CoreRunEvent::MechanicalLoads(rows) => Some(rows), _ => None });
            if choice == "load" || choice == "empty" {
                let outcome = if choice == "load" { MechanicalLoadOutcome::Moved } else { MechanicalLoadOutcome::Unavailable };
                assert_eq!(load.unwrap()[0].outcome, outcome);
                let choice_outcome = if choice == "load" { CoreChoiceOutcome::Accepted } else { CoreChoiceOutcome::Denied };
                assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == choice_outcome && row.key.is_some_and(|key| key.domain == 12)))));
            } else { assert!(load.is_none()); }
            let state = host.snapshot();
            let used = state.core.physical.custody.containers.iter().find(|row| row.place == Place::Inventory(1)).unwrap().used;
            assert_eq!(used, match choice { "load" => 2, "carry" => 1, _ => 0 });
            let restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(state, restored.snapshot());
            serde_json::to_value(state).unwrap()
        })
    }
    for choice in ["load", "carry", "idle", "empty"] {
        assert_eq!(run(choice, 1), run(choice, 4));
    }
}

#[test]
fn mechanical_loads_follow_personal_claim_choices_and_record_use() {
    use game_economy::core_interval::{CoreHost, MechanicalLoadOutcome, MechanicalLoadRequest};
    use game_lots::{Movement, Place};
    let root = root();
    let initial = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-mechanical-loads.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let good = initial
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "timber")
        .unwrap()
        .id;
    for disregard in [false, true] {
        let mut state = initial.clone();
        state.claims = Some(
            serde_json::from_value(serde_json::json!({
                "claims": [{"person": 2, "region": 1, "good": good}],
                "preferences": [{"person": 1, "disregard_others": disregard}]
            }))
            .unwrap(),
        );
        let mut host = CoreHost::resume(state).unwrap();
        let request = MechanicalLoadRequest {
            actor: 1,
            apparatus: 1,
            output_part: 1002,
            input_force: 100,
            input_distance: 100,
            required_travel: 10,
            process: None,
            movement: Movement {
                id: 0,
                from: Place::Stock { region: 1, good },
                to: Some(Place::Inventory(1)),
                good,
                quantity: 2,
                item: None,
                batch: None,
            },
        };
        let opening = host.snapshot();
        let result = host.move_mechanical_loads(&[request], &[]);
        if disregard {
            assert_eq!(result.unwrap()[0].outcome, MechanicalLoadOutcome::Moved);
            assert!(
                host.snapshot()
                    .claims
                    .unwrap()
                    .events
                    .iter()
                    .any(|event| event.person == 1 && event.claimant == 2 && event.witnessed)
            );
        } else {
            assert!(result.is_err());
            assert_eq!(host.snapshot(), opening);
        }
    }
}

#[test]
fn chosen_mechanical_loads_use_real_custody_and_physics() {
    use game_economy::core_interval::{CoreHost, MechanicalLoadOutcome, MechanicalLoadRequest};
    use game_lots::{Movement, Place};
    fn run(case: &str, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-mechanical-loads.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let good = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "timber")
                    .unwrap()
                    .id;
                if case == "stall" {
                    state.mechanics.as_mut().unwrap().load_materials[0].force_per_unit = 1000;
                }
                if case == "broken" {
                    state.mechanics.as_mut().unwrap().world.catalog.components[0].max_input_force =
                        50;
                }
                if case == "capacity" {
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter_mut()
                        .find(|row| row.place == Place::Inventory(1))
                        .unwrap()
                        .capacity = 1;
                }
                let mut host = CoreHost::resume(state).unwrap();
                let movement = Movement {
                    id: 0,
                    from: Place::Stock { region: 1, good },
                    to: Some(Place::Inventory(1)),
                    good,
                    quantity: if case == "unavailable" {
                        11
                    } else if case == "contested" {
                        6
                    } else {
                        2
                    },
                    item: None,
                    batch: None,
                };
                let request = |actor, apparatus, output_part| MechanicalLoadRequest {
                    actor,
                    apparatus,
                    output_part,
                    input_force: 100,
                    input_distance: 100,
                    required_travel: if case == "short" { 100 } else { 10 },
                    process: None,
                    movement,
                };
                let requests = if case == "contested" {
                    vec![request(1, 1, 1002), request(2, 2, 1004)]
                } else {
                    vec![request(1, 1, 1002)]
                };
                let before = host.snapshot();
                let mut invalid = requests[0];
                invalid.movement.to = Some(Place::Inventory(999));
                assert!(host.move_mechanical_loads(&[invalid], &[]).is_err());
                assert_eq!(host.snapshot(), before);
                if case == "moved" {
                    let mut attached = requests[0];
                    attached.movement.from = Place::Person(1);
                    attached.movement.quantity = 1;
                    attached.movement.item = Some(1001);
                    assert!(host.move_mechanical_loads(&[attached], &[]).is_err());
                    assert_eq!(host.snapshot(), before);
                }
                let results = host.move_mechanical_loads(&requests, &[]).unwrap();
                if case == "contested" {
                    assert_eq!(
                        results
                            .iter()
                            .filter(|row| row.outcome == MechanicalLoadOutcome::Moved)
                            .count(),
                        1
                    );
                    assert_eq!(
                        results
                            .iter()
                            .filter(|row| row.outcome == MechanicalLoadOutcome::Unavailable)
                            .count(),
                        1
                    );
                } else {
                    let expected = match case {
                        "moved" => MechanicalLoadOutcome::Moved,
                        "stall" => MechanicalLoadOutcome::Stalled,
                        "broken" => MechanicalLoadOutcome::Broken,
                        "short" => MechanicalLoadOutcome::InsufficientTravel,
                        _ => MechanicalLoadOutcome::Unavailable,
                    };
                    assert_eq!(results[0].outcome, expected);
                }
                let state = host.snapshot();
                let moved = if case == "moved" {
                    2
                } else if case == "contested" {
                    6
                } else {
                    0
                };
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Stock { region: 1, good })
                        .unwrap()
                        .used,
                    10 - moved
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Inventory(1))
                        .unwrap()
                        .used,
                    moved
                );
                let mechanics = state.mechanics.as_ref().unwrap();
                if case == "unavailable" || case == "capacity" {
                    assert!(mechanics.observations.is_empty());
                    assert_eq!(mechanics.world, before.mechanics.as_ref().unwrap().world);
                } else {
                    assert_eq!(mechanics.observations.len(), 1);
                }
                if case == "moved" {
                    assert_eq!(mechanics.observations[0].load_force, 20);
                }
                if case == "broken" {
                    assert!(mechanics.world.apparatus[0].parts[0].broken);
                }
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for case in [
        "moved",
        "stall",
        "broken",
        "short",
        "unavailable",
        "capacity",
        "contested",
    ] {
        assert_eq!(run(case, 1), run(case, 4));
    }
}

#[test]
fn compatible_fields_exchange_pollen_into_real_seed_lineages() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    fn run(workers: usize, world_seed: u64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-cross-field-pollen.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                for _ in 0..5 {
                    if host
                        .snapshot()
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings
                        .len()
                        == 2
                    {
                        break;
                    }
                    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                }
                let mut state = host.snapshot();
                state.core.seed = world_seed;
                let agriculture = state.agriculture.as_mut().unwrap();
                assert_eq!(agriculture.provenance.as_ref().unwrap().plantings.len(), 2);
                for policy in &mut agriculture.policies {
                    policy.willing = false;
                }
                for field in &mut agriculture.fields {
                    assert_eq!(field.phase, Phase::Growing);
                    field.remaining = 1;
                }
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let agriculture = state.agriculture.as_ref().unwrap();
                assert!(
                    agriculture
                        .fields
                        .iter()
                        .all(|field| field.phase == Phase::Ripe)
                );
                let records = &agriculture.provenance.as_ref().unwrap().plantings;
                assert_eq!(records.len(), 2);
                let mut parents: Vec<_> = records
                    .iter()
                    .map(|row| row.seeds[0].batch.unwrap())
                    .collect();
                parents.sort_unstable();
                assert_eq!(parents, vec![11, 12]);
                for record in records.iter() {
                    let offspring = record.offspring.as_ref().unwrap();
                    assert_eq!(offspring.len(), 1);
                    assert_eq!(offspring[0].parent, record.seeds[0].batch);
                    assert!(matches!(offspring[0].pollen_parent, Some(11 | 12)));
                }
                let children: Vec<_> = records
                    .iter()
                    .map(|row| row.offspring.as_ref().unwrap()[0].batch)
                    .collect();
                let mut harvesting = state.clone();
                for policy in &mut harvesting.agriculture.as_mut().unwrap().policies {
                    policy.willing = true;
                }
                let mut harvesting = CoreHost::resume(harvesting).unwrap();
                assert_eq!(
                    harvesting
                        .advance_continuous(1_800_000, &[])
                        .unwrap()
                        .failure,
                    None
                );
                let harvested = harvesting.snapshot();
                for child in children {
                    assert!(
                        harvested
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .any(|container| container
                                .lots
                                .iter()
                                .any(|lot| lot.batch == Some(child) && lot.quantity > 0))
                    );
                }
                assert_eq!(
                    CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                    )
                    .unwrap()
                    .snapshot(),
                    state
                );
                serde_json::to_value(state).unwrap()
            })
    }
    let mut observed_cross = false;
    for seed in 0..8 {
        let state = run(1, seed);
        assert_eq!(state, run(4, seed));
        let records = state["agriculture"]["provenance"]["plantings"]
            .as_array()
            .unwrap();
        observed_cross |= records
            .iter()
            .any(|row| row["offspring"][0]["parent"] != row["offspring"][0]["pollen_parent"]);
    }
    assert!(observed_cross);
}

#[test]
fn planted_seed_cohorts_can_cross_and_preserve_both_lineages() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    use game_lots::Place;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-crossing.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let planted = host.snapshot();
                let farm = planted.agriculture.as_ref().unwrap();
                let seed = farm
                    .crops
                    .iter()
                    .find(|crop| crop.id == farm.fields[0].crop)
                    .unwrap()
                    .seed;
                assert_eq!(
                    farm.provenance.as_ref().unwrap().plantings[0]
                        .seeds
                        .iter()
                        .map(|lot| (lot.batch, lot.quantity))
                        .collect::<Vec<_>>(),
                    vec![(Some(11), 5), (Some(12), 5)]
                );
                for _ in 0..100 {
                    if host.snapshot().agriculture.as_ref().unwrap().fields[0].phase == Phase::Ripe
                    {
                        break;
                    }
                    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                }
                let mut ripe = host.snapshot();
                let farm = ripe.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Ripe);
                let children = farm.provenance.as_ref().unwrap().plantings[0]
                    .offspring
                    .clone()
                    .unwrap();
                assert_eq!(children.len(), 2);
                assert_eq!(
                    (
                        children[0].batch,
                        children[0].parent,
                        children[0].pollen_parent,
                        children[0].alleles
                    ),
                    (13, Some(11), Some(12), Some([0, 1000]))
                );
                assert!(children.iter().all(|child| child.recombined));
                ripe.core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1;
                let mut host = CoreHost::resume(ripe).unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let mut failed = host.snapshot();
                assert_eq!(
                    failed
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings[0]
                        .offspring
                        .as_ref()
                        .unwrap(),
                    &children
                );
                failed
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1000;
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&failed).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let farm = state.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Fallow);
                let genetics = farm.provenance.as_ref().unwrap().genetics.as_ref().unwrap();
                assert_eq!(genetics.alleles(13), Some([0, 1000]));
                let lots = &state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap()
                    .lots;
                assert_eq!(
                    lots.iter()
                        .map(|lot| (lot.batch, lot.quantity))
                        .collect::<Vec<_>>(),
                    vec![(Some(13), 5), (Some(14), 5)]
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let next = host.snapshot();
                let farm = next.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Growing);
                let crop = farm
                    .crops
                    .iter()
                    .find(|crop| crop.id == farm.fields[0].crop)
                    .unwrap();
                let provenance = farm.provenance.as_ref().unwrap();
                let planted = &provenance.plantings[0].seeds;
                assert_eq!(
                    planted.iter().map(|lot| lot.batch).collect::<Vec<_>>(),
                    vec![Some(13), Some(14)]
                );
                assert_eq!(
                    farm.fields[0].remaining,
                    provenance
                        .genetics
                        .as_ref()
                        .unwrap()
                        .duration(crop.growth_ticks, planted)
                );
                assert_ne!(farm.fields[0].remaining, crop.growth_ticks);
                serde_json::to_value(next).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn seed_preferences_learn_only_from_personally_observed_successful_harvests() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::{Phase, Policy};
    use game_lots::Place;
    fn run(reaction: Option<i64>, harvester: u64, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-learning.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let profiles = std::sync::Arc::make_mut(
                    &mut state
                        .agriculture
                        .as_mut()
                        .unwrap()
                        .provenance
                        .as_mut()
                        .unwrap()
                        .profiles,
                );
                profiles[0].harvest_reaction = reaction;
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                assert_eq!(
                    host.snapshot()
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings[0]
                        .planter,
                    Some(1)
                );
                for _ in 0..100 {
                    if host.snapshot().agriculture.as_ref().unwrap().fields[0].phase == Phase::Ripe
                    {
                        break;
                    }
                    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                }
                let mut ripe = host.snapshot();
                let farm = ripe.agriculture.as_mut().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Ripe);
                let seed = farm
                    .crops
                    .iter()
                    .find(|crop| crop.id == farm.fields[0].crop)
                    .unwrap()
                    .seed;
                if harvester == 2 {
                    farm.policies[0].willing = false;
                    farm.policies.push(Policy {
                        person: 2,
                        willing: true,
                        hunger_limit: None,
                        pressured_by: None,
                        pressure_threshold: None,
                    });
                }
                ripe.core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1;
                let mut blocked = CoreHost::resume(ripe).unwrap();
                assert_eq!(
                    blocked.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let mut failed = blocked.snapshot();
                let farm = failed.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Ripe);
                assert!(
                    farm.provenance
                        .as_ref()
                        .unwrap()
                        .profiles
                        .iter()
                        .all(|profile| profile.preferences.len() == 1)
                );
                failed
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1000;
                let mut host = CoreHost::resume(failed).unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let harvested = host.snapshot();
                let farm = harvested.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Fallow);
                let profiles = &farm.provenance.as_ref().unwrap().profiles;
                let child = profiles[0]
                    .preferences
                    .iter()
                    .find(|preference| preference.batch == 12);
                assert_eq!(
                    child.map(|preference| preference.value),
                    if harvester == 1 {
                        reaction.map(|value| 10 + value)
                    } else {
                        None
                    }
                );
                assert!(
                    profiles[1]
                        .preferences
                        .iter()
                        .all(|preference| preference.batch != 12)
                );
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&harvested).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let result = restored.snapshot();
                let farm = result.agriculture.as_ref().unwrap();
                if harvester == 1 && reaction == Some(10) {
                    assert_eq!(farm.fields[0].phase, Phase::Growing);
                    assert_eq!(
                        farm.provenance.as_ref().unwrap().plantings[0].seeds[0].batch,
                        Some(12)
                    );
                } else {
                    assert_eq!(farm.fields[0].phase, Phase::Fallow);
                }
                serde_json::to_value(result).unwrap()
            })
    }
    for (reaction, harvester) in [(Some(10), 1), (Some(-20), 1), (None, 1), (Some(10), 2)] {
        assert_eq!(run(reaction, harvester, 1), run(reaction, harvester, 4));
    }
}

#[test]
fn chosen_cultivation_can_disregard_another_persons_claim() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_personal_choice::{Person, Preference};
    fn run(disregard: bool, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-cultivation-requests.toml"), &root.join("content")).unwrap().snapshot();
            state.agriculture.as_mut().unwrap().requests = None;
            state.claims.as_mut().unwrap().preferences.push(serde_json::from_value(serde_json::json!({"person": 2, "disregard_others": disregard})).unwrap());
            let mut host = CoreHost::resume(state).unwrap();
            host.enable_personal_choices(vec![Person { id: 2, idle: 0, act_on_tie: false, preferences: vec![Preference { domain: 11, enabled: true, bias: 10, weight: 0 }], actions: vec![] }]).unwrap();
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let result = host.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(result.failure, None);
            let expected = if disregard { CoreChoiceOutcome::Accepted } else { CoreChoiceOutcome::Stale };
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == expected))));
            let state = host.snapshot();
            assert_eq!(state.agriculture.as_ref().unwrap().fields[0].phase, if disregard { Phase::Growing } else { Phase::Fallow });
            if disregard { assert!(state.claims.as_ref().unwrap().field_events.iter().any(|event| event.person == 2 && event.claimant == 1)); }
            serde_json::to_value(state).unwrap()
        })
    }
    for disregard in [false, true] {
        assert_eq!(run(disregard, 1), run(disregard, 4));
    }
}

#[test]
fn authored_personal_cultivation_runs_in_the_interval_host() {
    use game_economy_agriculture::Phase;
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-cultivation.toml"),
        &root.join("content"),
    )
    .unwrap();
    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
    assert_eq!(
        host.snapshot().agriculture.unwrap().fields[0].phase,
        Phase::Growing
    );
}

#[test]
fn a_person_can_cancel_a_pending_cultivation_intention() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost};
    use game_economy_agriculture::Phase;
    use game_lots::Place;
    use game_personal_choice::{Person, Preference};
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-seed-choice.toml"),
        &root.join("content"),
    )
    .unwrap();
    host.enable_personal_choices(vec![Person {
        id: 1,
        idle: 0,
        act_on_tie: false,
        preferences: vec![Preference {
            domain: 11,
            enabled: true,
            bias: 10,
            weight: 0,
        }],
        actions: vec![],
    }])
    .unwrap();
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    let event = host.cancel_cultivation_intention(1).unwrap().unwrap();
    assert_eq!(event.outcome, CoreChoiceOutcome::Cancelled);
    assert!(host.cancel_cultivation_intention(1).unwrap().is_none());
    let state = host.snapshot();
    assert!(
        state
            .schedule
            .as_ref()
            .unwrap()
            .pending_cultivation
            .is_empty()
    );
    let mut restored =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap();
    assert_eq!(
        restored.advance_continuous(899_999, &[]).unwrap().failure,
        None
    );
    let state = restored.snapshot();
    let farm = state.agriculture.as_ref().unwrap();
    assert_eq!(farm.fields[0].phase, Phase::Fallow);
    let seed = farm
        .crops
        .iter()
        .find(|crop| crop.id == farm.fields[0].crop)
        .unwrap()
        .seed;
    assert_eq!(
        state
            .core
            .physical
            .custody
            .containers
            .iter()
            .find(|row| row.place
                == Place::Stock {
                    region: 1,
                    good: seed
                })
            .unwrap()
            .used,
        20
    );
}

#[test]
fn chosen_cultivation_actions_compete_for_real_seed() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_lots::{Container, Place};
    use game_personal_choice::{ActionPreference, Key, Person, Preference};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-cultivation-requests.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                state.claims = None;
                let farm = state.agriculture.as_mut().unwrap();
                farm.requests = None;
                let mut field = farm.fields[0].clone();
                field.id = 2;
                farm.fields.push(field);
                let seed = farm
                    .crops
                    .iter()
                    .find(|crop| crop.id == farm.fields[0].crop)
                    .unwrap()
                    .seed;
                let stock = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: seed,
                            }
                    })
                    .unwrap();
                let mut lot = stock.lots[0].clone();
                lot.quantity = 10;
                *stock = Container::new(stock.place, stock.capacity, vec![lot]).unwrap();
                let mut host = CoreHost::resume(state).unwrap();
                host.enable_personal_choices(
                    (1..=2)
                        .map(|id| Person {
                            id,
                            idle: 0,
                            act_on_tie: false,
                            preferences: vec![Preference {
                                domain: 11,
                                enabled: true,
                                bias: 10,
                                weight: 0,
                            }],
                            actions: vec![ActionPreference {
                                key: Key {
                                    domain: 11,
                                    action: id,
                                },
                                enabled: true,
                                bias: 100,
                            }],
                        })
                        .collect(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(
                    host.snapshot()
                        .schedule
                        .as_ref()
                        .unwrap()
                        .pending_cultivation
                        .len(),
                    2
                );
                let result = host.advance_continuous(899_999, &[]).unwrap();
                assert_eq!(result.failure, None);
                let outcomes: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .filter(|row| {
                        row.tick == 0
                            && row.offset_millis == 900_000
                            && row.key.is_some_and(|key| key.domain == 11)
                    })
                    .collect();
                assert_eq!(
                    outcomes
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Accepted)
                        .count(),
                    1
                );
                assert_eq!(
                    outcomes
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Denied)
                        .count(),
                    1
                );
                let state = host.snapshot();
                assert_eq!(
                    state
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .fields
                        .iter()
                        .filter(|field| field.phase == Phase::Growing)
                        .count(),
                    1
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place
                            == Place::Stock {
                                region: 1,
                                good: seed
                            })
                        .unwrap()
                        .used,
                    0
                );
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_can_choose_to_harvest_a_ripe_field() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_personal_choice::{Person, Preference};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-seed-choice.toml"), &root.join("content")).unwrap();
            assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
            let mut state = host.snapshot();
            assert_eq!(state.agriculture.as_ref().unwrap().fields[0].phase, Phase::Growing);
            state.agriculture.as_mut().unwrap().policies[0].willing = false;
            let mut host = CoreHost::resume(state).unwrap();
            for _ in 0..100 {
                if host.snapshot().agriculture.as_ref().unwrap().fields[0].phase == Phase::Ripe { break; }
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
            }
            assert_eq!(host.snapshot().agriculture.as_ref().unwrap().fields[0].phase, Phase::Ripe);
            host.enable_personal_choices(vec![Person { id: 1, idle: 0, act_on_tie: false, preferences: vec![Preference { domain: 11, enabled: true, bias: 10, weight: 0 }], actions: vec![] }]).unwrap();
            for _ in 0..3 {
                if !host.snapshot().schedule.as_ref().unwrap().pending_cultivation.is_empty() { break; }
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
            }
            let pending = host.snapshot();
            assert_eq!(pending.schedule.as_ref().unwrap().pending_cultivation[0].phase, Phase::Ripe);
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&pending).unwrap()).unwrap()).unwrap();
            let result = restored.advance_continuous(900_000, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Accepted))));
            let state = restored.snapshot();
            assert_eq!(state.agriculture.as_ref().unwrap().fields[0].phase, Phase::Fallow);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn cultivation_competes_with_other_personal_activities() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_lots::Place;
    use game_personal_choice::Preference;
    fn run(farm_bias: i64, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-personal-choices.toml"), &root.join("content")).unwrap().snapshot();
            let farm_state = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-seed-choice.toml"), &root.join("content")).unwrap().snapshot();
            let farm = farm_state.agriculture.unwrap();
            let seed = farm.crops.iter().find(|crop| crop.id == farm.fields[0].crop).unwrap().seed;
            let place = Place::Stock { region: 1, good: seed };
            let stock = farm_state.core.physical.custody.containers.into_iter().find(|row| row.place == place).unwrap();
            let containers = &mut state.core.physical.custody.containers;
            if let Some(index) = containers.iter().position(|row| row.place == place) { containers[index] = stock; } else { containers.push(stock); containers.sort_unstable_by_key(|row| row.place); }
            state.agriculture = Some(farm);
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            people[0].preferences.push(Preference { domain: 11, enabled: true, bias: farm_bias, weight: 0 });
            let mut host = CoreHost::resume(state).unwrap();
            let (selected, _) = host.preview_personal_choices(&[]).unwrap();
            assert_eq!(selected.iter().find(|row| row.actor == 1).unwrap().key.domain, if farm_bias > 10 { 11 } else { 1 });
            let first = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(first.failure, None);
            let built = first.events.iter().any(|event| matches!(event, CoreRunEvent::Construction { events: rows, .. } if rows.iter().any(|row| row.person == 1)));
            assert_eq!(built, farm_bias < 10);
            assert_eq!(host.snapshot().schedule.as_ref().unwrap().pending_cultivation.len(), usize::from(farm_bias > 10));
            let result = host.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert_eq!(host.snapshot().agriculture.as_ref().unwrap().fields[0].phase, if farm_bias > 10 { Phase::Growing } else { Phase::Fallow });
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    for bias in [0, 20] {
        assert_eq!(run(bias, 1), run(bias, 4));
    }
}

#[test]
fn competing_personal_cultivation_intentions_reserve_one_field() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_personal_choice::{Person, Preference};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut snapshot = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-cultivation-requests.toml"), &root.join("content")).unwrap().snapshot();
            snapshot.agriculture.as_mut().unwrap().requests = None;
            // Both people may independently use the field for this test.
            snapshot.claims = None;
            let mut host = CoreHost::resume(snapshot).unwrap();
            host.enable_personal_choices((1..=2).map(|id| Person { id, idle: 0, act_on_tie: false, preferences: vec![Preference { domain: 11, enabled: true, bias: 10, weight: 0 }], actions: vec![] }).collect()).unwrap();
            assert_eq!(host.preview_personal_choices(&[]).unwrap().0.len(), 2);
            let first = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(first.failure, None);
            let choices: Vec<_> = first.events.iter().filter_map(|event| match event { CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()), _ => None }).flatten().filter(|row| row.key.is_some_and(|key| key.domain == 11)).collect();
            assert_eq!(choices.iter().filter(|row| row.outcome == CoreChoiceOutcome::Pending).count(), 1);
            assert_eq!(choices.iter().filter(|row| row.outcome == CoreChoiceOutcome::Denied).count(), 1);
            assert_eq!(host.snapshot().schedule.as_ref().unwrap().pending_cultivation.len(), 1);
            let result = host.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.outcome == CoreChoiceOutcome::Accepted))));
            assert_eq!(host.snapshot().agriculture.as_ref().unwrap().fields[0].phase, Phase::Growing);
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn cultivation_intention_becomes_stale_when_the_actor_dies() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_economy_agriculture::Phase;
    use game_personal_choice::{Person, Preference};
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-seed-choice.toml"),
        &root.join("content"),
    )
    .unwrap();
    host.enable_personal_choices(vec![Person {
        id: 1,
        idle: 0,
        act_on_tie: false,
        preferences: vec![Preference {
            domain: 11,
            enabled: true,
            bias: 10,
            weight: 0,
        }],
        actions: vec![],
    }])
    .unwrap();
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    let mut state = host.snapshot();
    assert_eq!(
        state.schedule.as_ref().unwrap().pending_cultivation.len(),
        1
    );
    state.core.people[0].health = 0;
    let mut restored = CoreHost::resume(state).unwrap();
    let result = restored.advance_continuous(899_999, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
    assert_eq!(
        restored.snapshot().agriculture.unwrap().fields[0].phase,
        Phase::Fallow
    );
}

#[test]
fn cultivation_opportunities_preserve_personal_seed_choice_without_reserving_stock() {
    use game_economy::core_interval::CoreHost;
    use game_lots::{Container, Place};
    let root = root();
    let mut snapshot = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-seed-choice.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let farm = snapshot.agriculture.as_ref().unwrap();
    let seed = farm
        .crops
        .iter()
        .find(|crop| crop.id == farm.fields[0].crop)
        .unwrap()
        .seed;
    let stock = snapshot
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| {
            row.place
                == Place::Stock {
                    region: 1,
                    good: seed,
                }
        })
        .unwrap();
    *stock = Container::new(stock.place, stock.capacity, vec![]).unwrap();
    let host = CoreHost::resume(snapshot.clone()).unwrap();
    let options = host.preview_cultivation_opportunities(&[1], &[]).unwrap();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0].planting.unwrap().batch, Some(12));
    assert!(
        host.preview_cultivation_opportunities(&[1], &[1])
            .unwrap()
            .is_empty()
    );
    assert_eq!(host.snapshot(), snapshot);
}

#[test]
fn soil_amendment_choices_settle_atomically_in_the_interval_host() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::soil::FieldSoil;
    use game_lots::{Container, Place};

    fn run(second_limit: Option<u32>, second_willing: bool, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-soil-improvement.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                for person in &mut state.core.people {
                    person.hunger = 35;
                }
                let farm = state.agriculture.as_mut().unwrap();
                farm.requests = None;
                let mut field = farm.fields[0].clone();
                field.id = 2;
                farm.fields.push(field);
                let soil = farm.soil.as_mut().unwrap();
                soil.fields.push(FieldSoil {
                    field: 2,
                    fertility: 50,
                });
                let amendment = soil.amendment.as_mut().unwrap();
                let mut choice = amendment.choices[0].clone();
                choice.person = 2;
                choice.field = 2;
                choice.hunger_limit = second_limit;
                choice.willing = second_willing;
                amendment.choices.push(choice);
                let good = amendment.good;
                let stock = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good })
                    .unwrap();
                let mut lot = stock.lots[0].clone();
                lot.quantity = 10;
                *stock = Container::new(stock.place, stock.capacity, vec![lot]).unwrap();
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let result = host.snapshot();
                let soil = result.agriculture.as_ref().unwrap().soil.as_ref().unwrap();
                let events = &soil.amendment.as_ref().unwrap().events;
                let second_attempts =
                    second_willing && second_limit.is_none_or(|limit| limit >= 35);
                assert_eq!(events.len(), if second_attempts { 2 } else { 1 });
                assert_eq!(events.iter().filter(|event| event.accepted).count(), 1);
                assert_eq!(
                    soil.fields.iter().map(|row| row.fertility).sum::<u64>(),
                    135
                );
                assert_eq!(
                    result
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Stock { region: 1, good })
                        .unwrap()
                        .used,
                    0
                );
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(result, restored.snapshot());
                serde_json::to_value(result).unwrap()
            })
    }
    for (limit, willing) in [(None, true), (Some(20), true), (None, false)] {
        assert_eq!(run(limit, willing, 1), run(limit, willing, 4));
    }
}

#[test]
fn hungry_people_choose_watering_individually() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    fn run(limit: Option<u32>, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-irrigation.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                for person in &mut state.core.people {
                    person.hunger = 35;
                }
                let farm = state.agriculture.as_mut().unwrap();
                farm.policies.clear();
                for field in &mut farm.fields {
                    field.phase = Phase::Growing;
                    field.remaining = 5;
                }
                let irrigation = state.irrigation.as_mut().unwrap();
                irrigation.choices.truncate(1);
                irrigation.choices[0].hunger_limit = limit;
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let result = host.snapshot();
                let accepted = result
                    .irrigation
                    .as_ref()
                    .unwrap()
                    .events
                    .iter()
                    .any(|event| event.accepted);
                assert_eq!(
                    accepted,
                    limit.is_none_or(|value| value >= 35),
                    "limit={limit:?}"
                );
                serde_json::to_value(result).unwrap()
            })
    }
    for limit in [None, Some(20), Some(40)] {
        assert_eq!(run(limit, 1), run(limit, 4));
    }
}
#[test]
fn hungry_people_can_ask_for_and_choose_cultivation_help() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;

    fn run(help_value: i64, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-cultivation-requests.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                for person in &mut state.core.people {
                    person.hunger = 35;
                }
                state
                    .agriculture
                    .as_mut()
                    .unwrap()
                    .requests
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .help_value = help_value;
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                assert_eq!(
                    host.snapshot()
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .requests
                        .as_ref()
                        .unwrap()
                        .pending
                        .len(),
                    1
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let result = host.snapshot();
                assert_eq!(
                    result.agriculture.as_ref().unwrap().fields[0].phase,
                    if help_value >= 1 {
                        Phase::Growing
                    } else {
                        Phase::Fallow
                    }
                );
                serde_json::to_value(result).unwrap()
            })
    }
    for value in [0, 1] {
        assert_eq!(run(value, 1), run(value, 4));
    }
}

#[test]
fn hungry_farmers_follow_their_own_inclination() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;

    fn run(limit: Option<u32>, willing: bool, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-reproduction.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                state.core.people[0].hunger = 40;
                let farm = state.agriculture.as_mut().unwrap();
                assert_eq!(farm.max_hunger, 20);
                farm.policies[0].hunger_limit = limit;
                farm.policies[0].willing = willing;
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let result = host.snapshot();
                let phase = result.agriculture.as_ref().unwrap().fields[0].phase;
                let expected = if willing && limit.is_none_or(|value| value >= 40) {
                    Phase::Growing
                } else {
                    Phase::Fallow
                };
                assert_eq!(phase, expected);
                serde_json::to_value(result).unwrap()
            })
    }
    for (limit, willing) in [
        (None, true),
        (Some(20), true),
        (Some(40), true),
        (None, false),
    ] {
        assert_eq!(run(limit, willing, 1), run(limit, willing, 4));
    }
}

#[test]
fn clonal_seed_offspring_mutate_once_and_survive_failed_harvests() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    use game_lots::Place;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-reproduction.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                assert_eq!(opening.core.physical.custody.next_batch, Some(12));
                let crop = opening
                    .agriculture
                    .as_ref()
                    .unwrap()
                    .crops
                    .iter()
                    .find(|crop| crop.id == opening.agriculture.as_ref().unwrap().fields[0].crop)
                    .unwrap()
                    .clone();
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                for _ in 0..100 {
                    if host.snapshot().agriculture.as_ref().unwrap().fields[0].phase == Phase::Ripe
                    {
                        break;
                    }
                    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                }
                let mut ripe = host.snapshot();
                assert_eq!(
                    ripe.agriculture.as_ref().unwrap().fields[0].phase,
                    Phase::Ripe
                );
                assert_eq!(ripe.core.physical.custody.next_batch, Some(13));
                let children = ripe
                    .agriculture
                    .as_ref()
                    .unwrap()
                    .provenance
                    .as_ref()
                    .unwrap()
                    .plantings[0]
                    .offspring
                    .clone()
                    .unwrap();
                assert_eq!(children.len(), 1);
                assert_eq!(
                    (children[0].batch, children[0].parent, children[0].quantity),
                    (12, Some(11), 10)
                );
                assert_ne!(children[0].alleles, Some([500, 500]));
                ripe.core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: crop.seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1;
                let mut blocked = CoreHost::resume(ripe).unwrap();
                for _ in 0..2 {
                    assert_eq!(
                        blocked.advance_continuous(900_000, &[]).unwrap().failure,
                        None
                    );
                    let failed = blocked.snapshot();
                    assert_eq!(failed.core.physical.custody.next_batch, Some(13));
                    assert_eq!(
                        failed
                            .agriculture
                            .as_ref()
                            .unwrap()
                            .provenance
                            .as_ref()
                            .unwrap()
                            .plantings[0]
                            .offspring
                            .as_ref()
                            .unwrap(),
                        &children
                    );
                    assert_eq!(
                        failed
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .find(|row| row.place
                                == Place::Stock {
                                    region: 1,
                                    good: crop.seed
                                })
                            .unwrap()
                            .used,
                        0
                    );
                    assert_eq!(
                        failed
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .find(|row| row.place
                                == Place::Stock {
                                    region: 1,
                                    good: crop.output
                                })
                            .unwrap()
                            .used,
                        0
                    );
                }
                let mut retry = blocked.snapshot();
                retry
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: crop.seed,
                            }
                    })
                    .unwrap()
                    .capacity = 1000;
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&retry).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let harvested = host.snapshot();
                assert_eq!(
                    harvested.agriculture.as_ref().unwrap().fields[0].phase,
                    Phase::Fallow
                );
                let seed_stock = harvested
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: crop.seed,
                            }
                    })
                    .unwrap();
                assert_eq!(
                    seed_stock
                        .lots
                        .iter()
                        .map(|lot| (lot.batch, lot.quantity))
                        .collect::<Vec<_>>(),
                    vec![(Some(12), 10)]
                );
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let second = host.snapshot();
                let farm = second.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Growing);
                let planting = &farm.provenance.as_ref().unwrap().plantings[0];
                assert_eq!(planting.seeds[0].batch, Some(12));
                assert_eq!(
                    farm.provenance
                        .as_ref()
                        .unwrap()
                        .genetics
                        .as_ref()
                        .unwrap()
                        .alleles(12),
                    children[0].alleles
                );
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&second).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(second, restored.snapshot());
                serde_json::to_value(second).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn elapsed_field_drying_pauses_growth_across_resume_and_physical_boundaries() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;

    let root = root();
    let mut source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-seasonal-seeds.toml"))
            .unwrap()
            .replacen(
                "[cultivation]",
                "[cultivation]\ngrowth_unit_millis = 1000",
                1,
            )
            .replacen(
                "[environment]",
                "[environment]\nseason_unit_millis = 1000",
                1,
            );
    source.push_str(
        "\n[irrigation]\nwater = 'fresh-water'\ncapacity = 2\nminimum_growth = 1\n\
         evaporation = 1\nevaporation_period_millis = 1000000\n\
         moisture = [{ field = 1, amount = 2 }]\n",
    );
    let path =
        std::env::temp_dir().join(format!("legacy-elapsed-drying-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut host = loaded.unwrap();
    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
    let mut opening = host.snapshot();
    opening.schedule = None;
    opening.core.physical.work_interval = None;
    let irrigation = opening.irrigation.as_mut().unwrap();
    assert_eq!(irrigation.moisture[0].amount, 2);
    assert_eq!(irrigation.moisture[0].evaporation_remainder, 900_000);
    irrigation.evaporation_period_millis = Some(200);
    irrigation.moisture[0].evaporation_remainder = 0;
    let agriculture = opening.agriculture.as_mut().unwrap();
    assert_eq!(agriculture.fields[0].phase, Phase::Growing);
    agriculture.fields[0].remaining = 1;

    let run = |quantum: u64, chunk: u64, workers: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut start = opening.clone();
                start.core.physical.tick_millis = quantum;
                let mut host = CoreHost::begin(start, &[]).unwrap();
                let deadline = host.next_deadline(None).unwrap();
                assert_eq!(deadline.after_millis, 400);
                assert!(deadline.dry_field);
                let mut elapsed = 0;
                let mut wet_growth = None;
                for target in [275, 400, 1000] {
                    while elapsed < target {
                        let progressed = host.progress(chunk.min(target - elapsed)).unwrap();
                        assert!(progressed > 0);
                        elapsed += progressed;
                        if elapsed % quantum == 0 {
                            host.settle().unwrap();
                            host = CoreHost::begin(host.snapshot(), &[]).unwrap();
                        }
                    }
                    let state = host.snapshot();
                    let field = &state.irrigation.as_ref().unwrap().moisture[0];
                    let agriculture = state.agriculture.as_ref().unwrap();
                    assert_eq!(agriculture.fields[0].phase, Phase::Growing);
                    assert_eq!(agriculture.fields[0].remaining, 1);
                    let growth = &agriculture.growth_clock.as_ref().unwrap().remainders;
                    if target == 275 {
                        assert_eq!((field.amount, field.evaporation_remainder), (1, 75));
                        assert_eq!(host.next_deadline(None).unwrap().after_millis, 125);
                    } else {
                        assert_eq!((field.amount, field.evaporation_remainder), (0, 0));
                        assert!(!growth.is_empty());
                        assert_eq!(wet_growth.get_or_insert_with(|| growth.clone()), growth);
                    }
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                    )
                    .unwrap();
                }
                wet_growth.unwrap()
            })
    };
    assert_eq!(run(1000, 1000, 1), run(700, 31, 4));
}

#[test]
fn elapsed_crop_growth_integrates_seasons_and_allocates_seed_batches_at_ripening() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;

    fn run(quantum: u64, chunk: u64, workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let source = std::fs::read_to_string(
                    root.join("content/scenarios/economy-core-seasonal-seeds.toml"),
                )
                .unwrap()
                .replacen(
                    "[cultivation]",
                    "[cultivation]\ngrowth_unit_millis = 1000",
                    1,
                )
                .replacen(
                    "[environment]",
                    "[environment]\nseason_unit_millis = 1",
                    1,
                );
                let path = std::env::temp_dir().join(format!(
                    "legacy-elapsed-crop-{}-{quantum}.toml",
                    std::process::id()
                ));
                std::fs::write(&path, source).unwrap();
                let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
                std::fs::remove_file(path).unwrap();
                let mut host = loaded.unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                let mut opening = host.snapshot();
                assert_eq!(opening.core.boundary_millis, Some(900_000));
                opening.schedule = None;
                opening.core.physical.work_interval = None;
                opening.core.physical.tick_millis = quantum;
                let environment = opening.environment.as_mut().unwrap();
                environment.season_unit_millis = Some(1);
                let warm = &mut environment.seasons[0];
                warm.duration = 600;
                let mut cold = warm.clone();
                cold.name = "cold".into();
                cold.duration = 200;
                cold.tending_allowed = false;
                environment.seasons.push(cold);
                let agriculture = opening.agriculture.as_mut().unwrap();
                assert_eq!(agriculture.growth_clock.as_ref().unwrap().unit_millis, 1000);
                assert_eq!(agriculture.fields[0].phase, Phase::Growing);
                agriculture.fields[0].remaining = 1;
                let provenance = agriculture.provenance.as_ref().unwrap();
                assert_eq!(provenance.plantings[0].seeds[0].batch, Some(12));
                assert_eq!(provenance.plantings[0].planted_at_millis, Some(900_000));
                let rates = agriculture
                    .elapsed_growth_rates(Some(&environment.seasons[0]), None)
                    .unwrap()
                    .unwrap();
                let draft = agriculture
                    .stage_elapsed_growth(rates, 1, 7)
                    .unwrap()
                    .resolve(None)
                    .unwrap();
                let mut changed = agriculture.clone();
                changed.fields[0].remaining += 1;
                assert!(draft.validate(&changed).is_err());
                let first_batch = opening.core.physical.custody.next_batch.unwrap();
                let mut host = CoreHost::begin(opening, &[]).unwrap();
                let mut elapsed = 0;
                for end in [650, 866, 867] {
                    while elapsed < end {
                        let step = host.progress(chunk.min(end - elapsed)).unwrap();
                        assert!(step > 0);
                        elapsed += step;
                        if elapsed % quantum == 0 {
                            host.settle().unwrap();
                            host = CoreHost::begin(host.snapshot(), &[]).unwrap();
                        }
                    }
                    let state = host.snapshot();
                    if end < 867 {
                        let field = &state.agriculture.as_ref().unwrap().fields[0];
                        assert_eq!(field.phase, Phase::Growing);
                        assert_eq!(state.core.physical.custody.next_batch, Some(first_batch));
                    }
                    host = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                    )
                    .unwrap();
                }
                let state = host.snapshot();
                let agriculture = state.agriculture.unwrap();
                assert_eq!(agriculture.fields[0].phase, Phase::Ripe);
                assert!(agriculture.growth_clock.unwrap().remainders.is_empty());
                let provenance = agriculture.provenance.unwrap();
                let offspring = provenance.plantings[0].offspring.as_ref().unwrap();
                let next_batch = state.core.physical.custody.next_batch.unwrap();
                assert!(next_batch > first_batch);
                assert!(
                    offspring
                        .iter()
                        .all(|seed| (first_batch..next_batch).contains(&seed.batch))
                );
                serde_json::json!({"offspring": offspring, "next_batch": next_batch})
            })
    }
    assert_eq!(run(1000, 1000, 1), run(300, 37, 4));
}

#[test]
fn cultivation_opportunities_use_absolute_season_time() {
    use game_economy::core_interval::CoreHost;

    fn run(quantum: u64, steps: &[u64]) {
        let root = root();
        let mut state = game_economy_cli::core_scenario(
            &root.join("content/scenarios/economy-core-seasonal-seeds.toml"),
            &root.join("content"),
        )
        .unwrap()
        .snapshot();
        state.schedule = None;
        state.core.physical.tick_millis = quantum;
        let environment = state.environment.as_mut().unwrap();
        environment.season_unit_millis = Some(100);
        let warm = &mut environment.seasons[0];
        warm.duration = 1;
        let mut cold = warm.clone();
        cold.name = "cold".into();
        cold.duration = 2;
        cold.planting_allowed = false;
        environment.seasons.push(cold);
        let mut host = CoreHost::resume(state).unwrap();
        assert_eq!(
            host.preview_cultivation_opportunities(&[1], &[])
                .unwrap()
                .len(),
            1
        );
        for &step in steps {
            assert_eq!(host.progress(step).unwrap(), step);
        }
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert!(
            host.preview_cultivation_opportunities(&[1], &[])
                .unwrap()
                .is_empty()
        );
        assert_eq!(host.progress(200).unwrap(), 200);
        assert_eq!(
            host.preview_cultivation_opportunities(&[1], &[])
                .unwrap()
                .len(),
            1
        );
    }

    run(1000, &[100]);
    run(500, &[16, 23, 61]);
}

#[test]
fn seasonal_conditions_change_growth_of_actual_planted_genotypes() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize, batch: u64, enabled: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seasonal-seeds.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let provenance = opening
                    .agriculture
                    .as_mut()
                    .unwrap()
                    .provenance
                    .as_mut()
                    .unwrap();
                std::sync::Arc::make_mut(&mut provenance.profiles)[0].preferences[0].batch = batch;
                if !enabled {
                    std::sync::Arc::make_mut(provenance.genetics.as_mut().unwrap())
                        .season_effects
                        .clear();
                }
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let planted = host.snapshot();
                assert_eq!(
                    planted
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings[0]
                        .seeds[0]
                        .batch,
                    Some(batch)
                );
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&planted).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(
                    restored.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), restored.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    for batch in [11, 12] {
        for enabled in [false, true] {
            assert_eq!(run(1, batch, enabled), run(4, batch, enabled));
        }
    }
    let remaining = |batch, enabled| {
        run(1, batch, enabled)["agriculture"]["fields"][0]["remaining"]
            .as_u64()
            .unwrap()
    };
    assert!(remaining(11, true) > remaining(11, false));
    assert!(remaining(12, true) < remaining(12, false));
    assert_eq!(remaining(11, false), remaining(12, false));
}

#[test]
fn seasonal_growth_changes_which_seed_lineage_matures_in_time() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize, batch: u64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seasonal-seeds.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let provenance = state
                    .agriculture
                    .as_mut()
                    .unwrap()
                    .provenance
                    .as_mut()
                    .unwrap();
                std::sync::Arc::make_mut(&mut provenance.profiles)[0].preferences[0].batch = batch;
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(
                    host.advance_continuous(64_800_001, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                let genetics = state
                    .agriculture
                    .as_ref()
                    .unwrap()
                    .provenance
                    .as_ref()
                    .unwrap()
                    .genetics
                    .as_ref()
                    .unwrap();
                let child = genetics
                    .descendants
                    .iter()
                    .flat_map(|chunk| chunk.iter())
                    .find(|row| row.parent == Some(batch));
                assert_eq!(child.is_some(), batch == 12);
                if let Some(child) = child {
                    assert_eq!(child.alleles, Some([1000, 1000]));
                    assert!(
                        state
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .any(|container| container
                                .lots
                                .iter()
                                .any(|lot| lot.batch == Some(child.batch) && lot.quantity > 0))
                    );
                }
                serde_json::to_value(state).unwrap()
            })
    }
    for batch in [11, 12] {
        assert_eq!(run(1, batch), run(4, batch));
    }
}

#[test]
fn actual_seed_genotypes_change_physical_growth_without_deciding_for_the_farmer() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    fn run(workers: usize, batch: u64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-genetics.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                assert_eq!(opening.core.physical.custody.next_batch, Some(13));
                let profile = &mut std::sync::Arc::make_mut(
                    &mut opening
                        .agriculture
                        .as_mut()
                        .unwrap()
                        .provenance
                        .as_mut()
                        .unwrap()
                        .profiles,
                )[0];
                profile.preferences[0].batch = batch;
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let farm = state.agriculture.as_ref().unwrap();
                assert_eq!(farm.fields[0].phase, Phase::Growing);
                assert_eq!(farm.fields[0].remaining, if batch == 11 { 48 } else { 144 });
                assert_eq!(
                    farm.provenance.as_ref().unwrap().plantings[0].seeds[0].batch,
                    Some(batch)
                );
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for batch in [11, 12] {
        assert_eq!(run(1, batch), run(4, batch));
    }
}

#[test]
fn people_can_choose_a_seed_batch_decline_or_be_wrong_about_stock() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    fn run(workers: usize, batch: u64, value: i64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-choice.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let profile = &mut std::sync::Arc::make_mut(
                    &mut opening
                        .agriculture
                        .as_mut()
                        .unwrap()
                        .provenance
                        .as_mut()
                        .unwrap()
                        .profiles,
                )[0];
                profile.preferences[0].batch = batch;
                profile.preferences[0].value = value;
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let farm = state.agriculture.as_ref().unwrap();
                if batch == 12 && value > 0 {
                    assert_eq!(farm.fields[0].phase, Phase::Growing);
                    assert_eq!(
                        farm.provenance.as_ref().unwrap().plantings[0]
                            .seeds
                            .iter()
                            .map(|lot| (lot.batch, lot.quantity))
                            .collect::<Vec<_>>(),
                        vec![(Some(12), 10)]
                    );
                } else {
                    assert_eq!(farm.fields[0].phase, Phase::Fallow);
                    assert!(farm.provenance.as_ref().unwrap().plantings.is_empty());
                    let seed = farm
                        .crops
                        .iter()
                        .find(|crop| crop.id == farm.fields[0].crop)
                        .unwrap()
                        .seed;
                    let stock = state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| {
                            row.place
                                == game_lots::Place::Stock {
                                    region: 1,
                                    good: seed,
                                }
                        })
                        .unwrap();
                    assert_eq!(
                        stock
                            .lots
                            .iter()
                            .map(|lot| (lot.batch, lot.quantity))
                            .collect::<Vec<_>>(),
                        vec![(Some(11), 4), (Some(12), 16)]
                    );
                }
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(state, restored.snapshot());
                serde_json::to_value(state).unwrap()
            })
    }
    for (batch, value) in [(12, 10), (11, 10), (999, 10), (12, 0)] {
        assert_eq!(run(1, batch, value), run(4, batch, value));
    }
}

#[test]
fn planting_records_actual_seed_batches_and_retains_them_until_harvest() {
    use game_economy::core_interval::CoreHost;
    use game_economy_agriculture::Phase;
    use game_lots::Place;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-seed-provenance.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let crop = opening
                    .agriculture
                    .as_ref()
                    .unwrap()
                    .crops
                    .iter()
                    .find(|crop| crop.id == opening.agriculture.as_ref().unwrap().fields[0].crop)
                    .unwrap()
                    .clone();
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let first = host.snapshot();
                let agriculture = first.agriculture.as_ref().unwrap();
                assert_eq!(agriculture.fields[0].phase, Phase::Growing);
                let planting = &agriculture.provenance.as_ref().unwrap().plantings[0];
                assert_eq!(
                    planting
                        .seeds
                        .iter()
                        .map(|lot| (lot.batch, lot.quantity))
                        .collect::<Vec<_>>(),
                    vec![(Some(11), 4), (Some(12), 6)]
                );
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&first).unwrap()).unwrap(),
                )
                .unwrap();
                for _ in 0..100 {
                    if host.snapshot().agriculture.as_ref().unwrap().fields[0].phase == Phase::Ripe
                    {
                        break;
                    }
                    assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                    assert_eq!(
                        restored.advance_continuous(900_000, &[]).unwrap().failure,
                        None
                    );
                }
                let mut ripe = host.snapshot();
                assert_eq!(ripe, restored.snapshot());
                assert_eq!(
                    ripe.agriculture.as_ref().unwrap().fields[0].phase,
                    Phase::Ripe
                );
                let output = ripe
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: crop.output,
                            }
                    })
                    .unwrap();
                output.capacity = 1;
                let mut blocked = CoreHost::resume(ripe).unwrap();
                assert_eq!(
                    blocked.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let mut failed = blocked.snapshot();
                assert_eq!(
                    failed.agriculture.as_ref().unwrap().fields[0].phase,
                    Phase::Ripe
                );
                assert_eq!(
                    failed
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings
                        .len(),
                    1
                );
                failed
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| {
                        row.place
                            == Place::Stock {
                                region: 1,
                                good: crop.output,
                            }
                    })
                    .unwrap()
                    .capacity = 1000;
                let mut resumed = CoreHost::resume(failed).unwrap();
                assert_eq!(
                    resumed.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let harvested = resumed.snapshot();
                assert_eq!(
                    harvested.agriculture.as_ref().unwrap().fields[0].phase,
                    Phase::Fallow
                );
                assert!(
                    harvested
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .plantings
                        .is_empty()
                );
                serde_json::to_value(harvested).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn observed_signals_can_become_personally_chosen_spoken_topics() {
    use game_economy::core_interval::CoreHost;
    use game_language::Meaning;
    fn run(workers: usize, attention: u16, learn: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-signal-language.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                opening
                    .social
                    .as_mut()
                    .unwrap()
                    .signals
                    .as_mut()
                    .unwrap()
                    .minds[1]
                    .attention = attention;
                opening
                    .social
                    .as_mut()
                    .unwrap()
                    .language
                    .as_mut()
                    .unwrap()
                    .minds[0]
                    .learn = learn;
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let first = host.snapshot();
                let signal = &first
                    .social
                    .as_ref()
                    .unwrap()
                    .signals
                    .as_ref()
                    .unwrap()
                    .events[0];
                assert_eq!(signal.interpreted, (attention != 0).then_some(2));
                assert!(
                    first
                        .social
                        .as_ref()
                        .unwrap()
                        .language
                        .as_ref()
                        .unwrap()
                        .events
                        .is_empty()
                );
                let mut resumed = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&first).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    resumed.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                let snapshot = host.snapshot();
                assert_eq!(snapshot, resumed.snapshot());
                let events = &snapshot
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .events;
                if attention == 0 {
                    assert!(events.is_empty());
                } else {
                    assert_eq!(events.len(), 1);
                    assert_eq!(
                        (events[0].speaker, events[0].listener, events[0].meaning),
                        (2, 1, Meaning::Signal(1))
                    );
                    assert_eq!(events[0].learned, learn);
                }
                serde_json::to_value(snapshot).unwrap()
            })
    }
    assert_eq!(run(1, 1000, true), run(4, 1000, true));
    assert_eq!(run(1, 1000, false), run(4, 1000, false));
    assert_eq!(run(1, 0, true), run(4, 0, true));
}

#[test]
fn namesake_form_uses_the_speakers_directed_affinity_in_the_host() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize, affinity: i32, remembers_similar_name: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-namesake.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                opening.opinions.as_mut().unwrap().records[0].affinity = affinity;
                if remembers_similar_name {
                    let speaker = &mut opening.social.as_mut().unwrap().language.as_mut().unwrap().minds[0];
                    speaker.naming.as_mut().unwrap().novel_value = None;
                    speaker.words.insert(0, game_language::Word {
                        meaning: game_language::Meaning::Person(1),
                        sounds: vec![2, 2],
                    });
                }
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let snapshot = host.snapshot();
                let events = &snapshot
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .events;
                if remembers_similar_name && affinity == 12 {
                    assert!(events.is_empty());
                } else if affinity > 0 {
                    assert_eq!(events[0].sounds, vec![2, 2, 2]);
                } else {
                    assert_eq!(events[0].sounds.len(), 2);
                }
                let resumed = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(snapshot, resumed.snapshot());
                serde_json::to_value(snapshot).unwrap()
            })
    }
    assert_eq!(run(1, 100, false), run(4, 100, false));
    assert_eq!(run(1, -100, false), run(4, -100, false));
    assert_eq!(run(1, 12, true), run(4, 12, true));
    assert_eq!(run(1, 100, true), run(4, 100, true));
}

#[test]
fn personal_names_emerge_from_chosen_sounds_in_real_encounters() {
    use game_economy::core_interval::CoreHost;
    use game_language::Meaning;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let opening = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-person-names.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let mut unobserved = opening.clone();
                unobserved
                    .social
                    .as_mut()
                    .unwrap()
                    .language
                    .as_mut()
                    .unwrap()
                    .minds[0]
                    .topic_policy
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .meaning = Meaning::Person(3);
                let mut unobserved = CoreHost::resume(unobserved).unwrap();
                assert_eq!(
                    unobserved.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                assert!(
                    unobserved
                        .snapshot()
                        .social
                        .unwrap()
                        .language
                        .unwrap()
                        .events
                        .is_empty()
                );
                let mut unknown = opening.clone();
                unknown
                    .social
                    .as_mut()
                    .unwrap()
                    .language
                    .as_mut()
                    .unwrap()
                    .minds[0]
                    .topic_policy
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .meaning = Meaning::Person(999);
                assert!(CoreHost::resume(unknown).is_err());
                let mut refusal = opening.clone();
                refusal
                    .social
                    .as_mut()
                    .unwrap()
                    .language
                    .as_mut()
                    .unwrap()
                    .minds[1]
                    .learn = false;
                let mut refusal = CoreHost::resume(refusal).unwrap();
                assert_eq!(
                    refusal.advance_continuous(900_001, &[]).unwrap().failure,
                    None
                );
                assert!(!refusal.snapshot().social.unwrap().language.unwrap().events[0].learned);
                let mut host = CoreHost::resume(opening).unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
                let event = &language.events[0];
                assert_eq!(
                    (event.speaker, event.listener, event.meaning),
                    (1, 2, Meaning::Person(2))
                );
                assert!(event.learned);
                assert_eq!(language.minds[0].words[0].meaning, Meaning::Person(2));
                assert_eq!(language.minds[1].words[0].meaning, Meaning::Person(2));
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), restored.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn self_treatment_is_chosen_and_revalidated_individually() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-treatment-choice.toml"), &root.join("content")).unwrap();
            let (intents, idle) = host.preview_personal_choices(&[]).unwrap();
            assert!(intents.iter().any(|row| row.actor == 1 && row.key.domain == 10));
            assert!(idle.iter().any(|row| row.actor == 2));
            let mut alternative = host.snapshot();
            std::sync::Arc::make_mut(alternative.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap())[0].preferences[0].bias = 100;
            assert_eq!(CoreHost::resume(alternative).unwrap().preview_personal_choices(&[]).unwrap().0[0].key.domain, 2);
            let mut healthy = host.snapshot();
            healthy.health.as_mut().unwrap().owner.cases.retain(|case| case.person != 1);
            let mut healthy = CoreHost::resume(healthy).unwrap();
            assert!(healthy.preview_personal_choices(&[]).unwrap().0.iter().any(|row| row.actor == 1 && row.key.domain == 10));
            assert_eq!(healthy.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(healthy.snapshot().core.physical.custody.containers.iter().find(|row| row.place == game_lots::Place::Person(1)).unwrap().used, 0);
            let mut limited = host.snapshot();
            limited.health.as_mut().unwrap().treatment.iter_mut().find(|policy| policy.person == 1).unwrap().health_at_most = Some(90);
            assert!(!CoreHost::resume(limited).unwrap().preview_personal_choices(&[]).unwrap().0.iter().any(|row| row.actor == 1 && row.key.domain == 10));
            let mut pending = host.snapshot();
            pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenSelfTreatment { meal_people: vec![], intents: std::sync::Arc::new(intents), remaining: 0 };
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&pending).unwrap()).unwrap()).unwrap();
            let mut stale = pending.clone();
            let person = stale.core.physical.custody.containers.iter_mut().find(|row| row.place == game_lots::Place::Person(1)).unwrap();
            *person = game_lots::Container::new(person.place, person.capacity, vec![]).unwrap();
            let mut stale = CoreHost::resume(stale).unwrap();
            let stale_run = stale.advance_continuous(1, &[]).unwrap();
            assert_eq!(stale_run.failure, None);
            assert!(stale_run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            let mut no_owner = pending.clone();
            no_owner.health = None;
            let mut no_owner = CoreHost::resume(no_owner).unwrap();
            let missing = no_owner.advance_continuous(1, &[]).unwrap();
            assert_eq!(missing.failure, None);
            assert!(missing.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            let mut original = CoreHost::resume(pending).unwrap();
            assert_eq!(original.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(original.snapshot(), restored.snapshot());
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Accepted))));
            let state = host.snapshot();
            let amounts: Vec<_> = (1..=3).map(|id| state.core.physical.custody.containers.iter().find(|row| row.place == game_lots::Place::Person(id)).unwrap().used).collect();
            assert_eq!(amounts, vec![0, 1, 0]);
            assert!(state.health.as_ref().unwrap().owner.cases.is_empty());
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn chosen_food_pickup_stages_identified_item_metadata_and_rolls_back() {
    use game_economy::core_interval::CoreHost;
    use game_economy_work::tool_wear::{Condition, Rule, ToolWear};
    use game_lots::{Container, Lot, Place};
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-food-pickup-choice.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut initial = host.snapshot();
    let good = initial
        .core
        .physical
        .goods
        .iter_mut()
        .find(|good| good.name == "grain")
        .unwrap();
    good.food.as_mut().unwrap().portion = 1;
    let grain = good.id;
    let timber = initial
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "timber")
        .unwrap()
        .id;
    let stock = initial
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| {
            row.place
                == Place::Stock {
                    region: 1,
                    good: grain,
                }
        })
        .unwrap();
    *stock = Container::new(
        stock.place,
        stock.capacity,
        vec![Lot {
            batch: None,
            item: Some(1001),
            good: grain,
            quantity: 1,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    initial.tool_wear = Some(ToolWear {
        next_item: 1002,
        rules: vec![Rule {
            good: grain,
            durability: 5,
            wear: 1,
            repair_good: timber,
            repair_quantity: 1,
        }],
        conditions: vec![Condition {
            item: 1001,
            good: grain,
            damage: 2,
        }],
        repairs: vec![],
        events: vec![],
    });
    let mut without_owner = initial.clone();
    without_owner.tool_wear = None;
    let mut without_owner = CoreHost::resume(without_owner).unwrap();
    let before = without_owner.snapshot().core.physical.custody;
    let failure = without_owner.advance_continuous(1, &[]).unwrap();
    assert!(
        failure
            .failure
            .as_deref()
            .is_some_and(|message| message.contains("item owner"))
    );
    assert_eq!(without_owner.snapshot().core.physical.custody, before);
    let mut host = CoreHost::resume(initial).unwrap();
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    let result = host.snapshot();
    assert!(
        result
            .core
            .physical
            .custody
            .containers
            .iter()
            .any(|container| matches!(container.place, Place::Person(1 | 2))
                && container.lots.iter().any(|lot| lot.item == Some(1001)))
    );
    assert_eq!(result.tool_wear.as_ref().unwrap().conditions[0].damage, 2);
    assert!(CoreHost::resume(result).is_ok());
}

#[test]
fn food_pickups_are_personal_choices_with_shared_stock_and_claim_consequences() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-food-pickup-choice.toml"), &root.join("content")).unwrap();
            let grain = host.snapshot().core.physical.goods.iter().find(|good| good.name == "grain").unwrap().id;
            let (intents, idle) = host.preview_personal_choices(&[]).unwrap();
            assert_eq!(intents.iter().filter(|row| row.key.domain == 9 && row.key.action == u64::from(grain)).count(), 2);
            assert!(idle.iter().any(|row| row.actor == 3));
            let mut alternative = host.snapshot();
            std::sync::Arc::make_mut(alternative.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap())[0].preferences[0].bias = 100;
            let alternative = CoreHost::resume(alternative).unwrap();
            assert_eq!(alternative.preview_personal_choices(&[]).unwrap().0.iter().find(|row| row.actor == 1).unwrap().key.domain, 2);
            let mut pending = host.snapshot();
            pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenFoodPickup { meal_people: vec![], intents: std::sync::Arc::new(intents), remaining: 0 };
            let mut resumed = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&pending).unwrap()).unwrap()).unwrap();
            let mut stale = pending.clone();
            let stock = stale.core.physical.custody.containers.iter_mut().find(|row| row.place == game_lots::Place::Stock { region: 1, good: grain }).unwrap();
            *stock = game_lots::Container::new(stock.place, stock.capacity, vec![]).unwrap();
            let mut stale = CoreHost::resume(stale).unwrap();
            let stale_run = stale.advance_continuous(1, &[]).unwrap();
            assert_eq!(stale_run.failure, None);
            assert!(stale_run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().filter(|row| row.outcome == CoreChoiceOutcome::Stale).count() == 2)));
            let mut pending_host = CoreHost::resume(pending).unwrap();
            assert_eq!(pending_host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(pending_host.snapshot(), resumed.snapshot());
            let mut claimed = host.snapshot();
            claimed.claims = Some(serde_json::from_value(serde_json::json!({
                "claims": [{"person": 3, "region": 1, "good": grain}],
                "preferences": [{"person": 1, "disregard_others": true}]
            })).unwrap());
            let mut claimed = CoreHost::resume(claimed).unwrap();
            let (claimed_intents, _) = claimed.preview_personal_choices(&[]).unwrap();
            assert!(claimed_intents.iter().any(|row| row.actor == 1 && row.key.domain == 9));
            assert!(!claimed_intents.iter().any(|row| row.actor == 2 && row.key.domain == 9));
            assert_eq!(claimed.advance_continuous(1, &[]).unwrap().failure, None);
            assert!(claimed.snapshot().claims.unwrap().events.iter().any(|row| row.person == 1 && row.claimant == 3));
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::Provisions(rows) if rows.len() == 2 && rows.iter().filter(|row| row.accepted).count() == 1)));
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().filter(|row| row.outcome == CoreChoiceOutcome::Denied).count() == 1)));
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn elapsed_resource_renewal_survives_subdivision_and_resume() {
    use game_economy::core_interval::CoreHost;
    fn run(
        quantum: u64,
        chunk: u64,
        workers: usize,
        seasonal: bool,
        elapsed_renewal: bool,
    ) -> game_economy::ResourceNode {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personal-choices.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut state = host.snapshot();
                state.core.physical.tick_millis = quantum;
                state.core.rules.starvation_damage = 0;
                if seasonal {
                    state.environment = Some(serde_json::from_value(serde_json::json!({
                        "regions": [],
                        "season_unit_millis": 600_000,
                        "seasons": [
                            {"name": "warm", "duration": 1, "food_growth_per_thousand": 1000, "exposure_per_thousand": 1000},
                            {"name": "cold", "duration": 1, "food_growth_per_thousand": 0, "exposure_per_thousand": 1000}
                        ]
                    })).unwrap());
                }
                let grain = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "grain")
                    .unwrap()
                    .id;
                state.gathering = Some(game_economy::Gathering {
                    wild_plants: None,
                    elapsed_renewal,
                    elapsed_actions: false,
                    max_hunger: 100,
                    inherit_births: false,
                    nodes: vec![game_economy::ResourceNode {
                        id: 1,
                        region: 1,
                        good: grain,
                        available: 0,
                        capacity: 20,
                        regrowth: 0,
                        renewal_rate: Some(game_economy::ResourceRenewalRate {
                            units: 3,
                            per_millis: 3_600_000,
                        }),
                        renewal_remainder: 0,
                        seasonal,
                        yield_per_action: 1,
                    }],
                    policies: vec![],
                });
                let people = std::sync::Arc::make_mut(
                    state
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                for person in people {
                    person.idle = 10_000;
                }
                let mut host = CoreHost::resume(state).unwrap();
                let mut elapsed = 0;
                while elapsed < 3_600_000 {
                    let duration = chunk.min(3_600_000 - elapsed);
                    assert_eq!(
                        host.advance_continuous(duration, &[]).unwrap().failure,
                        None
                    );
                    elapsed += duration;
                    if elapsed == chunk {
                        if elapsed_renewal && chunk < quantum && chunk < 600_000 {
                            assert_eq!(
                                host.snapshot().gathering.unwrap().nodes[0].renewal_remainder,
                                3000 * chunk,
                            );
                        }
                        host = CoreHost::resume(
                            serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap())
                                .unwrap(),
                        )
                        .unwrap();
                    }
                }
                host.snapshot().gathering.unwrap().nodes.remove(0)
            })
    }
    let whole = run(3_600_000, 3_600_000, 1, false, false);
    assert_eq!(whole.available, 3);
    assert_eq!(whole.renewal_remainder, 0);
    assert_eq!(run(60_000, 17_000, 1, false, false), whole);
    assert_eq!(run(60_000, 31_000, 4, false, true), whole);
    let seasonal = run(3_600_000, 3_600_000, 1, true, false);
    assert_eq!(seasonal.available, 1);
    assert_eq!(seasonal.renewal_remainder, 1_800_000_000);
    assert_eq!(run(60_000, 31_000, 4, true, false), seasonal);
    assert_eq!(run(60_000, 31_000, 4, true, true), seasonal);
}

#[test]
fn gathering_is_chosen_then_settles_contended_physical_resources() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    use game_lots::Place;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-personal-choices.toml"), &root.join("content")).unwrap();
            let mut state = host.snapshot();
            let grain = state.core.physical.goods.iter().find(|good| good.name == "grain").unwrap().id;
            state.gathering = Some(game_economy::Gathering {
                wild_plants: None,
                elapsed_renewal: false, elapsed_actions: false, max_hunger: 20, inherit_births: false,
                nodes: vec![game_economy::ResourceNode { id: 1, region: 1, good: grain, available: 2, capacity: 2, regrowth: 0, renewal_rate: None, renewal_remainder: 0, seasonal: false, yield_per_action: 2 }, game_economy::ResourceNode { id: 2, region: 1, good: grain, available: 2, capacity: 2, regrowth: 0, renewal_rate: None, renewal_remainder: 0, seasonal: false, yield_per_action: 2 }],
                policies: (1..=3).map(|person| game_economy::GatherPolicy { person, node: 1, willing: true, pressured_by: None, pressure_threshold: None }).chain(std::iter::once(game_economy::GatherPolicy { person: 1, node: 2, willing: true, pressured_by: None, pressure_threshold: None })).collect(),
            });
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            for person in people.iter_mut() {
                person.preferences.push(game_personal_choice::Preference { domain: 20, enabled: person.id != 3, bias: 100, weight: 1000 });
            }
            people[0].actions.push(game_personal_choice::ActionPreference { key: game_personal_choice::Key { domain: 20, action: 1 }, enabled: true, bias: 100 });
            let mut alternative = state.clone();
            let people = std::sync::Arc::make_mut(alternative.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            people[0].actions[0].key.action = 2;
            let mut alternative = CoreHost::resume(alternative).unwrap();
            assert_eq!(alternative.preview_personal_choices(&[]).unwrap().0.iter().find(|row| row.actor == 1).unwrap().key.action, 2);
            assert_eq!(alternative.advance_continuous(900_000, &[]).unwrap().failure, None);
            assert_eq!(alternative.snapshot().gathering.unwrap().nodes[1].available, 0);
            let mut host = CoreHost::resume(state).unwrap();
            let selected = host.preview_personal_choices(&[]).unwrap().0;
            assert!(selected.iter().any(|row| row.actor == 1 && row.key.domain == 20));
            assert!(selected.iter().any(|row| row.actor == 2 && row.key.domain == 20));
            assert!(!selected.iter().any(|row| row.actor == 3 && row.key.domain == 20));
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let pending = host.snapshot();
            assert_eq!(pending.schedule.as_ref().unwrap().pending_gathering.len(), 2);
            let mut cancelled = CoreHost::resume(pending.clone()).unwrap();
            assert_eq!(cancelled.cancel_gathering_intention(1).unwrap().unwrap().outcome, CoreChoiceOutcome::Cancelled);
            assert_eq!(cancelled.advance_continuous(899_999, &[]).unwrap().failure, None);
            let person_one = cancelled.snapshot().core.physical.custody.containers.iter().find(|row| row.place == Place::Person(1)).unwrap().clone();
            assert!(!person_one.lots.iter().any(|lot| lot.good == grain));
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&pending).unwrap()).unwrap()).unwrap();
            let mut changed = pending.clone();
            changed.gathering.as_mut().unwrap().policies[0].willing = false;
            let mut changed = CoreHost::resume(changed).unwrap();
            let changed_run = changed.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(changed_run.failure, None);
            assert!(changed_run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            let result = host.advance_continuous(899_999, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert_eq!(restored.advance_continuous(899_999, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), restored.snapshot());
            let events: Vec<_> = result.events.iter().filter_map(|event| match event { CoreRunEvent::PersonalChoices(rows) => Some(rows), _ => None }).flatten().filter(|row| row.key.is_some_and(|key| key.domain == 20)).collect();
            assert_eq!(events.iter().filter(|row| row.outcome == CoreChoiceOutcome::Accepted).count(), 1);
            assert_eq!(events.iter().filter(|row| row.outcome == CoreChoiceOutcome::Denied).count(), 1);
            assert_eq!(host.snapshot().gathering.unwrap().nodes[0].available, 0);
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn personal_supply_is_chosen_then_enables_repair_and_resume() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_lots::Place;

    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-personal-supply.toml"),
                &root.join("content"),
            ).unwrap();
            let initial = host.snapshot();
            let mut declined = initial.clone();
            let profiles = std::sync::Arc::make_mut(declined.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            profiles.iter_mut().find(|row| row.id == 2).unwrap().preferences.iter_mut().find(|row| row.domain == 2).unwrap().enabled = false;
            let mut declined = CoreHost::resume(declined).unwrap();
            assert_ne!(declined.preview_personal_choices(&[]).unwrap().0.iter().find(|row| row.actor == 2).unwrap().key.domain, 2);
            assert_eq!(declined.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(declined.snapshot().tool_wear.unwrap().conditions[1].damage, 5);

            assert_eq!(host.preview_personal_choices(&[]).unwrap().0.iter().find(|row| row.actor == 2).unwrap().key.domain, 2);
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            let timber = snapshot.core.physical.goods.iter().find(|row| row.name == "timber").unwrap().id;
            let holder = snapshot.core.physical.custody.containers.iter().find(|row| row.place == Place::Person(2)).unwrap();
            assert_eq!(
                holder.lots.iter().filter(|lot| lot.good == timber).map(|lot| lot.quantity).sum::<u64>(),
                1
            );
            let mut resumed = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap()).unwrap();
            let result = host.advance_continuous(900_000, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::ToolRepairs(rows) if rows.iter().any(|row| row.person == 2 && row.accepted))));
            assert_eq!(resumed.advance_continuous(900_000, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), resumed.snapshot());
            assert_eq!(host.snapshot().tool_wear.unwrap().conditions[1].damage, 0);
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn tool_repairs_compete_with_other_choices_and_revalidate() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-tool-choice.toml"), &root.join("content")).unwrap();
            let (intents, idle) = host.preview_personal_choices(&[]).unwrap();
            assert!(intents.iter().any(|row| row.actor == 1 && row.key.domain == 8 && row.key.action == 1001));
            assert!(intents.iter().any(|row| row.actor == 2 && row.key.domain == 8 && row.key.action == 1002));
            assert!(idle.iter().any(|row| row.actor == 3));
            let mut alternative = host.snapshot();
            let profiles = std::sync::Arc::make_mut(alternative.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            profiles[0].preferences[0].bias = 100;
            let alternative = CoreHost::resume(alternative).unwrap();
            assert_eq!(alternative.preview_personal_choices(&[]).unwrap().0.iter().find(|row| row.actor == 1).unwrap().key.domain, 2);
            let mut pending = host.snapshot();
            pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenToolRepair {
                meal_people: vec![], intents: std::sync::Arc::new(intents), remaining: 0,
            };
            let saved = serde_json::to_string(&pending).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            let mut stale = pending.clone();
            stale.tool_wear.as_mut().unwrap().conditions[0].damage = 0;
            let mut stale = CoreHost::resume(stale).unwrap();
            let stale_run = stale.advance_continuous(1, &[]).unwrap();
            assert_eq!(stale_run.failure, None);
            assert!(stale_run.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            let mut original = CoreHost::resume(pending).unwrap();
            assert_eq!(original.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(original.snapshot(), restored.snapshot());
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::ToolRepairs(rows) if rows.iter().any(|row| row.person == 1 && row.accepted) && rows.iter().any(|row| row.person == 2 && !row.accepted))));
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == CoreChoiceOutcome::Denied))));
            let conditions = &host.snapshot().tool_wear.unwrap().conditions;
            assert_eq!(conditions.iter().map(|row| row.damage).collect::<Vec<_>>(), vec![0, 5, 5]);
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn meals_compete_with_other_choices_and_survive_resume() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-meal-choice.toml"), &root.join("content"),
            ).unwrap();
            let mut meal_only = host.snapshot();
            meal_only.local_transport = None;
            let mut meal_only = CoreHost::resume(meal_only).unwrap();
            let meal_result = meal_only.advance_continuous(1, &[]).unwrap();
            assert_eq!(meal_result.failure, None);
            assert!(meal_result.events.iter().any(|event| matches!(event,
                CoreRunEvent::Meals(rows) if rows.iter().any(|row| row.0 == 1))));
            let (intents, idle) = host.preview_personal_choices(&[]).unwrap();
            assert!(intents.iter().any(|row| row.actor == 1 && row.key.domain == 7));
            let bread = host.snapshot().core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            assert_eq!(intents.iter().find(|row| row.actor == 1).unwrap().key.action, u64::from(bread));
            assert!(intents.iter().any(|row| row.actor == 5 && row.key.domain == 2));
            assert!(idle.iter().any(|row| row.actor == 2));
            assert!(idle.iter().any(|row| row.actor == 3));
            let selected = intents.iter().find(|row| row.actor == 1).unwrap().clone();
            let mut pending = host.snapshot();
            pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenMeal {
                meal_people: vec![], intents: std::sync::Arc::new(vec![selected]), remaining: 0,
            };
            let mut rejected = pending.clone();
            let profiles = std::sync::Arc::make_mut(rejected.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            profiles[0].actions.iter_mut().find(|row| row.key.action == u64::from(bread)).unwrap().enabled = false;
            assert!(CoreHost::resume(rejected).is_err());
            let mut replay = pending.clone();
            if let DecisionPhase::ChosenMeal { remaining, .. } = &mut replay.schedule.as_mut().unwrap().phase { *remaining = 1 << 7; }
            assert!(CoreHost::resume(replay).is_err());
            let mut resumed = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&pending).unwrap()).unwrap()).unwrap();
            let mut stale = pending.clone();
            let food = stale.core.physical.custody.containers.iter_mut().find(|row| row.place == game_lots::Place::Person(1)).unwrap();
            *food = game_lots::Container::new(game_lots::Place::Person(1), food.capacity, vec![]).unwrap();
            let mut stale = CoreHost::resume(stale).unwrap();
            let result = stale.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            assert!(!result.events.iter().any(|event| matches!(event, CoreRunEvent::Meals(rows) if rows.iter().any(|row| row.0 == 1))));
            let mut pending_host = CoreHost::resume(pending).unwrap();
            assert_eq!(pending_host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(pending_host.snapshot(), resumed.snapshot());
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            let meals: Vec<_> = result.events.iter().filter_map(|event| match event { CoreRunEvent::Meals(rows) => Some(rows.as_slice()), _ => None }).flatten().map(|row| row.0).collect();
            assert!(meals.contains(&1)); // Choosing to eat need not require hunger.
            assert!(meals.contains(&4)); // A profile without meal preferences retains its prior behavior.
            assert!(!meals.contains(&2));
            assert!(!meals.contains(&3));
            assert!(!meals.contains(&5));
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::LocalCarries(rows) if rows.iter().any(|row| row.person == 5 && row.moved))));
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn authored_mechanics_loads_content_and_uses_identified_parts() {
    let root = root();
    let path = root.join("content/scenarios/economy-core-mechanics.toml");
    let mut host = game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
    let request = game_mechanics::Experiment {
        actor: 1,
        apparatus: 1,
        output_part: 1002,
        input_force: 100,
        input_distance: 100,
        load_force: 20,
    };
    assert_eq!(
        host.experiment_mechanics(&[request], &[]).unwrap()[0].outcome,
        game_mechanics::Outcome::Moved
    );
    for load_force in 21..=25 {
        host.experiment_mechanics(
            &[game_mechanics::Experiment {
                load_force,
                ..request
            }],
            &[],
        )
        .unwrap();
    }
    assert_eq!(
        host.snapshot().mechanics.unwrap().memories[0]
            .observations
            .iter()
            .map(|row| row.load_force)
            .collect::<Vec<_>>(),
        vec![22, 23, 24, 25]
    );
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let restored =
        game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap())
            .unwrap();
    assert_eq!(host.snapshot(), restored.snapshot());
}

#[test]
fn people_compare_their_own_memories_of_carried_devices() {
    use game_economy::core_interval::{CoreHost, MechanicalReactions};
    use game_mechanics::{Apparatus, Experiment, Outcome};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-mechanics.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let mechanics = state.mechanics.as_mut().unwrap();
                mechanics.policies.clear();
                mechanics.memories[0].reactions = Some(MechanicalReactions {
                    moved: 100,
                    stalled: -100,
                    ..Default::default()
                });
                let parts = std::sync::Arc::make_mut(&mut mechanics.world.apparatus[0].parts);
                let mut second = parts.pop().unwrap();
                second.parent = None;
                mechanics.world.apparatus.push(Apparatus {
                    id: 2,
                    parts: std::sync::Arc::new(vec![second]),
                });
                let mut host = CoreHost::resume(state).unwrap();
                for (apparatus, output_part, load_force, outcome) in [
                    (1, 1001, 1000, Outcome::Stalled),
                    (2, 1002, 1, Outcome::Moved),
                ] {
                    let result = host
                        .experiment_mechanics(
                            &[Experiment {
                                actor: 1,
                                apparatus,
                                output_part,
                                input_force: 100,
                                input_distance: 100,
                                load_force,
                            }],
                            &[],
                        )
                        .unwrap();
                    assert_eq!(result[0].outcome, outcome);
                }
                let saved = host.snapshot();
                let host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                let trials = host.preview_personal_device_trials(&[1], &[]).unwrap();
                assert_eq!(
                    trials
                        .iter()
                        .map(|trial| (trial.id, trial.value))
                        .collect::<Vec<_>>(),
                    vec![(1, -99), (2, 101)]
                );
                let choices = host.preview_personal_choices(&[]).unwrap().0;
                assert!(choices.iter().any(|choice| choice.actor == 1
                    && choice.key.domain == 6
                    && choice.key.action == 2));
                let mut exploring = host.snapshot();
                exploring.mechanics.as_mut().unwrap().memories[0].exploration = Some(serde_json::from_value(serde_json::json!({
                    "moved": {"force": -10, "distance": -20, "load": 5},
                    "stalled": {"force": 500, "distance": -999, "load": -9999}
                })).unwrap());
                let mut stale = exploring.clone();
                stale.schedule.as_mut().unwrap().phase = game_economy::core_interval::DecisionPhase::ChosenExperiment {
                    meal_people: vec![], intents: std::sync::Arc::new(choices), remaining: 0,
                };
                let mut stale = CoreHost::resume(stale).unwrap();
                let stale_result = stale.advance_continuous(1, &[]).unwrap();
                assert_eq!(stale_result.failure, None);
                assert!(stale_result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == game_economy::core_interval::CoreChoiceOutcome::Stale))));
                assert_eq!(stale.snapshot().mechanics.unwrap().memories[0].observations.len(), 2);
                let mut exploring = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&exploring).unwrap()).unwrap()).unwrap();
                let adjusted = exploring.preview_personal_device_trials(&[1], &[]).unwrap();
                assert_eq!((adjusted[0].experiment.input_force, adjusted[0].experiment.input_distance, adjusted[0].experiment.load_force), (200, 1, 1));
                assert_eq!((adjusted[1].experiment.input_force, adjusted[1].experiment.input_distance, adjusted[1].experiment.load_force), (90, 80, 6));
                assert_eq!(exploring.advance_continuous(1, &[]).unwrap().failure, None);
                let after = exploring.snapshot();
                let result = after.mechanics.as_ref().unwrap().memories[0].observations.last().unwrap();
                assert_eq!((result.apparatus, result.input_force, result.input_distance, result.load_force), (2, 90, 80, 6));
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_choose_mechanical_experiments_and_can_reconsider() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-mechanics.toml"), &root.join("content"),
            ).unwrap();
            let (intentions, _) = host.preview_personal_choices(&[]).unwrap();
            assert_eq!(intentions.len(), 1);
            assert_eq!(intentions[0].key.domain, 6);
            assert_eq!(intentions[0].key.action, 1);
            let mut alternative = host.snapshot();
            alternative.mechanics.as_mut().unwrap().policies[1].value = 50;
            let alternative = CoreHost::resume(alternative).unwrap();
            assert_eq!(alternative.preview_personal_choices(&[]).unwrap().0[0].key.action, 2);
            let mut carrying = host.snapshot();
            let profiles = std::sync::Arc::make_mut(carrying.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            profiles[0].preferences.iter_mut().find(|preference| preference.domain == 2).unwrap().bias = 100;
            let mut carrying = CoreHost::resume(carrying).unwrap();
            assert_eq!(carrying.preview_personal_choices(&[]).unwrap().0[0].key.domain, 2);
            let carry_run = carrying.advance_continuous(1, &[]).unwrap();
            assert_eq!(carry_run.failure, None);
            assert!(carry_run.events.iter().any(|event| matches!(event,
                CoreRunEvent::LocalCarries(rows) if rows.iter().any(|row| row.person == 1 && row.moved))));
            assert!(carrying.snapshot().mechanics.unwrap().observations.is_empty());
            assert!(carrying.snapshot().core.physical.custody.containers.iter().any(|container|
                container.place == game_lots::Place::Inventory(1)
                    && container.lots.iter().any(|lot| lot.item == Some(1001))));
            assert!(carrying.experiment_mechanics(&[game_mechanics::Experiment {
                actor: 1, apparatus: 1, output_part: 1002, input_force: 100, input_distance: 100, load_force: 20,
            }], &[]).is_err());
            let mut pending = host.snapshot();
            pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenExperiment {
                meal_people: vec![], intents: std::sync::Arc::new(intentions), remaining: 0,
            };
            let mut replay = pending.clone();
            if let DecisionPhase::ChosenExperiment { remaining, .. } = &mut replay.schedule.as_mut().unwrap().phase {
                *remaining = 1 << 6;
            }
            assert!(CoreHost::resume(replay).is_err());
            let saved = serde_json::to_string(&pending).unwrap();
            let mut resumed = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            let mut no_memory = pending.clone();
            no_memory.mechanics.as_mut().unwrap().memories[0].retain = false;
            let mut no_memory = CoreHost::resume(no_memory).unwrap();
            assert_eq!(no_memory.advance_continuous(1, &[]).unwrap().failure, None);
            assert!(no_memory.snapshot().mechanics.unwrap().memories[0].observations.is_empty());
            let mut refused = pending;
            refused.mechanics.as_mut().unwrap().policies[0].willing = false;
            let mut refused = CoreHost::resume(refused).unwrap();
            let declined = refused.advance_continuous(1, &[]).unwrap();
            assert_eq!(declined.failure, None);
            assert!(declined.events.iter().any(|event| matches!(event,
                CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            assert!(refused.snapshot().mechanics.unwrap().observations.is_empty());
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event,
                CoreRunEvent::MechanicalExperiments(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == game_mechanics::Outcome::Moved))));
            let remembered = &host.snapshot().mechanics.unwrap().memories[0].observations[0];
            assert_eq!((remembered.input_force, remembered.input_distance, remembered.load_force), (100, 100, 20));
            assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), resumed.snapshot());
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn work_intentions_compete_with_carrying_and_share_scarce_inputs() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    use game_lots::{Container, Lot, Place};
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut snapshot = host.snapshot();
    let grain = snapshot
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "grain")
        .unwrap()
        .id;
    let output = snapshot
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.id != grain)
        .unwrap()
        .id;
    let recipe = snapshot
        .core
        .physical
        .recipes
        .iter()
        .map(|recipe| recipe.id)
        .max()
        .unwrap_or(0)
        + 1;
    snapshot
        .core
        .physical
        .recipes
        .push(game_production::Recipe {
            id: recipe,
            name: "choice work".into(),
            ticks: 2,
            inputs: vec![game_production::Amount {
                good: grain,
                quantity: 2,
            }],
            outputs: vec![game_production::Amount {
                good: output,
                quantity: 1,
            }],
        });
    for person in &mut snapshot.core.people {
        person.willing_to_work = true;
        person.hunger = 25;
    }
    snapshot.autowork = Some(game_autowork::Autowork {
        next_id: 1,
        policies: (1..=3)
            .map(|person| game_autowork::Policy {
                person,
                recipe,
                enabled: true,
                disregard_claims: false,
            })
            .collect(),
        requests: None,
    });
    let profiles = std::sync::Arc::make_mut(
        snapshot
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    for person in profiles.iter_mut() {
        person.preferences.push(game_personal_choice::Preference {
            domain: 4,
            enabled: true,
            bias: 100,
            weight: 1000,
        });
    }
    profiles[2].idle = 1000;
    let stock = snapshot
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|container| {
            container.place
                == Place::Stock {
                    region: 1,
                    good: grain,
                }
        })
        .unwrap();
    *stock = Container::new(
        stock.place,
        100,
        vec![Lot {
            batch: None,
            item: None,
            good: grain,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let output_place = Place::Stock {
        region: 1,
        good: output,
    };
    if !snapshot
        .core
        .physical
        .custody
        .containers
        .iter()
        .any(|container| container.place == output_place)
    {
        snapshot
            .core
            .physical
            .custody
            .containers
            .push(Container::new(output_place, 100, vec![]).unwrap());
        snapshot
            .core
            .physical
            .custody
            .containers
            .sort_by_key(|container| container.place);
    }
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut alternatives = snapshot.clone();
                let mut other_recipe = alternatives
                    .core
                    .physical
                    .recipes
                    .iter()
                    .find(|row| row.id == recipe)
                    .unwrap()
                    .clone();
                other_recipe.id = recipe + 1;
                other_recipe.name = "alternative personal work".into();
                alternatives.core.physical.recipes.push(other_recipe);
                let stock = alternatives
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|container| {
                        container.place
                            == Place::Stock {
                                region: 1,
                                good: grain,
                            }
                    })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    100,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: grain,
                        quantity: 10,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                alternatives
                    .autowork
                    .as_mut()
                    .unwrap()
                    .policies
                    .push(game_autowork::Policy {
                        person: 1,
                        recipe: recipe + 1,
                        enabled: true,
                        disregard_claims: false,
                    });
                let profiles = std::sync::Arc::make_mut(
                    alternatives
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                profiles[0]
                    .actions
                    .push(game_personal_choice::ActionPreference {
                        key: game_personal_choice::Key {
                            domain: 4,
                            action: u64::from(recipe + 1),
                        },
                        enabled: true,
                        bias: 100,
                    });
                let mut before_meeting = alternatives.clone();
                let profiles = std::sync::Arc::make_mut(
                    before_meeting
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                for profile in profiles {
                    profile.idle = 10_000;
                }
                let mut before_meeting = CoreHost::resume(before_meeting).unwrap();
                assert_eq!(
                    before_meeting
                        .advance_continuous(900_000, &[])
                        .unwrap()
                        .failure,
                    None
                );
                let mut lesson_state = before_meeting.snapshot();
                lesson_state.schedule.as_mut().unwrap().personal_choices = alternatives
                    .schedule
                    .as_ref()
                    .unwrap()
                    .personal_choices
                    .clone();
                let profiles = std::sync::Arc::make_mut(
                    lesson_state
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                profiles[1]
                    .actions
                    .push(game_personal_choice::ActionPreference {
                        key: game_personal_choice::Key {
                            domain: 4,
                            action: u64::from(recipe + 1),
                        },
                        enabled: true,
                        bias: 100,
                    });
                use game_economy_skills::recipe_knowledge::{
                    Knowledge as RecipeKnowledge, Mind as RecipeMind,
                };
                lesson_state.skills = Some(game_economy::core_interval::CoreSkills {
                    practice_period_millis: None,
                    owner: game_economy_skills::Skills {
                        rules: vec![],
                        aliases: vec![],
                        catalog_training: None,
                        records: vec![],
                        events: vec![],
                        lessons: vec![],
                        teachers: vec![],
                        inherit_teachers: false,
                        recipe_knowledge: Some(RecipeKnowledge {
                            required: vec![recipe + 1],
                            minds: vec![
                                RecipeMind {
                                    person: 1,
                                    known: vec![recipe + 1],
                                    share: vec![],
                                    share_learned: false,
                                    willing_to_share: true,
                                    willing_to_learn: false,
                                    requests: vec![],
                                    honor_requests: true,
                                    accept_unsolicited: true,
                                    capacity: 2,
                                },
                                RecipeMind {
                                    person: 2,
                                    known: vec![],
                                    share: vec![],
                                    share_learned: true,
                                    willing_to_share: true,
                                    willing_to_learn: true,
                                    requests: vec![recipe + 1],
                                    honor_requests: false,
                                    accept_unsolicited: false,
                                    capacity: 2,
                                },
                            ],
                            birth_profile: None,
                            events: vec![],
                        }),
                    },
                    practiced: vec![],
                    completed: vec![],
                    invoked_work: None,
                });
                lesson_state.social = Some(game_economy::core_interval::CoreSocial {
                    stock_questions: None,
                    personal_inquiry: None,
                    wellbeing: None,
                    elapsed: None,
                    owner: game_social::Social {
                        rules: game_social::Rules {
                            interval: 1,
                            min_health: 1,
                            max_hunger: 100,
                            familiarity_gain: 1,
                            familiarity_max: 10,
                            relationship_retention: None,
                        },
                        inherit_births: false,
                        participants: vec![
                            game_social::Participant {
                                person: 1,
                                willing: true,
                            },
                            game_social::Participant {
                                person: 2,
                                willing: true,
                            },
                        ],
                        pressures: vec![],
                        relationships: vec![],
                        events: vec![],
                        needs: None,
                    },
                    last_tick: None,
                    language: None,
                    signals: None,
                });
                let mut refusing = lesson_state.clone();
                refusing
                    .skills
                    .as_mut()
                    .unwrap()
                    .owner
                    .recipe_knowledge
                    .as_mut()
                    .unwrap()
                    .minds[1]
                    .willing_to_learn = false;
                let mut refusing = CoreHost::resume(refusing).unwrap();
                assert_eq!(refusing.meet_autonomously(&[]).unwrap().len(), 1);
                assert!(
                    refusing
                        .snapshot()
                        .skills
                        .unwrap()
                        .owner
                        .recipe_knowledge
                        .unwrap()
                        .minds[1]
                        .known
                        .is_empty()
                );
                let mut learning = CoreHost::resume(lesson_state).unwrap();
                assert_eq!(
                    learning
                        .preview_personal_choices(&[])
                        .unwrap()
                        .0
                        .iter()
                        .find(|row| row.actor == 2)
                        .unwrap()
                        .key
                        .action,
                    u64::from(recipe)
                );
                assert_eq!(learning.meet_autonomously(&[]).unwrap().len(), 1);
                assert!(learning.history_view().recipe_learning[0].requested);
                assert_eq!(
                    learning
                        .snapshot()
                        .skills
                        .as_ref()
                        .unwrap()
                        .owner
                        .recipe_knowledge
                        .as_ref()
                        .unwrap()
                        .minds[1]
                        .known,
                    vec![recipe + 1]
                );
                assert_eq!(
                    learning
                        .preview_personal_choices(&[])
                        .unwrap()
                        .0
                        .iter()
                        .find(|row| row.actor == 2)
                        .unwrap()
                        .key
                        .action,
                    u64::from(recipe + 1)
                );
                let saved = serde_json::to_string(&learning.snapshot()).unwrap();
                assert_eq!(
                    CoreHost::resume(serde_json::from_str(&saved).unwrap())
                        .unwrap()
                        .snapshot(),
                    learning.snapshot()
                );
                let mut chooser = CoreHost::resume(alternatives).unwrap();
                let chosen = chooser.preview_personal_choices(&[]).unwrap().0;
                assert_eq!(
                    chosen.iter().find(|row| row.actor == 1).unwrap().key.action,
                    u64::from(recipe + 1)
                );
                let checkpoint = serde_json::to_string(&chooser.snapshot()).unwrap();
                let mut restored =
                    CoreHost::resume(serde_json::from_str(&checkpoint).unwrap()).unwrap();
                assert_eq!(chooser.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(chooser.snapshot(), restored.snapshot());
                assert!(
                    chooser
                        .snapshot()
                        .core
                        .physical
                        .work
                        .iter()
                        .any(|row| row.job.worker == 1 && row.job.recipe == recipe + 1)
                );
                let mut host = CoreHost::resume(snapshot.clone()).unwrap();
                let (intentions, _) = host.preview_personal_choices(&[]).unwrap();
                assert_eq!(
                    intentions
                        .iter()
                        .filter(|intent| intent.key.domain == 4)
                        .count(),
                    2
                );
                let mut pending = snapshot.clone();
                pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenWork {
                    meal_people: vec![],
                    intents: std::sync::Arc::new(intentions),
                    construction_after: true,
                    carrying_after: true,
                    maintenance_after: false,
                    remaining: None,
                };
                let mut stale = pending.clone();
                stale.autowork.as_mut().unwrap().policies[0].enabled = false;
                let mut stale = CoreHost::resume(stale).unwrap();
                let stale_run = stale.advance_continuous(1, &[]).unwrap();
                assert_eq!(stale_run.failure, None);
                assert!(stale_run.events.iter().any(|event| matches!(event,
                    CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row|
                        row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
                assert!(
                    stale
                        .snapshot()
                        .core
                        .physical
                        .work
                        .iter()
                        .all(|job| job.job.worker != 1)
                );
                let saved = serde_json::to_string(&pending).unwrap();
                let mut resumed = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                let decisions: Vec<_> = run
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows),
                        _ => None,
                    })
                    .flatten()
                    .filter(|event| event.key.is_some_and(|key| key.domain == 4))
                    .collect();
                assert_eq!(decisions.len(), 2);
                assert_eq!(
                    decisions
                        .iter()
                        .filter(|event| event.outcome == CoreChoiceOutcome::Accepted)
                        .count(),
                    1
                );
                assert_eq!(
                    decisions
                        .iter()
                        .filter(|event| event.outcome == CoreChoiceOutcome::Denied)
                        .count(),
                    1
                );
                assert_eq!(host.snapshot(), resumed.snapshot());
                let active = host.snapshot();
                let mut active_restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&active).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(
                    active_restored.advance_continuous(1, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), active_restored.snapshot());
                host.snapshot()
            })
    };
    assert_eq!(run(1), run(4));
    let mut alternative = snapshot;
    let stock = alternative
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|container| {
            container.place
                == Place::Stock {
                    region: 1,
                    good: grain,
                }
        })
        .unwrap();
    *stock = Container::new(
        stock.place,
        100,
        vec![Lot {
            batch: None,
            item: None,
            good: grain,
            quantity: 20,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let people = std::sync::Arc::make_mut(
        alternative
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    people[1]
        .preferences
        .iter_mut()
        .find(|preference| preference.domain == 2)
        .unwrap()
        .bias = 200;
    let mut host = CoreHost::resume(alternative).unwrap();
    let (intentions, _) = host.preview_personal_choices(&[]).unwrap();
    assert_eq!(
        intentions
            .iter()
            .find(|intent| intent.actor == 1)
            .unwrap()
            .key
            .domain,
        4
    );
    assert_eq!(
        intentions
            .iter()
            .find(|intent| intent.actor == 2)
            .unwrap()
            .key
            .domain,
        2
    );
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(
        result
            .events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::LocalCarries(rows)
        if rows.iter().any(|row| row.person == 2 && row.moved)))
    );
    assert!(
        host.snapshot()
            .core
            .physical
            .work
            .iter()
            .any(|job| job.job.worker == 1)
    );
    assert!(
        host.snapshot()
            .core
            .physical
            .work
            .iter()
            .all(|job| job.job.worker != 2)
    );
}

#[test]
fn individual_capability_allows_young_workers_and_can_limit_adults() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    use game_lots::{Container, Lot, Place};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut snapshot = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-work-capabilities.toml"), &root.join("content")
            ).unwrap().snapshot();
            let family = snapshot.family.as_mut().unwrap();
            family.members[0].age = 5;
            family.members[0].genome.alleles[1] = [1000, 1000];
            family.members[1].age = 18;
            family.members[1].genome.alleles[1] = [100, 100];
            for person in &mut snapshot.core.people { person.willing_to_work = true; }
            let grain = snapshot.core.physical.goods.iter().find(|good| good.name == "grain").unwrap().id;
            let output = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let recipe = snapshot.core.physical.recipes.iter().map(|recipe| recipe.id).max().unwrap_or(0) + 1;
            snapshot.core.physical.recipes.push(game_production::Recipe {
                id: recipe, name: "light work".into(), ticks: 2,
                inputs: vec![game_production::Amount { good: grain, quantity: 1 }],
                outputs: vec![game_production::Amount { good: output, quantity: 1 }],
            });
            for (good, quantity) in [(grain, 2), (output, 0)] {
                let place = Place::Stock { region: 1, good };
                let lots = if quantity == 0 { vec![] } else { vec![Lot { batch: None, item: None, good, quantity, freshness: Default::default(), expires_at: None }] };
                snapshot.core.physical.custody.containers.retain(|row| row.place != place);
                snapshot.core.physical.custody.containers.push(Container::new(place, 100, lots).unwrap());
            }
            snapshot.core.physical.custody.containers.sort_by_key(|row| row.place);
            snapshot.autowork = Some(game_autowork::Autowork {
                next_id: 1,
                policies: (1..=2).map(|person| game_autowork::Policy { person, recipe, enabled: true, disregard_claims: false }).collect(),
                requests: None,
            });
            snapshot.schedule.as_mut().unwrap().personal_choices = Some(std::sync::Arc::new((1..=2).map(|id| game_personal_choice::Person {
                id, idle: 0, act_on_tie: false, preferences: vec![game_personal_choice::Preference { domain: 4, enabled: true, bias: 10, weight: 1000 }], actions: vec![],
            }).collect()));
            let mut ordinary = snapshot.clone();
            ordinary.schedule.as_mut().unwrap().personal_choices = None;
            ordinary.core.people[0].hunger = 100;
            let mut ordinary = CoreHost::resume(ordinary).unwrap();
            assert_eq!(ordinary.preview_autonomous_work(&[], 1).unwrap().iter().map(|row| row.person).collect::<Vec<_>>(), [1]);
            assert_eq!(ordinary.start_autonomous_work(&[], 1).unwrap().iter().filter(|(_, accepted)| *accepted).count(), 1);
            assert!(ordinary.snapshot().core.physical.work.iter().any(|work| work.job.worker == 1));
            let mut capacity_case = snapshot.clone();
            let stock = Place::Stock { region: 1, good: grain };
            let slot = capacity_case.core.physical.custody.containers.binary_search_by_key(&stock, |row| row.place).unwrap();
            capacity_case.core.physical.custody.containers[slot] = Container::new(stock, 100, vec![Lot {
                batch: None, item: None, good: grain, quantity: 6, freshness: Default::default(), expires_at: None,
            }]).unwrap();
            let mut capacity_case = CoreHost::resume(capacity_case).unwrap();
            assert_eq!(capacity_case.advance_continuous(1, &[1, 2]).unwrap().failure, None);
            let lifts: Vec<_> = (1..=2).map(|person| game_lots::Transaction {
                id: person,
                movements: vec![game_lots::Movement { id: person, from: stock, to: Some(Place::Person(person)),
                    good: grain, quantity: 3, item: None, batch: None }],
                creations: vec![],
            }).collect();
            let accepted: Vec<_> = capacity_case.transfer_goods(&lifts).unwrap().transactions.into_iter()
                .filter_map(|row| row.accepted.then_some(row.id)).collect();
            assert_eq!(accepted, [2]);
            for physical_limit in [false, true] {
                let mut manual = snapshot.clone();
                manual.core.people[0].controlled = true;
                manual.core.people[0].hunger = 100;
                for policy in &mut manual.autowork.as_mut().unwrap().policies { policy.enabled = false; }
                if physical_limit { manual.family.as_mut().unwrap().members[0].genome.alleles[1] = [0, 0]; }
                else { manual.work_capabilities = None; }
                let mut manual = CoreHost::resume(manual).unwrap();
                let before = manual.snapshot();
                let selected = game_economy_player::interval::Player::new(&mut manual, 1).unwrap().start_work(recipe, 1).unwrap();
                assert_eq!(selected.is_some(), !physical_limit);
                if selected.is_none() { assert_eq!(manual.snapshot(), before); }
                if let Some(job) = selected {
                    assert_eq!(job, 1);
                    assert_eq!(game_economy_player::interval::Player::new(&mut manual, 1).unwrap().view().unwrap().job.unwrap().id, job);
                    let saved = serde_json::to_string(&manual.snapshot()).unwrap();
                    let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                    let before = restored.snapshot();
                    assert!(game_economy_player::interval::Player::new(&mut restored, 1).unwrap().stop_work(job + 1).is_err());
                    assert_eq!(restored.snapshot(), before);
                    game_economy_player::interval::Player::new(&mut restored, 1).unwrap().stop_work(job).unwrap();
                    let stopped = restored.snapshot();
                    assert_eq!(stopped.schedule.as_ref().unwrap().next_player_job_id, 2);
                    let quantum = stopped.core.physical.tick_millis;
                    let mut player = game_economy_player::interval::Player::new(&mut restored, 1).unwrap();
                    assert_eq!(player.advance(quantum).unwrap().failure, None);
                    assert_eq!(player.start_work(recipe, 1).unwrap(), Some(2));
                }
            }
            let mut host = CoreHost::resume(snapshot.clone()).unwrap();
            let (choices, _) = host.preview_personal_choices(&[]).unwrap();
            assert!(choices.iter().any(|row| row.actor == 1 && row.key.domain == 4));
            assert!(!choices.iter().any(|row| row.actor == 2 && row.key.domain == 4));
            let mut stale = snapshot.clone();
            stale.family.as_mut().unwrap().members[0].genome.alleles[1] = [0, 0];
            stale.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenWork {
                meal_people: vec![], intents: std::sync::Arc::new(choices), construction_after: false,
                carrying_after: false, maintenance_after: false, remaining: None,
            };
            let mut stale = CoreHost::resume(stale).unwrap();
            let stale_result = stale.advance_continuous(1, &[]).unwrap();
            assert_eq!(stale_result.failure, None);
            assert!(stale_result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale))));
            assert!(stale.snapshot().core.physical.work.is_empty());
            let stale_stock = stale.snapshot().core.physical.custody.containers.into_iter()
                .find(|row| row.place == Place::Stock { region: 1, good: grain }).unwrap();
            assert_eq!(stale_stock.used, 2);
            let result = host.advance_continuous(1, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Accepted))));
            let started = host.snapshot();
            assert!(started.core.physical.work.iter().any(|row| row.job.worker == 1));
            assert!(!started.core.physical.work.iter().any(|row| row.job.worker == 2));
            let mut weaker = started.clone();
            weaker.family.as_mut().unwrap().members[0].genome.alleles[1] = [0, 0];
            assert!(CoreHost::resume(weaker).is_ok());
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&started).unwrap()).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), restored.snapshot());
            let mut legacy = snapshot;
            legacy.work_capabilities = None;
            let mut legacy = CoreHost::resume(legacy).unwrap();
            let (choices, _) = legacy.preview_personal_choices(&[]).unwrap();
            assert!(choices.iter().any(|row| row.actor == 1 && row.key.domain == 4));
            assert!(choices.iter().any(|row| row.actor == 2 && row.key.domain == 4));
            assert_eq!(legacy.advance_continuous(1, &[]).unwrap().failure, None);
            assert!(legacy.snapshot().core.physical.work.iter().any(|row| row.job.worker == 1));
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_independently_choose_repairs_before_site_contention() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    use game_economy_building::maintenance::{Condition, Maintenance, Policy, Rule};
    use game_economy_work::sites::Site;
    use game_lots::{Container, Lot, Place};

    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut snapshot = host.snapshot();
    for person in &mut snapshot.core.people[..2] {
        person.hunger = 25;
    }
    let good = snapshot
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "grain")
        .unwrap()
        .id;
    for id in 1..=2 {
        let bag = snapshot
            .core
            .physical
            .custody
            .containers
            .iter_mut()
            .find(|container| container.place == Place::Person(id))
            .unwrap();
        *bag = Container::new(
            Place::Person(id),
            10,
            vec![Lot {
                batch: None,
                item: None,
                good,
                quantity: 2,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap();
    }
    let sites = snapshot.sites.as_mut().unwrap();
    sites.facilities.next_id = 2;
    sites.facilities.sites.push(Site {
        id: 1,
        region: 1,
        kind: "mill".into(),
        capacity: 1,
    });
    sites.maintenance = Some(Maintenance {
        rules: vec![Rule {
            kind: "mill".into(),
            wear_limit: 10,
            wear_per_slot: 1,
            repair_good: good,
            repair_quantity: 1,
        }],
        conditions: vec![Condition { site: 1, wear: 5 }],
        policies: (1..=2)
            .map(|person| Policy {
                person,
                site: 1,
                willing: true,
                pressured_by: None,
                pressure_threshold: None,
                disregard_claims: false,
            })
            .collect(),
        events: vec![],
    });
    let profiles = std::sync::Arc::make_mut(
        snapshot
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    for profile in &mut profiles[..2] {
        profile.preferences.push(game_personal_choice::Preference {
            domain: 3,
            enabled: true,
            bias: 100,
            weight: 1000,
        });
    }
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(snapshot.clone()).unwrap();
                let (intentions, _) = host.preview_personal_choices(&[]).unwrap();
                assert_eq!(
                    intentions
                        .iter()
                        .filter(|intent| intent.key.domain == 3)
                        .count(),
                    2
                );
                let mut pending = snapshot.clone();
                pending.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenMaintenance {
                    meal_people: vec![],
                    intents: std::sync::Arc::new(intentions),
                    construction_after: true,
                    carrying_after: true,
                    work_after: false,
                    remaining: None,
                };
                let saved = serde_json::to_string(&pending).unwrap();
                let mut resumed = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let choices: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows),
                        _ => None,
                    })
                    .flatten()
                    .filter(|row| row.key.is_some_and(|key| key.domain == 3))
                    .collect();
                assert_eq!(choices.len(), 2);
                assert_eq!(
                    choices
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Accepted)
                        .count(),
                    1
                );
                assert_eq!(
                    choices
                        .iter()
                        .filter(|row| row.outcome == CoreChoiceOutcome::Denied)
                        .count(),
                    1
                );
                assert_eq!(
                    host.snapshot()
                        .sites
                        .as_ref()
                        .unwrap()
                        .maintenance
                        .as_ref()
                        .unwrap()
                        .conditions[0]
                        .wear,
                    0
                );
                assert_eq!(host.snapshot(), resumed.snapshot());
                host.snapshot()
            })
    };
    assert_eq!(run(1), run(4));
    let mut refusal = snapshot;
    let profiles = std::sync::Arc::make_mut(
        refusal
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    for person in &mut profiles[..2] {
        person.preferences.last_mut().unwrap().enabled = false;
    }
    let mut host = CoreHost::resume(refusal).unwrap();
    assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
    assert_eq!(
        host.snapshot()
            .sites
            .unwrap()
            .maintenance
            .unwrap()
            .conditions[0]
            .wear,
        5
    );
}

fn run_scenario(workers: usize) -> serde_json::Value {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core.toml"),
                &root.join("content"),
            )
            .unwrap();
            assert_eq!(
                host.advance_continuous(7_200_000, &[]).unwrap().failure,
                None
            );
            let snapshot = host.snapshot();
            assert_eq!(snapshot.core.people.len(), 3);
            assert_eq!(snapshot.core.people[0].health, 94);
            assert_eq!(snapshot.family.as_ref().unwrap().totals.births, 1);
            assert!(snapshot.animal_restraints.is_some());
            assert_eq!(snapshot.medical.as_ref().unwrap().policies.len(), 1);
            assert_eq!(snapshot.goals.as_ref().unwrap().people.len(), 1);
            let purpose = &snapshot.purpose.as_ref().unwrap().owner;
            assert_eq!(purpose.people.len(), 3);
            assert_eq!(purpose.people[0].deprivation, 2);
            assert_eq!(purpose.people[2].eligible_at, 13);
            assert!(
                snapshot
                    .dependent_care
                    .as_ref()
                    .unwrap()
                    .events
                    .iter()
                    .any(|event| event.child == 3 && event.caregiver == Some(2))
            );
            assert!(snapshot.gathering.as_ref().unwrap().nodes[0].available < 20);
            assert_eq!(snapshot.fauna.as_ref().unwrap().animals[0].age, 4);
            let saved = serde_json::to_string(&snapshot).unwrap();
            let mut resumed = game_economy::core_interval::CoreHost::resume(
                serde_json::from_str(&saved).unwrap(),
            )
            .unwrap();
            assert_eq!(
                host.advance_continuous(3_600_000, &[]).unwrap().failure,
                None
            );
            assert_eq!(
                resumed.advance_continuous(3_600_000, &[]).unwrap().failure,
                None
            );
            let result = serde_json::to_value(host.snapshot()).unwrap();
            assert_eq!(result, serde_json::to_value(resumed.snapshot()).unwrap());
            result
        })
}

#[test]
fn authored_core_scenario_runs_and_survives_save_resume() {
    assert_eq!(run_scenario(1), run_scenario(6));
}

#[test]
fn personal_choices_use_absolute_time_instead_of_tick_number() {
    use game_economy::core_interval::CoreHost;
    let root = root();
    let initial = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let decide = |quantum: u64, tick: u64, seed: u64, workers: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = initial.clone();
                state.core.seed = seed;
                state.core.boundary_millis = Some(3_600_000);
                state.core.physical.tick_millis = quantum;
                state.core.physical.custody.tick = tick;
                state.core.physical.work_interval.as_mut().unwrap().tick = tick;
                let people = std::sync::Arc::make_mut(
                    state
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                for preference in &mut people[0].preferences {
                    preference.bias = 100;
                }
                let host = CoreHost::resume(state).unwrap();
                host.preview_personal_choices(&[])
                    .unwrap()
                    .0
                    .into_iter()
                    .map(|intent| (intent.actor, intent.key))
                    .collect::<Vec<_>>()
            })
    };
    let mut chosen = std::collections::HashSet::new();
    for seed in 1..=32 {
        let hourly = decide(3_600_000, 1, seed, 1);
        let minute = decide(60_000, 60, seed, 4);
        assert_eq!(hourly, minute);
        chosen.insert(hourly.iter().find(|row| row.0 == 1).unwrap().1.domain);
    }
    assert!(
        chosen.len() > 1,
        "test must exercise randomized choice ties"
    );
}

#[test]
fn authored_work_time_and_byproducts_survive_different_settlement_intervals() {
    use std::fs;
    let directory = std::env::temp_dir().join(format!(
        "legacy-work-outputs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
    ));
    let objects = directory.join("objects");
    let workshop = directory.join("workshop");
    fs::create_dir_all(&objects).unwrap();
    fs::create_dir_all(&workshop).unwrap();
    let objects_file = objects.join("goods.toml");
    let recipes_file = workshop.join("recipes.toml");
    let scenario_file = directory.join("scenario.toml");
    fs::write(
        &objects_file,
        r#"
id = "test.objects"
version = 1
[data.objects.log]
id = 1
name = "Log"
[data.objects.plank]
id = 2
name = "Plank"
[data.objects.offcut]
id = 3
name = "Offcut"
"#,
    )
    .unwrap();
    fs::write(
        &recipes_file,
        r#"
id = "test.recipes"
version = 1
[data.recipes.saw]
inputs = { log = 1 }
outputs = { plank = 2, offcut = 1 }
duration = 200
"#,
    )
    .unwrap();
    let scenario = r#"
seed = 7
tick_millis = QUANTUM
work_rate_period_millis = 100
stock_capacity = 100
food_relief_divisor = 20

[rules]
meal_threshold = 5
starvation_threshold = 50
max_health = 100
carrying_capacity = 10
max_work_hunger = 20

[[regions]]
id = 1
stock = { log = 1 }

[[people]]
id = 1
region = 1
health = 100
hunger = 0
controlled = true
willing_to_work = false
seek_meals = false
"#;
    for quantum in [1000, 150] {
        fs::write(
            &scenario_file,
            scenario.replace("QUANTUM", &quantum.to_string()),
        )
        .unwrap();
        let mut host = game_economy_cli::core_scenario(&scenario_file, &directory).unwrap();
        let opening = host.snapshot();
        let recipe = &opening.core.physical.recipes[0];
        assert_eq!(recipe.ticks, 2);
        assert_eq!(recipe.outputs.len(), 2);
        let mut player = game_economy_player::interval::Player::new(&mut host, 1).unwrap();
        assert_eq!(player.start_work(recipe.id, 1).unwrap(), Some(1));
        assert!(player.advance(199).unwrap().failure.is_none());
        let quantity = |host: &game_economy::core_interval::CoreHost, name| {
            let state = host.snapshot();
            let good = state
                .core
                .physical
                .goods
                .iter()
                .find(|good| good.name == name)
                .unwrap()
                .id;
            state
                .core
                .physical
                .custody
                .containers
                .iter()
                .flat_map(|container| &container.lots)
                .filter(|lot| lot.good == good)
                .map(|lot| lot.quantity)
                .sum::<u64>()
        };
        assert_eq!(quantity(&host, "plank"), 0);
        assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
        assert_eq!(quantity(&host, "plank"), 2);
        assert_eq!(quantity(&host, "offcut"), 1);
        assert_eq!(quantity(&host, "log"), 0);
    }
    for path in [&scenario_file, &recipes_file, &objects_file] {
        fs::remove_file(path).unwrap();
    }
    for path in [&objects, &workshop, &directory] {
        fs::remove_dir(path).unwrap();
    }
}

#[test]
fn authored_decision_cadence_is_independent_of_physical_quantum() {
    let root = root();
    let source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-personal-choices.toml"))
            .unwrap();
    let scenario = source.replacen(
        "tick_millis = 900000",
        "tick_millis = 900000\ndecision_period_millis = 300000",
        1,
    );
    let path = std::env::temp_dir().join(format!(
        "legacy-decision-period-{}-{}.toml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::write(&path, scenario).unwrap();
    let mut host = game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
    std::fs::remove_file(path).unwrap();
    let initial = host.snapshot();
    assert_eq!(initial.core.physical.tick_millis, 900_000);
    assert_eq!(initial.schedule.unwrap().period_millis, 300_000);
    let result = host.advance_continuous(600_001, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert_eq!(result.decisions, 3);
    assert_eq!(result.boundaries, 0);
}

#[test]
fn authored_elapsed_recovery_restores_physical_capability() {
    let root = root();
    let source =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-personal-choices.toml"))
            .unwrap()
            .replace("\r\n", "\n");
    let scenario = source.replacen(
        "health = 100\nhunger = 0",
        "health = 0\nimmortal = { recovery_rate = { units = 4, per_millis = 1000 } }\nhunger = 0",
        1,
    );
    let path = std::env::temp_dir().join(format!(
        "legacy-elapsed-recovery-{}-{}.toml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::write(&path, scenario).unwrap();
    let mut host = game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(host.snapshot().core.people[0].health, 0);
    let result = host.advance_continuous(250, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert_eq!(host.snapshot().core.people[0].health, 1);
}

#[test]
fn integrated_minute_world_runs_with_personal_choices_and_borrowed_history() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-history-integrated-minute.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let initial = host.snapshot();
                assert_eq!(initial.core.physical.tick_millis, 60_000);
                assert_eq!(
                    initial.fatigue.as_ref().unwrap().rate_period_millis,
                    Some(3_600_000)
                );
                assert_eq!(
                    initial.core.rules.hunger_rate,
                    Some(game_economy::core_interval::HungerRate {
                        units: 1,
                        per_millis: 3_600_000
                    })
                );
                assert_eq!(initial.schedule.as_ref().unwrap().period_millis, 3_600_000);
                assert_eq!(
                    initial
                        .schedule
                        .as_ref()
                        .unwrap()
                        .personal_choices
                        .as_ref()
                        .unwrap()
                        .len(),
                    60
                );
                assert!(initial.schedule.as_ref().unwrap().birth_choices.is_some());
                let known = initial
                    .skills
                    .as_ref()
                    .unwrap()
                    .owner
                    .recipe_knowledge
                    .as_ref()
                    .unwrap();
                let fixture = initial
                    .core
                    .physical
                    .recipes
                    .iter()
                    .find(|recipe| recipe.name == "fixture-tool")
                    .unwrap()
                    .id;
                assert_eq!(known.minds[0].known, vec![fixture]);
                assert!(known.minds[0].honor_requests);
                assert_eq!(known.minds[5].requests, [fixture]);
                assert!(!known.minds[5].accept_unsolicited);
                assert!(known.birth_profile.is_some());
                assert!(initial.mechanics.is_some());
                assert!(
                    initial
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .provenance
                        .as_ref()
                        .unwrap()
                        .genetics
                        .is_some()
                );
                let result = host.advance_continuous(48 * 3_600_000, &[]).unwrap();
                assert_eq!(result.failure, None);
                let snapshot = host.snapshot();
                let view = host.history_view();
                assert_eq!(view.tick, snapshot.core.physical.custody.tick);
                assert_eq!(view.animals, snapshot.fauna.as_ref().unwrap().animals);
                assert_eq!(view.family_events, snapshot.family.as_ref().unwrap().events);
                let social = snapshot.social.as_ref().unwrap();
                assert_eq!(
                    view.language_events,
                    social.language.as_ref().unwrap().events
                );
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), snapshot);
                serde_json::to_value(snapshot).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn integrated_world_keeps_the_same_state_with_irregular_elapsed_advances() {
    use game_economy::core_interval::CoreHost;
    let root = root();
    let opening = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-history-integrated-minute.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let simulate = |workers, slices: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                host.detach_player_control().unwrap();
                let mut events = Vec::new();
                for (index, &size) in slices.iter().enumerate() {
                    let run = host.advance_continuous(size, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    assert_eq!(run.elapsed_millis, size);
                    events.extend(run.events);
                    if index == 2 {
                        let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                    }
                }
                (host.snapshot(), events)
            })
    };
    const DAY: u64 = 86_400_000;
    let irregular = [1, 24_131, 599_983, 3_602_104, 82_173_781];
    assert_eq!(irregular.iter().sum::<u64>(), DAY);
    let (whole, whole_events) = simulate(1, &[DAY]);
    let (subdivided, subdivided_events) = simulate(4, &irregular);
    assert_eq!(whole, subdivided);
    assert_eq!(whole_events.len(), subdivided_events.len());
    for (index, (a, b)) in whole_events.iter().zip(&subdivided_events).enumerate() {
        assert_eq!(a, b, "observation {index}");
    }
}

#[test]
fn hourly_history_food_supply_supports_founders_and_is_worker_deterministic() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-history-hourly.toml"),
                    &root.join("content"),
                )
                .unwrap();
                // The earlier hourly configuration exhausted food and began
                // losing people before hour 1,000, after its initial stocks ran out.
                for _ in 0..1_200 {
                    let result = host.advance_continuous(3_600_000, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    assert_eq!(result.boundaries, 1);
                }
                let snapshot = host.snapshot();
                assert!(snapshot.core.people.iter().filter(|p| p.health > 0).count() >= 55);
                // Hunting is enabled, so some founder animals may be killed.
                assert!(
                    snapshot
                        .fauna
                        .as_ref()
                        .unwrap()
                        .animals
                        .iter()
                        .filter(|a| a.health > 0)
                        .count()
                        >= 10
                );
                serde_json::to_value(snapshot).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn archiving_opinion_events_preserves_decisions_and_every_event() {
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| {
            let root = root();
            let scenario = root.join("content/scenarios/economy-history-hourly.toml");
            let mut retained =
                game_economy_cli::core_scenario(&scenario, &root.join("content")).unwrap();
            let mut archived =
                game_economy_cli::core_scenario(&scenario, &root.join("content")).unwrap();
            let mut events = Vec::new();
            for _ in 0..168 {
                assert!(
                    retained
                        .advance_continuous(3_600_000, &[])
                        .unwrap()
                        .failure
                        .is_none()
                );
                assert!(
                    archived
                        .advance_continuous(3_600_000, &[])
                        .unwrap()
                        .failure
                        .is_none()
                );
                events.extend(archived.take_opinion_events());
            }
            let mut original = retained.snapshot();
            let mut expected = std::mem::take(&mut original.opinions.as_mut().unwrap().events);
            assert!(!events.is_empty());
            let key = |event: &game_opinions::Event| {
                (
                    event.tick,
                    event.observer,
                    event.target,
                    event.before,
                    event.after,
                )
            };
            events.sort_by_key(key);
            expected.sort_by_key(key);
            assert_eq!(events, expected);
            assert_eq!(original, archived.snapshot());
        });
}

#[test]
fn authored_language_runs_in_meetings_and_survives_resume() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let path = root.join("content/scenarios/economy-history-hourly.toml");
                let mut host =
                    game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
                for _ in 0..20 {
                    assert!(
                        host.advance_continuous(3_600_000, &[])
                            .unwrap()
                            .failure
                            .is_none()
                    );
                }
                let snapshot = host.snapshot();
                let language = snapshot.social.as_ref().unwrap().language.as_ref().unwrap();
                assert!(language.minds.iter().any(|mind| !mind.words.is_empty()));
                let saved = serde_json::to_string(&snapshot).unwrap();
                let mut resumed = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&saved).unwrap(),
                )
                .unwrap();
                for _ in 0..5 {
                    assert!(
                        host.advance_continuous(3_600_000, &[])
                            .unwrap()
                            .failure
                            .is_none()
                    );
                    assert!(
                        resumed
                            .advance_continuous(3_600_000, &[])
                            .unwrap()
                            .failure
                            .is_none()
                    );
                }
                assert_eq!(host.snapshot(), resumed.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_choose_written_forms_for_their_own_spoken_words() {
    use game_economy::core_interval::CoreHost;
    use game_language::writing::Association;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let before = host.snapshot();
                let language = before.social.as_ref().unwrap().language.as_ref().unwrap();
                let spoken = language
                    .minds
                    .iter()
                    .find(|mind| mind.person == 1)
                    .unwrap()
                    .words[0]
                    .sounds
                    .clone();
                assert!(language.writing.as_ref().unwrap().minds.is_empty());
                assert!(
                    host.choose_written_form(
                        1,
                        Association {
                            sounds: vec![255],
                            marks: vec![1]
                        }
                    )
                    .is_err()
                );
                assert_eq!(host.snapshot(), before);
                host.choose_written_form(
                    1,
                    Association {
                        sounds: spoken.clone(),
                        marks: vec![7],
                    },
                )
                .unwrap();
                let state = host.snapshot();
                let writing = state
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .writing
                    .as_ref()
                    .unwrap();
                assert_eq!(writing.interpretations(1, &[7]), vec![spoken]);
                assert!(writing.interpretations(2, &[7]).is_empty());
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), restored.snapshot());
                assert!(
                    host.snapshot()
                        .social
                        .as_ref()
                        .unwrap()
                        .language
                        .as_ref()
                        .unwrap()
                        .writing
                        .as_ref()
                        .unwrap()
                        .interpretations(2, &[7])
                        .is_empty()
                );
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn personal_marks_require_real_materials_and_are_read_subjectively() {
    use game_economy::core_interval::{CoreHost, CoreMarkInscription};
    use game_language::writing::Association;
    use game_lots::{Movement, Place, Transaction};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
                let word = language.minds[0].words[0].clone();
                assert_eq!(language.minds[1].words[0].sounds, word.sounds);
                host.choose_written_form(
                    1,
                    Association {
                        sounds: word.sounds.clone(),
                        marks: vec![7],
                    },
                )
                .unwrap();
                let before = host.snapshot();
                let choice = CoreMarkInscription {
                    person: 1,
                    sounds: word.sounds.clone(),
                };
                assert!(
                    host.inscribe_marks(&[
                        choice.clone(),
                        CoreMarkInscription {
                            person: 2,
                            sounds: word.sounds.clone()
                        }
                    ])
                    .is_err()
                );
                assert_eq!(host.snapshot(), before);
                let page = host.inscribe_marks(std::slice::from_ref(&choice)).unwrap()[0]
                    .1
                    .unwrap();
                assert_eq!(
                    host.observe_marked_page(1, page).unwrap().meanings,
                    vec![word.meaning]
                );
                assert!(host.observe_marked_page(2, page).is_err());
                assert_eq!(host.inscribe_marks(&[choice]).unwrap(), vec![(1, None)]);
                let state = host.snapshot();
                let writing = state.writing.as_ref().unwrap();
                assert_eq!(writing.pages.len(), 1);
                assert_eq!(writing.pages[0].marks.as_deref(), Some(&[7][..]));
                let transfer = Transaction {
                    id: 1,
                    movements: vec![Movement {
                        id: 1,
                        from: Place::Person(1),
                        to: Some(Place::Person(2)),
                        good: writing.page,
                        quantity: 1,
                        item: Some(page),
                        batch: None,
                    }],
                    creations: vec![],
                };
                assert!(host.transfer_goods(&[transfer]).unwrap().transactions[0].accepted);
                let mut no_language = host.snapshot();
                no_language.social.as_mut().unwrap().language = None;
                let observer = CoreHost::resume(no_language).unwrap();
                let seen = observer.observe_marked_page(2, page).unwrap();
                assert_eq!(seen.marks, vec![7]);
                assert!(seen.meanings.is_empty());
                assert!(
                    host.observe_marked_page(2, page)
                        .unwrap()
                        .meanings
                        .is_empty()
                );
                host.choose_written_form(
                    2,
                    Association {
                        sounds: word.sounds.clone(),
                        marks: vec![7],
                    },
                )
                .unwrap();
                assert_eq!(
                    host.observe_marked_page(2, page).unwrap().meanings,
                    vec![word.meaning]
                );
                let saved = host.snapshot();
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(saved, restored.snapshot());
                assert_eq!(
                    restored.observe_marked_page(2, page).unwrap().meanings,
                    vec![word.meaning]
                );
                serde_json::to_value(saved).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn independent_inscriptions_settle_without_creating_unfunded_pages() {
    use game_economy::core_interval::{CoreHost, CoreMarkInscription};
    use game_language::writing::Association;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-language-topics.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
                let first = language.minds[0].words[0].sounds.clone();
                let second = language.minds[1].words[0].sounds.clone();
                host.choose_written_form(
                    1,
                    Association {
                        sounds: first.clone(),
                        marks: vec![7],
                    },
                )
                .unwrap();
                host.choose_written_form(
                    2,
                    Association {
                        sounds: second.clone(),
                        marks: vec![8],
                    },
                )
                .unwrap();
                let result = host
                    .inscribe_marks(&[
                        CoreMarkInscription {
                            person: 1,
                            sounds: first,
                        },
                        CoreMarkInscription {
                            person: 2,
                            sounds: second,
                        },
                    ])
                    .unwrap();
                assert_eq!(result, vec![(1, Some(1)), (2, None)]);
                let state = host.snapshot();
                let pages = &state.writing.as_ref().unwrap().pages;
                assert_eq!(pages.len(), 1);
                assert_eq!(
                    (pages[0].author, pages[0].marks.as_deref()),
                    (1, Some(&[7][..]))
                );
                assert_eq!(
                    CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                    )
                    .unwrap()
                    .snapshot(),
                    state
                );
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_independently_choose_whether_to_invent_written_forms() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-written-invention.toml"), &root.join("content")
            ).unwrap();
            assert!(host.preview_personal_choices(&[]).unwrap().0.is_empty());
            let result = host.advance_continuous(2_700_001, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
                if rows.iter().any(|row| row.actor == 1 && row.key.is_some_and(|key| key.domain == 17) && row.outcome == CoreChoiceOutcome::Accepted))),
                "events={:?} language={:?}", result.events, host.snapshot().social.as_ref().unwrap().language);
            let state = host.snapshot();
            let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
            let forms = language.writing.as_ref().unwrap();
            assert_eq!(forms.minds.len(), 1);
            assert_eq!(forms.minds[0].person, 1);
            assert_eq!(forms.minds[0].associations.len(), 1);
            assert!(forms.minds.iter().all(|mind| mind.person != 2));
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(900_000, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), restored.snapshot());
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn people_independently_choose_whether_to_inscribe_their_forms() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    fn run(workers: usize, willing: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-written-invention.toml"), &root.join("content")
            ).unwrap().snapshot();
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            people[0].preferences[1].enabled = willing;
            let mut host = CoreHost::resume(state).unwrap();
            let result = host.advance_continuous(4_500_001, &[]).unwrap();
            assert_eq!(result.failure, None);
            let state = host.snapshot();
            let forms = state.social.as_ref().unwrap().language.as_ref().unwrap().writing.as_ref().unwrap();
            assert_eq!(forms.minds[0].person, 1);
            let pages = &state.writing.as_ref().unwrap().pages;
            assert_eq!(pages.len(), usize::from(willing));
            assert_eq!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
                if rows.iter().any(|row| row.actor == 1 && row.key.is_some_and(|key| key.domain == 18) && row.outcome == CoreChoiceOutcome::Accepted))), willing);
            if willing {
                assert_eq!(pages[0].marks.as_deref(), Some(forms.minds[0].associations[0].marks.as_slice()));
                assert_eq!(host.observe_marked_page(1, pages[0].item).unwrap().marks, forms.minds[0].associations[0].marks);
            }
            let restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(state, restored.snapshot());
            serde_json::to_value(state).unwrap()
        })
    }
    for willing in [false, true] {
        assert_eq!(run(1, willing), run(4, willing));
    }
}

#[test]
fn written_explanations_require_real_pages_and_independent_choices() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    fn run(workers: usize, case: &str) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-written-invention.toml"), &root.join("content")
            ).unwrap().snapshot();
            if case == "no_page" {
                std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap())[0].preferences[1].enabled = false;
            }
            let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
            let forms = std::sync::Arc::make_mut(language.writing.as_mut().unwrap());
            if case == "silent" { forms.sharing[0].show = false; }
            if case == "refuse" { forms.sharing[1].adopt = false; }
            if case == "lie" { forms.sharing[0].claimed_sounds = Some(vec![0]); }
            if case == "modify" { forms.sharing[1].adopted_marks = Some(vec![99]); }
            if case == "deaf" { language.minds[1].hear = false; }
            if matches!(case, "pressure" | "no_feelings") {
                forms.sharing[0].show = false;
                forms.sharing[0].show_fear_at_least = Some(1);
                forms.sharing[1].adopt = false;
                forms.sharing[1].adopt_obligation_at_least = Some(1);
            }
            if case == "pressure" {
                state.opinions = Some(serde_json::from_value(serde_json::json!({
                    "rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
                    "records":[{"observer":1,"target":2,"trust":0,"fear":2}, {"observer":2,"target":1,"trust":0,"obligation":2}]
                })).unwrap());
            }
            let mut host = CoreHost::resume(state).unwrap();
            let run = host.advance_continuous(5_400_001, &[]).unwrap();
            assert_eq!(run.failure, None);
            let state = host.snapshot();
            let language = state.social.as_ref().unwrap().language.as_ref().unwrap();
            let forms = language.writing.as_ref().unwrap();
            let explanation = forms.explanations.first();
            let shown = !matches!(case, "no_page" | "silent" | "no_feelings");
            assert_eq!(explanation.is_some(), shown, "case={case}");
            if let Some(event) = explanation {
                assert_eq!((event.speaker, event.listener), (1, 2));
                let page = state.writing.as_ref().unwrap().pages.iter().find(|page| page.item == event.page).unwrap();
                assert_eq!(page.marks.as_ref(), Some(&event.marks));
                assert!(run.events.iter().any(|row| matches!(row, CoreRunEvent::WrittenExplanations(events) if events.contains(event))));
                let adopted = !matches!(case, "refuse" | "deaf");
                assert_eq!(event.adopted.is_some(), adopted, "case={case}");
                if case == "lie" {
                    assert_eq!(event.spoken, vec![0]);
                    assert_ne!(event.spoken, forms.minds[0].associations[0].sounds);
                }
                if case == "modify" { assert_eq!(event.adopted.as_ref().unwrap().marks, vec![99]); }
                if case == "deaf" { assert!(!event.heard); }
            }
            let recipient = forms.minds.iter().find(|mind| mind.person == 2);
            assert_eq!(recipient.is_some(), !matches!(case, "no_page" | "silent" | "refuse" | "deaf" | "no_feelings"));
            let restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(state, restored.snapshot());
            serde_json::to_value(state).unwrap()
        })
    }
    for case in [
        "normal",
        "no_page",
        "silent",
        "refuse",
        "lie",
        "modify",
        "deaf",
        "pressure",
        "no_feelings",
    ] {
        assert_eq!(run(1, case), run(4, case), "case={case}");
    }
}

#[test]
fn people_can_remember_seen_marks_without_adopting_them() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize, hears: bool, remembers: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-written-invention.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
                language.minds[1].hear = hears;
                let forms = std::sync::Arc::make_mut(language.writing.as_mut().unwrap());
                forms.sharing[1].adopt = false;
                if !remembers {
                    forms.sharing[1].remember_capacity = None;
                }
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(
                    host.advance_continuous(5_400_001, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                let forms = state
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .writing
                    .as_ref()
                    .unwrap();
                assert_eq!(forms.observations.len(), usize::from(remembers));
                assert!(forms.minds.iter().all(|mind| mind.person != 2));
                if remembers {
                    let memory = &forms.observations[0];
                    assert_eq!((memory.person, memory.speaker), (2, 1));
                    assert_eq!(memory.heard.is_some(), hears);
                    assert_eq!(memory.marks, forms.explanations[0].marks);
                }
                let mut resumed = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    resumed.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), resumed.snapshot());
                let state = host.snapshot();
                let forms = state
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .writing
                    .as_ref()
                    .unwrap();
                assert!(forms.explanations.is_empty());
                assert_eq!(forms.observations.len(), usize::from(remembers));
                serde_json::to_value(state).unwrap()
            })
    }
    for hears in [false, true] {
        for remembers in [false, true] {
            assert_eq!(run(1, hears, remembers), run(4, hears, remembers));
        }
    }
}

#[test]
fn people_can_reconsider_remembered_written_explanations() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    fn run(workers: usize, willing: bool, hears: bool, lie: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut state = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core-written-invention.toml"), &root.join("content")
            ).unwrap().snapshot();
            let people = std::sync::Arc::make_mut(state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
            people[1].idle = if willing { 0 } else { 100 };
            people[1].preferences.push(game_personal_choice::Preference { domain: 19, enabled: true, bias: 30, weight: 1000 });
            let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
            language.minds[1].hear = hears;
            let forms = std::sync::Arc::make_mut(language.writing.as_mut().unwrap());
            forms.sharing[1].adopt = false;
            if lie { forms.sharing[0].claimed_sounds = Some(vec![0]); }
            let mut host = CoreHost::resume(state).unwrap();
            let result = host.advance_continuous(6_300_001, &[]).unwrap();
            assert_eq!(result.failure, None);
            let state = host.snapshot();
            let forms = state.social.as_ref().unwrap().language.as_ref().unwrap().writing.as_ref().unwrap();
            assert_eq!(forms.observations.len(), 1);
            let memory = &forms.observations[0];
            let adopted = willing && hears;
            assert_eq!(forms.minds.iter().any(|mind| mind.person == 2), adopted);
            assert_eq!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
                if rows.iter().any(|row| row.actor == 2 && row.key.is_some_and(|key| key.domain == 19) && row.outcome == CoreChoiceOutcome::Accepted))), adopted);
            if adopted {
                let mapping = &forms.minds.iter().find(|mind| mind.person == 2).unwrap().associations[0];
                assert_eq!(Some(&mapping.sounds), memory.heard.as_ref());
                assert_eq!(mapping.marks, memory.marks);
                if lie { assert_eq!(mapping.sounds, vec![0]); }
            }
            let restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(state, restored.snapshot());
            serde_json::to_value(state).unwrap()
        })
    }
    for (willing, hears, lie) in [
        (true, true, false),
        (false, true, false),
        (true, false, false),
        (true, true, true),
    ] {
        assert_eq!(run(1, willing, hears, lie), run(4, willing, hears, lie));
    }
}

#[test]
fn a_forgotten_written_observation_does_not_turn_into_another_choice() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-written-invention.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
    std::sync::Arc::make_mut(language.writing.as_mut().unwrap()).sharing[1].adopt = false;
    let mut host = CoreHost::resume(state).unwrap();
    assert_eq!(
        host.advance_continuous(5_400_001, &[]).unwrap().failure,
        None
    );
    let mut profiles = host
        .snapshot()
        .schedule
        .unwrap()
        .personal_choices
        .unwrap()
        .as_ref()
        .clone();
    profiles[1].idle = 0;
    profiles[1]
        .preferences
        .push(game_personal_choice::Preference {
            domain: 19,
            enabled: true,
            bias: 30,
            weight: 1000,
        });
    host.enable_personal_choices(profiles).unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    let intent = intents
        .iter()
        .find(|intent| intent.actor == 2 && intent.key.domain == 19)
        .unwrap()
        .clone();
    let mut state = host.snapshot();
    let schedule = state.schedule.as_mut().unwrap();
    schedule.next_decision_millis = Some(1);
    schedule.phase = DecisionPhase::ChosenRememberedForm {
        meal_people: vec![],
        intents: std::sync::Arc::new(vec![intent]),
        remaining: 0,
    };
    let forms = std::sync::Arc::make_mut(
        state
            .social
            .as_mut()
            .unwrap()
            .language
            .as_mut()
            .unwrap()
            .writing
            .as_mut()
            .unwrap(),
    );
    forms.observations.clear();
    let mut host =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
            .unwrap();
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(
        result
            .events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
        if rows.iter().any(|row| row.actor == 2 && row.outcome == CoreChoiceOutcome::Stale)))
    );
    assert!(
        host.snapshot()
            .social
            .unwrap()
            .language
            .unwrap()
            .writing
            .unwrap()
            .minds
            .iter()
            .all(|mind| mind.person != 2)
    );
}

#[test]
fn saved_inscription_does_not_substitute_changed_marks() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-written-invention.toml"),
        &root.join("content"),
    )
    .unwrap();
    assert_eq!(
        host.advance_continuous(2_700_001, &[]).unwrap().failure,
        None
    );
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    let intent = intents
        .iter()
        .find(|row| row.actor == 1 && row.key.domain == 18)
        .unwrap()
        .clone();
    let old_marks = intent.written_form.as_ref().unwrap().marks.clone();
    let mut state = host.snapshot();
    let schedule = state.schedule.as_mut().unwrap();
    schedule.next_decision_millis = Some(1);
    schedule.phase = DecisionPhase::ChosenMarkInscription {
        meal_people: vec![],
        intents: std::sync::Arc::new(vec![intent]),
        remaining: 0,
    };
    let language = state.social.as_mut().unwrap().language.as_mut().unwrap();
    let forms = std::sync::Arc::make_mut(language.writing.as_mut().unwrap());
    forms.minds[0].associations[0].marks = vec![if old_marks == [1] { 2 } else { 1 }];
    let saved = serde_json::to_string(&state).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    let before = host.snapshot().core.physical.custody;
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(
        result
            .events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
        if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale)))
    );
    let state = host.snapshot();
    assert!(state.writing.unwrap().pages.is_empty());
    assert_eq!(state.core.physical.custody, before);
}

#[test]
fn saved_written_invention_does_not_replace_a_stale_intention() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase};
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-language-topics.toml"),
        &root.join("content"),
    )
    .unwrap();
    assert_eq!(host.advance_continuous(900_001, &[]).unwrap().failure, None);
    let profile: game_personal_choice::Person = serde_json::from_value(serde_json::json!({
        "id": 1, "idle": 0, "preferences": [{"domain":17,"enabled":true,"bias":10}]
    }))
    .unwrap();
    host.enable_personal_choices(vec![profile]).unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    assert_eq!(intents.len(), 1);
    let selected = intents[0].written_form.clone().unwrap();
    let mut state = host.snapshot();
    let schedule = state.schedule.as_mut().unwrap();
    schedule.next_decision_millis = Some(1);
    schedule.phase = DecisionPhase::ChosenWrittenForm {
        meal_people: vec![],
        intents: std::sync::Arc::new(intents),
        remaining: 0,
    };
    let saved = serde_json::to_string(&state).unwrap();
    let restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    if let DecisionPhase::ChosenWrittenForm { intents, .. } =
        &restored.snapshot().schedule.unwrap().phase
    {
        assert_eq!(intents[0].written_form.as_ref(), Some(&selected));
    } else {
        panic!("expected saved written-form choice");
    }
    state
        .social
        .as_mut()
        .unwrap()
        .language
        .as_mut()
        .unwrap()
        .minds[0]
        .words
        .clear();
    let mut host = CoreHost::resume(state).unwrap();
    let result = host.advance_continuous(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(
        result
            .events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows)
        if rows.iter().any(|row| row.actor == 1 && row.outcome == CoreChoiceOutcome::Stale)))
    );
    assert!(
        host.snapshot()
            .social
            .unwrap()
            .language
            .unwrap()
            .writing
            .unwrap()
            .minds
            .is_empty()
    );
}

#[test]
fn inventing_marks_competes_with_another_personal_opportunity() {
    use game_economy::core_interval::CoreHost;
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-written-invention.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    std::sync::Arc::make_mut(
        state
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    )[0]
    .idle = 100;
    let mut host = CoreHost::resume(state).unwrap();
    assert_eq!(
        host.advance_continuous(2_700_001, &[]).unwrap().failure,
        None
    );
    let mut state = host.snapshot();
    let other = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let timber = state
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "timber")
        .unwrap()
        .id;
    let mut construction = other.construction.unwrap();
    construction.policies.retain(|policy| policy.person == 1);
    construction.blueprints[0].kit = timber;
    state.construction = Some(construction);
    state.sites = other.sites;
    let profiles = std::sync::Arc::make_mut(
        state
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    profiles[0].idle = 0;
    profiles[0].preferences[0].bias = 0;
    profiles[0].preferences.insert(
        0,
        game_personal_choice::Preference {
            domain: 1,
            enabled: true,
            bias: 20,
            weight: 1000,
        },
    );
    let host = CoreHost::resume(state.clone()).unwrap();
    assert_eq!(
        host.preview_personal_choices(&[])
            .unwrap()
            .0
            .iter()
            .find(|row| row.actor == 1)
            .unwrap()
            .key
            .domain,
        1
    );
    let profiles = std::sync::Arc::make_mut(
        state
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    profiles[0].preferences[0].bias = -20;
    profiles[0].preferences[1].bias = 20;
    let host = CoreHost::resume(state).unwrap();
    assert_eq!(
        host.preview_personal_choices(&[])
            .unwrap()
            .0
            .iter()
            .find(|row| row.actor == 1)
            .unwrap()
            .key
            .domain,
        17
    );
}

#[test]
fn interval_player_can_choose_spoken_forms_for_visible_referents() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    use game_language::Meaning;
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-player-language.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let before_other = host
                    .snapshot()
                    .social
                    .as_ref()
                    .unwrap()
                    .language
                    .as_ref()
                    .unwrap()
                    .minds[1]
                    .clone();
                let grain = host
                    .snapshot()
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "grain")
                    .unwrap()
                    .id;
                {
                    let mut player = Player::new(&mut host, 1).unwrap();
                    player.choose_word(Meaning::Place(1), vec![2, 0]).unwrap();
                    player.choose_word(Meaning::Person(2), vec![1, 2]).unwrap();
                    player
                        .choose_word(Meaning::Object(grain), vec![0, 2])
                        .unwrap();
                    let before = player.view().unwrap();
                    assert!(player.choose_word(Meaning::Place(999), vec![0]).is_err());
                    assert!(player.choose_word(Meaning::Person(999), vec![0]).is_err());
                    assert!(player.choose_word(Meaning::Object(grain), vec![9]).is_err());
                    assert_eq!(player.view().unwrap(), before);
                    assert!(
                        before
                            .language
                            .unwrap()
                            .words
                            .iter()
                            .any(|word| word.meaning == Meaning::Person(2)
                                && word.sounds == vec![1, 2])
                    );
                }
                let state = host.snapshot();
                assert_eq!(
                    state
                        .social
                        .as_ref()
                        .unwrap()
                        .language
                        .as_ref()
                        .unwrap()
                        .minds[1],
                    before_other
                );
                assert_eq!(
                    CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                    )
                    .unwrap()
                    .snapshot(),
                    state
                );
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn interval_player_sees_only_their_own_written_knowledge() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    let root = root();
    let mut state = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-written-invention.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let forms = std::sync::Arc::make_mut(
        state
            .social
            .as_mut()
            .unwrap()
            .language
            .as_mut()
            .unwrap()
            .writing
            .as_mut()
            .unwrap(),
    );
    forms.sharing[1].adopt = false;
    let mut host = CoreHost::resume(state).unwrap();
    assert_eq!(
        host.advance_continuous(5_400_001, &[]).unwrap().failure,
        None
    );
    let mut state = host.snapshot();
    state.core.people[0].controlled = true;
    state.core.people[1].controlled = true;
    host = CoreHost::resume(state).unwrap();
    let first = Player::new(&mut host, 1).unwrap().view().unwrap();
    assert_eq!(first.marked_pages.len(), 1);
    assert_eq!(first.language.as_ref().unwrap().associations.len(), 1);
    assert!(first.language.as_ref().unwrap().observations.is_empty());
    let page = first.marked_pages[0].item;
    {
        let mut second = Player::new(&mut host, 2).unwrap();
        let view = second.view().unwrap();
        assert!(view.marked_pages.is_empty());
        assert!(view.language.as_ref().unwrap().associations.is_empty());
        assert_eq!(view.language.as_ref().unwrap().observations.len(), 1);
        assert!(second.observe_marked_page(page).is_err());
        second.adopt_remembered_form(page).unwrap();
        assert_eq!(
            second.view().unwrap().language.unwrap().associations.len(),
            1
        );
    }
    assert_eq!(Player::new(&mut host, 1).unwrap().view().unwrap(), first);
    let saved = host.snapshot();
    assert_eq!(
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap())
            .unwrap()
            .snapshot(),
        saved
    );
}

#[test]
fn wounds_can_physically_pause_work_until_personal_treatment() {
    use game_economy::core_interval::{CoreHost, PersonalStrike};
    use game_economy_player::interval::Player;
    fn run(workers: usize, configured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut state = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-injured-work.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                state.social = None;
                let herb = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "healing-herbs")
                    .unwrap()
                    .id;
                let recipe = state
                    .core
                    .physical
                    .recipes
                    .iter()
                    .find(|recipe| recipe.name == "fixture-tool")
                    .unwrap()
                    .id;
                let wounds = state
                    .personal_conflict
                    .as_mut()
                    .unwrap()
                    .wounds
                    .as_mut()
                    .unwrap();
                wounds.remedies = serde_json::from_value(
                    serde_json::json!([{"good":herb,"quantity":1,"severity_relief":6}]),
                )
                .unwrap();
                if !configured {
                    wounds.rules.work_strength_loss_per_severity = 0;
                }
                let mut admission_state = state.clone();
                admission_state
                    .core
                    .people
                    .iter_mut()
                    .find(|person| person.id == 1)
                    .unwrap()
                    .hunger = 30;
                let mut admission = CoreHost::resume(admission_state).unwrap();
                admission
                    .strike_people(
                        &[PersonalStrike {
                            actor: 2,
                            target: 1,
                            force: 6,
                        }],
                        &[],
                        &[],
                    )
                    .unwrap();
                let starts = [
                    (
                        game_production::Start {
                            id: 10,
                            worker: 1,
                            region: 1,
                            recipe,
                            units: 1,
                        },
                        1,
                    ),
                    (
                        game_production::Start {
                            id: 11,
                            worker: 2,
                            region: 1,
                            recipe,
                            units: 1,
                        },
                        1,
                    ),
                ];
                assert_eq!(
                    admission.start_chosen_work(&starts).unwrap(),
                    vec![(10, !configured), (11, true)]
                );
                assert_eq!(
                    admission.snapshot().core.physical.work.len(),
                    if configured { 1 } else { 2 }
                );
                let mut host = CoreHost::resume(state).unwrap();
                assert_eq!(
                    Player::new(&mut host, 1)
                        .unwrap()
                        .start_work(recipe, 1)
                        .unwrap(),
                    Some(1)
                );
                let harm = host
                    .strike_people(
                        &[PersonalStrike {
                            actor: 2,
                            target: 1,
                            force: 6,
                        }],
                        &[],
                        &[],
                    )
                    .unwrap();
                assert_eq!((harm[0].before, harm[0].after), (100, 94));
                assert_eq!(
                    Player::new(&mut host, 1)
                        .unwrap()
                        .advance(100)
                        .unwrap()
                        .failure,
                    None
                );
                let state = host.snapshot();
                assert_eq!(
                    state.core.physical.work[0].progress_remainder,
                    if configured { 0 } else { 100 }
                );
                if configured {
                    assert_eq!(state.paused_work_rates, vec![(1, 1)]);
                    for willing in [false, true] {
                        let mut autonomous = state.clone();
                        autonomous.core.people.iter_mut().find(|person| person.id == 1).unwrap().controlled = false;
                        autonomous.personal_conflict.as_mut().unwrap().wound_care = serde_json::from_value(serde_json::json!([{ "person": 1, "good": herb, "willing": willing }])).unwrap();
                        let schedule = autonomous.schedule.as_mut().unwrap();
                        schedule.personal_choices = Some(std::sync::Arc::new(vec![serde_json::from_value(serde_json::json!({"id": 1, "idle": 0, "preferences": [{"domain": 16, "enabled": true, "bias": 10}]})).unwrap()]));
                        schedule.next_decision_millis = Some(100);
                        schedule.phase = game_economy::core_interval::DecisionPhase::Meals;
                        let mut autonomous = CoreHost::resume(autonomous).unwrap();
                        let (choices, _) = autonomous.preview_personal_choices(&[]).unwrap();
                        assert_eq!(choices.iter().any(|choice| choice.actor == 1 && choice.key.domain == 16), willing);
                        assert_eq!(autonomous.advance_continuous(100, &[]).unwrap().failure, None);
                        let after = autonomous.snapshot();
                        assert_eq!(after.personal_conflict.unwrap().wounds.unwrap().cases.is_empty(), willing);
                        assert_eq!(after.core.physical.work[0].progress_remainder, if willing { 100 } else { 0 });
                    }
                    let mut decline = CoreHost::resume(state.clone()).unwrap();
                    assert_eq!(
                        Player::new(&mut decline, 1)
                            .unwrap()
                            .advance(100)
                            .unwrap()
                            .failure,
                        None
                    );
                    assert_eq!(
                        decline.snapshot().core.physical.work[0].progress_remainder,
                        0
                    );
                    assert_eq!(
                        Player::new(&mut decline, 1)
                            .unwrap()
                            .advance(9_000_000)
                            .unwrap()
                            .failure,
                        None
                    );
                    let healed = decline.snapshot();
                    assert!(
                        healed
                            .personal_conflict
                            .as_ref()
                            .unwrap()
                            .wounds
                            .as_ref()
                            .unwrap()
                            .cases
                            .is_empty()
                    );
                    assert!(healed.core.physical.work[0].progress_remainder > 0);
                    let mut restored = CoreHost::resume(
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                    )
                    .unwrap();
                    assert!(
                        Player::new(&mut restored, 1)
                            .unwrap()
                            .treat_wound(herb)
                            .unwrap()
                    );
                    assert!(
                        restored
                            .snapshot()
                            .personal_conflict
                            .as_ref()
                            .unwrap()
                            .wounds
                            .as_ref()
                            .unwrap()
                            .cases
                            .is_empty()
                    );
                    assert_eq!(
                        Player::new(&mut restored, 1)
                            .unwrap()
                            .advance(100)
                            .unwrap()
                            .failure,
                        None
                    );
                    assert_eq!(
                        restored.snapshot().core.physical.work[0].progress_remainder,
                        100
                    );
                    host = restored;
                }
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    for configured in [false, true] {
        assert_eq!(run(1, configured), run(4, configured));
    }
}

#[test]
fn people_choose_between_competing_physical_actions_or_idleness() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreRunEvent};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let path = root.join("content/scenarios/economy-core-personal-choices.toml");
                let mut host =
                    game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
                let (selected, _) = host.preview_personal_choices(&[]).unwrap();
                let carrying = selected.iter().find(|intent| intent.actor == 2).unwrap().movement.unwrap();
                let result = host.advance_continuous(900_000, &[]).unwrap();
                assert_eq!(result.failure, None);
                assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::LocalCarries(rows) if rows.iter().any(|row| row.tick == 0 && row.person == 2 && row.from == carrying.from && Some(row.to) == carrying.to && row.good == carrying.good && row.quantity == carrying.quantity && row.moved))));
                assert!(!result.events.iter().any(|event| matches!(event, CoreRunEvent::Construction { events: rows, .. } if rows.iter().any(|row| row.tick == 0 && row.person == 3))));
                let choices: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert!(choices.iter().any(|event| event.actor == 1
                    && event.key.is_some_and(|key| key.domain == 1)
                    && event.outcome == CoreChoiceOutcome::Accepted));
                assert!(choices.iter().any(|event| event.actor == 2
                    && event.key.is_some_and(|key| key.domain == 2)
                    && event.outcome == CoreChoiceOutcome::Accepted));
                assert!(choices.iter().any(|event| event.actor == 3
                    && event.key.is_none()
                    && event.outcome == CoreChoiceOutcome::NoLocalAction));
                let snapshot = host.snapshot();
                assert_eq!(snapshot.sites.as_ref().unwrap().facilities.sites.len(), 1);
                assert!(
                    snapshot
                        .schedule
                        .as_ref()
                        .unwrap()
                        .personal_choices
                        .is_some()
                );
                let mut resumed = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(900_000, &[]).unwrap().failure, None);
                assert_eq!(
                    resumed.advance_continuous(900_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(host.snapshot(), resumed.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn idle_people_compare_rest_with_other_personal_opportunities() {
    fn run(rest_bias: i64, workers: usize) -> u32 {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut snapshot = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personal-choices.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                snapshot.fatigue = Some(
                    serde_json::from_value(serde_json::json!({
                        "fatigue": {
                            "rules": {"capacity": 10, "work_gain": 1, "idle_recovery": 0,
                                "rest_recovery": 1, "rest_at": 2, "resume_at": 0,
                                "exhaustion_at": 10, "exhaustion_damage": 0},
                            "people": [{"id": 1, "fatigue": 5, "resting": false}]
                        },
                        "remainders": []
                    }))
                    .unwrap(),
                );
                let profiles = std::sync::Arc::make_mut(
                    snapshot
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                profiles[0]
                    .preferences
                    .push(game_personal_choice::Preference {
                        domain: 21,
                        enabled: true,
                        bias: rest_bias,
                        weight: 1000,
                    });
                let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
                let selected = host.preview_personal_choices(&[]).unwrap().0;
                let domain = selected
                    .iter()
                    .find(|intent| intent.actor == 1)
                    .unwrap()
                    .key
                    .domain;
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                let state = host.snapshot();
                let resting = state
                    .fatigue
                    .unwrap()
                    .fatigue
                    .people
                    .iter()
                    .any(|person| person.id == 1 && person.resting);
                assert_eq!(resting, domain == 21);
                domain
            })
    }
    assert_eq!(run(-100, 1), 1);
    assert_eq!(run(100, 1), 21);
    assert_eq!(run(100, 4), 21);
}

#[test]
fn hungry_people_can_choose_construction_or_carrying_or_decline_both() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut snapshot = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personal-choices.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                for person in &mut snapshot.core.people {
                    person.hunger = 25;
                }
                let mut legacy = snapshot.clone();
                std::sync::Arc::make_mut(
                    legacy
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                )
                .retain(|person| person.id != 1);
                let mut legacy = CoreHost::resume(legacy).unwrap();
                let legacy_result = legacy.advance_continuous(1, &[]).unwrap();
                assert_eq!(legacy_result.failure, None);
                assert!(!legacy_result.events.iter().any(|event| match event {
                    CoreRunEvent::Construction { events: rows, .. } => rows.iter().any(|row| row.person == 1),
                    CoreRunEvent::LocalCarries(rows) => rows.iter().any(|row| row.person == 1),
                    _ => false,
                }));
                let mut host = CoreHost::resume(snapshot.clone()).unwrap();
                let mut resumed = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                assert_eq!(resumed.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(host.snapshot(), resumed.snapshot());
                let choices: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert!(choices.iter().any(|event| event.actor == 1
                    && event.key.is_some_and(|key| key.domain == 1)
                    && event.outcome == CoreChoiceOutcome::Accepted));
                assert!(choices.iter().any(|event| event.actor == 2
                    && event.key.is_some_and(|key| key.domain == 2)
                    && event.outcome == CoreChoiceOutcome::Accepted));
                assert!(choices.iter().any(|event| event.actor == 3
                    && event.key.is_none()
                    && event.outcome == CoreChoiceOutcome::NoLocalAction));
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn stale_saved_carrying_intention_is_reported_without_substituting_an_action() {
    use game_economy::core_interval::{
        CoreChoiceIntent, CoreChoiceOutcome, CoreRunEvent, DecisionPhase,
    };
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut snapshot = host.snapshot();
    let grain = snapshot
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "grain")
        .unwrap()
        .id;
    snapshot.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenCarrying {
        construction_after: false,
        maintenance_after: false,
        work_after: false,
        remaining: None,
        meal_people: vec![],
        intents: std::sync::Arc::new(vec![CoreChoiceIntent {
            food_trip: None,
            local_trip: None,
            fatigue_value: None,
            strike: None,
            barrier: None,
            written_form: None,
            watch: None,
            assembly: None,
            disassembly: None,
            mechanical_load: None,
            cultivation: None,
            actor: 2,
            key: game_personal_choice::Key {
                domain: 2,
                action: u64::from(grain),
            },
            movement: Some(game_lots::Movement {
                batch: None,
                id: 0,
                from: game_lots::Place::Stock {
                    region: 1,
                    good: grain,
                },
                to: Some(game_lots::Place::Person(2)),
                good: grain,
                quantity: 3,
                item: None,
            }),
            second_movement: None,
            work: None,
            experiment: None,
            experiment_value: None,
            meal_value: None,
            tool_damage: None,
            health_value: None,
        }]),
    };
    let mut forbidden = snapshot.clone();
    if let DecisionPhase::ChosenCarrying { intents, .. } =
        &mut forbidden.schedule.as_mut().unwrap().phase
    {
        let intents = std::sync::Arc::make_mut(intents);
        intents[0].actor = 3;
        intents[0].movement.as_mut().unwrap().to = Some(game_lots::Place::Person(3));
    }
    assert!(game_economy::core_interval::CoreHost::resume(forbidden).is_err());
    let mut host = game_economy::core_interval::CoreHost::resume(
        serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
    )
    .unwrap();
    let result = host.advance_scheduled(1, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(event, CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row| row.actor == 2 && row.outcome == CoreChoiceOutcome::Stale))));
    assert!(!result.events.iter().any(|event| matches!(event, CoreRunEvent::LocalCarries(rows) if rows.iter().any(|row| row.person == 2))));
}

#[test]
fn saved_choice_round_keeps_exact_intentions_across_workers() {
    use game_economy::core_interval::DecisionPhase;
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-personal-choices.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut profiles = host
        .snapshot()
        .schedule
        .unwrap()
        .personal_choices
        .unwrap()
        .as_ref()
        .clone();
    profiles[2].idle = 2;
    profiles[2].act_on_tie = true;
    host.enable_personal_choices(profiles).unwrap();
    let (intents, _) = host.preview_personal_choices(&[]).unwrap();
    assert_eq!(intents.len(), 3);
    let mut snapshot = host.snapshot();
    snapshot.schedule.as_mut().unwrap().phase = DecisionPhase::ChosenConstruction {
        meal_people: vec![],
        intents: std::sync::Arc::new(intents),
        carrying_after: true,
        maintenance_after: false,
        work_after: false,
        remaining: None,
    };
    let saved = serde_json::to_string(&snapshot).unwrap();
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&saved).unwrap(),
                )
                .unwrap();
                let result = host.advance_continuous(900_000, &[]).unwrap();
                assert_eq!(result.failure, None);
                serde_json::to_value(host.snapshot()).unwrap()
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn contested_resources_make_later_intentions_stale_without_substitution() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreRunEvent};
    rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| {
            let root = root();
            let source = std::fs::read_to_string(
                root.join("content/scenarios/economy-core-personal-choices.toml"),
            )
            .unwrap();
            let token = format!(
                "legacy-choice-contest-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let path = std::env::temp_dir().join(format!("{token}.toml"));
            let mut winners = std::collections::BTreeSet::new();
            for seed in 1..=20 {
                std::fs::write(
                    &path,
                    source
                        .replace("seed = 7", &format!("seed = {seed}"))
                        .replace("stock = { grain = 20 }", "stock = { grain = 3 }"),
                )
                .unwrap();
                let mut host =
                    game_economy_cli::core_scenario(&path, &root.join("content")).unwrap();
                let result = host.advance_continuous(900_000, &[]).unwrap();
                assert_eq!(result.failure, None);
                let choices: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.as_slice()),
                        _ => None,
                    })
                    .flatten()
                    .filter(|event| event.tick == 0 && (event.actor == 1 || event.actor == 2))
                    .collect();
                assert_eq!(
                    choices
                        .iter()
                        .filter(|event| event.outcome == CoreChoiceOutcome::Accepted)
                        .count(),
                    1,
                    "seed {seed}: {choices:?}"
                );
                assert_eq!(
                    choices
                        .iter()
                        .filter(|event| event.outcome == CoreChoiceOutcome::Stale)
                        .count(),
                    1,
                    "seed {seed}: {choices:?}"
                );
                winners.insert(
                    choices
                        .iter()
                        .find(|event| event.outcome == CoreChoiceOutcome::Accepted)
                        .unwrap()
                        .key
                        .unwrap()
                        .domain,
                );
                if winners.len() == 2 {
                    break;
                }
            }
            std::fs::remove_file(path).unwrap();
            assert_eq!(winners.len(), 2);
        });
}

#[test]
fn importing_the_authored_campaign_keeps_control_guardians_and_invocation() {
    let root = root();
    let snapshot = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-campaign.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    let campaign = snapshot.campaign.as_ref().unwrap();
    assert_eq!(campaign.controlled(), Some(1));
    assert_eq!(
        campaign
            .guardians
            .iter()
            .map(|row| row.person)
            .collect::<Vec<_>>(),
        [99, 100]
    );
    assert!(campaign.costs.is_some());
    assert!(snapshot.personal_conflict.unwrap().tactical.is_some());
}

#[test]
fn renewable_animal_products_follow_the_animals_choice_and_physical_capacity() {
    fn run(workers: usize, willing: bool, capacity: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let initial = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut snapshot = initial.snapshot();
                snapshot.dependent_care = None;
                snapshot.fauna.as_mut().unwrap().animals[0]
                    .handling_response
                    .as_mut()
                    .unwrap()
                    .willing = willing;
                snapshot.animal_products.as_mut().unwrap().progress =
                    vec![game_economy::AnimalProductProgress {
                        animal: 1,
                        growth: 1,
                    }];
                if !capacity {
                    let good = snapshot
                        .core
                        .physical
                        .goods
                        .iter()
                        .find(|good| good.name == "grain")
                        .unwrap()
                        .id;
                    let container = snapshot
                        .core
                        .physical
                        .custody
                        .containers
                        .iter_mut()
                        .find(|container| container.place == game_lots::Place::Person(2))
                        .unwrap();
                    *container = game_lots::Container::new(
                        game_lots::Place::Person(2),
                        1,
                        vec![game_lots::Lot {
                            batch: None,
                            item: None,
                            good,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap();
                }
                let encoded = serde_json::to_string(&snapshot).unwrap();
                let mut host = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&encoded).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                let products = result.animal_products.as_ref().unwrap();
                assert_eq!(products.events.len(), 1);
                let expected = if !willing {
                    game_economy::AnimalProductOutcome::Refused
                } else if !capacity {
                    game_economy::AnimalProductOutcome::NoCapacity
                } else {
                    game_economy::AnimalProductOutcome::Collected
                };
                assert_eq!(products.events[0].outcome, expected);
                assert_eq!(
                    products.progress[0].growth,
                    if willing && capacity { 0 } else { 1 }
                );
                let encoded = serde_json::to_string(&result).unwrap();
                assert!(
                    game_economy::core_interval::CoreHost::resume(
                        serde_json::from_str(&encoded).unwrap()
                    )
                    .is_ok()
                );
                serde_json::to_value(result).unwrap()
            })
    }
    for (willing, capacity) in [(true, true), (false, true), (true, false)] {
        assert_eq!(run(1, willing, capacity), run(6, willing, capacity));
    }
}

#[test]
fn handling_reserves_animal_and_actor_before_product_collection() {
    let root = root();
    let initial = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core.toml"),
        &root.join("content"),
    )
    .unwrap();
    let mut snapshot = initial.snapshot();
    snapshot.dependent_care = None;
    snapshot.animal_products.as_mut().unwrap().progress =
        vec![game_economy::AnimalProductProgress {
            animal: 1,
            growth: 1,
        }];
    snapshot.animal_handling = Some(game_economy::AnimalHandling {
        elapsed_actions: false,
        inherit_births: false,
        policies: vec![game_economy::AnimalHandlingPolicy {
            person: 2,
            animal: Some(1),
            willing: true,
            affinity_at_least: None,
            affinity_at_most: None,
            pressured_by: None,
            pressure_threshold: None,
        }],
        events: vec![],
    });
    let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
    assert_eq!(
        host.advance_continuous(3_600_000, &[]).unwrap().failure,
        None
    );
    let result = host.snapshot();
    assert_eq!(result.animal_handling.unwrap().events.len(), 1);
    let products = result.animal_products.unwrap();
    assert!(products.events.is_empty());
    assert_eq!(products.progress[0].growth, 1);
}

#[test]
fn forced_animal_collection_requires_a_real_hold_and_preserves_subjective_reactions() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let initial = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut snapshot = initial.snapshot();
                snapshot.dependent_care = None;
                let animal = &mut snapshot.fauna.as_mut().unwrap().animals[0];
                animal.handling_response.as_mut().unwrap().willing = false;
                animal.social_response = Some(game_fauna::SocialResponse {
                    feed_affinity: 0,
                    minimum: -10,
                    maximum: 10,
                    capacity: 2,
                });
                animal.restraint_response = Some(game_economy::AnimalRestraintResponse {
                    yield_willingly: false,
                    yield_affinity_at_least: None,
                    yield_affinity_at_most: None,
                    resistance: 3,
                    escape_willing: false,
                    escape_effort: 0,
                    on_yielded: 0,
                    on_forced: -3,
                    on_resisted: 2,
                    on_released: 0,
                    on_release_blocked: 0,
                });
                let product = snapshot.animal_products.as_mut().unwrap();
                product.progress = vec![game_economy::AnimalProductProgress {
                    animal: 1,
                    growth: 1,
                }];
                product.policies[0].force_if_held = true;
                snapshot.animal_restraints = Some(game_economy::AnimalRestraints {
                    policies: vec![game_economy::AnimalCapturePolicy {
                        person: 2,
                        animal: Some(1),
                        willing: true,
                        affinity_at_least: None,
                        affinity_at_most: None,
                        effort: 4,
                        pressured_by: None,
                        pressure_threshold: None,
                    }]
                    .into(),
                    ..Default::default()
                });
                let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let captured = host.snapshot();
                assert_eq!(captured.animal_restraints.as_ref().unwrap().holds.len(), 1);
                assert_eq!(
                    captured.animal_restraints.as_ref().unwrap().events[0].kind,
                    game_economy::AnimalRestraintEventKind::Forced
                );
                assert_eq!(
                    captured.fauna.as_ref().unwrap().animals[0].opinions[0].affinity,
                    -3
                );
                assert!(captured.animal_products.as_ref().unwrap().events.is_empty());
                let saved = serde_json::to_string(&captured).unwrap();
                let mut resumed = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&saved).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(
                    resumed.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                assert_eq!(result, resumed.snapshot());
                let event = &result.animal_products.as_ref().unwrap().events[0];
                assert_eq!(event.outcome, game_economy::AnimalProductOutcome::Collected);
                assert!(event.forced);
                let mut escape = result.clone();
                let response = escape.fauna.as_mut().unwrap().animals[0]
                    .restraint_response
                    .as_mut()
                    .unwrap();
                response.escape_willing = true;
                response.escape_effort = 100;
                let mut escaping = game_economy::core_interval::CoreHost::resume(escape).unwrap();
                assert_eq!(
                    escaping.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let escaped = escaping.snapshot();
                let restraint = escaped.animal_restraints.unwrap();
                assert!(restraint.holds.is_empty());
                assert!(
                    restraint
                        .events
                        .iter()
                        .any(|event| event.kind == game_economy::AnimalRestraintEventKind::Escaped)
                );
                serde_json::to_value(result).unwrap()
            })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn medical_help_consumes_real_medicine_and_can_transmit_infection() {
    fn run(workers: usize, willing: bool, expires_at_boundary: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let initial = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut snapshot = initial.snapshot();
                snapshot.dependent_care = None;
                let medicine = snapshot
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|good| good.name == "grain")
                    .unwrap()
                    .id;
                let container = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|container| container.place == game_lots::Place::Person(2))
                    .unwrap();
                *container = game_lots::Container::new(
                    game_lots::Place::Person(2),
                    100,
                    vec![game_lots::Lot { batch: None,
                        item: None,
                        good: medicine,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: expires_at_boundary.then_some(1),
                    }],
                )
                .unwrap();
                snapshot.health = Some(game_economy::core_interval::CoreHealth {
                    owner: game_disease::Disease {
                        time_unit_millis: None,
                        strains: vec![game_disease::Strain {
                            id: 1,
                            name: "illness".into(),
                            incubation: 0,
                            infectious_ticks: 5,
                            immunity_ticks: 0,
                            damage_per_tick: 0,
                            transmission_per_million: 1_000_000,
                            combat_transmission_per_million: 0,
                            birth_transmission_per_million: 0,
                        }],
                        treatments: vec![game_disease::Treatment {
                            strain: 1,
                            medicine,
                        }],
                        cases: vec![game_disease::Case {
                            person: 1,
                            strain: 1,
                            infected_at: 0,
                            infected_at_millis: None,
                            source: None,
                        }],
                        events: vec![],
                    },
                    treatment: vec![],
                    last_tick: None,
                });
                snapshot.opinions = Some(serde_json::from_value(serde_json::json!({
                    "rules": {"minimum": -10, "maximum": 10, "initial": 0, "fulfilled_gain": 1, "default_loss": 1,
                        "gratitude_gain": 5, "affinity": {"limit": 10}},
                    "sensitivities": [{"person": 1, "gratitude_gain": 0, "affinity_help": -2}],
                    "records": []
                })).unwrap());
                snapshot.medical = Some(game_economy::Medical {
                    policies: vec![game_economy::MedicalPolicy {
                        person: 2,
                        patient: 1,
                        medicine,
                        quantity: 1,
                        willing,
                        patient_health_at_most: None,
                        pressured_by: None,
                        pressure_threshold: None,
                    }],
                    acquaintances: vec![],
                });
                let saved = serde_json::to_string(&snapshot).unwrap();
                let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
                let mut resumed = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&saved).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(
                    resumed.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                assert_eq!(result, resumed.snapshot());
                assert!(game_economy::core_interval::CoreHost::resume(result.clone()).is_ok());
                let relationship = result.opinions.as_ref().unwrap().records.iter()
                    .find(|record| record.observer == 1 && record.target == 2);
                let treated = willing && !expires_at_boundary;
                if treated {
                    let relationship = relationship.unwrap();
                    assert_eq!(relationship.affinity, -2);
                    assert_eq!(relationship.obligation, 0);
                } else {
                    assert!(relationship.is_none());
                }
                let cases = &result.health.as_ref().unwrap().owner.cases;
                assert_eq!(cases.iter().any(|case| case.person == 1), !treated);
                assert_eq!(cases.iter().any(|case| case.person == 2), treated);
                assert!(!cases.iter().any(|case| case.person == 3));
                let container = result
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|container| container.place == game_lots::Place::Person(2))
                    .unwrap();
                assert_eq!(container.used, u64::from(!treated && !expires_at_boundary));
                serde_json::to_value(result).unwrap()
            })
    }
    for (willing, expires_at_boundary) in [(true, false), (false, false), (true, true)] {
        assert_eq!(
            run(1, willing, expires_at_boundary),
            run(6, willing, expires_at_boundary)
        );
    }
}

#[test]
fn personal_food_requests_and_pressured_giving_use_real_custody() {
    fn run(workers: usize, willing: bool, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let initial = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core.toml"), &root.join("content"),
            ).unwrap();
            let mut snapshot = initial.snapshot();
            snapshot.dependent_care = None;
            snapshot.medical = None;
            snapshot.core.people[0].hunger = 5;
            let bread = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let container = snapshot.core.physical.custody.containers.iter_mut()
                .find(|container| container.place == game_lots::Place::Person(2)).unwrap();
            *container = game_lots::Container::new(game_lots::Place::Person(2), 100,
                vec![game_lots::Lot { batch: None, item: None, good: bread, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let giving = snapshot.giving.as_mut().unwrap();
            let policy = &mut giving.policies_mut()[0];
            policy.willing = willing;
            if pressured { policy.pressured_by = Some(1); policy.pressure_threshold = Some(2); }
            snapshot.opinions = Some(serde_json::from_value(serde_json::json!({
                "rules": {"minimum": -10, "maximum": 10, "initial": 0, "fulfilled_gain": 1, "default_loss": 1,
                    "gratitude_gain": 5, "affinity": {"limit": 10}},
                "sensitivities": [{"person": 1, "gratitude_gain": 0, "affinity_help": -2}],
                "records": if pressured { vec![serde_json::json!({"observer":2,"target":1,"trust":0,"fear":3})] } else { vec![] }
            })).unwrap());
            snapshot.health.as_mut().unwrap().owner.cases = vec![game_disease::Case {
                person: 1, strain: 1, infected_at: 0, infected_at_millis: None, source: None,
            }];
            let saved = serde_json::to_string(&snapshot).unwrap();
            let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
            let mut resumed = game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert_eq!(resumed.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let result = host.snapshot();
            assert_eq!(result, resumed.snapshot());
            assert!(game_economy::core_interval::CoreHost::resume(result.clone()).is_ok());
            let shared = willing || pressured;
            let recipient = result.core.physical.custody.containers.iter()
                .find(|container| container.place == game_lots::Place::Person(1)).unwrap();
            assert_eq!(recipient.used, if shared { 2 } else { 0 });
            assert_eq!(result.giving.as_ref().unwrap().requests.is_empty(), shared);
            assert!(result.health.as_ref().unwrap().owner.cases.iter().any(|case| case.person == 2));
            let relation = result.opinions.as_ref().unwrap().records.iter()
                .find(|record| record.observer == 1 && record.target == 2);
            if shared { let relation = relation.unwrap(); assert_eq!((relation.affinity, relation.obligation), (-2, 0)); }
            else { assert!(relation.is_none()); }
            serde_json::to_value(result).unwrap()
        })
    }
    for (willing, pressured) in [(true, false), (false, false), (false, true)] {
        assert_eq!(run(1, willing, pressured), run(6, willing, pressured));
    }
}

#[test]
fn personal_practice_can_report_false_readiness_without_creating_goods() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let initial = game_economy_cli::core_scenario(
                &root.join("content/scenarios/economy-core.toml"), &root.join("content"),
            ).unwrap();
            let mut snapshot = initial.snapshot();
            snapshot.dependent_care = None;
            snapshot.medical = None;
            snapshot.core.people[0].hunger = 5;
            let bread = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let proposal = serde_json::json!({"author":1,"sequence":1,"recipient":2,"good":bread,
                "quantity":2,"reserve":1,"ask_hunger":5,"created":0,"expires":5});
            let practices = serde_json::from_value(serde_json::json!({"minds":[
                {"person":1,"invent":false,"approve":true,"willing":true,"ask_willing":true,
                 "shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                 "sequence":1,"authored":[proposal.clone()],"report_attitude":"trust"},
                {"person":2,"invent":false,"approve":true,"willing":true,"shortage_threshold":5,
                 "minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,"reporting":"lie",
                 "inbox":[{"proposal":proposal,"decision":"adopted","approved":true,"delivered":0}]}
            ]})).unwrap();
            snapshot.giving.as_mut().unwrap().practices = Some(practices);
            let saved = serde_json::to_string(&snapshot).unwrap();
            let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
            let mut resumed = game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert_eq!(resumed.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let result = host.snapshot();
            assert_eq!(result, resumed.snapshot());
            assert!(game_economy::core_interval::CoreHost::resume(result.clone()).is_ok());
            let practices = result.giving.as_ref().unwrap().practices.as_ref().unwrap();
            assert!(practices.minds[1].sent_reports[0].claimed_ready);
            assert!(practices.minds[0].reports[0].statement.claimed_ready);
            let inventory = result.core.physical.custody.containers.iter()
                .find(|container| container.place == game_lots::Place::Person(2)).unwrap();
            assert_eq!(inventory.used, 0);
            let recipient = result.core.physical.custody.containers.iter()
                .find(|container| container.place == game_lots::Place::Person(1)).unwrap();
            assert_eq!(recipient.used, 0);
            let mut moved = result.clone();
            moved.core.people[0].region = Some(2);
            moved.core.physical.region_ids = Some([1, 2].into());
            moved.core.physical.custody.containers.push(game_lots::Container::new(
                game_lots::Place::Stock { region: 2, good: bread }, 100, vec![],
            ).unwrap());
            moved.core.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let minds = &mut moved.giving.as_mut().unwrap().practices.as_mut().unwrap().minds;
            std::sync::Arc::make_mut(&mut minds[0].reports).clear();
            std::sync::Arc::make_mut(&mut minds[1].sent_reports).clear();
            moved.social = Some(game_economy::core_interval::CoreSocial {
                stock_questions: None,
                personal_inquiry: None,
                wellbeing: None,
                elapsed: None,
                language: None, signals: None,
                owner: game_social::Social {
                    inherit_births: false, rules: game_social::Rules { interval: 1, min_health: 1, max_hunger: 100,
                        familiarity_gain: 1, familiarity_max: 10, relationship_retention: None },
                    participants: vec![game_social::Participant { person: 1, willing: false }, game_social::Participant { person: 2, willing: false }], pressures: vec![], relationships: vec![],
                    events: vec![game_social::Encounter { tick: 1, region: 1, a: 1, b: 2,
                        pressured: None, also_pressured: None }], needs: None,
                }, last_tick: Some(1),
            });
            let mut moved = game_economy::core_interval::CoreHost::resume(moved).unwrap();
            assert_eq!(moved.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert!(moved.snapshot().giving.unwrap().practices.unwrap().minds[1].sent_reports[0].claimed_ready);
            serde_json::to_value(result).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_practice_can_lie_about_readiness() {
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-practices.toml"),
        &root.join("content"),
    )
    .unwrap();
    assert_eq!(
        host.advance_continuous(3_600_000, &[]).unwrap().failure,
        None
    );
    let state = host.snapshot();
    let practices = state.giving.unwrap().practices.unwrap();
    assert!(practices.minds[1].sent_reports[0].claimed_ready);
    assert!(practices.minds[0].reports[0].statement.claimed_ready);
}

#[test]
fn personal_taking_respects_resistance_and_subjective_reactions() {
    fn run(workers: usize, notices: bool, resist: bool, stocked: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let initial = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core.toml"), &root.join("content")).unwrap();
            let mut snapshot = initial.snapshot();
            snapshot.dependent_care = None;
            snapshot.family = None;
            let mut witness = snapshot.core.people[0].clone();
            witness.id = 3;
            snapshot.core.people.push(witness);
            snapshot.core.physical.custody.containers.push(game_lots::Container::new(game_lots::Place::Person(3), 100, vec![]).unwrap());
            snapshot.core.physical.custody.containers.sort_unstable_by_key(|container| container.place);
            snapshot.medical = None;
            snapshot.giving = None;
            snapshot.gathering = None;
            let bread = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let target = snapshot.core.physical.custody.containers.iter_mut().find(|container| container.place == game_lots::Place::Person(1)).unwrap();
            *target = game_lots::Container::new(game_lots::Place::Person(1), 100, if stocked { vec![game_lots::Lot { batch: None, item: None, good: bread, quantity: 2, freshness: Default::default(), expires_at: None }] } else { vec![] }).unwrap();
            snapshot.taking = Some(serde_json::from_value(serde_json::json!({
                "policies": [{"person":2,"target":1,"good":bread,"quantity":2,"willing":true,"interval":1}],
                "responses": [{"person":1,"notices":notices,"resist":resist}],
                "reactions": [{"person":1,"as_target":{"transferred":{"affinity":3},"resisted":{"affinity":-2}}}],
                "witnesses": [{"person":3,"actor":2,"target":1,"notices":true,"toward_actor":{"transferred":{"affinity":-4}}}]
            })).unwrap());
            snapshot.opinions = Some(serde_json::from_value(serde_json::json!({
                "rules": {"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}
            })).unwrap());
            let saved = serde_json::to_string(&snapshot).unwrap();
            let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
            let mut restored = game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let result = host.snapshot();
            assert_eq!(result, restored.snapshot());
            assert!(game_economy::core_interval::CoreHost::resume(result.clone()).is_ok());
            let event = &result.taking.as_ref().unwrap().events[0];
            let outcome = if notices && resist { "resisted" } else if stocked { "transferred" } else { "unavailable" };
            assert_eq!(serde_json::to_value(event.outcome).unwrap(), outcome);
            let received = result.core.physical.custody.containers.iter().find(|container| container.place == game_lots::Place::Person(2)).unwrap();
            assert_eq!(received.used, if outcome == "transferred" { 2 } else { 0 });
            assert!(result.taking.as_ref().unwrap().witnesses[0].last_seen.is_some());
            let witness_opinion = result.opinions.as_ref().unwrap().records.iter().find(|record| record.observer == 3 && record.target == 2);
            if outcome == "transferred" { assert_eq!(witness_opinion.unwrap().affinity, -4); } else { assert!(witness_opinion.is_none()); }
            let relationship = result.opinions.as_ref().unwrap().records.iter().find(|record| record.observer == 1 && record.target == 2);
            if notices && outcome == "transferred" { assert_eq!(relationship.unwrap().affinity, 3); }
            else if outcome == "resisted" { assert_eq!(relationship.unwrap().affinity, -2); }
            else { assert!(relationship.is_none()); }
            serde_json::to_value(result).unwrap()
        })
    }
    for (notices, resist, stocked) in [
        (false, true, true),
        (true, false, true),
        (true, true, true),
        (true, false, false),
    ] {
        assert_eq!(
            run(1, notices, resist, stocked),
            run(6, notices, resist, stocked)
        );
    }
}

#[test]
fn authored_taking_loads_named_goods() {
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-taking.toml"),
        &root.join("content"),
    )
    .unwrap();
    let state = host.snapshot();
    let bread = state
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "bread")
        .unwrap()
        .id;
    assert_eq!(state.taking.unwrap().policies[0].good, bread);
}

#[test]
fn food_request_can_carry_a_doubted_taking_account() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let initial = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core.toml"), &root.join("content")).unwrap();
            let mut snapshot = initial.snapshot();
            snapshot.dependent_care = None;
            snapshot.medical = None;
            snapshot.core.people[0].hunger = 5;
            let bread = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            snapshot.taking = Some(serde_json::from_value(serde_json::json!({
                "witnesses":[{"person":1,"actor":2,"target":1,"notices":true,
                    "last_seen":{"tick":0,"target":1,"good":bread,"quantity":1,"outcome":"transferred"}}],
                "report_policies":[{"person":1,"recipient":2,"actor":2,"willing":true,"claimed_outcome":"resisted"}],
                "receptions":[{"person":2,"stance":"doubt"}]
            })).unwrap());
            let saved = serde_json::to_string(&snapshot).unwrap();
            let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
            let mut restored = game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let result = host.snapshot();
            assert_eq!(result, restored.snapshot());
            let taking = result.taking.as_ref().unwrap();
            let report = &taking.reports.get(2)[0];
            assert_eq!(serde_json::to_value(report.claimed_outcome).unwrap(), "resisted");
            assert_eq!(serde_json::to_value(report.belief).unwrap(), "doubts");
            assert_eq!(serde_json::to_value(taking.witnesses[0].last_seen.unwrap().outcome).unwrap(), "transferred");
            serde_json::to_value(result).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_work_practice_loads_named_recipe_and_good() {
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-work-practices.toml"),
        &root.join("content"),
    )
    .unwrap();
    let snapshot = host.snapshot();
    let proposal = snapshot
        .giving
        .as_ref()
        .unwrap()
        .practices
        .as_ref()
        .unwrap()
        .minds[0]
        .work
        .as_ref()
        .unwrap()
        .authored
        .as_ref()
        .unwrap();
    assert_eq!(
        proposal.good,
        snapshot
            .core
            .physical
            .goods
            .iter()
            .find(|good| good.name == "bread")
            .unwrap()
            .id
    );
    assert_eq!(
        proposal.recipe,
        snapshot
            .core
            .physical
            .recipes
            .iter()
            .find(|recipe| recipe.name == "fixture-tool")
            .unwrap()
            .id
    );
}

#[test]
fn work_terms_emerge_from_personal_experience_and_can_be_adopted_under_pressure() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let initial = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-work-practices.toml"), &root.join("content")).unwrap();
            let mut snapshot = initial.snapshot();
            snapshot.dependent_care = None;
            snapshot.medical = None;
            snapshot.gathering = None;
            snapshot.family = None;
            snapshot.core.people[0].hunger = 5;
            let bread = snapshot.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let recipe = snapshot.core.physical.recipes.iter().find(|recipe| recipe.name == "fixture-tool").unwrap().id;
            let requests = snapshot.autowork.as_mut().unwrap().requests.as_mut().unwrap();
            requests.next_id = 2;
            requests.memories = vec![serde_json::from_value(serde_json::json!({"observer":2,"worker":1,"recipe":recipe,"successes":1,"failures":0,"last_tick":0,"last_success_at":0,"last_success":{"request":1,"job":1}})).unwrap()];
            snapshot.opinions = Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":1,"target":2,"trust":0,"fear":2}]})).unwrap());
            snapshot.giving.as_mut().unwrap().practices = Some(serde_json::from_value(serde_json::json!({"minds":[
                {"person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                 "work":{"invent":false,"approve":false,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,"pressure_threshold":1}},
                {"person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                 "work":{"invent":true,"approve":false,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                         "gifts":[{"tick":0,"other":1,"good":bread,"quantity":1,"given":true}]}}
            ]})).unwrap());
            let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let first = host.snapshot();
            let minds = &first.giving.as_ref().unwrap().practices.as_ref().unwrap().minds;
            let proposal = minds[1].work.as_ref().unwrap().authored.as_ref().unwrap();
            assert_eq!((proposal.author, proposal.worker, proposal.recipe, proposal.good), (2, 1, recipe, bread));
            assert_eq!(serde_json::to_value(minds[0].work.as_ref().unwrap().inbox[0].decision).unwrap(), "pending");
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(3_600_000, &[]).unwrap().failure, None);
            let result = host.snapshot();
            assert_eq!(result, restored.snapshot());
            let reception = &result.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().inbox[0];
            assert!(!reception.approved);
            assert_eq!(serde_json::to_value(reception.decision).unwrap(), "adopted");
            serde_json::to_value(result).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_skill_catalog_loads_into_the_interval_host() {
    let root = root();
    let host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-skills.toml"),
        &root.join("content"),
    )
    .unwrap();
    let snapshot = host.snapshot();
    let recipe = snapshot
        .core
        .physical
        .recipes
        .iter()
        .find(|recipe| recipe.name == "fixture-tool")
        .unwrap()
        .id;
    let skills = &snapshot.skills.unwrap().owner;
    assert!(
        skills.rules.iter().any(|rule| rule.recipe == recipe)
            || skills.aliases.iter().any(|alias| alias.recipe == recipe)
    );
}

#[test]
fn newborn_inherits_teaching_inclination_without_skill() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let initial = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-skills.toml"),
                    &root.join("content"),
                )
                .unwrap();
                let mut snapshot = initial.snapshot();
                let owner = &mut snapshot.skills.as_mut().unwrap().owner;
                let recipe = owner.rules[0].recipe;
                owner.inherit_teachers = true;
                owner.teachers.push(game_economy_skills::TeacherPolicy {
                    person: 1,
                    recipe,
                    enabled: true,
                    eligible_at: 0,
                });
                let mut host = game_economy::core_interval::CoreHost::resume(snapshot).unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                let skills = &state.skills.as_ref().unwrap().owner;
                let inherited = skills
                    .teachers
                    .iter()
                    .find(|teacher| teacher.person == 3 && teacher.recipe == recipe)
                    .unwrap();
                assert!(inherited.enabled);
                assert_eq!(inherited.eligible_at, 13);
                assert!(skills.records.iter().all(|record| record.person != 3));
                assert!(skills.lessons.iter().all(|lesson| lesson.student != 3));
                let saved = serde_json::to_string(&state).unwrap();
                let restored = game_economy::core_interval::CoreHost::resume(
                    serde_json::from_str(&saved).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), state);
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn actual_newborns_receive_personal_genetic_inclinations() {
    use game_economy::core_interval::CoreHost;
    fn run(workers: usize, enabled: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut snapshot = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-birth-choices.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                assert!(
                    snapshot
                        .schedule
                        .as_ref()
                        .unwrap()
                        .personal_choices
                        .as_ref()
                        .unwrap()
                        .is_empty()
                );
                snapshot.family.as_mut().unwrap().rules.enroll_births = enabled;
                snapshot.dependent_care = None;
                let mut host = CoreHost::resume(snapshot).unwrap();
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                let child = state
                    .family
                    .as_ref()
                    .unwrap()
                    .members
                    .iter()
                    .find(|member| member.id == 3)
                    .unwrap();
                assert_eq!(
                    state
                        .core
                        .people
                        .iter()
                        .find(|person| person.id == 3)
                        .unwrap()
                        .seek_meals,
                    enabled
                );
                assert_eq!(state.core.people.iter().find(|person| person.id == 3).unwrap().willing_to_work, enabled);
                let choices = state
                    .schedule
                    .as_ref()
                    .unwrap()
                    .personal_choices
                    .as_ref()
                    .unwrap();
                let preference = choices.iter().find(|person| person.id == 3);
                if enabled {
                    let preference = preference.unwrap();
                    let expected = 100 + (i64::from(child.genome.expressed(2)) - 500);
                    assert_eq!(preference.preferences.iter().find(|row| row.domain == 7).unwrap().bias, expected);
                    assert!(preference.actions.is_empty());
                    let mut meal_state = state.clone();
                    meal_state.schedule.as_mut().unwrap().next_decision_millis = Some(0);
                    let bread = meal_state.core.physical.goods.iter().find(|good| good.name == "bread").unwrap();
                    let good = bread.id;
                    let portion = bread.food.as_ref().unwrap().portion;
                    meal_state.core.people.iter_mut().find(|person| person.id == 3).unwrap().hunger = 10;
                    let bag = meal_state.core.physical.custody.containers.iter_mut().find(|row| row.place == game_lots::Place::Person(3)).unwrap();
                    *bag = game_lots::Container::new(game_lots::Place::Person(3), 100, vec![game_lots::Lot { batch: None, item: None, good, quantity: portion, freshness: Default::default(), expires_at: None }]).unwrap();
                    let mut declined = CoreHost::resume(meal_state.clone()).unwrap();
                    let declined_run = declined.advance_continuous(1, &[]).unwrap();
                    assert_eq!(declined_run.failure, None);
                    assert!(!declined_run.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Meals(rows) if rows.iter().any(|row| row.0 == 3))));
                    let people = std::sync::Arc::make_mut(meal_state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
                    people.iter_mut().find(|person| person.id == 3).unwrap().preferences.iter_mut().find(|row| row.domain == 7).unwrap().bias = 100;
                    let mut willing = CoreHost::resume(meal_state).unwrap();
                    let (preview, idle) = willing.preview_personal_choices(&[]).unwrap();
                    assert!(preview.iter().any(|intent| intent.actor == 3), "preview={preview:?}, idle={idle:?}");
                    let willing_run = willing.advance_continuous(1, &[]).unwrap();
                    assert_eq!(willing_run.failure, None);
                    assert!(willing_run.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Meals(rows) if rows.iter().any(|row| row.0 == 3))), "events={:?}, schedule={:?}", willing_run.events, state.schedule);
                    let mut work_state = state.clone();
                    work_state.schedule.as_mut().unwrap().next_decision_millis = Some(0);
                    work_state.work_capabilities = Some(game_work_capability::Capabilities {
                        growth: vec![game_work_capability::GrowthPoint { age: 0, strength: 0 }],
                        vigor_locus: None,
                        vigor_base: 1000, vigor_weight: 0, default_strength: 0, missing_strength: None, requirements: vec![],
                    });
                    let grain = work_state.core.physical.goods.iter().find(|good| good.name == "grain").unwrap().id;
                    let recipe = work_state.core.physical.recipes.iter().map(|row| row.id).max().unwrap_or(0) + 1;
                    work_state.core.physical.recipes.push(game_production::Recipe {
                        id: recipe, name: "child opportunity".into(), ticks: 2,
                        inputs: vec![game_production::Amount { good: grain, quantity: 1 }],
                        outputs: vec![game_production::Amount { good, quantity: 1 }],
                    });
                    work_state.autowork = Some(game_autowork::Autowork {
                        next_id: 1, policies: vec![game_autowork::Policy { person: 3, recipe, enabled: true, disregard_claims: false }], requests: None,
                    });
                    let idle = CoreHost::resume(work_state.clone()).unwrap();
                    assert!(!idle.preview_personal_choices(&[]).unwrap().0.iter().any(|intent| intent.actor == 3 && intent.key.domain == 4));
                    let people = std::sync::Arc::make_mut(work_state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap());
                    people.iter_mut().find(|person| person.id == 3).unwrap().preferences.iter_mut().find(|row| row.domain == 4).unwrap().bias = 100;
                    let mut worker = CoreHost::resume(work_state).unwrap();
                    assert!(worker.preview_personal_choices(&[]).unwrap().0.iter().any(|intent| intent.actor == 3 && intent.key.domain == 4));
                    let work_run = worker.advance_continuous(1, &[]).unwrap();
                    assert_eq!(work_run.failure, None);
                    assert!(worker.snapshot().core.physical.work.iter().any(|job| job.job.worker == 3));
                } else {
                    assert!(preference.is_none());
                }
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(host.snapshot(), restored.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    for enabled in [false, true] {
        assert_eq!(run(1, enabled), run(4, enabled));
    }
    let root = root();
    let mut snapshot = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-birth-choices.toml"),
        &root.join("content"),
    )
    .unwrap()
    .snapshot();
    snapshot
        .core
        .people
        .iter_mut()
        .find(|person| person.id == 2)
        .unwrap()
        .willing_to_work = true;
    snapshot
        .schedule
        .as_mut()
        .unwrap()
        .birth_choices
        .as_mut()
        .unwrap()
        .preferences
        .iter_mut()
        .find(|row| row.domain == 4)
        .unwrap()
        .enabled = false;
    let mut host = CoreHost::resume(snapshot).unwrap();
    assert_eq!(
        host.advance_continuous(3_600_000, &[]).unwrap().failure,
        None
    );
    assert!(
        !host
            .snapshot()
            .core
            .people
            .iter()
            .find(|person| person.id == 3)
            .unwrap()
            .willing_to_work
    );
}

#[test]
fn newborns_can_direct_personal_signals_without_a_social_meeting() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    fn run(workers: usize, enabled: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut snapshot = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-birth-signals.toml"),
                    &root.join("content"),
                )
                .unwrap()
                .snapshot();
                if !enabled {
                    snapshot
                        .social
                        .as_mut()
                        .unwrap()
                        .signals
                        .as_mut()
                        .unwrap()
                        .birth_profile = None;
                }
                let mut host = CoreHost::resume(snapshot).unwrap();
                let result = host.advance_continuous(3_600_001, &[]).unwrap();
                assert_eq!(result.failure, None);
                assert!(!result.events.iter().any(
                    |event| matches!(event, CoreRunEvent::Meetings(rows) if !rows.is_empty())
                ));
                let state = host.snapshot();
                let signals = state.social.as_ref().unwrap().signals.as_ref().unwrap();
                let child = signals.minds.iter().find(|mind| mind.person == 3);
                if enabled {
                    let child = child.unwrap();
                    assert!(child.interpretations.is_empty());
                    assert!(child.observations.is_empty());
                    assert_eq!(child.expressions[0].recipient, Some(2));
                    assert_eq!(child.expressions[0].intended, Some(1));
                    assert!(signals.events.iter().any(|event| event.actor == 3
                        && event.observer == 2
                        && event.interpreted == Some(2)));
                } else {
                    assert!(child.is_none());
                    assert!(signals.events.is_empty());
                }
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(restored.advance_continuous(1, &[]).unwrap().failure, None);
                assert_eq!(host.snapshot(), restored.snapshot());
                serde_json::to_value(host.snapshot()).unwrap()
            })
    }
    for enabled in [false, true] {
        assert_eq!(run(1, enabled), run(4, enabled));
    }
}

#[test]
fn authored_personality_is_inherited_only_at_real_births() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let root = root();
                let mut host = game_economy_cli::core_scenario(
                    &root.join("content/scenarios/economy-core-personality.toml"),
                    &root.join("content"),
                )
                .unwrap();
                assert_eq!(
                    host.snapshot().personality.as_ref().unwrap().people.len(),
                    2
                );
                assert_eq!(
                    host.advance_continuous(3_600_000, &[]).unwrap().failure,
                    None
                );
                let state = host.snapshot();
                let child = state
                    .personality
                    .as_ref()
                    .unwrap()
                    .people
                    .iter()
                    .find(|row| row.person == 3)
                    .unwrap();
                assert_eq!((child.sociability, child.diligence), (500, 500));
                let saved = serde_json::to_string(&state).unwrap();
                assert_eq!(
                    game_economy::core_interval::CoreHost::resume(
                        serde_json::from_str(&saved).unwrap()
                    )
                    .unwrap()
                    .snapshot(),
                    state
                );
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_aspiration_resolves_named_recipe_and_forms_a_goal() {
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-aspirations.toml"),
        &root.join("content"),
    )
    .unwrap();
    let recipe = host
        .snapshot()
        .core
        .physical
        .recipes
        .iter()
        .find(|r| r.name == "fixture-tool")
        .unwrap()
        .id;
    assert_eq!(
        host.snapshot().dreams.as_ref().unwrap().people[0].recipe,
        recipe
    );
    assert_eq!(
        host.advance_continuous(3_600_000, &[]).unwrap().failure,
        None
    );
    let state = host.snapshot();
    assert!(
        state
            .dreams
            .as_ref()
            .unwrap()
            .learning
            .iter()
            .any(|rule| rule.person == 3)
    );
    assert!(
        !state
            .dreams
            .as_ref()
            .unwrap()
            .people
            .iter()
            .any(|dream| dream.person == 3)
    );
    assert!(
        host.snapshot()
            .goals
            .as_ref()
            .unwrap()
            .people
            .iter()
            .any(|goal| goal.person == 1 && goal.recipe == recipe && goal.target == 2)
    );
}

#[test]
fn authored_shared_work_resolves_recipe_and_produces_real_output() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-shared-work.toml"), &root.join("content")).unwrap();
            let result = host.advance_continuous(1_800_000, &[]).unwrap();
            assert_eq!(result.failure,None);
            assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Assists(people) if people == &[1])));
            assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Work(work) if work.finished == [1])));
            assert_eq!(host.advance_continuous(1_800_000, &[]).unwrap().failure,None);
            let state = host.snapshot();
            let tool = state.core.physical.goods.iter().find(|good| good.name == "tool").unwrap().id;
            assert_eq!(state.core.physical.custody.containers.iter().find(|row| row.place == (game_lots::Place::Stock {region:1,good:tool})).unwrap().used,1);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn controlled_helper_can_leave_their_own_assignment() {
    use game_economy::core_interval::CoreHost;
    use game_economy_player::interval::Player;
    let root = root();
    let mut host = game_economy_cli::core_scenario(
        &root.join("content/scenarios/economy-core-shared-work.toml"),
        &root.join("content"),
    )
    .unwrap();
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    let mut state = host.snapshot();
    assert_eq!(
        state.shared_work.as_ref().unwrap().sessions[0].event.person,
        1
    );
    state.core.people[0].controlled = true;
    host = CoreHost::resume(state).unwrap();
    Player::new(&mut host, 1).unwrap().stop_assisting().unwrap();
    assert!(
        host.snapshot()
            .shared_work
            .as_ref()
            .unwrap()
            .sessions
            .is_empty()
    );
    assert!(Player::new(&mut host, 1).unwrap().stop_assisting().is_err());
}

#[test]
fn authored_succession_keeps_real_site_and_inputs_until_personal_takeover() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-succession.toml"), &root.join("content")).unwrap();
            let first=host.advance_scheduled(900_000,&[]).unwrap(); assert_eq!(first.failure,None);
            assert!(first.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Assists(people) if people == &[1])));
            host.suspend_shared_work(&[(1,2)]).unwrap();
            let state=host.snapshot();
            assert!(matches!(state.core.physical.work[0].phase, game_lot_runtime::Phase::Suspended {..}));
            assert_eq!(state.sites.as_ref().unwrap().facilities.bindings.len(),1);
            let saved=serde_json::to_string(&state).unwrap();
            let mut restored=game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            let chosen=host.take_over_work_autonomously(&[],1).unwrap();
            assert_eq!(chosen.len(),1); assert_eq!(chosen[0].worker,1);
            assert_eq!(restored.take_over_work_autonomously(&[],1).unwrap(),chosen);
            assert_eq!(host.snapshot(),restored.snapshot());
            serde_json::to_value(host.snapshot()).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_personal_exchange_resolves_named_goods_and_real_custody() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root=root(); let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-exchange.toml"),&root.join("content")).unwrap();
            let state=host.snapshot(); let grain=state.core.physical.goods.iter().find(|good|good.name=="grain").unwrap().id;
            let bread=state.core.physical.goods.iter().find(|good|good.name=="bread").unwrap().id;
            let offer=&state.market.as_ref().unwrap().offers[0]; assert_eq!((offer.give[0].good,offer.receive[0].good),(grain,bread));
            let result=host.advance_scheduled(0,&[]).unwrap(); assert_eq!(result.failure,None);
            assert!(result.events.iter().any(|event| matches!(event,game_economy::core_interval::CoreRunEvent::Exchanges(ids) if ids == &[1])));
            let state=host.snapshot();
            let a=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Person(1)).unwrap();
            let b=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Person(2)).unwrap();
            assert_eq!(a.lots.iter().filter(|lot|lot.good==bread).map(|lot|lot.quantity).sum::<u64>(),1);
            assert_eq!(b.lots.iter().filter(|lot|lot.good==grain).map(|lot|lot.quantity).sum::<u64>(),1);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_text_writing_consumes_supplies_and_creates_a_real_page() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root=root(); let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-writing.toml"),&root.join("content")).unwrap();
            let result=host.advance_scheduled(0,&[]).unwrap(); assert_eq!(result.failure,None);
            assert!(result.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::WrittenPages(ids) if ids == &[1])));
            assert!(result.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::PracticedWriting(ids) if ids == &[1])));
            let state=host.snapshot(); let writing=state.writing.as_ref().unwrap();
            assert_eq!(writing.pages[0].text.as_deref(),Some("The river is cold."));
            assert!(writing.text_memories.iter().any(|memory| memory.person==2 && &*memory.text=="The river is cold."));
            let page=writing.page; let physical=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Person(2)).unwrap();
            assert!(physical.lots.iter().any(|lot|lot.good==page && lot.item==Some(1)));
            let saved=serde_json::to_string(&state).unwrap(); assert_eq!(game_economy::core_interval::CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap().snapshot(),state);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_written_claim_can_misstate_a_memory() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = root();
            let mut host = game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-written-claim.toml"), &root.join("content")).unwrap();
            let result = host.advance_scheduled(0, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::WrittenPages(ids) if ids == &[1])));
            let state = host.snapshot();
            assert_eq!(state.writing.as_ref().unwrap().pages[0].claim.as_ref().unwrap().food, 13);
            assert_eq!(state.knowledge.as_ref().unwrap().minds[0].records[0].food, 20);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_local_carrying_moves_goods_through_personal_custody() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let root=root();let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-local-carry.toml"),&root.join("content")).unwrap();
            let result=host.advance_scheduled(0,&[]).unwrap();assert_eq!(result.failure,None);
            assert!(result.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::LocalCarries(rows) if rows.iter().any(|row|row.person==1 && row.moved))));
            let state=host.snapshot();let local=state.local_transport.as_ref().unwrap();assert_eq!(local.events.len(),1);
            let person=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Person(1)).unwrap();
            assert_eq!(person.lots.iter().map(|lot|lot.quantity).sum::<u64>(),2);
            let mut restored=game_economy::core_interval::CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(900000,&[]).unwrap(),restored.advance_continuous(900000,&[]).unwrap());
            let state=host.snapshot();assert_eq!(state,restored.snapshot());
            let store=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Inventory(1)).unwrap();
            assert_eq!(store.lots.iter().map(|lot|lot.quantity).sum::<u64>(),2);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_builder_creates_a_site_from_physical_materials() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let root=root();let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-construction.toml"),&root.join("content")).unwrap();
            let result=host.advance_scheduled(0,&[]).unwrap();assert_eq!(result.failure,None);
            assert!(result.events.iter().any(|event| matches!(event,
                game_economy::core_interval::CoreRunEvent::Construction { at_millis: 0, events: rows }
                if rows.iter().any(|row| row.person == 1 && row.site == Some(1)))));
            let state=host.snapshot();assert_eq!(state.sites.as_ref().unwrap().facilities.sites.len(),1);
            let site=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Site(1)).unwrap();assert_eq!(site.lots.iter().map(|lot|lot.quantity).sum::<u64>(),1);
            assert_eq!(state.construction.as_ref().unwrap().materials.len(),1);
            assert_eq!(game_economy::core_interval::CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap().snapshot(),state);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_hauler_picks_up_travels_and_delivers() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let root=root();let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-hauling.toml"),&root.join("content")).unwrap();
            let first=host.advance_continuous(0,&[]).unwrap();assert_eq!(first.failure,None);
            assert!(first.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingTransfers(rows) if rows.iter().any(|row|row.accepted))));
            let state=host.snapshot();let mut restored=game_economy::core_interval::CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            let result=host.advance_continuous(3000,&[]).unwrap();let resumed=restored.advance_continuous(3000,&[]).unwrap();assert_eq!(result,resumed);assert_eq!(result.failure,None);
            let state=host.snapshot();assert_eq!(state,restored.snapshot());let grain=state.core.physical.goods.iter().find(|good|good.name=="grain").unwrap().id;
            let destination=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Stock{region:2,good:grain}).unwrap();assert_eq!(destination.lots.iter().map(|lot|lot.quantity).sum::<u64>(),2);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn authored_hauling_request_leaves_the_carrier_free_to_choose() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let root=root();let mut host=game_economy_cli::core_scenario(&root.join("content/scenarios/economy-core-hauling-request.toml"),&root.join("content")).unwrap();
            let first=host.advance_continuous(0,&[]).unwrap();assert_eq!(first.failure,None);
            assert!(first.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingRequests(people) if people==&[2])));
            assert!(first.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingTransfers(rows) if rows.iter().any(|row|row.accepted))));
            let saved=host.snapshot();let mut restored=game_economy::core_interval::CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(3000,&[]).unwrap(),restored.advance_continuous(3000,&[]).unwrap());let state=host.snapshot();assert_eq!(state,restored.snapshot());
            let grain=state.core.physical.goods.iter().find(|good|good.name=="grain").unwrap().id;let destination=state.core.physical.custody.containers.iter().find(|row|row.place==game_lots::Place::Stock{region:2,good:grain}).unwrap();
            assert_eq!(destination.lots.iter().map(|lot|lot.quantity).sum::<u64>(),2);serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn physical_connections_constrain_autonomous_mechanical_designs() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};

    let root = root();
    let source = std::fs::read_to_string(
        root.join("content/scenarios/economy-core-personal-design.toml"),
    )
    .unwrap()
    .replace("mechanics/basic.toml", "mechanics/ported.toml");
    let path = std::env::temp_dir().join(format!("legacy-ported-design-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let opening = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = opening.unwrap().snapshot();

    let simulate = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let candidates = host.preview_mechanical_designs(&[1], &[]).unwrap();
                let [valid] = candidates.as_slice() else {
                    panic!("only the drum can drive the lever");
                };
                let mut invalid = valid.clone();
                let parts = std::sync::Arc::make_mut(&mut invalid.apparatus.parts);
                assert_eq!(parts[0].parent, Some(1002));
                assert_eq!(parts[1].parent, None);
                parts[0].parent = None;
                parts[1].parent = Some(1001);
                assert_eq!(
                    host.assemble_mechanical_apparatus(&[invalid], &[]).unwrap_err(),
                    "incompatible mechanical connection"
                );
                assert_eq!(host.snapshot(), opening);
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(|event| matches!(
                    event, CoreRunEvent::MechanicalAssemblies(rows)
                    if rows.len() == 1 && rows[0].accepted && rows[0].apparatus == valid.apparatus.id
                )));
                let committed = host.snapshot();
                let restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&committed).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), committed);
                committed
            })
    };
    assert_eq!(simulate(1), simulate(4));
}

#[test]
fn people_can_rebuild_a_personally_tested_design_with_new_parts() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};
    use game_mechanics::{Assembly, Experiment, Replica};

    let root = root();
    let source = std::fs::read_to_string(
        root.join("content/scenarios/economy-core-mechanics.toml"),
    )
    .unwrap()
    .replace("tick_millis = 900000", "tick_millis = 900000\ndecision_period_millis = 100")
    .replace("hunger_per_tick = 1", "hunger_per_tick = 0")
    .replace(
        "{ id = 1002, good = \"tool\" }]",
        "{ id = 1002, good = \"tool\" }, { id = 1003, good = \"tool\" }, { id = 1004, good = \"timber\" }]",
    )
    .replace("retain = true", "retain = true\ndesign = { copy_value = 20 }")
    .replace(
        "{ domain = 2, enabled = true, bias = 0 }, { domain = 6, enabled = true, bias = 10 }",
        "{ domain = 13, enabled = true, bias = 10 }",
    );
    let path = std::env::temp_dir().join(format!("legacy-apparatus-copy-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let opening = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = opening.unwrap().snapshot();

    let simulate = |workers, advances: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let source = &opening.mechanics.as_ref().unwrap().world.apparatus[0];
                let replica = Replica { source: source.id, replacements: vec![1004, 1003] };
                let unearned = Assembly {
                    actor: 1,
                    apparatus: replica.rebuild(source, 2).unwrap(),
                    replica: Some(replica),
                };
                assert!(host.preview_mechanical_designs(&[1], &[]).unwrap()
                    .iter().all(|row| row.replica.is_none()));
                assert_eq!(
                    host.assemble_mechanical_apparatus(std::slice::from_ref(&unearned), &[])
                        .unwrap_err(),
                    "replication requires a personally experienced design",
                );
                assert_eq!(host.advance_continuous(50, &[1]).unwrap().failure, None);
                let trial = host.experiment_mechanics(&[Experiment {
                    actor: 1,
                    apparatus: source.id,
                    output_part: 1002,
                    input_force: 20,
                    input_distance: 100,
                    load_force: 20,
                }], &[]).unwrap();
                assert_eq!(trial[0].outcome, game_mechanics::Outcome::Moved);
                let remembered = host.snapshot();
                let mut wrong = unearned;
                let parts = std::sync::Arc::make_mut(&mut wrong.apparatus.parts);
                parts[0].parent = None;
                parts[1].parent = Some(1003);
                assert_eq!(
                    host.assemble_mechanical_apparatus(&[wrong], &[]).unwrap_err(),
                    "replica must match an existing apparatus design",
                );
                assert_eq!(host.snapshot(), remembered);
                let mut host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&remembered).unwrap()).unwrap(),
                ).unwrap();
                let mut assemblies = Vec::new();
                for &elapsed in advances {
                    let result = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(result.failure, None);
                    for event in result.events {
                        if let CoreRunEvent::MechanicalAssemblies(rows) = event {
                            assemblies.extend(rows);
                        }
                    }
                }
                let [outcome] = assemblies.as_slice() else {
                    panic!("one copy should be assembled");
                };
                assert!(outcome.accepted);
                assert_eq!(outcome.copied_from, Some(source.id));
                assert_eq!(outcome.at_millis, Some(100));
                let state = host.snapshot();
                let copies = &state.mechanics.as_ref().unwrap().world.apparatus;
                let copy = copies.iter().find(|machine| machine.id == outcome.apparatus).unwrap();
                assert_eq!(copy.parts[0].id, 1003);
                assert_eq!(copy.parts[0].parent, Some(1004));
                assert_eq!(copy.parts[1].id, 1004);
                assert_eq!(copy.parts[1].parent, None);
                assert_eq!(state.core.physical.custody, remembered.core.physical.custody);
                (state, assemblies)
            })
    };
    assert_eq!(simulate(1, &[51]), simulate(6, &[23, 28]));
}

#[test]
fn designers_choose_different_apparatus_shapes_from_comparable_parts() {
    use game_economy::core_interval::{CoreHost, CoreRunEvent};

    let root = root();
    let scenario = root.join("content/scenarios/economy-core-personal-design.toml");
    let source = std::fs::read_to_string(scenario).unwrap();
    let source = source
        .replace(
            "{ id = 1002, good = \"tool\" }]",
            "{ id = 1002, good = \"tool\" }, { id = 1003, good = \"timber\" }]",
        )
        .replace(
            "[mechanics]",
            r#"
[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
items = [{ id = 2001, good = "timber" }, { id = 2002, good = "tool" }, { id = 2003, good = "timber" }]

[mechanics]"#,
        )
        .replace(
            "[[personal_choices]]",
            r#"
[[mechanics.memories]]
person = 2
capacity = 4
design = { inputs = [{ component = 2, value = 6 }], extra_part_value = -4 }

[[personal_choices]]"#,
        )
        .replace(
            "reactions = { moved = 2, stalled = -3, broken = -4 }",
            "design = { inputs = [{ component = 1, value = 6 }], extra_part_value = 4 }",
        );
    let source = format!(
        "{source}{}{}",
        "\n",
        r#"
[[personal_choices]]
id = 2
idle = 0
preferences = [{ domain = 13, enabled = true, bias = 10 }]
"#
    );
    let path =
        std::env::temp_dir().join(format!("legacy-design-shapes-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let opening = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let opening = opening.unwrap().snapshot();

    let simulate = |workers, consider_chain| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening.clone();
                if consider_chain {
                    state.mechanics.as_mut().unwrap().memories[0].design.as_mut().unwrap()
                        .chain_value = Some(7);
                }
                let mut host = CoreHost::resume(state).unwrap();
                let candidates = host.preview_mechanical_designs(&[1, 2], &[]).unwrap();
                assert_eq!(candidates.len(), if consider_chain { 24 } else { 18 });
                let choices: Vec<_> = host
                    .preview_personal_choices(&[])
                    .unwrap()
                    .0
                    .into_iter()
                    .map(|choice| {
                        let design = choice.assembly.unwrap();
                        let input = design
                            .apparatus
                            .parts
                            .iter()
                            .find(|part| part.parent.is_none())
                            .unwrap();
                        let chain = design.apparatus.parts.iter().any(|part| {
                            part.parent.is_some_and(|parent| parent != input.id)
                        });
                        (design.actor, input.component, design.apparatus.parts.len(), chain)
                    })
                    .collect();
                assert_eq!(choices, [(1, 1, 3, consider_chain), (2, 2, 2, false)]);
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(|event| matches!(
                    event, CoreRunEvent::MechanicalAssemblies(rows)
                    if rows.len() == 2 && rows.iter().all(|row| row.accepted)
                )));
                let committed = host.snapshot();
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&committed).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(restored.snapshot(), committed);
                let apparatus = committed.mechanics.as_ref().unwrap().world.apparatus.iter()
                    .find(|machine| machine.parts.len() == 3)
                    .unwrap();
                let output = apparatus.parts.iter().find(|part| {
                    !apparatus.parts.iter().any(|child| child.parent == Some(part.id))
                }).unwrap();
                let experiments = restored.experiment_mechanics(&[game_mechanics::Experiment {
                    actor: 1,
                    apparatus: apparatus.id,
                    output_part: output.id,
                    input_force: 20,
                    input_distance: 180,
                    load_force: 150,
                }], &[]).unwrap();
                let expected = if consider_chain {
                    game_mechanics::Outcome::Moved
                } else {
                    game_mechanics::Outcome::Stalled
                };
                assert_eq!(experiments[0].outcome, expected);
                if consider_chain {
                    assert_eq!(experiments[0].travel, 10);
                }
                let tested = restored.snapshot();
                assert_eq!(tested.core.physical.custody, committed.core.physical.custody);
                tested
            })
    };
    assert_eq!(simulate(1, false), simulate(4, false));
    assert_eq!(simulate(1, true), simulate(4, true));
}

#[test]
fn people_can_choose_a_particular_page_or_spend_the_round_building() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};

    let root = root();
    let source = std::fs::read_to_string(
        root.join("content/scenarios/economy-core-personal-design.toml"),
    )
    .unwrap()
    .replace(
        "{ id = 1002, good = \"tool\" }]",
        "{ id = 1002, good = \"tool\" }, { id = 1003, good = \"written-page\" }, { id = 1004, good = \"written-page\" }]",
    )
    .replace(
        "{ domain = 13, enabled = true, bias = 10 }]",
        "{ domain = 13, enabled = true, bias = 10 }, { domain = 25, enabled = true, bias = 20 }]",
    );
    let source = format!(
        "{source}\n{}",
        r#"
actions = [{ key = { domain = 25, action = 1004 }, enabled = true, bias = 1 }]

[writing]
paper = "paper"
ink = "ink"
page = "written-page"
paper_quantity = 1
ink_quantity = 1
next_item = 1005
literacy = [{ person = 1, script = 1, read = true }]

[[writing.pages]]
item = 1003
author = 1
script = 1
written_at = 0
text = "First."

[[writing.pages]]
item = 1004
author = 1
script = 1
written_at = 0
text = "Second."
"#
    );
    let path = std::env::temp_dir().join(format!("legacy-read-choice-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let opening = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let snapshot = opening.unwrap().snapshot();

    let simulate = |workers, choose_read: bool| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = snapshot.clone();
                if !choose_read {
                    std::sync::Arc::make_mut(
                        state.schedule.as_mut().unwrap().personal_choices.as_mut().unwrap(),
                    )[0].preferences.iter_mut().find(|row| row.domain == 25).unwrap().enabled = false;
                }
                let mut host = CoreHost::resume(state).unwrap();
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(|event| matches!(
                    event, CoreRunEvent::PersonalChoices(rows)
                    if rows.iter().any(|row| row.outcome == CoreChoiceOutcome::Accepted
                        && row.key.is_some_and(|key| key.domain == if choose_read { 25 } else { 13 }))
                )));
                let state = host.snapshot();
                assert_eq!(state.writing.as_ref().unwrap().reads.as_slice(), if choose_read { &[(1, 1004)][..] } else { &[] });
                assert_eq!(
                    state.mechanics.as_ref().unwrap().world.apparatus.len(),
                    usize::from(!choose_read),
                );
                CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()
                ).unwrap().snapshot()
            })
    };
    assert_eq!(simulate(1, true), simulate(4, true));
    assert_eq!(simulate(1, false), simulate(4, false));
}
