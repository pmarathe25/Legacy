use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_language::{Event, Meaning, Mind, TopicPolicy, TopicPreference, syntax::Order};
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

fn mind(state: &CoreHostSnapshot, person: u64) -> &Mind {
    state
        .social
        .as_ref()
        .unwrap()
        .language
        .as_ref()
        .unwrap()
        .minds
        .iter()
        .find(|row| row.person == person)
        .unwrap()
}

fn order(state: &CoreHostSnapshot, person: u64) -> Option<Order> {
    mind(state, person)
        .syntax
        .as_ref()
        .and_then(|syntax| syntax.order)
}

fn conversations(host: &mut CoreHost, duration: u64, split: bool) -> Vec<Event> {
    let mut words = Vec::new();
    let parts = if split {
        vec![17, duration - 17]
    } else {
        vec![duration]
    };
    for part in parts {
        let run = host.advance_continuous(part, &[]).unwrap();
        assert_eq!(run.failure, None);
        words.extend(
            run.events
                .into_iter()
                .filter_map(|event| match event {
                    CoreRunEvent::ElapsedEncounters { words, .. } => Some(words),
                    _ => None,
                })
                .flatten(),
        );
        if split {
            let save = serde_json::to_vec(&host.snapshot()).unwrap();
            *host = CoreHost::resume(serde_json::from_slice(&save).unwrap()).unwrap();
        }
    }
    words
}

fn teach(host: &mut CoreHost, speaker: u64, topic: Meaning, split: bool) -> Vec<Event> {
    let mut state = host.snapshot();
    let minds = &mut state
        .social
        .as_mut()
        .unwrap()
        .language
        .as_mut()
        .unwrap()
        .minds;
    let speaker = minds
        .iter_mut()
        .find(|mind| mind.person == speaker)
        .unwrap();
    speaker.topic_policy = Some(TopicPolicy {
        idle: 0,
        act_on_tie: false,
        preferences: vec![TopicPreference {
            meaning: topic,
            enabled: true,
            value: 10,
        }],
    });
    *host = CoreHost::resume(state).unwrap();
    conversations(host, 1000, split)
}

