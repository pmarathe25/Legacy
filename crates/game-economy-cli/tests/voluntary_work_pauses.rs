use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use game_economy_player::interval::Player;
use game_personal_choice::Preference;
use std::path::Path;
use std::sync::Arc;

fn opening() -> CoreHost {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    game_economy_cli::core_scenario(
        &content.join("scenarios/economy-meal-during-work.toml"),
        &content,
    )
    .unwrap()
}

fn reload(host: CoreHost) -> CoreHost {
    let encoded = serde_json::to_vec(&host.snapshot()).unwrap();
    CoreHost::resume(serde_json::from_slice(&encoded).unwrap()).unwrap()
}

#[test]
fn a_person_can_pause_a_job_and_later_decide_to_resume_or_keep_it_idle() {
    let run = |workers, first_steps: &[u64], second_steps: &[u64], resume| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = opening().snapshot();
                let people = Arc::make_mut(
                    state
                        .schedule
                        .as_mut()
                        .unwrap()
                        .personal_choices
                        .as_mut()
                        .unwrap(),
                );
                people[0].preferences.extend([
                    Preference {
                        domain: 39,
                        enabled: true,
                        bias: 100,
                        weight: 0,
                    },
                    Preference {
                        domain: 40,
                        enabled: resume,
                        bias: 100,
                        weight: 0,
                    },
                ]);
                people[0].preferences[2].enabled = false;
                let mut host = CoreHost::resume(state).unwrap();
                let mut actions = Vec::new();
                let mut advance = |mut host: CoreHost, steps: &[u64]| {
                    for &step in steps {
                        let run = host.advance_continuous(step, &[]).unwrap();
                        assert_eq!(run.failure, None);
                        actions.extend(
                            run.events
                                .into_iter()
                                .flat_map(|event| match event {
                                    CoreRunEvent::PersonalChoices(rows) => rows,
                                    _ => Vec::new(),
                                })
                                .filter_map(|row| {
                                    let key = row.key?;
                                    (row.actor == 1
                                        && matches!(key.domain, 39 | 40)
                                        && row.outcome == CoreChoiceOutcome::Accepted)
                                        .then_some((key.domain, key.action))
                                }),
                        );
                        host = reload(host);
                    }
                    host
                };
                host = advance(host, first_steps);
                let paused = host.snapshot();
                let row = paused
                    .core
                    .physical
                    .work
                    .iter()
                    .find(|row| row.job.worker == 1)
                    .unwrap();
                let job = row.job.id;
                assert_eq!(paused.voluntarily_paused_work, [job]);
                assert_eq!(row.phase, game_lot_runtime::Phase::Working);
                assert!(!row.job.reserved.is_empty());
                let remaining = row.job.remaining;
                let progress = row.progress_remainder;
                host = advance(host, second_steps);
                let after = host.snapshot();
                let row = after
                    .core
                    .physical
                    .work
                    .iter()
                    .find(|row| row.job.id == job)
                    .unwrap();
                assert_eq!(row.phase, game_lot_runtime::Phase::Working);
                assert_eq!(
                    row.job.reserved,
                    paused
                        .core
                        .physical
                        .work
                        .iter()
                        .find(|row| row.job.id == job)
                        .unwrap()
                        .job
                        .reserved
                );
                if resume {
                    assert!(after.voluntarily_paused_work.is_empty());
                    assert!(row.job.remaining < remaining || row.progress_remainder > progress);
                    assert_eq!(actions, [(39, job), (40, job)]);
                } else {
                    assert_eq!(after.voluntarily_paused_work, [job]);
                    assert_eq!(
                        (row.job.remaining, row.progress_remainder),
                        (remaining, progress)
                    );
                    assert_eq!(actions, [(39, job)]);
                }
                (after, actions)
            })
    };
    for resume in [false, true] {
        assert_eq!(
            run(1, &[100], &[100], resume),
            run(6, &[17, 47, 36], &[49, 22, 29], resume)
        );
    }
}

