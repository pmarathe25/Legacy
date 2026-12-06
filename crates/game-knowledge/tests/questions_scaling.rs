use game_knowledge::{
    Record,
    queries::{Answering, EncounterView, Mind, Outcome, Questions, Seeking},
};
use game_social::Encounter;
use std::{num::NonZeroU64, time::Instant};

struct FamiliarRegion;

impl EncounterView for FamiliarRegion {
    fn hunger(&self, _person: u64) -> Option<u32> {
        Some(20)
    }
    fn trust(&self, _observer: u64, _other: u64) -> i32 {
        0
    }
    fn pressure(&self, _observer: u64, _other: u64) -> u64 {
        0
    }
    fn can_explain_region(&self, _speaker: u64, _listener: u64, _region: u64) -> bool {
        true
    }
    fn remember(&self, person: u64, region: u64) -> Option<Record> {
        Some(Record {
            region,
            food: 10,
            observed_at: 0,
            observed_at_millis: Some(5),
            survey: None,
            witness: person,
            learned_from: None,
        })
    }
    fn statement(&self, record: Record, speaker: u64, listener: u64) -> Record {
        record.stated_to(speaker, listener, None)
    }
}

#[test]
#[ignore = "parallel scaling fixture with independent information requests"]
fn reconcile_many_independent_questions_and_replies() {
    const PAIRS: u64 = 16_384;
    let seeking = Seeking {
        region: 1,
        lifetime_millis: NonZeroU64::new(200).unwrap(),
        retry_millis: NonZeroU64::new(100).unwrap(),
        min_hunger: 0,
        min_trust: None,
        stop_when_remembering: None,
    };
    let answering = Answering {
        willing: true,
        explicitly_decline: false,
        max_hunger: None,
        min_trust: None,
        pressure_threshold: None,
    };
    let opening = Questions::new(
        (1..=2 * PAIRS)
            .map(|person| Mind {
                person,
                seeking: (person % 2 == 1).then_some(seeking),
                answering: (person % 2 == 0).then_some(answering),
                pending: None,
                review_at: 0,
            })
            .collect(),
    );
    let meetings: Vec<_> = (1..=PAIRS)
        .map(|pair| Encounter {
            tick: 1,
            region: 2,
            a: 2 * pair - 1,
            b: 2 * pair,
            pressured: None,
            also_pressured: None,
        })
        .collect();
    let mut expected = None;
    for workers in [1, 2, 4, 6] {
        let (elapsed, state) = rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut dialogue = opening.clone();
            let start = Instant::now();
            let asked = dialogue.prepare(&meetings, 10, &FamiliarRegion).commit(&mut dialogue);
            let replied = dialogue.prepare(&meetings, 20, &FamiliarRegion).commit(&mut dialogue);
            let elapsed = start.elapsed();
            assert_eq!(asked.len(), PAIRS as usize);
            assert_eq!(replied.len(), PAIRS as usize);
            assert!(asked.iter().all(|row| row.outcome == Outcome::Asked));
            assert!(replied.iter().all(|row| matches!(&row.outcome, Outcome::Answered(report) if report.observed_at_millis == Some(5))));
            (elapsed, (dialogue, asked, replied))
        });
        if let Some(expected) = &expected {
            assert_eq!(expected, &state);
        } else {
            expected = Some(state);
        }
        println!(
            "workers={workers} milliseconds={:.2}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
