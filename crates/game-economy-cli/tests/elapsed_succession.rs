use game_economy::core_interval::{CoreHost, CoreRunEvent};
use game_production::Start;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static SCENARIO_FILES: AtomicU64 = AtomicU64::new(0);

fn opening(quantum: u64, willing: bool) -> CoreHost {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let source = std::fs::read_to_string(content.join("scenarios/economy-core-succession.toml"))
        .unwrap()
        .replace("retention = 3", "retention_millis = 401");
    let path = std::env::temp_dir().join(format!(
        "legacy-elapsed-succession-{}-{}.toml",
        std::process::id(),
        SCENARIO_FILES.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    let mut state = loaded.unwrap().snapshot();
    let recipe = state
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    state.core.physical.tick_millis = quantum;
    let succession = state
        .shared_work
        .as_mut()
        .unwrap()
        .owner
        .succession
        .as_mut()
        .unwrap();
    assert_eq!(succession.retention_millis, Some(401));
    succession.preferences[0].willing = willing;
    let mut host = CoreHost::resume(state).unwrap();
    let request = Start {
        id: 1,
        worker: 2,
        region: 1,
        recipe,
        units: 1,
    };
    assert_eq!(
        host.start_chosen_work(&[(request, 1)]).unwrap(),
        [(1, true)]
    );
    host.suspend_shared_work(&[(1, 2)]).unwrap();
    host
}

fn reload(host: CoreHost) -> CoreHost {
    let data = serde_json::to_vec(&host.snapshot()).unwrap();
    CoreHost::resume(serde_json::from_slice(&data).unwrap()).unwrap()
}

#[test]
fn a_vacant_job_releases_its_site_on_its_elapsed_deadline() {
    let run = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = opening(quantum, false);
                let result = host.advance_continuous(399, &[]).unwrap();
                assert_eq!(result.failure, None);
                let before = host.snapshot();
                assert_eq!(before.sites.unwrap().facilities.bindings.len(), 1);
                assert_eq!(
                    before.core.physical.work[0].phase,
                    game_lot_runtime::Phase::Suspended { until: u64::MAX }
                );
                assert_eq!(host.next_deadline(None).unwrap().after_millis, 2);
                let mut expires = Vec::new();
                for &step in steps {
                    host = reload(host);
                    let run = host.advance_continuous(step, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::SuccessionExpiry { at_millis, jobs } = event {
                            expires.push((at_millis, jobs));
                        }
                    }
                }
                let state = host.snapshot();
                assert!(state.sites.unwrap().facilities.bindings.is_empty());
                assert_eq!(
                    state.core.physical.work[0].phase,
                    game_lot_runtime::Phase::Returning
                );
                assert_eq!(expires, [(401, vec![1])]);
                expires
            })
    };
    assert_eq!(run(1, 1001, &[7]), run(6, 233, &[1, 2, 4]));
}

#[test]
fn a_personal_takeover_clears_the_open_vacancy_before_expiry() {
    let mut host = reload(opening(1001, true));
    let adoption = host.take_over_work_autonomously(&[], 1).unwrap();
    assert_eq!(adoption.len(), 1);
    assert_eq!(adoption[0].worker, 1);
    let mut host = reload(host);
    let run = host.advance_continuous(408, &[]).unwrap();
    assert_eq!(run.failure, None);
    assert!(
        !run.events
            .iter()
            .any(|event| matches!(event, CoreRunEvent::SuccessionExpiry { .. }))
    );
    let state = host.snapshot();
    assert_eq!(state.sites.unwrap().facilities.bindings.len(), 1);
    assert!(
        state
            .shared_work
            .unwrap()
            .owner
            .succession
            .unwrap()
            .vacancies
            .is_empty()
    );
    assert_eq!(state.core.physical.work[0].job.worker, 1);
}

#[test]
fn taking_over_unfinished_work_records_real_succession_at_the_decision() {
    let run = |workers, parts: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = opening(1001, true);
                let mut adoptions = Vec::new();
                for &part in parts {
                    let run = host.advance_continuous(part, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    for event in run.events {
                        if let CoreRunEvent::Adoptions { at_millis, jobs } = event {
                            adoptions.extend(jobs.into_iter().map(|job| {
                                (at_millis, job.job, job.previous_worker, job.worker)
                            }));
                        }
                    }
                    host = reload(host);
                }
                assert_eq!(adoptions, [(0, 1, 2, 1)]);
                let state = host.snapshot();
                assert_eq!(state.core.physical.work[0].job.worker, 1);
                (adoptions, state)
            })
    };

    assert_eq!(run(1, &[417]), run(6, &[17, 2, 398]));
}

#[test]
fn contenders_for_one_vacancy_are_ranked_at_the_elapsed_decision() {
    let run = |workers, quantum, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening(quantum, true).snapshot();
                let mut person = state.core.people[0].clone();
                person.id = 3;
                state.core.people.push(person);
                let custody = &mut state.core.physical.custody.containers;
                custody.push(
                    game_lots::Container::new(game_lots::Place::Person(3), 100, Vec::new()).unwrap(),
                );
                custody.sort_unstable_by_key(|row| row.place);
                let family = state.family.as_mut().unwrap();
                family.next_id = 4;
                let mut adult = family.members[0].clone();
                adult.id = 3;
                family.members.push(adult);
                let preferences = &mut state.shared_work.as_mut().unwrap()
                    .owner.succession.as_mut().unwrap().preferences;
                let mut second = preferences[0].clone();
                second.person = 3;
                preferences.push(second);
                let mut host = CoreHost::resume(state).unwrap();
                for &span in partitions {
                    assert_eq!(host.advance_continuous(span, &[1, 3]).unwrap().failure, None);
                    host = reload(host);
                }
                assert_eq!(host.core().simulated_millis(), 300);
                let adoptions = host.take_over_work_autonomously(&[], 1).unwrap();
                assert_eq!(adoptions.len(), 1);
                assert_eq!(adoptions[0].worker, 3);
                adoptions
            })
    };
    assert_eq!(run(1, 1001, &[300]), run(6, 149, &[1, 149, 150]));
}

#[test]
fn a_successor_uses_their_own_capability_even_when_younger_and_hungry() {
    let mut state = opening(1001, true).snapshot();
    state.work_capabilities = Some(game_work_capability::Capabilities {
        growth: vec![
            game_work_capability::GrowthPoint {
                age: 0,
                strength: 0,
            },
            game_work_capability::GrowthPoint {
                age: 10,
                strength: 100,
            },
        ],
        vigor_locus: None,
        vigor_base: 0,
        vigor_weight: 1000,
        default_strength: 30,
        missing_strength: None,
        requirements: Vec::new(),
    });
    state.core.people[0].hunger = 100;
    let run = |age, vigor| {
        let mut state = state.clone();
        let worker = &mut state.family.as_mut().unwrap().members[0];
        worker.age = age;
        worker.genome.alleles[1] = [vigor, vigor];
        let mut host = CoreHost::resume(state).unwrap();
        host.take_over_work_autonomously(&[], 1).unwrap()
    };
    assert_eq!(run(5, 1000)[0].worker, 1);
    assert!(run(18, 0).is_empty());
}