#[test]
fn a_controlled_worker_keeps_reserved_inputs_through_a_saved_break() {
    let mut snapshot = opening().snapshot();
    snapshot.core.people[0].controlled = true;
    let recipe = snapshot
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    let mut host = CoreHost::resume(snapshot).unwrap();
    let job = Player::new(&mut host, 1)
        .unwrap()
        .start_work(recipe, 1)
        .unwrap()
        .unwrap();
    let mut player = Player::new(&mut host, 1).unwrap();
    assert!(player.pause_work(job + 100).is_err());
    player.pause_work(job).unwrap();
    assert!(player.pause_work(job).is_err());
    let barley = host
        .snapshot()
        .core
        .physical
        .goods
        .iter()
        .find(|row| row.name == "barley")
        .unwrap()
        .id;
    let mut player = Player::new(&mut host, 1).unwrap();
    assert!(player.view().unwrap().job.unwrap().paused);
    assert!(player.eat(barley).unwrap());
    let saved = host.snapshot();
    assert_eq!(saved.voluntarily_paused_work, [job]);
    host = reload(host);
    assert_eq!(host.advance_continuous(200, &[]).unwrap().failure, None);
    let checkpoint = host.snapshot();
    let work = checkpoint
        .core
        .physical
        .work
        .iter()
        .find(|row| row.job.id == job)
        .unwrap();
    assert_eq!(work, &saved.core.physical.work[0]);
    Player::new(&mut host, 1).unwrap().resume_work(job).unwrap();
    assert!(!host.work_is_voluntarily_paused(job));
    assert_eq!(host.advance_continuous(203, &[]).unwrap().failure, None);
    let advanced = host.snapshot();
    let advanced = advanced
        .core
        .physical
        .work
        .iter()
        .find(|row| row.job.id == job)
        .unwrap();
    assert!(
        advanced.job.remaining < work.job.remaining
            || advanced.progress_remainder > work.progress_remainder
    );
}

#[test]
fn a_paused_lead_releases_helpers_and_retains_their_own_work_rate() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let mut state = game_economy_cli::core_scenario(
        &content.join("scenarios/economy-crew-discovery.toml"),
        &content,
    )
    .unwrap()
    .snapshot();
    state.core.people[0].controlled = true;
    let recipe = state
        .core
        .physical
        .recipes
        .iter()
        .find(|row| row.name == "fixture-tool")
        .unwrap()
        .id;
    let mut host = CoreHost::resume(state).unwrap();
    let job = Player::new(&mut host, 1)
        .unwrap()
        .start_work(recipe, 1)
        .unwrap()
        .unwrap();
    assert_eq!(host.advance_continuous(101, &[]).unwrap().failure, None);
    let working = host.snapshot();
    let session = working
        .shared_work
        .as_ref()
        .unwrap()
        .sessions
        .iter()
        .find(|row| row.event.job == job)
        .unwrap();
    let base = session.base_rate;
    let helper = session.event.person;
    Player::new(&mut host, 1).unwrap().pause_work(job).unwrap();
    host = reload(host);
    let paused = host.snapshot();
    assert_eq!(paused.paused_work_rates, [(job, base)]);
    assert!(
        paused
            .shared_work
            .as_ref()
            .unwrap()
            .sessions
            .iter()
            .all(|row| row.event.job != job)
    );
    assert!(
        paused
            .shared_work
            .as_ref()
            .unwrap()
            .records
            .iter()
            .any(|row| row.event.job == job
                && row.event.person == helper
                && row.event.interrupted
                && row.elapsed_millis == 101)
    );
    assert_eq!(
        paused.sites.unwrap().facilities.bindings,
        working.sites.unwrap().facilities.bindings
    );
    Player::new(&mut host, 1).unwrap().resume_work(job).unwrap();
    assert_eq!(host.advance_continuous(29, &[]).unwrap().failure, None);
    assert!(
        host.snapshot()
            .core
            .physical
            .work_interval
            .unwrap()
            .rates
            .contains(&(job, base))
    );
}
