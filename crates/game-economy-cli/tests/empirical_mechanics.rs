use game_economy::core_interval::{
    CoreHost, CoreRunEvent, MechanicalExperiment, MechanicalPreparationOutcome,
};
use game_economy_player::interval::Player;
use std::path::Path;

const TRIAL: MechanicalExperiment = MechanicalExperiment {
    actor: 1,
    apparatus: 1,
    output_part: 1002,
    input_force: 100,
    input_distance: 100,
    load_force: 20,
};

#[test]
fn private_findings_change_trial_choice_according_to_the_persons_own_assessment() {
    let mut host = scene(900000);
    host.experiment_controlled_apparatus(TRIAL).unwrap();
    assert_eq!(host.advance_continuous(2000, &[]).unwrap().failure, None);
    host.experiment_controlled_apparatus(MechanicalExperiment {
        load_force: 500,
        ..TRIAL
    })
    .unwrap();
    assert!(Player::new(&mut host, 1).unwrap().start_pastime(1).unwrap());
    assert_eq!(host.advance_continuous(60001, &[]).unwrap().failure, None);
    let mut saved = host.snapshot();
    saved.core.people[0].controlled = false;
    let choose = |snapshot| {
        let mut host = CoreHost::resume(snapshot).unwrap();
        let run = host.advance_continuous(838001, &[]).unwrap();
        assert_eq!(run.failure, None);
        let chosen: Vec<_> = run
            .events
            .into_iter()
            .filter_map(|event| match event {
                CoreRunEvent::MechanicalExperiments(rows) => Some(rows),
                _ => None,
            })
            .flatten()
            .map(|row| row.load_force)
            .collect();
        assert_eq!(chosen.len(), 1);
        chosen[0]
    };
    assert_eq!(choose(saved.clone()), 20);
    let private = saved.mechanics.as_mut().unwrap().memories[0]
        .inquiry
        .as_mut()
        .unwrap();
    private.assessment = Some(game_mechanics::inquiry::Assessment {
        likely_moved: -3,
        likely_stalled: 6,
        ..Default::default()
    });
    assert_eq!(choose(saved), 500);
}

fn scene(quantum: u64) -> CoreHost {
    scene_with_setup(quantum, 0)
}

fn scene_with_setup(quantum: u64, setup: u64) -> CoreHost {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut text =
        std::fs::read_to_string(root.join("content/scenarios/economy-empirical-mechanics.toml"))
            .unwrap()
            .replace("tick_millis = 900000", &format!("tick_millis = {quantum}"));
    if setup != 0 {
        text = text.replace(
            "[mechanics]",
            &format!("[mechanics]\ntrial_setup_millis = {setup}"),
        );
    }
    if setup == 1800 {
        text = text.replace("decision_period_millis = 900000", "decision_period_millis = 250\nfatigue_rate_period_millis = 100\nelapsed_fatigue = true");
        text.push_str(
            r#"
[fatigue.rules]
capacity = 50
baseline_gain = 1
work_gain = 2
travel_gain = 1
idle_recovery = 1
rest_recovery = 5
rest_at = 30
resume_at = 5
exhaustion_at = 45
exhaustion_damage = 1
"#,
        );
    }
    let path = std::env::temp_dir().join(format!(
        "legacy-empirical-{}-{quantum}-{setup}.toml",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    loaded.unwrap()
}

#[test]
fn elapsed_trial_checks_access_at_completion_and_keeps_its_deadline_on_reload() {
    let run = |workers, parts: &[u64], cancel, disassemble| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene_with_setup(1000, 1475);
                let mut player = Player::new(&mut host, 1).unwrap();
                let started = player.prepare_trial(TRIAL).unwrap();
                assert_eq!(started.outcome, MechanicalPreparationOutcome::Started);
                assert_eq!(started.finishes_at_millis, 1475);
                assert!(player.prepare_trial(TRIAL).is_err());
                assert_eq!(host.advance_continuous(402, &[]).unwrap().failure, None);
                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                assert!(host.snapshot().mechanics.unwrap().observations.is_empty());
                if cancel {
                    let ended = Player::new(&mut host, 1).unwrap().cancel_trial().unwrap();
                    assert_eq!(ended.outcome, MechanicalPreparationOutcome::Cancelled);
                    assert_eq!(ended.at_millis, 402);
                }
                if disassemble {
                    Player::new(&mut host, 1)
                        .unwrap()
                        .disassemble(TRIAL.apparatus)
                        .unwrap();
                }
                let mut experiments = Vec::new();
                let mut outcomes = Vec::new();
                for &part in parts {
                    let step = host.advance_continuous(part, &[]).unwrap();
                    assert_eq!(step.failure, None);
                    for event in step.events {
                        match event {
                            CoreRunEvent::MechanicalExperiments(rows) => experiments.extend(rows),
                            CoreRunEvent::MechanicalPreparation(rows) => outcomes.extend(rows),
                            _ => {}
                        }
                    }
                }
                if cancel {
                    assert!(outcomes.is_empty());
                } else {
                    assert_eq!(outcomes.len(), 1);
                    assert_eq!(outcomes[0].at_millis, 1475);
                    assert_eq!(
                        outcomes[0].outcome,
                        if disassemble {
                            MechanicalPreparationOutcome::Interrupted
                        } else {
                            MechanicalPreparationOutcome::Tested
                        }
                    );
                }
                assert_eq!(experiments.len(), usize::from(!disassemble && !cancel));
                if let Some(result) = experiments.first() {
                    assert_eq!(result.at_millis, Some(1475));
                    assert_eq!(result.outcome, game_mechanics::Outcome::Moved);
                }
                let snapshot = host.snapshot();
                assert!(snapshot.mechanics.as_ref().unwrap().preparations.is_empty());
                (snapshot, experiments, outcomes)
            })
    };
    assert_eq!(
        run(1, &[1120], false, false),
        run(6, &[63, 535, 475, 47], false, false)
    );
    run(4, &[1120], true, false);
    run(4, &[1120], false, true);
}