fn simulate(workers: usize, contact: bool) -> (CoreHostSnapshot, Vec<Event>) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            const GRANDPARENT: u64 = 2;
            const PARENT: u64 = 5;
            const GRANDCHILD: u64 = 6;
            let split = workers > 1;
            let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
            let mut host = game_economy_cli::core_scenario(
                &content.join("scenarios/economy-generational-language.toml"),
                &content,
            )
            .unwrap();
            assert!(conversations(&mut host, 601, split).is_empty());
            let mut state = host.snapshot();
            assert!(mind(&state, PARENT).words.is_empty());
            assert_eq!(mind(&state, PARENT).adoption, 1000);
            assert_eq!(order(&state, PARENT), None);
            let good = |name| {
                state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == name)
                    .unwrap()
                    .id
            };
            let goods = [good("grain"), good("paper")];
            for member in &mut state.family.as_mut().unwrap().members {
                member.reproduction_allowed = false;
            }
            let social = state.social.as_mut().unwrap();
            social
                .owner
                .participants
                .iter_mut()
                .for_each(|row| row.willing = true);
            social.language.as_mut().unwrap().minds[1].speak = false;
            host = CoreHost::resume(state).unwrap();
            let taught = |host: &mut CoreHost, speaker, listener| {
                let mut words = teach(host, speaker, Meaning::Person(speaker), split);
                for good in goods {
                    words.extend(teach(host, speaker, Meaning::Object(good), split));
                }
                assert!(words.iter().any(|word| {
                    word.speaker == speaker
                        && word.listener == listener
                        && word
                            .clause
                            .as_ref()
                            .is_some_and(|clause| clause.adopted_order.is_some())
                }));
                words
            };
            let mut words = taught(&mut host, GRANDPARENT, PARENT);
            let learned = order(&host.snapshot(), PARENT).unwrap();
            assert_eq!(order(&host.snapshot(), GRANDPARENT), Some(learned));
            words.extend(teach(
                &mut host,
                GRANDPARENT,
                Meaning::Person(PARENT),
                split,
            ));
            let transfers = goods
                .into_iter()
                .enumerate()
                .map(|(index, good)| Movement {
                    id: index as u64 + 1,
                    from: Place::Person(GRANDPARENT),
                    to: Some(Place::Person(PARENT)),
                    good,
                    quantity: 1,
                    item: None,
                    batch: None,
                })
                .collect();
            assert!(
                host.transfer_goods(&[Transaction {
                    id: 1,
                    movements: transfers,
                    creations: vec![],
                }])
                .unwrap()
                .transactions[0]
                    .accepted
            );

            let mut state = host.snapshot();
            let family = state.family.as_mut().unwrap();
            let child = family.members.iter().find(|row| row.id == PARENT).unwrap();
            assert_eq!(child.parents.as_slice(), &[GRANDPARENT, 1]);
            let partner = family
                .members
                .iter()
                .find(|row| [3, 4].contains(&row.id) && row.genome.sex != child.genome.sex)
                .unwrap()
                .id;
            for person in family
                .members
                .iter_mut()
                .filter(|row| [PARENT, partner].contains(&row.id))
            {
                person.reproduction_allowed = true;
                person.mate_preference = Some(
                    serde_json::from_value(serde_json::json!({
                        "desire": 1000, "genetic_weight": 0, "affinity_weight": 0,
                        "attraction_weight": 0, "dependent_weight": 0,
                    }))
                    .unwrap(),
                );
            }
            let social = state.social.as_mut().unwrap();
            social
                .owner
                .participants
                .iter_mut()
                .for_each(|row| row.willing = false);
            host = CoreHost::resume(state).unwrap();
            assert!(conversations(&mut host, 600, split).is_empty());
            let mut state = host.snapshot();
            let family = state.family.as_mut().unwrap();
            let newborn = family
                .members
                .iter()
                .find(|row| row.id == GRANDCHILD)
                .unwrap();
            assert!(newborn.parents.contains(&PARENT));
            assert!(newborn.parents.contains(&partner));
            assert_eq!(
                family
                    .traits
                    .as_ref()
                    .unwrap()
                    .expression(&newborn.genome, 23),
                Some(750)
            );
            family
                .members
                .iter_mut()
                .for_each(|row| row.reproduction_allowed = false);
            assert!(mind(&state, GRANDCHILD).words.is_empty());
            assert_eq!(mind(&state, GRANDCHILD).adoption, 750);
            assert_eq!(order(&state, GRANDCHILD), None);

            let social = state.social.as_mut().unwrap();
            for row in &mut social.owner.participants {
                row.willing = row.person == PARENT || (row.person == GRANDCHILD && contact);
            }
            for mind in &mut social.language.as_mut().unwrap().minds {
                if mind.person == PARENT {
                    mind.speak = true;
                    mind.initiative = 1000;
                    let syntax = mind.syntax.as_mut().unwrap();
                    syntax.initiative = 1000;
                    syntax.demonstrate = true;
                } else {
                    mind.speak = false;
                }
            }
            host = CoreHost::resume(state).unwrap();
            if contact {
                words.extend(taught(&mut host, PARENT, GRANDCHILD));
            } else {
                assert!(conversations(&mut host, 3000, split).is_empty());
            }
            let state = host.snapshot();
            assert_eq!(order(&state, GRANDCHILD), contact.then_some(learned));
            assert_eq!(mind(&state, GRANDCHILD).words.is_empty(), !contact);
            (state, words)
        })
}

#[test]
fn a_construction_reaches_a_grandchild_only_through_contact() {
    assert_eq!(simulate(1, true), simulate(6, true));
    assert_eq!(simulate(1, false), simulate(6, false));
}
