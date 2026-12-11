use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreRunEvent};
use game_language::{Event, Meaning};
use game_lots::{Movement, Place, Transaction};
use std::path::Path;

const HOUR: u64 = 3_600_000;

fn opening() -> CoreHostSnapshot {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let authored =
        std::fs::read_to_string(content.join("scenarios/economy-core-birth-choices.toml"))
            .unwrap()
            .replace(
                "tick_millis = 3600000",
                "tick_millis = 3600000\nsocial_period_millis = 3600000",
            )
            .replace(
                "[[people]]\nid = 2",
                "[[people]]\nid = 2\ngoods = { timber = 1 }",
            );
    let language = r#"
[language.rules]
sounds = ["a", "t", "m"]
word_length = 2
capacity = 8
[language.rules.topic_defaults]
object = 10

[[language.minds]]
person = 2
initiative = 1000

[dynamics.social]
inherit_births = true
[[dynamics.social.participants]]
person = 2
willing = true
[dynamics.social.rules]
min_health = 1
max_hunger = 100
familiarity_gain = 1
familiarity_max = 10
"#;
    let path = std::env::temp_dir().join(format!(
        "legacy-newborn-language-{}.toml",
        std::process::id()
    ));
    std::fs::write(&path, authored + language).unwrap();
    let opening = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    opening.unwrap().snapshot()
}

fn words(host: &mut CoreHost, duration: u64) -> Vec<Event> {
    let run = host.advance_continuous(duration, &[]).unwrap();
    assert_eq!(run.failure, None);
    run.events
        .into_iter()
        .filter_map(|event| match event {
            CoreRunEvent::ElapsedEncounters { words, .. } => Some(words),
            _ => None,
        })
        .flatten()
        .collect()
}

#[test]
fn a_newborn_can_learn_a_displayed_object_and_later_initiate_its_use() {
    let opening = opening();
    let timber = opening
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == "timber")
        .unwrap()
        .id;
    let object = Meaning::Object(timber);
    let run = |workers, reload| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::resume(opening.clone()).unwrap();
                let mut heard = None;
                for hour in 0..15 {
                    let learned = words(&mut host, HOUR + u64::from(hour == 0))
                        .into_iter()
                        .find(|word| {
                            word.speaker == 2
                                && word.listener == 3
                                && word.meaning == object
                                && word.learned
                        });
                    if let Some(learned) = learned {
                        heard = Some(learned.sounds);
                        break;
                    }
                }
                let heard = heard.expect("newborn should learn from a real display");
                let state = host.snapshot();
                assert!(
                    state
                        .family
                        .as_ref()
                        .unwrap()
                        .members
                        .iter()
                        .any(|person| person.id == 3)
                );
                if reload {
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&state).unwrap()).unwrap(),
                    )
                    .unwrap();
                }
                let movement = Movement {
                    id: 1,
                    from: Place::Person(2),
                    to: Some(Place::Person(3)),
                    good: timber,
                    quantity: 1,
                    item: None,
                    batch: None,
                };
                let custody = host
                    .transfer_goods(&[Transaction {
                        id: 1,
                        movements: vec![movement],
                        creations: vec![],
                    }])
                    .unwrap();
                assert!(custody.transactions[0].accepted);

                for _ in 0..15 {
                    let spoke = words(&mut host, HOUR).into_iter().find(|word| {
                        word.speaker == 3 && word.listener == 2 && word.meaning == object
                    });
                    if let Some(spoke) = spoke {
                        assert_eq!(spoke.sounds, heard);
                        return serde_json::to_vec(&host.snapshot()).unwrap();
                    }
                }
                panic!("newborn never chose to name their own carried object");
            })
    };
    assert_eq!(run(1, false), run(4, true));
}