#[test]
fn autonomous_person_can_choose_preparation_or_do_something_else() {
    let open = scene_with_setup(1000, 501).snapshot();
    let run = |willing| {
        let mut initial = open.clone();
        initial.core.people[0].controlled = false;
        for policy in &mut initial.mechanics.as_mut().unwrap().policies {
            policy.willing = willing;
        }
        let mut host = CoreHost::resume(initial).unwrap();
        let first = host.advance_continuous(403, &[]).unwrap();
        assert_eq!(first.failure, None);
        assert!(
            !first
                .events
                .iter()
                .any(|event| matches!(event, CoreRunEvent::MechanicalExperiments(_)))
        );
        let pending = host.snapshot().mechanics.unwrap().preparations;
        assert_eq!(pending.len(), usize::from(willing));
        if willing {
            assert_eq!(pending[0].finishes_at_millis, 501);
        }
        let last = host.advance_continuous(101, &[]).unwrap();
        assert_eq!(last.failure, None);
        assert_eq!(
            last.events
                .iter()
                .any(|event| matches!(event, CoreRunEvent::MechanicalExperiments(_))),
            willing
        );
    };
    run(true);
    run(false);
}

#[test]
fn an_operator_can_change_their_mind_and_rest_during_setup() {
    let mut initial = scene_with_setup(1000, 1800).snapshot();
    initial.core.people[0].controlled = false;
    let profiles = std::sync::Arc::make_mut(
        initial
            .schedule
            .as_mut()
            .unwrap()
            .personal_choices
            .as_mut()
            .unwrap(),
    );
    profiles[0].preferences.push(
        serde_json::from_value(serde_json::json!({
            "domain": 21, "enabled": true, "bias": -4,
        }))
        .unwrap(),
    );
    let mut host = CoreHost::resume(initial).unwrap();
    let first = host.advance_continuous(125, &[]).unwrap();
    assert_eq!(first.failure, None);
    assert_eq!(host.snapshot().mechanics.unwrap().preparations.len(), 1);
    let review = host.advance_continuous(130, &[]).unwrap();
    assert_eq!(review.failure, None);
    assert!(review.events.iter().any(|event| matches!(event, CoreRunEvent::MechanicalPreparation(rows)
        if rows.iter().any(|row| row.at_millis == 250 && row.outcome == MechanicalPreparationOutcome::Cancelled))));
    let state = host.snapshot();
    assert!(state.fatigue.unwrap().fatigue.people[0].resting);
    let mechanics = state.mechanics.unwrap();
    assert!(mechanics.preparations.is_empty());
    assert!(mechanics.observations.is_empty());
}

#[test]
fn a_completed_chosen_reflection_concludes_only_from_observed_comparable_trials() {
    let run = |workers, quantum, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(quantum);
                let first = host.experiment_controlled_apparatus(TRIAL).unwrap();
                assert!(first.travel > 0);
                assert_eq!(host.advance_continuous(2000, &[]).unwrap().failure, None);
                let second = host
                    .experiment_controlled_apparatus(MechanicalExperiment {
                        load_force: 500,
                        ..TRIAL
                    })
                    .unwrap();
                assert_eq!(second.travel, 0);
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                assert!(
                    host.mechanical_comparisons_controlled(1)
                        .unwrap()
                        .is_empty()
                );

                assert!(Player::new(&mut host, 1).unwrap().start_pastime(1).unwrap());
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                assert!(Player::new(&mut host, 1).unwrap().stop_pastime().unwrap());
                assert_eq!(
                    host.snapshot().purpose.unwrap().owner.people[0].deprivation,
                    20
                );
                assert!(
                    host.mechanical_comparisons_controlled(1)
                        .unwrap()
                        .is_empty()
                );
                assert!(Player::new(&mut host, 1).unwrap().start_pastime(1).unwrap());

                let mut conclusions = Vec::new();
                for &chunk in chunks {
                    let advance = host.advance_continuous(chunk, &[]).unwrap();
                    assert_eq!(advance.failure, None);
                    conclusions.extend(
                        advance
                            .events
                            .into_iter()
                            .filter_map(|event| match event {
                                CoreRunEvent::MechanicalConclusions(rows) => Some(rows),
                                _ => None,
                            })
                            .flatten(),
                    );
                    host = CoreHost::resume(
                        serde_json::from_slice(&serde_json::to_vec(&host.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                }
                assert_eq!(
                    host.mechanical_comparisons_controlled(1).unwrap(),
                    vec![conclusions[0].evidence]
                );
                assert_eq!(
                    host.snapshot().purpose.unwrap().owner.people[0].deprivation,
                    14
                );
                conclusions
            })
    };
    let single = run(1, 900000, &[60001]);
    assert_eq!(single, run(6, 29009, &[733, 10117, 49151]));
    assert_eq!(single.len(), 1);
    let conclusion = single[0];
    assert_eq!((conclusion.person, conclusion.at_millis), (1, 64000));
    assert_eq!(
        (
            conclusion.evidence.largest_load_moved,
            conclusion.evidence.smallest_load_stalled
        ),
        (20, 500)
    );
    assert_eq!(
        (
            conclusion.evidence.first_evidence_millis,
            conclusion.evidence.latest_evidence_millis
        ),
        (0, 2000)
    );
}
