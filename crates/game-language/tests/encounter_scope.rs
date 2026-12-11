use game_language::{Language, Meaning, Meeting, Mind, Rules, Word};

fn opening(count: u64) -> Language {
    let minds = (1..=count)
        .map(|id| Mind {
            person: id * 2,
            speak: true,
            hear: true,
            learn: true,
            coin: true,
            initiative: 1000,
            adoption: 1000,
            modify: false,
            phonemes: Vec::new(),
            words: vec![Word {
                meaning: Meaning::Place(1),
                sounds: vec![0, 1],
            }],
            topic_policy: None,
            naming: None,
            mechanical_interest: None,
            syntax: None,
        })
        .collect();
    Language {
        rules: Rules {
            sounds: vec!["a".into(), "t".into()],
            word_length: 2,
            capacity: 8,
            topic_defaults: None,
            birth_learning: None,
        },
        writing: None,
        minds,
        events: Vec::new(),
    }
}

fn prepare_projected(world: &mut Language, meetings: &[Meeting]) {
    let pairs = meetings.iter().map(|row| (row.a, row.b));
    let opening = world.project_encounters(pairs).expect("small batch");
    let staged = opening.prepare(meetings, 487, 1).unwrap();
    world.publish_projected_encounters(staged);
}

#[test]
fn projected_meetings_publish_existing_and_new_minds_in_world_order() {
    let run = |workers, newcomer| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut opening = opening(240);
                let meetings = [
                    Meeting {
                        a: 64,
                        b: 98,
                        meaning: Meaning::Place(2),
                    },
                    Meeting {
                        a: 122,
                        b: newcomer,
                        meaning: Meaning::Place(3),
                    },
                ];
                let complete = opening.prepare(&meetings, 487, 1).unwrap();
                prepare_projected(&mut opening, &meetings);
                assert_eq!(opening, complete);
                assert_eq!(opening.minds.len(), 241);

                assert!(
                    opening
                        .project_encounters([(2, 4); 40].into_iter())
                        .is_none()
                );
                let complete = opening.prepare(&[], 487, 1).unwrap();
                prepare_projected(&mut opening, &[]);
                assert_eq!(opening, complete);
                assert!(opening.events.is_empty());
                opening
            })
    };
    for newcomer in [9, 487] {
        assert_eq!(run(1, newcomer), run(4, newcomer));
    }
}

#[test]
#[ignore]
fn small_meetings_in_a_large_retained_vocabulary() {
    let world = opening(150_000);
    let meetings: Vec<_> = (0..16)
        .map(|i| Meeting {
            a: 4 * i + 2,
            b: 4 * i + 4,
            meaning: Meaning::Place(2),
        })
        .collect();
    let reference = world.prepare(&meetings, 487, 1).unwrap();
    for workers in [1, 2, 4, 6] {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut full = Vec::new();
                let mut scoped = Vec::new();
                for _ in 0..4 {
                    let mut world = world.clone();
                    let start = std::time::Instant::now();
                    let previous = world.prepare(&meetings, 487, 1).unwrap();
                    full.push(start.elapsed());
                    let start = std::time::Instant::now();
                    prepare_projected(&mut world, &meetings);
                    scoped.push(start.elapsed());
                    assert_eq!(world, reference);
                    assert_eq!(previous, reference);
                }
                full.sort_unstable();
                scoped.sort_unstable();
                eprintln!(
                    "workers={workers} retained=150000 participants=32 full={:?} scoped={:?}",
                    full[2], scoped[2]
                );
            });
    }
}
