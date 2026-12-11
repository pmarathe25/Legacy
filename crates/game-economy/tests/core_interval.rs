use game_economy::core_interval::{CoreHost, CoreHostSnapshot, CoreInterval, CoreSnapshot};
use game_economy_person::{
    Person, Rules,
    travel::{Journey, Route, Travel},
};
use game_lot_diet::Effects;
use game_lot_runtime::{Runtime, Snapshot};
use game_lots::{Container, Lot, Place, State};
use game_production_model::{Amount, Good, Recipe, Start};

#[test]
fn work_deadline_uses_explicit_rate_period() {
    let mut state = fixture();
    state.travel = None;
    state.people[1].region = Some(1);
    state.nutrition = None;
    state.pending_food.clear();
    state.physical.tick_millis = 4000;
    state.physical.work_rate_period_millis = Some(4000);
    let mut core = CoreInterval::begin(state, &[(1, 2)]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert_eq!(deadline.after_millis, 2000);
    assert!(deadline.work);
    assert_eq!(core.progress(500).unwrap(), 500);
    let saved = serde_json::to_string(&core.snapshot()).unwrap();
    let resumed = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(resumed.next_deadline(None).unwrap().after_millis, 1500);
}

#[test]
fn travel_deadline_uses_explicit_elapsed_duration() {
    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.travel.as_mut().unwrap().travel_unit_millis = Some(500);
    let mut core = CoreInterval::begin(state, &[]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert_eq!(deadline.after_millis, 500);
    assert!(deadline.arrival);
    assert_eq!(core.progress(250).unwrap(), 250);
    let saved = serde_json::to_string(&core.snapshot()).unwrap();
    let resumed = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(resumed.next_deadline(None).unwrap().after_millis, 250);
}

#[test]
fn elapsed_illness_stops_work_at_the_fatal_deadline_and_records_recovery() {
    use game_economy::core_interval::{CoreRunEvent, IncapacityCause};

    let run = |quantum, workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut core = fixture();
            core.physical.tick_millis = quantum;
            core.physical.work_rate_period_millis = Some(1000);
            core.travel = None;
            core.nutrition = None;
            core.pending_food.clear();
            core.rules.hunger_per_tick = 0;
            core.rules.starvation_damage = 0;
            core.people[0].health = 3;
            core.people[1].health = 100;
            core.people[1].region = Some(1);
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core": core,
                "health": {"owner": {"time_unit_millis": 100,
                    "strains": [{"id":1,"name":"fever","incubation":1,"infectious_ticks":4,
                        "immunity_ticks":2,"damage_per_tick":2,"transmission_per_million":0}],
                    "cases": [{"person":1,"strain":1,"infected_at":0},{"person":2,"strain":1,"infected_at":0}]
                }}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            host.enable_schedule(1000,1).unwrap();
            if quantum > 200 {
                let first = host.next_deadline(None).unwrap();
                assert!(first.disease);
                assert_eq!(first.after_millis, 200);
            }
            for step in [17, 31, 151] {
                assert_eq!(host.advance_continuous(step, &[]).unwrap().failure, None);
            }
            assert_eq!(host.snapshot().core.people[0].health, 3);
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot().core.people[0].health, 1);
            let mid = serde_json::to_string(&host.snapshot()).unwrap();
            let mut host = CoreHost::resume(serde_json::from_str(&mid).unwrap()).unwrap();
            let fatal = host.advance_continuous(100, &[]).unwrap();
            assert_eq!(fatal.failure, None);
            assert!(fatal.events.iter().any(|event| matches!(event,
                CoreRunEvent::Incapacitations {at_millis:300, people} if people[0].person == 1
                    && people[0].died && people[0].cause == IncapacityCause::Illness)));
            let stopped = host.snapshot();
            assert_eq!(stopped.core.people[0].health, 0);
            assert_eq!(stopped.core.physical.work[0].progress_remainder, 300);
            let recovery = host.advance_continuous(200, &[]).unwrap();
            assert_eq!(recovery.failure, None);
            assert!(recovery.events.iter().any(|event| matches!(event,
                CoreRunEvent::Disease(events) if events.iter().any(|event| event.person == 2 && event.at_millis == Some(500) && event.kind == game_disease::EventKind::Recovered))));
            let immune = host.snapshot();
            assert_eq!(immune.core.people[1].health, 92);
            let cases = immune.health.unwrap().owner.cases;
            assert_eq!(cases.len(), 1);
            assert_eq!(cases[0].person, 2);
            assert_eq!(host.advance_continuous(200, &[]).unwrap().failure, None);
            assert!(host.snapshot().health.unwrap().owner.cases.is_empty());
            stopped.core.physical.work[0].progress_remainder
        })
    };
    assert_eq!(run(1000, 1), run(180, 4));
}

#[test]
fn fatal_starvation_stops_work_at_its_elapsed_deadline_and_resumes() {
    use game_economy::core_interval::{CoreRunEvent, IncapacityCause};

    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    state.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 4,
        per_millis: 1000,
    });
    state.people[0].health = 2;
    state.people[0].hunger = state.rules.starvation_threshold;
    let opening: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core": state.clone()})).unwrap();
    let mut host = CoreHost::begin(opening, &[(1, 1)]).unwrap();
    host.enable_schedule(1000, 1).unwrap();
    let fatal = host.advance_continuous(500, &[]).unwrap();
    assert_eq!(fatal.failure, None);
    assert!(fatal.events.iter().any(|event| matches!(event,
        CoreRunEvent::Incapacitations {at_millis:500, people} if people[0].person == 1
            && people[0].died && people[0].cause == IncapacityCause::Starvation)));
    let mut core = CoreInterval::begin(state, &[(1, 1)]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert_eq!(deadline.after_millis, 500);
    assert!(deadline.death);
    assert_eq!(core.progress(1000).unwrap(), 500);
    let snapshot = core.snapshot();
    assert_eq!(snapshot.people[0].health, 0);
    assert!(
        snapshot
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates
            .is_empty()
    );
    assert_eq!(snapshot.physical.work[0].progress_remainder, 500);
    let saved = serde_json::to_string(&snapshot).unwrap();
    let mut resumed = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(resumed.progress(500).unwrap(), 500);
    assert_eq!(resumed.snapshot().physical.work[0].progress_remainder, 500);
}

#[test]
fn elapsed_recovery_restores_travel_capability_without_advancing_early() {
    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.people[1].health = 0;
    state.people[1].hunger = 0;
    state.people[1].immortal = Some(game_economy_person::Immortal {
        recovery_per_tick: 0,
        recovery_rate: Some(game_economy_person::RecoveryRate {
            units: 4,
            per_millis: 1000,
        }),
        recovery_remainder: 0,
    });
    let mut core = CoreInterval::begin(state, &[]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert!(deadline.recovery);
    assert_eq!(deadline.after_millis, 250);
    assert_eq!(core.progress(1000).unwrap(), 250);
    let snapshot = core.snapshot();
    assert_eq!(snapshot.people[1].health, 1);
    assert_eq!(
        snapshot.travel.as_ref().unwrap().journeys[0].progress_millis,
        0
    );
    let saved = serde_json::to_string(&snapshot).unwrap();
    let mut resumed = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(resumed.progress(250).unwrap(), 250);
    let snapshot = resumed.snapshot();
    assert_eq!(snapshot.people[1].health, 2);
    assert_eq!(snapshot.travel.unwrap().journeys[0].progress_millis, 250);
}

#[test]
fn recovery_and_travel_match_across_physical_subdivisions() {
    fn run(quantum: u64, workers: usize) -> (u32, u64, u64) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = fixture();
                state.nutrition = None;
                state.pending_food.clear();
                state.rules.hunger_per_tick = 0;
                state.rules.starvation_damage = 0;
                state.physical.tick_millis = quantum;
                state.travel.as_mut().unwrap().travel_unit_millis = Some(1000);
                state.people[1].health = 0;
                state.people[1].hunger = 0;
                state.people[1].immortal = Some(game_economy_person::Immortal {
                    recovery_per_tick: 0,
                    recovery_rate: Some(game_economy_person::RecoveryRate {
                        units: 4,
                        per_millis: 1000,
                    }),
                    recovery_remainder: 0,
                });
                let mut core = CoreInterval::begin(state, &[]).unwrap();
                let mut elapsed = 0;
                while elapsed < 500 {
                    let advanced = core.progress(500 - elapsed).unwrap();
                    assert!(advanced > 0);
                    elapsed += advanced;
                    if core.elapsed_millis() == Some(quantum) && elapsed < 500 {
                        core.settle().unwrap();
                        core = CoreInterval::begin(core.snapshot(), &[]).unwrap();
                    }
                }
                let snapshot = core.snapshot();
                (
                    snapshot.people[1].health,
                    snapshot.people[1]
                        .immortal
                        .as_ref()
                        .unwrap()
                        .recovery_remainder,
                    snapshot.travel.unwrap().journeys[0].progress_millis,
                )
            })
    }
    assert_eq!(run(1000, 1), (2, 0, 250));
    assert_eq!(run(100, 4), run(1000, 1));
}

#[test]
fn elapsed_recovery_restores_the_capability_to_continue_chosen_work() {
    use game_economy::core_interval::PersonalStrike;
    let mut state = fixture();
    state.people[0].health = 1;
    state.people[0].hunger = 0;
    state.people[0].immortal = Some(game_economy_person::Immortal {
        recovery_per_tick: 0,
        recovery_rate: Some(game_economy_person::RecoveryRate {
            units: 4,
            per_millis: 1000,
        }),
        recovery_remainder: 0,
    });
    state.people[1].region = Some(1);
    state.travel = None;
    state.nutrition = None;
    state.pending_food.clear();
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core": state, "personal_conflict": {"capabilities": [{"person": 2, "max_force": 1}]}
    }))
    .unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.strike_people(
        &[PersonalStrike {
            actor: 2,
            target: 1,
            force: 1,
        }],
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(host.snapshot().core.people[0].health, 0);
    assert_eq!(host.progress(1000).unwrap(), 250);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.core.people[0].health, 1);
    assert_eq!(snapshot.core.physical.work[0].progress_remainder, 0);
    let mut resumed = CoreHost::resume(snapshot).unwrap();
    assert_eq!(resumed.progress(250).unwrap(), 250);
    assert_eq!(
        resumed.snapshot().core.physical.work[0].progress_remainder,
        250
    );
}

#[test]
fn fatal_starvation_survives_resume_with_family_and_no_conflict_owner() {
    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    state.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 2,
        per_millis: 1000,
    });
    state.people[0].health = 1;
    state.people[0].hunger = state.rules.starvation_threshold;
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core": state,
        "family": {
            "rules": {"adult_age":2,"min_work_age":2,"fertile_until":10,"gestation":1,
                "birth_spacing":1,"lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                "mutation_per_million":0,"mutation_step":0},
            "members": [
                {"id":1,"age":3,"genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                {"id":2,"age":3,"genome":{"sex":"Female","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
            ],"next_id":3
        }
    })).unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.progress(1000).unwrap(), 500);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.pending_vital_deaths, vec![1]);
    assert!(snapshot.personal_conflict.is_none());
    let saved = serde_json::to_string(&snapshot).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(host.progress(500).unwrap(), 500);
    host.settle().unwrap();
    let snapshot = host.snapshot();
    assert!(snapshot.pending_vital_deaths.is_empty());
    assert!(!snapshot.family.unwrap().members[0].alive);
}

#[test]
fn elapsed_mortality_and_purpose_damage_interrupt_work_across_quanta() {
    use game_economy::core_interval::{CoreRunEvent, Incapacitation, IncapacityCause};

    fn run(
        quantum: u64,
        chunk: u64,
        workers: usize,
        natural: bool,
    ) -> Vec<(u128, Vec<Incapacitation>)> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = fixture();
                state.nutrition = None;
                state.pending_food.clear();
                state.travel = None;
                state.people[1].region = Some(2);
                state.people[0].willing_to_work = true;
                state.rules.hunger_per_tick = 0;
                state.rules.starvation_damage = 0;
                state.physical.tick_millis = quantum;
                state.physical.work_rate_period_millis = Some(1000);
                let mut scenario = serde_json::json!({
                    "core": state,
                    "family": {
                        "elapsed_lifetimes": {"unit_millis":200},
                        "rules": {"adult_age":2,"min_work_age":2,"fertile_until":10,"gestation":1,
                            "birth_spacing":1,"lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                            "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                            "mutation_per_million":0,"mutation_step":0},
                        "members": [
                            {"id":1,"age":9,"genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                            {"id":2,"age":3,"genome":{"sex":"Female","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
                        ],"next_id":3
                    }
                });
                if !natural {
                    scenario["family"]["elapsed_lifetimes"] = serde_json::Value::Null;
                    scenario["family"]["members"][0]["age"] = serde_json::json!(3);
                    scenario["purpose"] = serde_json::json!({"owner": {
                        "rules": {"max":20, "elapsed_period_millis":200, "per_tick":1,
                            "blocked_increase":0, "completion_relief":0, "damage_threshold":10,
                            "damage":100},
                        "people": [{"person":1,"deprivation":8}]
                    }});
                }
                let snapshot: CoreHostSnapshot = serde_json::from_value(scenario).unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                let mut history = Vec::new();
                let mut elapsed = 0;
                for end in [399, 400, 1000] {
                    while elapsed < end {
                        let result = host.advance_continuous(chunk.min(end - elapsed), &[]).unwrap();
                        assert_eq!(result.failure, None);
                        assert!(result.elapsed_millis > 0);
                        elapsed += result.elapsed_millis;
                        history.extend(result.events.into_iter().filter_map(|event| match event {
                            CoreRunEvent::Incapacitations {at_millis, people} => Some((at_millis, people)),
                            _ => None,
                        }));
                    }
                    let saved = host.snapshot();
                    match end {
                        399 => {
                            assert_eq!(saved.core.people[0].health, 100);
                            let deadline = host.next_deadline(None).unwrap();
                            assert_eq!(deadline.death, natural);
                            assert_eq!(deadline.purpose, !natural);
                            assert_eq!(deadline.after_millis, 1);
                            if let Some(purpose) = saved.purpose.as_ref() {
                                assert_eq!(purpose.owner.people[0].deprivation, 9);
                            }
                        }
                        400 => {
                            assert_eq!(saved.core.people[0].health, 0);
                            assert_eq!(saved.pending_vital_deaths, vec![1]);
                            assert_eq!(saved.core.physical.work[0].progress_remainder, 400);
                        }
                        1000 => {
                            assert_eq!(saved.family.as_ref().unwrap().totals.deaths, 1);
                            assert!(saved.pending_vital_deaths.is_empty());
                            assert_eq!(saved.core.people[1].health, 100);
                        }
                        _ => unreachable!(),
                    }
                    host = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap()).unwrap();
                }
                history
            })
    }

    for natural in [false, true] {
        let expected = vec![(
            400,
            vec![Incapacitation {
                person: 1,
                died: true,
                natural_mortality: natural,
                cause: if natural {
                    IncapacityCause::NaturalMortality
                } else {
                    IncapacityCause::Deprivation
                },
            }],
        )];
        assert_eq!(run(1000, 1000, 1, natural), expected);
        assert_eq!(run(180, 37, 4, natural), expected);
    }
}

#[test]
fn elapsed_growth_changes_work_capability_inside_the_physical_interval() {
    let run = |quantum, workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut state = fixture();
            state.nutrition = None;
            state.pending_food.clear();
            state.travel = None;
            state.people[1].region = Some(2);
            state.rules.hunger_per_tick = 0;
            state.rules.starvation_damage = 0;
            state.physical.tick_millis = quantum;
            state.physical.work_rate_period_millis = Some(1000);
            let stock = Place::Stock {region: 2, good: 1};
            let opening = state.physical.custody.containers.iter_mut().find(|row| row.place == stock).unwrap();
            *opening = Container::new(stock, 10, vec![Lot {
                batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None,
            }]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core": state,
                "work_capabilities": {"growth":[{"age":0,"strength":0},{"age":2,"strength":20}],
                    "vigor_base":1000,"vigor_weight":0,"default_strength":20},
                "family": {
                    "elapsed_lifetimes": {"unit_millis":200},
                    "rules": {"adult_age":2,"min_work_age":2,"fertile_until":10,"gestation":1,
                        "birth_spacing":1,"lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                        "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                        "mutation_per_million":0,"mutation_step":0},
                    "members": [
                        {"id":1,"age":3,"genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                        {"id":2,"age":1,"genome":{"sex":"Female","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
                    ],"next_id":3
                }
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            assert_eq!(host.advance_continuous(199, &[]).unwrap().failure, None);
            let request = [(Start {id:2, worker:2, region:2, recipe:1, units:1}, 1)];
            assert_eq!(host.start_chosen_work(&request).unwrap(), [(2, false)]);
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(host.start_chosen_work(&request).unwrap(), [(2, true)]);
            assert_eq!(host.snapshot().family.unwrap().members[1].age, 1);
        })
    };
    run(1000, 1);
    run(180, 4);
}

#[test]
fn elapsed_delivery_joins_a_maternal_journey_and_loses_to_fatal_harm() {
    use game_economy::core_interval::CoreRunEvent;

    let run = |quantum, workers, maternal_death| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut core = fixture();
            core.physical.tick_millis = quantum;
            core.nutrition = None;
            core.pending_food.clear();
            core.rules.hunger_per_tick = 0;
            core.rules.hunger_rate = Some(game_economy_person::HungerRate {units:1, per_millis:1000});
            core.rules.starvation_damage = 0;
            core.travel.as_mut().unwrap().travel_unit_millis = Some(1000);
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":core, "fatigue":timed_fatigue(),
                "family": {
                    "elapsed_lifetimes":{"unit_millis":200,"elapsed_gestation":true},
                    "rules":{"adult_age":2,"min_work_age":2,"fertile_until":10,"gestation":2,
                        "birth_spacing":3,"lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                        "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                        "mutation_per_million":0,"mutation_step":0,"enroll_births":true},
                    "members":[
                        {"id":1,"age":3,"genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                        {"id":2,"age":if maternal_death {9} else {3},"pregnancy":{"father":1,"due":2},
                            "genome":{"sex":"Female","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
                    ],"next_id":3
                },
                "purpose":{"owner":{"rules":{"max":10,"per_tick":0,"blocked_increase":0,
                    "completion_relief":0,"damage_threshold":10,"damage":0},"people":[]}}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            host.enable_schedule(1000,1).unwrap();
            assert_eq!(host.advance_continuous(399,&[]).unwrap().failure,None);
            let before = host.snapshot();
            assert_eq!(before.core.people.len(),2);
            assert_eq!(before.family.as_ref().unwrap().members[1].pregnancy.as_ref().unwrap().due_at_millis, Some(400));
            let deadline = host.next_deadline(None).unwrap();
            assert!(deadline.delivery);
            assert_eq!(deadline.after_millis,1);
            let save = serde_json::to_string(&before).unwrap();
            let mut host = CoreHost::resume(serde_json::from_str(&save).unwrap()).unwrap();
            let first = host.advance_continuous(1,&[]).unwrap();
            assert_eq!(first.failure,None);
            let delivered: Vec<_> = first.events.into_iter().filter_map(|event| match event {
                CoreRunEvent::FamilyTransitions {at_millis,events} => Some((at_millis,events)),
                _ => None,
            }).collect();
            assert_eq!(delivered.len(),1);
            assert_eq!(delivered[0].0,400);
            assert_eq!(delivered[0].1.len(),1);
            let snapshot = host.snapshot();
            let owner = snapshot.family.as_ref().unwrap();
            assert!(owner.members[1].pregnancy.is_none());
            if maternal_death {
                assert_eq!(snapshot.core.people.len(),2);
                assert_eq!(owner.totals.pregnancy_losses,1);
                assert_eq!(delivered[0].1[0].kind,"pregnancy_loss");
            } else {
                assert_eq!(snapshot.core.people[2].health,50);
                assert_eq!(snapshot.core.people[2].region,None);
                assert_eq!(owner.members[2].parents.as_slice(),[2,1]);
                assert_eq!(delivered[0].1[0].kind,"birth");
                assert_eq!(snapshot.purpose.as_ref().unwrap().owner.people[0].person,3);
                assert!(snapshot.core.physical.custody.containers.iter().any(|holder| holder.place == Place::Person(3)));
                let journeys = &snapshot.core.travel.as_ref().unwrap().journeys;
                assert_eq!(journeys[0].progress_millis,journeys[1].progress_millis);
                assert_eq!(journeys[1].person,3);
            }
            let save = serde_json::to_string(&snapshot).unwrap();
            let mut host = CoreHost::resume(serde_json::from_str(&save).unwrap()).unwrap();
            let later = host.advance_continuous(50,&[]).unwrap();
            assert_eq!(later.failure,None);
            assert!(!later.events.iter().any(|event| matches!(event, CoreRunEvent::FamilyTransitions {..})));
            if !maternal_death {
                assert_eq!(host.snapshot().core.people[2].hunger_remainder,50);
            }
        })
    };
    for maternal_death in [false, true] {
        run(1000, 1, maternal_death);
        run(180, 4, maternal_death);
    }
}

#[test]
fn inherited_mate_desire_controls_conception_on_an_elapsed_opportunity() {
    use game_economy::core_interval::CoreRunEvent;

    let run = |quantum, workers, allele, initiator| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut core = fixture();
            core.physical.tick_millis = quantum;
            core.travel = None;
            core.people[1].region = Some(1);
            core.nutrition = None;
            core.pending_food.clear();
            core.rules.hunger_per_tick = 0;
            core.rules.starvation_damage = 0;
            let profile = |desire, genetic_weight| serde_json::json!({
                "desire":desire,"genetic_weight":genetic_weight,"affinity_weight":0,
                "attraction_weight":0,"hunger_weight":0,"dependent_weight":0,
            });
            let inclination = |id| if id == initiator { profile(500, 500) } else { profile(0, 0) };
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":core,
                "family": {
                    "elapsed_lifetimes":{"unit_millis":200,"elapsed_gestation":true,"conception_period_millis":200},
                    "rules":{"adult_age":2,"fertile_until":10,"gestation":2,"birth_spacing":3,
                        "lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                        "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                        "mutation_per_million":0,"mutation_step":0,"subjective_mating":true},
                    "members":[
                        {"id":1,"age":3,"mate_preference":inclination(1),
                            "genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]],"mate_desire":[allele,allele]}},
                        {"id":2,"age":3,"mate_preference":inclination(2),
                            "genome":{"sex":"Female","alleles":[[1000,1000],[100,100],[100,100],[100,100]],"mate_desire":[allele,allele]}}
                    ],"next_id":3
                }
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            host.enable_schedule(1000,1).unwrap();
            for step in [17, 31, 151] {
                assert_eq!(host.advance_continuous(step,&[]).unwrap().failure,None);
            }
            let deadline = host.next_deadline(None).unwrap();
            assert!(deadline.conception);
            assert_eq!(deadline.after_millis,1);
            let due_run = host.advance_continuous(1,&[]).unwrap();
            assert_eq!(due_run.failure,None);
            let events: Vec<_> = due_run.events.iter().filter_map(|event| match event {
                CoreRunEvent::FamilyTransitions {at_millis, events} => Some((*at_millis, events)),
                _ => None,
            }).collect();
            let saved = host.snapshot();
            let family = saved.family.as_ref().unwrap();
            assert!(family.members.iter().all(|member| member.partner.is_none()));
            if allele == 1000 {
                assert_eq!(events.len(),1);
                assert_eq!(events[0].0,200);
                assert_eq!(events[0].1[0].kind,"conception");
                let pregnancy = family.members[1].pregnancy.unwrap();
                assert_eq!(pregnancy.father,1);
                assert_eq!(pregnancy.due_at_millis,Some(600));
            } else {
                assert!(events.is_empty());
                assert!(family.members[1].pregnancy.is_none());
            }
            let json = serde_json::to_string(&saved).unwrap();
            let mut host = CoreHost::resume(serde_json::from_str(&json).unwrap()).unwrap();
            let later = host.advance_continuous(199,&[]).unwrap();
            assert_eq!(later.failure,None);
            assert!(!later.events.iter().any(|event| matches!(event, CoreRunEvent::FamilyTransitions {..})));
        })
    };
    for allele in [0, 1000] {
        for initiator in [1, 2] {
            run(1000, 1, allele, initiator);
            run(280, 4, allele, initiator);
        }
    }
}

#[test]
fn partnership_choices_and_separation_use_elapsed_opportunities_even_without_conception() {
    use game_economy::core_interval::CoreRunEvent;

    let run = |quantum, workers| rayon::ThreadPoolBuilder::new()
        .num_threads(workers).build().unwrap().install(|| {
            let mut core = fixture();
            core.physical.tick_millis = quantum;
            core.travel = None;
            core.people[1].region = Some(1);
            core.nutrition = None;
            core.pending_food.clear();
            core.rules.hunger_per_tick = 0;
            core.rules.starvation_damage = 0;
            let profile = serde_json::json!({
                "desire":1000,"genetic_weight":0,"affinity_weight":0,
                "attraction_weight":0,"hunger_weight":0,"dependent_weight":0,
            });
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":core,
                "family": {
                    "elapsed_lifetimes":{"unit_millis":200,"elapsed_gestation":true,
                        "conception_period_millis":200,"review_partnerships":true},
                    "rules":{"adult_age":2,"fertile_until":10,"gestation":2,"birth_spacing":3,
                        "lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                        "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                        "mutation_per_million":0,"mutation_step":0,"subjective_mating":true},
                    "members":[
                        {"id":1,"age":3,"mate_preference":profile,
                            "genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                        {"id":2,"age":3,"mate_preference":profile,
                            "genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
                    ],"next_id":3
                }
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let observations = |run: game_economy::core_interval::CoreRun| {
                assert_eq!(run.failure, None);
                run.events.into_iter().filter_map(|event| match event {
                    CoreRunEvent::FamilyTransitions { at_millis, events } => Some((at_millis, events)),
                    _ => None,
                }).flat_map(|(at, events)| events.into_iter().map(move |row| (at, row.kind))).collect::<Vec<_>>()
            };
            assert!(observations(host.advance_continuous(199, &[]).unwrap()).is_empty());
            assert!(host.snapshot().family.unwrap().members[0].partner.is_none());
            let formed = observations(host.advance_continuous(1, &[]).unwrap());
            let mut saved = host.snapshot();
            let family = saved.family.as_mut().unwrap();
            assert_eq!(family.members[0].partner, Some(2));
            assert_eq!(family.totals.partnerships, 1);
            family.members[0].mate_preference.as_mut().unwrap().minimum = 1;
            let mut host = CoreHost::resume(serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap()).unwrap();
            assert!(observations(host.advance_continuous(199, &[]).unwrap()).is_empty());
            let separated = observations(host.advance_continuous(1, &[]).unwrap());
            assert!(host.snapshot().family.unwrap().members[0].partner.is_none());
            (formed, separated)
        });
    let exact = run(1000, 1);
    assert_eq!(exact, run(37, 6));
    assert_eq!(exact.0, [(200, "partnership".into())]);
    assert_eq!(exact.1, [(400, "separation".into())]);
}

#[test]
fn fatal_starvation_wins_an_arrival_tie_and_places_the_body_at_the_source() {
    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    state.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 2,
        per_millis: 1000,
    });
    state.people[1].health = 1;
    state.people[1].hunger = state.rules.starvation_threshold;
    state.travel.as_mut().unwrap().travel_unit_millis = Some(500);
    let mut core = CoreInterval::begin(state, &[]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert!(deadline.arrival && deadline.death);
    assert_eq!(core.progress(500).unwrap(), 500);
    assert!(core.publish_arrivals().unwrap().is_none());
    assert_eq!(core.progress(500).unwrap(), 500);
    core.settle().unwrap();
    let snapshot = core.snapshot();
    assert_eq!(snapshot.people[1].health, 0);
    assert_eq!(snapshot.people[1].region, Some(1));
    assert!(snapshot.travel.unwrap().journeys.is_empty());
}

#[test]
fn fatal_starvation_at_a_boundary_does_not_interrupt_completed_work() {
    let mut state = fixture();
    state.nutrition = None;
    state.pending_food.clear();
    state.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    state.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 1,
        per_millis: 1000,
    });
    state.people[0].health = 1;
    state.people[0].hunger = state.rules.starvation_threshold;
    let mut core = CoreInterval::begin(state, &[(1, 1)]).unwrap();
    let deadline = core.next_deadline(None).unwrap();
    assert!(deadline.quantum && deadline.work && deadline.death);
    assert_eq!(core.progress(1000).unwrap(), 1000);
    assert_eq!(core.snapshot().people[0].health, 0);
    let snapshot = core.snapshot();
    let mut resumed = CoreInterval::resume(snapshot).unwrap();
    assert_eq!(resumed.settle().unwrap().finished, vec![1]);
}

#[test]
fn a_fatal_strike_pauses_a_workers_physical_progress_and_survives_reload() {
    use game_economy::core_interval::PersonalStrike;
    for with_family in [false, true] {
        let mut results = Vec::new();
        for workers in [1, 4] {
            results.push(rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        initial.travel = None;
        initial.nutrition = None;
        initial.pending_food.clear();
        let mut snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core": initial, "personal_conflict": {"capabilities": [{"person": 2, "max_force": 100}]}
    }))
    .unwrap();
        if with_family {
            snapshot.family = Some(serde_json::from_value(serde_json::json!({
            "rules": {"adult_age":2,"min_work_age":2,"fertile_until":10,"gestation":1,
                "birth_spacing":1,"lifespan_min":11,"lifespan_max":11,"conception_one_in":1,
                "minimum_health":1,"maximum_hunger":100,"newborn_health":50,
                "mutation_per_million":0,"mutation_step":0},
            "members": [
                {"id":1,"age":3,"genome":{"sex":"Male","alleles":[[100,100],[100,100],[100,100],[100,100]]}},
                {"id":2,"age":3,"genome":{"sex":"Female","alleles":[[100,100],[100,100],[100,100],[100,100]]}}
            ],"next_id":3
        })).unwrap());
        }
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        let opening = host.snapshot();
        assert!(
            host.strike_people(
                &[PersonalStrike {
                    actor: 2,
                    target: 1,
                    force: 101
                }],
                &[],
                &[]
            )
            .is_err()
        );
        assert_eq!(opening, host.snapshot());
        let harm = host
            .strike_people(
                &[PersonalStrike {
                    actor: 2,
                    target: 1,
                    force: 100,
                }],
                &[],
                &[],
            )
            .unwrap();
        assert_eq!(harm[0].after, 0);
        let state = host.snapshot();
        assert!(
            state
                .core
                .physical
                .work_interval
                .as_ref()
                .unwrap()
                .rates
                .is_empty()
        );
        assert_eq!(state.paused_work_rates, vec![(1, 1)]);
        assert_eq!(
            state.personal_conflict.as_ref().unwrap().pending_deaths,
            if with_family { vec![1] } else { vec![] }
        );
        if with_family {
            let mut invalid = state.clone();
            invalid
                .personal_conflict
                .as_mut()
                .unwrap()
                .pending_deaths
                .clear();
            assert!(CoreHost::resume(invalid).is_err());
            let mut invalid = state.clone();
            invalid
                .personal_conflict
                .as_mut()
                .unwrap()
                .pending_deaths
                .push(2);
            assert!(CoreHost::resume(invalid).is_err());
        }
        let remaining = state.core.physical.work[0].job.remaining;
        let mut restored = CoreHost::resume(
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(restored.progress(100).unwrap(), 100);
        assert_eq!(
            restored.snapshot().core.physical.work[0].job.remaining,
            remaining
        );
        assert_eq!(restored.progress(900).unwrap(), 900);
        let events = restored.settle().unwrap();
        assert!(events.interrupted.contains(&1));
        let state = restored.snapshot();
        assert!(state.paused_work_rates.is_empty());
        assert!(
            state
                .personal_conflict
                .as_ref()
                .unwrap()
                .pending_deaths
                .is_empty()
        );
        if with_family {
            assert!(!state.family.as_ref().unwrap().members[0].alive);
        }
        assert_ne!(
            state.core.physical.work[0].phase,
            game_lot_runtime::Phase::Working
        );
        state
            }));
        }
        assert_eq!(results[0], results[1]);
    }
}

fn fixture() -> CoreSnapshot {
    let container = |region, good, quantity| {
        Container::new(
            Place::Stock { region, good },
            10,
            if quantity == 0 {
                vec![]
            } else {
                vec![Lot {
                    batch: None,
                    item: None,
                    good,
                    quantity,
                    freshness: Default::default(),
                    expires_at: None,
                }]
            },
        )
        .unwrap()
    };
    let mut runtime = Runtime::compile(Snapshot {
        custody: State {
            next_batch: None,
            expiry_millis: None,
            footprints: Default::default(),
            storage_climate: None,
            tick: 0,
            revision: 0,
            containers: vec![
                container(1, 1, 2),
                container(1, 2, 0),
                container(2, 1, 0),
                container(2, 2, 0),
            ],
        },
        goods: vec![
            Good {
                maturation: None,
                id: 1,
                name: "input".into(),
                food: None,
            },
            Good {
                maturation: None,
                id: 2,
                name: "output".into(),
                food: None,
            },
        ],
        recipes: vec![Recipe {
            id: 1,
            name: "work".into(),
            ticks: 1,
            inputs: vec![Amount {
                good: 1,
                quantity: 2,
            }],
            outputs: vec![Amount {
                good: 2,
                quantity: 1,
            }],
        }],
        tick_millis: 1000,
        work_rate_period_millis: None,
        work: vec![],
        region_ids: None,
        catalog_manifest: None,
        work_interval: None,
    })
    .unwrap();
    runtime
        .start(
            &[Start {
                id: 1,
                worker: 1,
                region: 1,
                recipe: 1,
                units: 1,
            }],
            7,
        )
        .unwrap();
    let person = |id, region| Person {
        id,
        region,
        health: 100,
        hunger: 2,
        hunger_remainder: 0,
        starvation_remainder: 0,
        immortal: None,
        willing_to_work: false,
        seek_meals: false,
        controlled: false,
    };
    CoreSnapshot {
        seed: 7,
        digestion: None,
        boundary_millis: None,
        physical: runtime.snapshot(),
        people: vec![person(1, Some(1)), person(2, None)],
        rules: Rules {
            hunger_per_tick: 1,
            hunger_rate: None,
            meal_threshold: 1,
            starvation_threshold: 3,
            starvation_damage: 4,
            starvation_rate: None,
            max_health: 100,
            carrying_capacity: 10,
            max_work_hunger: 10,
        },
        travel: Some(Travel {
            travel_unit_millis: None,
            pace: None,
            routes: vec![Route {
                source: 1,
                destination: 2,
                ticks: 1,
            }],
            journeys: vec![Journey {
                paced_unit_millis: None,
                person: 2,
                source: 1,
                destination: 2,
                remaining: 1,
                progress_millis: 0,
                pending_arrival: false,
                paused: false,
            }],
            ..Default::default()
        }),
        nutrition: Some(game_nutrition::Nutrition {
            rules: game_nutrition::Rules {
                interval: 1,
                interval_millis: None,
                health_effect_delay_millis: None,
                capacity: [10; 6],
                initial: [2; 6],
                metabolism: [1; 6],
                minimum: [0; 6],
                deficiency_damage: 0,
                scalar_meal: [0; 6],
                named: Default::default(),
            },
            people: vec![
                game_nutrition::Person {
                    person: 1,
                    reserves: [2; 6],
                    named: Vec::new(),
                },
                game_nutrition::Person {
                    person: 2,
                    reserves: [2; 6],
                    named: Vec::new(),
                },
            ],
        }),
        pending_food: vec![game_production_model::FoodEffect {
            at_millis: None,
            person: 2,
            at: 1,
            health: 1,
            nutrients: [1; 6],
            nutrient_source: None,
        }],
    }
}

#[test]
fn explicit_hunger_rate_is_independent_of_boundary_and_advance_subdivision() {
    use game_economy::core_interval::HungerRate;
    fn run(quantum: u64, chunk: u64, workers: usize) -> (u32, u64, u64) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = fixture();
                state.physical.tick_millis = quantum;
                state.travel = None;
                state.people[1].region = Some(1);
                state.nutrition = None;
                state.pending_food.clear();
                state.rules.starvation_threshold = 100;
                state.rules.starvation_damage = 0;
                state.rules.hunger_per_tick = 99;
                state.rules.hunger_rate = Some(HungerRate {
                    units: 3,
                    per_millis: 3_600_000,
                });
                let mut elapsed = 0;
                let mut threshold = None;
                while elapsed < 3_600_000 {
                    let mut core = CoreInterval::begin(state, &[]).unwrap();
                    assert_eq!(core.simulated_millis(), u128::from(elapsed));
                    let mut within = 0;
                    while within < quantum {
                        let deadline = core.next_deadline(Some(3)).unwrap();
                        if threshold.is_none() && deadline.hunger {
                            threshold = Some(elapsed + deadline.after_millis);
                        }
                        let advance = chunk.min(quantum - within);
                        assert_eq!(core.progress(advance).unwrap(), advance);
                        elapsed += advance;
                        within += advance;
                        assert_eq!(core.simulated_millis(), u128::from(elapsed));
                        if within < quantum && within == chunk {
                            let saved = serde_json::to_string(&core.snapshot()).unwrap();
                            core = CoreInterval::resume(serde_json::from_str(&saved).unwrap())
                                .unwrap();
                        }
                    }
                    core.settle().unwrap();
                    state = core.snapshot();
                    assert_eq!(state.boundary_millis, Some(u128::from(elapsed)));
                }
                (
                    state.people[0].hunger,
                    state.people[0].hunger_remainder,
                    threshold.unwrap(),
                )
            })
    }
    let expected = (5, 0, 1_200_000);
    assert_eq!(run(3_600_000, 3_600_000, 1), expected);
    assert_eq!(run(60_000, 17_000, 1), expected);
    assert_eq!(run(60_000, 31_000, 4), expected);
    let mut invalid = fixture();
    invalid.rules.hunger_rate = Some(HungerRate {
        units: 1,
        per_millis: 0,
    });
    assert!(CoreInterval::begin(invalid, &[]).is_err());
}

#[test]
fn saved_absolute_time_does_not_change_when_the_next_quantum_changes() {
    let mut state = fixture();
    state.physical.tick_millis = 60_000;
    state.travel = None;
    state.people[1].region = Some(1);
    state.nutrition = None;
    state.pending_food.clear();
    state.rules.starvation_damage = 0;
    state.rules.hunger_rate = Some(game_economy::core_interval::HungerRate {
        units: 1,
        per_millis: 3_600_000,
    });
    let mut core = CoreInterval::begin(state, &[]).unwrap();
    core.progress(60_000).unwrap();
    core.settle().unwrap();
    let mut saved = core.snapshot();
    assert_eq!(saved.boundary_millis, Some(60_000));
    saved.physical.tick_millis = 120_000;
    let mut resumed = CoreInterval::begin(saved, &[]).unwrap();
    assert_eq!(resumed.simulated_millis(), 60_000);
    resumed.progress(30_000).unwrap();
    let restored = CoreInterval::resume(
        serde_json::from_str(&serde_json::to_string(&resumed.snapshot()).unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(restored.simulated_millis(), 90_000);
}

#[test]
fn mechanical_experiments_require_real_carried_parts_and_survive_reload() {
    use game_economy::core_interval::{CoreMechanics, MechanicalCapability, MechanicalMaterial};
    use game_mechanics::{
        Apparatus, Catalog, Component, Experiment, Outcome, Part, Snapshot as MechanicsSnapshot,
    };
    fn run(workers: usize) -> CoreHostSnapshot {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.people[1].region = Some(1);
                initial
                    .physical
                    .custody
                    .containers
                    .push(Container::new(Place::Person(1), 10, vec![]).unwrap());
                initial.physical.custody.containers.push(
                    Container::new(
                        Place::Person(2),
                        10,
                        vec![
                            Lot {
                                batch: None,
                                item: Some(100),
                                good: 1,
                                quantity: 1,
                                freshness: Default::default(),
                                expires_at: None,
                            },
                            Lot {
                                batch: None,
                                item: Some(101),
                                good: 2,
                                quantity: 1,
                                freshness: Default::default(),
                                expires_at: None,
                            },
                        ],
                    )
                    .unwrap(),
                );
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|container| container.place);
                let snapshot: CoreHostSnapshot =
                    serde_json::from_value(serde_json::json!({ "core": initial })).unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_mechanics(CoreMechanics {
                    load_materials: vec![],
                    processes: vec![],
                    load_policies: vec![],
                    watch_policies: vec![],
                    world: MechanicsSnapshot {
                        retired_apparatus: vec![],
                        catalog: Catalog {
                            components: vec![
                                Component {
                                    id: 1,
                                    name: "lever".into(),
                                    force_ratio_numerator: 2,
                                    force_ratio_denominator: 1,
                                    efficiency_per_mille: 900,
                                    max_input_force: 120,
                                    max_output_force: None,
                                    adjustment_span: None,
                                    load_feedback: false,
                                    input_motion: None,
                                    output_motion: None,
                                },
                                Component {
                                    id: 2,
                                    name: "pulley".into(),
                                    force_ratio_numerator: 1,
                                    force_ratio_denominator: 1,
                                    efficiency_per_mille: 900,
                                    max_input_force: 500,
                                    max_output_force: None,
                                    adjustment_span: None,
                                    load_feedback: false,
                                    input_motion: None,
                                    output_motion: None,
                                },
                            ],
                        },
                        apparatus: vec![Apparatus {
                            id: 1,
                            parts: std::sync::Arc::new(vec![
                                Part {
                                    id: 100,
                                    component: 1,
                                    parent: None,
                                    share_per_mille: 1000,
                                    adjustment: None,
                                    broken: false,
                                },
                                Part {
                                    id: 101,
                                    component: 2,
                                    parent: Some(100),
                                    share_per_mille: 1000,
                                    adjustment: None,
                                    broken: false,
                                },
                            ]),
                        }],
                        revision: 0,
                        last_tick: None,
                    },
                    materials: vec![
                        MechanicalMaterial {
                            component: 1,
                            good: 1,
                        },
                        MechanicalMaterial {
                            component: 2,
                            good: 2,
                        },
                    ],
                    capabilities: vec![MechanicalCapability {
                        person: 2,
                        max_force: 200,
                        max_distance: 200,
                    }],
                    policies: vec![],
                    memories: vec![],
                    trial_setup_millis: None,
                    preparations: vec![],
                    observations: vec![],
                })
                .unwrap();
                let request = Experiment {
                    actor: 2,
                    apparatus: 1,
                    output_part: 101,
                    input_force: 100,
                    input_distance: 100,
                    load_force: 20,
                };
                let before = host.snapshot();
                assert!(host.experiment_mechanics(&[], &[]).unwrap().is_empty());
                assert_eq!(host.snapshot(), before);
                assert!(host.experiment_mechanics(&[request], &[2]).is_err());
                let mut excessive = request;
                excessive.input_force = 201;
                assert!(host.experiment_mechanics(&[excessive], &[]).is_err());
                assert_eq!(host.snapshot(), before);
                let event = host.experiment_mechanics(&[request], &[]).unwrap();
                assert_eq!(event[0].outcome, Outcome::Moved);
                assert_eq!(host.snapshot().core.physical, before.core.physical);
                let mut forged = host.snapshot();
                forged.mechanics.as_mut().unwrap().observations[0].travel = 0;
                assert!(CoreHost::resume(forged).is_err());
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let mut overload = request;
                overload.input_force = 150;
                assert_eq!(
                    host.experiment_mechanics(&[overload], &[]).unwrap()[0].outcome,
                    Outcome::Broken
                );
                assert!(
                    host.snapshot().mechanics.as_ref().unwrap().world.apparatus[0].parts[0].broken
                );
                host.progress(1).unwrap();
                let action = game_lots::Transaction {
                    id: 1,
                    movements: vec![game_lots::Movement {
                        batch: None,
                        id: 1,
                        from: Place::Person(2),
                        to: Some(Place::Person(1)),
                        good: 1,
                        quantity: 1,
                        item: Some(100),
                    }],
                    creations: vec![],
                };
                assert!(host.transfer_goods(&[action]).unwrap().transactions[0].accepted);
                let before = host.snapshot();
                assert!(host.experiment_mechanics(&[request], &[]).is_err());
                assert_eq!(host.snapshot(), before);
                host.snapshot()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
#[ignore = "manual physical mechanics scaling benchmark"]
fn independent_physical_mechanics_benchmark() {
    use game_economy::core_interval::{
        CoreMechanics, MechanicalCapability, MechanicalMaterial, MechanicalMemory, MechanicalPolicy,
    };
    use game_mechanics::{
        Apparatus, Catalog, Component, Experiment, Part, Snapshot as MechanicsSnapshot,
    };
    let count = std::env::var("LEGACY_MECHANISMS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(20_000);
    let watch_choices = std::env::var_os("LEGACY_MECHANICS_WATCH_CHOICES").is_some();
    let concentrated_watch = std::env::var_os("LEGACY_WATCH_CONCENTRATED").is_some();
    assert!(!concentrated_watch || watch_choices);
    let scheduled = std::env::var_os("LEGACY_MECHANICS_CHOICES").is_some() || watch_choices;
    let witnesses = std::env::var_os("LEGACY_MECHANICS_WITNESSES").is_some() || watch_choices;
    let retain = std::env::var_os("LEGACY_MECHANICS_MEMORIES").is_some() || witnesses;
    let active = std::env::var("LEGACY_MECHANICS_ACTIVE")
        .ok()
        .map_or(count, |value| value.parse::<u64>().unwrap());
    assert!(!witnesses || !scheduled || watch_choices);
    assert!(active > 0 && active <= count);
    assert!(active == count || (!scheduled && !witnesses));
    let people_count = if witnesses { 2 * count + 1 } else { count + 1 };
    assert!(count > 0);
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=people_count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial
        .physical
        .custody
        .containers
        .extend((2..=count + 1).map(|actor| {
            Container::new(
                Place::Person(actor),
                10,
                vec![Lot {
                    batch: None,
                    item: Some(actor + 1000),
                    good: 1,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap()
        }));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({ "core": initial })).unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.enable_mechanics(CoreMechanics {
        load_materials: vec![],
        processes: vec![],
        load_policies: vec![],
        watch_policies: if watch_choices {
            (2..=count + 1)
                .map(|actor| game_economy::core_interval::MechanicalWatchPolicy {
                    id: 1,
                    observer: actor + count,
                    actor: if concentrated_watch { 2 } else { actor },
                    willing: true,
                    value: 1,
                })
                .collect()
        } else {
            vec![]
        },
        world: MechanicsSnapshot {
            retired_apparatus: vec![],
            catalog: Catalog {
                components: vec![Component {
                    id: 1,
                    name: "lever".into(),
                    force_ratio_numerator: 2,
                    force_ratio_denominator: 1,
                    efficiency_per_mille: 900,
                    max_input_force: 200,
                    max_output_force: None,
                    adjustment_span: None,
                    load_feedback: false,
                    input_motion: None,
                    output_motion: None,
                }],
            },
            apparatus: (2..=count + 1)
                .map(|actor| Apparatus {
                    id: actor,
                    parts: std::sync::Arc::new(vec![Part {
                        id: actor + 1000,
                        component: 1,
                        parent: None,
                        share_per_mille: 1000,
                        adjustment: None,
                        broken: false,
                    }]),
                })
                .collect(),
            revision: 0,
            last_tick: None,
        },
        materials: vec![MechanicalMaterial {
            component: 1,
            good: 1,
        }],
        capabilities: (2..=count + 1)
            .map(|person| MechanicalCapability {
                person,
                max_force: 200,
                max_distance: 200,
            })
            .collect(),
        policies: if scheduled {
            (2..=count + 1)
                .map(|actor| MechanicalPolicy {
                    id: 1,
                    value: 1,
                    experiment: Experiment {
                        actor,
                        apparatus: actor,
                        output_part: actor + 1000,
                        input_force: 100,
                        input_distance: 100,
                        load_force: 20,
                    },
                    willing: true,
                })
                .collect()
        } else {
            vec![]
        },
        memories: if retain {
            (2..=people_count)
                .map(|person| MechanicalMemory {
                    design: None,
                    person,
                    capacity: 4,
                    retain: true,
                    reactions: None,
                    exploration: None,
                    inquiry: None,
                    communication: None,
                    testimony: vec![],
                    witnessed: vec![],
                    observations: vec![],
                })
                .collect()
        } else {
            vec![]
        },
        trial_setup_millis: None,
        preparations: vec![],
        observations: vec![],
    })
    .unwrap();
    if scheduled {
        host.enable_schedule(1000, 1).unwrap();
        let mut choices: Vec<_> = (2..=count + 1)
            .map(|id| game_personal_choice::Person {
                id,
                idle: 0,
                act_on_tie: false,
                actions: vec![],
                preferences: vec![game_personal_choice::Preference {
                    domain: 6,
                    enabled: true,
                    bias: 10,
                    weight: 1000,
                }],
            })
            .collect();
        if watch_choices {
            choices.extend(
                (count + 2..=people_count).map(|id| game_personal_choice::Person {
                    id,
                    idle: 0,
                    act_on_tie: false,
                    actions: vec![],
                    preferences: vec![game_personal_choice::Preference {
                        domain: 14,
                        enabled: true,
                        bias: 10,
                        weight: 1000,
                    }],
                }),
            );
        }
        host.enable_personal_choices(choices).unwrap();
    }
    let opening = host.snapshot();
    let requests: Vec<_> = (2..=active + 1)
        .map(|actor| Experiment {
            actor,
            apparatus: actor,
            output_part: actor + 1000,
            input_force: 100,
            input_distance: 100,
            load_force: 20,
        })
        .collect();
    let watchers: Vec<_> = if witnesses {
        (2..=count + 1)
            .map(
                |actor| game_economy::core_interval::MechanicalWitnessRequest {
                    actor,
                    observer: actor + count,
                },
            )
            .collect()
    } else {
        vec![]
    };
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut samples = Vec::new();
        for _ in 0..3 {
            let mut host = pool.install(|| CoreHost::resume(opening.clone()).unwrap());
            let start = std::time::Instant::now();
            let observations = if scheduled {
                let run = pool.install(|| host.advance_continuous(1, &[]).unwrap());
                assert_eq!(run.failure, None);
                run.events
                    .into_iter()
                    .filter_map(|event| match event {
                        game_economy::core_interval::CoreRunEvent::MechanicalExperiments(rows) => {
                            Some(rows)
                        }
                        _ => None,
                    })
                    .flatten()
                    .collect::<Vec<_>>()
            } else if witnesses {
                pool.install(|| {
                    host.experiment_mechanics_witnessed(&requests, &watchers, &[])
                        .unwrap()
                })
            } else {
                pool.install(|| host.experiment_mechanics(&requests, &[]).unwrap())
            };
            samples.push(start.elapsed());
            assert_eq!(observations.len(), active as usize);
            let result = (pool.install(|| host.snapshot()), observations);
            if retain {
                assert!(
                    result
                        .0
                        .mechanics
                        .as_ref()
                        .unwrap()
                        .memories
                        .iter()
                        .all(|memory| if witnesses && memory.person > count + 1 {
                            memory.witnessed.len() == 1
                        } else {
                            memory.observations.len() == usize::from(memory.person <= active + 1)
                        })
                );
            }
            if let Some(expected) = &reference {
                assert_eq!(&result, expected);
            } else {
                reference = Some(result);
            }
        }
        samples.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {active} physical experiments among {count} apparatus; witnesses={witnesses}, concentrated={concentrated_watch}",
            samples[1]
        );
    }
}

#[test]
fn people_can_choose_to_continue_or_stop_existing_ordinary_work() {
    use game_economy::core_interval::{CoreChoiceOutcome, CoreRunEvent};
    fn run(workers: usize, continue_work: bool) -> CoreHostSnapshot {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel = None;
                initial.people[1].region = Some(1);
                initial.nutrition = None;
                initial.pending_food.clear();
                let snapshot: CoreHostSnapshot =
                    serde_json::from_value(serde_json::json!({ "core": initial })).unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                host.enable_personal_choices(vec![game_personal_choice::Person {
                    id: 1,
                    idle: 0,
                    act_on_tie: false,
                    actions: vec![],
                    preferences: vec![game_personal_choice::Preference {
                        domain: 5,
                        enabled: continue_work,
                        bias: 0,
                        weight: 1000,
                    }],
                }])
                .unwrap();
                if !continue_work {
                    let mut blocked = CoreHost::resume(host.snapshot()).unwrap();
                    let result = blocked.advance_continuous(1, &[1]).unwrap();
                    assert_eq!(result.failure, None);
                    assert!(!result.events.iter().any(|event| matches!(event,
                    CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row|
                        row.outcome == CoreChoiceOutcome::Stopped))));
                    assert_eq!(
                        blocked.snapshot().core.physical.work[0].phase,
                        game_lot_runtime::Phase::Working
                    );
                }
                let run = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(run.failure, None);
                let stopped = run.events.iter().any(|event| {
                    matches!(event,
                CoreRunEvent::PersonalChoices(rows) if rows.iter().any(|row|
                    row.actor == 1 && row.outcome == CoreChoiceOutcome::Stopped))
                });
                assert_eq!(stopped, !continue_work);
                let state = host.snapshot();
                assert_eq!(
                    state.core.physical.work[0].phase,
                    if continue_work {
                        game_lot_runtime::Phase::Working
                    } else {
                        game_lot_runtime::Phase::Returning
                    }
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|container| container.place == Place::JobInput(1))
                        .unwrap()
                        .used,
                    2
                );
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_continuous(999, &[]).unwrap().failure, None);
                assert_eq!(restored.advance_continuous(999, &[]).unwrap().failure, None);
                assert_eq!(host.snapshot(), restored.snapshot());
                host.snapshot()
            })
    }
    for willing in [false, true] {
        assert_eq!(run(1, willing), run(4, willing));
    }
}

#[test]
#[ignore = "manual continuation choice scaling benchmark"]
fn concentrated_work_continuation_benchmark() {
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(10_000);
    assert!(count > 1);
    let mut initial = fixture();
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = person.clone();
            person.id = id;
            person.willing_to_work = true;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|container| container.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: (count - 1) * 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let owner = game_autowork::Autowork {
        next_id: 2,
        policies: (2..=count)
            .map(|person| game_autowork::Policy {
                person,
                recipe: 1,
                enabled: true,
                disregard_claims: false,
            })
            .collect(),
        requests: None,
    };
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core": initial, "autowork": owner,
    }))
    .unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(
        host.start_autonomous_work(&[], 1).unwrap().len(),
        (count - 1) as usize
    );
    host.enable_schedule(1000, 1).unwrap();
    host.enable_personal_choices(
        (1..=count)
            .map(|id| game_personal_choice::Person {
                id,
                idle: 0,
                act_on_tie: false,
                actions: vec![],
                preferences: vec![game_personal_choice::Preference {
                    domain: 5,
                    enabled: id % 2 == 0,
                    bias: 0,
                    weight: 1000,
                }],
            })
            .collect(),
    )
    .unwrap();
    let snapshot = host.snapshot();
    let mut reference = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            let mut host = pool.install(|| CoreHost::resume(snapshot.clone()).unwrap());
            let start = std::time::Instant::now();
            let result = pool.install(|| host.advance_continuous(1, &[]).unwrap());
            times.push(start.elapsed());
            assert_eq!(result.failure, None);
            let state = pool.install(|| host.snapshot());
            assert_eq!(
                state
                    .core
                    .physical
                    .work
                    .iter()
                    .filter(|work| work.phase == game_lot_runtime::Phase::Returning)
                    .count(),
                count.div_ceil(2) as usize
            );
            if let Some(expected) = &reference {
                assert_eq!(&state, expected);
            } else {
                reference = Some(state);
            }
        }
        times.sort_unstable();
        eprintln!(
            "{workers} workers: {:?} median for {count} active jobs",
            times[1]
        );
    }
}

fn timed_fatigue() -> game_economy_fatigue::TimedFatigue {
    game_economy_fatigue::TimedFatigue {
        rate_period_millis: None,
        fatigue: game_economy_fatigue::Fatigue {
            rules: game_economy_fatigue::Rules {
                capacity: 10,
                baseline_gain: 0,
                work_gain: 4,
                travel_gain: 2,
                idle_recovery: 0,
                rest_recovery: 4,
                rest_at: 2,
                resume_at: 0,
                exhaustion_at: 10,
                exhaustion_damage: 1,
            },
            people: vec![],
        },
        remainders: vec![],
        elapsed_damage_remainders: None,
    }
}

#[test]
fn elapsed_fatigue_tracks_ordered_activity_and_resume_before_settlement() {
    fn run(partition: u64, workers: usize) -> game_economy_fatigue::TimedFatigue {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = fixture();
                core.travel = None;
                core.people[1].region = Some(1);
                core.people[0].controlled = true;
                core.nutrition = None;
                core.pending_food.clear();
                core.rules.hunger_per_tick = 0;
                core.rules.starvation_damage = 0;
                core.physical.work_rate_period_millis = Some(10_000);
                let mut fatigue = timed_fatigue();
                fatigue.rate_period_millis = Some(1000);
                fatigue.elapsed_damage_remainders = Some(vec![]);
                fatigue.fatigue.rules.exhaustion_damage = 0;
                fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
                    id: 1,
                    fatigue: 9,
                    resting: false,
                }];
                let snapshot: CoreHostSnapshot =
                    serde_json::from_value(serde_json::json!({"core": core, "fatigue": fatigue}))
                        .unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                for resting in [false, true] {
                    if resting {
                        host.set_controlled_rest(1, true).unwrap();
                    }
                    let mut elapsed = 0;
                    while elapsed < 500 {
                        let amount = partition.min(500 - elapsed);
                        assert_eq!(host.progress(amount).unwrap(), amount);
                        elapsed += amount;
                        if elapsed == 500 {
                            host = CoreHost::resume(
                                serde_json::from_str(
                                    &serde_json::to_string(&host.snapshot()).unwrap(),
                                )
                                .unwrap(),
                            )
                            .unwrap();
                        }
                    }
                }
                let before = host.snapshot().fatigue.unwrap();
                assert_eq!(before.fatigue.people[0].fatigue, 8);
                host.settle().unwrap();
                assert_eq!(host.snapshot().fatigue.unwrap(), before);
                before
            })
    }
    assert_eq!(run(500, 1), run(13, 4));
}

#[test]
fn elapsed_exhaustion_injury_interrupts_work_at_the_actual_deadline() {
    let mut core = fixture();
    core.travel = None;
    core.people[1].region = Some(1);
    core.people[0].health = 1;
    core.nutrition = None;
    core.pending_food.clear();
    core.rules.hunger_per_tick = 0;
    core.rules.starvation_damage = 0;
    let mut fatigue = timed_fatigue();
    fatigue.rate_period_millis = Some(1000);
    fatigue.elapsed_damage_remainders = Some(vec![]);
    fatigue.fatigue.rules.exhaustion_damage = 4;
    fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
        id: 1,
        fatigue: 9,
        resting: false,
    }];
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core": core, "fatigue": fatigue})).unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.progress(1000).unwrap(), 499);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.core.people[0].health, 0);
    assert_eq!(snapshot.core.physical.work[0].progress_remainder, 499);
    assert!(
        snapshot
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates
            .is_empty()
    );
    let mut resumed =
        CoreHost::resume(serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap())
            .unwrap();
    assert_eq!(resumed.progress(501).unwrap(), 501);
    assert_eq!(
        resumed.snapshot().core.physical.work[0].progress_remainder,
        499
    );
}

#[test]
fn elapsed_exhaustion_and_starvation_jointly_incapacitate_a_worker() {
    let mut core = fixture();
    core.travel = None;
    core.people[1].region = Some(1);
    core.people[0].health = 2;
    core.people[0].hunger = core.rules.starvation_threshold;
    core.nutrition = None;
    core.pending_food.clear();
    core.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    core.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 4,
        per_millis: 1000,
    });
    let mut fatigue = timed_fatigue();
    fatigue.rate_period_millis = Some(1000);
    fatigue.elapsed_damage_remainders = Some(vec![]);
    fatigue.fatigue.rules.exhaustion_damage = 4;
    fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
        id: 1,
        fatigue: 9,
        resting: false,
    }];
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core": core, "fatigue": fatigue})).unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.progress(1000).unwrap(), 499);
    let saved = host.snapshot();
    assert_eq!(saved.core.people[0].health, 0);
    assert_eq!(saved.core.physical.work[0].progress_remainder, 499);
    assert!(
        saved
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates
            .is_empty()
    );
}

#[test]
fn immortal_worker_can_resume_selected_work_after_elapsed_exhaustion() {
    let mut core = fixture();
    core.travel = None;
    core.people[1].region = Some(1);
    core.people.iter_mut().for_each(|person| person.health = 1);
    core.rules.max_health = 1;
    core.people[0].hunger = 0;
    core.people[0].immortal = Some(game_economy_person::Immortal {
        recovery_per_tick: 0,
        recovery_rate: Some(game_economy_person::RecoveryRate {
            units: 4,
            per_millis: 1000,
        }),
        recovery_remainder: 0,
    });
    core.nutrition = None;
    core.pending_food.clear();
    core.rules.hunger_per_tick = 0;
    core.rules.starvation_damage = 0;
    let mut fatigue = timed_fatigue();
    fatigue.rate_period_millis = Some(1000);
    fatigue.elapsed_damage_remainders = Some(vec![]);
    fatigue.fatigue.rules.exhaustion_damage = 4;
    fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
        id: 1,
        fatigue: 9,
        resting: false,
    }];
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core": core, "fatigue": fatigue})).unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.progress(1000).unwrap(), 499);
    let state = host.snapshot();
    assert_eq!(state.core.people[0].health, 0);
    assert_eq!(state.paused_work_rates, vec![(1, 1)]);
    host = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap())
        .unwrap();
    assert_eq!(host.progress(501).unwrap(), 250);
    assert_eq!(host.snapshot().core.people[0].health, 1);
    assert_eq!(host.progress(100).unwrap(), 100);
    assert_eq!(
        host.snapshot().core.physical.work[0].progress_remainder,
        599
    );
}

#[test]
fn elapsed_fatigue_matches_across_physical_boundaries_and_resume() {
    fn run(quantum: u64, workers: usize) -> game_economy_fatigue::TimedFatigue {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = fixture();
                core.nutrition = None;
                core.pending_food.clear();
                core.travel = None;
                core.people[1].region = Some(1);
                core.people[0].controlled = true;
                core.rules.hunger_per_tick = 0;
                core.rules.starvation_damage = 0;
                core.physical.tick_millis = quantum;
                core.physical.work_rate_period_millis = Some(10_000);
                let mut fatigue = timed_fatigue();
                fatigue.rate_period_millis = Some(1000);
                let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                    "core": core, "fatigue": fatigue
                }))
                .unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let mut elapsed = 0;
                while elapsed < 1000 {
                    assert_eq!(host.progress(quantum).unwrap(), quantum);
                    elapsed += quantum;
                    if elapsed == 500 {
                        let saved = serde_json::to_string(&host.snapshot()).unwrap();
                        host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                    }
                    host.settle().unwrap();
                    if elapsed < 1000 {
                        host = CoreHost::begin(host.snapshot(), &[(1, 1)]).unwrap();
                    }
                }
                host.snapshot().fatigue.unwrap()
            })
    }
    let whole = run(1000, 1);
    assert_eq!(whole.fatigue.people[0].fatigue, 4);
    assert_eq!(run(100, 4), whole);
}

#[test]
fn personally_chosen_rest_pauses_and_resumes_work_without_binding_the_person() {
    use game_economy_fatigue::RestChoice;
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core": fixture(), "fatigue": timed_fatigue()
    }))
    .unwrap();
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.choose_personal_rest(&[RestChoice { person: 2, resting: true }], &[]).unwrap();
    assert!(host.snapshot().core.travel.as_ref().unwrap().journeys[0].paused);
    let events = host
        .choose_personal_rest(
            &[RestChoice {
                person: 1,
                resting: true,
            }],
            &[],
        )
        .unwrap();
    assert_eq!(events[0].actor, 1);
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(host.progress(500).unwrap(), 500);
    assert_eq!(host.snapshot().core.physical.work[0].progress_remainder, 0);
    host.choose_personal_rest(
        &[RestChoice {
            person: 1,
            resting: false,
        }],
        &[],
    )
    .unwrap();
    assert_eq!(host.progress(500).unwrap(), 500);
    assert_eq!(
        host.snapshot().core.physical.work[0].progress_remainder,
        500
    );
}

#[test]
fn rest_choices_and_appraisals_are_personal() {
    use game_personal_choice::{Person as ChoicePerson, Preference};
    fn run(workers: usize, same_action: bool) -> CoreHostSnapshot {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = fixture();
                core.people[1].region = Some(1);
                core.travel = None;
                core.nutrition = None;
                core.pending_food.clear();
                let mut fatigue = timed_fatigue();
                fatigue.fatigue.people = vec![
                    game_economy_fatigue::FatiguePerson {
                        id: 1,
                        fatigue: 5,
                        resting: false,
                    },
                    game_economy_fatigue::FatiguePerson {
                        id: 2,
                        fatigue: 5,
                        resting: false,
                    },
                ];
                let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                    "core": core, "fatigue": fatigue,
                    "purpose": {"owner": {
                        "rules": {"max":20, "per_tick":0, "blocked_increase":0,
                            "completion_relief":1, "damage_threshold":20, "damage":0},
                        "people": [
                            {"person":1, "deprivation":8, "appraisal":{"actions":[{"domain":21,"accepted":4}]}},
                            {"person":2, "deprivation":8, "appraisal":{"actions":[{"domain":21,"accepted":-3}]}}
                        ]
                    }}
                }))
                .unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                let profile = |id, weight| ChoicePerson {
                    id,
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![Preference {
                        domain: 21,
                        enabled: true,
                        bias: 0,
                        weight,
                    }],
                    actions: vec![],
                };
                host.enable_personal_choices(vec![profile(1, 1000), profile(2, if same_action {1000} else {-1000})])
                    .unwrap();
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let state = host.snapshot();
                let people = &state.fatigue.as_ref().unwrap().fatigue.people;
                assert!(people[0].resting);
                assert_eq!(people[1].resting, same_action);
                let purpose = &state.purpose.as_ref().unwrap().owner.people;
                assert_eq!(purpose[0].deprivation, 4);
                assert_eq!(purpose[1].deprivation, if same_action {11} else {8});
                assert!(
                    state
                        .core
                        .physical
                        .work_interval
                        .as_ref()
                        .unwrap()
                        .rates
                        .is_empty()
                );
                let json = serde_json::to_string(&state).unwrap();
                assert_eq!(
                    CoreHost::resume(serde_json::from_str(&json).unwrap())
                        .unwrap()
                        .snapshot(),
                    state
                );
                state
            })
    }
    assert_eq!(run(1, false), run(4, false));
    assert_eq!(run(1, true), run(4, true));
}

#[test]
fn personally_chosen_resumption_is_independent_of_advance_partitioning() {
    use game_personal_choice::{Person as ChoicePerson, Preference};
    fn run(chunks: &[u64]) -> CoreHostSnapshot {
        let mut core = fixture();
        core.people[1].region = Some(1);
        core.travel = None;
        core.nutrition = None;
        core.pending_food.clear();
        let mut fatigue = timed_fatigue();
        fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
            id: 1,
            fatigue: 5,
            resting: true,
        }];
        let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
            "core": core, "fatigue": fatigue
        }))
        .unwrap();
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        host.enable_personal_choices(vec![ChoicePerson {
            id: 1,
            idle: 0,
            act_on_tie: false,
            preferences: vec![Preference {
                domain: 22,
                enabled: true,
                bias: 0,
                weight: 1000,
            }],
            actions: vec![],
        }])
        .unwrap();
        for &chunk in chunks {
            assert_eq!(host.advance_continuous(chunk, &[]).unwrap().failure, None);
        }
        let state = host.snapshot();
        assert!(!state.fatigue.as_ref().unwrap().fatigue.people[0].resting);
        assert_eq!(state.core.physical.work[0].progress_remainder, 500);
        state
    }
    assert_eq!(run(&[500]), run(&[250, 250]));
}

#[test]
fn a_worker_compares_rest_with_their_own_work_continuation_preference() {
    use game_personal_choice::{Person as ChoicePerson, Preference};
    fn run(work_bias: i64) -> bool {
        let mut core = fixture();
        core.people[1].region = Some(1);
        core.travel = None;
        core.nutrition = None;
        core.pending_food.clear();
        let mut fatigue = timed_fatigue();
        fatigue.fatigue.people = vec![game_economy_fatigue::FatiguePerson {
            id: 1,
            fatigue: 5,
            resting: false,
        }];
        let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
            "core": core, "fatigue": fatigue
        }))
        .unwrap();
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        host.enable_personal_choices(vec![ChoicePerson {
            id: 1,
            idle: 0,
            act_on_tie: false,
            preferences: vec![
                Preference {
                    domain: 5,
                    enabled: true,
                    bias: work_bias,
                    weight: 0,
                },
                Preference {
                    domain: 21,
                    enabled: true,
                    bias: 0,
                    weight: 1000,
                },
            ],
            actions: vec![],
        }])
        .unwrap();
        assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
        host.snapshot().fatigue.unwrap().fatigue.people[0].resting
    }
    assert!(!run(10));
    assert!(run(-1));
}

#[test]
fn timed_fatigue_tracks_early_completion_across_save_and_workers() {
    let run = |workers, split| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: fixture(),
                    autowork: None,
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: Some(timed_fatigue()),
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: Some(game_economy::core_interval::CorePurpose {
                        owner: game_purpose::Purpose {
                            rules: game_purpose::Rules {
                                max: 20,
                                elapsed_period_millis: None,
                                per_tick: 1,
                                blocked_increase: 2,
                                completion_relief: 4,
                                damage_threshold: 10,
                                damage: 2,
                            },
                            people: vec![
                                game_purpose::Person {
                                    person: 1,
                                    deprivation: 5,
                                    eligible_at: 0,
                                    appraisal: None,
                                },
                                game_purpose::Person {
                                    person: 2,
                                    deprivation: 0,
                                    eligible_at: 0,
                                    appraisal: None,
                                },
                            ],
                        },
                        progress: vec![],
                    }),
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut failed_goal = snapshot.clone();
                failed_goal.core.people[1].region = Some(1);
                failed_goal.core.people[1].willing_to_work = true;
                failed_goal.core.people[1].hunger = 0;
                failed_goal.core.travel = None;
                failed_goal.autowork = Some(game_autowork::Autowork {
                    next_id: 2,
                    policies: vec![],
                    requests: None,
                });
                failed_goal.goals = Some(game_goals::Goals {
                    review_clock: None,
                    retry_interval: 1,
                    plan_inputs: false,
                    investigation: None,
                    people: vec![game_goals::Goal {
                        person: 2,
                        recipe: 1,
                        priority: 1,
                        target: 1,
                        progress: 0,
                        next_review: 0,
                        enabled: true,
                        recognize_help: false,
                    }],
                    events: vec![],
                });
                let mut plan_goal = failed_goal.clone();
                plan_goal.goals.as_mut().unwrap().plan_inputs = true;
                plan_goal.fatigue = None;
                plan_goal.core.physical.recipes.push(Recipe {
                    id: 2,
                    name: "make input".into(),
                    ticks: 1,
                    inputs: vec![Amount {
                        good: 2,
                        quantity: 1,
                    }],
                    outputs: vec![Amount {
                        good: 1,
                        quantity: 2,
                    }],
                });
                let stock = plan_goal
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == (Place::Stock { region: 1, good: 2 }))
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut planned = CoreHost::begin(plan_goal, &[(1, 1)]).unwrap();
                assert!(
                    planned
                        .start_autonomous_work(&[], 1)
                        .unwrap()
                        .iter()
                        .any(|row| row.1)
                );
                let state = planned.snapshot();
                assert!(state.goal_setbacks.is_empty());
                assert!(
                    state
                        .core
                        .physical
                        .work
                        .iter()
                        .any(|work| work.job.worker == 2 && work.job.recipe == 2)
                );
                let saved = serde_json::to_string(&state).unwrap();
                let mut reloaded = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                planned.progress(1000).unwrap();
                reloaded.progress(1000).unwrap();
                planned.settle().unwrap();
                reloaded.settle().unwrap();
                assert_eq!(planned.snapshot(), reloaded.snapshot());
                assert_eq!(
                    planned.snapshot().goals.as_ref().unwrap().people[0].progress,
                    0
                );
                let mut delivering = CoreHost::begin(planned.snapshot(), &[]).unwrap();
                delivering.progress(1000).unwrap();
                delivering.settle().unwrap();
                let mut next = CoreHost::begin(delivering.snapshot(), &[]).unwrap();
                assert!(
                    next.start_autonomous_work(&[], 1)
                        .unwrap()
                        .iter()
                        .any(|row| row.1)
                );
                assert!(
                    next.snapshot()
                        .core
                        .physical
                        .work
                        .iter()
                        .any(|work| work.job.worker == 2 && work.job.recipe == 1)
                );
                let mut occupied = CoreHost::begin(failed_goal.clone(), &[(1, 1)]).unwrap();
                occupied.start_autonomous_work(&[2], 1).unwrap();
                assert!(occupied.snapshot().goal_setbacks.is_empty());
                let mut failed = CoreHost::begin(failed_goal, &[(1, 1)]).unwrap();
                failed.start_autonomous_work(&[], 1).unwrap();
                assert_eq!(failed.snapshot().goal_setbacks, vec![(2, 1)]);
                let saved = serde_json::to_string(&failed.snapshot()).unwrap();
                let mut resumed = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                failed.progress(1000).unwrap();
                resumed.progress(1000).unwrap();
                failed.settle().unwrap();
                resumed.settle().unwrap();
                let state = failed.snapshot();
                assert_eq!(state, resumed.snapshot());
                assert!(state.goal_setbacks.is_empty());
                assert_eq!(state.goals.unwrap().people[0].next_review, 2);
                assert_eq!(state.purpose.unwrap().owner.people[1].deprivation, 3);
                let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                if split {
                    assert_eq!(host.advance_continuous(750, &[]).unwrap().failure, None);
                    assert_eq!(host.snapshot().purpose.as_ref().unwrap().progress, vec![1]);
                    let saved = serde_json::to_string(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                }
                assert_eq!(
                    host.advance_continuous(if split { 250 } else { 1000 }, &[])
                        .unwrap()
                        .failure,
                    None
                );
                let state = host.snapshot();
                let purpose = &state.purpose.as_ref().unwrap().owner;
                assert_eq!(purpose.people[0].deprivation, 2);
                assert_eq!(purpose.people[1].deprivation, 1);
                assert!(state.purpose.as_ref().unwrap().progress.is_empty());
                let owner = state.fatigue.as_ref().unwrap();
                let worker = owner.fatigue.people.iter().find(|row| row.id == 1).unwrap();
                assert_eq!((worker.fatigue, worker.resting), (2, false));
                assert!(state.activity.iter().all(|row| row.alive_millis == 0));
                state
            })
    };
    assert_eq!(run(1, false), run(6, true));
}

#[test]
fn timed_fatigue_rest_pauses_and_resumes_unfinished_work() {
    let mut initial = fixture();
    initial.physical.recipes[0].ticks = 2;
    initial.physical.work[0].job.remaining = 2;
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: Some(timed_fatigue()),
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.enable_schedule(1000, 1).unwrap();
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    let state = host.snapshot();
    assert!(
        !state
            .fatigue
            .unwrap()
            .fatigue
            .people
            .iter()
            .find(|p| p.id == 1)
            .unwrap()
            .resting
    );
    assert_eq!(state.core.physical.work[0].job.remaining, 1);
    host.choose_personal_rest(
        &[game_economy_fatigue::RestChoice {
            person: 1,
            resting: true,
        }],
        &[],
    )
    .unwrap();
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    let state = host.snapshot();
    assert!(
        state
            .fatigue
            .unwrap()
            .fatigue
            .people
            .iter()
            .any(|p| p.id == 1 && p.resting)
    );
    assert_eq!(state.core.physical.work[0].job.remaining, 1);
    host.choose_personal_rest(
        &[game_economy_fatigue::RestChoice {
            person: 1,
            resting: false,
        }],
        &[],
    )
    .unwrap();
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    let state = host.snapshot();
    assert_eq!(state.core.physical.work[0].job.remaining, 0);
    assert_eq!(
        state.core.physical.work[0].phase,
        game_lot_runtime::Phase::Waiting
    );
}

#[test]
fn external_occupation_does_not_count_as_rest() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.people[1].controlled = true;
    initial.people[1].health = 50;
    initial.people[1].hunger = 0;
    initial.travel = None;
    initial.pending_food.clear();
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: Some(timed_fatigue()),
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: Some(game_economy::RecoveryRules {
            interval: 1,
            elapsed: None,
            health_per_interval: 2,
            rest_bonus: 8,
            max_hunger: 10,
        }),
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    let mut invalid = snapshot.clone();
    invalid.recovery.as_mut().unwrap().interval = 0;
    assert!(CoreHost::begin(invalid, &[(1, 1)]).is_err());
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.set_controlled_rest(2, true).unwrap();
    host.enable_schedule(1000, 1).unwrap();
    assert_eq!(host.advance_scheduled(500, &[2]).unwrap().failure, None);
    assert_eq!(host.snapshot().activity[1].rest_millis, 0);
    assert_eq!(host.advance_scheduled(250, &[]).unwrap().failure, None);
    assert_eq!(host.snapshot().activity[1].rest_millis, 250);
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let mut resumed = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(host.advance_continuous(250, &[]).unwrap().failure, None);
    assert_eq!(resumed.advance_continuous(250, &[]).unwrap().failure, None);
    assert_eq!(host.snapshot(), resumed.snapshot());
    assert_eq!(host.snapshot().core.people[1].health, 56);
}

#[test]
fn chosen_departure_progresses_from_its_offset_and_survives_reload() {
    let run = |workers, reload| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.travel.as_mut().unwrap().journeys.clear();
                initial.physical.custody.containers.push(
                    Container::new(
                        Place::Person(2),
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: Some(timed_fatigue()),
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                assert_eq!(host.advance_continuous(250, &[]).unwrap().failure, None);
                let before = host.snapshot();
                let choice = game_economy_person::travel::Departure {
                    person: 2,
                    destination: 2,
                };
                assert!(host.depart(&[choice], &[2]).is_err());
                assert_eq!(host.snapshot(), before);
                assert!(host.depart(&[choice], &[]).unwrap()[0].departed);
                assert_eq!(host.advance_continuous(750, &[]).unwrap().failure, None);
                let at_boundary = host.snapshot();
                assert_eq!(
                    at_boundary.core.travel.as_ref().unwrap().journeys[0].progress_millis,
                    750
                );
                assert_eq!(
                    at_boundary.fatigue.as_ref().unwrap().remainders,
                    vec![(2, 500)]
                );
                if reload {
                    let saved = serde_json::to_string(&at_boundary).unwrap();
                    host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                }
                assert_eq!(host.advance_continuous(250, &[]).unwrap().failure, None);
                let result = host.snapshot();
                assert_eq!(result.core.people[1].region, Some(2));
                assert!(
                    result
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .any(|c| c.place == Place::Person(2) && !c.lots.is_empty())
                );
                result
            })
    };
    assert_eq!(run(1, false), run(6, true));
}

#[test]
#[ignore = "manual concurrent fractional departures benchmark"]
fn core_host_departure_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(count > 1);
    let automatic = std::env::var_os("LEGACY_AUTO_TRAVEL").is_some();
    let acquire = std::env::var_os("LEGACY_FOOD_ACQUIRE").is_some();
    let claimed = std::env::var_os("LEGACY_FOOD_CLAIMS").is_some();
    assert!(!claimed || acquire);
    let food_search = std::env::var_os("LEGACY_FOOD_SEARCH").is_some() || acquire;
    assert!(!(automatic && food_search));
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut p = template.clone();
            p.id = id;
            p
        })
        .collect();
    initial.travel.as_mut().unwrap().journeys.clear();
    if automatic {
        initial.travel.as_mut().unwrap().destinations = (2..=count)
            .map(|person| game_economy_person::travel::DestinationChoice {
                person,
                destination: 2,
                enabled: true,
            })
            .collect();
    }
    initial.nutrition = None;
    initial.pending_food.clear();
    let search = food_search.then(|| {
        initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: Default::default(),
            health_effect: 0,
            shelf_days: None,
        });
        if acquire {
            let stock = initial
                .physical
                .custody
                .containers
                .iter_mut()
                .find(|row| row.place == Place::Stock { region: 1, good: 2 })
                .unwrap();
            *stock = Container::new(
                stock.place,
                count,
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 2,
                    quantity: count / 2,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap();
        }
        initial.people.iter_mut().skip(1).for_each(|person| {
            person.hunger = 5;
            person.seek_meals = true;
        });
        initial.physical.custody.containers.extend(
            (2..=count).map(|person| Container::new(Place::Person(person), 10, vec![]).unwrap()),
        );
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
        game_economy::core_interval::CoreFoodSearch {
            claims: claimed.then(|| game_economy_claims::Claims {
                claims: vec![game_economy_claims::Claim {
                    person: 1,
                    region: 1,
                    good: 2,
                }],
                preferences: (2..=count)
                    .map(|person| game_economy_claims::Preference {
                        person,
                        disregard_others: true,
                        assert_outputs: false,
                        assert_built_sites: false,
                        assert_cultivated_fields: false,
                        desperate_hunger: None,
                    })
                    .collect(),
                ..Default::default()
            }),
            search: game_economy::FoodSearch {
                min_hunger: 5,
                min_report_food: 1,
                max_report_age_millis: None,
                retry_millis: None,
                max_report_age: 20,
                retry_ticks: 3,
                inherit_births: false,
                travel_choices: None,
                people: (2..=count)
                    .map(|person| game_economy::FoodSearchPreference {
                        person,
                        enabled: true,
                        next_review: 0,
                        next_review_millis: None,
                        target: None,
                    })
                    .collect(),
            },
            knowledge: Some(game_economy_knowledge::Knowledge {
                episodes: None,
                max_records: 2,
                retention: vec![],
                minds: (2..=count)
                    .map(|person| game_economy_knowledge::Mind {
                        person,
                        remember_people: false,
                        people_seen: vec![],
                        people_reporting: None,
                        people_reports: vec![],
                        reporting: None,
                        stock_survey: None, misreport: None,
                        records: vec![game_economy_knowledge::Record {
                            region: 2,
                            food: 10,
                            survey: None,
                            observed_at_millis: None,
                            observed_at: 0,
                            witness: 1,
                            learned_from: Some(1),
                        }],
                    })
                    .collect(),
            }),
        }
    });
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: Some(timed_fatigue()),
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: search,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    let choices: Vec<_> = (2..=count)
        .map(|person| game_economy_person::travel::Departure {
            person,
            destination: 2,
        })
        .collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            if acquire {
                let results = host.acquire_food_autonomously(&[]).unwrap();
                let elapsed = start.elapsed();
                assert_eq!(results.outcomes.len(), (count - 1) as usize);
                assert_eq!(
                    results.outcomes.iter().filter(|row| row.accepted).count(),
                    (count / 2) as usize
                );
                if claimed {
                    assert_eq!(
                        host.snapshot()
                            .food_search
                            .unwrap()
                            .claims
                            .unwrap()
                            .events
                            .len(),
                        (count / 2) as usize
                    );
                }
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                serde_json::to_vec(&host.snapshot())
                    .unwrap()
                    .hash(&mut hash);
                println!(
                    "workers={workers} acquisition_attempts={} elapsed={:.6} fingerprint={:016x}",
                    count - 1,
                    elapsed.as_secs_f64(),
                    hash.finish()
                );
                return;
            }
            let outcomes = if food_search {
                host.seek_food_autonomously(&[]).unwrap()
            } else if automatic {
                host.depart_autonomously(&[]).unwrap()
            } else {
                host.depart(&choices, &[]).unwrap()
            };
            host.progress(1000).unwrap();
            host.settle().unwrap();
            let elapsed = start.elapsed();
            assert_eq!(outcomes.len(), (count - 1) as usize);
            assert!(outcomes.iter().all(|row| row.departed));
            let result = host.snapshot();
            assert!(result.core.people[1..].iter().all(|p| p.region == Some(2)));
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&result).unwrap().hash(&mut hash);
            println!(
                "workers={workers} departures={} elapsed={:.6} fingerprint={:016x}",
                count - 1,
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
fn elapsed_route_closure_reopens_inside_a_physical_interval_after_resume() {
    use game_economy_person::travel::{Closure, Departure};

    fn run(quantum: u64, steps: &[u64]) {
        let mut state = fixture();
        state.physical.tick_millis = quantum;
        state.people[1].region = Some(1);
        let travel = state.travel.as_mut().unwrap();
        travel.journeys.clear();
        travel.closures.push(Closure {
            source: 1,
            destination: 2,
            start: 0,
            end: 2,
            unit_millis: Some(61),
        });
        let mut core = CoreInterval::begin(state, &[]).unwrap();
        let requests = [Departure {
            person: 2,
            destination: 2,
        }];
        for &step in steps {
            assert_eq!(core.progress(step).unwrap(), step);
        }
        assert!(!core.depart(0, 121, &requests, &[]).unwrap()[0].departed);
        assert_eq!(
            core.snapshot().travel.unwrap().observations[0].observed_at_millis,
            Some(121)
        );
        let saved = serde_json::to_string(&core.snapshot()).unwrap();
        let mut core = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(core.progress(1).unwrap(), 1);
        assert!(core.depart(0, 122, &requests, &[]).unwrap()[0].departed);
        let travel = core.snapshot().travel.unwrap();
        assert!(travel.observations[0].open);
        assert_eq!(travel.observations[0].observed_at_millis, Some(122));
    }

    run(1000, &[121]);
    run(250, &[7, 13, 101]);
}

#[test]
fn personal_route_backoff_uses_the_time_of_the_blocked_attempt() {
    use game_economy_person::travel::{Closure, DepartureOutcome, RouteObservation};

    let run = |quantum, workers, direct_millis| {
        let (retry_key, retry_value, delay) = if direct_millis {
            ("retry_millis", 127, 127)
        } else {
            ("retry_ticks", 3, 120)
        };
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = fixture();
                core.physical.tick_millis = quantum;
                core.nutrition = None;
                core.pending_food.clear();
                core.rules.hunger_per_tick = 0;
                core.rules.starvation_damage = 0;
                core.people[1].region = Some(1);
                core.people[1].hunger = 5;
                core.people[1].seek_meals = true;
                core.physical
                    .custody
                    .containers
                    .push(Container::new(Place::Person(2), 10, vec![]).unwrap());
                core.physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                core.physical.goods[1].food = Some(game_production_model::FoodProfile {
                    portion: 1,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: 0,
                    shelf_days: None,
                });
                let travel = core.travel.as_mut().unwrap();
                travel.travel_unit_millis = Some(40);
                travel.journeys.clear();
                travel.personal_routing = true;
                travel.observations = vec![RouteObservation {
                    person: 2,
                    source: 1,
                    destination: 2,
                    open: true,
                    observed_at: 0,
                    observed_at_millis: None,
                    estimated_ticks: Some(2),
                    witness: Some(2),
                    learned_from: None,
                }];
                travel.closures = vec![Closure {
                    source: 1,
                    destination: 2,
                    start: 0,
                    end: 4,
                    unit_millis: Some(40),
                }];
                let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                    "core":core,
                    "knowledge":{"max_records":4,"minds":[{"person":2,"records":[
                        {"region":2,"food":10,"observed_at":0,"witness":1,"learned_from":1}]}]},
                    "food_search":{"search":{"min_hunger":5,"min_report_food":1,"max_report_age":20,
                        (retry_key):retry_value,"people":[{"person":2,"enabled":true}]}}
                }))
                .unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                assert_eq!(host.advance_continuous(100, &[2]).unwrap().failure, None);
                assert_eq!(
                    host.seek_food_autonomously(&[]).unwrap(),
                    [DepartureOutcome {
                        person: 2,
                        departed: false
                    }]
                );
                let blocked = host.snapshot();
                assert_eq!(
                    blocked.food_search.unwrap().search.people[0].next_review_millis,
                    Some(100 + u128::from(delay))
                );
                assert_eq!(
                    blocked.core.travel.unwrap().observations[0].observed_at_millis,
                    Some(100)
                );
                assert_eq!(host.advance_continuous(delay - 1, &[2]).unwrap().failure, None);
                assert!(host.seek_food_autonomously(&[]).unwrap().is_empty());
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_continuous(1, &[2]).unwrap().failure, None);
                assert_eq!(
                    host.seek_food_autonomously(&[]).unwrap(),
                    [DepartureOutcome {
                        person: 2,
                        departed: true
                    }]
                );
                let travel = host.snapshot().core.travel.unwrap();
                assert_eq!(travel.observations[0].observed_at_millis, Some(100 + u128::from(delay)));
                assert_eq!(travel.journeys[0].destination, 2);
                let mut player = host.snapshot();
                player.core.people[1].controlled = true;
                let owner = player.core.travel.as_mut().unwrap();
                let mut other = owner.observations[0].clone();
                other.person = 1;
                owner.observations.push(other);
                let private = CoreHost::resume(player).unwrap().player_view(2).unwrap();
                assert_eq!(private.route_reports, travel.observations);
            })
    };
    run(1000, 1, false);
    run(180, 4, false);
    run(1000, 1, true);
    run(180, 4, true);
}

#[test]
fn closed_route_is_observed_without_moving_or_consuming_time() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    let travel = initial.travel.as_mut().unwrap();
    travel.journeys.clear();
    travel.closures.push(game_economy_person::travel::Closure {
        source: 1,
        destination: 2,
        start: 0,
        end: 1,
        unit_millis: None,
    });
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    let outcome = host
        .depart(
            &[game_economy_person::travel::Departure {
                person: 2,
                destination: 2,
            }],
            &[],
        )
        .unwrap();
    assert!(!outcome[0].departed);
    let result = host.snapshot();
    assert_eq!(result.core.people[1].region, Some(1));
    let travel = result.core.travel.unwrap();
    assert!(travel.journeys.is_empty());
    assert_eq!(travel.observations.len(), 1);
    assert!(!travel.observations[0].open);
    assert_eq!(
        result.core.physical.work_interval.unwrap().elapsed_millis,
        0
    );
}

#[test]
fn scheduled_personal_destinations_respect_work_rest_and_control() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        let template = initial.people[0].clone();
        initial.people = (1..=6).map(|id| { let mut p = template.clone(); p.id = id; p.controlled = id == 3; p }).collect();
        initial.nutrition = None;
        initial.pending_food.clear();
        let travel = initial.travel.as_mut().unwrap();
        travel.journeys.clear();
        travel.destinations = (1..=6).map(|person| game_economy_person::travel::DestinationChoice {
            person, destination: 2, enabled: person != 5,
        }).collect();
        let mut fatigue = timed_fatigue();
        fatigue.fatigue.people.push(game_economy_fatigue::FatiguePerson { id: 6, fatigue: 2, resting: true });
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: Some(fatigue), activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None,
            opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let result = host.advance_scheduled(0, &[4]).unwrap();
        assert_eq!(result.failure, None);
        assert!(result.events.iter().any(|e| matches!(e, game_economy::core_interval::CoreRunEvent::Departures(rows) if rows.len() == 1 && rows[0].person == 2 && rows[0].departed)));
        let state = host.snapshot();
        assert_eq!(state.core.travel.as_ref().unwrap().journeys.iter().map(|j| j.person).collect::<Vec<_>>(), vec![2]);
        let saved = serde_json::to_string(&state).unwrap();
        assert_eq!(CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap().snapshot(), state);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn food_search_follows_personal_report_even_when_it_is_stale() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        initial.people[1].hunger = 5;
        initial.people[1].seek_meals = true;
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
            portion: 1, hunger_relief: 1, nutrients: Default::default(), health_effect: 0, shelf_days: None,
        });
        initial.physical.custody.containers.push(Container::new(Place::Person(2), 10, vec![]).unwrap());
        initial.physical.custody.containers.sort_by_key(|row| row.place);
        let knowledge = game_economy_knowledge::Knowledge {
            episodes: None,
            max_records: 4, retention: vec![], minds: vec![game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None,
                people_reports: vec![], reporting: None, stock_survey: None, misreport: None,
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 1, learned_from: Some(1)}],
            }],
        };
        let search = game_economy::FoodSearch {
            min_hunger: 5, min_report_food: 1, max_report_age_millis: None, retry_millis: None, max_report_age: 20, retry_ticks: 3,
            inherit_births: false, travel_choices: None, people: vec![game_economy::FoodSearchPreference {
                person: 2, enabled: true, next_review: 0, next_review_millis: None, target: None,
            }],
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: Some(game_economy::core_interval::CoreFoodSearch {search, knowledge: Some(knowledge), claims: None}),
            opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut failing = snapshot.clone();
        failing.core.physical.custody.tick = 1;
        failing.core.pending_food.clear();
        failing.food_search.as_mut().unwrap().search.retry_ticks = u64::MAX;
        let mut failed_host = CoreHost::begin(failing, &[(1, 1)]).unwrap();
        let before = failed_host.snapshot();
        assert!(failed_host.seek_food_autonomously(&[]).is_err());
        assert_eq!(failed_host.snapshot(), before);
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let run = host.advance_continuous(500, &[]).unwrap();
        assert_eq!(run.failure, None);
        assert!(run.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::FoodSearch(rows) if rows.len() == 1 && rows[0].person == 2 && rows[0].departed)));
        let state = host.snapshot();
        assert_eq!(state.core.travel.as_ref().unwrap().journeys[0].progress_millis, 500);
        assert_eq!(state.food_search.as_ref().unwrap().search.people[0].target, Some(2));
        let saved = serde_json::to_string(&state).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(restored.snapshot(), state);
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let result = host.snapshot();
        assert_eq!(restored.snapshot(), result);
        assert_eq!(result.core.people[1].region, Some(2));
        let records = &result.knowledge.as_ref().unwrap().minds[0].records;
        assert_eq!(records.iter().find(|row| row.region == 2).unwrap().food, 0);
        result
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_food_acquisition_contends_for_real_stock_then_eats() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        initial.people[1].hunger = 5;
        initial.people[1].seek_meals = true;
        let mut other = initial.people[1].clone();
        other.id = 3;
        initial.people.push(other);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
            portion: 1, hunger_relief: 2, nutrients: Default::default(), health_effect: 0, shelf_days: None,
        });
        let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock {region: 1, good: 2}).unwrap();
        *stock = Container::new(stock.place, 10, vec![Lot { batch: None,item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None}]).unwrap();
        initial.physical.custody.containers.extend([2,3].map(|id| Container::new(Place::Person(id), 10, vec![]).unwrap()));
        initial.physical.custody.containers.sort_by_key(|row| row.place);
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: Some(game_economy::core_interval::CoreFoodSearch {
                claims: None,
                search: game_economy::FoodSearch {min_hunger: 5, min_report_food: 1, max_report_age_millis: None, retry_millis: None, max_report_age: 10, retry_ticks: 1, inherit_births: false, people: vec![], travel_choices: None},
                knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 1, minds: vec![], retention: vec![]}),
            }), opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut claim_snapshot = snapshot.clone();
        claim_snapshot.food_search.as_mut().unwrap().claims = Some(game_economy_claims::Claims {
            claims: vec![game_economy_claims::Claim {person: 1, region: 1, good: 2}],
            preferences: vec![game_economy_claims::Preference {
                person: 3, disregard_others: true, assert_outputs: false, assert_built_sites: false,
                assert_cultivated_fields: false, desperate_hunger: None,
            }],
            ..Default::default()
        });
        let mut manual = CoreHost::begin(claim_snapshot.clone(), &[(1, 1)]).unwrap();
        manual.progress(1).unwrap();
        let taking = game_lots::Transaction {
            id: 99,
            movements: vec![game_lots::Movement { batch: None,id: 99, from: Place::Stock {region: 1, good: 2}, to: Some(Place::Person(2)), good: 2, quantity: 1, item: None}],
            creations: vec![],
        };
        assert!(manual.transfer_goods(&[taking]).unwrap().transactions[0].accepted);
        let mut disputed = claim_snapshot.clone();
        let claims = disputed.food_search.as_mut().unwrap().claims.as_mut().unwrap();
        let mut second_preference = claims.preferences[0].clone();
        second_preference.person = 2;
        claims.preferences.push(second_preference);
        let mut disputed = CoreHost::begin(disputed, &[(1, 1)]).unwrap();
        let attempts = disputed.acquire_food_autonomously(&[]).unwrap();
        assert_eq!(attempts.actors.len(), 2);
        assert_eq!(attempts.outcomes.iter().filter(|row| row.accepted).count(), 1);
        assert_eq!(disputed.snapshot().claims.unwrap().events.len(), 1);
        let mut claimed = CoreHost::begin(claim_snapshot, &[(1, 1)]).unwrap();
        let provision = claimed.acquire_food_autonomously(&[]).unwrap();
        assert_eq!(provision.actors, vec![3]);
        assert!(provision.outcomes[0].accepted);
        let claims = claimed.snapshot().claims.unwrap();
        assert_eq!(claims.events.len(), 1);
        assert_eq!((claims.events[0].claimant, claims.events[0].person), (1, 3));
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(500, 1).unwrap();
        let run = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(run.failure, None);
        assert!(run.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Provisions(rows) if rows.len() == 2 && rows.iter().filter(|row| row.accepted).count() == 1)));
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_scheduled(500, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_scheduled(500, &[]).unwrap().failure, None);
        let state = host.snapshot();
        assert_eq!(restored.snapshot(), state);
        assert_eq!(state.core.people[1..].iter().filter(|p| p.hunger == 3).count(), 1);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn autonomous_work_respects_individual_claim_choices_but_explicit_work_can_take_inputs() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.people[1].willing_to_work = true;
                let mut third = initial.people[1].clone();
                third.id = 3;
                initial.people.push(third);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let claims = game_economy_claims::Claims {
                    claims: vec![game_economy_claims::Claim {
                        person: 1,
                        region: 1,
                        good: 1,
                    }],
                    ..Default::default()
                };
                let auto = game_autowork::Autowork {
                    next_id: 2,
                    requests: None,
                    policies: vec![
                        game_autowork::Policy {
                            person: 2,
                            recipe: 1,
                            enabled: true,
                            disregard_claims: false,
                        },
                        game_autowork::Policy {
                            person: 3,
                            recipe: 1,
                            enabled: true,
                            disregard_claims: true,
                        },
                    ],
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: Some(auto),
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    food_search: None,
                    claims: Some(claims),
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut manual = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                assert_eq!(
                    manual
                        .start_chosen_work(&[(
                            Start {
                                id: 2,
                                worker: 2,
                                region: 1,
                                recipe: 1,
                                units: 1
                            },
                            1
                        )])
                        .unwrap(),
                    vec![(2, true)]
                );
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let before = host.snapshot();
                assert_eq!(
                    host.preview_autonomous_work(&[], 1)
                        .unwrap()
                        .iter()
                        .map(|row| row.person)
                        .collect::<Vec<_>>(),
                    vec![3]
                );
                assert_eq!(host.snapshot(), before);
                assert_eq!(host.start_autonomous_work(&[], 1).unwrap(), vec![(2, true)]);
                let state = host.snapshot();
                assert_eq!(state.core.physical.work[1].job.worker, 3);
                let claims = state.claims.as_ref().unwrap();
                assert_eq!(claims.events.len(), 1);
                assert_eq!((claims.events[0].claimant, claims.events[0].person), (1, 3));
                state
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual partial-interval transfer scaling benchmark"]
fn interval_shared_transfer_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(count > 0);
    let mut initial = fixture();
    let autonomous = std::env::var_os("LEGACY_AUTO_MEALS").is_some();
    let eat = autonomous || std::env::var_os("LEGACY_MEALS").is_some();
    if eat {
        initial.physical.goods[0].food = Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: Default::default(),
            health_effect: 0,
            shelf_days: None,
        });
    }
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut p = person.clone();
            p.id = id;
            p.seek_meals = autonomous;
            p
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: count,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    initial
        .physical
        .custody
        .containers
        .extend((1..=count).map(|id| Container::new(Place::Person(id), 1, vec![]).unwrap()));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let actions: Vec<_> = (1..=count)
        .map(|id| game_lots::Transaction {
            id,
            movements: vec![game_lots::Movement {
                batch: None,
                id,
                from: Place::Stock { region: 1, good: 1 },
                to: Some(Place::Person(id)),
                good: 1,
                quantity: 1,
                item: None,
            }],
            creations: vec![],
        })
        .collect();
    let meals: Vec<_> = (1..=count)
        .map(|id| game_lot_diet::Meal {
            action: id,
            person: id,
            good: 1,
        })
        .collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            let mut meal_samples = Vec::new();
            for round in 0..4 {
                let mut core = CoreInterval::begin(initial.clone(), &[(1, 1)]).unwrap();
                core.progress(300).unwrap();
                let start = std::time::Instant::now();
                let outcomes = core.transfer_goods(0, 300, &actions).unwrap();
                let elapsed = start.elapsed().as_secs_f64();
                assert_eq!(
                    outcomes
                        .transactions
                        .iter()
                        .filter(|row| row.accepted)
                        .count(),
                    count as usize
                );
                if eat {
                    let start = std::time::Instant::now();
                    let outcomes = if autonomous {
                        let (chosen, draft) = core.prepare_autonomous_meals(&[]).unwrap().unwrap();
                        assert_eq!(chosen.len(), count as usize);
                        core.commit_meals(draft).unwrap()
                    } else {
                        core.eat(0, 300, &meals).unwrap()
                    };
                    let elapsed = start.elapsed().as_secs_f64();
                    assert_eq!(
                        outcomes
                            .transactions
                            .iter()
                            .filter(|row| row.accepted)
                            .count(),
                        count as usize
                    );
                    if round > 0 {
                        meal_samples.push(elapsed);
                    }
                }
                if round == 3 {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&core.snapshot())
                        .unwrap()
                        .hash(&mut hash);
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} transfers={count} elapsed={:.6}",
                samples[1]
            );
            if eat {
                meal_samples.sort_by(f64::total_cmp);
                println!(
                    "workers={workers} meals={count} autonomous={autonomous} elapsed={:.6}",
                    meal_samples[1]
                );
            }
            #[cfg(feature = "profile")]
            if std::env::var_os("LEGACY_PROFILE").is_some() {
                for (name, sample) in game_diagnostics::snapshot() {
                    if name.starts_with("core.meal.") || name.starts_with("physical.") {
                        println!(
                            "{name}: {:.3} ms/call",
                            sample.nanoseconds as f64 / sample.calls as f64 / 1_000_000.0
                        );
                    }
                }
            }
        });
}

#[test]
#[ignore = "manual identified meal owner scaling benchmark"]
fn interval_identified_meals_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let diners = std::env::var("LEGACY_MEALS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(count);
    assert!((1..=count).contains(&diners));
    let mut initial = fixture();
    initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
        portion: 1,
        hunger_relief: 1,
        nutrients: Default::default(),
        health_effect: 0,
        shelf_days: None,
    });
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut row = person.clone();
            row.id = id;
            row
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial
        .physical
        .custody
        .containers
        .extend((1..=diners).map(|id| {
            Container::new(
                Place::Person(id),
                1,
                vec![Lot {
                    batch: None,
                    item: Some(id),
                    good: 2,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap()
        }));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let owner = game_economy_work::tool_wear::ToolWear {
        next_item: diners + 1,
        rules: vec![game_economy_work::tool_wear::Rule {
            good: 2,
            durability: 10,
            wear: 1,
            repair_good: 1,
            repair_quantity: 1,
        }],
        conditions: (1..=diners)
            .map(|item| game_economy_work::tool_wear::Condition {
                item,
                good: 2,
                damage: 0,
            })
            .collect(),
        repairs: vec![],
        events: vec![],
    };
    let meals: Vec<_> = (1..=diners)
        .map(|id| game_lot_diet::Meal {
            action: id,
            person: id,
            good: 2,
        })
        .collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            for round in 0..4 {
                let mut core = CoreInterval::begin(initial.clone(), &[(1, 1)]).unwrap();
                core.progress(300).unwrap();
                let start = std::time::Instant::now();
                let draft = core.prepare_meals(0, 300, &meals).unwrap().unwrap();
                let next_owner = owner
                    .stage_identified_outputs(&[], owner.next_item, draft.item_updates())
                    .unwrap();
                core.commit_meals(draft).unwrap();
                let elapsed = start.elapsed().as_secs_f64();
                assert!(next_owner.conditions.is_empty());
                if round == 3 {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&(core.snapshot(), &next_owner))
                        .unwrap()
                        .hash(&mut hash);
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} people={count} identified_meals={diners} elapsed={:.6}",
                samples[1]
            );
        });
}

#[test]
#[ignore = "manual saved core host work scaling benchmark"]
fn core_host_autonomous_work_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let personality_work = std::env::var_os("LEGACY_PERSONALITY_WORK").is_some();
    let skilled = std::env::var_os("LEGACY_SKILLED_AUTOWORK").is_some();
    let goal_planning = std::env::var_os("LEGACY_GOAL_PLANNING").is_some();
    let goal_setbacks = std::env::var_os("LEGACY_GOAL_SETBACKS").is_some() || goal_planning;
    let scheduled = std::env::var_os("LEGACY_SCHEDULED").is_some();
    let continuous = std::env::var_os("LEGACY_CONTINUOUS").is_some();
    let chosen = std::env::var_os("LEGACY_CHOSEN").is_some();
    assert!(
        [scheduled, continuous, chosen]
            .iter()
            .filter(|&&value| value)
            .count()
            <= 1
    );
    assert!(count > 1);
    let mut initial = fixture();
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut row = person.clone();
            row.id = id;
            row.willing_to_work = !chosen;
            row
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        if goal_setbacks {
            vec![]
        } else {
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: (count - 1) * 2,
                freshness: Default::default(),
                expires_at: None,
            }]
        },
    )
    .unwrap();
    if goal_planning {
        initial.physical.recipes.push(Recipe {
            id: 2,
            name: "make input".into(),
            ticks: 1,
            inputs: vec![Amount {
                good: 2,
                quantity: 1,
            }],
            outputs: vec![Amount {
                good: 1,
                quantity: 2,
            }],
        });
        let stock = initial
            .physical
            .custody
            .containers
            .iter_mut()
            .find(|row| row.place == (Place::Stock { region: 1, good: 2 }))
            .unwrap();
        *stock = Container::new(
            stock.place,
            count,
            vec![Lot {
                batch: None,
                item: None,
                good: 2,
                quantity: count - 1,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap();
    }
    let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
        core: initial,
        tool_wear: None,
        opinions: None,
        dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None,
        goals: goal_setbacks.then(|| game_goals::Goals {
            review_clock: None,
            retry_interval: 1,
            plan_inputs: goal_planning,
            investigation: None,
            people: (2..=count)
                .map(|person| game_goals::Goal {
                    person,
                    recipe: 1,
                    priority: 1,
                    target: 1,
                    progress: 0,
                    next_review: 0,
                    enabled: true,
                    recognize_help: false,
                })
                .collect(),
            events: vec![],
        }),
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: skilled.then(|| game_economy::core_interval::CoreSkills {
            practice_period_millis: None,
            owner: game_economy_skills::Skills { rules: vec![game_economy_skills::Rule { recipe: 1, completions_per_level: 1, max_level: 5, work_per_level: 1, practice_each_tick: false }], aliases: vec![], catalog_training: None,
                records: (2..=count).map(|person| serde_json::from_value(serde_json::json!({"person":person,"recipe":1,"completions":1,"credited_jobs":[{"job":person,"finished_at":0}]})).unwrap()).collect(),
                events: vec![], lessons: vec![], teachers: vec![], recipe_knowledge: None, inherit_teachers: false }, practiced: vec![], completed: vec![], invoked_work: None,
        }),
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None, personality: personality_work.then(|| game_economy_dynamics::personality::Personality {
            social_urgency_per_isolation: 0, inherit_births: false,
            people: (2..=count).map(|person| game_economy_dynamics::personality::Person { person, sociability: 1000, diligence: if person % 2 == 0 { 0 } else { 1000 } }).collect(),
        }),
        claims: None,
        food_search: None,
        schedule: None,
        autowork: Some(game_autowork::Autowork {
            next_id: 2,
            policies: (2..=if goal_setbacks { 1 } else { count })
                .map(|person| game_autowork::Policy {
                    person,
                    recipe: 1,
                    enabled: true,
                    disregard_claims: false,
                })
                .collect(),
            requests: None,
        }),
    };
    let chosen_requests: Vec<_> = (2..=count)
        .map(|id| {
            (
                Start {
                    id,
                    worker: id,
                    region: 1,
                    recipe: 1,
                    units: 1,
                },
                1,
            )
        })
        .collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            for round in 0..4 {
                let mut host = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                host.progress(400).unwrap();
                if scheduled || continuous {
                    host.enable_schedule(200, 1).unwrap();
                }
                let start = std::time::Instant::now();
                let outcomes = if continuous {
                    let run = host.advance_continuous(1500, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    assert_eq!((run.elapsed_millis, run.decisions, run.boundaries), (1500, 8, 1));
                    run.events.into_iter().find_map(|event| match event {
                        game_economy::core_interval::CoreRunEvent::Starts(rows) => Some(rows),
                        _ => None,
                    }).unwrap()
                } else if scheduled {
                    let run = host.advance_scheduled(500, &[]).unwrap();
                    assert_eq!(run.failure, None);
                    assert_eq!((run.elapsed_millis, run.decisions), (500, 3));
                    run.events
                        .into_iter()
                        .find_map(|event| match event {
                            game_economy::core_interval::CoreRunEvent::Starts(rows) => Some(rows),
                            _ => None,
                        })
                        .unwrap()
                } else if chosen {
                    host.start_chosen_work(&chosen_requests).unwrap()
                } else {
                    host.start_autonomous_work(&[], 1).unwrap()
                };
                let elapsed = start.elapsed().as_secs_f64();
                assert_eq!(
                    outcomes.iter().filter(|row| row.1).count(),
                    if goal_setbacks && !goal_planning { 0 } else if personality_work { ((count - 1) / 2) as usize } else { (count - 1) as usize }
                );
                if skilled && !goal_setbacks && !scheduled && !continuous { assert_eq!(host.snapshot().core.physical.work_interval.as_ref().unwrap().rates.iter().filter(|row| row.1 == 2).count(), (count - 1) as usize); }
                if goal_setbacks { assert_eq!(host.snapshot().goal_setbacks.len(), if goal_planning { 0 } else { (count - 1) as usize }); }
                if round == 3 {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&host.snapshot())
                        .unwrap()
                        .hash(&mut hash);
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} host_autonomous_starts={} scheduled={scheduled} continuous={continuous} chosen={chosen} elapsed={:.6}",
                if personality_work { (count - 1) / 2 } else { count - 1 },
                samples[1]
            );
        });
}

#[test]
#[ignore = "manual scheduled personal work-request scaling benchmark"]
fn core_host_work_requests_benchmark() {
    use game_autowork::requests::{OfferValue, Preference, Request, Requests};
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let use_offers = std::env::var_os("LEGACY_OFFERS").is_some();
    let request_claims = std::env::var_os("LEGACY_REQUEST_CLAIMS").is_some();
    assert!(count > 1);
    let mut initial = fixture();
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut row = person.clone();
            row.id = id;
            row.willing_to_work = false;
            row
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: (count - 1) * 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let requests = Requests {
        next_id: count,
        elapsed: None,
        inherit_births: false,
        memory_limit: 0,
        work_links: vec![],
        memories: vec![],
        preferences: (2..=count)
            .map(|person| Preference {
                person,
                effort: 1,
                help_value: 0,
                affinity_weight: 0,
                trust_weight: 0,
                hunger_weight: 0,
                offer_value: use_offers.then_some(OfferValue {
                    good: 2,
                    value_per_unit: 1,
                    max_quantity: 1,
                }),
                disregard_claims: request_claims,
            })
            .collect(),
        askers: vec![],
        pending: (2..=count)
            .map(|worker| Request {
                elapsed: None,
                id: worker - 1,
                requester: 1,
                worker,
                region: 1,
                recipe: 1,
                created_at: 0,
                expires: 5,
            })
            .collect(),
        events: vec![],
    };
    let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1})).unwrap();
    let opinions = game_opinions::Opinions {
        rules,
        sensitivities: Default::default(),
        records: (2..=count)
            .map(|observer| game_opinions::Opinion {
                observer,
                target: 1,
                trust: 0,
                fear: 2,
                obligation: 0,
                affinity: 0,
            })
            .collect(),
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: Some(game_autowork::Autowork {
            next_id: 2,
            policies: vec![],
            requests: Some(requests),
        }),
        tool_wear: None,
        opinions: (!use_offers).then_some(opinions),
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: use_offers.then(|| game_agreements::Agreements {
            lending: None,
            time_unit_millis: None,
            next_id: count,
            policies: vec![],
            offering: vec![],
            work_offering: vec![],
            bulk_debtors: vec![],
            related_deliveries: vec![],
            contracts: (2..=count)
                .map(|creditor| game_agreements::Contract {
                    id: creditor - 1,
                    debtor: 1,
                    creditor,
                    good: 2,
                    quantity: 1,
                    delivered: 0,
                    due: 5,
                    status: game_agreements::Status::Proposed,
                })
                .collect(),
            events: vec![],
        }),
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: request_claims.then(|| game_economy_claims::Claims {
            claims: vec![game_economy_claims::Claim {
                person: 1,
                region: 1,
                good: 1,
            }],
            ..Default::default()
        }),
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            for round in 0..4 {
                let mut host = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                let start = std::time::Instant::now();
                let result = host.respond_to_work_requests(&[], 1).unwrap();
                let elapsed = start.elapsed().as_secs_f64();
                assert_eq!(result.events.len(), (count - 1) as usize);
                if round == 3 {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&host.snapshot())
                        .unwrap()
                        .hash(&mut hash);
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} requests={} elapsed={:.6}",
                count - 1,
                samples[1]
            );
        });
}

#[test]
fn interval_abandonment_stops_progress_and_returns_real_inputs_at_boundary() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = CoreInterval::begin(fixture(), &[(1, 1)]).unwrap();
                core.progress(300).unwrap();
                let before = core.snapshot();
                assert!(core.abandon_work(0, 299, &[(1, 1)]).is_err());
                assert!(core.abandon_work(0, 300, &[(1, 2)]).is_err());
                assert!(core.abandon_work(0, 300, &[(1, 1), (1, 1)]).is_err());
                assert_eq!(core.snapshot(), before);
                core.abandon_work(0, 300, &[(1, 1)]).unwrap();
                let stopped = core.snapshot();
                assert_eq!(
                    stopped.physical.work[0].phase,
                    game_lot_runtime::Phase::Returning
                );
                assert!(
                    stopped
                        .physical
                        .work_interval
                        .as_ref()
                        .unwrap()
                        .rates
                        .is_empty()
                );
                let input = stopped
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::JobInput(1))
                    .unwrap();
                assert_eq!(input.lots[0].quantity, 2);
                let saved = serde_json::to_string(&stopped).unwrap();
                let mut core = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                core.progress(700).unwrap();
                assert_eq!(
                    core.snapshot().physical.work[0].job.remaining,
                    stopped.physical.work[0].job.remaining
                );
                let events = core.settle().unwrap();
                assert_eq!(events.returned, vec![1]);
                assert!(events.finished.is_empty());
                let result = core.snapshot();
                let stock = result
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                assert_eq!(stock.lots[0].quantity, 2);
                (result, events)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn abandoning_interval_work_frees_the_worker_without_freeing_reserved_goods() {
    let mut initial = fixture();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
    core.progress(300).unwrap();
    core.abandon_work(0, 300, &[(1, 1)]).unwrap();
    let start = Start {
        id: 2,
        worker: 1,
        region: 1,
        recipe: 1,
        units: 1,
    };
    assert_eq!(
        core.start_work(0, 300, &[(start, 1)]).unwrap(),
        vec![(2, true)]
    );
    let snapshot = core.snapshot();
    assert_eq!(
        snapshot.physical.work[0].phase,
        game_lot_runtime::Phase::Returning
    );
    assert_eq!(
        snapshot.physical.work[1].phase,
        game_lot_runtime::Phase::Working
    );
    assert_eq!(snapshot.physical.work_interval.unwrap().rates, vec![(2, 1)]);
    assert_eq!(
        snapshot
            .physical
            .custody
            .containers
            .iter()
            .find(|row| row.place == Place::JobInput(1))
            .unwrap()
            .used,
        2
    );
    assert_eq!(
        snapshot
            .physical
            .custody
            .containers
            .iter()
            .find(|row| row.place == Place::JobInput(2))
            .unwrap()
            .used,
        2
    );
}

#[test]
fn local_interval_transfer_moves_real_custody_and_preserves_inflight_work() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.travel = None;
                initial.physical.custody.containers.extend([
                    Container::new(
                        Place::Person(1),
                        5,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                    Container::new(Place::Person(2), 5, vec![]).unwrap(),
                ]);
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress(300).unwrap();
                let action = game_lots::Transaction {
                    id: 1,
                    movements: vec![game_lots::Movement {
                        batch: None,
                        id: 1,
                        from: Place::Person(1),
                        to: Some(Place::Person(2)),
                        good: 1,
                        quantity: 1,
                        item: None,
                    }],
                    creations: vec![],
                };
                let before = core.snapshot();
                assert!(
                    core.transfer_goods(0, 299, std::slice::from_ref(&action))
                        .is_err()
                );
                let mut invalid = action.clone();
                invalid.movements[0].to = Some(Place::Stock { region: 2, good: 1 });
                assert!(core.transfer_goods(0, 300, &[invalid]).is_err());
                let mut invalid = action.clone();
                invalid.movements[0].to = None;
                assert!(core.transfer_goods(0, 300, &[invalid]).is_err());
                let mut invalid = action.clone();
                invalid.creations.push(game_lots::Creation {
                    id: 2,
                    to: Place::Person(2),
                    lot: Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    },
                });
                assert!(core.transfer_goods(0, 300, &[invalid]).is_err());
                assert_eq!(core.snapshot(), before);
                assert!(
                    core.transfer_goods(0, 300, std::slice::from_ref(&action))
                        .unwrap()
                        .transactions[0]
                        .accepted
                );
                assert!(!core.transfer_goods(0, 300, &[action]).unwrap().transactions[0].accepted);
                let saved = core.snapshot();
                assert_eq!(
                    saved.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 1)]
                );
                assert_eq!(
                    saved
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(2))
                        .unwrap()
                        .used,
                    1
                );
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                core.progress(700).unwrap();
                let events = core.settle().unwrap();
                assert_eq!(events.finished, vec![1]);
                (core.snapshot(), events)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn elapsed_regional_exposure_schedules_shelter_rotation_and_stops_fatal_work() {
    fn run(quantum: u64, chunk: u64) -> (Vec<u32>, u64) {
        let mut core = fixture();
        core.physical.tick_millis = quantum;
        core.physical.work_rate_period_millis = Some(1000);
        core.people[0].health = 1;
        core.people[1].health = 6;
        core.people[1].region = Some(1);
        core.travel = None;
        core.nutrition = None;
        core.pending_food.clear();
        core.rules.hunger_per_tick = 0;
        core.rules.starvation_damage = 0;
        let state: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
            "core": core,
            "environment": { "exposure_period_millis": 125, "regions": [
                { "region": 1, "damage": 2, "shelter": 1, "shelter_reduction": 2 }
            ] }
        }))
        .unwrap();
        let mut host = CoreHost::begin(state, &[(1, 1)]).unwrap();
        if quantum > 125 {
            assert!(host.next_deadline(None).unwrap().exposure);
        }
        let mut elapsed = 0;
        for end in [125, 250] {
            while elapsed < end {
                let advanced = host.progress(chunk.min(end - elapsed)).unwrap();
                assert!(advanced > 0);
                elapsed += advanced;
                if elapsed % quantum == 0 {
                    host.settle().unwrap();
                    host = CoreHost::begin(host.snapshot(), &[(1, 1)]).unwrap();
                }
            }
            if end == 125 {
                let snapshot = host.snapshot();
                assert_eq!(snapshot.core.people[0].health, 1);
                assert_eq!(snapshot.core.people[1].health, 4);
                host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
            }
        }
        let snapshot = host.snapshot();
        assert!(
            snapshot
                .core
                .physical
                .work_interval
                .unwrap()
                .rates
                .is_empty()
        );
        (
            snapshot.core.people.into_iter().map(|p| p.health).collect(),
            snapshot.core.physical.work[0].progress_remainder,
        )
    }
    assert_eq!(run(1000, 250), (vec![0, 4], 250));
    assert_eq!(run(80, 37), run(1000, 250));
}

#[test]
fn elapsed_recovery_uses_actual_rested_time_across_boundary_changes() {
    fn run(quantum: u64, chunk: u64) -> u32 {
        let mut core = fixture();
        core.physical.tick_millis = quantum;
        core.people[0].health = 90;
        core.people[0].controlled = true;
        core.people[1].region = Some(1);
        core.travel = None;
        core.nutrition = None;
        core.pending_food.clear();
        core.rules.hunger_per_tick = 0;
        core.rules.starvation_damage = 0;
        let state: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
            "core": core,
            "fatigue": timed_fatigue(),
            "recovery": { "health_per_interval": 2, "rest_bonus": 8, "max_hunger": 100,
                "elapsed": { "period_millis": 500 } }
        }))
        .unwrap();
        let mut host = CoreHost::begin(state, &[]).unwrap();
        host.set_controlled_rest(1, true).unwrap();
        let mut elapsed = 0;
        for end in [250, 499, 500] {
            while elapsed < end {
                let advanced = host.progress(chunk.min(end - elapsed)).unwrap();
                assert!(advanced > 0);
                elapsed += advanced;
                if elapsed % quantum == 0 {
                    host.settle().unwrap();
                    host = CoreHost::begin(host.snapshot(), &[]).unwrap();
                }
            }
            if end == 250 {
                let snapshot = host.snapshot();
                assert_eq!(
                    snapshot
                        .recovery
                        .as_ref()
                        .unwrap()
                        .elapsed
                        .as_ref()
                        .unwrap()
                        .rest,
                    [(1, 250)]
                );
                host = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&snapshot).unwrap()).unwrap(),
                )
                .unwrap();
                host.set_controlled_rest(1, false).unwrap();
            }
            if end < 500 {
                assert_eq!(host.snapshot().core.people[0].health, 90);
            }
        }
        let snapshot = host.snapshot();
        assert!(snapshot.recovery.unwrap().elapsed.unwrap().rest.is_empty());
        snapshot.core.people[0].health
    }
    assert_eq!(run(1000, 500), 96);
    assert_eq!(run(300, 37), 96);
}

#[test]
fn elapsed_metabolism_is_independent_of_boundaries_and_resume() {
    fn run(quantum: u64, chunk: u64, workers: usize) -> (game_nutrition::Nutrition, Vec<Person>) {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut opening = fixture();
                opening.physical.tick_millis = quantum;
                opening.pending_food.clear();
                opening.rules.hunger_per_tick = 0;
                opening.rules.starvation_damage = 0;
                opening.travel = None;
                opening.people[1].region = Some(1);
                let rules = &mut opening.nutrition.as_mut().unwrap().rules;
                rules.interval = 0;
                rules.interval_millis = Some(125);
                rules.deficiency_damage = 1;
                rules.minimum = [1; 6];
                let mut core = CoreInterval::begin(opening, &[]).unwrap();
                let mut elapsed = 0;
                while elapsed < 375 {
                    let advanced = core.progress(chunk.min(375 - elapsed)).unwrap();
                    assert!(advanced > 0);
                    elapsed += advanced;
                    if elapsed == 125 {
                        let saved = serde_json::to_string(&core.snapshot()).unwrap();
                        core = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                    }
                    if core.elapsed_millis() == Some(quantum) {
                        core.settle().unwrap();
                        core = CoreInterval::begin(core.snapshot(), &[]).unwrap();
                    }
                }
                let saved = core.snapshot();
                assert_eq!(saved.people[0].health, 98);
                assert_eq!(saved.nutrition.as_ref().unwrap().people[0].reserves, [0; 6]);
                (saved.nutrition.unwrap(), saved.people)
            })
    }
    assert_eq!(run(1000, 375, 1), run(80, 31, 4));
}

#[test]
fn elapsed_food_credits_nutrients_before_metabolism_and_deficiency_stops_work() {
    let mut opening = fixture();
    opening.pending_food.clear();
    opening.rules.hunger_per_tick = 0;
    opening.rules.starvation_damage = 0;
    opening.people[0].health = 1;
    let rules = &mut opening.nutrition.as_mut().unwrap().rules;
    rules.interval = 0;
    rules.interval_millis = Some(125);
    rules.minimum = [2, 0, 0, 0, 0, 0];
    rules.deficiency_damage = 1;
    opening.physical.goods[1].food = Some(game_production_model::FoodProfile {
        portion: 1,
        hunger_relief: 1,
        nutrients: [("energy".to_owned(), 1)].into(),
        health_effect: 0,
        shelf_days: None,
    });
    opening.physical.custody.containers.push(
        Container::new(
            Place::Person(1),
            2,
            vec![Lot {
                batch: None,
                item: None,
                good: 2,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap(),
    );
    opening
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let mut core = CoreInterval::begin(opening, &[(1, 1)]).unwrap();
    assert!(core.next_deadline(None).unwrap().nutrition);
    assert_eq!(core.progress(124).unwrap(), 124);
    let meal = game_lot_diet::Meal {
        action: 1,
        person: 1,
        good: 2,
    };
    assert!(core.eat(0, 124, &[meal]).unwrap().transactions[0].accepted);
    let fed = core.snapshot();
    assert_eq!(fed.nutrition.as_ref().unwrap().people[0].reserves[0], 3);
    assert!(fed.pending_food.is_empty());
    assert!(!core.eat(0, 124, &[meal]).unwrap().transactions[0].accepted);
    assert_eq!(core.snapshot().nutrition, fed.nutrition);
    assert_eq!(core.progress(126).unwrap(), 1);
    assert_eq!(core.snapshot().people[0].health, 1);
    assert_eq!(core.progress(126).unwrap(), 125);
    let saved = core.snapshot();
    assert_eq!(saved.people[0].health, 0);
    assert_eq!(saved.physical.work[0].progress_remainder, 250);
    assert!(saved.physical.work_interval.unwrap().rates.is_empty());
}

#[test]
fn delayed_food_health_survives_settlement_and_interrupts_work_once() {
    fn run(quantum: u64, chunk: u64) -> u64 {
        let mut opening = fixture();
        opening.physical.tick_millis = quantum;
        opening.physical.work_rate_period_millis = Some(1000);
        opening.pending_food.clear();
        opening.rules.hunger_per_tick = 0;
        opening.rules.starvation_damage = 0;
        opening.people[0].health = 1;
        let rules = &mut opening.nutrition.as_mut().unwrap().rules;
        rules.interval = 0;
        rules.interval_millis = Some(1000);
        rules.health_effect_delay_millis = Some(350);
        opening.physical.goods[1].food = Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: [("energy".to_owned(), 1)].into(),
            health_effect: -1,
            shelf_days: None,
        });
        opening.physical.custody.containers.push(
            Container::new(
                Place::Person(1),
                2,
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 2,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap(),
        );
        opening
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
        let mut core = CoreInterval::begin(opening, &[(1, 1)]).unwrap();
        assert_eq!(core.progress(50).unwrap(), 50);
        let meal = game_lot_diet::Meal {
            action: 1,
            person: 1,
            good: 2,
        };
        assert!(core.eat(0, 50, &[meal]).unwrap().transactions[0].accepted);
        assert_eq!(core.snapshot().pending_food[0].at_millis, Some(400));
        let mut elapsed = 50;
        for end in [200, 399, 400] {
            while elapsed < end {
                let step = core.progress(chunk.min(end - elapsed)).unwrap();
                assert!(step > 0);
                elapsed += step;
                if elapsed % quantum == 0 {
                    core.settle().unwrap();
                    core = CoreInterval::begin(core.snapshot(), &[(1, 1)]).unwrap();
                }
            }
            if end < 400 {
                let state = core.snapshot();
                assert_eq!(state.people[0].health, 1);
                assert_eq!(state.pending_food.len(), 1);
                core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
            }
            if end == 399 {
                assert!(core.next_deadline(None).unwrap().food_health);
            }
        }
        let state = core.snapshot();
        assert_eq!(state.people[0].health, 0);
        assert!(state.pending_food.is_empty());
        assert!(state.physical.work_interval.unwrap().rates.is_empty());
        state.physical.work[0].progress_remainder
    }
    assert_eq!(run(1000, 1000), 400);
    assert_eq!(run(180, 37), 400);
}

#[test]
fn interval_meals_consume_real_food_and_apply_effects_at_the_right_time() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
                    portion: 1,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: -3,
                    shelf_days: None,
                });
                initial.physical.custody.containers.extend([
                    Container::new(
                        Place::Person(1),
                        2,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                    Container::new(Place::Person(2), 2, vec![]).unwrap(),
                ]);
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                initial.nutrition = None;
                initial.pending_food.clear();
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress(500).unwrap();
                let meals = [
                    game_lot_diet::Meal {
                        action: 1,
                        person: 1,
                        good: 2,
                    },
                    game_lot_diet::Meal {
                        action: 2,
                        person: 2,
                        good: 2,
                    },
                ];
                let before = core.snapshot();
                assert!(core.eat(0, 499, &meals).is_err());
                assert!(
                    core.eat(
                        0,
                        500,
                        &[game_lot_diet::Meal {
                            action: 3,
                            person: 1,
                            good: 1
                        }]
                    )
                    .is_err()
                );
                assert_eq!(core.snapshot(), before);
                let outcomes = core.eat(0, 500, &meals).unwrap();
                assert!(outcomes.transactions[0].accepted);
                assert!(!outcomes.transactions[1].accepted);
                let saved = core.snapshot();
                assert_eq!(
                    (saved.people[0].hunger, saved.people[0].hunger_remainder),
                    (1, 500)
                );
                assert_eq!(saved.people[0].health, 100);
                assert_eq!(saved.pending_food.len(), 1);
                assert_eq!(saved.pending_food[0].at, 1);
                assert_eq!(
                    saved
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(1))
                        .unwrap()
                        .used,
                    0
                );
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                core.progress(500).unwrap();
                core.settle().unwrap();
                let result = core.snapshot();
                assert_eq!(result.people[0].hunger, 2);
                assert_eq!(result.people[0].health, 97);
                assert!(result.pending_food.is_empty());
                result
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn identified_meals_stage_item_removal_with_hunger_and_later_production() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[0].seek_meals = true;
                initial.rules.meal_threshold = 2;
                initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
                    portion: 1,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: 0,
                    shelf_days: None,
                });
                initial.physical.custody.containers.push(
                    Container::new(
                        Place::Person(1),
                        2,
                        vec![Lot {
                            batch: None,
                            item: Some(10),
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let mut owner = game_economy_work::tool_wear::ToolWear {
                    next_item: 11,
                    rules: vec![game_economy_work::tool_wear::Rule {
                        good: 2,
                        durability: 10,
                        wear: 1,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![game_economy_work::tool_wear::Condition {
                        item: 10,
                        good: 2,
                        damage: 0,
                    }],
                    repairs: vec![],
                    events: vec![],
                };
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress(400).unwrap();
                let meal = [game_lot_diet::Meal {
                    action: 1,
                    person: 1,
                    good: 2,
                }];
                let before = core.snapshot();
                assert!(core.eat(0, 400, &meal).is_err());
                assert_eq!(core.snapshot(), before);
                let stale = core.prepare_meals(0, 400, &meal).unwrap().unwrap();
                let (chosen, draft) = core.prepare_autonomous_meals(&[]).unwrap().unwrap();
                assert_eq!(
                    chosen.iter().map(|meal| meal.person).collect::<Vec<_>>(),
                    vec![1]
                );
                assert_eq!(draft.item_updates(), &[(10, None)]);
                let next_owner = owner
                    .stage_identified_outputs(&[], owner.next_item, draft.item_updates())
                    .unwrap();
                core.validate_meals(&draft).unwrap();
                assert!(core.commit_meals(draft).unwrap().transactions[0].accepted);
                owner = next_owner;
                assert!(owner.conditions.is_empty());
                let after = core.snapshot();
                assert_eq!(after.people[0].hunger, 1);
                assert!(core.commit_meals(stale).is_err());
                assert_eq!(core.snapshot(), after);
                let saved = serde_json::to_string(&(after, owner)).unwrap();
                let (snapshot, mut owner): (CoreSnapshot, game_economy_work::tool_wear::ToolWear) =
                    serde_json::from_str(&saved).unwrap();
                let mut core = CoreInterval::resume(snapshot).unwrap();
                core.progress(600).unwrap();
                let draft = core
                    .prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &[2],
                        next_item: owner.next_item,
                    }))
                    .unwrap();
                let next_owner = owner
                    .stage_identified_outputs(
                        draft.produced_items(),
                        draft.next_produced_item().unwrap(),
                        draft.item_updates(),
                    )
                    .unwrap();
                core.commit_settlement(draft).unwrap();
                owner = next_owner;
                let result = core.snapshot();
                let physical = Runtime::compile(result.physical.clone()).unwrap();
                assert_eq!(physical.item_place(10), None);
                assert_eq!(physical.item_place(11), Some(Place::JobOutput(1)));
                owner
                    .validate(
                        &physical,
                        &[1, 2].into_iter().collect(),
                        &[1, 2].into_iter().collect(),
                        1,
                    )
                    .unwrap();
                (result, owner)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn autonomous_interval_meals_follow_personal_preferences_and_occupancy() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.rules.meal_threshold = 2;
                initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
                    portion: 2,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: 0,
                    shelf_days: None,
                });
                let mut people: Vec<_> = (1..=5)
                    .map(|id| {
                        let mut p = initial.people[0].clone();
                        p.id = id;
                        p.seek_meals = true;
                        p
                    })
                    .collect();
                people[1].controlled = true;
                people[2].seek_meals = false;
                people[3].hunger = 0;
                initial.people = people;
                initial
                    .physical
                    .custody
                    .containers
                    .extend((1..=5).map(|id| {
                        Container::new(
                            Place::Person(id),
                            2,
                            vec![
                                Lot {
                                    batch: None,
                                    item: None,
                                    good: 2,
                                    quantity: 1,
                                    freshness: Default::default(),
                                    expires_at: Some(1),
                                },
                                Lot {
                                    batch: None,
                                    item: None,
                                    good: 2,
                                    quantity: 1,
                                    freshness: Default::default(),
                                    expires_at: Some(3),
                                },
                            ],
                        )
                        .unwrap()
                    }));
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress(400).unwrap();
                let before = core.snapshot();
                assert!(core.prepare_autonomous_meals(&[2, 1]).is_err());
                assert_eq!(core.snapshot(), before);
                let (meals, draft) = core.prepare_autonomous_meals(&[1]).unwrap().unwrap();
                assert_eq!(
                    meals
                        .iter()
                        .map(|meal| (meal.person, meal.good))
                        .collect::<Vec<_>>(),
                    vec![(5, 2)]
                );
                assert!(draft.item_updates().is_empty());
                assert!(core.commit_meals(draft).unwrap().transactions[0].accepted);
                let after = core.snapshot();
                assert_eq!(after.people[4].hunger, 1);
                assert_eq!(after.people[0].hunger, 2);
                assert!(core.prepare_autonomous_meals(&[1]).unwrap().is_none());
                let saved = serde_json::to_string(&after).unwrap();
                let resumed = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert!(resumed.prepare_autonomous_meals(&[1]).unwrap().is_none());
                resumed.snapshot()
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn autonomous_interval_work_respects_personal_choices_and_real_stock() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.people = (1..=7)
                    .map(|id| {
                        let mut person = initial.people[0].clone();
                        person.id = id;
                        person.willing_to_work = true;
                        person
                    })
                    .collect();
                initial.people[2].willing_to_work = false;
                initial.people[3].controlled = true;
                initial.people[5].hunger = 11;
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut owner = game_autowork::Autowork {
                    next_id: 2,
                    policies: (2..=7)
                        .map(|person| game_autowork::Policy {
                            person,
                            recipe: 1,
                            enabled: person != 5,
                            disregard_claims: false,
                        })
                        .collect(),
                    requests: None,
                };
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress(300).unwrap();
                let before = core.snapshot();
                let owner_before = owner.clone();
                assert!(
                    core.start_autonomous_work(0, 299, &mut owner, &[], 2)
                        .is_err()
                );
                assert!(
                    core.start_autonomous_work(0, 300, &mut owner, &[7, 2], 2)
                        .is_err()
                );
                assert_eq!(core.snapshot(), before);
                assert_eq!(owner, owner_before);
                let mut invalid = owner.clone();
                invalid.policies.push(invalid.policies[0].clone());
                let invalid_before = invalid.clone();
                assert!(
                    core.start_autonomous_work(0, 300, &mut invalid, &[], 2)
                        .is_err()
                );
                assert_eq!(invalid, invalid_before);
                assert_eq!(core.snapshot(), before);
                let opportunities = core
                    .autonomous_work_opportunities(0, 300, &owner, &[], 2)
                    .unwrap();
                assert_eq!(
                    opportunities
                        .iter()
                        .map(|row| row.person)
                        .collect::<Vec<_>>(),
                    vec![2, 7]
                );
                assert_eq!(core.snapshot(), before);
                assert_eq!(
                    core.start_autonomous_work(0, 300, &mut owner, &[], 2)
                        .unwrap(),
                    vec![(2, true)]
                );
                assert_eq!(owner.next_id, 3);
                let after = core.snapshot();
                assert_eq!(
                    after
                        .physical
                        .work
                        .iter()
                        .map(|row| row.job.worker)
                        .collect::<Vec<_>>(),
                    vec![1, 2]
                );
                assert_eq!(
                    after
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                        .unwrap()
                        .used,
                    0
                );
                let saved = serde_json::to_string(&(after, owner)).unwrap();
                let (snapshot, owner): (CoreSnapshot, game_autowork::Autowork) =
                    serde_json::from_str(&saved).unwrap();
                let mut core = CoreInterval::resume(snapshot).unwrap();
                core.progress(500).unwrap();
                assert_eq!(
                    core.publish_early_work().unwrap().unwrap().finished,
                    vec![2]
                );
                (core.snapshot(), owner)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn opening_offset_actions_do_not_receive_prior_progress() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
    let start = Start {
        id: 2,
        worker: 2,
        region: 1,
        recipe: 1,
        units: 1,
    };
    assert_eq!(
        core.start_work(0, 0, &[(start, 2)]).unwrap(),
        vec![(2, true)]
    );
    let snapshot = core.snapshot();
    assert_eq!(snapshot.physical.work[1].job.remaining, 1);
    assert_eq!(snapshot.physical.work[1].progress_remainder, 0);
    core.progress(250).unwrap();
    assert_eq!(core.snapshot().physical.work[1].job.remaining, 1);
    assert_eq!(core.snapshot().physical.work[1].progress_remainder, 500);
}

#[test]
fn saved_core_host_coordinates_personal_work_meals_and_tool_ownership() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[0].willing_to_work = true;
                initial.people[0].seek_meals = true;
                initial.people[1].region = Some(1);
                initial.people[1].willing_to_work = true;
                initial.people[1].seek_meals = true;
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.rules.meal_threshold = 2;
                initial.physical.goods[0].food = Some(game_production_model::FoodProfile {
                    portion: 1,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: 0,
                    shelf_days: None,
                });
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                initial
                    .physical
                    .custody
                    .containers
                    .extend((1..=2).map(|id| {
                        Container::new(
                            Place::Person(id),
                            2,
                            vec![Lot {
                                batch: None,
                                item: None,
                                good: 1,
                                quantity: 1,
                                freshness: Default::default(),
                                expires_at: None,
                            }],
                        )
                        .unwrap()
                    }));
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    schedule: None,
                    autowork: Some(game_autowork::Autowork {
                        next_id: 2,
                        policies: vec![game_autowork::Policy {
                            person: 2,
                            recipe: 1,
                            enabled: true,
                            disregard_claims: false,
                        }],
                        requests: None,
                    }),
                    tool_wear: Some(game_economy_work::tool_wear::ToolWear {
                        next_item: 10,
                        rules: vec![game_economy_work::tool_wear::Rule {
                            good: 2,
                            durability: 10,
                            wear: 1,
                            repair_good: 1,
                            repair_quantity: 1,
                        }],
                        conditions: vec![],
                        repairs: vec![],
                        events: vec![],
                    }),
                };
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.progress(300).unwrap();
                assert_eq!(
                    host.eat_autonomously(&[])
                        .unwrap()
                        .iter()
                        .map(|meal| meal.person)
                        .collect::<Vec<_>>(),
                    vec![2]
                );
                assert!(host.start_autonomous_work(&[2], 2).unwrap().is_empty());
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                host.progress(1).unwrap();
                assert_eq!(host.start_autonomous_work(&[], 2).unwrap(), vec![(2, true)]);
                host.progress(500).unwrap();
                assert_eq!(
                    host.publish_early_work().unwrap().unwrap().finished,
                    vec![2]
                );
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(
                    host.snapshot().tool_wear.as_ref().unwrap().conditions[0].item,
                    10
                );
                host.progress(199).unwrap();
                let events = host.settle().unwrap();
                assert_eq!(events.finished, vec![1]);
                assert_eq!(events.delivered, vec![2]);
                let result = host.snapshot();
                let physical = Runtime::compile(result.core.physical.clone()).unwrap();
                assert_eq!(
                    physical.item_place(10),
                    Some(Place::Stock { region: 1, good: 2 })
                );
                assert_eq!(physical.item_place(11), Some(Place::JobOutput(1)));
                let owner = result.tool_wear.as_ref().unwrap();
                owner
                    .validate(
                        &physical,
                        &[1, 2].into_iter().collect(),
                        &[1, 2].into_iter().collect(),
                        1,
                    )
                    .unwrap();
                assert_eq!(result.autowork.as_ref().unwrap().next_id, 3);
                result
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn externally_chosen_work_does_not_require_willingness_and_can_be_abandoned() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.people[1].willing_to_work = false;
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let owner = game_autowork::Autowork {
        next_id: 2,
        policies: vec![game_autowork::Policy {
            person: 2,
            recipe: 1,
            enabled: true,
            disregard_claims: false,
        }],
        requests: None,
    };
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: Some(owner),
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    host.progress(300).unwrap();
    assert!(host.start_autonomous_work(&[], 1).unwrap().is_empty());
    let request = Start {
        id: 2,
        worker: 2,
        region: 1,
        recipe: 1,
        units: 1,
    };
    assert_eq!(
        host.start_chosen_work(&[(request, 1)]).unwrap(),
        vec![(2, true)]
    );
    host.abandon_work(&[(2, 2)]).unwrap();
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    host.progress(700).unwrap();
    let events = host.settle().unwrap();
    assert_eq!(events.returned, vec![2]);
    assert!(!events.finished.contains(&2));
    let snapshot = host.snapshot();
    assert_eq!(
        snapshot
            .core
            .physical
            .custody
            .containers
            .iter()
            .find(|row| row.place == Place::Stock { region: 1, good: 1 })
            .unwrap()
            .used,
        2
    );
}

#[test]
fn scheduled_requests_use_directed_fear_and_obligation_without_binding_work() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                use game_autowork::requests::{Outcome, Preference, Request, Requests};
                let mut initial = fixture();
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.people = (1..=6)
                    .map(|id| {
                        let mut person = initial.people[0].clone();
                        person.id = id;
                        person.region = Some(if id == 5 { 2 } else { 1 });
                        person.willing_to_work = false;
                        person
                    })
                    .collect();
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 4,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let preferences = (2..=4)
                    .map(|person| Preference {
                        person,
                        effort: 5,
                        help_value: 0,
                        affinity_weight: 0,
                        trust_weight: 0,
                        hunger_weight: 0,
                        offer_value: None,
                        disregard_claims: false,
                    })
                    .collect();
                let request = |id, requester, worker| Request {
                    elapsed: None,
                    id,
                    requester,
                    worker,
                    region: 1,
                    recipe: 1,
                    created_at: 0,
                    expires: 5,
                };
                let requests = Requests {
                    elapsed: None,
                    next_id: 5,
                    inherit_births: false,
                    memory_limit: 4,
                    work_links: vec![],
                    memories: vec![],
                    preferences,
                    askers: vec![],
                    pending: vec![
                        request(1, 5, 2),
                        request(2, 1, 2),
                        request(3, 6, 3),
                        request(4, 1, 4),
                    ],
                    events: vec![],
                };
                let auto = game_autowork::Autowork {
                    next_id: 2,
                    policies: vec![],
                    requests: Some(requests),
                };
                let opinions: game_opinions::Opinions = serde_json::from_value(serde_json::json!({
            "rules": {"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
            "records": [
                {"observer":2,"target":1,"trust":0,"fear":10},
                {"observer":4,"target":1,"trust":0,"obligation":10}
            ]
        })).unwrap();
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: Some(auto),
                    tool_wear: None,
                    opinions: Some(opinions.clone()),
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    schedule: None,
                };
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(500, 1).unwrap();
                let run = host.advance_scheduled(0, &[]).unwrap();
                assert_eq!(run.failure, None);
                let events = run
                    .events
                    .iter()
                    .find_map(|event| match event {
                        game_economy::core_interval::CoreRunEvent::Requests(events) => Some(events),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(
                    events
                        .iter()
                        .map(|event| (event.request, event.outcome.clone()))
                        .collect::<Vec<_>>(),
                    vec![
                        (2, Outcome::Started { job: 2 }),
                        (3, Outcome::Refused),
                        (4, Outcome::Started { job: 3 })
                    ]
                );
                let started = host.snapshot();
                assert_eq!(started.opinions.as_ref(), Some(&opinions));
                assert_eq!(
                    started
                        .autowork
                        .as_ref()
                        .unwrap()
                        .requests
                        .as_ref()
                        .unwrap()
                        .pending
                        .iter()
                        .map(|request| request.id)
                        .collect::<Vec<_>>(),
                    vec![1]
                );
                let saved = serde_json::to_string(&started).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_scheduled(100, &[]).unwrap().failure, None);
                host.abandon_work(&[(3, 4)]).unwrap();
                let after_stop = host.snapshot();
                let owner = after_stop
                    .autowork
                    .as_ref()
                    .unwrap()
                    .requests
                    .as_ref()
                    .unwrap();
                assert!(!owner.work_links.iter().any(|link| link.job == 3));
                assert!(owner.memories.iter().any(|memory| memory.observer == 1
                    && memory.worker == 4
                    && memory.failures == 1));
                let saved = serde_json::to_string(&after_stop).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let run = host.advance_continuous(900, &[]).unwrap();
                assert_eq!(run.failure, None);
                let snapshot = host.snapshot();
                let owner = snapshot
                    .autowork
                    .as_ref()
                    .unwrap()
                    .requests
                    .as_ref()
                    .unwrap();
                assert!(owner.memories.iter().any(|memory| memory.observer == 1
                    && memory.worker == 2
                    && memory.successes == 1));
                assert_eq!(snapshot.opinions.as_ref(), Some(&opinions));
                snapshot
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn willing_request_response_with_missing_stock_remains_pending() {
    use game_autowork::requests::{Preference, Request, Requests};
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let requests = Requests {
        elapsed: None,
        next_id: 2,
        inherit_births: false,
        memory_limit: 4,
        work_links: vec![],
        memories: vec![],
        preferences: vec![Preference {
            person: 2,
            effort: 0,
            help_value: 1,
            affinity_weight: 0,
            trust_weight: 0,
            hunger_weight: 0,
            offer_value: None,
            disregard_claims: false,
        }],
        askers: vec![],
        pending: vec![Request {
            elapsed: None,
            id: 1,
            requester: 1,
            worker: 2,
            region: 1,
            recipe: 1,
            created_at: 0,
            expires: 5,
        }],
        events: vec![],
    };
    let auto = game_autowork::Autowork {
        next_id: 2,
        policies: vec![],
        requests: Some(requests),
    };
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: Some(auto),
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    let before = host.snapshot();
    let result = host.respond_to_work_requests(&[], 1).unwrap();
    assert_eq!(result.actors, vec![2]);
    assert!(result.events.is_empty());
    let after = host.snapshot();
    assert_eq!(after.core, before.core);
    assert_eq!(after.autowork.as_ref().unwrap().next_id, 3);
    let owner = after.autowork.as_ref().unwrap().requests.as_ref().unwrap();
    assert_eq!(owner.pending.len(), 1);
    assert!(owner.memories.is_empty());
    assert!(owner.work_links.is_empty());
}

#[test]
fn contested_request_reservations_do_not_turn_shortage_into_refusal() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                use game_autowork::requests::{Outcome, Preference, Request, Requests};
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                let mut third = initial.people[0].clone();
                third.id = 3;
                initial.people.push(third);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let requests = Requests {
                    elapsed: None,
                    next_id: 3,
                    inherit_births: false,
                    memory_limit: 4,
                    work_links: vec![],
                    memories: vec![],
                    preferences: (2..=3)
                        .map(|person| Preference {
                            person,
                            effort: 0,
                            help_value: 1,
                            affinity_weight: 0,
                            trust_weight: 0,
                            hunger_weight: 0,
                            offer_value: None,
                            disregard_claims: false,
                        })
                        .collect(),
                    askers: vec![],
                    pending: (2..=3)
                        .map(|worker| Request {
                            elapsed: None,
                            id: worker - 1,
                            requester: 1,
                            worker,
                            region: 1,
                            recipe: 1,
                            created_at: 0,
                            expires: 5,
                        })
                        .collect(),
                    events: vec![],
                };
                let auto = game_autowork::Autowork {
                    next_id: 2,
                    policies: vec![],
                    requests: Some(requests),
                };
                let mut host = CoreHost::begin(
                    CoreHostSnapshot { pastimes: None,
                        work_capabilities: None,
                        personal_conflict: None,
                        expeditions: None,
                        campaign: None,
                        mechanics: None,
                        core: initial,
                        autowork: Some(auto),
                        tool_wear: None,
                        opinions: None,
                        goals: None,
                        dreams: None,
                        shared_work: None,
                        market: None,
                        writing: None,
                        local_transport: None,
                        construction: None,
                        hauling: None,
                        agreements: None,
                        sites: None,
                        tool_requirements: vec![],
                        paused_work_rates: vec![], voluntarily_paused_work: vec![],
                        pending_vital_deaths: vec![],
                        fatigue: None,
                        activity: vec![],
                        giving: None,
                        practice_work_asks: vec![],
                        practice_work_evidence: Default::default(),
                        skills: None,
                        taking: None,
                        medical: None,
                        goal_setbacks: vec![],
                        purpose: None,
                        animal_restraints: None,
                        animal_products: None,
                        recovery: None,
                        fauna: None,
                        hunting: None,
                        animal_feelings: None,
                        animal_care: None,
                        animal_handling: None,
                        family: None,
                        dependent_care: None,
                        gathering: None,
                        environment: None,
                        irrigation: None,
                        agriculture: None,
                        health: None,
                        knowledge: None,
                        social: None,
                        personality: None,
                        claims: None,
                        food_search: None,
                        schedule: None,
                    },
                    &[(1, 1)],
                )
                .unwrap();
                let result = host.respond_to_work_requests(&[], 1).unwrap();
                assert_eq!(result.actors, vec![2, 3]);
                assert_eq!(result.events.len(), 1);
                assert!(matches!(result.events[0].outcome, Outcome::Started { .. }));
                let snapshot = host.snapshot();
                let owner = snapshot.autowork.as_ref().unwrap();
                assert_eq!(owner.next_id, 4);
                assert_eq!(owner.requests.as_ref().unwrap().pending.len(), 1);
                assert!(owner.requests.as_ref().unwrap().memories.is_empty());
                assert_eq!(owner.requests.as_ref().unwrap().work_links.len(), 1);
                snapshot
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn future_request_does_not_hide_an_existing_local_request() {
    use game_autowork::requests::{Outcome, Preference, Request, Requests};
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let request = |id, created_at| Request {
        elapsed: None,
        id,
        requester: 1,
        worker: 2,
        region: 1,
        recipe: 1,
        created_at,
        expires: 5,
    };
    let requests = Requests {
        elapsed: None,
        next_id: 3,
        inherit_births: false,
        memory_limit: 0,
        work_links: vec![],
        memories: vec![],
        preferences: vec![Preference {
            person: 2,
            effort: 0,
            help_value: 1,
            affinity_weight: 0,
            trust_weight: 0,
            hunger_weight: 0,
            offer_value: None,
            disregard_claims: false,
        }],
        askers: vec![],
        pending: vec![request(1, 1), request(2, 0)],
        events: vec![],
    };
    let auto = game_autowork::Autowork {
        next_id: 2,
        policies: vec![],
        requests: Some(requests),
    };
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: Some(auto),
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    let result = host.respond_to_work_requests(&[], 1).unwrap();
    assert_eq!(result.events.len(), 1);
    assert_eq!(
        (result.events[0].request, &result.events[0].outcome),
        (2, &Outcome::Started { job: 2 })
    );
    assert_eq!(
        host.snapshot().autowork.unwrap().requests.unwrap().pending[0].id,
        1
    );
}

#[test]
fn requested_work_follows_the_workers_own_claim_preference() {
    use game_autowork::requests::{Outcome, Preference, Request, Requests};
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let requests = Requests {
                    elapsed: None,
                    next_id: 2,
                    inherit_births: false,
                    memory_limit: 4,
                    work_links: vec![],
                    memories: vec![],
                    preferences: vec![Preference {
                        person: 2,
                        effort: 0,
                        help_value: 1,
                        affinity_weight: 0,
                        trust_weight: 0,
                        hunger_weight: 0,
                        offer_value: None,
                        disregard_claims: false,
                    }],
                    askers: vec![],
                    pending: vec![Request {
                        elapsed: None,
                        id: 1,
                        requester: 1,
                        worker: 2,
                        region: 1,
                        recipe: 1,
                        created_at: 0,
                        expires: 5,
                    }],
                    events: vec![],
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: Some(game_autowork::Autowork {
                        next_id: 2,
                        policies: vec![],
                        requests: Some(requests),
                    }),
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    food_search: None,
                    claims: Some(game_economy_claims::Claims {
                        claims: vec![game_economy_claims::Claim {
                            person: 1,
                            region: 1,
                            good: 1,
                        }],
                        ..Default::default()
                    }),
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut respectful = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                let response = respectful.respond_to_work_requests(&[], 1).unwrap();
                assert_eq!(response.actors, vec![2]);
                assert!(response.events.is_empty());
                assert_eq!(
                    respectful
                        .snapshot()
                        .autowork
                        .unwrap()
                        .requests
                        .unwrap()
                        .pending
                        .len(),
                    1
                );
                let saved = serde_json::to_string(&respectful.snapshot()).unwrap();
                let mut disregard: CoreHostSnapshot = serde_json::from_str(&saved).unwrap();
                disregard
                    .autowork
                    .as_mut()
                    .unwrap()
                    .requests
                    .as_mut()
                    .unwrap()
                    .preferences[0]
                    .disregard_claims = true;
                let mut host = CoreHost::resume(disregard).unwrap();
                let response = host.respond_to_work_requests(&[], 1).unwrap();
                assert!(matches!(
                    response.events[0].outcome,
                    Outcome::Started { job: 2 }
                ));
                let state = host.snapshot();
                assert_eq!(state.claims.as_ref().unwrap().events.len(), 1);
                assert_eq!(state.claims.as_ref().unwrap().events[0].person, 2);
                state
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn pressured_meeting_can_share_a_false_personal_report_once_per_tick() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let minds = vec![
            game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {willing: false, pressure_threshold: Some(1)}),
                stock_survey: None, misreport: Some(game_economy_knowledge::Misreport {target: Some(3), food_delta: 5}),
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 2, learned_from: None}],
            },
            game_economy_knowledge::Mind {
                person: 3, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: None, stock_survey: None, misreport: None, records: vec![],
            },
        ];
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {
            observer: 2, target: 3, trust: 0, fear: 2, obligation: 0, affinity: 0,
        }], events: vec![]};
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: false}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![game_social::PressurePolicy {person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true}],
                relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, claims: None, social: Some(social), personality: None,
            food_search: None, knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 4, minds, retention: vec![]}),
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut failing = snapshot.clone();
        failing.social.as_mut().unwrap().owner.relationships.push(game_social::Relationship {
            a: 2, b: 3, familiarity: 1, encounters: u64::MAX, last_met: 0,
        });
        let mut failed = CoreHost::begin(failing, &[(1, 1)]).unwrap();
        let before = failed.snapshot();
        assert!(failed.meet_autonomously(&[]).is_err());
        assert_eq!(failed.snapshot(), before);
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(500, 1).unwrap();
        let result = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(result.failure, None);
        assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Meetings(rows) if rows.len() == 1 && rows[0].pressured == Some(2))));
        let state = host.snapshot();
        let memory = &state.knowledge.as_ref().unwrap().minds.iter().find(|mind| mind.person == 3).unwrap().records;
        assert_eq!(memory.iter().find(|record| record.region == 2).unwrap().food, 15);
        assert_eq!(state.social.as_ref().unwrap().last_tick, Some(1));
        let saved = serde_json::to_string(&state).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert!(restored.meet_autonomously(&[]).unwrap().is_empty());
        assert_eq!(restored.snapshot(), state);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn pressured_meeting_can_share_false_taking_testimony_once() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let minds = vec![
            game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {willing: false, pressure_threshold: Some(1)}),
                stock_survey: None, misreport: Some(game_economy_knowledge::Misreport {target: Some(3), food_delta: 5}),
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 2, learned_from: None}],
            },
            game_economy_knowledge::Mind {
                person: 3, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: None, stock_survey: None, misreport: None, records: vec![],
            },
        ];
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {
            observer: 2, target: 3, trust: 0, fear: 2, obligation: 0, affinity: 0,
        }], events: vec![]};
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: false}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![game_social::PressurePolicy {person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true}],
                relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: Some(serde_json::from_value(serde_json::json!({
                "witnesses": [{"person":2,"actor":1,"notices":true,"last_seen":{"tick":0,"target":3,"good":1,"quantity":1,"outcome":"transferred"}}],
                "report_policies": [{"person":2,"recipient":3,"actor":1,"willing":false,"pressure_threshold":1,"claimed_outcome":"resisted"}],
                "receptions": [{"person":3,"stance":"believe","toward_actor":{"resisted":{"affinity":-3}}}]
            })).unwrap()), medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, claims: None, social: Some(social), personality: None,
            food_search: None, knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 4, minds, retention: vec![]}),
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut failing = snapshot.clone();
        failing.social.as_mut().unwrap().owner.relationships.push(game_social::Relationship {
            a: 2, b: 3, familiarity: 1, encounters: u64::MAX, last_met: 0,
        });
        let mut failed = CoreHost::begin(failing, &[(1, 1)]).unwrap();
        let before = failed.snapshot();
        assert!(failed.meet_autonomously(&[]).is_err());
        assert_eq!(failed.snapshot(), before);
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(500, 1).unwrap();
        let result = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(result.failure, None);
        assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Meetings(rows) if rows.len() == 1 && rows[0].pressured == Some(2))));
        let state = host.snapshot();
        let memory = &state.knowledge.as_ref().unwrap().minds.iter().find(|mind| mind.person == 3).unwrap().records;
        assert_eq!(memory.iter().find(|record| record.region == 2).unwrap().food, 15);
        assert_eq!(state.social.as_ref().unwrap().last_tick, Some(1));
        let report = &state.taking.as_ref().unwrap().reports.get(3)[0];
        assert_eq!(report.claimed_outcome, game_economy_taking::Outcome::Resisted);
        assert_eq!(report.belief, game_economy_taking::ReportBelief::Believes);
        assert_eq!(state.taking.as_ref().unwrap().witnesses[0].last_seen.unwrap().outcome, game_economy_taking::Outcome::Transferred);
        assert_eq!(state.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 3 && row.target == 1).unwrap().affinity, -3);
        let saved = serde_json::to_string(&state).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert!(restored.meet_autonomously(&[]).unwrap().is_empty());
        assert_eq!(restored.snapshot(), state);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_inquiry_requires_later_meetings_and_subjective_assessment() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let minds = vec![
            game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {willing: false, pressure_threshold: Some(1)}),
                stock_survey: None, misreport: Some(game_economy_knowledge::Misreport {target: Some(3), food_delta: 5}),
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 2, learned_from: None}],
            },
            game_economy_knowledge::Mind {
                person: 3, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: None, stock_survey: None, misreport: None, records: vec![],
            },
        ];
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {
            observer: 2, target: 3, trust: 0, fear: 2, obligation: 0, affinity: 0,
        }], events: vec![]};
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: false}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![game_social::PressurePolicy {person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true}],
                relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: Some(serde_json::from_value(serde_json::json!({
                "witnesses": [{"person":2,"actor":1,"notices":true,"last_seen":{"tick":0,"target":3,"good":1,"quantity":1,"outcome":"transferred"}}],
                "report_policies": [{"person":2,"recipient":3,"actor":1,"willing":false,"pressure_threshold":1,"claimed_outcome":"resisted"}],
                "receptions": [{"person":3,"stance":"believe"}],
                "complaint_preferences": [{"person":3,"willing":true}],
                "assessment_preferences": [{"person":3,"different_believed":4}],
                "inquiry_pursuit": [2,3]
            })).unwrap()), medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, claims: None, social: Some(social), personality: None,
            food_search: None, knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 4, minds, retention: vec![]}),
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        let before = host.snapshot();
        assert!(host.request_taking_inquiry(3, 2, 3, 1, 5).is_err());
        assert_eq!(host.snapshot(), before);
        host.request_taking_inquiry(2, 3, 2, 1, 5).unwrap();
        assert!(host.request_taking_inquiry(2, 3, 2, 1, 5).is_err());
        host.enable_schedule(500, 1).unwrap();
        assert_eq!(host.advance_scheduled(0, &[]).unwrap().failure, None);
        assert_eq!(host.snapshot().taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Pending);
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let accepted = host.snapshot();
        assert_eq!(accepted, restored.snapshot());
        assert_eq!(accepted.taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Accepted);
        assert!(accepted.taking.as_ref().unwrap().complaints[0].answer.is_none());
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let state = host.snapshot();
        assert_eq!(state, restored.snapshot());
        let inquiry = &state.taking.as_ref().unwrap().complaints[0];
        let answer = inquiry.answer.as_ref().unwrap();
        assert!(!answer.matches_account);
        assert_eq!(answer.assessment, Some(4));
        assert_eq!(inquiry.account.outcome, game_economy_taking::Outcome::Transferred);
        assert_eq!(answer.report.claimed_outcome, game_economy_taking::Outcome::Resisted);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_inquiry_can_be_declined() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let minds = vec![
            game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {willing: false, pressure_threshold: Some(1)}),
                stock_survey: None, misreport: Some(game_economy_knowledge::Misreport {target: Some(3), food_delta: 5}),
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 2, learned_from: None}],
            },
            game_economy_knowledge::Mind {
                person: 3, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: None, stock_survey: None, misreport: None, records: vec![],
            },
        ];
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {
            observer: 2, target: 3, trust: 0, fear: 2, obligation: 0, affinity: 0,
        }], events: vec![]};
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: false}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![game_social::PressurePolicy {person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true}],
                relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: Some(serde_json::from_value(serde_json::json!({
                "witnesses": [{"person":2,"actor":1,"notices":true,"last_seen":{"tick":0,"target":3,"good":1,"quantity":1,"outcome":"transferred"}}],
                "report_policies": [{"person":2,"recipient":3,"actor":1,"willing":false,"pressure_threshold":1,"claimed_outcome":"resisted"}],
                "receptions": [{"person":3,"stance":"believe"}],
                "complaint_preferences": [{"person":3,"willing":false}],
                "assessment_preferences": [{"person":3,"different_believed":4}],
                "inquiry_pursuit": [2,3]
            })).unwrap()), medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, claims: None, social: Some(social), personality: None,
            food_search: None, knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 4, minds, retention: vec![]}),
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.request_taking_inquiry(2, 3, 2, 1, 5).unwrap();
        assert!(host.request_taking_inquiry(2, 3, 2, 1, 5).is_err());
        host.enable_schedule(500, 1).unwrap();
        assert_eq!(host.advance_scheduled(0, &[]).unwrap().failure, None);
        assert_eq!(host.snapshot().taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Pending);
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let accepted = host.snapshot();
        assert_eq!(accepted, restored.snapshot());
        assert_eq!(accepted.taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Declined);
        assert!(accepted.taking.as_ref().unwrap().complaints[0].answer.is_none());
        accepted
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_inquiry_expires_without_a_later_decision() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let minds = vec![
            game_economy_knowledge::Mind {
                person: 2, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {willing: false, pressure_threshold: Some(1)}),
                stock_survey: None, misreport: Some(game_economy_knowledge::Misreport {target: Some(3), food_delta: 5}),
                records: vec![game_economy_knowledge::Record {region: 2, food: 10, survey: None, observed_at_millis: None, observed_at: 0, witness: 2, learned_from: None}],
            },
            game_economy_knowledge::Mind {
                person: 3, remember_people: false, people_seen: vec![], people_reporting: None, people_reports: vec![],
                reporting: None, stock_survey: None, misreport: None, records: vec![],
            },
        ];
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {
            observer: 2, target: 3, trust: 0, fear: 2, obligation: 0, affinity: 0,
        }], events: vec![]};
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: false}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![game_social::PressurePolicy {person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true}],
                relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: Some(serde_json::from_value(serde_json::json!({
                "witnesses": [{"person":2,"actor":1,"notices":true,"last_seen":{"tick":0,"target":3,"good":1,"quantity":1,"outcome":"transferred"}}],
                "report_policies": [{"person":2,"recipient":3,"actor":1,"willing":false,"pressure_threshold":1,"claimed_outcome":"resisted"}],
                "receptions": [{"person":3,"stance":"believe"}],
                "complaint_preferences": [{"person":3,"willing":false}],
                "assessment_preferences": [{"person":3,"different_believed":4}],
                "inquiry_pursuit": [2,3]
            })).unwrap()), medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, claims: None, social: Some(social), personality: None,
            food_search: None, knowledge: Some(game_economy_knowledge::Knowledge { episodes: None, max_records: 4, minds, retention: vec![]}),
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.request_taking_inquiry(2, 3, 2, 1, 1).unwrap();
        assert!(host.request_taking_inquiry(2, 3, 2, 1, 1).is_err());
        host.enable_schedule(500, 1).unwrap();
        assert_eq!(host.advance_scheduled(0, &[]).unwrap().failure, None);
        assert_eq!(host.snapshot().taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Pending);
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let accepted = host.snapshot();
        assert_eq!(accepted, restored.snapshot());
        assert_eq!(accepted.taking.as_ref().unwrap().complaints[0].decision, game_economy_taking::ComplaintDecision::Expired);
        assert!(accepted.taking.as_ref().unwrap().complaints[0].answer.is_none());
        accepted
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn disease_uses_actual_meetings_and_does_not_require_social_to_progress() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.physical.custody.tick = 1;
        initial.rules.starvation_damage = 0;
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone(); third.id = 3; initial.people.push(third);
        initial.travel.as_mut().unwrap().journeys.clear();
        initial.nutrition = None;
        initial.pending_food.clear();
        let disease = game_disease::Disease {
            time_unit_millis: None,
            strains: vec![game_disease::Strain {
                id: 1, name: "fever".into(), incubation: 0, infectious_ticks: 5, immunity_ticks: 0,
                damage_per_tick: 4, transmission_per_million: 1_000_000,
                combat_transmission_per_million: 0, birth_transmission_per_million: 0,
            }], treatments: vec![], cases: vec![game_disease::Case {person: 2, strain: 1, infected_at: 0, infected_at_millis: None, source: None}], events: vec![],
        };
        let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
            owner: game_social::Social {
                inherit_births: false, rules: game_social::Rules {interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None},
                participants: vec![game_social::Participant {person: 2, willing: true}, game_social::Participant {person: 3, willing: true}],
                pressures: vec![], relationships: vec![], events: vec![], needs: None,
            }, last_tick: None,
        };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: Some(game_economy::core_interval::CoreHealth {owner: disease, treatment: vec![], last_tick: None}),
            claims: None, social: Some(social), personality: None, knowledge: None, food_search: None,
            opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None,
        };
        let mut long_period = snapshot.clone();
        long_period.social = None;
        let mut long_period = CoreHost::begin(long_period, &[(1, 1)]).unwrap();
        long_period.enable_schedule(5000, 1).unwrap();
        assert_eq!(long_period.advance_continuous(2000, &[]).unwrap().failure, None);
        assert_eq!(long_period.snapshot().core.people[1].health, 88);
        assert_eq!(long_period.snapshot().health.unwrap().last_tick, Some(3));
        let mut alone = snapshot.clone();
        alone.social = None;
        alone.core.people[0].health = 3;
        alone.health.as_mut().unwrap().owner.cases[0].person = 1;
        let mut alone = CoreHost::begin(alone, &[(1, 1)]).unwrap();
        alone.enable_schedule(1000, 1).unwrap();
        assert_eq!(alone.advance_scheduled(500, &[]).unwrap().failure, None);
        let stopped = alone.snapshot();
        assert_eq!(stopped.core.people[0].health, 0);
        assert_eq!(stopped.paused_work_rates, vec![(1, 1)]);
        assert_eq!(stopped.core.physical.work[0].progress_remainder, 0);

        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let result = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(result.failure, None);
        assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Disease(rows) if rows.iter().any(|row| row.person == 3 && row.kind == game_disease::EventKind::Infected))));
        let state = host.snapshot();
        assert_eq!(state.core.people[1].health, 96);
        assert_eq!(state.core.people[2].health, 100);
        let saved = serde_json::to_string(&state).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(restored.advance_scheduled(0, &[]).unwrap().failure, None);
        assert_eq!(restored.snapshot(), state);
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_treatment_consumes_medicine_and_only_clears_matching_episodes() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.physical.custody.tick = 1;
                initial.people[1].region = Some(1);
                initial.people[1].health = 90;
                let mut third = initial.people[1].clone();
                third.id = 3;
                third.controlled = true;
                initial.people.push(third);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.physical.custody.containers.extend([2, 3].map(|id| {
                    Container::new(
                        Place::Person(id),
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap()
                }));
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let strain = |id| game_disease::Strain {
                    id,
                    name: format!("strain-{id}"),
                    incubation: 0,
                    infectious_ticks: 5,
                    immunity_ticks: 0,
                    damage_per_tick: 4,
                    transmission_per_million: 0,
                    combat_transmission_per_million: 0,
                    birth_transmission_per_million: 0,
                };
                let health = game_economy::core_interval::CoreHealth {
                    owner: game_disease::Disease {
                        time_unit_millis: None,
                        strains: vec![strain(1), strain(2)],
                        treatments: vec![game_disease::Treatment {
                            strain: 1,
                            medicine: 2,
                        }],
                        cases: vec![
                            game_disease::Case {
                                person: 2,
                                strain: 1,
                                infected_at: 0,
                                infected_at_millis: None,
                                source: None,
                            },
                            game_disease::Case {
                                person: 3,
                                strain: 2,
                                infected_at: 0,
                                infected_at_millis: None,
                                source: None,
                            },
                        ],
                        events: vec![],
                    },
                    treatment: vec![
                        game_economy_treatment::Policy {
                            person: 2,
                            medicine: 2,
                            quantity: 1,
                            willing: true,
                            health_at_most: None,
                        },
                        game_economy_treatment::Policy {
                            person: 3,
                            medicine: 2,
                            quantity: 1,
                            willing: false,
                            health_at_most: None,
                        },
                    ],
                    last_tick: None,
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: Some(health),
                    social: None,
                    personality: None,
                    knowledge: None,
                    claims: None,
                    food_search: None,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut identified = snapshot.clone();
                let held = identified
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                *held = Container::new(
                    held.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: Some(10),
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut failed = CoreHost::begin(identified, &[(1, 1)]).unwrap();
                let before = failed.snapshot();
                assert!(failed.treat_autonomously(&[]).is_err());
                assert_eq!(failed.snapshot(), before);

                let mut scheduled = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                scheduled.enable_schedule(1000, 1).unwrap();
                assert_eq!(scheduled.advance_scheduled(0, &[]).unwrap().failure, None);
                assert_eq!(scheduled.snapshot().core.people[1].health, 90);
                assert!(
                    scheduled
                        .snapshot()
                        .health
                        .unwrap()
                        .owner
                        .cases
                        .iter()
                        .all(|case| case.person != 2)
                );
                assert!(
                    scheduled
                        .snapshot()
                        .health
                        .unwrap()
                        .owner
                        .events
                        .iter()
                        .any(|event| event.person == 2
                            && event.kind == game_disease::EventKind::Treated)
                );
                let mut manual_only = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                assert_eq!(manual_only.treat_controlled(3).unwrap().actors, vec![3]);
                assert_eq!(
                    manual_only
                        .snapshot()
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(2))
                        .unwrap()
                        .used,
                    1
                );
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let before = host.snapshot();
                assert!(host.treat_controlled(2).is_err());
                assert_eq!(host.snapshot(), before);
                let result = host.treat_autonomously(&[]).unwrap();
                assert_eq!(result.actors, vec![2]);
                assert!(result.outcomes[0].accepted);
                let state = host.snapshot();
                assert_eq!(state.health.as_ref().unwrap().owner.cases.len(), 1);
                let saved = serde_json::to_string(&state).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert!(host.treat_controlled(3).unwrap().outcomes[0].accepted);
                let result = host.snapshot();
                assert_eq!(result.health.as_ref().unwrap().owner.cases[0].strain, 2);
                assert_eq!(
                    result
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(3))
                        .unwrap()
                        .used,
                    0
                );
                result
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn boundary_cultivation_uses_real_seeds_grows_and_harvests_after_reload() {
    use game_economy_agriculture::{Agriculture, Crop, Field, Phase, Policy};
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                let mut third = initial.people[1].clone();
                third.id = 3;
                initial.people.push(third);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.rules.starvation_damage = 0;
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let agriculture = Agriculture {
                    action_clock: None,
                    growth_clock: None,
                    provenance: None,
                    inherit_births: false,
                    requests: None,
                    soil: None,
                    crops: vec![Crop {
                        id: 1,
                        seed: 1,
                        seed_quantity: 1,
                        output: 2,
                        output_quantity: 1,
                        byproducts: vec![],
                        growth_ticks: 1,
                    }],
                    fields: (1..=2)
                        .map(|id| Field {
                            id,
                            region: 1,
                            crop: 1,
                            phase: Phase::Fallow,
                            remaining: 0,
                        })
                        .collect(),
                    policies: (2..=3)
                        .map(|person| Policy {
                            hunger_limit: None,
                            person,
                            willing: true,
                            pressured_by: None,
                            pressure_threshold: None,
                        })
                        .collect(),
                    max_hunger: 10,
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: Some(agriculture),
                    health: None,
                    social: None,
                    personality: None,
                    knowledge: None,
                    claims: None,
                    food_search: None,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let mut identified = snapshot.clone();
                let seed = identified
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *seed = Container::new(
                    seed.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: Some(20),
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut failed = CoreHost::begin(identified, &[(1, 1)]).unwrap();
                failed.progress(1000).unwrap();
                let before = failed.snapshot();
                assert!(failed.settle().is_err());
                assert_eq!(failed.snapshot(), before);
                let mut claimed = snapshot.clone();
                claimed.agriculture.as_mut().unwrap().fields.truncate(1);
                claimed.claims = Some(game_economy_claims::Claims {
                    field_claims: vec![game_economy_claims::FieldClaim {
                        person: 1,
                        field: 1,
                    }],
                    preferences: vec![game_economy_claims::Preference {
                        person: 3,
                        disregard_others: true,
                        assert_outputs: false,
                        assert_built_sites: false,
                        assert_cultivated_fields: true,
                        desperate_hunger: None,
                    }],
                    ..Default::default()
                });
                let mut claimed = CoreHost::begin(claimed, &[(1, 1)]).unwrap();
                claimed.progress(1000).unwrap();
                claimed.settle().unwrap();
                let claims = claimed.snapshot().claims.unwrap();
                assert_eq!(claims.field_events.len(), 1);
                assert_eq!(
                    (
                        claims.field_events[0].claimant,
                        claims.field_events[0].person
                    ),
                    (1, 3)
                );
                assert!(
                    claims
                        .field_claims
                        .iter()
                        .any(|claim| claim.person == 3 && claim.field == 1)
                );
                let mut seasonal = snapshot.clone();
                seasonal.agriculture.as_mut().unwrap().fields.truncate(1);
                let season = |name: &str, planting, tending, harvest| game_environment::Season {
                    storage_celsius: None,
                    name: name.into(),
                    duration: 1,
                    food_growth_per_thousand: 1000,
                    exposure_per_thousand: 1000,
                    planting_allowed: planting,
                    tending_allowed: tending,
                    harvest_allowed: harvest,
                };
                seasonal.environment = Some(game_environment::Environment {
                    thermal: None,
                    hearths: None,
                    clothing: vec![],
                    clothing_choices: vec![],
                    exposure_period_millis: None,
                    season_unit_millis: None,
                    regions: vec![],
                    seasons: vec![
                        season("winter", false, false, false),
                        season("spring", true, true, true),
                        season("dry", true, false, true),
                        season("summer", true, true, true),
                    ],
                });
                let mut seasonal = CoreHost::begin(seasonal, &[(1, 1)]).unwrap();
                seasonal.enable_schedule(5000, 1).unwrap();
                for expected in [
                    Phase::Fallow,
                    Phase::Growing,
                    Phase::Growing,
                    Phase::Ripe,
                    Phase::Ripe,
                    Phase::Fallow,
                ] {
                    assert_eq!(
                        seasonal.advance_continuous(1000, &[]).unwrap().failure,
                        None
                    );
                    assert_eq!(
                        seasonal.snapshot().agriculture.unwrap().fields[0].phase,
                        expected
                    );
                }
                let mut exposure = snapshot.clone();
                exposure.core.people.truncate(2);
                exposure.agriculture = None;
                exposure.environment = Some(game_environment::Environment {
                    thermal: None,
                    hearths: None,
                    clothing: vec![],
                    clothing_choices: vec![],
                    exposure_period_millis: None,
                    season_unit_millis: None,
                    regions: vec![game_environment::Hazard {
                        region: 1,
                        damage: 2,
                        shelter: 1,
                        shelter_reduction: 2,
                        shelter_good: None,
                    }],
                    seasons: vec![],
                });
                let mut exposure = CoreHost::begin(exposure, &[(1, 1)]).unwrap();
                exposure.enable_schedule(5000, 1).unwrap();
                assert_eq!(
                    exposure.advance_continuous(2000, &[]).unwrap().failure,
                    None
                );
                assert_eq!(
                    exposure
                        .snapshot()
                        .core
                        .people
                        .iter()
                        .map(|p| p.health)
                        .collect::<Vec<_>>(),
                    vec![98, 98]
                );
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.enable_schedule(5000, 1).unwrap();
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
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
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .fields
                        .iter()
                        .filter(|field| field.phase == Phase::Fallow)
                        .count(),
                    1
                );
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(1000, &[]).unwrap().failure,
                    None
                );
                assert!(
                    host.snapshot()
                        .agriculture
                        .unwrap()
                        .fields
                        .iter()
                        .any(|field| field.phase == Phase::Ripe)
                );
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(1000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                assert_eq!(result, restored.snapshot());
                assert!(
                    result
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .fields
                        .iter()
                        .all(|field| field.phase == Phase::Fallow)
                );
                assert_eq!(
                    result
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Stock { region: 1, good: 2 })
                        .unwrap()
                        .used,
                    2
                );
                result
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn irrigation_consumes_contested_water_and_gates_next_growth() {
    use game_economy_agriculture::irrigation::{Choice, Irrigation, Moisture};
    use game_economy_agriculture::{Agriculture, Crop, Field, Phase};
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone(); third.id = 3; initial.people.push(third);
        initial.travel = None; initial.nutrition = None; initial.pending_food.clear(); initial.rules.starvation_damage = 0;
        initial.physical.goods.push(Good {
        maturation: None,id: 3, name: "water".into(), food: None});
        initial.physical.custody.containers.push(Container::new(Place::Stock {region: 1, good: 3}, 10, vec![Lot { batch: None,item: None, good: 3, quantity: 1, freshness: Default::default(), expires_at: None}]).unwrap());
        initial.physical.custody.containers.sort_by_key(|row| row.place);
        let agriculture = Agriculture { action_clock: None, growth_clock: None, provenance: None,
            inherit_births: false, requests: None, soil: None, crops: vec![Crop {id: 1, seed: 1, seed_quantity: 1, output: 2, output_quantity: 1, byproducts: vec![], growth_ticks: 1}],
            fields: (1..=2).map(|id| Field {id, region: 1, crop: 1, phase: Phase::Growing, remaining: 1}).collect(), policies: vec![], max_hunger: 10,
        };
        let irrigation = Irrigation { elapsed_actions: false, water: 3, capacity: 2, minimum_growth: 1, evaporation: 0,
            evaporation_period_millis: None,
            moisture: vec![Moisture {field: 1, amount: 0, evaporation_remainder: 0}, Moisture {field: 2, amount: 0, evaporation_remainder: 0}],
            choices: vec![Choice {person: 2, field: 1, quantity: 1, willing: false, hunger_limit: None, pressured_by: Some(1), fear_at_least: Some(1), obligation_at_least: None, disregard_claims: false},
                Choice {person: 3, field: 2, quantity: 1, willing: true, hunger_limit: None, pressured_by: None, fear_at_least: None, obligation_at_least: None, disregard_claims: false}], events: vec![]};
        let rules = serde_json::from_value(serde_json::json!({"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1})).unwrap();
        let opinions = game_opinions::Opinions {rules, sensitivities: Default::default(), records: vec![game_opinions::Opinion {observer: 2, target: 1, trust: 0, fear: 2, obligation: 0, affinity: 0}], events: vec![]};
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,core: initial, autowork: None, tool_wear: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
            fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, agriculture: Some(agriculture), irrigation: Some(irrigation), health: None, social: None, personality: None, knowledge: None, claims: None, food_search: None,
            opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, schedule: None};
        let mut identified = snapshot.clone();
        let stock = identified.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock {region: 1, good: 3}).unwrap();
        *stock = Container::new(stock.place, 10, vec![Lot { batch: None,item: Some(30), good: 3, quantity: 1, freshness: Default::default(), expires_at: None}]).unwrap();
        let mut failed = CoreHost::begin(identified, &[(1, 1)]).unwrap();
        failed.progress(1000).unwrap();
        let before = failed.snapshot();
        assert!(failed.settle().is_err());
        assert_eq!(failed.snapshot(), before);
        let mut combined = snapshot.clone();
        let mut fourth = combined.core.people[2].clone(); fourth.id = 4; combined.core.people.push(fourth);
        combined.core.physical.custody.containers.push(Container::new(Place::Person(4), 1, vec![]).unwrap());
        combined.core.physical.custody.containers.sort_by_key(|row| row.place);
        combined.gathering = Some(game_economy::Gathering { wild_plants: None, elapsed_renewal: false, elapsed_actions: false, max_hunger: 10, inherit_births: false,
            nodes: vec![game_economy::ResourceNode {id: 1, region: 1, good: 2, available: 1, capacity: 1, regrowth: 0, renewal_rate: None, renewal_remainder: 0, seasonal: false, yield_per_action: 1}],
            policies: vec![game_economy::GatherPolicy {person: 4, node: 1, willing: true, pressured_by: None, pressure_threshold: None}]});
        let mut combined = CoreHost::begin(combined, &[(1, 1)]).unwrap();
        combined.progress(1000).unwrap();
        let actions = combined.settle().unwrap().physical_actions;
        assert_eq!(actions.len(), 3);
        assert_eq!(actions.iter().filter(|row| row.accepted).count(), 2);
        assert_eq!(combined.snapshot().core.physical.custody.containers.iter().find(|row| row.place == Place::Person(4)).unwrap().used, 1);
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(5000, 1).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        let state = host.snapshot();
        let water = state.irrigation.as_ref().unwrap();
        assert_eq!(water.events.len(), 2);
        assert_eq!(water.events.iter().filter(|event| event.accepted).count(), 1);
        assert!(state.agriculture.as_ref().unwrap().fields.iter().all(|field| field.phase == Phase::Growing));
        let saved = serde_json::to_string(&state).unwrap();
        let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
        let result = host.snapshot();
        assert_eq!(result, restored.snapshot());
        assert_eq!(result.agriculture.as_ref().unwrap().fields.iter().filter(|field| field.phase == Phase::Ripe).count(), 1);
        result
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn gathering_depletes_resources_into_real_personal_custody() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                for id in 3..=4 {
                    let mut person = initial.people[1].clone();
                    person.id = id;
                    initial.people.push(person);
                }
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.rules.starvation_damage = 0;
                initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
                    portion: 1,
                    hunger_relief: 1,
                    nutrients: Default::default(),
                    health_effect: 0,
                    shelf_days: Some(1),
                });
                initial.physical.custody.containers.extend([
                    Container::new(Place::Person(2), 1, vec![]).unwrap(),
                    Container::new(Place::Person(3), 1, vec![]).unwrap(),
                    Container::new(
                        Place::Person(4),
                        1,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                ]);
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let gathering = game_economy::Gathering {
                    wild_plants: None,
                    elapsed_renewal: false,
                    elapsed_actions: false,
                    max_hunger: 10,
                    inherit_births: false,
                    nodes: vec![game_economy::ResourceNode {
                        id: 1,
                        region: 1,
                        good: 2,
                        available: 1,
                        capacity: 2,
                        regrowth: 0,
                        renewal_rate: None,
                        renewal_remainder: 0,
                        seasonal: false,
                        yield_per_action: 1,
                    }],
                    policies: (2..=4)
                        .map(|person| game_economy::GatherPolicy {
                            person,
                            node: 1,
                            willing: true,
                            pressured_by: None,
                            pressure_threshold: None,
                        })
                        .collect(),
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: None,
                    tool_requirements: vec![],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: Some(gathering),
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    social: None,
                    personality: None,
                    knowledge: None,
                    claims: None,
                    food_search: None,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    schedule: None,
                };
                let species = game_fauna::Species {
                    id: 1,
                    name: "grazer".into(),
                    food_good: 2,
                    intake: 1,
                    hunger_per_tick: 1,
                    relief_per_unit: 1,
                    starvation_threshold: 10,
                    starvation_damage: 1,
                    max_health: 10,
                    adult_age: 1,
                    fertile_until: 10,
                    lifespan: 30,
                    gestation: 1,
                    conception_one_in: 1,
                    mate_desire: None,
                    mate_choice: None,
                    traits: None,
                    hardiness_trait: None,
                    breeding_max_hunger: 5,
                    newborn_health: 8,
                    mutation_per_million: 0,
                    mutation_step: 0,
                    climate: None,
                    hunting: None,
                    newborn_social_response: None,
                    newborn_handling_response: None,
                    newborn_restraint_response: None,
                };
                let animal = |id| game_fauna::Animal {
                    id,
                    species: 1,
                    region: 1,
                    age: 1,
                    health: 10,
                    hunger: 1,
                    genome: game_genetics::Genome {
                        sex: game_genetics::Sex::Male,
                        alleles: [[100; 2]; 4],
                        mate_desire: [500, 500],
                        named_loci: None,
                    },
                    pregnancy: None,
                    parents: None,
                    social_response: None,
                    handling_response: None,
                    restraint_response: None,
                    opinions: vec![],
                };
                let fauna = game_fauna::Fauna {
                    species: vec![species],
                    animals: vec![animal(1), animal(2)],
                    next_id: 3,
                    last_tick: 0,
                    lifecycle_period_millis: None,
                    dispersal: None,
                    recent_deaths: vec![],
                };
                let mut with_animals = snapshot.clone();
                with_animals.fauna = Some(fauna);
                let mut overflow = with_animals.clone();
                overflow.fauna.as_mut().unwrap().animals[0].age = u64::MAX;
                let mut failed = CoreHost::begin(overflow, &[(1, 1)]).unwrap();
                failed.progress(1000).unwrap();
                let before = failed.snapshot();
                assert!(failed.settle().is_err());
                assert_eq!(failed.snapshot(), before);
                let mut people_first = CoreHost::begin(with_animals.clone(), &[(1, 1)]).unwrap();
                people_first.progress(500).unwrap();
                let saved = serde_json::to_string(&people_first.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                people_first.progress(500).unwrap();
                restored.progress(500).unwrap();
                people_first.settle().unwrap();
                restored.settle().unwrap();
                let state = people_first.snapshot();
                assert_eq!(restored.snapshot(), state);
                assert_eq!(state.gathering.as_ref().unwrap().nodes[0].available, 0);
                assert!(
                    state
                        .fauna
                        .unwrap()
                        .animals
                        .iter()
                        .all(|animal| animal.age == 2 && animal.hunger == 2)
                );
                let mut hunting = with_animals.clone();
                hunting.gathering.as_mut().unwrap().policies.clear();
                hunting.fauna.as_mut().unwrap().species[0].hunting = Some(game_fauna::HuntYield {
                    good: 2,
                    quantity: 1,
                    success_per_thousand: 1000,
                });
                let policy = |person| game_economy::HuntingPolicy {
                    person,
                    animal: Some(1),
                    willing: true,
                    affinity_at_least: None,
                    affinity_at_most: None,
                    hunger_at_least: None,
                    reserve_good: None,
                    reserve_below: None,
                    request_response: None,
                    pressured_by: None,
                    pressure_threshold: None,
                };
                hunting.hunting = Some(game_economy::Hunting {
                    elapsed_actions: false,
                    inherit_births: false,
                    policies: vec![policy(2), policy(3)],
                });
                let mut contested = CoreHost::begin(hunting.clone(), &[(1, 1)]).unwrap();
                contested.progress(1000).unwrap();
                let events = contested.settle().unwrap();
                assert_eq!(
                    events
                        .physical_actions
                        .iter()
                        .filter(|event| event.accepted)
                        .count(),
                    1
                );
                let state = contested.snapshot();
                assert_eq!(state.fauna.as_ref().unwrap().animals[0].health, 0);
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .filter(|row| matches!(row.place, Place::Person(2 | 3)) && row.used == 1)
                        .count(),
                    1
                );
                let mut subjective = hunting.clone();
                subjective.animal_feelings = Some(
                    serde_json::from_value(serde_json::json!({
                        "minds": [
                            {"person": 2, "minimum": -10, "maximum": 10, "capacity": 4,
                             "on_hunt": -3, "opinions": [{"animal": 1, "affinity": 2}]},
                            {"person": 3, "minimum": -10, "maximum": 10, "capacity": 4,
                             "on_hunt": 3, "opinions": [{"animal": 1, "affinity": -1}]}
                        ]
                    }))
                    .unwrap(),
                );
                for policy in &mut subjective.hunting.as_mut().unwrap().policies {
                    policy.affinity_at_most = Some(0);
                }
                let mut failed_subjective = subjective.clone();
                failed_subjective.fauna.as_mut().unwrap().animals[1].age = u64::MAX;
                let mut failed_subjective = CoreHost::begin(failed_subjective, &[(1, 1)]).unwrap();
                failed_subjective.progress(1000).unwrap();
                let before = failed_subjective.snapshot();
                assert!(failed_subjective.settle().is_err());
                assert_eq!(failed_subjective.snapshot(), before);
                let mut subjective = CoreHost::begin(subjective, &[(1, 1)]).unwrap();
                subjective.progress(500).unwrap();
                let saved = serde_json::to_string(&subjective.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                subjective.progress(500).unwrap();
                restored.progress(500).unwrap();
                subjective.settle().unwrap();
                restored.settle().unwrap();
                let state = subjective.snapshot();
                assert_eq!(state, restored.snapshot());
                let feelings = state.animal_feelings.unwrap();
                assert_eq!(feelings.affinity(2, 1), Some(2));
                assert_eq!(feelings.affinity(3, 1), Some(2));
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(2))
                        .unwrap()
                        .used,
                    0
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(3))
                        .unwrap()
                        .used,
                    1
                );
                let mut caring = hunting.clone();
                caring.gathering.as_mut().unwrap().nodes[0].available = 0;
                let container = caring
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(4))
                    .unwrap();
                *container = Container::new(
                    Place::Person(4),
                    1,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                caring.animal_care = Some(game_economy::AnimalCare {
                    elapsed_actions: false,
                    inherit_births: false,
                    policies: vec![game_economy::AnimalCarePolicy {
                        person: 4,
                        animal: Some(1),
                        good: 2,
                        quantity: 1,
                        willing: true,
                        health_at_most: 10,
                        affinity_at_least: None,
                        affinity_at_most: None,
                        pressured_by: None,
                        pressure_threshold: None,
                    }],
                });
                caring.hunting.as_mut().unwrap().policies = vec![policy(3)];
                caring.animal_feelings = Some(
                    serde_json::from_value(serde_json::json!({
                        "minds": [{"person": 4, "minimum": -10, "maximum": 10,
                            "capacity": 2, "on_feed": -2}]
                    }))
                    .unwrap(),
                );
                let mut failed_care = caring.clone();
                failed_care.fauna.as_mut().unwrap().animals[1].age = u64::MAX;
                let mut failed_care = CoreHost::begin(failed_care, &[(1, 1)]).unwrap();
                failed_care.progress(1000).unwrap();
                let before = failed_care.snapshot();
                assert!(failed_care.settle().is_err());
                assert_eq!(failed_care.snapshot(), before);
                let mut unfed = caring.clone();
                let container = unfed
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(4))
                    .unwrap();
                *container = Container::new(Place::Person(4), 1, vec![]).unwrap();
                unfed.hunting = None;
                let mut unfed = CoreHost::begin(unfed, &[(1, 1)]).unwrap();
                unfed.progress(1000).unwrap();
                unfed.settle().unwrap();
                let unfed = unfed.snapshot();
                assert_eq!(unfed.fauna.unwrap().animals[0].hunger, 2);
                assert_eq!(unfed.animal_feelings.unwrap().affinity(4, 1), Some(0));
                let mut caring = CoreHost::begin(caring, &[(1, 1)]).unwrap();
                caring.progress(500).unwrap();
                let saved = serde_json::to_string(&caring.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                caring.progress(500).unwrap();
                restored.progress(500).unwrap();
                let events = caring.settle().unwrap();
                restored.settle().unwrap();
                assert_eq!(
                    events
                        .physical_actions
                        .iter()
                        .filter(|event| event.accepted)
                        .count(),
                    1
                );
                let cared = caring.snapshot();
                assert_eq!(cared, restored.snapshot());
                assert_eq!(cared.fauna.as_ref().unwrap().animals[0].hunger, 1);
                assert_eq!(cared.fauna.as_ref().unwrap().animals[0].health, 10);
                assert_eq!(cared.animal_feelings.unwrap().affinity(4, 1), Some(-2));
                assert_eq!(
                    cared
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(4))
                        .unwrap()
                        .used,
                    0
                );
                let mut handling = hunting.clone();
                handling.hunting.as_mut().unwrap().policies = vec![policy(3)];
                let animal = &mut handling.fauna.as_mut().unwrap().animals[0];
                animal.social_response = Some(game_fauna::SocialResponse {
                    feed_affinity: 0,
                    minimum: -10,
                    maximum: 10,
                    capacity: 2,
                });
                animal.handling_response = Some(game_economy::AnimalHandlingResponse {
                    willing: false,
                    affinity_at_least: None,
                    affinity_at_most: None,
                    on_accept: -4,
                    on_refuse: 3,
                });
                handling.animal_handling = Some(game_economy::AnimalHandling {
                    elapsed_actions: false,
                    inherit_births: false,
                    events: vec![],
                    policies: vec![game_economy::AnimalHandlingPolicy {
                        person: 2,
                        animal: Some(1),
                        willing: true,
                        affinity_at_least: None,
                        affinity_at_most: None,
                        pressured_by: None,
                        pressure_threshold: None,
                    }],
                });
                handling.animal_feelings = Some(
                    serde_json::from_value(serde_json::json!({
                        "minds": [{"person": 2, "minimum": -10, "maximum": 10, "capacity": 2,
                            "on_handle_accepted": -1, "on_handle_refused": 2}]
                    }))
                    .unwrap(),
                );
                let mut failed_handling = handling.clone();
                failed_handling.fauna.as_mut().unwrap().animals[1].age = u64::MAX;
                let mut failed_handling = CoreHost::begin(failed_handling, &[(1, 1)]).unwrap();
                failed_handling.progress(1000).unwrap();
                let before = failed_handling.snapshot();
                assert!(failed_handling.settle().is_err());
                assert_eq!(failed_handling.snapshot(), before);
                let mut refused = CoreHost::begin(handling.clone(), &[(1, 1)]).unwrap();
                refused.progress(500).unwrap();
                let saved = serde_json::to_string(&refused.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                refused.progress(500).unwrap();
                restored.progress(500).unwrap();
                let events = refused.settle().unwrap();
                restored.settle().unwrap();
                assert!(events.physical_actions.is_empty());
                let refused = refused.snapshot();
                assert_eq!(refused, restored.snapshot());
                assert_eq!(
                    refused.animal_handling.as_ref().unwrap().events[0].outcome,
                    game_economy::AnimalHandlingOutcome::Refused
                );
                assert_eq!(
                    refused.fauna.as_ref().unwrap().animals[0].opinions[0].affinity,
                    3
                );
                assert_eq!(refused.animal_feelings.unwrap().affinity(2, 1), Some(2));
                handling.fauna.as_mut().unwrap().animals[0]
                    .handling_response
                    .as_mut()
                    .unwrap()
                    .willing = true;
                let mut accepted = CoreHost::begin(handling, &[(1, 1)]).unwrap();
                accepted.progress(1000).unwrap();
                accepted.settle().unwrap();
                let accepted = accepted.snapshot();
                assert_eq!(
                    accepted.animal_handling.as_ref().unwrap().events[0].outcome,
                    game_economy::AnimalHandlingOutcome::Accepted
                );
                assert_eq!(
                    accepted.fauna.as_ref().unwrap().animals[0].opinions[0].affinity,
                    -4
                );
                assert_eq!(accepted.animal_feelings.unwrap().affinity(2, 1), Some(-1));
                let mut combined = hunting.clone();
                combined.gathering.as_mut().unwrap().policies = vec![game_economy::GatherPolicy {
                    person: 2,
                    node: 1,
                    willing: true,
                    pressured_by: None,
                    pressure_threshold: None,
                }];
                combined.hunting.as_mut().unwrap().policies = vec![policy(2), policy(3)];
                let mut combined = CoreHost::begin(combined, &[(1, 1)]).unwrap();
                combined.progress(1000).unwrap();
                let events = combined.settle().unwrap();
                assert_eq!(
                    events
                        .physical_actions
                        .iter()
                        .filter(|event| event.accepted)
                        .count(),
                    2
                );
                assert_eq!(combined.snapshot().fauna.unwrap().animals[0].health, 0);
                hunting.hunting.as_mut().unwrap().policies = vec![policy(4)];
                let mut full = CoreHost::begin(hunting, &[(1, 1)]).unwrap();
                full.progress(1000).unwrap();
                let events = full.settle().unwrap();
                assert_eq!(events.physical_actions.len(), 1);
                assert!(!events.physical_actions[0].accepted);
                assert!(full.snapshot().fauna.unwrap().animals[0].health > 0);
                with_animals.gathering.as_mut().unwrap().policies.clear();
                let mut animals_only = CoreHost::begin(with_animals, &[(1, 1)]).unwrap();
                animals_only.progress(1000).unwrap();
                animals_only.settle().unwrap();
                let state = animals_only.snapshot();
                assert_eq!(state.gathering.unwrap().nodes[0].available, 0);
                let fauna = state.fauna.unwrap();
                assert_eq!(
                    fauna
                        .animals
                        .iter()
                        .filter(|animal| animal.hunger == 1)
                        .count(),
                    1
                );
                assert_eq!(
                    fauna
                        .animals
                        .iter()
                        .filter(|animal| animal.hunger == 2)
                        .count(),
                    1
                );
                let mut host = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                host.enable_schedule(5000, 1).unwrap();
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                let state = host.snapshot();
                assert_eq!(state.gathering.as_ref().unwrap().nodes[0].available, 0);
                let carriers: Vec<_> = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .filter(|row| matches!(row.place, Place::Person(2 | 3)) && row.used == 1)
                    .collect();
                assert_eq!(carriers.len(), 1);
                assert_eq!(carriers[0].lots[0].expires_at, Some(86401));
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(4))
                        .unwrap()
                        .lots[0]
                        .good,
                    1
                );
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
                assert_eq!(
                    restored.advance_continuous(1000, &[]).unwrap().failure,
                    None
                );
                let result = host.snapshot();
                assert_eq!(restored.snapshot(), result);
                assert_eq!(result.gathering.as_ref().unwrap().nodes[0].available, 0);
                let mut renewal = snapshot;
                renewal.gathering.as_mut().unwrap().nodes[0].regrowth = 1;
                let mut renewal = CoreHost::begin(renewal, &[(1, 1)]).unwrap();
                renewal.enable_schedule(5000, 1).unwrap();
                assert_eq!(renewal.advance_continuous(1000, &[]).unwrap().failure, None);
                assert_eq!(renewal.snapshot().gathering.unwrap().nodes[0].available, 1);
                assert_eq!(renewal.advance_continuous(1000, &[]).unwrap().failure, None);
                assert_eq!(
                    renewal
                        .snapshot()
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .filter(|row| matches!(row.place, Place::Person(2 | 3)) && row.used == 1)
                        .count(),
                    2
                );
                result
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual concentrated cultivation scaling benchmark"]
fn core_host_cultivation_benchmark() {
    use game_economy_agriculture::{Agriculture, Crop, Field, Phase, Policy};
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(count > 1);
    let taking_contested = std::env::var_os("LEGACY_TAKING_CONTEST").is_some();
    let taking = std::env::var_os("LEGACY_TAKING").is_some() || taking_contested;
    assert!(!taking || count.is_multiple_of(2));
    let work_timing = std::env::var_os("LEGACY_WORK_EXPECTATION_TIMING").is_some();
    let work_expectations =
        std::env::var_os("LEGACY_WORK_EXPECTATION_GIFTS").is_some() || work_timing;
    let work_gifts = std::env::var_os("LEGACY_WORK_PRACTICE_GIFTS").is_some() || work_expectations;
    let practice_reports = std::env::var_os("LEGACY_PRACTICE_REPORTS").is_some();
    let giving_contested = std::env::var_os("LEGACY_GIVING_CONTEST").is_some();
    let giving = std::env::var_os("LEGACY_GIVING").is_some()
        || giving_contested
        || practice_reports
        || work_gifts;
    assert!(!giving || count.is_multiple_of(2));
    let medical_contested = std::env::var_os("LEGACY_MEDICAL_CONTEST").is_some();
    let medical = std::env::var_os("LEGACY_MEDICAL").is_some() || medical_contested;
    assert!(!medical || count.is_multiple_of(2));
    assert!(!(medical && giving));
    let dependent_disease = std::env::var_os("LEGACY_DEPENDENT_DISEASE").is_some();
    let dependent = std::env::var_os("LEGACY_DEPENDENT_CARE").is_some() || dependent_disease;
    assert!(!dependent || count.is_multiple_of(3));
    let social_inheritance = std::env::var_os("LEGACY_SOCIAL_INHERITANCE").is_some();
    let personality_inheritance = std::env::var_os("LEGACY_PERSONALITY_INHERITANCE").is_some();
    let teaching_inheritance = std::env::var_os("LEGACY_TEACHING_INHERITANCE").is_some();
    let inheritance = std::env::var_os("LEGACY_BIRTH_INHERITANCE").is_some()
        || teaching_inheritance
        || personality_inheritance
        || social_inheritance;
    let birth_disease = std::env::var_os("LEGACY_BIRTH_DISEASE").is_some();
    let births = std::env::var_os("LEGACY_FAMILY_BIRTHS").is_some() || birth_disease || inheritance;
    let family_mode = std::env::var_os("LEGACY_FAMILY").is_some() || births || dependent;
    assert!(!(births && dependent));
    assert!(!births || count.is_multiple_of(2));
    let watering = std::env::var_os("LEGACY_IRRIGATION").is_some();
    let restraint_contested = std::env::var_os("LEGACY_RESTRAINT_CONTEST").is_some();
    let restraints = std::env::var_os("LEGACY_ANIMAL_RESTRAINTS").is_some() || restraint_contested;
    let product_contested = std::env::var_os("LEGACY_PRODUCT_CONTEST").is_some();
    let products = std::env::var_os("LEGACY_ANIMAL_PRODUCTS").is_some() || product_contested;
    let handling_contested = std::env::var_os("LEGACY_HANDLE_CONTEST").is_some();
    let handling = std::env::var_os("LEGACY_ANIMAL_HANDLING").is_some() || handling_contested;
    let care_contested = std::env::var_os("LEGACY_CARE_CONTEST").is_some();
    assert!(!care_contested || count > 2);
    let care = std::env::var_os("LEGACY_ANIMAL_CARE").is_some() || care_contested;
    let contested = std::env::var_os("LEGACY_HUNT_CONTEST").is_some();
    let feelings = std::env::var_os("LEGACY_ANIMAL_FEELINGS").is_some();
    let hunting = std::env::var_os("LEGACY_HUNTING").is_some()
        || contested
        || (feelings && !care && !handling);
    let wildlife = std::env::var_os("LEGACY_FAUNA").is_some()
        || hunting
        || care
        || handling
        || products
        || restraints;
    let gathering = std::env::var_os("LEGACY_GATHERING").is_some() || wildlife;
    assert!(!(watering && gathering));
    assert!(!family_mode || (!watering && !gathering));
    let exposure = std::env::var_os("LEGACY_ENVIRONMENT").is_some();
    let mut initial = fixture();
    if work_expectations {
        initial.physical.custody.tick = 1;
    }
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    if giving {
        initial.physical.goods[0].food = Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: Default::default(),
            health_effect: 0,
            shelf_days: None,
        });
        initial
            .physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                let lots = if (person <= count / 2 && !practice_reports && !work_timing)
                    || (work_timing && person > count / 2 + 1)
                {
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }]
                } else {
                    vec![]
                };
                Container::new(Place::Person(person), 1, lots).unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_unstable_by_key(|row| row.place);
    }
    if taking {
        initial
            .physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                let lots = if person > count / 2 {
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }]
                } else {
                    vec![]
                };
                Container::new(Place::Person(person), 1, lots).unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_unstable_by_key(|row| row.place);
    }
    if medical {
        initial
            .physical
            .custody
            .containers
            .extend((2..=count / 2).map(|person| {
                Container::new(
                    Place::Person(person),
                    1,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_unstable_by_key(|row| row.place);
    }
    if dependent {
        initial.physical.goods[0].food = Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: Default::default(),
            health_effect: 0,
            shelf_days: None,
        });
        initial.physical.custody.containers.extend(
            (2 * count / 3 + 1..=count)
                .into_iter()
                .map(|id| Container::new(Place::Person(id), 1, vec![]).unwrap()),
        );
        initial
            .physical
            .custody
            .containers
            .sort_unstable_by_key(|row| row.place);
    }
    if gathering && (!wildlife || hunting || care || products) {
        initial
            .physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                Container::new(
                    Place::Person(person),
                    1,
                    if care {
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }]
                    } else {
                        vec![]
                    },
                )
                .unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
    }
    if watering {
        initial.physical.goods.push(Good {
            maturation: None,
            id: 3,
            name: "water".into(),
            food: None,
        });
        initial.physical.custody.containers.push(
            Container::new(
                Place::Stock { region: 1, good: 3 },
                count,
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 3,
                    quantity: count / 2,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap(),
        );
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
    }
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: if dependent { count / 3 } else { count - 1 },
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let mut agriculture = Agriculture {
        action_clock: None,
        growth_clock: None,
        provenance: None,
        inherit_births: false,
        requests: None,
        soil: None,
        crops: vec![Crop {
            id: 1,
            seed: 1,
            seed_quantity: 1,
            output: 2,
            output_quantity: 1,
            byproducts: vec![],
            growth_ticks: 1,
        }],
        fields: (1..count)
            .map(|id| Field {
                id,
                region: 1,
                crop: 1,
                phase: if watering {
                    Phase::Growing
                } else {
                    Phase::Fallow
                },
                remaining: u32::from(watering),
            })
            .collect(),
        policies: (2..=count)
            .map(|person| Policy {
                hunger_limit: None,
                person,
                willing: true,
                pressured_by: None,
                pressure_threshold: None,
            })
            .collect(),
        max_hunger: 10,
    };
    if inheritance {
        agriculture.inherit_births = true;
        for policy in &mut agriculture.policies {
            policy.willing = false;
        }
    }
    let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
        core: initial,
        autowork: work_gifts.then(|| game_autowork::Autowork {
            next_id: 2, policies: vec![], requests: Some(game_autowork::requests::Requests {
                next_id: count + 1, elapsed: None, inherit_births: false, memory_limit: 1, work_links: vec![],
                memories: (2..=count / 2).map(|person| game_autowork::requests::Memory {
                    observer: person, worker: person + count / 2, recipe: 1, successes: 1, failures: 0, last_tick: 0,
                    last_success_at: Some(0), last_success_millis: None, last_observed_millis: None,
                    last_success: Some(game_autowork::requests::SuccessReceipt { request: person, job: person }), last_refusal_at: None,
                }).collect(), preferences: vec![], askers: vec![], pending: vec![], events: vec![],
            })
        }),
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![], practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: teaching_inheritance.then(|| game_economy::core_interval::CoreSkills {
            practice_period_millis: None,
            owner: game_economy_skills::Skills { rules: vec![game_economy_skills::Rule { recipe: 1, completions_per_level: 1, max_level: 5, work_per_level: 1, practice_each_tick: false }], aliases: vec![], catalog_training: None, records: vec![], events: vec![], lessons: vec![], teachers: (1..=count).map(|person| game_economy_skills::TeacherPolicy { person, recipe: 1, enabled: true, eligible_at: 0 }).collect(), recipe_knowledge: None, inherit_teachers: true }, practiced: vec![], completed: vec![], invoked_work: None,
        }), taking: taking.then(|| game_economy_taking::Taking {
            policies: (2..=count / 2).map(|person| game_economy_taking::Policy {
                person, target: if taking_contested { count / 2 + 1 } else { person + count / 2 },
                good: 1, quantity: 1, willing: true, interval: 1, recover_incapacitated: false,
                escalate: false, pressured_by: None, pressure_threshold: None,
                affinity_at_least: None, affinity_at_most: None, assessment_at_least: None, assessment_at_most: None,
            }).collect::<Vec<_>>().into(), ..Default::default()
        }), giving: giving.then(|| game_economy::Giving {
            elapsed_giving_unit_millis: None,
            elapsed_aid_unit_millis: None,
            elapsed_work_unit_millis: None,
            practices: if work_gifts { let mut minds: Vec<game_practices::Mind> = (2..=count / 2).map(|person| serde_json::from_value(serde_json::json!({
                "person":person,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":true,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":person,"sequence":1,"worker":person+count/2,"recipe":1,"good":1,"quantity":1,"reserve":0,"created":0,"expires":5},
                    "engagement":{"proposal":{"author":person,"sequence":1,"worker":person+count/2,"recipe":1,"good":1,"quantity":1,"reserve":0,"created":0,"expires":5},"request":person,"delivered":0}}
            })).unwrap()).collect();
            if work_expectations { minds.extend((2..=count / 2).map(|author| serde_json::from_value(serde_json::json!({
                "person":author+count/2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":false,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"received_affinity":1},
                    "experiences": if work_timing { vec![] } else { vec![serde_json::json!({"proposal":{"author":author,"sequence":1,"worker":author+count/2,"recipe":1,"good":1,"quantity":1,"reserve":0,"created":0,"expires":5},
                        "request":author,"job":author,"delivered":0,"started":1,"completed":1,"received":0,"assessed":false})] },
                    "inbox": if work_timing { vec![serde_json::json!({"proposal":{"author":author,"sequence":1,"worker":author+count/2,"recipe":1,"good":1,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true})] } else { vec![] }}
            })).unwrap())); }
            Some(game_practices::Practices { minds }) } else { practice_reports.then(|| {
                let author: game_practices::Mind = serde_json::from_value(serde_json::json!({
                    "person":2,"invent":false,"approve":true,"willing":true,"shortage_threshold":1,
                    "minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,"report_attitude":"trust","sequence":1
                })).unwrap();
                let adopter: game_practices::Mind = serde_json::from_value(serde_json::json!({
                    "person":2,"invent":false,"approve":true,"willing":true,"shortage_threshold":1,
                    "minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,"reporting":"lie"
                })).unwrap();
                let mut minds = Vec::new();
                for person in 2..=count / 2 {
                    let proposal = game_practices::Proposal { author: person, sequence: 1, recipient: person + count / 2,
                        good: 1, quantity: 1, reserve: 0, ask_hunger: 1, created: 0, expires: 5 };
                    let mut author = author.clone(); author.person = person; author.authored = vec![proposal.clone()].into();
                    let mut adopter = adopter.clone(); adopter.person = person + count / 2;
                    adopter.inbox = vec![game_practices::Received { proposal, decision: game_practices::Decision::Adopted, approved: true, delivered: 0 }].into();
                    minds.push(author); minds.push(adopter);
                }
                minds.sort_unstable_by_key(|mind| mind.person);
                game_practices::Practices { minds }
            }) }, inherit_births: false,
            policies: (2..=if practice_reports || work_gifts { 1 } else { count / 2 }).map(|person| game_economy::GivingPolicy {
                person, recipient: if giving_contested { count / 2 + 1 } else { person + count / 2 },
                good: 1, quantity: 1, recipient_hunger_at_least: 0, willing: true,
                requires_request: false, pressured_by: None, pressure_threshold: None,
            }).collect::<Vec<_>>().into(), responses: vec![].into(), learning: vec![], asking: (2..=if practice_reports { count / 2 } else { 1 }).map(|person| game_economy::FoodAsking {
                person, target: person + count / 2, alternatives: vec![], next_target: 0, min_hunger: 1,
                enabled: true, retry_ticks: 2, request_lifetime: 3, next_review: 0,
            }).collect(),
            requests: vec![], acquaintance_asking: vec![],
        }), medical: medical.then(|| game_economy::Medical {
            policies: (2..=count / 2).map(|person| game_economy::MedicalPolicy {
                person, patient: if medical_contested { count / 2 + 1 } else { person + count / 2 }, medicine: 1, quantity: 1, willing: true,
                patient_health_at_most: Some(100), pressured_by: None, pressure_threshold: None,
            }).collect(), acquaintances: vec![],
        }), goal_setbacks: vec![], purpose: std::env::var_os("LEGACY_PURPOSE").map(|_| game_economy::core_interval::CorePurpose {
            owner: game_purpose::Purpose {
                rules: game_purpose::Rules { max: 100, elapsed_period_millis: None, per_tick: 1, blocked_increase: 1, completion_relief: 2, damage_threshold: 50, damage: 1 },
                people: (1..=count).map(|person| game_purpose::Person { person, deprivation: 0, eligible_at: 0, appraisal: None }).collect(),
            }, progress: vec![],
        }), animal_restraints: restraints.then(|| game_economy::AnimalRestraints {
            policies: (2..=count).map(|person| game_economy::AnimalCapturePolicy {
                person, animal: Some(if restraint_contested { 1 } else { person }), willing: true,
                affinity_at_least: None, affinity_at_most: None, effort: 2,
                pressured_by: None, pressure_threshold: None,
            }).collect::<Vec<_>>().into(), ..Default::default()
        }), animal_products: products.then(|| game_economy::AnimalProducts {
            elapsed_actions: false,
            rules: vec![game_economy::AnimalProductRule { species: 1, good: 2, quantity: 1, grow_ticks: 1, min_age: 1, min_health: 1, max_hunger: 10 }],
            progress: (1..=count).map(|animal| game_economy::AnimalProductProgress { animal, growth: 1 }).collect(),
            policies: (2..=count).map(|person| game_economy::AnimalProductPolicy { person, animal: if product_contested { 1 } else { person }, willing: true, force_if_held: false, pressured_by: None, pressure_threshold: None }).collect(),
            events: vec![],
        }), recovery: std::env::var_os("LEGACY_RECOVERY").map(|_| game_economy::RecoveryRules { interval: 1, elapsed: None, health_per_interval: 2, rest_bonus: 4, max_hunger: 100 }),
        dependent_care: dependent.then(|| {
            let mut care: game_economy::DependentCare = serde_json::from_value(serde_json::json!({
                "rules": {"dependent_until": 2, "max_caregiver_hunger": 100, "neglect_damage": 5, "fetch_local_food": true},
                "policies": [{"person": 1, "willing": true}]
            })).unwrap();
            let policy = care.policies[0].clone();
            care.policies = (1..=2 * count / 3).map(|person| { let mut policy = policy.clone(); policy.person = person; policy }).collect();
            care
        }),
        family: family_mode.then(|| {
            let mut family: game_economy::Families = serde_json::from_value(serde_json::json!({
                "rules": {"adult_age": 2, "min_work_age": 0, "fertile_until": 20,
                    "gestation": 1, "birth_spacing": 1, "lifespan_min": 100, "lifespan_max": 100,
                    "conception_one_in": 1, "minimum_health": 1, "maximum_hunger": 100,
                    "newborn_health": 50, "mutation_per_million": 0, "mutation_step": 0},
                "members": [
                    {"id": 1, "age": 3, "reproduction_allowed": false,
                     "genome": {"sex": "Male", "alleles": [[100,100],[100,100],[100,100],[100,100]]}},
                    {"id": 2, "age": 3, "reproduction_allowed": false,
                     "genome": {"sex": "Female", "alleles": [[100,100],[100,100],[100,100],[100,100]]},
                     "pregnancy": {"father": 1, "due": 1}}
                ], "next_id": 3
            })).unwrap();
            let male = family.members[0].clone(); let female = family.members[1].clone();
            family.members = (1..=count).map(|id| {
                let mut member = if births && id.is_multiple_of(2) { female.clone() } else { male.clone() };
                member.id = id;
                if dependent && id > 2 * count / 3 {
                    let child = id - 2 * count / 3;
                    member.age = 0;
                    member.parents = vec![2 * child - 1, 2 * child].into();
                }
                if let Some(pregnancy) = &mut member.pregnancy { pregnancy.father = id - 1; }
                member
            }).collect();
            family.next_id = count + 1;
            family.rules.enroll_births = inheritance;
            family
        }),
        animal_handling: handling.then(|| game_economy::AnimalHandling {
            elapsed_actions: false,
            inherit_births: false, events: vec![], policies: (2..=count).map(|person| game_economy::AnimalHandlingPolicy {
                person, animal: Some(if handling_contested { 1 } else { person }), willing: true,
                affinity_at_least: None, affinity_at_most: None, pressured_by: None, pressure_threshold: None,
            }).collect(),
        }),
        animal_care: care.then(|| game_economy::AnimalCare { elapsed_actions: false, inherit_births: false,
            policies: (2..=count).map(|person| game_economy::AnimalCarePolicy {
                person, animal: Some(if care_contested { 1 } else { person }), good: 2, quantity: 1, willing: true, health_at_most: 10,
                affinity_at_least: None, affinity_at_most: None, pressured_by: None, pressure_threshold: None,
            }).collect(),
        }),
        animal_feelings: feelings.then(|| {
            let template: game_economy::AnimalFeelingMind =
                serde_json::from_value(serde_json::json!({
                    "person": 2, "minimum": -10, "maximum": 10, "capacity": 1, "on_hunt": 1, "on_feed": 1, "on_handle_accepted": 1
                }))
                .unwrap();
            game_economy::AnimalFeelings {
                minds: (2..=count)
                    .map(|person| {
                        let mut mind = template.clone();
                        mind.person = person;
                        mind
                    })
                    .collect(),
            }
        }),
        hunting: hunting.then(|| game_economy::Hunting {
            elapsed_actions: false,
            inherit_births: false,
            policies: (2..=count)
                .map(|person| game_economy::HuntingPolicy {
                    person,
                    animal: Some(if contested { 1 } else { person }),
                    willing: true,
                    affinity_at_least: None,
                    affinity_at_most: None,
                    hunger_at_least: None,
                    reserve_good: None,
                    reserve_below: None,
                    request_response: None,
                    pressured_by: None,
                    pressure_threshold: None,
                })
                .collect(),
        }),
        fauna: wildlife.then(|| {
            let species = game_fauna::Species {
                id: 1,
                name: "grazer".into(),
                food_good: 2,
                intake: 1,
                hunger_per_tick: 1,
                relief_per_unit: 1,
                starvation_threshold: 10,
                starvation_damage: 1,
                max_health: 10,
                adult_age: 1,
                fertile_until: 10,
                lifespan: 30,
                gestation: 1,
                conception_one_in: 1,
                mate_desire: None,
                mate_choice: None,
                traits: None,
                hardiness_trait: None,
                breeding_max_hunger: 5,
                newborn_health: 8,
                mutation_per_million: 0,
                mutation_step: 0,
                climate: None,
                hunting: hunting.then_some(game_fauna::HuntYield {
                    good: 2,
                    quantity: 1,
                    success_per_thousand: 1000,
                }),
                newborn_social_response: None,
                newborn_handling_response: None,
                newborn_restraint_response: None,
            };
            let animal = |id| game_fauna::Animal {
                id,
                species: 1,
                region: 1,
                age: 1,
                health: 10,
                hunger: 1,
                genome: game_genetics::Genome {
                    sex: game_genetics::Sex::Male,
                    alleles: [[100; 2]; 4],
                    mate_desire: [500, 500],
                    named_loci: None,
                },
                pregnancy: None,
                parents: None,
                social_response: handling.then_some(game_fauna::SocialResponse { feed_affinity: 0, minimum: -10, maximum: 10, capacity: 1 }),
                handling_response: (handling || products).then_some(game_economy::AnimalHandlingResponse { willing: true, affinity_at_least: None, affinity_at_most: None, on_accept: 1, on_refuse: 0 }),
                restraint_response: restraints.then_some(game_economy::AnimalRestraintResponse {
                    yield_willingly: false, yield_affinity_at_least: None, yield_affinity_at_most: None,
                    resistance: 1, escape_willing: false, escape_effort: 0,
                    on_yielded: 0, on_forced: 0, on_resisted: 0, on_released: 0, on_release_blocked: 0,
                }),
                opinions: vec![],
            };
            game_fauna::Fauna {
                species: vec![species],
                animals: (1..=count).map(animal).collect(),
                next_id: count + 1,
                last_tick: 0,
                lifecycle_period_millis: None,
                dispersal: None,
                recent_deaths: vec![],
            }
        }),
        environment: exposure.then(|| game_environment::Environment {
            thermal: None,
            hearths: None,
            clothing: vec![],
            clothing_choices: vec![],
            exposure_period_millis: None,
            season_unit_millis: None,
            regions: vec![game_environment::Hazard {
                region: 1,
                damage: 2,
                shelter: (count / 2) as u32,
                shelter_reduction: 2,
                shelter_good: None,
            }],
            seasons: vec![game_environment::Season {
                storage_celsius: None,
                name: "mild".into(),
                duration: 1,
                food_growth_per_thousand: 1000,
                exposure_per_thousand: 1000,
                planting_allowed: true,
                tending_allowed: true,
                harvest_allowed: true,
            }],
        }),
        irrigation: watering.then(|| game_economy_agriculture::irrigation::Irrigation {
            elapsed_actions: false,
            water: 3,
            capacity: 1,
            minimum_growth: 1,
            evaporation: 0,
            evaporation_period_millis: None,
            moisture: (1..count)
                .map(|field| game_economy_agriculture::irrigation::Moisture { field, amount: 0, evaporation_remainder: 0 })
                .collect(),
            choices: (2..=count)
                .map(|person| game_economy_agriculture::irrigation::Choice {
                        hunger_limit: None,
                    person,
                    field: person - 1,
                    quantity: 1,
                    willing: true,
                    pressured_by: None,
                    fear_at_least: None,
                    obligation_at_least: None,
                    disregard_claims: false,
                })
                .collect(),
            events: vec![],
        }),
        agriculture: ((!gathering && !family_mode && !medical && !giving && !taking) || inheritance).then_some(agriculture),
        gathering: (gathering || inheritance).then(|| game_economy::Gathering {
            wild_plants: None,
            elapsed_renewal: false, elapsed_actions: false, max_hunger: 10,
            inherit_births: inheritance,
            nodes: vec![game_economy::ResourceNode {
                id: 1,
                region: 1,
                good: 2,
                available: count / 2,
                capacity: count,
                regrowth: 0, renewal_rate: None, renewal_remainder: 0,
                seasonal: false,
                yield_per_action: 1,
            }],
            policies: (2..=if wildlife { 1 } else { count })
                .map(|person| game_economy::GatherPolicy {
                    person,
                    node: 1,
                    willing: !inheritance,
                    pressured_by: None,
                    pressure_threshold: None,
                })
                .collect(),
        }),
        health: if medical { Some(game_economy::core_interval::CoreHealth {
            owner: game_disease::Disease {
                time_unit_millis: None,
                strains: vec![game_disease::Strain { id: 1, name: "fever".into(), incubation: 0,
                    infectious_ticks: 3, immunity_ticks: 0, damage_per_tick: 0,
                    transmission_per_million: 1_000_000, combat_transmission_per_million: 0, birth_transmission_per_million: 0 }],
                treatments: vec![game_disease::Treatment { strain: 1, medicine: 1 }],
                cases: (count / 2 + 1..=count).map(|person| game_disease::Case { person, strain: 1, infected_at: 0, infected_at_millis: None, source: None }).collect(), events: vec![],
            }, treatment: vec![], last_tick: None,
        }) } else { (birth_disease || dependent_disease).then(|| game_economy::core_interval::CoreHealth {
            owner: game_disease::Disease {
                time_unit_millis: None,
                strains: vec![game_disease::Strain { id: 1, name: "fever".into(), incubation: 0,
                    infectious_ticks: 3, immunity_ticks: 0, damage_per_tick: 1,
                    transmission_per_million: if dependent_disease { 1_000_000 } else { 0 }, combat_transmission_per_million: 0,
                    birth_transmission_per_million: if birth_disease { 1_000_000 } else { 0 } }],
                treatments: vec![], cases: if dependent_disease {
                    (1..=2 * count / 3).map(|person| game_disease::Case { person, strain: 1, infected_at: 0, infected_at_millis: None, source: None }).collect()
                } else {
                    (2..=count).step_by(2).map(|person| game_disease::Case { person, strain: 1, infected_at: 0, infected_at_millis: None, source: None }).collect()
                }, events: vec![],
            }, treatment: vec![], last_tick: None,
        }) },
        social: social_inheritance.then(|| game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None, owner: game_social::Social { inherit_births: true, rules: game_social::Rules { interval: 1, min_health: 1, max_hunger: 100, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None }, participants: (1..=count).map(|person| game_social::Participant { person, willing: true }).collect(), pressures: vec![], relationships: vec![], events: vec![], needs: None }, last_tick: None }), personality: personality_inheritance.then(|| game_economy_dynamics::personality::Personality {
            social_urgency_per_isolation: 0, inherit_births: true,
            people: (1..=count).map(|person| game_economy_dynamics::personality::Person { person, sociability: 500, diligence: 500 }).collect(),
        }),
        knowledge: None,
        claims: inheritance.then(|| {
            let mut owner: game_economy_claims::Claims = serde_json::from_value(serde_json::json!({
                "inherit_births": true, "preferences": [{"person": 1, "disregard_others": true}]
            })).unwrap();
            let preference = owner.preferences[0].clone();
            owner.preferences = (1..=count).map(|person| { let mut preference = preference.clone(); preference.person = person; preference }).collect();
            owner
        }),
        food_search: None,
        opinions: work_expectations.then(|| serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()),
        goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.progress(1000).unwrap();
            if work_timing {
                let mut staged = host.snapshot();
                let n = count / 2 - 1;
                staged.practice_work_evidence.starts = (2..=count / 2).map(|person| game_economy_work::StartedRequest { request: person, requester: person, worker: person + count / 2, recipe: 1, job: person }).collect();
                staged.practice_work_evidence.start_times = (2..=count / 2).enumerate().map(|(index, person)| (person, 1, 10, index as u64)).collect();
                staged.practice_work_evidence.finished = (2..=count / 2).collect();
                staged.practice_work_evidence.gifts = (2..=count / 2).enumerate().map(|(index, person)| (person + count / 2, person, 1, 1, 20, n + index as u64)).collect();
                host = CoreHost::resume(staged).unwrap();
            }
            let start = std::time::Instant::now();
            let events = host.settle().unwrap();
            let elapsed = start.elapsed();
            assert_eq!(
                events
                    .physical_actions
                    .iter()
                    .filter(|row| row.accepted)
                    .count(),
                if practice_reports || work_timing {
                    0
                } else if taking {
                    if taking_contested { 1 } else { (count / 2 - 1) as usize }
                } else if giving {
                    if giving_contested { 1 } else { (count / 2 - 1) as usize }
                } else if medical {
                    if medical_contested {
                        1
                    } else {
                        (count / 2 - 1) as usize
                    }
                } else if dependent {
                    (count / 3) as usize
                } else if family_mode {
                    0
                } else if care {
                    (count - 1) as usize
                } else if hunting && contested {
                    1
                } else if hunting {
                    (count - 1) as usize
                } else if products {
                    if product_contested {
                        1
                    } else {
                        (count - 1) as usize
                    }
                } else if wildlife {
                    0
                } else if watering || gathering {
                    (count / 2) as usize
                } else {
                    (count - 1) as usize
                }
            );
            let state = host.snapshot();
            if practice_reports {
                let practices = state.giving.as_ref().unwrap().practices.as_ref().unwrap();
                assert_eq!(practices.minds.iter().filter(|mind| mind.sent_reports.iter().any(|report| report.claimed_ready)).count(), (count / 2 - 1) as usize);
            }
            if giving && !practice_reports {
                assert_eq!(state.core.physical.custody.containers.iter()
                    .filter(|container| matches!(container.place, Place::Person(id) if id > count / 2) && container.used == 1).count(),
                    if giving_contested { 1 } else { (count / 2 - 1) as usize });
            }
            if taking {
                assert_eq!(state.taking.as_ref().unwrap().events.iter().filter(|event| event.outcome == game_economy_taking::Outcome::Transferred).count(), if taking_contested { 1 } else { (count / 2 - 1) as usize });
            }
            if work_gifts && !work_timing {
                assert!(state.giving.as_ref().unwrap().practices.as_ref().unwrap().minds.iter().all(|mind| mind.work.as_ref().unwrap().engagement.is_none()));
            }
            if work_expectations {
                assert_eq!(state.opinions.as_ref().unwrap().records.iter().filter(|row| row.affinity == 1).count(), (count / 2 - 1) as usize);
            }
            if medical {
                let health = &state.health.as_ref().unwrap().owner;
                assert_eq!(health.cases.len(), (count / 2) as usize);
                assert_eq!(
                    health
                        .cases
                        .iter()
                        .filter(|case| case.person <= count / 2)
                        .count(),
                    if medical_contested {
                        1
                    } else {
                        (count / 2 - 1) as usize
                    }
                );
            }
            if social_inheritance { assert_eq!(state.social.as_ref().unwrap().owner.participants.len(), (count + count / 2) as usize); }
            if personality_inheritance { assert_eq!(state.personality.as_ref().unwrap().people.len(), (count + count / 2) as usize); }
            if teaching_inheritance {
                assert_eq!(state.skills.as_ref().unwrap().owner.teachers.len(), (count + count / 2) as usize);
            }
            if family_mode {
                let family = state.family.as_ref().unwrap();
                assert_eq!(family.totals.births, if births { count / 2 } else { 0 });
                if inheritance {
                    assert_eq!(
                        state.agriculture.as_ref().unwrap().policies.len(),
                        (count - 1 + count / 2) as usize
                    );
                    assert_eq!(
                        state.gathering.as_ref().unwrap().policies.len(),
                        (count - 1 + count / 2) as usize
                    );
                    assert_eq!(
                        state.claims.as_ref().unwrap().preferences.len(),
                        (count + count / 2) as usize
                    );
                }
                if birth_disease {
                    let health = &state.health.as_ref().unwrap().owner;
                    assert_eq!(health.cases.len(), count as usize);
                    assert_eq!(health.events.len(), (count / 2) as usize);
                }
                assert_eq!(
                    state.core.people.len(),
                    (count + if births { count / 2 } else { 0 }) as usize
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .filter(|row| matches!(row.place, Place::Person(_)))
                        .count(),
                    if dependent {
                        (count / 3) as usize
                    } else if births {
                        (count / 2) as usize
                    } else {
                        0
                    }
                );
            }
            if dependent_disease {
                assert_eq!(
                    state.health.as_ref().unwrap().owner.cases.len(),
                    count as usize
                );
                assert_eq!(
                    state.health.as_ref().unwrap().owner.events.len(),
                    (count / 3) as usize
                );
            }
            if dependent {
                assert_eq!(
                    state
                        .dependent_care
                        .as_ref()
                        .unwrap()
                        .events
                        .iter()
                        .filter(|event| event.caregiver.is_some())
                        .count(),
                    (count / 3) as usize
                );
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .filter(|row| matches!(row.place, Place::Person(_)) && row.used == 1)
                        .count(),
                    (count / 3) as usize
                );
            }
            if watering {
                let events = &state.irrigation.as_ref().unwrap().events;
                assert_eq!(events.len(), (count - 1) as usize);
                assert_eq!(
                    events.iter().filter(|event| event.accepted).count(),
                    (count / 2) as usize
                );
            }
            if gathering {
                assert_eq!(
                    state.gathering.as_ref().unwrap().nodes[0].available,
                    if hunting && !contested {
                        count / 2 - 1
                    } else {
                        0
                    }
                );
                if care {
                    let animals = &state.fauna.as_ref().unwrap().animals;
                    assert!(animals.iter().all(|animal| animal.health > 0));
                    assert_eq!(
                        animals
                            .iter()
                            .map(|animal| u64::from(animal.hunger))
                            .sum::<u64>(),
                        if care_contested {
                            2 * count - 1 - count / 2
                        } else {
                            count + 1 - count / 2
                        }
                    );
                    assert_eq!(
                        state
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .filter(|row| matches!(row.place, Place::Person(_)) && row.used == 0)
                            .count(),
                        (count - 1) as usize
                    );
                    if feelings {
                        assert_eq!(
                            state
                                .animal_feelings
                                .as_ref()
                                .unwrap()
                                .minds
                                .iter()
                                .filter(|mind| mind.opinions.len() == 1)
                                .count(),
                            (count - 1) as usize
                        );
                    }
                } else if hunting {
                    if feelings {
                        assert_eq!(
                            state
                                .animal_feelings
                                .as_ref()
                                .unwrap()
                                .minds
                                .iter()
                                .filter(|mind| mind.opinions.len() == 1)
                                .count(),
                            if contested { 1 } else { (count - 1) as usize }
                        );
                    }
                    assert_eq!(
                        state
                            .fauna
                            .as_ref()
                            .unwrap()
                            .animals
                            .iter()
                            .filter(|animal| animal.health == 0)
                            .count(),
                        if contested { 1 } else { (count - 1) as usize }
                    );
                    assert_eq!(
                        state
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .filter(|row| matches!(row.place, Place::Person(_)) && row.used == 1)
                            .count(),
                        if contested { 1 } else { (count - 1) as usize }
                    );
                } else if wildlife {
                    if restraints {
                        assert_eq!(
                            state.animal_restraints.as_ref().unwrap().holds.len(),
                            if restraint_contested {
                                1
                            } else {
                                (count - 1) as usize
                            }
                        );
                    }
                    if products {
                        assert_eq!(
                            state
                                .animal_products
                                .as_ref()
                                .unwrap()
                                .events
                                .iter()
                                .filter(|event| event.outcome
                                    == game_economy::AnimalProductOutcome::Collected)
                                .count(),
                            if product_contested {
                                1
                            } else {
                                (count - 1) as usize
                            }
                        );
                    }
                    if handling {
                        let expected = if handling_contested {
                            1
                        } else {
                            (count - 1) as usize
                        };
                        assert_eq!(
                            state.animal_handling.as_ref().unwrap().events.len(),
                            expected
                        );
                        assert_eq!(
                            state
                                .fauna
                                .as_ref()
                                .unwrap()
                                .animals
                                .iter()
                                .filter(|animal| animal.opinions.len() == 1)
                                .count(),
                            expected
                        );
                        if feelings {
                            assert_eq!(
                                state
                                    .animal_feelings
                                    .as_ref()
                                    .unwrap()
                                    .minds
                                    .iter()
                                    .filter(|mind| mind.opinions.len() == 1)
                                    .count(),
                                expected
                            );
                        }
                    }
                    let animals = &state.fauna.as_ref().unwrap().animals;
                    assert_eq!(
                        animals.iter().filter(|animal| animal.hunger == 1).count(),
                        (count / 2) as usize
                    );
                    assert_eq!(
                        animals.iter().filter(|animal| animal.hunger == 2).count(),
                        (count - count / 2) as usize
                    );
                } else {
                    assert_eq!(
                        state
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .filter(|row| matches!(row.place, Place::Person(_)) && row.used == 1)
                            .count(),
                        (count / 2) as usize
                    );
                }
            } else if !family_mode && !medical && !giving && !taking {
                assert_eq!(
                    state
                        .agriculture
                        .as_ref()
                        .unwrap()
                        .fields
                        .iter()
                        .filter(|field| field.phase == Phase::Growing)
                        .count(),
                    (count - 1) as usize
                );
            }
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&state).unwrap().hash(&mut hash);
            println!(
                "workers={workers} cultivation_actions={} elapsed={:.6} fingerprint={:016x}",
                count - 1,
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
#[ignore = "manual personal meetings and reporting scaling benchmark"]
fn core_host_social_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    assert!(count > 2);
    let personality_mode = std::env::var_os("LEGACY_PERSONALITY").is_some();
    let teaching_mode = std::env::var_os("LEGACY_TEACHING").is_some();
    let literacy_mode = std::env::var_os("LEGACY_LITERACY_STUDY").is_some();
    let taking_inquiries = std::env::var_os("LEGACY_TAKING_INQUIRIES").is_some();
    let mechanical_testimony = std::env::var_os("LEGACY_MECHANICAL_TESTIMONY").is_some();
    let testimony_pressure = std::env::var_os("LEGACY_TESTIMONY_PRESSURE").is_some();
    let mechanical_witness = std::env::var_os("LEGACY_MECHANICAL_WITNESS").is_some();
    assert!(!testimony_pressure || mechanical_testimony);
    assert!(!mechanical_witness || (mechanical_testimony && !testimony_pressure));
    let taking_reports = std::env::var_os("LEGACY_TAKING_REPORTS").is_some() || taking_inquiries;
    let treatment = std::env::var_os("LEGACY_TREATMENT").is_some();
    let disease = std::env::var_os("LEGACY_DISEASE").is_some() || treatment;
    let mut initial = fixture();
    initial.physical.custody.tick = 1;
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel.as_mut().unwrap().journeys.clear();
    initial.nutrition = None;
    initial.pending_food.clear();
    if treatment {
        initial
            .physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                Container::new(
                    Place::Person(person),
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
    }
    let social = game_economy::core_interval::CoreSocial {
        stock_questions: None,
        personal_inquiry: None,
        wellbeing: None,
        elapsed: None,
        language: None,
        signals: None,
        owner: game_social::Social {
            inherit_births: false,
            rules: game_social::Rules {
                interval: 1,
                min_health: 1,
                max_hunger: 10,
                familiarity_gain: 1,
                familiarity_max: 10,
                relationship_retention: None,
            },
            participants: (2..=count)
                .map(|person| game_social::Participant {
                    person,
                    willing: true,
                })
                .collect(),
            pressures: vec![],
            relationships: vec![],
            events: vec![],
            needs: None,
        },
        last_tick: None,
    };
    let knowledge = game_economy_knowledge::Knowledge {
        episodes: None,
        max_records: 2,
        retention: vec![],
        minds: (2..=count)
            .map(|person| game_economy_knowledge::Mind {
                person,
                remember_people: false,
                people_seen: vec![],
                people_reporting: None,
                people_reports: vec![],
                reporting: Some(game_economy_knowledge::Reporting {
                    willing: true,
                    pressure_threshold: None,
                }),
                stock_survey: None, misreport: None,
                records: vec![game_economy_knowledge::Record {
                    region: 2,
                    food: 10,
                    survey: None,
                    observed_at_millis: None,
                    observed_at: 0,
                    witness: person,
                    learned_from: None,
                }],
            })
            .collect(),
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: disease.then(|| game_economy::core_interval::CoreHealth {
            treatment: if treatment {
                (2..=count)
                    .map(|person| game_economy_treatment::Policy {
                        person,
                        medicine: 2,
                        quantity: 1,
                        willing: true,
                        health_at_most: Some(100),
                    })
                    .collect()
            } else {
                vec![]
            },
            owner: game_disease::Disease {
                time_unit_millis: None,
                strains: vec![game_disease::Strain {
                    id: 1,
                    name: "fever".into(),
                    incubation: 0,
                    infectious_ticks: 5,
                    immunity_ticks: 0,
                    damage_per_tick: 1,
                    transmission_per_million: 1_000_000,
                    combat_transmission_per_million: 0,
                    birth_transmission_per_million: 0,
                }],
                treatments: if treatment {
                    vec![game_disease::Treatment {
                        strain: 1,
                        medicine: 2,
                    }]
                } else {
                    vec![]
                },
                cases: (2..=count)
                    .step_by(if treatment { 1 } else { 2 })
                    .map(|person| game_disease::Case {
                        person,
                        strain: 1,
                        infected_at: 0,
                        infected_at_millis: None,
                        source: None,
                    })
                    .collect(),
                events: vec![],
            },
            last_tick: None,
        }),
        claims: None,
        social: Some(social),
        personality: personality_mode.then(|| game_economy_dynamics::personality::Personality {
            social_urgency_per_isolation: 0,
            inherit_births: false,
            people: (2..=count)
                .map(|person| game_economy_dynamics::personality::Person {
                    person,
                    sociability: 1000,
                    diligence: 1000,
                })
                .collect(),
        }),
        food_search: None,
        knowledge: Some(knowledge),
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut snapshot = snapshot;
            if mechanical_testimony {
                let memories: Vec<_> = (2..=count).map(|person| serde_json::json!({
                    "person":person,"capacity":4,"retain":true,
                    "communication":{"share":!testimony_pressure,"receive":true,"share_fear_at_least":if testimony_pressure {Some(1)} else {None}},
                    "observations":[{"tick":0,"actor":person,"apparatus":1,"output_part":1,
                        "input_force":100,"input_distance":100,"load_force":1,"outcome":"moved",
                        "available_force":100,"travel":100,"delivered_work":100,"broken_parts":[]}]
                })).collect();
                snapshot.mechanics = Some(serde_json::from_value(serde_json::json!({
                    "world":{"catalog":{"components":[{"id":1,"name":"part","force_ratio_numerator":1,"force_ratio_denominator":1,"efficiency_per_mille":1000,"max_input_force":1000}]},
                        "apparatus":[{"id":1,"parts":[{"id":1,"component":1,"parent":null,"share_per_mille":1000}]}]},
                    "materials":[{"component":1,"good":1}],"capabilities":[],"memories":memories,"observations":[]
                })).unwrap());
                if mechanical_witness {
                    let mut probe = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                    for pair in probe.meet_autonomously(&[]).unwrap() {
                        let memories = &mut snapshot.mechanics.as_mut().unwrap().memories;
                        let index = memories.binary_search_by_key(&pair.b, |row| row.person).unwrap();
                        memories[index].witnessed.push(game_economy::core_interval::WitnessedMechanicalResult {
                            actor: pair.a, tick: 0, apparatus: 1, outcome: game_mechanics::Outcome::Moved,
                        });
                    }
                }
                let meaning = game_language::Meaning::MechanicalResult { apparatus: 1, outcome: 0 };
                let minds: Vec<_> = (2..=count).map(|person| serde_json::json!({
                    "person":person,"initiative":1000,"adoption":1000,
                    "mechanical_interest":if mechanical_witness {Some(10)} else {None},
                    "words":if mechanical_witness {vec![]} else {vec![serde_json::json!({"meaning":meaning,"sounds":[0]})]},
                    "topic_policy":{"idle":0,"preferences":if mechanical_witness {vec![]} else {vec![serde_json::json!({"meaning":meaning,"enabled":true,"value":10})]}}
                })).collect();
                snapshot.social.as_mut().unwrap().language = Some(serde_json::from_value(serde_json::json!({
                    "rules":{"sounds":["a"],"word_length":1,"capacity":4},"minds":minds,"events":[]
                })).unwrap());
                if testimony_pressure {
                    let mut probe = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                    let pairs = probe.meet_autonomously(&[]).unwrap();
                    let mut records: Vec<_> = pairs.iter().flat_map(|pair| [(pair.a, pair.b), (pair.b, pair.a)]).collect();
                    records.sort_unstable();
                    let records: Vec<_> = records.into_iter().map(|(observer, target)| serde_json::json!({"observer":observer,"target":target,"trust":0,"fear":1})).collect();
                    snapshot.opinions = Some(serde_json::from_value(serde_json::json!({
                        "rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}},"records":records
                    })).unwrap());
                }
            }
            if literacy_mode {
                let mut probe = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                let pairs = probe.meet_autonomously(&[]).unwrap();
                for (id, name) in [(3, "paper"), (4, "ink"), (5, "page")] {
                    snapshot.core.physical.goods.push(Good { maturation: None, id, name: name.into(), food: None });
                }
                let mut pages = Vec::new();
                let mut literacy = Vec::new();
                let mut studies = Vec::new();
                for (i, pair) in pairs.iter().enumerate() {
                    let item = i as u64 + 1;
                    snapshot.core.physical.custody.containers.push(Container::new(Place::Person(pair.a), 10, vec![Lot { batch: None, item: Some(item), good: 5, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap());
                    pages.push(serde_json::json!({"item":item,"author":pair.a,"script":1,"written_at":0,"text":"A page"}));
                    literacy.push(serde_json::json!({"person":pair.a,"script":1,"read":true}));
                    studies.push(serde_json::json!({"person":pair.b,"script":1,"required":1,"enabled":true}));
                }
                snapshot.core.physical.custody.containers.sort_by_key(|row| row.place);
                snapshot.writing = Some(serde_json::from_value(serde_json::json!({"paper":3,"ink":4,"page":5,"paper_quantity":1,"ink_quantity":1,"next_item":pairs.len()+1,"pages":pages,"literacy":literacy,"study":studies})).unwrap());
            }
            if taking_reports {
                let mut probe = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                let pairs = probe.meet_autonomously(&[]).unwrap();
                let witnesses = pairs
                    .iter()
                    .map(|event| game_economy_taking::Witness {
                        person: event.a,
                        actor: 1,
                        target: Some(2),
                        notices: true,
                        last_seen: Some(game_economy_taking::ObservedTaking {
                            tick: 0,
                            target: 2,
                            good: 1,
                            quantity: 1,
                            outcome: game_economy_taking::Outcome::Transferred,
                        }),
                        ..Default::default()
                    })
                    .collect::<Vec<_>>();
                let report_policies = pairs
                    .iter()
                    .map(|event| game_economy_taking::ReportPolicy {
                        person: event.a,
                        recipient: event.b,
                        actor: 1,
                        willing: true,
                        pressure_threshold: None,
                        claimed_outcome: Some(game_economy_taking::Outcome::Resisted),
                        source: game_economy_taking::ReportSource::Observed,
                        heard_from: None,
                        details: None,
                    })
                    .collect::<Vec<_>>();
                let complaints = if taking_inquiries {
                    pairs
                        .iter()
                        .map(|event| game_economy_taking::Complaint {
                            author: event.a,
                            recipient: event.b,
                            witness: event.a,
                            account: game_economy_taking::ComplaintAccount {
                                actor: 1,
                                target: 2,
                                good: 1,
                                quantity: 1,
                                observed_at: 0,
                                outcome: game_economy_taking::Outcome::Transferred,
                                source: None,
                            },
                            created_at: 0,
                            expires_at: 5,
                            decision: game_economy_taking::ComplaintDecision::Pending,
                            decided_at: None,
                            elapsed: None,
                            previous_case: None,
                            answer: None,
                        })
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                let complaint_preferences = if taking_inquiries {
                    pairs
                        .iter()
                        .map(|event| game_economy_taking::ComplaintPreference {
                            person: event.b,
                            willing: true,
                            pressure_threshold: None,
                        })
                        .collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                let inquiry_pursuit = if taking_inquiries {
                    pairs.iter().map(|event| event.a).collect::<Vec<_>>()
                } else {
                    Vec::new()
                };
                snapshot.taking = Some(game_economy_taking::Taking {
                    complaints: complaints.into(),
                    complaint_preferences: complaint_preferences.into(),
                    inquiry_pursuit: inquiry_pursuit.into(),
                    witnesses: witnesses.into(),
                    report_policies: report_policies.into(),
                    ..Default::default()
                });
            }
            if teaching_mode {
                let mut probe = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
                let pairs = probe.meet_autonomously(&[]).unwrap();
                let records: Vec<game_economy_skills::Record> = pairs.iter().map(|event| serde_json::from_value(serde_json::json!({"person":event.a,"recipe":1,"completions":1,"credited_jobs":[{"job":event.a,"finished_at":0}]})).unwrap()).collect();
                let teachers: Vec<_> = pairs.iter().map(|event| game_economy_skills::TeacherPolicy { person: event.a, recipe: 1, enabled: true, eligible_at: 0 }).collect();
                snapshot.skills = Some(game_economy::core_interval::CoreSkills {
                    practice_period_millis: None,
                    owner: game_economy_skills::Skills { rules: vec![game_economy_skills::Rule { recipe: 1, completions_per_level: 1, max_level: 5, work_per_level: 1, practice_each_tick: false }], aliases: vec![], catalog_training: None, records, events: vec![], lessons: vec![], teachers, recipe_knowledge: None, inherit_teachers: false }, practiced: vec![], completed: vec![], invoked_work: None,
                });
            }
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            if treatment {
                let result = host.treat_autonomously(&[]).unwrap();
                let elapsed = start.elapsed();
                assert_eq!(result.actors.len(), (count - 1) as usize);
                assert!(result.outcomes.iter().all(|row| row.accepted));
                assert!(
                    host.snapshot()
                        .health
                        .as_ref()
                        .unwrap()
                        .owner
                        .cases
                        .is_empty()
                );
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                serde_json::to_vec(&host.snapshot())
                    .unwrap()
                    .hash(&mut hash);
                println!(
                    "workers={workers} treatments={} elapsed={:.6} fingerprint={:016x}",
                    result.actors.len(),
                    elapsed.as_secs_f64(),
                    hash.finish()
                );
                return;
            }
            let meetings = host.meet_autonomously(&[]).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(meetings.len(), ((count - 1) / 2) as usize);
            if mechanical_testimony {
                if mechanical_witness {
                    assert_eq!(host.snapshot().social.unwrap().language.unwrap().events.iter().filter(|event| event.learned).count(), meetings.len());
                } else {
                    assert_eq!(host.snapshot().mechanics.unwrap().memories.iter().map(|memory| memory.testimony.len()).sum::<usize>(), meetings.len());
                }
            }
            if teaching_mode { assert_eq!(host.snapshot().skills.unwrap().owner.lessons.len(), meetings.len()); }
            if literacy_mode { assert_eq!(host.snapshot().writing.unwrap().study.iter().filter(|row| row.progress == 1).count(), meetings.len()); }
            if taking_reports {
                let taking = host.snapshot().taking.unwrap();
                assert_eq!(taking.reports.len(), meetings.len());
                if taking_inquiries {
                    assert_eq!(
                        taking
                            .complaints
                            .iter()
                            .filter(|row| row.decision
                                == game_economy_taking::ComplaintDecision::Accepted)
                            .count(),
                        meetings.len()
                    );
                }
            }
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!(
                "workers={workers} meetings={} elapsed={:.6} fingerprint={:016x}",
                meetings.len(),
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
fn core_host_clears_old_request_events_at_the_boundary() {
    use game_autowork::requests::{Outcome, Preference, Request, Requests};
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let requests = Requests {
        elapsed: None,
        next_id: 2,
        inherit_births: false,
        memory_limit: 4,
        work_links: vec![],
        memories: vec![],
        preferences: vec![Preference {
            person: 2,
            effort: 5,
            help_value: 0,
            affinity_weight: 0,
            trust_weight: 0,
            hunger_weight: 0,
            offer_value: None,
            disregard_claims: false,
        }],
        askers: vec![],
        pending: vec![Request {
            elapsed: None,
            id: 1,
            requester: 1,
            worker: 2,
            region: 1,
            recipe: 1,
            created_at: 0,
            expires: 5,
        }],
        events: vec![],
    };
    let auto = game_autowork::Autowork {
        next_id: 2,
        policies: vec![],
        requests: Some(requests),
    };
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: Some(auto),
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    assert_eq!(
        host.respond_to_work_requests(&[], 1).unwrap().events[0].outcome,
        Outcome::Refused
    );
    assert_eq!(
        host.snapshot()
            .autowork
            .as_ref()
            .unwrap()
            .requests
            .as_ref()
            .unwrap()
            .events
            .len(),
        1
    );
    host.progress(1000).unwrap();
    host.settle().unwrap();
    let snapshot = host.snapshot();
    let owner = snapshot.autowork.unwrap().requests.unwrap();
    assert!(owner.events.is_empty());
    assert_eq!(owner.memories.len(), 1);
}

#[test]
fn scheduled_personal_goals_create_requests_and_count_only_witnessed_help() {
    use game_autowork::requests::{Asker, Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![Asker { person: 2, interval: 1, lifetime: 3, retry_after_offer: false }],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: None, goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let saved: CoreHostSnapshot = serde_json::from_str(&saved).unwrap();
            let mut absent = saved.clone();
            absent.core.people[1].region = Some(2);
            let mut absent = CoreHost::resume(absent).unwrap();
            assert_eq!(absent.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(absent.snapshot().goals.unwrap().people[0].progress, 0);
            let mut present = CoreHost::resume(saved).unwrap();
            assert_eq!(present.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = present.snapshot();
            assert_eq!(snapshot.goals.as_ref().unwrap().people[0].progress, 1);
            snapshot
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn work_practice_asks_then_freely_gives_for_witnessed_work() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers, willing| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: None, goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":willing,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let first = host.snapshot();
            assert_eq!(first.practice_work_asks.len(), 1);
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            assert!(second.practice_work_asks.is_empty());
            assert!(second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().engagement.is_some());
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let worker = snapshot.core.physical.custody.containers.iter().find(|container| container.place == Place::Person(1)).unwrap();
            assert_eq!(worker.used, u64::from(willing));
            snapshot
        })
    };
    for willing in [true, false] {
        assert_eq!(run(1, willing), run(6, willing));
    }
}

#[test]
fn worker_subjectively_reacts_to_received_or_missing_work_gift() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers, willing| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":-3,"received_affinity":2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":willing,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let first = host.snapshot();
            assert_eq!(first.practice_work_asks.len(), 1);
            assert_eq!(first.practice_work_evidence.starts.len(), 1);
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            assert!(second.practice_work_asks.is_empty());
            assert!(second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work.as_ref().unwrap().engagement.is_some());
            let experience = &second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences[0];
            assert_eq!(experience.completed, Some(2));
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let worker = snapshot.core.physical.custody.containers.iter().find(|container| container.place == Place::Person(1)).unwrap();
            assert_eq!(worker.used, u64::from(willing));
            let relation = snapshot.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 1 && row.target == 2).unwrap();
            assert_eq!(relation.affinity, if willing { 2 } else { -3 });
            snapshot
        })
    };
    for willing in [true, false] {
        assert_eq!(run(1, willing), run(6, willing));
    }
}

#[test]
fn same_interval_delivery_respects_its_order_relative_to_work_start() {
    use game_autowork::requests::{Preference, Requests};
    let run = |workers, after_start: bool| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: Some(serde_json::from_value(serde_json::json!({"next_id":1})).unwrap()), sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":-3,"received_affinity":2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            assert_eq!(host.advance_continuous(1000, &[2]).unwrap().failure, None);
            assert_eq!(host.advance_continuous(1, &[2]).unwrap().failure, None);
            let deliver = |host: &mut CoreHost| {
                let ids = host.propose_agreements(&[game_agreements::Proposal { debtor: 2, creditor: 1, good: 2, quantity: 1, due: 5 }]).unwrap();
                host.decide_agreements(&[game_agreements::Decision { contract: ids[0], actor: 1, accept: true }]).unwrap();
                assert!(host.deliver_agreements(&[game_agreements::Delivery { contract: ids[0], actor: 2, quantity: 1 }]).unwrap()[0].accepted);
            };
            if !after_start { deliver(&mut host); }
            assert_eq!(host.ask_for_work(&[]).unwrap(), vec![2]);
            let events = host.respond_to_work_requests(&[], 1).unwrap().events;
            assert!(matches!(events[0].outcome, game_autowork::requests::Outcome::Started { .. }));
            if after_start { deliver(&mut host); }
            assert_eq!(host.advance_continuous(1, &[2]).unwrap().failure, None);
            let current = host.snapshot();
            let mut invalid = current.clone();
            invalid.practice_work_evidence.start_times[0].2 = 999;
            assert!(CoreHost::resume(invalid).is_err());
            let mut invalid = current.clone();
            invalid.practice_work_evidence.start_times[0].3 = 99;
            assert!(CoreHost::resume(invalid).is_err());
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(998, &[2]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(998, &[2]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            let experience = &second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences[0];
            assert_eq!(experience.received, u64::from(after_start));
            assert_eq!(host.advance_continuous(2000, &[2]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(2000, &[2]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let relation = snapshot.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 1 && row.target == 2).unwrap();
            assert_eq!(relation.affinity, if after_start { 2 } else { -3 });
            snapshot
        })
    };
    for after_start in [true, false] {
        assert_eq!(run(1, after_start), run(6, after_start));
    }
}

#[test]
fn worker_can_dislike_a_gift_and_enjoy_not_receiving_it() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers, willing| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":3,"received_affinity":-2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":willing,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let first = host.snapshot();
            assert_eq!(first.practice_work_asks.len(), 1);
            assert_eq!(first.practice_work_evidence.starts.len(), 1);
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            assert!(second.practice_work_asks.is_empty());
            assert!(second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work.as_ref().unwrap().engagement.is_some());
            let experience = &second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences[0];
            assert_eq!(experience.completed, Some(2));
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let worker = snapshot.core.physical.custody.containers.iter().find(|container| container.place == Place::Person(1)).unwrap();
            assert_eq!(worker.used, u64::from(willing));
            let relation = snapshot.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 1 && row.target == 2).unwrap();
            assert_eq!(relation.affinity, if willing { -2 } else { 3 });
            snapshot
        })
    };
    for willing in [true, false] {
        assert_eq!(run(1, willing), run(6, willing));
    }
}

#[test]
fn abandoned_requested_work_does_not_create_a_completed_expectation() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":-3,"received_affinity":2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":true,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            let before = host.snapshot();
            assert!(host.abandon_work(&[(2, 2)]).is_err());
            assert_eq!(host.snapshot(), before);
            host.abandon_work(&[(2, 1)]).unwrap();
            let abandoned = host.snapshot();
            assert!(abandoned.practice_work_evidence.failed.contains(&2));
            let saved = serde_json::to_string(&abandoned).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(999, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(999, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            assert!(snapshot.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences.is_empty());
            assert!(snapshot.opinions.as_ref().unwrap().records.is_empty());
            snapshot
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn work_expectation_observes_only_accepted_early_deliveries() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: Some(serde_json::from_value(serde_json::json!({"next_id":1})).unwrap()), sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":-3,"received_affinity":2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 1).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let first = host.snapshot();
            assert_eq!(first.practice_work_asks.len(), 1);
            assert_eq!(first.practice_work_evidence.starts.len(), 1);
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            assert!(second.practice_work_asks.is_empty());
            assert!(second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work.as_ref().unwrap().engagement.is_some());
            let experience = &second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences[0];
            assert_eq!(experience.completed, Some(2));
            for participant in [&mut host, &mut restored] {
                let ids = participant.propose_agreements(&[game_agreements::Proposal { debtor: 2, creditor: 1, good: 2, quantity: 2, due: 5 }]).unwrap();
                participant.decide_agreements(&[game_agreements::Decision { contract: ids[0], actor: 1, accept: true }]).unwrap();
                let rejected = participant.deliver_agreements(&[game_agreements::Delivery { contract: ids[0], actor: 2, quantity: 2 }]).unwrap();
                assert!(!rejected[0].accepted);
                assert!(participant.snapshot().practice_work_evidence.gifts.is_empty());
                let accepted = participant.deliver_agreements(&[game_agreements::Delivery { contract: ids[0], actor: 2, quantity: 1 }]).unwrap();
                assert!(accepted[0].accepted);
            }
            let delivered = host.snapshot();
            assert_eq!(delivered, restored.snapshot());
            assert_eq!(delivered.practice_work_evidence.gifts, vec![(1, 2, 2, 1, 0, 0)]);
            let saved = serde_json::to_string(&delivered).unwrap();
            restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let worker = snapshot.core.physical.custody.containers.iter().find(|container| container.place == Place::Person(1)).unwrap();
            assert_eq!(worker.used, 1);
            let relation = snapshot.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 1 && row.target == 2).unwrap();
            assert_eq!(relation.affinity, 2);
            snapshot
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn work_expectation_survives_early_completion_and_save() {
    use game_autowork::requests::{Preference, Requests};
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers, willing| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            initial.physical.custody.containers.extend([
                Container::new(Place::Person(1), 10, vec![]).unwrap(),
                Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
            ]);
            initial.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let requests = Requests {
                elapsed: None,
                next_id: 1, inherit_births: false, memory_limit: 4,
                work_links: vec![], memories: vec![],
                preferences: vec![Preference { person: 1, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }],
                askers: vec![],
                pending: vec![], events: vec![],
            };
            let goals = game_goals::Goals { review_clock: None, retry_interval: 3, plan_inputs: false, investigation: None, people: vec![game_goals::Goal { person: 2, recipe: 1, priority: 1, target: 1, progress: 0, next_review: 0, enabled: true, recognize_help: true }], events: vec![] };
            let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }), tool_wear: None, opinions: Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}}})).unwrap()), goals: Some(goals), dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: Some(serde_json::from_value(serde_json::json!({"policies":[],"practices":{"minds":[{
                "person":1,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":false,"ask_willing":false,"review_interval":2,"proposal_lifetime":8,
                    "outcome_policy":{"wait_ticks":1,"missing_affinity":-3,"received_affinity":2},
                    "inbox":[{"proposal":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5},"delivered":0,"decision":"adopted","approved":true}]}
            },{
                "person":2,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
                "work":{"invent":false,"approve":true,"willing":willing,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                    "authored":{"author":2,"sequence":1,"worker":1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
            }]}})).unwrap()), practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.enable_schedule(1000, 2).unwrap();
            let run = host.advance_continuous(1000, &[]).unwrap();
            assert_eq!(run.failure, None);
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Asks(actors) if actors == &[2])));
            assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Requests(events) if events.iter().any(|event| matches!(event.outcome, game_autowork::requests::Outcome::Started { .. })))));
            let first = host.snapshot();
            assert_eq!(first.practice_work_asks.len(), 1);
            assert_eq!(first.practice_work_evidence.starts.len(), 1);
            let saved = serde_json::to_string(&first).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(500, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(500, &[]).unwrap().failure, None);
            let early = host.snapshot();
            assert_eq!(early, restored.snapshot());
            assert!(early.practice_work_evidence.finished.contains(&2));
            let saved_early = serde_json::to_string(&early).unwrap();
            restored = CoreHost::resume(serde_json::from_str(&saved_early).unwrap()).unwrap();
            assert_eq!(host.advance_continuous(500, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(500, &[]).unwrap().failure, None);
            let second = host.snapshot();
            assert_eq!(second, restored.snapshot());
            assert!(second.practice_work_asks.is_empty());
            assert!(second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work.as_ref().unwrap().engagement.is_some());
            let experience = &second.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0].work.as_ref().unwrap().experiences[0];
            assert_eq!(experience.completed, Some(2));
            assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
            assert_eq!(restored.advance_continuous(1000, &[]).unwrap().failure, None);
            let snapshot = host.snapshot();
            assert_eq!(snapshot, restored.snapshot());
            let worker = snapshot.core.physical.custody.containers.iter().find(|container| container.place == Place::Person(1)).unwrap();
            assert_eq!(worker.used, u64::from(willing));
            let relation = snapshot.opinions.as_ref().unwrap().records.iter().find(|row| row.observer == 1 && row.target == 2).unwrap();
            assert_eq!(relation.affinity, if willing { 2 } else { -3 });
            snapshot
        })
    };
    for willing in [true, false] {
        assert_eq!(run(1, willing), run(6, willing));
    }
}

#[test]
#[ignore = "manual goal-driven request creation scaling benchmark"]
fn core_host_goal_asking_benchmark() {
    use game_autowork::requests::{Asker, Requests};
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    assert!(count >= 4 && count.is_multiple_of(2));
    let practice_mode = std::env::var_os("LEGACY_WORK_PRACTICES").is_some();
    let mut initial = fixture();
    initial.physical.custody.tick = 1;
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let askers: Vec<_> = (2..count)
        .step_by(2)
        .map(|person| Asker {
            person,
            interval: 1,
            lifetime: 3,
            retry_after_offer: false,
        })
        .collect();
    let goals = game_goals::Goals {
        review_clock: None,
        retry_interval: 3,
        plan_inputs: false,
        investigation: None,
        people: askers
            .iter()
            .map(|asker| game_goals::Goal {
                person: asker.person,
                recipe: 1,
                priority: 1,
                target: 1,
                progress: 0,
                next_review: 0,
                enabled: true,
                recognize_help: true,
            })
            .collect(),
        events: vec![],
    };
    let giving: Option<game_economy::Giving> = practice_mode.then(|| {
        let minds: Vec<game_practices::Mind> = askers.iter().map(|asker| serde_json::from_value(serde_json::json!({
            "person":asker.person,"invent":false,"approve":false,"willing":false,"shortage_threshold":5,"minimum_shortages":1,"review_interval":2,"proposal_lifetime":8,
            "work":{"invent":false,"approve":true,"willing":true,"ask_willing":true,"review_interval":2,"proposal_lifetime":8,"sequence":1,
                "authored":{"author":asker.person,"sequence":1,"worker":asker.person+1,"recipe":1,"good":2,"quantity":1,"reserve":0,"created":0,"expires":5}}
        })).unwrap()).collect();
        game_economy::Giving { elapsed_giving_unit_millis: None, elapsed_aid_unit_millis: None, elapsed_work_unit_millis: None, practices: Some(game_practices::Practices { minds }), policies: vec![].into(), inherit_births: false, responses: vec![].into(), learning: vec![], asking: vec![], requests: vec![], acquaintance_asking: vec![] }
    });
    let requests = Requests {
        elapsed: None,
        next_id: 1,
        inherit_births: false,
        memory_limit: 0,
        work_links: vec![],
        memories: vec![],
        preferences: vec![],
        askers: if practice_mode { vec![] } else { askers },
        pending: vec![],
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: Some(game_autowork::Autowork {
            next_id: 2,
            policies: vec![],
            requests: Some(requests),
        }),
        tool_wear: None,
        opinions: None,
        goals: Some(goals),
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap();
    pool.install(|| {
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        let start = std::time::Instant::now();
        let actors = host.ask_for_work(&[]).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(actors.len(), count as usize / 2 - 1);
        let snapshot = host.snapshot();
        if practice_mode {
            assert_eq!(snapshot.practice_work_asks.len(), actors.len());
        }
        let state = serde_json::to_vec(&snapshot).unwrap();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        state.hash(&mut hash);
        println!("fingerprint={:016x}", hash.finish());
        println!(
            "workers={workers} asks={} elapsed={:.6}",
            actors.len(),
            elapsed.as_secs_f64()
        );
    });
}

#[test]
fn personal_goal_selects_work_and_advances_only_after_completion() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.people[1].willing_to_work = true;
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let goals = game_goals::Goals {
        review_clock: None,
        retry_interval: 3,
        plan_inputs: false,
        investigation: None,
        people: vec![game_goals::Goal {
            person: 2,
            recipe: 1,
            priority: 1,
            target: 1,
            progress: 0,
            next_review: 0,
            enabled: true,
            recognize_help: false,
        }],
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: Some(game_autowork::Autowork {
            next_id: 2,
            policies: vec![],
            requests: None,
        }),
        tool_wear: None,
        opinions: None,
        goals: Some(goals),
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.enable_schedule(1000, 1).unwrap();
    assert_eq!(host.advance_continuous(0, &[]).unwrap().failure, None);
    assert_eq!(
        host.snapshot().goals.as_ref().unwrap().people[0].progress,
        0
    );
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    assert_eq!(host.snapshot().goals.unwrap().people[0].progress, 1);
}

#[test]
fn an_unfunded_offer_can_motivate_work_without_forcing_delivery() {
    use game_autowork::requests::{OfferValue, Outcome, Preference, Request, Requests};
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let requests = Requests {
        elapsed: None,
        next_id: 2,
        inherit_births: false,
        memory_limit: 4,
        work_links: vec![],
        memories: vec![],
        preferences: vec![Preference {
            person: 2,
            effort: 5,
            help_value: 0,
            affinity_weight: 0,
            trust_weight: 0,
            hunger_weight: 0,
            offer_value: Some(OfferValue {
                good: 2,
                value_per_unit: 1,
                max_quantity: 10,
            }),
            disregard_claims: false,
        }],
        askers: vec![],
        pending: vec![Request {
            elapsed: None,
            id: 1,
            requester: 1,
            worker: 2,
            region: 1,
            recipe: 1,
            created_at: 0,
            expires: 4,
        }],
        events: vec![],
    };
    let agreements = game_agreements::Agreements {
        lending: None,
        time_unit_millis: None,
        next_id: 1,
        policies: vec![],
        offering: vec![],
        work_offering: vec![],
        bulk_debtors: vec![],
        related_deliveries: vec![],
        contracts: vec![],
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: Some(game_autowork::Autowork {
            next_id: 2,
            policies: vec![],
            requests: Some(requests),
        }),
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: Some(agreements),
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: Some(game_economy_dynamics::personality::Personality {
            social_urgency_per_isolation: 0,
            inherit_births: false,
            people: vec![game_economy_dynamics::personality::Person {
                person: 2,
                sociability: 0,
                diligence: 0,
            }],
        }),
        claims: None,
        food_search: None,
        schedule: None,
    };
    let mut without_offer = CoreHost::begin(snapshot.clone(), &[(1, 1)]).unwrap();
    assert_eq!(
        without_offer
            .respond_to_work_requests(&[], 1)
            .unwrap()
            .events[0]
            .outcome,
        Outcome::Refused
    );
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    let physical_before = host.snapshot().core;
    let ids = host
        .propose_agreements(&[game_agreements::Proposal {
            debtor: 1,
            creditor: 2,
            good: 2,
            quantity: 99,
            due: 1,
        }])
        .unwrap();
    assert_eq!(ids, vec![1]);
    assert_eq!(host.snapshot().core, physical_before);
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(
        host.respond_to_work_requests(&[], 1).unwrap().events[0].outcome,
        Outcome::Started { job: 2 }
    );
    host.decide_agreements(&[game_agreements::Decision {
        contract: 1,
        actor: 2,
        accept: true,
    }])
    .unwrap();
    host.enable_schedule(1000, 1).unwrap();
    assert_eq!(host.advance_continuous(2000, &[]).unwrap().failure, None);
    let snapshot = host.snapshot();
    let contract = &snapshot.agreements.as_ref().unwrap().contracts[0];
    assert_eq!(contract.status, game_agreements::Status::Defaulted);
    assert_eq!(contract.delivered, 0);
}

#[test]
fn voluntary_deliveries_record_only_successful_physical_transfers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                let mut third = initial.people[1].clone();
                third.id = 3;
                initial.people.push(third);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.physical.custody.containers.extend([
                    Container::new(
                        Place::Person(1),
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                    Container::new(Place::Person(2), 10, vec![]).unwrap(),
                    Container::new(Place::Person(3), 10, vec![]).unwrap(),
                ]);
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let agreements = game_agreements::Agreements {
                    lending: None,
                    time_unit_millis: None,
                    next_id: 1,
                    policies: vec![],
                    offering: vec![],
                    work_offering: vec![],
                    bulk_debtors: vec![],
                    related_deliveries: vec![],
                    contracts: vec![],
                    events: vec![],
                };
                let mut host = CoreHost::begin(
                    CoreHostSnapshot { pastimes: None,
                        work_capabilities: None,
                        personal_conflict: None,
                        expeditions: None,
                        campaign: None,
                        mechanics: None,
                        core: initial,
                        autowork: None,
                        tool_wear: None,
                        opinions: None,
                        goals: None,
                        dreams: None,
                        shared_work: None,
                        market: None,
                        writing: None,
                        local_transport: None,
                        construction: None,
                        hauling: None,
                        agreements: Some(agreements),
                        sites: None,
                        tool_requirements: vec![],
                        paused_work_rates: vec![], voluntarily_paused_work: vec![],
                        pending_vital_deaths: vec![],
                        fatigue: None,
                        activity: vec![],
                        giving: None,
                        practice_work_asks: vec![],
                        practice_work_evidence: Default::default(),
                        skills: None,
                        taking: None,
                        medical: None,
                        goal_setbacks: vec![],
                        purpose: None,
                        animal_restraints: None,
                        animal_products: None,
                        recovery: None,
                        fauna: None,
                        hunting: None,
                        animal_feelings: None,
                        animal_care: None,
                        animal_handling: None,
                        family: None,
                        dependent_care: None,
                        gathering: None,
                        environment: None,
                        irrigation: None,
                        agriculture: None,
                        health: None,
                        knowledge: None,
                        social: None,
                        personality: None,
                        claims: None,
                        food_search: None,
                        schedule: None,
                    },
                    &[(1, 1)],
                )
                .unwrap();
                let proposals: Vec<_> = (2..=3)
                    .map(|creditor| game_agreements::Proposal {
                        debtor: 1,
                        creditor,
                        good: 1,
                        quantity: 1,
                        due: 2,
                    })
                    .collect();
                assert_eq!(host.propose_agreements(&proposals).unwrap(), vec![1, 2]);
                let decisions: Vec<_> = (2..=3)
                    .map(|actor| game_agreements::Decision {
                        contract: actor - 1,
                        actor,
                        accept: true,
                    })
                    .collect();
                host.decide_agreements(&decisions).unwrap();
                host.progress(1).unwrap();
                let before = host.snapshot();
                assert!(
                    host.deliver_agreements(&[game_agreements::Delivery {
                        contract: 1,
                        actor: 2,
                        quantity: 1
                    }])
                    .is_err()
                );
                assert_eq!(host.snapshot(), before);
                let saved = serde_json::to_string(&before).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let deliveries: Vec<_> = (1..=2)
                    .map(|contract| game_agreements::Delivery {
                        contract,
                        actor: 1,
                        quantity: 1,
                    })
                    .collect();
                let outcomes = host.deliver_agreements(&deliveries).unwrap();
                assert_eq!(
                    outcomes.iter().filter(|outcome| outcome.accepted).count(),
                    1
                );
                let rejected = outcomes
                    .iter()
                    .find(|outcome| !outcome.accepted)
                    .unwrap()
                    .id;
                let state = host.snapshot();
                for outcome in outcomes {
                    let contract = state
                        .agreements
                        .as_ref()
                        .unwrap()
                        .contracts
                        .iter()
                        .find(|contract| contract.id == outcome.id)
                        .unwrap();
                    assert_eq!(contract.delivered, u64::from(outcome.accepted));
                    assert_eq!(
                        contract.status == game_agreements::Status::Fulfilled,
                        outcome.accepted
                    );
                }
                assert_eq!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(1))
                        .unwrap()
                        .used,
                    0
                );
                let unavailable = host
                    .deliver_agreements(&[game_agreements::Delivery {
                        contract: rejected,
                        actor: 1,
                        quantity: 1,
                    }])
                    .unwrap();
                assert!(!unavailable[0].accepted);
                assert_eq!(host.snapshot(), state);
                state
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn scheduled_delivery_is_a_personal_choice_that_fear_can_motivate() {
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers, fear| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        initial.people[1].willing_to_work = false;
        initial.travel = None;
        initial.nutrition = None;
        initial.pending_food.clear();
        initial.physical.custody.containers.extend([
            Container::new(Place::Person(1), 10, vec![]).unwrap(),
            Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: None, good: 1, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap(),
        ]);
        initial.physical.custody.containers.sort_by_key(|row| row.place);
        let policy: game_agreements::Policy = serde_json::from_value(serde_json::json!({"person":2,"honor":false,"fear_honor_threshold":5})).unwrap();
        let agreements = game_agreements::Agreements { lending: None, time_unit_millis: None, next_id: 2, policies: vec![policy], offering: vec![], work_offering: vec![], bulk_debtors: vec![], related_deliveries: vec![], contracts: vec![game_agreements::Contract { id: 1, debtor: 2, creditor: 1, good: 1, quantity: 1, delivered: 0, due: 5, status: game_agreements::Status::Active }], events: vec![] };
        let opinions: game_opinions::Opinions = serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":1,"trust":0,"fear":fear}]})).unwrap();
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: None, tool_wear: None, opinions: Some(opinions), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: Some(agreements), sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let saved = serde_json::to_string(&host.snapshot()).unwrap();
        let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        let run = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(run.failure, None);
        assert_eq!(run.elapsed_millis, 0);
        let state = host.snapshot();
        assert_eq!(state.agreements.as_ref().unwrap().contracts[0].delivered, u64::from(fear >= 5));
        assert_eq!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Deliveries(outcomes) if outcomes.iter().any(|row| row.accepted))), fear >= 5);
        state
    })
    };
    assert_eq!(run(1, 10), run(6, 10));
    assert_eq!(run(1, 0), run(6, 0));
}

#[test]
fn people_can_propose_and_accept_unfunded_promises_without_enforcement() {
    use game_economy::core_interval::CoreRunEvent;
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        let mut third = initial.people[1].clone();
        third.id = 3;
        initial.people.push(third);
        initial.travel = None;
        initial.nutrition = None;
        initial.pending_food.clear();
        let offer: game_agreements::OfferPolicy = serde_json::from_value(serde_json::json!({"person":2,"recipient":3,"good":2,"quantity":99,"due_after":2,"retry_ticks":10,"willing":true})).unwrap();
        let accept: game_agreements::Policy = serde_json::from_value(serde_json::json!({"person":3,"accept":true})).unwrap();
        let agreements = game_agreements::Agreements { lending: None, time_unit_millis: None, next_id: 1, policies: vec![accept], offering: vec![offer], work_offering: vec![], bulk_debtors: vec![], related_deliveries: vec![], contracts: vec![], events: vec![] };
        let opinions: game_opinions::Opinions = serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":3,"trust":0,"obligation":0}]})).unwrap();
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: None, tool_wear: None, opinions: Some(opinions.clone()), goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: Some(agreements), sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let run = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(run.failure, None);
        assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Offers(ids) if ids == &[1])));
        assert!(run.events.iter().any(|event| matches!(event, CoreRunEvent::Acceptances(ids) if ids == &[1])));
        let started = host.snapshot();
        assert_eq!(started.agreements.as_ref().unwrap().contracts[0].status, game_agreements::Status::Active);
        assert_eq!(started.opinions, Some(opinions));
        let saved = serde_json::to_string(&started).unwrap();
        let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(3000, &[]).unwrap().failure, None);
        let state = host.snapshot();
        let contract = &state.agreements.as_ref().unwrap().contracts[0];
        assert_eq!((contract.status, contract.delivered), (game_agreements::Status::Defaulted, 0));
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn manually_making_a_promise_uses_the_makers_own_obligation_disposition() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let opinions: game_opinions::Opinions = serde_json::from_value(serde_json::json!({
        "rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
        "sensitivities":[{"person":2,"promise_obligation_gain":3}],
        "records":[{"observer":2,"target":1,"trust":0,"obligation":0}]
    }))
    .unwrap();
    let agreements = game_agreements::Agreements {
        lending: None,
        time_unit_millis: None,
        next_id: 1,
        policies: vec![],
        offering: vec![],
        work_offering: vec![],
        bulk_debtors: vec![],
        related_deliveries: vec![],
        contracts: vec![],
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        opinions: Some(opinions),
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: Some(agreements),
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.propose_agreements(&[game_agreements::Proposal {
        debtor: 2,
        creditor: 1,
        good: 2,
        quantity: 99,
        due: 2,
    }])
    .unwrap();
    assert_eq!(host.snapshot().opinions.unwrap().records[0].obligation, 3);
}

#[test]
fn completed_work_wears_a_site_and_real_repairs_reopen_it() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                let mut other_recipe = initial.physical.recipes[0].clone();
                other_recipe.id = 2;
                initial.physical.recipes.insert(0, other_recipe);
                initial.people[1].region = Some(1);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot { batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                initial.physical.custody.containers.push(
                    Container::new(
                        Place::Person(2),
                        10,
                        vec![Lot { batch: None,
                            item: None,
                            good: 1,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let facilities = game_economy_work::sites::Facilities {
                    next_id: 2,
                    sites: vec![game_economy_work::sites::Site {
                        id: 1,
                        region: 1,
                        kind: "mill".into(),
                        capacity: 1,
                    }],
                    requirements: vec![game_economy_work::sites::Requirement {
                        recipe: 1,
                        kind: "mill".into(),
                        slots: 1,
                    }],
                    bindings: vec![game_economy_work::sites::Binding {
                        job: 1,
                        site: 1,
                        slots: 1,
                    }],
                };
                let maintenance = game_economy_building::maintenance::Maintenance {
                    rules: vec![game_economy_building::maintenance::Rule {
                        kind: "mill".into(),
                        wear_limit: 1,
                        wear_per_slot: 1,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![],
                    policies: vec![game_economy_building::maintenance::Policy {
                        person: 2,
                        site: 1,
                        willing: true,
                        pressured_by: None,
                        pressure_threshold: None,
                        disregard_claims: false,
                    }],
                    events: vec![],
                };
                let requests = game_autowork::requests::Requests {
                    elapsed: None,
                    next_id: 2, inherit_births: false, memory_limit: 2, work_links: vec![], memories: vec![],
                    preferences: vec![game_autowork::requests::Preference { person: 2, effort: 0, help_value: 1, affinity_weight: 0, trust_weight: 0, hunger_weight: 0, offer_value: None, disregard_claims: false }], askers: vec![],
                    pending: vec![game_autowork::requests::Request { elapsed: None, id: 1, requester: 1, worker: 2, region: 1, recipe: 1, created_at: 0, expires: 5 }], events: vec![],
                };
                let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
                    core: initial,
                    autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![], requests: Some(requests) }),
                    tool_wear: None,
                    opinions: None,
                    goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None,
                    agreements: None,
                    sites: Some(game_economy::core_interval::CoreSites {
                        facilities,
                        maintenance: Some(maintenance),
                    }),
                    tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None,
                };
                let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
                host.progress(500).unwrap();
                assert_eq!(
                    host.publish_early_work().unwrap().unwrap().finished,
                    vec![1]
                );
                let worn = host.snapshot();
                let sites = worn.sites.as_ref().unwrap();
                assert_eq!(sites.maintenance.as_ref().unwrap().conditions[0].wear, 1);
                assert!(sites.facilities.bindings.is_empty());
                let mut empty = worn.clone();
                let bag = empty.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Person(2)).unwrap();
                *bag = Container::new(bag.place, 10, vec![]).unwrap();
                let mut empty = CoreHost::resume(empty).unwrap();
                let failed = empty.repair_sites_autonomously(&[]).unwrap();
                assert!(!failed.events[0].repaired);
                assert_eq!(empty.snapshot().sites.unwrap().maintenance.unwrap().conditions[0].wear, 1);
                let saved = serde_json::to_string(&worn).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let start = (
                    Start {
                        id: 2,
                        worker: 2,
                        region: 1,
                        recipe: 1,
                        units: 1,
                    },
                    1,
                );
                assert_eq!(host.start_chosen_work(&[start]).unwrap(), vec![(2, false)]);
                let response = host.respond_to_work_requests(&[], 1).unwrap();
                assert_eq!(response.actors, vec![2]);
                assert!(response.events.is_empty());
                assert_eq!(host.snapshot().autowork.as_ref().unwrap().requests.as_ref().unwrap().pending.len(), 1);
                host.enable_schedule(500, 1).unwrap();
                let run = host.advance_scheduled(0, &[]).unwrap();
                assert_eq!(run.failure, None);
                assert!(run.events.iter().any(|event| matches!(event,
                    game_economy::core_interval::CoreRunEvent::Repairs { at_millis: 500, events: repairs }
                    if repairs.iter().any(|repair| repair.person == 2 && repair.repaired))));
                let repaired = host.snapshot();
                assert_eq!(
                    repaired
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
                assert_eq!(
                    repaired
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Person(2))
                        .unwrap()
                        .used,
                    0
                );
                assert_eq!(host.advance_scheduled(1, &[]).unwrap().failure, None);
                assert_eq!(host.start_chosen_work(&[start]).unwrap(), vec![(2, true)]);
                let final_state = host.snapshot();
                assert_eq!(
                    final_state.sites.as_ref().unwrap().facilities.bindings[0].job,
                    2
                );
                assert_eq!(host.advance_continuous(499, &[]).unwrap().failure, None);
                let after_boundary = host.snapshot();
                assert!(after_boundary.sites.as_ref().unwrap().maintenance.as_ref().unwrap().events.is_empty());
                assert_eq!(after_boundary.sites.as_ref().unwrap().facilities.bindings[0].job, 2);
                after_boundary
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn scheduled_tool_repair_consumes_material_and_preserves_identity() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[1].region = Some(1);
        initial.travel = None;
        initial.nutrition = None;
        initial.pending_food.clear();
        initial.physical.custody.containers.push(Container::new(Place::Person(2), 10, vec![Lot { batch: None, item: Some(10), good: 1, quantity: 1, freshness: Default::default(), expires_at: None }, Lot { batch: None, item: None, good: 2, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap());
        initial.physical.custody.containers.sort_by_key(|row| row.place);
        let tool_wear = game_economy_work::tool_wear::ToolWear { next_item: 11, rules: vec![game_economy_work::tool_wear::Rule { good: 1, durability: 10, wear: 1, repair_good: 2, repair_quantity: 1 }], conditions: vec![game_economy_work::tool_wear::Condition { item: 10, good: 1, damage: 4 }], repairs: vec![game_economy_work::tool_wear::RepairChoice { person: 2, item: 10, willing: true }], events: vec![] };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, autowork: None, tool_wear: Some(tool_wear), opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None };
        let mut no_material = snapshot.clone();
        let bag = no_material.core.physical.custody.containers.iter_mut().find(|row| row.place == Place::Person(2)).unwrap();
        *bag = Container::new(bag.place, 10, vec![Lot { batch: None, item: Some(10), good: 1, quantity: 1, freshness: Default::default(), expires_at: None }]).unwrap();
        let mut no_material = CoreHost::begin(no_material, &[(1, 1)]).unwrap();
        assert!(!no_material.repair_tools_autonomously(&[]).unwrap().events[0].accepted);
        assert_eq!(no_material.snapshot().tool_wear.unwrap().conditions[0].damage, 4);
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let run = host.advance_scheduled(0, &[]).unwrap();
        assert_eq!(run.failure, None);
        assert!(run.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::ToolRepairs(events) if events.iter().any(|event| event.item == 10 && event.accepted))));
        let repaired = host.snapshot();
        assert_eq!(repaired.tool_wear.as_ref().unwrap().conditions[0].damage, 0);
        let bag = repaired.core.physical.custody.containers.iter().find(|row| row.place == Place::Person(2)).unwrap();
        assert_eq!(bag.used, 1);
        assert_eq!(bag.lots[0].item, Some(10));
        let saved = serde_json::to_string(&repaired).unwrap();
        let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
        let state = host.snapshot();
        assert!(state.tool_wear.as_ref().unwrap().events.is_empty());
        state
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn work_requires_carried_tools_and_wears_only_physically_started_jobs() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                initial.physical.custody.containers.push(
                    Container::new(
                        Place::Person(2),
                        10,
                        vec![
                            Lot {
                                batch: None,
                                item: None,
                                good: 1,
                                quantity: 1,
                                freshness: Default::default(),
                                expires_at: None,
                            },
                            Lot {
                                batch: None,
                                item: Some(10),
                                good: 2,
                                quantity: 1,
                                freshness: Default::default(),
                                expires_at: None,
                            },
                        ],
                    )
                    .unwrap(),
                );
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let tool_wear = game_economy_work::tool_wear::ToolWear {
                    next_item: 11,
                    rules: vec![game_economy_work::tool_wear::Rule {
                        good: 2,
                        durability: 3,
                        wear: 3,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![game_economy_work::tool_wear::Condition {
                        item: 10,
                        good: 2,
                        damage: 0,
                    }],
                    repairs: vec![game_economy_work::tool_wear::RepairChoice {
                        person: 2,
                        item: 10,
                        willing: true,
                    }],
                    events: vec![],
                };
                let requirements = vec![game_economy_work::tools::Requirement {
                    recipe: 1,
                    good: 2,
                    quantity: 1,
                }];
                let mut snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: Some(tool_wear),
                    tool_requirements: requirements,
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    schedule: None,
                };
                let start = (
                    Start {
                        id: 2,
                        worker: 2,
                        region: 1,
                        recipe: 1,
                        units: 1,
                    },
                    2,
                );
                let mut without_stock = CoreHost::begin(snapshot.clone(), &[(1, 2)]).unwrap();
                assert_eq!(
                    without_stock.start_chosen_work(&[start]).unwrap(),
                    vec![(2, false)]
                );
                assert_eq!(
                    without_stock.snapshot().tool_wear.unwrap().conditions[0].damage,
                    0
                );
                let stock = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 4,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut missing_tool = snapshot.clone();
                let bag = missing_tool
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(2))
                    .unwrap();
                *bag = Container::new(
                    bag.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                missing_tool.core.physical.custody.containers.push(
                    Container::new(
                        Place::Person(1),
                        10,
                        vec![Lot {
                            batch: None,
                            item: Some(10),
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                missing_tool
                    .core
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let mut missing_tool = CoreHost::begin(missing_tool, &[(1, 2)]).unwrap();
                assert_eq!(
                    missing_tool.start_chosen_work(&[start]).unwrap(),
                    vec![(2, false)]
                );
                assert_eq!(
                    missing_tool.snapshot().tool_wear.unwrap().conditions[0].damage,
                    0
                );
                let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
                assert_eq!(host.start_chosen_work(&[start]).unwrap(), vec![(2, true)]);
                assert_eq!(
                    host.snapshot().tool_wear.as_ref().unwrap().conditions[0].damage,
                    3
                );
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                host.progress(500).unwrap();
                assert_eq!(
                    host.publish_early_work().unwrap().unwrap().finished,
                    vec![2]
                );
                let next = (Start { id: 3, ..start.0 }, 1);
                assert_eq!(host.start_chosen_work(&[next]).unwrap(), vec![(3, false)]);
                assert!(host.repair_tools_autonomously(&[]).unwrap().events[0].accepted);
                assert_eq!(
                    host.snapshot().tool_wear.as_ref().unwrap().conditions[0].damage,
                    0
                );
                assert_eq!(host.start_chosen_work(&[next]).unwrap(), vec![(3, true)]);
                let state = host.snapshot();
                assert_eq!(state.tool_wear.as_ref().unwrap().conditions[0].damage, 3);
                state
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn work_pauses_when_a_required_tool_moves_and_resumes_after_its_return() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.people[1].region = Some(1);
                initial.travel = None;
                initial.nutrition = None;
                initial.pending_food.clear();
                let mut recipe = initial.physical.recipes[0].clone();
                recipe.id = 2;
                initial.physical.recipes.push(recipe);
                let stock = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                    .unwrap();
                *stock = Container::new(
                    stock.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                initial.physical.custody.containers.extend([
                    Container::new(Place::Person(1), 10, vec![]).unwrap(),
                    Container::new(
                        Place::Person(2),
                        10,
                        vec![Lot {
                            batch: None,
                            item: Some(10),
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                ]);
                initial
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let tool_wear = game_economy_work::tool_wear::ToolWear {
                    next_item: 11,
                    rules: vec![game_economy_work::tool_wear::Rule {
                        good: 2,
                        durability: 1,
                        wear: 1,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![game_economy_work::tool_wear::Condition {
                        item: 10,
                        good: 2,
                        damage: 0,
                    }],
                    repairs: vec![],
                    events: vec![],
                };
                let snapshot = CoreHostSnapshot { pastimes: None,
                    work_capabilities: None,
                    personal_conflict: None,
                    expeditions: None,
                    campaign: None,
                    mechanics: None,
                    core: initial,
                    autowork: None,
                    tool_wear: Some(tool_wear),
                    tool_requirements: vec![game_economy_work::tools::Requirement {
                        recipe: 2,
                        good: 2,
                        quantity: 1,
                    }],
                    paused_work_rates: vec![], voluntarily_paused_work: vec![],
                    pending_vital_deaths: vec![],
                    opinions: None,
                    goals: None,
                    dreams: None,
                    shared_work: None,
                    market: None,
                    writing: None,
                    local_transport: None,
                    construction: None,
                    hauling: None,
                    agreements: None,
                    sites: None,
                    fatigue: None,
                    activity: vec![],
                    giving: None,
                    practice_work_asks: vec![],
                    practice_work_evidence: Default::default(),
                    skills: None,
                    taking: None,
                    medical: None,
                    goal_setbacks: vec![],
                    purpose: None,
                    animal_restraints: None,
                    animal_products: None,
                    recovery: None,
                    fauna: None,
                    hunting: None,
                    animal_feelings: None,
                    animal_care: None,
                    animal_handling: None,
                    family: None,
                    dependent_care: None,
                    gathering: None,
                    environment: None,
                    irrigation: None,
                    agriculture: None,
                    health: None,
                    knowledge: None,
                    social: None,
                    personality: None,
                    claims: None,
                    food_search: None,
                    schedule: None,
                };
                let scheduled_snapshot = snapshot.clone();
                let mut rested_snapshot = snapshot.clone();
                rested_snapshot.core.people[1].controlled = true;
                let mut owner = timed_fatigue();
                owner
                    .fatigue
                    .people
                    .push(game_economy_fatigue::FatiguePerson {
                        id: 2,
                        fatigue: 2,
                        resting: true,
                    });
                rested_snapshot.fatigue = Some(owner);
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                assert_eq!(
                    host.start_chosen_work(&[(
                        Start {
                            id: 2,
                            worker: 2,
                            region: 1,
                            recipe: 2,
                            units: 1
                        },
                        1
                    )])
                    .unwrap(),
                    vec![(2, true)]
                );
                host.progress(200).unwrap();
                let transfer = |from, to| game_lots::Transaction {
                    id: 1,
                    movements: vec![game_lots::Movement {
                        batch: None,
                        id: 1,
                        from: Place::Person(from),
                        to: Some(Place::Person(to)),
                        good: 2,
                        quantity: 1,
                        item: Some(10),
                    }],
                    creations: vec![],
                };
                let mut rested = CoreHost::begin(rested_snapshot, &[(1, 1)]).unwrap();
                assert_eq!(
                    rested
                        .start_chosen_work(&[(
                            Start {
                                id: 2,
                                worker: 2,
                                region: 1,
                                recipe: 2,
                                units: 1,
                            },
                            1
                        )])
                        .unwrap(),
                    vec![(2, true)]
                );
                rested.progress(200).unwrap();
                assert_eq!(rested.snapshot().paused_work_rates, vec![(2, 1)]);
                assert!(
                    rested
                        .transfer_goods(&[transfer(2, 1)])
                        .unwrap()
                        .transactions[0]
                        .accepted
                );
                rested.set_controlled_rest(2, false).unwrap();
                rested.progress(100).unwrap();
                assert_eq!(
                    rested.snapshot().core.physical.work[1].progress_remainder,
                    0
                );
                assert!(
                    rested
                        .transfer_goods(&[transfer(1, 2)])
                        .unwrap()
                        .transactions[0]
                        .accepted
                );
                rested.progress(100).unwrap();
                assert_eq!(
                    rested.snapshot().core.physical.work[1].progress_remainder,
                    100
                );
                assert!(host.transfer_goods(&[transfer(2, 1)]).unwrap().transactions[0].accepted);
                host.progress(300).unwrap();
                let paused = host.snapshot();
                assert_eq!(paused.paused_work_rates, vec![(2, 1)]);
                assert_eq!(paused.core.physical.work[1].progress_remainder, 200);
                let saved = serde_json::to_string(&paused).unwrap();
                let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert!(host.transfer_goods(&[transfer(1, 2)]).unwrap().transactions[0].accepted);
                host.progress(300).unwrap();
                let state = host.snapshot();
                assert!(state.paused_work_rates.is_empty());
                assert_eq!(state.core.physical.work[1].progress_remainder, 500);
                assert_eq!(state.tool_wear.as_ref().unwrap().conditions[0].damage, 1);
                let mut scheduled = CoreHost::begin(scheduled_snapshot, &[(1, 1)]).unwrap();
                scheduled
                    .start_chosen_work(&[(
                        Start {
                            id: 2,
                            worker: 2,
                            region: 1,
                            recipe: 2,
                            units: 1,
                        },
                        1,
                    )])
                    .unwrap();
                scheduled.enable_schedule(1000, 1).unwrap();
                assert_eq!(
                    scheduled.advance_continuous(200, &[]).unwrap().failure,
                    None
                );
                assert!(
                    scheduled
                        .transfer_goods(&[transfer(2, 1)])
                        .unwrap()
                        .transactions[0]
                        .accepted
                );
                assert_eq!(
                    scheduled.advance_continuous(800, &[]).unwrap().failure,
                    None
                );
                let at_boundary = scheduled.snapshot();
                assert_eq!(at_boundary.paused_work_rates, vec![(2, 1)]);
                let saved = serde_json::to_string(&at_boundary).unwrap();
                let mut scheduled =
                    CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert_eq!(scheduled.advance_continuous(1, &[]).unwrap().failure, None);
                assert!(
                    scheduled
                        .transfer_goods(&[transfer(1, 2)])
                        .unwrap()
                        .transactions[0]
                        .accepted
                );
                assert_eq!(
                    scheduled.advance_continuous(300, &[]).unwrap().failure,
                    None
                );
                let resumed = scheduled.snapshot();
                assert!(resumed.paused_work_rates.is_empty());
                let work = resumed
                    .core
                    .physical
                    .work
                    .iter()
                    .find(|row| row.job.id == 2)
                    .unwrap();
                assert_eq!(work.progress_remainder, 500);
                (state, resumed)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual identified tool repair scaling benchmark"]
fn core_host_tool_repair_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    assert!(count > 1);
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial
        .physical
        .custody
        .containers
        .extend((2..=count).map(|person| {
            Container::new(
                Place::Person(person),
                10,
                vec![
                    Lot {
                        batch: None,
                        item: Some(person),
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    },
                    Lot {
                        batch: None,
                        item: None,
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    },
                ],
            )
            .unwrap()
        }));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let tool_wear = game_economy_work::tool_wear::ToolWear {
        next_item: count + 1,
        rules: vec![game_economy_work::tool_wear::Rule {
            good: 1,
            durability: 10,
            wear: 1,
            repair_good: 2,
            repair_quantity: 1,
        }],
        conditions: (2..=count)
            .map(|item| game_economy_work::tool_wear::Condition {
                item,
                good: 1,
                damage: 4,
            })
            .collect(),
        repairs: (2..=count)
            .map(|person| game_economy_work::tool_wear::RepairChoice {
                person,
                item: person,
                willing: true,
            })
            .collect(),
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: Some(tool_wear),
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let repairs = host.repair_tools_autonomously(&[]).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(repairs.events.len(), (count - 1) as usize);
            assert!(repairs.events.iter().all(|event| event.accepted));
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!("fingerprint={:016x}", hash.finish());
            println!(
                "workers={workers} tool_repairs={} elapsed={:.6}",
                repairs.events.len(),
                elapsed.as_secs_f64()
            );
        });
}

#[test]
#[ignore = "manual site admission scaling benchmark"]
fn core_host_site_admission_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let scarce = std::env::var_os("LEGACY_SITE_SCARCE").is_some();
    let work_claims = std::env::var_os("LEGACY_WORK_CLAIMS").is_some();
    let fatigue = std::env::var_os("LEGACY_FATIGUE").is_some();
    let steps = std::env::var("LEGACY_FATIGUE_STEPS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1);
    assert!(steps > 0 && 1000 % steps == 0);
    let settle = std::env::var_os("LEGACY_SITE_SETTLE").is_some() || fatigue;
    let tools = std::env::var_os("LEGACY_TOOLS").is_some();
    let pause_tools = std::env::var_os("LEGACY_TOOL_PAUSE").is_some();
    assert!(!scarce || !settle);
    assert!(!pause_tools || (tools && !settle && !scarce));
    assert!(count > 1);
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person.willing_to_work = true;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    if tools {
        initial
            .physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                Container::new(
                    Place::Person(person),
                    10,
                    vec![Lot {
                        batch: None,
                        item: Some(person),
                        good: 2,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap()
            }));
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
    }
    if pause_tools {
        initial
            .physical
            .custody
            .containers
            .push(Container::new(Place::Person(1), count, vec![]).unwrap());
        initial
            .physical
            .custody
            .containers
            .sort_by_key(|row| row.place);
    }
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: (count - 1) * 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let facilities = game_economy_work::sites::Facilities {
        next_id: if scarce { 2 } else { count + 1 },
        sites: (1..=if scarce { 1 } else { count })
            .map(|id| game_economy_work::sites::Site {
                id,
                region: 1,
                kind: "mill".into(),
                capacity: if scarce { count / 2 } else { 1 },
            })
            .collect(),
        requirements: vec![game_economy_work::sites::Requirement {
            recipe: 1,
            kind: "mill".into(),
            slots: 1,
        }],
        bindings: vec![game_economy_work::sites::Binding {
            job: 1,
            site: 1,
            slots: 1,
        }],
    };
    let maintenance = game_economy_building::maintenance::Maintenance {
        rules: vec![game_economy_building::maintenance::Rule {
            kind: "mill".into(),
            wear_limit: 10,
            wear_per_slot: 1,
            repair_good: 1,
            repair_quantity: 1,
        }],
        conditions: vec![],
        policies: vec![],
        events: vec![],
    };
    let auto = game_autowork::Autowork {
        next_id: 2,
        policies: (2..=count)
            .map(|person| game_autowork::Policy {
                person,
                recipe: 1,
                enabled: true,
                disregard_claims: work_claims,
            })
            .collect(),
        requests: None,
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: Some(auto),
        tool_wear: tools.then(|| game_economy_work::tool_wear::ToolWear {
            next_item: count + 1,
            rules: vec![game_economy_work::tool_wear::Rule {
                good: 2,
                durability: 10,
                wear: 1,
                repair_good: 1,
                repair_quantity: 1,
            }],
            conditions: (2..=count)
                .map(|item| game_economy_work::tool_wear::Condition {
                    item,
                    good: 2,
                    damage: 0,
                })
                .collect(),
            repairs: vec![],
            events: vec![],
        }),
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: Some(game_economy::core_interval::CoreSites {
            facilities,
            maintenance: Some(maintenance),
        }),
        tool_requirements: if tools {
            vec![game_economy_work::tools::Requirement {
                recipe: 1,
                good: 2,
                quantity: 1,
            }]
        } else {
            vec![]
        },
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: fatigue.then(timed_fatigue),
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: work_claims.then(|| game_economy_claims::Claims {
            claims: vec![game_economy_claims::Claim {
                person: 1,
                region: 1,
                good: 1,
            }],
            ..Default::default()
        }),
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let outcomes = host.start_autonomous_work(&[], 1).unwrap();
            let mut elapsed = start.elapsed();
            assert_eq!(outcomes.len(), (count - 1) as usize);
            if tools {
                let state = host.snapshot();
                assert_eq!(
                    state
                        .tool_wear
                        .as_ref()
                        .unwrap()
                        .conditions
                        .iter()
                        .filter(|condition| condition.damage == 1)
                        .count(),
                    outcomes.iter().filter(|outcome| outcome.1).count()
                );
            }
            assert_eq!(
                outcomes.iter().filter(|outcome| outcome.1).count(),
                if scarce {
                    (count / 2 - 1) as usize
                } else {
                    (count - 1) as usize
                }
            );
            if settle {
                let start = std::time::Instant::now();
                for _ in 0..steps {
                    host.progress(1000 / steps).unwrap();
                }
                let progress = start.elapsed();
                let start = std::time::Instant::now();
                let events = host.settle().unwrap();
                elapsed = start.elapsed()
                    + if fatigue {
                        progress
                    } else {
                        Default::default()
                    };
                assert_eq!(events.finished.len(), count as usize);
                assert!(
                    host.snapshot()
                        .sites
                        .unwrap()
                        .maintenance
                        .unwrap()
                        .conditions
                        .iter()
                        .all(|condition| condition.wear == 1)
                );
            }
            if pause_tools {
                host.progress(1).unwrap();
                let actions: Vec<_> = (2..=count)
                    .map(|person| game_lots::Transaction {
                        id: person - 1,
                        movements: vec![game_lots::Movement {
                            batch: None,
                            id: person - 1,
                            from: Place::Person(person),
                            to: Some(Place::Person(1)),
                            good: 2,
                            quantity: 1,
                            item: Some(person),
                        }],
                        creations: vec![],
                    })
                    .collect();
                let start = std::time::Instant::now();
                let transfers = host.transfer_goods(&actions).unwrap();
                assert!(transfers.transactions.iter().all(|row| row.accepted));
                host.progress(1).unwrap();
                elapsed = start.elapsed();
                assert_eq!(
                    host.snapshot().paused_work_rates.len(),
                    (count - 1) as usize
                );
            }
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!("fingerprint={:016x}", hash.finish());
            println!(
                "workers={workers} site_starts={} accepted={} settle={settle} elapsed={:.6}",
                outcomes.len(),
                outcomes.iter().filter(|outcome| outcome.1).count(),
                elapsed.as_secs_f64()
            );
        });
}

#[test]
#[ignore = "manual site repair scaling benchmark"]
fn core_host_site_repair_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    assert!(count > 1);
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial
        .physical
        .custody
        .containers
        .extend((2..=count).map(|person| {
            Container::new(
                Place::Person(person),
                10,
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 1,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap()
        }));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let facilities = game_economy_work::sites::Facilities {
        next_id: count + 1,
        sites: (1..=count)
            .map(|id| game_economy_work::sites::Site {
                id,
                region: 1,
                kind: "mill".into(),
                capacity: 1,
            })
            .collect(),
        requirements: vec![game_economy_work::sites::Requirement {
            recipe: 1,
            kind: "mill".into(),
            slots: 1,
        }],
        bindings: vec![game_economy_work::sites::Binding {
            job: 1,
            site: 1,
            slots: 1,
        }],
    };
    let maintenance = game_economy_building::maintenance::Maintenance {
        rules: vec![game_economy_building::maintenance::Rule {
            kind: "mill".into(),
            wear_limit: 1,
            wear_per_slot: 1,
            repair_good: 1,
            repair_quantity: 1,
        }],
        conditions: (1..=count)
            .map(|site| game_economy_building::maintenance::Condition { site, wear: 1 })
            .collect(),
        policies: (2..=count)
            .map(|person| game_economy_building::maintenance::Policy {
                person,
                site: person,
                willing: true,
                pressured_by: None,
                pressure_threshold: None,
                disregard_claims: false,
            })
            .collect(),
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: Some(game_economy::core_interval::CoreSites {
            facilities,
            maintenance: Some(maintenance),
        }),
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let repairs = host.repair_sites_autonomously(&[]).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(repairs.events.len(), (count - 1) as usize);
            assert!(repairs.events.iter().all(|event| event.repaired));
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!("fingerprint={:016x}", hash.finish());
            println!(
                "workers={workers} site_repairs={} elapsed={:.6}",
                repairs.events.len(),
                elapsed.as_secs_f64()
            );
        });
}

#[test]
#[ignore = "manual personal proposal and acceptance scaling benchmark"]
fn core_host_offer_choices_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    assert!(count >= 4 && count.is_multiple_of(2));
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let offering = (1..=count / 2)
        .map(|id| game_agreements::OfferPolicy {
            person: id * 2 - 1,
            recipient: id * 2,
            good: 2,
            quantity: 1,
            due_after: 2,
            retry_ticks: 3,
            willing: true,
            recipient_hunger_at_least: 0,
            minimum_trust: None,
            pressure_threshold: None,
            next_review: 0,
            after_work_recipe: None,
            last_work_offer_at: None,
            after_help: false,
            last_help_offer_at: None,
        })
        .collect();
    let policies = (1..=count / 2)
        .map(|id| game_agreements::Policy {
            person: id * 2,
            honor: false,
            accept: true,
            minimum_trust: None,
            minimum_honor_trust: None,
            maximum_honor_hunger: None,
            fear_honor_threshold: None,
            obligation_honor_threshold: None,
            accept_pressure_threshold: None,
            negotiation: None,
        })
        .collect();
    let agreements = game_agreements::Agreements {
        lending: None,
        time_unit_millis: None,
        next_id: 1,
        policies,
        offering,
        work_offering: vec![],
        bulk_debtors: vec![],
        related_deliveries: vec![],
        contracts: vec![],
        events: vec![],
    };
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: Some(agreements),
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let offers = host.propose_agreements_autonomously(&[]).unwrap();
            let accepted = host.accept_agreements_autonomously(&offers.actors).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(offers.agreements.len(), count as usize / 2 - 1);
            assert_eq!(accepted.agreements.len(), offers.agreements.len());
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!("fingerprint={:016x}", hash.finish());
            println!(
                "workers={workers} offers={} elapsed={:.6}",
                offers.agreements.len(),
                elapsed.as_secs_f64()
            );
        });
}

#[test]
#[ignore = "manual voluntary agreement delivery scaling benchmark"]
fn core_host_agreement_delivery_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let automatic = std::env::var_os("LEGACY_AUTOMATIC").is_some();
    assert!(count >= 4 && count.is_multiple_of(2));
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial
        .physical
        .custody
        .containers
        .extend((1..=count).map(|person| {
            Container::new(
                Place::Person(person),
                10,
                if !person.is_multiple_of(2) {
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }]
                } else {
                    vec![]
                },
            )
            .unwrap()
        }));
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let agreements = game_agreements::Agreements {
        lending: None,
        time_unit_millis: None,
        next_id: count / 2 + 1,
        policies: if automatic {
            (1..=count / 2)
                .map(|id| game_agreements::Policy {
                    person: id * 2 - 1,
                    honor: true,
                    accept: false,
                    minimum_trust: None,
                    minimum_honor_trust: None,
                    maximum_honor_hunger: None,
                    fear_honor_threshold: None,
                    obligation_honor_threshold: None,
                    accept_pressure_threshold: None,
                    negotiation: None,
                })
                .collect()
        } else {
            vec![]
        },
        offering: vec![],
        work_offering: vec![],
        bulk_debtors: vec![],
        related_deliveries: vec![],
        contracts: (1..=count / 2)
            .map(|id| game_agreements::Contract {
                id,
                debtor: id * 2 - 1,
                creditor: id * 2,
                good: 1,
                quantity: 1,
                delivered: 0,
                due: 5,
                status: game_agreements::Status::Active,
            })
            .collect(),
        events: vec![],
    };
    let deliveries: Vec<_> = (1..=count / 2)
        .map(|contract| game_agreements::Delivery {
            contract,
            actor: contract * 2 - 1,
            quantity: 1,
        })
        .collect();
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        autowork: None,
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: Some(agreements),
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.progress(1).unwrap();
            let start = std::time::Instant::now();
            let outcomes = if automatic {
                host.deliver_agreements_autonomously(&[]).unwrap().outcomes
            } else {
                host.deliver_agreements(&deliveries).unwrap()
            };
            let elapsed = start.elapsed();
            assert_eq!(outcomes.len(), count as usize / 2 - usize::from(automatic));
            assert!(outcomes.iter().all(|row| row.accepted));
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&host.snapshot())
                .unwrap()
                .hash(&mut hash);
            println!("fingerprint={:016x}", hash.finish());
            println!(
                "workers={workers} deliveries={} elapsed={:.6}",
                outcomes.len(),
                elapsed.as_secs_f64()
            );
        });
}

#[test]
fn core_host_physical_taking_preserves_item_identity_without_implied_permission() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.people[1].health = 0;
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial.physical.custody.containers.extend([
        Container::new(Place::Person(1), 2, vec![]).unwrap(),
        Container::new(
            Place::Person(2),
            2,
            vec![Lot {
                batch: None,
                item: Some(10),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap(),
    ]);
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let owner = game_economy_work::tool_wear::ToolWear {
        next_item: 11,
        rules: vec![game_economy_work::tool_wear::Rule {
            good: 1,
            durability: 10,
            wear: 1,
            repair_good: 2,
            repair_quantity: 1,
        }],
        conditions: vec![game_economy_work::tool_wear::Condition {
            item: 10,
            good: 1,
            damage: 2,
        }],
        repairs: vec![],
        events: vec![],
    };
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: None,
            tool_wear: Some(owner),
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    host.progress(100).unwrap();
    let action = game_lots::Transaction {
        id: 1,
        movements: vec![game_lots::Movement {
            batch: None,
            id: 1,
            from: Place::Person(2),
            to: Some(Place::Person(1)),
            good: 1,
            quantity: 1,
            item: Some(10),
        }],
        creations: vec![],
    };
    assert!(host.transfer_goods(&[action]).unwrap().transactions[0].accepted);
    let snapshot = host.snapshot();
    let physical = Runtime::compile(snapshot.core.physical.clone()).unwrap();
    assert_eq!(physical.item_place(10), Some(Place::Person(1)));
    let owner = snapshot.tool_wear.unwrap();
    assert_eq!(owner.conditions[0].damage, 2);
    owner
        .validate(
            &physical,
            &[1, 2].into_iter().collect(),
            &[1, 2].into_iter().collect(),
            0,
        )
        .unwrap();
}

#[test]
fn core_host_rejects_unowned_identified_consumption_without_mutation() {
    let mut initial = fixture();
    let input = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::JobInput(1))
        .unwrap();
    *input = Container::new(
        input.place,
        2,
        vec![
            Lot {
                batch: None,
                item: Some(10),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
            Lot {
                batch: None,
                item: Some(11),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
        ],
    )
    .unwrap();
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: None,
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 2)],
    )
    .unwrap();
    host.progress(500).unwrap();
    let before = host.snapshot();
    assert!(host.publish_early_work().is_err());
    assert_eq!(host.snapshot(), before);
}

#[test]
fn scheduled_core_host_is_partition_independent_at_tied_deadlines() {
    let run = |workers, chunks: &[u64], reload| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[0].willing_to_work = true;
        initial.people[1].willing_to_work = true;
        initial.travel.as_mut().unwrap().journeys[0].progress_millis = 500;
        let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 2, good: 1 }).unwrap();
        *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None,
            core: initial,
            autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![game_autowork::Policy { person: 2, recipe: 1, enabled: true, disregard_claims: false }], requests: None }),
            tool_wear: None, opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None,
        };
        let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
        host.progress(100).unwrap();
        host.enable_schedule(200, 2).unwrap();
        let mut events = Vec::new();
        let mut decisions = 0;
        for &chunk in chunks {
            let result = host.advance_scheduled(chunk, &[]).unwrap();
            assert_eq!(result.elapsed_millis, chunk);
            assert_eq!(result.failure, None);
            decisions += result.decisions;
            events.extend(result.events);
            if reload {
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            }
        }
        assert_eq!(decisions, 5);
        assert!(matches!(&events[0], game_economy::core_interval::CoreRunEvent::Arrivals(arrival) if arrival.people == vec![2]));
        assert!(matches!(&events[1], game_economy::core_interval::CoreRunEvent::Work(work) if work.finished == vec![1]));
        assert!(matches!(&events[2], game_economy::core_interval::CoreRunEvent::Starts(starts) if starts == &vec![(2, true)]));
        let boundary = host.snapshot();
        assert_eq!(boundary.core.physical.work_interval.as_ref().unwrap().elapsed_millis, 1000);
        let events_at_boundary = host.settle().unwrap();
        assert_eq!(events_at_boundary.finished, vec![2]);
        assert_eq!(events_at_boundary.delivered, vec![1]);
        (host.snapshot(), events)
    })
    };
    assert_eq!(run(1, &[900], false), run(6, &[200, 200, 500], true));
}

#[test]
fn scheduled_decision_resumes_after_work_failure_without_repeating_meal() {
    let mut initial = fixture();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial.people[1].region = Some(1);
    initial.people[1].seek_meals = true;
    initial.people[1].willing_to_work = true;
    let mut third = initial.people[0].clone();
    third.id = 3;
    third.willing_to_work = true;
    initial.people.push(third);
    initial.physical.goods[1].food = Some(game_production_model::FoodProfile {
        portion: 1,
        hunger_relief: 1,
        nutrients: Default::default(),
        health_effect: 0,
        shelf_days: None,
    });
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    initial.physical.custody.containers.push(
        Container::new(
            Place::Person(2),
            2,
            vec![Lot {
                batch: None,
                item: None,
                good: 2,
                quantity: 2,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap(),
    );
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: initial,
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
        autowork: Some(game_autowork::Autowork {
            next_id: u64::MAX,
            policies: vec![game_autowork::Policy {
                person: 3,
                recipe: 1,
                enabled: true,
                disregard_claims: false,
            }],
            requests: None,
        }),
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.progress(100).unwrap();
    host.enable_schedule(200, 1).unwrap();
    let result = host.advance_scheduled(0, &[]).unwrap();
    assert_eq!(result.elapsed_millis, 0);
    assert!(result.failure.is_some());
    assert!(
        matches!(&result.events[..], [game_economy::core_interval::CoreRunEvent::Meals(meals)] if meals == &vec![(2, 2)])
    );
    let mut saved = host.snapshot();
    assert!(matches!(
        saved.schedule.as_ref().unwrap().phase,
        game_economy::core_interval::DecisionPhase::Work { .. }
    ));
    saved.autowork.as_mut().unwrap().next_id = 2;
    let saved = serde_json::to_string(&saved).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    let result = host.advance_scheduled(0, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert_eq!(result.decisions, 1);
    assert!(
        matches!(&result.events[..], [game_economy::core_interval::CoreRunEvent::Starts(starts)] if starts == &vec![(2, true)])
    );
    let snapshot = host.snapshot();
    assert_eq!(
        snapshot
            .core
            .physical
            .custody
            .containers
            .iter()
            .find(|row| row.place == Place::Person(2))
            .unwrap()
            .used,
        1
    );
    assert_eq!(snapshot.core.people[1].hunger, 1);
    assert_eq!(snapshot.core.physical.work[1].job.worker, 3);
}

#[test]
fn scheduled_runner_defers_perishable_work_and_publishes_other_completion() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial.physical.goods.push(Good {
        maturation: None,
        id: 3,
        name: "perishable".into(),
        food: Some(game_production_model::FoodProfile {
            portion: 1,
            hunger_relief: 1,
            nutrients: Default::default(),
            health_effect: 0,
            shelf_days: Some(1),
        }),
    });
    let mut recipe = initial.physical.recipes[0].clone();
    recipe.id = 2;
    recipe.outputs[0].good = 3;
    initial.physical.recipes.push(recipe);
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    initial
        .physical
        .custody
        .containers
        .push(Container::new(Place::Stock { region: 1, good: 3 }, 10, vec![]).unwrap());
    initial
        .physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let mut physical = Runtime::compile(initial.physical).unwrap();
    physical
        .start(
            &[Start {
                id: 2,
                worker: 2,
                region: 1,
                recipe: 2,
                units: 1,
            }],
            7,
        )
        .unwrap();
    initial.physical = physical.snapshot();
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: None,
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 2), (2, 2)],
    )
    .unwrap();
    host.progress(100).unwrap();
    host.enable_schedule(600, 1).unwrap();
    let result = host.advance_scheduled(900, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.boundary);
    assert!(
        matches!(&result.events[0], game_economy::core_interval::CoreRunEvent::Deferred(jobs) if jobs == &vec![2])
    );
    assert!(
        matches!(&result.events[1], game_economy::core_interval::CoreRunEvent::Work(events) if events.finished == vec![1])
    );
    assert_eq!(host.settle().unwrap().finished, vec![2]);
}

#[test]
fn continuous_core_host_crosses_boundaries_without_partition_or_reload_drift() {
    let run = |workers, chunks: &[u64], reload| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut initial = fixture();
        initial.people[0].willing_to_work = true;
        initial.people[1].region = Some(1);
        initial.people[1].willing_to_work = true;
        initial.travel = None;
        initial.nutrition = None;
        initial.pending_food.clear();
        let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
        *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
        let tool_wear = game_economy_work::tool_wear::ToolWear { next_item: 10,
            rules: vec![game_economy_work::tool_wear::Rule { good: 2, durability: 10, wear: 1, repair_good: 1, repair_quantity: 1 }],
            conditions: vec![], repairs: vec![], events: vec![] };
        let snapshot = CoreHostSnapshot { pastimes: None, work_capabilities: None, personal_conflict: None, expeditions: None, campaign: None, mechanics: None, core: initial, tool_wear: Some(tool_wear), opinions: None, goals: None, dreams: None, shared_work: None, market: None, writing: None, local_transport: None, construction: None, hauling: None, agreements: None, sites: None, tool_requirements: vec![], paused_work_rates: vec![], voluntarily_paused_work: vec![], pending_vital_deaths: vec![], fatigue: None, activity: vec![], giving: None, practice_work_asks: vec![], practice_work_evidence: Default::default(), skills: None, taking: None, medical: None, goal_setbacks: vec![], purpose: None, animal_restraints: None, animal_products: None, recovery: None, fauna: None, hunting: None, animal_feelings: None, animal_care: None, animal_handling: None, family: None, dependent_care: None, gathering: None, environment: None, irrigation: None, agriculture: None, health: None, knowledge: None, social: None, personality: None, claims: None, food_search: None, schedule: None,
            autowork: Some(game_autowork::Autowork { next_id: 2, policies: vec![game_autowork::Policy { person: 2, recipe: 1, enabled: true, disregard_claims: false }], requests: None }) };
        let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
        host.enable_schedule(500, 1).unwrap();
        let mut events = Vec::new();
        let mut boundaries = 0;
        let mut decisions = 0;
        for &chunk in chunks {
            let result = host.advance_continuous(chunk, &[]).unwrap();
            assert_eq!(result.failure, None);
            assert_eq!(result.elapsed_millis, chunk);
            boundaries += result.boundaries;
            decisions += result.decisions;
            events.extend(result.events);
            if reload {
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            }
        }
        assert_eq!(boundaries, 2);
        assert_eq!(decisions, 5);
        let snapshot = host.snapshot();
        assert_eq!(snapshot.core.physical.custody.tick, 2);
        assert_eq!(snapshot.core.physical.work_interval.as_ref().unwrap().elapsed_millis, 400);
        let physical = Runtime::compile(snapshot.core.physical.clone()).unwrap();
        assert_eq!(physical.item_place(10), Some(Place::Stock { region: 1, good: 2 }));
        assert_eq!(physical.item_place(11), Some(Place::Stock { region: 1, good: 2 }));
        snapshot.tool_wear.as_ref().unwrap().validate(&physical, &[1,2].into_iter().collect(), &[1,2].into_iter().collect(), 2).unwrap();
        assert!(matches!(&events[0], game_economy::core_interval::CoreRunEvent::Starts(rows) if rows == &vec![(2, true)]));
        (snapshot, events)
    })
    };
    assert_eq!(
        run(1, &[2400], false),
        run(6, &[400, 600, 0, 300, 700, 400], true)
    );
}

#[test]
fn long_decision_period_survives_save_and_crosses_a_boundary() {
    let snapshot = CoreHostSnapshot { pastimes: None,
        work_capabilities: None,
        personal_conflict: None,
        expeditions: None,
        campaign: None,
        mechanics: None,
        core: fixture(),
        autowork: None,
        tool_wear: None,
        opinions: None,
        goals: None,
        dreams: None,
        shared_work: None,
        market: None,
        writing: None,
        local_transport: None,
        construction: None,
        hauling: None,
        agreements: None,
        sites: None,
        tool_requirements: vec![],
        paused_work_rates: vec![], voluntarily_paused_work: vec![],
        pending_vital_deaths: vec![],
        fatigue: None,
        activity: vec![],
        giving: None,
        practice_work_asks: vec![],
        practice_work_evidence: Default::default(),
        skills: None,
        taking: None,
        medical: None,
        goal_setbacks: vec![],
        purpose: None,
        animal_restraints: None,
        animal_products: None,
        recovery: None,
        fauna: None,
        hunting: None,
        animal_feelings: None,
        animal_care: None,
        animal_handling: None,
        family: None,
        dependent_care: None,
        gathering: None,
        environment: None,
        irrigation: None,
        agriculture: None,
        health: None,
        knowledge: None,
        social: None,
        personality: None,
        claims: None,
        food_search: None,
        schedule: None,
    };
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    host.progress(100).unwrap();
    host.enable_schedule(u64::MAX, 1).unwrap();
    assert_eq!(host.advance_continuous(0, &[]).unwrap().decisions, 1);
    let before = host.snapshot();
    assert!(
        before
            .schedule
            .as_ref()
            .unwrap()
            .next_decision_millis
            .unwrap()
            > u128::from(u64::MAX)
    );
    let saved = serde_json::to_string(&before).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(host.snapshot(), before);
    let result = host.advance_continuous(1000, &[]).unwrap();
    assert_eq!(result.failure, None);
    assert_eq!(result.boundaries, 1);
    assert_eq!(result.decisions, 0);
}

#[test]
fn continuous_host_carries_long_work_rate_and_fractional_progress() {
    let run = |chunks: &[u64], reload| {
        let mut initial = fixture();
        initial.physical.recipes[0].ticks = 3;
        initial.physical.work[0].job.remaining = 3;
        let mut host = CoreHost::begin(
            CoreHostSnapshot { pastimes: None,
                work_capabilities: None,
                personal_conflict: None,
                expeditions: None,
                campaign: None,
                mechanics: None,
                core: initial,
                autowork: None,
                tool_wear: None,
                opinions: None,
                goals: None,
                dreams: None,
                shared_work: None,
                market: None,
                writing: None,
                local_transport: None,
                construction: None,
                hauling: None,
                agreements: None,
                sites: None,
                tool_requirements: vec![],
                paused_work_rates: vec![], voluntarily_paused_work: vec![],
                pending_vital_deaths: vec![],
                fatigue: None,
                activity: vec![],
                giving: None,
                practice_work_asks: vec![],
                practice_work_evidence: Default::default(),
                skills: None,
                taking: None,
                medical: None,
                goal_setbacks: vec![],
                purpose: None,
                animal_restraints: None,
                animal_products: None,
                recovery: None,
                fauna: None,
                hunting: None,
                animal_feelings: None,
                animal_care: None,
                animal_handling: None,
                family: None,
                dependent_care: None,
                gathering: None,
                environment: None,
                irrigation: None,
                agriculture: None,
                health: None,
                knowledge: None,
                social: None,
                personality: None,
                claims: None,
                food_search: None,
                schedule: None,
            },
            &[(1, 1)],
        )
        .unwrap();
        host.enable_schedule(10_000, 1).unwrap();
        let mut events = Vec::new();
        for &chunk in chunks {
            let run = host.advance_continuous(chunk, &[]).unwrap();
            assert_eq!(run.failure, None);
            events.extend(run.events);
            if reload {
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            }
        }
        let snapshot = host.snapshot();
        assert_eq!(snapshot.core.physical.custody.tick, 3);
        assert_eq!(
            snapshot
                .core
                .physical
                .work_interval
                .as_ref()
                .unwrap()
                .elapsed_millis,
            0
        );
        assert!(events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Boundary(events) if events.finished == vec![1])));
        (snapshot, events)
    };
    assert_eq!(run(&[3000], false), run(&[333, 667, 1300, 700], true));
}

#[test]
fn continuous_host_retains_rate_for_work_paused_at_a_boundary() {
    let mut initial = fixture();
    initial.physical.recipes[0].ticks = 3;
    initial.physical.work[0].job.remaining = 3;
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: None,
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    host.enable_schedule(10_000, 1).unwrap();
    assert_eq!(host.advance_continuous(1000, &[1]).unwrap().failure, None);
    let paused = host.snapshot();
    assert_eq!(paused.core.physical.work[0].job.remaining, 2);
    assert!(
        paused
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates
            .is_empty()
    );
    assert_eq!(
        paused.schedule.as_ref().unwrap().carried_rates,
        vec![(1, 1)]
    );
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    let resumed = host.snapshot();
    assert_eq!(resumed.core.physical.work[0].job.remaining, 2);
    assert_eq!(
        resumed.core.physical.work_interval.as_ref().unwrap().rates,
        vec![(1, 1)]
    );
    assert_eq!(host.advance_continuous(1000, &[]).unwrap().failure, None);
    assert_eq!(host.snapshot().core.physical.work[0].job.remaining, 1);
}

#[test]
fn continuous_host_keeps_completed_interval_after_boundary_failure() {
    let mut initial = fixture();
    initial.physical.custody.tick = u64::MAX;
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let mut host = CoreHost::begin(
        CoreHostSnapshot { pastimes: None,
            work_capabilities: None,
            personal_conflict: None,
            expeditions: None,
            campaign: None,
            mechanics: None,
            core: initial,
            autowork: None,
            tool_wear: None,
            opinions: None,
            goals: None,
            dreams: None,
            shared_work: None,
            market: None,
            writing: None,
            local_transport: None,
            construction: None,
            hauling: None,
            agreements: None,
            sites: None,
            tool_requirements: vec![],
            paused_work_rates: vec![], voluntarily_paused_work: vec![],
            pending_vital_deaths: vec![],
            fatigue: None,
            activity: vec![],
            giving: None,
            practice_work_asks: vec![],
            practice_work_evidence: Default::default(),
            skills: None,
            taking: None,
            medical: None,
            goal_setbacks: vec![],
            purpose: None,
            animal_restraints: None,
            animal_products: None,
            recovery: None,
            fauna: None,
            hunting: None,
            animal_feelings: None,
            animal_care: None,
            animal_handling: None,
            family: None,
            dependent_care: None,
            gathering: None,
            environment: None,
            irrigation: None,
            agriculture: None,
            health: None,
            knowledge: None,
            social: None,
            personality: None,
            claims: None,
            food_search: None,
            schedule: None,
        },
        &[(1, 1)],
    )
    .unwrap();
    host.enable_schedule(10_000, 1).unwrap();
    let run = host.advance_continuous(1000, &[]).unwrap();
    assert_eq!(run.elapsed_millis, 1000);
    assert!(run.boundary);
    assert!(run.failure.is_some());
    assert_eq!(run.boundaries, 0);
    let before = host.snapshot();
    assert_eq!(
        before
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .elapsed_millis,
        1000
    );
    let saved = serde_json::to_string(&before).unwrap();
    let mut host = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert!(host.advance_continuous(0, &[]).unwrap().failure.is_some());
    assert_eq!(host.snapshot(), before);
}

#[test]
fn unsupported_completed_work_can_be_deferred_without_blocking_other_jobs() {
    let run =
        |workers| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| {
                    let mut initial = fixture();
                    initial.people[1].region = Some(1);
                    initial.travel = None;
                    initial.nutrition = None;
                    initial.pending_food.clear();
                    initial.physical.goods.push(Good {
                        maturation: None,
                        id: 3,
                        name: "perishable".into(),
                        food: Some(game_production_model::FoodProfile {
                            portion: 1,
                            hunger_relief: 1,
                            nutrients: Default::default(),
                            health_effect: 0,
                            shelf_days: Some(1),
                        }),
                    });
                    let mut recipe = initial.physical.recipes[0].clone();
                    recipe.id = 2;
                    recipe.outputs[0].good = 3;
                    initial.physical.recipes.push(recipe);
                    let stock = initial
                        .physical
                        .custody
                        .containers
                        .iter_mut()
                        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
                        .unwrap();
                    *stock = Container::new(
                        stock.place,
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 2,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap();
                    initial.physical.custody.containers.push(
                        Container::new(Place::Stock { region: 1, good: 3 }, 10, vec![]).unwrap(),
                    );
                    initial
                        .physical
                        .custody
                        .containers
                        .sort_by_key(|row| row.place);
                    let mut physical = Runtime::compile(initial.physical).unwrap();
                    assert!(
                        physical
                            .start(
                                &[Start {
                                    id: 2,
                                    worker: 2,
                                    region: 1,
                                    recipe: 2,
                                    units: 1
                                }],
                                7
                            )
                            .unwrap()[0]
                            .1
                    );
                    initial.physical = physical.snapshot();
                    let mut core = CoreInterval::begin(initial, &[(1, 2), (2, 2)]).unwrap();
                    core.progress(400).unwrap();
                    let before = core.snapshot();
                    assert!(core.defer_work(0, 400, &[2]).is_err());
                    assert_eq!(core.snapshot(), before);
                    core.progress(100).unwrap();
                    let due = core.snapshot();
                    assert!(core.publish_early_work().is_err());
                    assert!(core.defer_work(0, 500, &[2, 2]).is_err());
                    assert_eq!(core.snapshot(), due);
                    core.defer_work(0, 500, &[2]).unwrap();
                    let mut core = CoreInterval::resume(
                        serde_json::from_str(&serde_json::to_string(&core.snapshot()).unwrap())
                            .unwrap(),
                    )
                    .unwrap();
                    assert_eq!(
                        core.publish_early_work().unwrap().unwrap().finished,
                        vec![1]
                    );
                    assert_eq!(core.next_deadline(None).unwrap().after_millis, 500);
                    assert!(
                        core.start_work(
                            0,
                            500,
                            &[(
                                Start {
                                    id: 3,
                                    worker: 2,
                                    region: 1,
                                    recipe: 1,
                                    units: 1
                                },
                                1
                            )]
                        )
                        .is_err()
                    );
                    core.progress(500).unwrap();
                    let events = core.settle().unwrap();
                    assert_eq!(events.finished, vec![2]);
                    let result = core.snapshot();
                    assert_eq!(
                        result
                            .physical
                            .custody
                            .containers
                            .iter()
                            .find(|row| row.place == Place::JobOutput(2))
                            .unwrap()
                            .used,
                        1
                    );
                    result
                })
        };
    assert_eq!(run(1), run(6));
}

#[test]
fn identified_interval_settlement_stages_item_owner_and_person_effects_together() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = CoreInterval::begin(fixture(), &[(1, 1)]).unwrap();
                let owner = game_economy_work::tool_wear::ToolWear {
                    next_item: 10,
                    rules: vec![game_economy_work::tool_wear::Rule {
                        good: 2,
                        durability: 10,
                        wear: 1,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![],
                    repairs: vec![],
                    events: vec![],
                };
                core.progress(1000).unwrap();
                let before = core.snapshot();
                let goods = [2];
                assert!(
                    core.prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &goods,
                        next_item: 0
                    }))
                    .is_err()
                );
                assert_eq!(core.snapshot(), before);
                let draft = core
                    .prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &goods,
                        next_item: 10,
                    }))
                    .unwrap();
                assert_eq!(draft.events().finished, vec![1]);
                assert_eq!(
                    draft.produced_items(),
                    &[game_lot_runtime::ProducedItem {
                        job: 1,
                        item: 10,
                        good: 2
                    }]
                );
                assert_eq!(draft.next_produced_item(), Some(11));
                assert_eq!(core.snapshot(), before);
                // A failed item-owner preparation discards the draft and changes no owner.
                assert!(
                    owner
                        .stage_identified_outputs(draft.produced_items(), 0, draft.item_updates())
                        .is_err()
                );
                assert!(owner.conditions.is_empty());
                drop(draft);
                let saved = serde_json::to_string(&(core.snapshot(), owner)).unwrap();
                let (snapshot, mut owner): (CoreSnapshot, game_economy_work::tool_wear::ToolWear) =
                    serde_json::from_str(&saved).unwrap();
                let mut core = CoreInterval::resume(snapshot).unwrap();
                let stale = core
                    .prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &goods,
                        next_item: 10,
                    }))
                    .unwrap();
                let draft = core
                    .prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &goods,
                        next_item: 10,
                    }))
                    .unwrap();
                let next_owner = owner
                    .stage_identified_outputs(
                        draft.produced_items(),
                        draft.next_produced_item().unwrap(),
                        draft.item_updates(),
                    )
                    .unwrap();
                core.validate_settlement(&draft).unwrap();
                core.commit_settlement(draft).unwrap();
                owner = next_owner;
                assert_eq!(
                    owner.conditions,
                    vec![game_economy_work::tool_wear::Condition {
                        item: 10,
                        good: 2,
                        damage: 0
                    }]
                );
                let result = core.snapshot();
                assert_eq!(result.people[0].health, 96);
                let output = result
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::JobOutput(1))
                    .unwrap();
                assert_eq!(output.lots[0].item, Some(10));
                let physical = Runtime::compile(result.physical.clone()).unwrap();
                owner
                    .validate(
                        &physical,
                        &[1, 2].into_iter().collect(),
                        &[1, 2].into_iter().collect(),
                        1,
                    )
                    .unwrap();
                let saved = serde_json::to_string(&(result.clone(), owner.clone())).unwrap();
                let (restored, restored_owner): (
                    CoreSnapshot,
                    game_economy_work::tool_wear::ToolWear,
                ) = serde_json::from_str(&saved).unwrap();
                assert_eq!(restored, result);
                assert_eq!(restored_owner, owner);
                assert!(core.commit_settlement(stale).is_err());
                assert_eq!(core.snapshot(), result);
                (result, owner)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn identified_early_work_stages_tool_owner_and_survives_later_delivery() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = CoreInterval::begin(fixture(), &[(1, 2)]).unwrap();
                core.progress(500).unwrap();
                let owner = game_economy_work::tool_wear::ToolWear {
                    next_item: 10,
                    rules: vec![game_economy_work::tool_wear::Rule {
                        good: 2,
                        durability: 10,
                        wear: 1,
                        repair_good: 1,
                        repair_quantity: 1,
                    }],
                    conditions: vec![],
                    repairs: vec![],
                    events: vec![],
                };
                let before = core.snapshot();
                let draft = core
                    .prepare_early_work(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &[2],
                        next_item: owner.next_item,
                    }))
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    draft.produced_items(),
                    &[game_lot_runtime::ProducedItem {
                        job: 1,
                        item: 10,
                        good: 2
                    }]
                );
                assert!(
                    owner
                        .stage_identified_outputs(draft.produced_items(), 0, draft.item_updates())
                        .is_err()
                );
                assert_eq!(core.snapshot(), before);
                drop(draft);
                let saved = serde_json::to_string(&(core.snapshot(), owner)).unwrap();
                let (snapshot, owner): (CoreSnapshot, game_economy_work::tool_wear::ToolWear) =
                    serde_json::from_str(&saved).unwrap();
                let mut core = CoreInterval::resume(snapshot).unwrap();
                let stale = core
                    .prepare_early_work(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &[2],
                        next_item: owner.next_item,
                    }))
                    .unwrap()
                    .unwrap();
                let draft = core
                    .prepare_early_work(Some(game_lot_runtime::IdentifiedProduction {
                        goods: &[2],
                        next_item: owner.next_item,
                    }))
                    .unwrap()
                    .unwrap();
                let owner = owner
                    .stage_identified_outputs(
                        draft.produced_items(),
                        draft.next_produced_item().unwrap(),
                        draft.item_updates(),
                    )
                    .unwrap();
                core.validate_early_work(&draft).unwrap();
                assert_eq!(core.commit_early_work(draft).unwrap().finished, vec![1]);
                assert!(core.commit_early_work(stale).is_err());
                let early = core.snapshot();
                assert_eq!(
                    early
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::JobOutput(1))
                        .unwrap()
                        .lots[0]
                        .item,
                    Some(10)
                );
                core.progress(500).unwrap();
                assert_eq!(core.settle().unwrap().delivered, vec![1]);
                let result = core.snapshot();
                let physical = Runtime::compile(result.physical.clone()).unwrap();
                assert_eq!(
                    physical.item_place(10),
                    Some(Place::Stock { region: 1, good: 2 })
                );
                owner
                    .validate(
                        &physical,
                        &[1, 2].into_iter().collect(),
                        &[1, 2].into_iter().collect(),
                        1,
                    )
                    .unwrap();
                (result, owner)
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn early_work_consuming_identified_inputs_requires_owner_staging() {
    let mut initial = fixture();
    let input = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::JobInput(1))
        .unwrap();
    *input = Container::new(
        input.place,
        2,
        vec![
            Lot {
                batch: None,
                item: Some(10),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
            Lot {
                batch: None,
                item: Some(11),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
        ],
    )
    .unwrap();
    let owner = game_economy_work::tool_wear::ToolWear {
        next_item: 12,
        rules: vec![game_economy_work::tool_wear::Rule {
            good: 1,
            durability: 10,
            wear: 1,
            repair_good: 2,
            repair_quantity: 1,
        }],
        conditions: vec![
            game_economy_work::tool_wear::Condition {
                item: 10,
                good: 1,
                damage: 0,
            },
            game_economy_work::tool_wear::Condition {
                item: 11,
                good: 1,
                damage: 0,
            },
        ],
        repairs: vec![],
        events: vec![],
    };
    let mut boundary = CoreInterval::begin(initial.clone(), &[(1, 1)]).unwrap();
    boundary.progress(1000).unwrap();
    let before_boundary = boundary.snapshot();
    assert!(boundary.settle().is_err());
    assert_eq!(boundary.snapshot(), before_boundary);
    let draft = boundary.prepare_settlement(None).unwrap();
    let boundary_owner = owner
        .stage_identified_outputs(&[], owner.next_item, draft.item_updates())
        .unwrap();
    boundary.commit_settlement(draft).unwrap();
    assert!(boundary_owner.conditions.is_empty());
    let mut core = CoreInterval::begin(initial, &[(1, 2)]).unwrap();
    core.progress(500).unwrap();
    let before = core.snapshot();
    assert!(core.publish_early_work().is_err());
    assert_eq!(core.snapshot(), before);
    let draft = core.prepare_early_work(None).unwrap().unwrap();
    assert_eq!(draft.item_updates(), &[(10, None), (11, None)]);
    let owner = owner
        .stage_identified_outputs(&[], owner.next_item, draft.item_updates())
        .unwrap();
    core.commit_early_work(draft).unwrap();
    assert!(owner.conditions.is_empty());
    let physical = Runtime::compile(core.snapshot().physical).unwrap();
    assert_eq!(physical.item_place(10), None);
    assert_eq!(physical.item_place(11), None);
}

#[test]
fn composed_core_interval_is_chunk_independent_and_resumable() {
    let initial = fixture();
    let run = |workers, chunks: &[u64], reload| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = CoreInterval::begin(initial.clone(), &[(1, 2)]).unwrap();
                let opening = core.snapshot();
                assert_eq!(core.progress(0).unwrap(), 0);
                assert!(core.settle().is_err());
                assert_eq!(core.snapshot(), opening);
                for (index, &chunk) in chunks.iter().enumerate() {
                    assert_eq!(core.progress(chunk).unwrap(), chunk);
                    if index == 0 && reload {
                        let saved = serde_json::to_string(&core.snapshot()).unwrap();
                        core = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                    }
                }
                let pending = core.snapshot();
                assert_eq!(pending.people[1].region, None);
                assert!(pending.travel.as_ref().unwrap().journeys[0].pending_arrival);
                assert_eq!(pending.physical.work[0].job.remaining, 0);
                assert_eq!(core.progress(1).unwrap(), 0);
                let events = core.settle().unwrap();
                assert!(core.settle().is_err());
                (core.snapshot(), events)
            })
    };
    let (whole, whole_events) = run(1, &[1000], false);
    let (split, split_events) = run(4, &[333, 167, 500], true);
    assert_eq!(whole, split);
    assert_eq!(whole_events, split_events);
    assert_eq!(whole.people[0].health, 96);
    assert_eq!(whole.people[1].region, Some(2));
    assert!(whole.travel.as_ref().unwrap().journeys.is_empty());
    let mut physical = Runtime::compile(initial.physical.clone()).unwrap();
    let expected_events = physical.advance(&[(1, 2)], initial.seed).unwrap();
    let expected_person = game_economy_person::prepare(
        &initial.people,
        &initial.rules,
        initial.nutrition.as_ref(),
        &initial.pending_food,
        Effects {
            hunger_relief: vec![],
            pending: vec![],
        },
        1,
    );
    let mut people = expected_person.people;
    let expected_travel = initial
        .travel
        .as_ref()
        .unwrap()
        .advance_boundary(&mut people, initial.physical.tick_millis)
        .unwrap();
    assert_eq!(whole.physical, physical.snapshot());
    assert_eq!(whole.people, people);
    assert_eq!(whole.nutrition, expected_person.nutrition);
    assert_eq!(whole.pending_food, expected_person.pending);
    assert_eq!(whole.travel, Some(expected_travel));
    assert_eq!(whole_events, expected_events);
}

#[test]
fn early_arrival_is_resumable_and_does_not_run_periodic_effects() {
    let run = |workers, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel.as_mut().unwrap().journeys[0].progress_millis = 500;
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                assert!(core.publish_arrivals().is_err());
                for &chunk in chunks {
                    assert_eq!(core.progress_to_deadline(chunk, None).unwrap(), chunk);
                }
                assert!(core.next_deadline(None).unwrap().arrival);
                let before = core.snapshot();
                assert_eq!(before.people[1].region, None);
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap(),
                )
                .unwrap();
                let arrived = core.publish_arrivals().unwrap().unwrap();
                assert_eq!((arrived.tick, arrived.offset_millis), (0, 500));
                assert_eq!(arrived.people, vec![2]);
                let after = core.snapshot();
                assert_eq!(after.people[1].region, Some(2));
                assert_eq!(after.people[1].health, 100);
                assert_eq!(after.physical.custody.tick, 0);
                assert_eq!(after.pending_food.len(), 1);
                assert!(after.travel.as_ref().unwrap().journeys.is_empty());
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&after).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(core.publish_arrivals().unwrap(), None);
                assert!(!core.next_deadline(None).unwrap().arrival);
                assert_eq!(core.progress_to_deadline(500, None).unwrap(), 500);
                assert!(core.publish_arrivals().is_err());
                core.settle().unwrap();
                core.snapshot()
            })
    };
    let one = run(1, &[500]);
    let multiple = run(4, &[125, 375]);
    assert_eq!(one, multiple);
    assert_eq!(one.people[1].region, Some(2));
    assert_eq!(one.physical.custody.tick, 1);
}

#[test]
fn arrival_can_start_work_that_completes_before_the_boundary() {
    let run = |workers, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel.as_mut().unwrap().journeys[0].progress_millis = 600;
                let input = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 2, good: 1 })
                    .unwrap();
                *input = Container::new(
                    input.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let start = Start {
                    id: 2,
                    worker: 2,
                    region: 2,
                    recipe: 1,
                    units: 1,
                };
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                assert_eq!(core.progress_to_deadline(400, None).unwrap(), 400);
                let before = core.snapshot();
                assert!(core.start_work(0, 400, &[(start, 2)]).is_err());
                assert_eq!(core.snapshot(), before);
                assert_eq!(core.publish_arrivals().unwrap().unwrap().people, vec![2]);
                let saved = serde_json::to_string(&core.snapshot()).unwrap();
                let mut core = CoreInterval::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let before = core.snapshot();
                assert!(core.start_work(0, 399, &[(start, 2)]).is_err());
                assert!(core.start_work(0, 400, &[(start, 0)]).is_err());
                assert_eq!(core.snapshot(), before);
                assert_eq!(
                    core.start_work(0, 400, &[(start, 2)]).unwrap(),
                    vec![(2, true)]
                );
                let after = core.snapshot();
                assert_eq!(after.physical.custody.tick, 0);
                assert_eq!(
                    after
                        .physical
                        .work_interval
                        .as_ref()
                        .unwrap()
                        .elapsed_millis,
                    400
                );
                assert_eq!(
                    after.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 1), (2, 2)]
                );
                assert!(core.start_work(0, 400, &[(start, 2)]).is_err());
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&after).unwrap()).unwrap(),
                )
                .unwrap();
                for &chunk in chunks {
                    assert_eq!(core.progress_to_deadline(chunk, None).unwrap(), chunk);
                }
                assert_eq!(core.elapsed_millis(), Some(900));
                assert_eq!(
                    core.publish_early_work().unwrap().unwrap().finished,
                    vec![2]
                );
                let intermediate = core.snapshot();
                assert_eq!(intermediate.people[1].health, 100);
                assert!(intermediate.physical.custody.containers.iter().any(|row| {
                    row.place == Place::JobOutput(2)
                        && row
                            .lots
                            .iter()
                            .any(|lot| lot.good == 2 && lot.quantity == 1)
                }));
                assert_eq!(core.progress_to_deadline(100, None).unwrap(), 100);
                let events = core.settle().unwrap();
                (core.snapshot(), events)
            })
    };
    assert_eq!(run(1, &[500]), run(4, &[100, 150, 250]));
}

#[test]
fn rejected_interval_work_reservation_is_inert() {
    let mut initial = fixture();
    initial.travel.as_mut().unwrap().journeys[0].progress_millis = 600;
    let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
    core.progress_to_deadline(400, None).unwrap();
    core.publish_arrivals().unwrap();
    let before = core.snapshot();
    let start = Start {
        id: 2,
        worker: 2,
        region: 2,
        recipe: 1,
        units: 1,
    };
    let remote = Start { region: 1, ..start };
    assert!(core.start_work(0, 400, &[(remote, 2)]).is_err());
    let busy = Start {
        worker: 1,
        region: 1,
        ..start
    };
    assert!(core.start_work(0, 400, &[(busy, 2)]).is_err());
    assert_eq!(
        core.start_work(0, 400, &[(start, 2)]).unwrap(),
        vec![(2, false)]
    );
    assert_eq!(core.snapshot(), before);
}

#[test]
fn interval_work_rejects_incapacitated_or_overhungry_people() {
    for (health, hunger) in [(0, 0), (100, 11)] {
        let mut initial = fixture();
        let mut person = initial.people[0].clone();
        person.id = 3;
        person.health = health;
        person.hunger = hunger;
        initial.people.push(person);
        initial.nutrition = None;
        let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
        core.progress(400).unwrap();
        let before = core.snapshot();
        let start = Start {
            id: 2,
            worker: 3,
            region: 1,
            recipe: 1,
            units: 1,
        };
        assert!(core.start_work(0, 400, &[(start, 1)]).is_err());
        assert_eq!(core.snapshot(), before);
    }
}

#[test]
fn mixed_interval_admission_preserves_rejected_stock_and_resumes() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = fixture();
                initial.travel.as_mut().unwrap().journeys[0].progress_millis = 600;
                let mut third = initial.people[0].clone();
                third.id = 3;
                third.region = Some(2);
                initial.people.push(third);
                initial.nutrition = None;
                let input = initial
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Stock { region: 2, good: 1 })
                    .unwrap();
                *input = Container::new(
                    input.place,
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut core = CoreInterval::begin(initial, &[(1, 1)]).unwrap();
                core.progress_to_deadline(400, None).unwrap();
                core.publish_arrivals().unwrap();
                let requests = [2, 3].map(|id| {
                    (
                        Start {
                            id,
                            worker: id,
                            region: 2,
                            recipe: 1,
                            units: 1,
                        },
                        2,
                    )
                });
                let results = core.start_work(0, 400, &requests).unwrap();
                assert_eq!(results.iter().filter(|row| row.1).count(), 1);
                let saved = core.snapshot();
                assert_eq!(saved.physical.work.len(), 2);
                assert_eq!(
                    saved.physical.work_interval.as_ref().unwrap().rates.len(),
                    2
                );
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(),
                )
                .unwrap();
                core.progress_to_deadline(500, None).unwrap();
                core.publish_early_work().unwrap();
                core.progress_to_deadline(100, None).unwrap();
                core.settle().unwrap();
                (results, core.snapshot())
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn a_worker_can_start_again_after_early_completion() {
    let mut initial = fixture();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        10,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let mut core = CoreInterval::begin(initial, &[(1, 2)]).unwrap();
    core.progress_to_deadline(500, None).unwrap();
    let second = Start {
        id: 2,
        worker: 1,
        region: 1,
        recipe: 1,
        units: 1,
    };
    assert!(core.start_work(0, 500, &[(second, 2)]).is_err());
    core.publish_early_work().unwrap();
    assert_eq!(
        core.start_work(0, 500, &[(second, 2)]).unwrap(),
        vec![(2, true)]
    );
    core.progress_to_deadline(500, None).unwrap();
    let events = core.settle().unwrap();
    assert_eq!(events.finished, vec![2]);
}

#[test]
#[ignore = "manual interval work admission scaling benchmark"]
fn interval_work_admission_benchmark() {
    use std::hash::{Hash, Hasher};
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    assert!(count >= 2);
    let stock_units = std::env::var("LEGACY_ADMISSION_STOCK")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(count - 1)
        .min(count - 1);
    let defer = std::env::var_os("LEGACY_DEFER").is_some();
    let identified = std::env::var_os("LEGACY_IDENTIFIED_SETTLE").is_some();
    let identified_early = std::env::var_os("LEGACY_IDENTIFIED_EARLY").is_some();
    let automatic = std::env::var_os("LEGACY_AUTOWORK").is_some();
    assert!(
        [
            defer,
            identified,
            identified_early,
            automatic,
            std::env::var_os("LEGACY_ABANDON").is_some()
        ]
        .iter()
        .filter(|&&value| value)
        .count()
            <= 1
    );
    assert!(!identified_early || stock_units > 0);
    let mut initial = fixture();
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut p = person.clone();
            p.id = id;
            if automatic {
                p.willing_to_work = true;
            }
            p
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let stock = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        if stock_units == 0 {
            vec![]
        } else {
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: stock_units * 2,
                freshness: Default::default(),
                expires_at: None,
            }]
        },
    )
    .unwrap();
    let starts: Vec<_> = (2..=count)
        .map(|id| {
            (
                Start {
                    id,
                    worker: id,
                    region: 1,
                    recipe: 1,
                    units: 1,
                },
                if defer || identified || identified_early {
                    2
                } else {
                    1
                },
            )
        })
        .collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            let mut abandonment_samples = Vec::new();
            let mut deferral_samples = Vec::new();
            let mut settlement_samples = Vec::new();
            let mut early_samples = Vec::new();
            for round in 0..4 {
                let mut settled_owner = None;
                let mut auto = automatic.then(|| game_autowork::Autowork {
                    next_id: 2,
                    policies: (2..=count)
                        .map(|person| game_autowork::Policy {
                            person,
                            recipe: 1,
                            enabled: true,
                            disregard_claims: false,
                        })
                        .collect(),
                    requests: None,
                });
                let mut core = CoreInterval::begin(initial.clone(), &[(1, 1)]).unwrap();
                assert_eq!(core.progress(400).unwrap(), 400);
                let start = std::time::Instant::now();
                let result = if let Some(owner) = &mut auto {
                    core.start_autonomous_work(0, 400, owner, &[], 1).unwrap()
                } else {
                    core.start_work(0, 400, &starts).unwrap()
                };
                let elapsed = start.elapsed().as_secs_f64();
                assert_eq!(
                    result.len(),
                    if automatic {
                        stock_units as usize
                    } else {
                        starts.len()
                    }
                );
                assert_eq!(
                    result.iter().filter(|row| row.1).count() as u64,
                    stock_units
                );
                if std::env::var_os("LEGACY_ABANDON").is_some() {
                    let requests: Vec<_> = result
                        .iter()
                        .filter(|row| row.1)
                        .map(|row| (row.0, row.0))
                        .collect();
                    let start = std::time::Instant::now();
                    core.abandon_work(0, 400, &requests).unwrap();
                    if round > 0 {
                        abandonment_samples.push(start.elapsed().as_secs_f64());
                    }
                }
                if defer {
                    core.progress(500).unwrap();
                    let jobs: Vec<_> = result.iter().filter(|row| row.1).map(|row| row.0).collect();
                    let start = std::time::Instant::now();
                    core.defer_work(0, 900, &jobs).unwrap();
                    if round > 0 {
                        deferral_samples.push(start.elapsed().as_secs_f64());
                    }
                }
                if identified {
                    core.progress(600).unwrap();
                    let owner = game_economy_work::tool_wear::ToolWear {
                        next_item: 1_000_000,
                        rules: vec![game_economy_work::tool_wear::Rule {
                            good: 2,
                            durability: 10,
                            wear: 1,
                            repair_good: 1,
                            repair_quantity: 1,
                        }],
                        conditions: vec![],
                        repairs: vec![],
                        events: vec![],
                    };
                    let start = std::time::Instant::now();
                    let draft = core
                        .prepare_settlement(Some(game_lot_runtime::IdentifiedProduction {
                            goods: &[2],
                            next_item: 1_000_000,
                        }))
                        .unwrap();
                    let next_owner = owner
                        .stage_identified_outputs(
                            draft.produced_items(),
                            draft.next_produced_item().unwrap(),
                            draft.item_updates(),
                        )
                        .unwrap();
                    assert_eq!(next_owner.conditions.len(), stock_units as usize + 1);
                    core.commit_settlement(draft).unwrap();
                    settled_owner = Some(next_owner);
                    if round > 0 {
                        settlement_samples.push(start.elapsed().as_secs_f64());
                    }
                }
                if identified_early {
                    core.progress(500).unwrap();
                    let owner = game_economy_work::tool_wear::ToolWear {
                        next_item: 1_000_000,
                        rules: vec![game_economy_work::tool_wear::Rule {
                            good: 2,
                            durability: 10,
                            wear: 1,
                            repair_good: 1,
                            repair_quantity: 1,
                        }],
                        conditions: vec![],
                        repairs: vec![],
                        events: vec![],
                    };
                    let start = std::time::Instant::now();
                    let draft = core
                        .prepare_early_work(Some(game_lot_runtime::IdentifiedProduction {
                            goods: &[2],
                            next_item: 1_000_000,
                        }))
                        .unwrap()
                        .unwrap();
                    let next_owner = owner
                        .stage_identified_outputs(
                            draft.produced_items(),
                            draft.next_produced_item().unwrap(),
                            draft.item_updates(),
                        )
                        .unwrap();
                    assert_eq!(next_owner.conditions.len(), stock_units as usize);
                    core.commit_early_work(draft).unwrap();
                    settled_owner = Some(next_owner);
                    if round > 0 {
                        early_samples.push(start.elapsed().as_secs_f64());
                    }
                }
                if round == 3 {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&core.snapshot())
                        .unwrap()
                        .hash(&mut hash);
                    if let Some(owner) = settled_owner {
                        serde_json::to_vec(&owner).unwrap().hash(&mut hash);
                    }
                    if let Some(owner) = auto {
                        serde_json::to_vec(&owner).unwrap().hash(&mut hash);
                    }
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} starts={} stock_units={stock_units} elapsed={:.6}",
                starts.len(),
                samples[1]
            );
            if automatic {
                println!(
                    "workers={workers} autonomous_starts={stock_units} elapsed={:.6}",
                    samples[1]
                );
            }
            if !abandonment_samples.is_empty() {
                abandonment_samples.sort_by(f64::total_cmp);
                println!(
                    "workers={workers} abandoned={stock_units} elapsed={:.6}",
                    abandonment_samples[1]
                );
            }
            if defer {
                deferral_samples.sort_by(f64::total_cmp);
                println!(
                    "workers={workers} deferred={stock_units} elapsed={:.6}",
                    deferral_samples[1]
                );
            }
            if identified {
                settlement_samples.sort_by(f64::total_cmp);
                println!(
                    "workers={workers} identified={} elapsed={:.6}",
                    stock_units + 1,
                    settlement_samples[1]
                );
            }
            if identified_early {
                early_samples.sort_by(f64::total_cmp);
                println!(
                    "workers={workers} early_identified={stock_units} elapsed={:.6}",
                    early_samples[1]
                );
            }
            #[cfg(feature = "profile")]
            if std::env::var_os("LEGACY_PROFILE").is_some() {
                for (name, sample) in game_diagnostics::snapshot() {
                    if name.starts_with("physical.") || name.starts_with("work.start.") {
                        println!(
                            "{name}: {:.3} ms/call",
                            sample.nanoseconds as f64 / sample.calls as f64 / 1_000_000.0
                        );
                    }
                }
            }
        });
}

#[test]
fn core_publishes_early_work_without_advancing_periodic_systems() {
    let run = |workers, chunks: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut core = CoreInterval::begin(fixture(), &[(1, 2)]).unwrap();
                for &chunk in chunks {
                    assert_eq!(core.progress_to_deadline(chunk, Some(3)).unwrap(), chunk);
                }
                assert_eq!(core.progress_to_deadline(1, Some(3)).unwrap(), 0);
                let before = core.snapshot();
                assert_eq!(before.physical.custody.tick, 0);
                assert_eq!(before.people[0].health, 100);
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap(),
                )
                .unwrap();
                let early = core.publish_early_work().unwrap().unwrap();
                assert_eq!((early.tick, early.offset_millis), (0, 500));
                assert_eq!(early.finished, vec![1]);
                let after = core.snapshot();
                assert_eq!(after.physical.custody.tick, 0);
                assert_eq!(after.people[0].health, 100);
                assert_eq!(
                    after
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::JobOutput(1))
                        .unwrap()
                        .used,
                    1
                );
                let mut core = CoreInterval::resume(
                    serde_json::from_str(&serde_json::to_string(&after).unwrap()).unwrap(),
                )
                .unwrap();
                assert!(core.publish_early_work().unwrap().is_none());
                let next = core.next_deadline(Some(3)).unwrap();
                assert_eq!(next.after_millis, 500);
                assert!(next.quantum && next.arrival && next.hunger);
                assert_eq!(core.progress_to_deadline(1000, Some(3)).unwrap(), 500);
                let boundary = core.settle().unwrap();
                let state = core.snapshot();
                assert_eq!(state.physical.custody.tick, 1);
                assert_eq!(state.people[0].health, 96);
                assert_eq!(state.people[1].region, Some(2));
                assert_eq!(
                    state
                        .physical
                        .custody
                        .containers
                        .iter()
                        .find(|row| row.place == Place::Stock { region: 1, good: 2 })
                        .unwrap()
                        .used,
                    1
                );
                assert!(boundary.finished.is_empty());
                (state, early, boundary)
            })
    };
    assert_eq!(run(1, &[500]), run(4, &[333, 167]));
}

#[test]
fn core_deadline_reports_earliest_and_tied_causes_without_publishing() {
    let mut core = CoreInterval::begin(fixture(), &[(1, 2)]).unwrap();
    let opening = core.snapshot();
    assert!(!core.has_due_event().unwrap());
    let deadline = core.next_deadline(Some(3)).unwrap();
    assert_eq!(deadline.after_millis, 500);
    assert!(deadline.work);
    assert!(!deadline.arrival && !deadline.hunger && !deadline.quantum);
    assert_eq!(core.snapshot(), opening);
    core.progress(333).unwrap();
    assert_eq!(core.next_deadline(Some(3)).unwrap().after_millis, 167);
    assert!(!core.has_due_event().unwrap());
    core.progress(167).unwrap();
    let pending = core.next_deadline(Some(3)).unwrap();
    assert_eq!(pending.after_millis, 0);
    assert!(core.has_due_event().unwrap());
    assert!(CoreInterval::resume(core.snapshot()).unwrap().has_due_event().unwrap());
    assert!(pending.work);
    assert!(core.settle().is_err());

    let mut tied = CoreInterval::begin(fixture(), &[]).unwrap();
    let deadline = tied.next_deadline(Some(3)).unwrap();
    assert_eq!(deadline.after_millis, 1000);
    assert!(deadline.quantum && deadline.arrival && deadline.hunger);
    assert!(!deadline.work);
    tied.progress(1000).unwrap();
    let deadline = tied.next_deadline(Some(3)).unwrap();
    assert_eq!(deadline.after_millis, 0);
    assert!(deadline.quantum && deadline.arrival && deadline.hunger);
    assert!(tied.has_due_event().unwrap());
}

#[test]
fn composed_interval_rejects_invalid_reload_without_mutation() {
    let mut dead_worker = fixture();
    dead_worker.people[0].health = 0;
    assert!(CoreInterval::begin(dead_worker.clone(), &[(1, 2)]).is_err());
    assert!(CoreInterval::begin(dead_worker, &[]).is_ok());
    let mut core = CoreInterval::begin(fixture(), &[(1, 2)]).unwrap();
    assert_eq!(core.progress(250).unwrap(), 250);
    let before = core.snapshot();
    let mut invalid = before.clone();
    invalid.people[1].region = Some(1);
    assert!(CoreInterval::resume(invalid).is_err());
    let mut invalid = before.clone();
    invalid.people[0].health = 0;
    assert!(CoreInterval::resume(invalid).is_err());
    assert_eq!(core.snapshot(), before);
    assert_eq!(core.progress(u64::MAX).unwrap(), 750);
}

#[test]
fn interval_rejects_unordered_journeys_and_preserves_failed_settlement() {
    let mut unordered = fixture();
    let mut second = unordered.people[1].clone();
    second.id = 3;
    unordered.people.push(second);
    let travel = unordered.travel.as_mut().unwrap();
    let mut journey = travel.journeys[0].clone();
    journey.person = 3;
    travel.journeys.push(journey);
    assert!(CoreInterval::begin(unordered.clone(), &[(1, 2)]).is_ok());
    unordered.travel.as_mut().unwrap().journeys.reverse();
    assert!(CoreInterval::begin(unordered, &[(1, 2)]).is_err());

    let mut overflow = fixture();
    overflow.physical.custody.tick = u64::MAX;
    overflow.pending_food.clear();
    let mut core = CoreInterval::begin(overflow, &[(1, 2)]).unwrap();
    core.progress(1000).unwrap();
    let before = core.snapshot();
    assert!(core.settle().is_err());
    assert_eq!(core.snapshot(), before);
    let saved = serde_json::to_string(&before).unwrap();
    assert_eq!(
        CoreInterval::resume(serde_json::from_str(&saved).unwrap())
            .unwrap()
            .snapshot(),
        before
    );
}

#[test]
fn incapacitated_immortal_does_not_travel_before_boundary_recovery() {
    let mut initial = fixture();
    initial.people[1].health = 0;
    initial.people[1].hunger = 0;
    initial.people[1].immortal = Some(game_economy_person::Immortal {
        recovery_per_tick: 5,
        recovery_rate: None,
        recovery_remainder: 0,
    });
    initial.pending_food.clear();
    let mut core = CoreInterval::begin(initial, &[(1, 2)]).unwrap();
    core.progress(1000).unwrap();
    let pending = core.snapshot();
    assert_eq!(pending.travel.as_ref().unwrap().journeys[0].remaining, 1);
    assert_eq!(
        pending.travel.as_ref().unwrap().journeys[0].progress_millis,
        0
    );
    core.settle().unwrap();
    let settled = core.snapshot();
    assert_eq!(settled.people[1].health, 5);
    assert_eq!(settled.people[1].region, None);
    assert_eq!(settled.travel.unwrap().journeys[0].remaining, 1);
}

#[test]
#[ignore = "manual composed interval scaling benchmark"]
fn composed_core_progress_benchmark() {
    use std::hash::{Hash, Hasher};
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(100_000u64);
    let deadline = std::env::var_os("LEGACY_CORE_DEADLINE").is_some();
    let arrivals = std::env::var_os("LEGACY_CORE_ARRIVALS").is_some();
    let many_jobs = std::env::var_os("LEGACY_CORE_JOBS").is_some();
    assert!(count >= 2 && count.is_multiple_of(2));
    let mut initial = fixture();
    let resident = initial.people[0].clone();
    let traveler = initial.people[1].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut p = if id % 2 == 0 {
                traveler.clone()
            } else {
                resident.clone()
            };
            p.id = id;
            p
        })
        .collect();
    initial.travel.as_mut().unwrap().journeys = (1..=count)
        .filter(|id| id % 2 == 0)
        .map(|person| Journey {
            paced_unit_millis: None,
            person,
            source: 1,
            destination: 2,
            remaining: 1,
            progress_millis: if arrivals { 500 } else { 0 },
            pending_arrival: false,
            paused: false,
        })
        .collect();
    let rates: Vec<_> = if many_jobs {
        let stock = initial
            .physical
            .custody
            .containers
            .iter_mut()
            .find(|row| row.place == Place::Stock { region: 1, good: 1 })
            .unwrap();
        *stock = Container::new(
            stock.place,
            count,
            if count == 2 {
                vec![]
            } else {
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 1,
                    quantity: count - 2,
                    freshness: Default::default(),
                    expires_at: None,
                }]
            },
        )
        .unwrap();
        let mut runtime = Runtime::compile(initial.physical.clone()).unwrap();
        let starts: Vec<_> = (3..=count)
            .step_by(2)
            .map(|id| Start {
                id,
                worker: id,
                region: 1,
                recipe: 1,
                units: 1,
            })
            .collect();
        assert!(
            runtime
                .start(&starts, initial.seed)
                .unwrap()
                .iter()
                .all(|row| row.1)
        );
        initial.physical = runtime.snapshot();
        (1..=count).step_by(2).map(|id| (id, 2)).collect()
    } else {
        vec![(1, 2)]
    };
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut samples = Vec::new();
            for round in 0..4 {
                let mut interval = CoreInterval::begin(initial.clone(), &rates).unwrap();
                if arrivals {
                    assert_eq!(interval.progress(500).unwrap(), 500);
                }
                let started = std::time::Instant::now();
                if arrivals {
                    assert_eq!(interval.publish_arrivals().unwrap().unwrap().people.len(), (count / 2) as usize);
                } else if deadline {
                    assert_eq!(interval.next_deadline(Some(3)).unwrap().after_millis, 500);
                } else {
                    assert_eq!(interval.progress(500).unwrap(), 500);
                }
                let elapsed = started.elapsed().as_secs_f64();
                if round == 3 {
                    let state = interval.snapshot();
                    assert!(
                        state
                            .people
                            .iter()
                            .all(|person| person.hunger_remainder == if deadline { 0 } else { 500 })
                    );
                    assert!(
                        state
                            .travel
                            .as_ref()
                            .unwrap()
                            .journeys
                            .iter()
                            .all(
                                |journey| journey.progress_millis == if deadline { 0 } else { 500 }
                            )
                    );
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    serde_json::to_vec(&state).unwrap().hash(&mut hash);
                    println!("fingerprint={:016x}", hash.finish());
                }
                if round > 0 {
                    samples.push(elapsed);
                }
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "workers={workers} people={count} travelers={} jobs={} deadline={deadline} arrivals={arrivals} elapsed={:.6}",
                count / 2,
                rates.len(),
                samples[1]
            );
        });
}

#[test]
fn family_birth_custody_and_worker_death_commit_atomically() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut core = fixture();
            core.people[1].region = Some(1);
            core.travel = None;
            core.nutrition = None;
            core.pending_food.clear();
            core.rules.starvation_damage = 0;
            core.physical.recipes[0].ticks = 2;
            core.physical.work[0].job.remaining = 2;
            let family = serde_json::json!({
                "rules": {"adult_age": 2, "min_work_age": 2, "fertile_until": 10,
                    "gestation": 1, "birth_spacing": 1, "lifespan_min": 11,
                    "lifespan_max": 11, "conception_one_in": 1, "minimum_health": 1,
                    "maximum_hunger": 100, "newborn_health": 50,
                    "mutation_per_million": 0, "mutation_step": 0},
                "members": [
                    {"id": 1, "age": 10, "genome": {"sex": "Male", "alleles": [[100,100],[100,100],[100,100],[100,100]]}},
                    {"id": 2, "age": 3, "genome": {"sex": "Female", "alleles": [[100,100],[100,100],[100,100],[100,100]]},
                     "pregnancy": {"father": 1, "due": 1}}
                ],
                "next_id": 3
            });
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({"core": core, "family": family})).unwrap();
            let mut invalid = snapshot.clone();
            invalid.family.as_mut().unwrap().members[0].age = u64::MAX;
            let mut failed = CoreHost::begin(invalid, &[(1, 1)]).unwrap();
            failed.progress(1000).unwrap();
            let before = failed.snapshot();
            assert!(failed.settle().is_err());
            assert_eq!(failed.snapshot(), before);
            let mut collision = snapshot.clone();
            collision.core.physical.custody.containers.push(Container::new(Place::Person(3), 1, vec![]).unwrap());
            collision.core.physical.custody.containers.sort_unstable_by_key(|row| row.place);
            let mut collision = CoreHost::begin(collision, &[(1, 1)]).unwrap();
            collision.progress(1000).unwrap();
            let before = collision.snapshot();
            assert!(collision.settle().is_err());
            assert_eq!(collision.snapshot(), before);
            let run_care = |willing, pressured, infectious| {
                let mut caring = snapshot.clone();
                caring.family.as_mut().unwrap().members[0].age = 3;
                caring.core.physical.recipes[0].ticks = 1;
                caring.core.physical.work[0].job.remaining = 1;
                caring.agriculture = Some(game_economy_agriculture::Agriculture { action_clock: None, growth_clock: None, provenance: None,
                    inherit_births: false, requests: None, soil: None,
                    crops: vec![game_economy_agriculture::Crop { id: 1, seed: 1, seed_quantity: 1,
                        output: 2, output_quantity: 1, byproducts: vec![], growth_ticks: 1 }],
                    fields: vec![game_economy_agriculture::Field { id: 1, region: 1, crop: 1,
                        phase: game_economy_agriculture::Phase::Fallow, remaining: 0 }],
                    policies: vec![game_economy_agriculture::Policy { person: 1, willing: true, hunger_limit: None,
                        pressured_by: None, pressure_threshold: None }], max_hunger: 10,
                });
                caring.claims = Some(serde_json::from_value(serde_json::json!({
                    "claims": [{"person": 1, "region": 1, "good": 1}],
                    "preferences": [{"person": 2, "disregard_others": true}]
                })).unwrap());
                caring.dependent_care = Some(serde_json::from_value(serde_json::json!({
                    "rules": {"dependent_until": 2, "max_caregiver_hunger": 100,
                        "neglect_damage": 5, "fetch_local_food": true},
                    "policies": [{"person": 2, "willing": willing}]
                })).unwrap());
                caring.core.physical.goods[0].food = Some(game_production_model::FoodProfile {
                    portion: 1, hunger_relief: 1, nutrients: Default::default(),
                    health_effect: 0, shelf_days: None,
                });
                let stock = caring.core.physical.custody.containers.iter_mut()
                    .find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
                *stock = Container::new(stock.place, 10, vec![Lot { batch: None,
                    item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None,
                }]).unwrap();
                let mut caring = CoreHost::begin(caring, &[(1, 1)]).unwrap();
                caring.progress(1000).unwrap(); caring.settle().unwrap();
                let mut after_birth = caring.snapshot();
                if infectious {
                    after_birth.health = Some(game_economy::core_interval::CoreHealth {
                        owner: game_disease::Disease {
                            time_unit_millis: None,
                            strains: vec![game_disease::Strain { id: 1, name: "fever".into(),
                                incubation: 0, infectious_ticks: 3, immunity_ticks: 0, damage_per_tick: 4,
                                transmission_per_million: 1_000_000, combat_transmission_per_million: 0,
                                birth_transmission_per_million: 0 }],
                            treatments: vec![], cases: vec![game_disease::Case {
                                person: 2, strain: 1, infected_at: 0, infected_at_millis: None, source: None,
                            }], events: vec![],
                        }, treatment: vec![], last_tick: None,
                    });
                }
                if pressured {
                    after_birth.dependent_care.as_mut().unwrap().rules.pressure_threshold = Some(1);
                    after_birth.opinions = Some(serde_json::from_value(serde_json::json!({
                        "rules": {"minimum": -10, "maximum": 10, "initial": 0, "fulfilled_gain": 1, "default_loss": 1},
                        "records": [{"observer": 2, "target": 3, "trust": 0, "fear": 2}]
                    })).unwrap());
                }
                if willing && !pressured {
                    let mut failure = after_birth.clone();
                    failure.family.as_mut().unwrap().members[0].age = u64::MAX;
                    let mut failure = CoreHost::begin(failure, &[]).unwrap();
                    failure.progress(1000).unwrap();
                    let before = failure.snapshot();
                    assert!(failure.settle().is_err());
                    assert_eq!(failure.snapshot(), before);
                }
                let mut caring = CoreHost::begin(after_birth, &[]).unwrap();
                caring.progress(500).unwrap();
                let saved = serde_json::to_string(&caring.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                caring.progress(500).unwrap(); restored.progress(500).unwrap();
                caring.settle().unwrap(); restored.settle().unwrap();
                let state = caring.snapshot();
                assert_eq!(state, restored.snapshot());
                state
            };
            let cared = run_care(true, false, false);
            assert_eq!(cared.dependent_care.as_ref().unwrap().events[0].caregiver, Some(2));
            assert_eq!(cared.agriculture.as_ref().unwrap().fields[0].phase, game_economy_agriculture::Phase::Growing);
            assert!(cared.claims.as_ref().unwrap().events.iter().any(|event| event.claimant == 1 && event.person == 2));
            assert_eq!(cared.core.people.iter().find(|person| person.id == 3).unwrap().health, 50);
            assert_eq!(cared.core.physical.custody.containers.iter().find(|row| row.place == Place::Person(3)).unwrap().used, 1);
            let mut fed = CoreHost::begin(cared, &[]).unwrap();
            assert_eq!(fed.eat_autonomously(&[]).unwrap().len(), 1);
            assert_eq!(fed.snapshot().core.people.iter().find(|person| person.id == 3).unwrap().hunger, 0);
            let pressured = run_care(false, true, false);
            assert_eq!(pressured.dependent_care.as_ref().unwrap().events[0].caregiver, Some(2));
            assert_eq!(pressured.core.physical.custody.containers.iter().find(|row| row.place == Place::Person(3)).unwrap().used, 1);
            let exposed = run_care(true, false, true);
            assert!(exposed.health.as_ref().unwrap().owner.cases.iter().any(|case| case.person == 3 && case.source == Some(2) && case.infected_at == 2));
            let mut exposed = CoreHost::begin(exposed, &[]).unwrap();
            let dynamics = exposed.advance_dynamics_autonomously(&[]).unwrap();
            assert_eq!(dynamics.disease_events.iter().filter(|event| event.person == 3 && event.kind == game_disease::EventKind::Infected).count(), 1);
            assert_eq!(exposed.snapshot().core.people.iter().find(|person| person.id == 3).unwrap().health, 50);
            let unexposed = run_care(false, false, true);
            assert!(!unexposed.health.unwrap().owner.cases.iter().any(|case| case.person == 3));
            let neglected = run_care(false, false, false);
            assert_eq!(neglected.dependent_care.as_ref().unwrap().events[0].caregiver, None);
            assert_eq!(neglected.core.people.iter().find(|person| person.id == 3).unwrap().health, 45);
            let mut inherited = snapshot.clone();
            inherited.family.as_mut().unwrap().rules.enroll_births = true;
            inherited.personality = Some(serde_json::from_value(serde_json::json!({
                "social_urgency_per_isolation": 0, "inherit_births": true, "people": [
                    {"person": 1, "sociability": 200, "diligence": 0},
                    {"person": 2, "sociability": 800, "diligence": 1000}]
            })).unwrap());
            inherited.gathering = Some(game_economy::Gathering { wild_plants: None, elapsed_renewal: false, elapsed_actions: false, max_hunger: 10, inherit_births: true,
                nodes: vec![game_economy::ResourceNode { id: 1, region: 1, good: 2, available: 1,
                    capacity: 1, regrowth: 0, renewal_rate: None, renewal_remainder: 0, seasonal: false, yield_per_action: 1 }],
                policies: vec![game_economy::GatherPolicy { person: 2, node: 1, willing: true,
                    pressured_by: Some(1), pressure_threshold: Some(1) }] });
            inherited.agriculture = Some(game_economy_agriculture::Agriculture { action_clock: None, growth_clock: None, provenance: None,
                inherit_births: true, requests: None, soil: None,
                crops: vec![game_economy_agriculture::Crop { id: 1, seed: 1, seed_quantity: 1,
                    output: 2, output_quantity: 1, byproducts: vec![], growth_ticks: 1 }],
                fields: vec![game_economy_agriculture::Field { id: 1, region: 1, crop: 1,
                    phase: game_economy_agriculture::Phase::Fallow, remaining: 0 }],
                policies: vec![game_economy_agriculture::Policy { person: 2, willing: true, hunger_limit: None,
                    pressured_by: Some(1), pressure_threshold: Some(1) }], max_hunger: 10,
            });
            inherited.claims = Some(serde_json::from_value(serde_json::json!({
                "inherit_births": true, "claims": [{"person": 2, "region": 1, "good": 1}],
                "preferences": [{"person": 2, "disregard_others": true}]
            })).unwrap());
            inherited.dependent_care = Some(serde_json::from_value(serde_json::json!({
                "inherit_births": true, "rules": {"dependent_until": 2, "max_caregiver_hunger": 100,
                    "neglect_damage": 5}, "policies": [{"person": 2, "willing": false}]
            })).unwrap());
            inherited.fauna = Some(serde_json::from_value(serde_json::json!({
                "species": [{"id": 1, "name": "grazer", "food_good": 2, "intake": 1,
                    "hunger_per_tick": 1, "relief_per_unit": 1, "starvation_threshold": 10,
                    "starvation_damage": 1, "max_health": 10, "adult_age": 1, "fertile_until": 10,
                    "lifespan": 30, "gestation": 1, "conception_one_in": 1,
                    "breeding_max_hunger": 5, "newborn_health": 8}],
                "animals": [{"id": 1, "species": 1, "region": 1, "age": 1, "health": 10, "hunger": 1,
                    "genome": {"sex": "Male", "alleles": [[100,100],[100,100],[100,100],[100,100]]}}],
                "next_id": 2, "last_tick": 0
            })).unwrap());
            inherited.hunting = Some(serde_json::from_value(serde_json::json!({
                "inherit_births": true, "policies": [{"person": 2, "animal": 1, "willing": true,
                    "pressured_by": 1, "pressure_threshold": 1}]
            })).unwrap());
            inherited.animal_care = Some(serde_json::from_value(serde_json::json!({
                "inherit_births": true, "policies": [{"person": 2, "animal": 1, "good": 2,
                    "quantity": 1, "willing": true, "health_at_most": 10,
                    "pressured_by": 1, "pressure_threshold": 1}]
            })).unwrap());
            inherited.animal_handling = Some(serde_json::from_value(serde_json::json!({
                "inherit_births": true, "policies": [{"person": 2, "animal": 1, "willing": true,
                    "pressured_by": 1, "pressure_threshold": 1}]
            })).unwrap());
            let mut routes = fixture().travel.unwrap();
            routes.journeys.clear();
            inherited.core.travel = Some(routes);
            inherited.knowledge = Some(game_economy_knowledge::Knowledge {
                episodes: None,
                max_records: 4, retention: vec![], minds: vec![game_economy_knowledge::Mind {
                    person: 2, remember_people: false, people_seen: vec![], people_reporting: None,
                    people_reports: vec![], reporting: None, stock_survey: None, misreport: None,
                    records: vec![game_economy_knowledge::Record { region: 2, food: 10,
                        survey: None,
                        observed_at_millis: None,
                        observed_at: 0, witness: 1, learned_from: Some(1) }],
                }],
            });
            inherited.food_search = Some(game_economy::core_interval::CoreFoodSearch {
                search: game_economy::FoodSearch { min_hunger: 5, min_report_food: 1,
                    max_report_age_millis: None,
                    retry_millis: None,
                    max_report_age: 20, retry_ticks: 3, inherit_births: true,
                    travel_choices: None,
                    people: vec![game_economy::FoodSearchPreference { person: 2, enabled: true,
                        next_review: 0, next_review_millis: None, target: Some(2) }] }, knowledge: None, claims: None,
            });
            inherited.opinions = Some(serde_json::from_value(serde_json::json!({
                "rules": {"minimum": -10, "maximum": 10, "initial": 0, "fulfilled_gain": 1, "default_loss": 1},
                "records": [{"observer": 2, "target": 1, "trust": 0, "fear": 3, "obligation": 2}]
            })).unwrap());
            let mut inherited = CoreHost::begin(inherited, &[(1, 1)]).unwrap();
            inherited.progress(1000).unwrap(); inherited.settle().unwrap();
            let inherited = inherited.snapshot();
            let disposition = inherited.personality.as_ref().unwrap().people.iter().find(|row| row.person == 3).unwrap();
            assert_eq!((disposition.sociability, disposition.diligence), (500, 500));
            let preference = inherited.gathering.as_ref().unwrap().policies.iter().find(|policy| policy.person == 3).unwrap();
            assert!(preference.willing);
            assert_eq!(preference.pressured_by, None);
            let preference = inherited.agriculture.as_ref().unwrap().policies.iter().find(|policy| policy.person == 3).unwrap();
            assert!(preference.willing);
            assert_eq!(preference.pressured_by, None);
            assert!(inherited.claims.as_ref().unwrap().preferences.iter().any(|policy| policy.person == 3 && policy.disregard_others));
            assert!(!inherited.claims.as_ref().unwrap().claims.iter().any(|claim| claim.person == 3));
            let hunt = inherited.hunting.as_ref().unwrap().policies.iter().find(|policy| policy.person == 3).unwrap();
            assert_eq!((hunt.animal, hunt.pressured_by, hunt.pressure_threshold), (None, None, None));
            let care = inherited.animal_care.as_ref().unwrap().policies.iter().find(|policy| policy.person == 3).unwrap();
            assert_eq!((care.animal, care.pressured_by, care.pressure_threshold), (None, None, None));
            let handling = inherited.animal_handling.as_ref().unwrap().policies.iter().find(|policy| policy.person == 3).unwrap();
            assert_eq!((handling.animal, handling.pressured_by, handling.pressure_threshold), (None, None, None));
            assert!(inherited.dependent_care.as_ref().unwrap().policies.iter().any(|policy| policy.person == 3 && !policy.willing));
            assert!(!inherited.opinions.as_ref().unwrap().records.iter().any(|opinion| opinion.observer == 3 || opinion.target == 3));
            let search = inherited.food_search.as_ref().unwrap().search.people.iter().find(|policy| policy.person == 3).unwrap();
            assert!(search.enabled);
            assert_eq!(search.target, None);
            assert!(inherited.knowledge.as_ref().unwrap().minds.iter().find(|mind| mind.person == 3).unwrap().records.is_empty());
            let saved = serde_json::to_string(&inherited).unwrap();
            assert_eq!(CoreHost::begin(serde_json::from_str(&saved).unwrap(), &[]).unwrap().snapshot().family, inherited.family);
            let mut infected = snapshot.clone();
            infected.health = Some(game_economy::core_interval::CoreHealth {
                owner: game_disease::Disease {
                    time_unit_millis: None,
                    strains: vec![game_disease::Strain { id: 1, name: "fever".into(),
                        incubation: 0, infectious_ticks: 3, immunity_ticks: 0, damage_per_tick: 4,
                        transmission_per_million: 1_000_000, combat_transmission_per_million: 0,
                        birth_transmission_per_million: 1_000_000 }],
                    treatments: vec![], cases: vec![game_disease::Case {
                        person: 2, strain: 1, infected_at: 0, infected_at_millis: None, source: None,
                    }], events: vec![],
                }, treatment: vec![], last_tick: None,
            });
            let mut infected = CoreHost::begin(infected, &[(1, 1)]).unwrap();
            infected.progress(1000).unwrap(); infected.settle().unwrap();
            let state = infected.snapshot();
            assert!(state.health.as_ref().unwrap().owner.cases.iter().any(|case| case.person == 3 && case.source == Some(2) && case.infected_at == 1));
            let saved = serde_json::to_string(&state).unwrap();
            let mut infected = CoreHost::begin(serde_json::from_str(&saved).unwrap(), &[]).unwrap();
            let events = infected.advance_dynamics_autonomously(&[]).unwrap();
            assert_eq!(events.disease_events.iter().filter(|event| event.person == 3 && event.kind == game_disease::EventKind::Infected).count(), 1);
            assert_eq!(infected.snapshot().core.people.iter().find(|person| person.id == 3).unwrap().health, 50);
            let mut traveling = snapshot.clone();
            traveling.core.people[1].region = None;
            let mut travel = fixture().travel.unwrap();
            travel.routes[0].ticks = 2;
            travel.journeys[0].remaining = 2;
            traveling.core.travel = Some(travel);
            let mut traveling = CoreHost::begin(traveling, &[(1, 1)]).unwrap();
            traveling.progress(1000).unwrap();
            traveling.settle().unwrap();
            let traveling = traveling.snapshot();
            assert_eq!(traveling.core.people.iter().find(|person| person.id == 3).unwrap().region, None);
            let journeys = &traveling.core.travel.as_ref().unwrap().journeys;
            assert_eq!(journeys.len(), 2);
            assert_eq!(journeys[0].person, 2);
            assert_eq!(journeys[1].person, 3);
            assert_eq!(journeys[0].remaining, journeys[1].remaining);
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.progress(500).unwrap();
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            host.progress(500).unwrap(); restored.progress(500).unwrap();
            let events = host.settle().unwrap(); restored.settle().unwrap();
            assert_eq!(events.interrupted, vec![1]);
            let state = host.snapshot();
            assert_eq!(state, restored.snapshot());
            assert_eq!(state.core.people.iter().find(|person| person.id == 1).unwrap().health, 0);
            assert_eq!(state.core.people.iter().find(|person| person.id == 3).unwrap().health, 50);
            assert_eq!(state.family.as_ref().unwrap().totals.births, 1);
            assert_eq!(state.family.as_ref().unwrap().totals.deaths, 1);
            assert!(state.core.physical.custody.containers.iter().any(|row| row.place == Place::Person(3) && row.capacity == state.core.rules.carrying_capacity));
            assert_eq!(state.core.physical.work[0].phase, game_lot_runtime::Phase::Returning);
            let mut farming = state.clone();
            let seed = farming.core.physical.custody.containers.iter_mut()
                .find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *seed = Container::new(seed.place, 10, vec![Lot { batch: None,
                item: None, good: 1, quantity: 1, freshness: Default::default(), expires_at: None,
            }]).unwrap();
            farming.agriculture = Some(game_economy_agriculture::Agriculture { action_clock: None, growth_clock: None, provenance: None,
                inherit_births: false, requests: None, soil: None,
                crops: vec![game_economy_agriculture::Crop { id: 1, seed: 1, seed_quantity: 1,
                    output: 2, output_quantity: 1, byproducts: vec![], growth_ticks: 1 }],
                fields: vec![game_economy_agriculture::Field { id: 1, region: 1, crop: 1,
                    phase: game_economy_agriculture::Phase::Fallow, remaining: 0 }],
                policies: vec![game_economy_agriculture::Policy { person: 3, willing: true, hunger_limit: None,
                    pressured_by: None, pressure_threshold: None }], max_hunger: 10,
            });
            let mut farming = CoreHost::begin(farming, &[]).unwrap();
            farming.progress(1000).unwrap(); farming.settle().unwrap();
            assert_eq!(farming.snapshot().agriculture.unwrap().fields[0].phase, game_economy_agriculture::Phase::Fallow);
            let mut next = CoreHost::begin(state.clone(), &[]).unwrap();
            assert!(next.start_chosen_work(&[(Start {
                id: 2, worker: 3, region: 1, recipe: 1, units: 1,
            }, 1)]).is_ok());
            state
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn completed_work_teaches_personal_skill_and_speeds_a_later_job() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None;
            initial.nutrition = None;
            initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":2}]}}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
            assert_eq!(host.progress(500).unwrap(), 500);
            assert_eq!(host.publish_early_work().unwrap().unwrap().finished, vec![1]);
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.progress(500).unwrap(), 500);
            assert_eq!(restored.progress(500).unwrap(), 500);
            host.settle().unwrap(); restored.settle().unwrap();
            let learned = host.snapshot();
            assert_eq!(learned, restored.snapshot());
            let skills = &learned.skills.as_ref().unwrap().owner;
            assert_eq!(skills.records[0].completions, 1);
            assert_eq!(skills.events[0].level, 1);
            let mut next = CoreHost::begin(learned, &[]).unwrap();
            let start = Start { id: 2, worker: 1, region: 1, recipe: 1, units: 1 };
            let before = next.snapshot();
            assert!(next.start_chosen_work(&[(start, u64::MAX)]).is_err());
            assert_eq!(next.snapshot(), before);
            assert_eq!(next.start_chosen_work(&[(start, 1)]).unwrap(), vec![(2, true)]);
            let state = next.snapshot();
            assert_eq!(state.core.physical.work_interval.as_ref().unwrap().rates, vec![(2, 3)]);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn practice_skill_counts_actual_progress_once_per_interval() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1);
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":1,"practice_each_tick":true}]}}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            assert_eq!(host.progress(0).unwrap(), 0);
            assert!(host.snapshot().skills.as_ref().unwrap().practiced.is_empty());
            assert_eq!(host.progress(250).unwrap(), 250);
            assert_eq!(host.progress(250).unwrap(), 250);
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(host.snapshot().skills.as_ref().unwrap().practiced.len(), 1);
            assert_eq!(host.progress(500).unwrap(), 500);
            assert_eq!(restored.progress(500).unwrap(), 500);
            host.settle().unwrap(); restored.settle().unwrap();
            let result = host.snapshot();
            assert_eq!(result, restored.snapshot());
            assert_eq!(result.skills.as_ref().unwrap().owner.records[0].completions, 1);
            assert!(result.skills.as_ref().unwrap().practiced.is_empty());
            serde_json::to_value(result).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual personal skill learning scaling benchmark"]
fn core_host_skill_learning_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let practice = std::env::var_os("LEGACY_SKILL_PRACTICE").is_some();
    assert!(count > 1);
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial.rules.starvation_damage = 0;
    let input = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *input = Container::new(
        input.place,
        count * 2,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: 2 * (count - 1),
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let output = initial
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 2 })
        .unwrap();
    *output = Container::new(output.place, count, vec![]).unwrap();
    let mut runtime = Runtime::compile(initial.physical.clone()).unwrap();
    let starts: Vec<_> = (2..=count)
        .map(|id| Start {
            id,
            worker: id,
            region: 1,
            recipe: 1,
            units: 1,
        })
        .collect();
    assert!(
        runtime
            .start(&starts, initial.seed)
            .unwrap()
            .iter()
            .all(|row| row.1)
    );
    initial.physical = runtime.snapshot();
    let rates: Vec<_> = (1..=count).map(|id| (id, 1)).collect();
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core":initial,"skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":1,"practice_each_tick":practice}]}}
    })).unwrap();
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut host = CoreHost::begin(snapshot, &rates).unwrap();
        let start = std::time::Instant::now();
        host.progress(1000).unwrap();
        host.settle().unwrap();
        let elapsed = start.elapsed();
        let state = host.snapshot();
        assert_eq!(state.skills.as_ref().unwrap().owner.records.len(), count as usize);
        assert!(state.skills.as_ref().unwrap().owner.records.iter().all(|row| row.completions == 1));
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_vec(&state).unwrap().hash(&mut hash);
        println!("workers={workers} people={count} practice={practice} elapsed={:.6} fingerprint={:016x}", elapsed.as_secs_f64(), hash.finish());
    });
}

#[test]
fn initial_skill_rate_is_not_multiplied_again_on_resume() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core":initial,"skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":2}],
            "records":[{"person":1,"recipe":1,"completions":1,"credited_jobs":[{"job":99,"finished_at":0}]}]}}
    })).unwrap();
    let host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
    assert_eq!(
        host.snapshot()
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates,
        vec![(1, 6)]
    );
    let saved = serde_json::to_string(&host.snapshot()).unwrap();
    let restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(restored.snapshot(), host.snapshot());
    assert_eq!(
        restored
            .snapshot()
            .core
            .physical
            .work_interval
            .unwrap()
            .rates,
        vec![(1, 6)]
    );
}

#[test]
fn idle_work_does_not_create_practice_credit() {
    let mut initial = fixture();
    initial.people[1].region = Some(1);
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core":initial,"skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":1,"practice_each_tick":true}]}}
    })).unwrap();
    let mut host = CoreHost::begin(snapshot, &[]).unwrap();
    assert_eq!(host.progress(1000).unwrap(), 1000);
    host.settle().unwrap();
    assert!(host.snapshot().skills.unwrap().owner.records.is_empty());
}

#[test]
fn personal_teaching_follows_willingness_pressure_and_subjective_reactions() {
    fn run(
        workers: usize,
        willing: bool,
        pressured: bool,
        interest: Option<bool>,
    ) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.physical.custody.tick = 1;
            initial.people[1].region = Some(1);
            let mut student = initial.people[1].clone(); student.id = 3; initial.people.push(student);
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let social = game_economy::core_interval::CoreSocial { stock_questions: None, personal_inquiry: None, wellbeing: None, elapsed: None, language: None, signals: None,
                owner: game_social::Social {
                    inherit_births: false, rules: game_social::Rules { interval: 1, min_health: 1, max_hunger: 10, familiarity_gain: 1, familiarity_max: 10, relationship_retention: None },
                    participants: vec![game_social::Participant { person: 2, willing: true }, game_social::Participant { person: 3, willing: true }],
                    pressures: if pressured { vec![game_social::PressurePolicy { person: 2, fear_at_least: Some(1), obligation_at_least: None, enabled: true }] } else { vec![] },
                    relationships: vec![], events: vec![], needs: None,
                }, last_tick: None,
            };
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"social":social,
                "skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":2}],
                    "records":[{"person":2,"recipe":1,"completions":1,"credited_jobs":[{"job":99,"finished_at":0}]}],
                    "teachers":[{"person":2,"recipe":1,"enabled":willing}]}},
                "opinions":{"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"affinity":{"limit":10}},
                    "records":if pressured { vec![serde_json::json!({"observer":2,"target":3,"trust":0,"fear":2})] } else { vec![] },
                    "sensitivities":[{"person":2,"teaching_reaction":{"given":{"affinity":-2}}},{"person":3,"teaching_reaction":{"received":{"affinity":3}}}]}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            if let Some(interested) = interest {
                host.enable_schedule(1000, 1).unwrap();
                host.enable_personal_choices(vec![game_personal_choice::Person {
                    id: 3,
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![game_personal_choice::Preference {
                        domain: 23,
                        enabled: true,
                        weight: 1000,
                        bias: if interested { 0 } else { -3 },
                    }],
                    actions: vec![],
                }]).unwrap();
            }
            assert_eq!(host.meet_autonomously(&[]).unwrap().len(), 1);
            let state = host.snapshot();
            let taught = (willing || pressured) && interest.unwrap_or(true);
            assert_eq!(state.skills.as_ref().unwrap().owner.lessons.len(), usize::from(taught));
            let saved = serde_json::to_string(&state).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert!(restored.meet_autonomously(&[]).unwrap().is_empty());
            assert_eq!(restored.snapshot(), state);
            if taught {
                let opinions = state.opinions.as_ref().unwrap();
                assert_eq!(opinions.records.iter().find(|row| row.observer == 2 && row.target == 3).unwrap().affinity, -2);
                assert_eq!(opinions.records.iter().find(|row| row.observer == 3 && row.target == 2).unwrap().affinity, 3);
            }
            let start = Start { id: 2, worker: 3, region: 1, recipe: 1, units: 1 };
            assert_eq!(host.start_chosen_work(&[(start, 1)]).unwrap(), vec![(2, true)]);
            let result = host.snapshot();
            let rate = result.core.physical.work_interval.as_ref().unwrap().rates.iter().find(|row| row.0 == 2).unwrap().1;
            assert_eq!(rate, if taught { 3 } else { 1 });
            serde_json::to_value(result).unwrap()
        })
    }
    for (willing, pressured, interest) in [
        (true, false, None),
        (false, false, None),
        (false, true, None),
        (true, false, Some(false)),
        (false, true, Some(false)),
        (true, false, Some(true)),
    ] {
        assert_eq!(
            run(1, willing, pressured, interest),
            run(6, willing, pressured, interest)
        );
    }
}

#[test]
fn autonomous_work_uses_the_workers_learned_skill_rate() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1); initial.people[1].willing_to_work = true;
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"autowork":{"next_id":2,"policies":[{"person":2,"recipe":1,"enabled":true}]},
                "skills":{"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":2}],
                    "records":[{"person":2,"recipe":1,"completions":1,"credited_jobs":[{"job":99,"finished_at":0}]}]}}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            assert_eq!(host.start_autonomous_work(&[], 1).unwrap(), vec![(2, true)]);
            let state = host.snapshot();
            assert_eq!(state.core.physical.work_interval.as_ref().unwrap().rates.iter().find(|row| row.0 == 2).unwrap().1, 3);
            let saved = serde_json::to_string(&state).unwrap();
            let restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            assert_eq!(restored.snapshot(), state);
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn personality_guides_voluntary_meetings_but_fear_can_overcome_refusal() {
    fn run(workers: usize, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.physical.custody.tick = 1;
            initial.people[1].region = Some(1);
            let mut third = initial.people[1].clone(); third.id = 3; initial.people.push(third);
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core": initial,
                "personality": {"social_urgency_per_isolation":0,"people":[
                    {"person":2,"sociability":0,"diligence":1000},
                    {"person":3,"sociability":1000,"diligence":1000}]},
                "social": {"owner":{"rules":{"interval":1,"min_health":1,"max_hunger":10,"familiarity_gain":1,"familiarity_max":10},
                    "participants":[{"person":2,"willing":true},{"person":3,"willing":true}],
                    "pressures":[{"person":2,"fear_at_least":1,"obligation_at_least":null,"enabled":true}],"relationships":[],"events":[],"needs":null},"last_tick":null},
                "opinions":{"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
                    "records":[{"observer":2,"target":3,"trust":0,"fear":if pressured {2} else {0},"obligation":0,"affinity":0}],"events":[]}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let meetings = host.meet_autonomously(&[]).unwrap();
            assert_eq!(meetings.len(), usize::from(pressured));
            if pressured { assert_eq!(meetings[0].pressured, Some(2)); }
            let state = host.snapshot();
            let saved = serde_json::to_string(&state).unwrap();
            assert_eq!(CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap().snapshot(), state);
            serde_json::to_value(state).unwrap()
        })
    }
    for pressured in [false, true] {
        assert_eq!(run(1, pressured), run(6, pressured));
    }
}

#[test]
fn personality_controls_voluntary_autonomous_work_and_survives_resume() {
    fn run(workers: usize, diligence: u16) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1); initial.people[1].willing_to_work = true;
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None,item:None,good:1,quantity:2,freshness: Default::default(), expires_at:None}]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"autowork":{"next_id":2,"policies":[{"person":2,"recipe":1,"enabled":true}]},
                "personality":{"social_urgency_per_isolation":0,"people":[{"person":2,"sociability":1000,"diligence":diligence}]}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let preview = host.preview_autonomous_work(&[], 1).unwrap();
            if diligence == 0 { assert!(preview.is_empty()); } else { assert_eq!(preview[0].person, 2); }
            let started = host.start_autonomous_work(&[], 1).unwrap();
            if diligence == 0 { assert!(started.is_empty()); } else { assert_eq!(started, vec![(2, true)]); }
            let state = host.snapshot();
            let saved = serde_json::to_string(&state).unwrap();
            assert_eq!(CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap().snapshot(), state);
            serde_json::to_value(state).unwrap()
        })
    }
    for diligence in [0, 1000] {
        assert_eq!(run(1, diligence), run(6, diligence));
    }
}

#[test]
fn personal_aspirations_review_actual_goal_progress_and_roll_back_overflow() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture();
            initial.people[1].region = Some(1); initial.people[1].willing_to_work = true;
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock {region: 1, good: 1}).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 4, freshness: Default::default(), expires_at: None }]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"autowork":{"next_id":2,"policies":[]},
                "goals":{"retry_interval":1,"people":[]},
                "dreams":{"people":[{"person":2,"recipe":1,"priority":3,"batch":1,"review_interval":1}]}
            })).unwrap();
            let mut failing = snapshot.clone();
            failing.dreams.as_mut().unwrap().people[0].review_interval = u64::MAX;
            let mut failing = CoreHost::begin(failing, &[(1, 1)]).unwrap();
            failing.progress(1000).unwrap();
            let before = failing.snapshot();
            assert!(failing.settle().is_err());
            assert_eq!(failing.snapshot(), before);
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.progress(1000).unwrap(); host.settle().unwrap();
            assert_eq!(host.snapshot().goals.as_ref().unwrap().people[0].target, 1);
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::begin(serde_json::from_str(&saved).unwrap(), &[]).unwrap();
            host = CoreHost::begin(host.snapshot(), &[]).unwrap();
            assert_eq!(host.start_autonomous_work(&[], 1).unwrap(), vec![(2, true)]);
            assert_eq!(restored.start_autonomous_work(&[], 1).unwrap(), vec![(2, true)]);
            host.progress(1000).unwrap(); host.settle().unwrap();
            restored.progress(1000).unwrap(); restored.settle().unwrap();
            let state = host.snapshot(); assert_eq!(state, restored.snapshot());
            let goal = &state.goals.as_ref().unwrap().people[0];
            assert_eq!((goal.progress, goal.target), (1, 2));
            serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn aspirations_learn_from_witnessed_early_work_and_survive_save() {
    fn run(workers: usize, nearby: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut initial = fixture(); initial.people[1].region = Some(1);
            let mut requester = initial.people[0].clone(); requester.id = 3; initial.people.push(requester);
            initial.travel = None; initial.nutrition = None; initial.pending_food.clear();
            let stock = initial.physical.custody.containers.iter_mut().find(|row| row.place == Place::Stock { region: 1, good: 1 }).unwrap();
            *stock = Container::new(stock.place, 10, vec![Lot { batch: None, item: None, good: 1, quantity: 2, freshness: Default::default(), expires_at: None }]).unwrap();
            let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
                "core":initial,"autowork":{"next_id":2,"policies":[],"requests":{
                    "next_id":2,"memory_limit":4,"preferences":[{"person":2,"effort":0,"help_value":1,"affinity_weight":0,"trust_weight":0}],
                    "pending":[{"id":1,"requester":3,"worker":2,"region":1,"recipe":1,"created_at":0,"expires":4}]}},
                "goals":{"retry_interval":1,"people":[]},
                "dreams":{"people":[],"learning":[{"person":3,"max_aspirations":2,"priority":2,"batch":1,"review_interval":1}]}
            })).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            assert_eq!(host.respond_to_work_requests(&[], 2).unwrap().events.len(), 1);
            if !nearby {
                // The requester can leave before completion, so the completion is not personally witnessed.
                let mut state = host.snapshot(); state.core.people[2].region = Some(2);
                host = CoreHost::resume(state).unwrap();
            }
            host.progress(500).unwrap();
            assert_eq!(host.publish_early_work().unwrap().unwrap().finished, vec![2]);
            assert_eq!(host.snapshot().dreams.as_ref().unwrap().people.len(), usize::from(nearby));
            let saved = serde_json::to_string(&host.snapshot()).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            host.progress(500).unwrap(); restored.progress(500).unwrap();
            host.settle().unwrap(); restored.settle().unwrap();
            let state = host.snapshot(); assert_eq!(state, restored.snapshot());
            assert_eq!(state.goals.as_ref().unwrap().people.len(), usize::from(nearby));
            serde_json::to_value(state).unwrap()
        })
    }
    for nearby in [false, true] {
        assert_eq!(run(1, nearby), run(6, nearby));
    }
}

#[test]
#[ignore = "manual personal aspiration review scaling benchmark"]
fn core_host_aspirations_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let existing = std::env::var_os("LEGACY_ASPIRATION_REVIEW").is_some();
    let mut initial = fixture();
    let person = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut row = person.clone();
            row.id = id;
            row
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    let aspirations: Vec<_> = (2..=count).map(|person| serde_json::json!({"person":person,"recipe":1,"priority":1,"batch":1,"review_interval":1})).collect();
    let goals: Vec<_> = if existing {
        (2..=count).map(|person| serde_json::json!({"person":person,"recipe":1,"priority":1,"target":1,"progress":1})).collect()
    } else {
        vec![]
    };
    let snapshot: CoreHostSnapshot = serde_json::from_value(serde_json::json!({
        "core":initial,"autowork":{"next_id":2,"policies":[]},
        "goals":{"retry_interval":1,"people":goals},"dreams":{"people":aspirations}
    }))
    .unwrap();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            host.progress(1000).unwrap();
            let start = std::time::Instant::now();
            host.settle().unwrap();
            let elapsed = start.elapsed();
            let state = host.snapshot();
            assert!(
                state
                    .goals
                    .as_ref()
                    .unwrap()
                    .people
                    .iter()
                    .all(|goal| goal.target == if existing { 2 } else { 1 })
            );
            assert_eq!(
                state.goals.as_ref().unwrap().people.len(),
                (count - 1) as usize
            );
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&state).unwrap().hash(&mut hash);
            println!(
                "workers={workers} aspirations={} elapsed={:.6} fingerprint={:016x}",
                count - 1,
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

fn shared_interval_fixture(pressure: bool) -> CoreHostSnapshot {
    let mut core = fixture();
    core.people[1].region = Some(1);
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    serde_json::from_value(serde_json::json!({
        "core":core,
        "sites":{"facilities":{"next_id":2,"sites":[{"id":1,"region":1,"kind":"mill","capacity":2}],
            "requirements":[{"recipe":1,"kind":"mill","slots":2}],"bindings":[{"job":1,"site":1,"slots":2}]}},
        "shared_work":{"owner":{"rules":[{"recipe":1,"max_helpers":1}],"preferences":[
            {"person":2,"lead":1,"recipe":1,"willing":!pressure,"fear_at_least":if pressure {Some(1)} else {None}}]}},
        "opinions":{"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
            "records":[{"observer":2,"target":1,"trust":0,"fear":if pressure {2} else {0},"obligation":0,"affinity":0}]}
    })).unwrap()
}

fn two_helpers_fixture() -> CoreHostSnapshot {
    let mut initial = shared_interval_fixture(false);
    let mut third = initial.core.people[1].clone();
    third.id = 3;
    initial.core.people.push(third);
    initial.core.physical.recipes[0].ticks = 4;
    initial.core.physical.work[0].job.remaining = 4;
    let sites = &mut initial.sites.as_mut().unwrap().facilities;
    sites.sites[0].capacity = 3;
    sites.requirements[0].slots = 3;
    sites.bindings[0].slots = 3;
    let shared = &mut initial.shared_work.as_mut().unwrap().owner;
    shared.rules[0].max_helpers = 2;
    let mut preference = shared.preferences[0].clone();
    preference.person = 3;
    shared.preferences.push(preference);
    initial
}

#[test]
fn fatal_starvation_withdraws_only_the_dead_helper_atomically() {
    fn run(workers: usize) -> CoreHostSnapshot {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = two_helpers_fixture();
                snapshot.core.rules.hunger_rate = Some(game_economy_person::HungerRate {
                    units: 0,
                    per_millis: 1000,
                });
                snapshot.core.rules.starvation_rate = Some(game_economy_person::StarvationRate {
                    units: 2,
                    per_millis: 1000,
                });
                snapshot.core.people[1].health = 1;
                snapshot.core.people[1].hunger = snapshot.core.rules.starvation_threshold;
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2, 3]);
                assert_eq!(host.progress(1000).unwrap(), 500);
                let result = host.snapshot();
                assert_eq!(result.core.people[1].health, 0);
                assert_eq!(
                    result.core.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 2)]
                );
                let shared = result.shared_work.as_ref().unwrap();
                assert_eq!(shared.sessions.len(), 1);
                assert_eq!(shared.sessions[0].event.person, 3);
                assert_eq!(shared.records.len(), 1);
                assert_eq!(shared.records[0].event.person, 2);
                assert!(shared.records[0].event.interrupted);
                let json = serde_json::to_string(&result).unwrap();
                assert_eq!(
                    CoreHost::resume(serde_json::from_str(&json).unwrap())
                        .unwrap()
                        .snapshot(),
                    result
                );
                result
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn fatal_starvation_of_a_lead_releases_their_helpers() {
    let mut snapshot = two_helpers_fixture();
    snapshot.core.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    snapshot.core.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 2,
        per_millis: 1000,
    });
    snapshot.core.people[0].health = 1;
    snapshot.core.people[0].hunger = snapshot.core.rules.starvation_threshold;
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2, 3]);
    assert_eq!(host.progress(1000).unwrap(), 500);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.core.people[0].health, 0);
    assert!(
        snapshot
            .core
            .physical
            .work_interval
            .as_ref()
            .unwrap()
            .rates
            .is_empty()
    );
    let shared = snapshot.shared_work.as_ref().unwrap();
    assert!(shared.sessions.is_empty());
    assert_eq!(shared.records.len(), 2);
    assert!(shared.records.iter().all(|record| record.event.interrupted));
    assert_eq!(
        CoreHost::resume(snapshot.clone()).unwrap().snapshot(),
        snapshot
    );
}

#[test]
fn shared_work_records_elapsed_progress_across_multiple_rate_periods() {
    let mut snapshot = two_helpers_fixture();
    snapshot.core.physical.work_rate_period_millis = Some(250);
    snapshot.core.physical.recipes[0].ticks = 20;
    snapshot.core.physical.work[0].job.remaining = 20;
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2, 3]);
    assert_eq!(host.progress(1000).unwrap(), 1000);
    host.settle().unwrap();
    let state = host.snapshot();
    let events = &state.shared_work.as_ref().unwrap().owner.events;
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.offered == 1 && event.progress == 4)
    );
    CoreHost::begin(state, &[(1, 1)]).unwrap();
}

#[test]
fn completion_wins_a_tie_with_a_helpers_fatal_starvation() {
    let mut snapshot = shared_interval_fixture(false);
    snapshot.core.rules.hunger_rate = Some(game_economy_person::HungerRate {
        units: 0,
        per_millis: 1000,
    });
    snapshot.core.rules.starvation_rate = Some(game_economy_person::StarvationRate {
        units: 2,
        per_millis: 1000,
    });
    snapshot.core.people[1].health = 1;
    snapshot.core.people[1].hunger = snapshot.core.rules.starvation_threshold;
    let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
    assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2]);
    assert_eq!(host.progress(1000).unwrap(), 500);
    let snapshot = host.snapshot();
    assert_eq!(snapshot.core.people[1].health, 0);
    assert_eq!(snapshot.core.physical.work[0].job.remaining, 0);
    let mut restored = CoreHost::resume(snapshot).unwrap();
    assert_eq!(
        restored.publish_early_work().unwrap().unwrap().finished,
        vec![1]
    );
    assert!(restored.snapshot().shared_work.unwrap().sessions.is_empty());
}

#[test]
fn helpers_contribute_actual_fractional_time_and_resume_deterministically() {
    fn run(workers: usize, pressure: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host =
                    CoreHost::begin(shared_interval_fixture(pressure), &[(1, 1)]).unwrap();
                assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2]);
                assert_eq!(host.next_deadline(None).unwrap().after_millis, 500);
                host.progress(250).unwrap();
                let saved = serde_json::to_string(&host.snapshot()).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert!(
                    host.start_chosen_work(&[(
                        Start {
                            id: 2,
                            worker: 2,
                            region: 1,
                            recipe: 1,
                            units: 1
                        },
                        1
                    )])
                    .is_err()
                );
                host.progress(250).unwrap();
                restored.progress(250).unwrap();
                assert_eq!(
                    host.publish_early_work().unwrap().unwrap().finished,
                    vec![1]
                );
                restored.publish_early_work().unwrap();
                let state = host.snapshot();
                assert_eq!(state, restored.snapshot());
                let owner = state.shared_work.as_ref().unwrap();
                assert!(owner.sessions.is_empty());
                assert_eq!(owner.owner.events.len(), 1);
                assert_eq!(
                    (
                        owner.owner.events[0].person,
                        owner.owner.events[0].job,
                        owner.owner.events[0].finished
                    ),
                    (2, 1, true)
                );
                serde_json::to_value(state).unwrap()
            })
    }
    for pressure in [false, true] {
        assert_eq!(run(1, pressure), run(6, pressure));
    }
}

#[test]
fn individual_helpers_can_withdraw_without_stopping_others() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::begin(two_helpers_fixture(), &[(1, 1)]).unwrap();
                assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2, 3]);
                host.progress(100).unwrap();
                let before = host.snapshot();
                assert!(host.withdraw_shared_helpers(&[2, 4]).is_err());
                assert_eq!(host.snapshot(), before);
                host.withdraw_shared_helpers(&[2]).unwrap();
                let state = host.snapshot();
                assert_eq!(
                    state.core.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 2)]
                );
                let shared = state.shared_work.as_ref().unwrap();
                assert_eq!(shared.sessions.len(), 1);
                assert_eq!(
                    (
                        shared.sessions[0].event.person,
                        shared.sessions[0].elapsed_millis
                    ),
                    (3, 100)
                );
                assert_eq!(
                    (
                        shared.records[0].event.person,
                        shared.records[0].elapsed_millis,
                        shared.records[0].event.interrupted
                    ),
                    (2, 100, true)
                );
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                host.progress(900).unwrap();
                restored.progress(900).unwrap();
                host.settle().unwrap();
                restored.settle().unwrap();
                let settled = host.snapshot();
                assert_eq!(settled, restored.snapshot());
                let records = &settled.shared_work.as_ref().unwrap().records;
                assert!(records.iter().any(|row| row.event.person == 2
                    && row.event.interrupted
                    && row.elapsed_millis == 100));
                assert!(
                    records
                        .iter()
                        .any(|row| row.event.person == 3 && row.elapsed_millis == 1000)
                );
                serde_json::to_value(settled).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn one_resting_helper_does_not_release_a_hungry_coworker() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = two_helpers_fixture();
                initial.fatigue = Some(timed_fatigue());
                let mut host = CoreHost::begin(initial, &[(1, 1)]).unwrap();
                assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2, 3]);
                host.progress(100).unwrap();
                let mut state = host.snapshot();
                state.core.people[1].controlled = true;
                state.core.people[2].hunger = state.core.rules.max_work_hunger + 1;
                host = CoreHost::resume(state).unwrap();
                host.set_controlled_rest(2, true).unwrap();
                host.progress(100).unwrap();
                let state = host.snapshot();
                let shared = state.shared_work.as_ref().unwrap();
                assert_eq!(shared.sessions.len(), 1);
                assert_eq!(
                    (
                        shared.sessions[0].event.person,
                        shared.sessions[0].elapsed_millis
                    ),
                    (3, 200)
                );
                assert_eq!(
                    (
                        shared.records[0].event.person,
                        shared.records[0].elapsed_millis
                    ),
                    (2, 100)
                );
                assert_eq!(
                    state.core.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 2)]
                );
                assert_eq!(CoreHost::resume(state.clone()).unwrap().snapshot(), state);
                serde_json::to_value(state).unwrap()
            })
    }
    assert_eq!(run(1), run(4));
}

#[test]
fn personal_assistance_competes_with_idleness_and_uses_only_free_crew_slots() {
    fn run(workers: usize, bias: i64) -> serde_json::Value {
        use game_economy::core_interval::{CoreChoiceOutcome, CoreRunEvent};
        use game_personal_choice::{Person, Preference};
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut initial = two_helpers_fixture();
                initial.core.rules.max_work_hunger = 3;
                initial.core.people[2].hunger = 10;
                let mut fourth = initial.core.people[2].clone();
                fourth.id = 4;
                initial.core.people.push(fourth);
                let preferences = &mut initial.shared_work.as_mut().unwrap().owner.preferences;
                let mut fourth = preferences[1].clone();
                fourth.person = 4;
                preferences.push(fourth);
                let profile = |id, bias| Person {
                    id,
                    idle: 0,
                    act_on_tie: false,
                    preferences: vec![Preference {
                        domain: 26,
                        enabled: true,
                        bias,
                        weight: 1000,
                    }],
                    actions: Vec::new(),
                };
                let mut host = CoreHost::begin(initial, &[(1, 1)]).unwrap();
                host.enable_schedule(1000, 1).unwrap();
                host.enable_personal_choices(vec![profile(3, bias), profile(4, bias)])
                    .unwrap();
                let run = host.advance_continuous(500, &[]).unwrap();
                assert_eq!(run.failure, None);
                let outcomes: Vec<_> = run
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => Some(rows.iter()),
                        _ => None,
                    })
                    .flatten()
                    .map(|row| (row.actor, row.outcome))
                    .collect();
                let state = host.snapshot();
                let sessions = &state.shared_work.as_ref().unwrap().sessions;
                let crew: Vec<_> = run
                    .events
                    .iter()
                    .filter_map(|row| match row {
                        CoreRunEvent::CrewStarts { at_millis, crew } => {
                            assert_eq!(*at_millis, 0);
                            Some(crew.as_slice())
                        }
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert_eq!(crew.len(), sessions.len());
                assert!(
                    crew.iter()
                        .zip(sessions)
                        .all(|(receipt, session)| receipt.helper == session.event.person
                            && receipt.lead == 1
                            && receipt.job == 1)
                );
                assert_eq!(sessions[0].event.person, 2);
                assert!(
                    sessions
                        .iter()
                        .all(|session| session.elapsed_millis == 500 && session.base_rate == 1)
                );
                let rate = state.core.physical.work_interval.as_ref().unwrap().rates[0].1;
                if bias > 0 {
                    assert_eq!(sessions.len(), 2);
                    assert_eq!(rate, 3);
                    assert!(
                        outcomes.contains(&(sessions[1].event.person, CoreChoiceOutcome::Accepted))
                    );
                    let denied = if sessions[1].event.person == 3 { 4 } else { 3 };
                    assert!(outcomes.contains(&(denied, CoreChoiceOutcome::Denied)));
                } else {
                    assert_eq!(sessions.len(), 1);
                    assert_eq!(rate, 2);
                    assert!(outcomes.contains(&(3, CoreChoiceOutcome::NoLocalAction)));
                    assert!(outcomes.contains(&(4, CoreChoiceOutcome::NoLocalAction)));
                }
                let saved = serde_json::to_value(state).unwrap();
                let restored =
                    CoreHost::resume(serde_json::from_value(saved.clone()).unwrap()).unwrap();
                assert_eq!(serde_json::to_value(restored.snapshot()).unwrap(), saved);
                saved
            })
    }
    for bias in [-10, 10] {
        assert_eq!(run(1, bias), run(6, bias));
    }
}

#[test]
fn scheduled_helpers_are_reconsidered_and_do_not_carry_extra_rate_across_boundaries() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut snapshot = shared_interval_fixture(false);
        snapshot.core.physical.recipes[0].ticks = 4;
        snapshot.core.physical.work[0].job.remaining = 4;
        let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
        host.enable_schedule(1000, 1).unwrap();
        let result = host.advance_continuous(1000, &[]).unwrap(); assert_eq!(result.failure, None);
        assert!(result.events.iter().any(|event| matches!(event, game_economy::core_interval::CoreRunEvent::Assists(people) if people == &[2])));
        let state = host.snapshot();
        assert_eq!(state.core.physical.work[0].job.remaining, 2);
        let sessions = &state.shared_work.as_ref().unwrap().sessions;
        assert_eq!(sessions.len(), 1);
        assert_eq!((sessions[0].base_rate, sessions[0].elapsed_millis), (1, 0));
        assert_eq!(state.core.physical.work_interval.as_ref().unwrap().rates, vec![(1,2)]);
        serde_json::to_value(state).unwrap()
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn helpers_accumulate_real_fatigue_and_skill_from_their_own_effort() {
    fn run(workers: usize, practice: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut snapshot = shared_interval_fixture(false);
            snapshot.fatigue = Some(timed_fatigue());
            snapshot.skills = Some(serde_json::from_value(serde_json::json!({"owner":{"rules":[{"recipe":1,"completions_per_level":1,"max_level":5,"work_per_level":1,"practice_each_tick":practice}]}})).unwrap());
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            assert_eq!(host.assist_work_autonomously(&[]).unwrap(), vec![2]);
            host.progress(500).unwrap();
            assert_eq!(host.snapshot().activity.iter().find(|row| row.id == 2).unwrap().work_millis, 500);
            host.publish_early_work().unwrap(); host.progress(500).unwrap(); host.settle().unwrap();
            let state = host.snapshot();
            assert_eq!(state.shared_work.as_ref().unwrap().records[0].elapsed_millis, 500);
            let records = &state.skills.as_ref().unwrap().owner.records;
            assert!(records.iter().any(|row| row.person == 1 && row.completions == 1));
            assert!(records.iter().any(|row| row.person == 2 && row.completions == 1));
            let helper = state.fatigue.as_ref().unwrap().fatigue.people.iter().find(|row| row.id == 2).unwrap();
            assert_eq!(helper.fatigue, 2);
            serde_json::to_value(state).unwrap()
        })
    }
    for practice in [false, true] {
        assert_eq!(run(1, practice), run(6, practice));
    }
}

#[test]
#[ignore = "manual shared-work selection scaling benchmark"]
fn core_host_shared_work_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let succession = std::env::var_os("LEGACY_SHARED_SUCCESSION").is_some();
    let concentrated = std::env::var_os("LEGACY_SHARED_CONTEST").is_some();
    assert!(count >= 4 && count.is_multiple_of(2));
    let jobs = if concentrated { 1 } else { count / 2 };
    let mut initial = fixture();
    let template = initial.people[0].clone();
    initial.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    initial.travel = None;
    initial.nutrition = None;
    initial.pending_food.clear();
    initial.physical.recipes[0].ticks = 4;
    initial.physical.work[0].job.remaining = 4;
    if jobs > 1 {
        let input = initial
            .physical
            .custody
            .containers
            .iter_mut()
            .find(|row| row.place == Place::Stock { region: 1, good: 1 })
            .unwrap();
        *input = Container::new(
            input.place,
            jobs * 2,
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: (jobs - 1) * 2,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap();
        let mut runtime = Runtime::compile(initial.physical.clone()).unwrap();
        let starts: Vec<_> = (2..=jobs)
            .map(|id| Start {
                id,
                worker: id,
                region: 1,
                recipe: 1,
                units: 1,
            })
            .collect();
        assert!(
            runtime
                .start(&starts, initial.seed)
                .unwrap()
                .iter()
                .all(|row| row.1)
        );
        initial.physical = runtime.snapshot();
    }
    let rates: Vec<_> = (1..=jobs).map(|id| (id, 1)).collect();
    let slots = if concentrated { 9 } else { 2 };
    let facilities = game_economy_work::sites::Facilities {
        next_id: jobs + 1,
        sites: (1..=jobs)
            .map(|id| game_economy_work::sites::Site {
                id,
                region: 1,
                kind: "mill".into(),
                capacity: slots,
            })
            .collect(),
        requirements: vec![game_economy_work::sites::Requirement {
            recipe: 1,
            kind: "mill".into(),
            slots,
        }],
        bindings: (1..=jobs)
            .map(|job| game_economy_work::sites::Binding {
                job,
                site: job,
                slots,
            })
            .collect(),
    };
    let preferences = (jobs + 1..=count)
        .map(|person| game_economy_work::shared::Preference {
            person,
            lead: if concentrated { 1 } else { person - jobs },
            recipe: 1,
            willing: true,
            fear_at_least: None,
            obligation_at_least: None,
            disregard_claims: false,
        })
        .collect();
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core":initial})).unwrap();
    let mut snapshot = snapshot;
    snapshot.sites = Some(game_economy::core_interval::CoreSites {
        facilities,
        maintenance: None,
    });
    snapshot.shared_work = Some(game_economy::core_interval::CoreSharedWork {
        owner: game_economy_work::shared::SharedWork {
            discovery: vec![],
            rules: vec![game_economy_work::shared::CrewRule {
                recipe: 1,
                max_helpers: if concentrated { 8 } else { 1 },
            }],
            preferences,
            events: vec![],
            succession: succession.then(|| game_economy_work::succession::Succession {
                retention_millis: None,
                vacancies: Vec::new(),
                retention: 3,
                engagements: vec![],
                preferences: (jobs + 1..=count)
                    .map(|person| game_economy_work::succession::Preference {
                        person,
                        job: if concentrated { 1 } else { person - jobs },
                        willing: true,
                        fear_at_least: None,
                        obligation_at_least: None,
                        disregard_claims: false,
                    })
                    .collect(),
            }),
        },
        sessions: vec![],
        records: vec![],
    });
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut host=CoreHost::begin(snapshot, &rates).unwrap();
        if succession { let suspensions: Vec<_> = (1..=jobs).map(|id|(id,id)).collect(); host.suspend_shared_work(&suspensions).unwrap(); }
        let start=std::time::Instant::now();
        let selected = if succession { host.take_over_work_autonomously(&[],1).unwrap().len() } else { host.assist_work_autonomously(&[]).unwrap().len() };
        let elapsed=start.elapsed();
        assert_eq!(selected, if concentrated {if succession {1} else {8}} else {jobs as usize});
        let mut hash=std::collections::hash_map::DefaultHasher::new(); serde_json::to_vec(&host.snapshot()).unwrap().hash(&mut hash);
        println!("workers={workers} candidates={} helpers={} concentrated={concentrated} succession={succession} elapsed={:.6} fingerprint={:016x}",count-jobs,selected,elapsed.as_secs_f64(),hash.finish());
    });
}

#[test]
fn helpers_respect_personal_pressure_and_reserved_site_capacity() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut unwilling = shared_interval_fixture(true);
                unwilling.opinions.as_mut().unwrap().records[0].fear = 0;
                let mut unwilling = CoreHost::begin(unwilling, &[(1, 1)]).unwrap();
                assert!(unwilling.assist_work_autonomously(&[]).unwrap().is_empty());
                let mut cramped = shared_interval_fixture(false);
                cramped.sites.as_mut().unwrap().facilities.sites[0].capacity = 1;
                cramped.sites.as_mut().unwrap().facilities.requirements[0].slots = 1;
                cramped.sites.as_mut().unwrap().facilities.bindings[0].slots = 1;
                let mut cramped = CoreHost::begin(cramped, &[(1, 1)]).unwrap();
                assert!(cramped.assist_work_autonomously(&[]).unwrap().is_empty());
                let mut host = CoreHost::begin(shared_interval_fixture(false), &[(1, 1)]).unwrap();
                host.assist_work_autonomously(&[]).unwrap();
                host.progress(250).unwrap();
                host.release_shared_helpers().unwrap();
                let state = host.snapshot();
                assert!(state.shared_work.as_ref().unwrap().sessions.is_empty());
                assert_eq!(
                    state.shared_work.as_ref().unwrap().records[0].elapsed_millis,
                    250
                );
                assert_eq!(
                    state.core.physical.work_interval.as_ref().unwrap().rates,
                    vec![(1, 1)]
                );
                assert_eq!(CoreHost::resume(state.clone()).unwrap().snapshot(), state);
                serde_json::to_value(state).unwrap()
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn suspended_work_keeps_its_reserved_inputs_and_an_individual_can_take_over() {
    fn run(workers: usize, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut snapshot = shared_interval_fixture(false);
            snapshot.core.physical.recipes[0].ticks = 2;
            snapshot.core.physical.work[0].job.remaining = 2;
            let owner = &mut snapshot.shared_work.as_mut().unwrap().owner;
            owner.preferences.clear();
            owner.succession = Some(serde_json::from_value(serde_json::json!({"retention":3,"preferences":[
                {"person":2,"job":1,"willing":!pressured,"fear_at_least":if pressured {Some(1)} else {None}}]})).unwrap());
            if pressured { snapshot.opinions.as_mut().unwrap().records[0].fear = 2; }
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            host.progress(250).unwrap();
            let before = host.snapshot();
            assert!(host.suspend_shared_work(&[(1,2)]).is_err());
            assert_eq!(host.snapshot(), before);
            let custody = host.snapshot().core.physical.custody;
            host.suspend_shared_work(&[(1,1)]).unwrap();
            let suspended = host.snapshot();
            assert!(matches!(suspended.core.physical.work[0].phase, game_lot_runtime::Phase::Suspended {until:4}));
            assert_eq!(suspended.core.physical.custody,custody);
            assert_eq!(suspended.sites.as_ref().unwrap().facilities.bindings.len(),1);
            let saved = serde_json::to_string(&suspended).unwrap();
            let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
            let expected = vec![game_lot_runtime::Adoption {job:1,previous_worker:1,worker:2}];
            assert_eq!(host.take_over_work_autonomously(&[],1).unwrap(),expected);
            assert_eq!(restored.take_over_work_autonomously(&[],1).unwrap(),expected);
            assert_eq!(host.snapshot(),restored.snapshot());
            host.progress(750).unwrap(); restored.progress(750).unwrap(); host.settle().unwrap(); restored.settle().unwrap();
            let state=host.snapshot(); assert_eq!(state,restored.snapshot());
            assert_eq!(state.core.physical.work[0].job.worker,2);
            assert_eq!(state.core.physical.work[0].job.remaining,1);
            let mut host=CoreHost::begin(state, &[(1,1)]).unwrap();
            host.progress(1000).unwrap(); host.settle().unwrap();
            let finished=host.snapshot();
            assert_eq!(finished.core.physical.work[0].phase, game_lot_runtime::Phase::Waiting);
            let mut host=CoreHost::begin(finished,&[]).unwrap(); host.progress(1000).unwrap(); host.settle().unwrap();
            let done=host.snapshot();
            assert!(done.shared_work.as_ref().unwrap().owner.succession.as_ref().unwrap().engagements.is_empty());
            assert_eq!(done.core.physical.custody.containers.iter().find(|row| row.place == Place::Stock {region:1,good:2}).unwrap().used,1);
            serde_json::to_value(done).unwrap()
        })
    }
    for pressured in [false, true] {
        assert_eq!(run(1, pressured), run(6, pressured));
    }
}

#[test]
fn deceased_leads_reserved_work_can_be_adopted_or_expire_and_return_inputs() {
    fn run(workers: usize, adopt: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut snapshot = shared_interval_fixture(false);
            snapshot.core.people[0].health = 1;
            snapshot.core.physical.recipes[0].ticks = 3; snapshot.core.physical.work[0].job.remaining = 3;
            let shared = &mut snapshot.shared_work.as_mut().unwrap().owner;
            shared.preferences.clear();
            shared.succession = Some(serde_json::from_value(serde_json::json!({"retention":1,"preferences":[{"person":2,"job":1,"willing":true}]})).unwrap());
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();
            host.progress(1000).unwrap(); let events=host.settle().unwrap();
            assert_eq!(events.suspended,vec![1]);
            let state=host.snapshot();
            assert!(matches!(state.core.physical.work[0].phase, game_lot_runtime::Phase::Suspended {until:3}));
            assert_eq!(state.sites.as_ref().unwrap().facilities.bindings.len(),1);
            let mut host=CoreHost::begin(state,&[]).unwrap();
            if adopt {
                let rows=host.take_over_work_autonomously(&[],1).unwrap(); assert_eq!(rows.len(),1); assert_eq!(rows[0].worker,2);
                assert_eq!(host.snapshot().core.physical.work[0].job.remaining,2);
                let saved=serde_json::to_string(&host.snapshot()).unwrap();
                assert_eq!(CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap().snapshot(),host.snapshot());
                return serde_json::to_value(host.snapshot()).unwrap();
            }
            host.progress(1000).unwrap(); host.settle().unwrap();
            let mut host=CoreHost::begin(host.snapshot(),&[]).unwrap();
            host.progress(1000).unwrap(); host.settle().unwrap();
            let state=host.snapshot();
            assert!(state.sites.as_ref().unwrap().facilities.bindings.is_empty());
            assert_eq!(state.core.physical.custody.containers.iter().find(|row| row.place == Place::Stock {region:1,good:1}).unwrap().used,2);
            serde_json::to_value(state).unwrap()
        })
    }
    for adopt in [false, true] {
        assert_eq!(run(1, adopt), run(6, adopt));
    }
}

#[test]
fn competing_successors_are_selected_once_and_reconsider_their_own_choice() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = shared_interval_fixture(false);
                let mut third = snapshot.core.people[1].clone();
                third.id = 3;
                snapshot.core.people.push(third);
                snapshot.core.physical.recipes[0].ticks = 3;
                snapshot.core.physical.work[0].job.remaining = 3;
                let shared = &mut snapshot.shared_work.as_mut().unwrap().owner;
                shared.preferences.clear();
                shared.succession = Some(
                    serde_json::from_value(serde_json::json!({"retention":2,"preferences":[
            {"person":2,"job":1,"willing":true},{"person":3,"job":1,"willing":true}]}))
                    .unwrap(),
                );
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                host.progress(250).unwrap();
                host.suspend_shared_work(&[(1, 1)]).unwrap();
                let selected = host.take_over_work_autonomously(&[], 1).unwrap();
                assert_eq!(selected.len(), 1);
                assert!(host.take_over_work_autonomously(&[], 1).unwrap().is_empty());
                let mut state = host.snapshot();
                let selected_person = selected[0].worker;
                state
                    .shared_work
                    .as_mut()
                    .unwrap()
                    .owner
                    .succession
                    .as_mut()
                    .unwrap()
                    .preferences
                    .iter_mut()
                    .find(|p| p.person == selected_person)
                    .unwrap()
                    .willing = false;
                let mut host = CoreHost::resume(state).unwrap();
                host.enable_schedule(500, 1).unwrap();
                let result = host.advance_scheduled(0, &[]).unwrap();
                assert_eq!(result.failure, None);
                let state = host.snapshot();
                assert_ne!(state.core.physical.work[0].job.worker, selected_person);
                assert_eq!(
                    state.core.physical.work[0].phase,
                    game_lot_runtime::Phase::Working
                );
                serde_json::to_value(state).unwrap()
            })
    };
    assert_eq!(run(1), run(6));
}

fn personal_exchange_fixture(stocked: bool, pressured: bool) -> CoreHostSnapshot {
    let mut core = fixture();
    core.people[1].region = Some(2);
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    let mut a = core.people[0].clone();
    a.id = 3;
    let mut b = a.clone();
    b.id = 4;
    core.people.extend([a, b]);
    core.physical.custody.containers.push(
        Container::new(
            Place::Person(3),
            10,
            if stocked {
                vec![Lot {
                    batch: None,
                    item: None,
                    good: 1,
                    quantity: 2,
                    freshness: Default::default(),
                    expires_at: None,
                }]
            } else {
                vec![]
            },
        )
        .unwrap(),
    );
    core.physical.custody.containers.push(
        Container::new(
            Place::Person(4),
            10,
            vec![Lot {
                batch: None,
                item: None,
                good: 2,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            }],
        )
        .unwrap(),
    );
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    serde_json::from_value(serde_json::json!({"core":core,
        "market":{"next_id":1,"policies":[{"person":4,"enabled":true,"min_gain":1,
            "values":[{"good":1,"value":if pressured {1} else {10}},{"good":2,"value":if pressured {5} else {1}}]}]},
        "opinions":{"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},
            "records":[{"observer":4,"target":3,"trust":0,"fear":if pressured {5} else {0},"obligation":0,"affinity":0}]}
    })).unwrap()
}

#[test]
fn personal_exchange_uses_real_atomic_custody_and_allows_unfunded_offers() {
    fn run(workers: usize, stocked: bool, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host =
                    CoreHost::begin(personal_exchange_fixture(stocked, pressured), &[(1, 1)])
                        .unwrap();
                let proposal = game_market::Proposal {
                    proposer: 3,
                    recipient: 4,
                    give: vec![Amount {
                        good: 1,
                        quantity: 2,
                    }],
                    receive: vec![Amount {
                        good: 2,
                        quantity: 1,
                    }],
                };
                assert_eq!(
                    host.propose_personal_exchanges(&[proposal]).unwrap(),
                    vec![1]
                );
                let before = host.snapshot();
                let saved = serde_json::to_string(&before).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                let result = host.respond_to_personal_exchanges(&[]).unwrap();
                assert_eq!(result, restored.respond_to_personal_exchanges(&[]).unwrap());
                let state = host.snapshot();
                assert_eq!(state, restored.snapshot());
                assert_eq!(result.offers, if stocked { vec![1] } else { vec![] });
                assert_eq!(
                    state.market.as_ref().unwrap().offers.len(),
                    usize::from(!stocked)
                );
                let a = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(3))
                    .unwrap();
                let b = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(4))
                    .unwrap();
                assert_eq!((a.used, b.used), if stocked { (1, 2) } else { (0, 1) });
                if !stocked {
                    assert_eq!(state.core.physical.custody, before.core.physical.custody);
                }
                serde_json::to_value(state).unwrap()
            })
    }
    for (stocked, pressured) in [(true, false), (false, false), (true, true)] {
        assert_eq!(run(1, stocked, pressured), run(6, stocked, pressured));
    }
}

#[test]
fn personal_exchange_rejects_invalid_offers_without_mutation() {
    let mut host = CoreHost::begin(personal_exchange_fixture(true, false), &[(1, 1)]).unwrap();
    let before = host.snapshot();
    let invalid = game_market::Proposal {
        proposer: 3,
        recipient: 4,
        give: vec![Amount {
            good: 1,
            quantity: 0,
        }],
        receive: vec![],
    };
    assert!(host.propose_personal_exchanges(&[invalid]).is_err());
    assert_eq!(host.snapshot(), before);
    let offer = game_market::Proposal {
        proposer: 3,
        recipient: 4,
        give: vec![Amount {
            good: 1,
            quantity: 100,
        }],
        receive: vec![Amount {
            good: 2,
            quantity: 1,
        }],
    };
    assert_eq!(host.propose_personal_exchanges(&[offer]).unwrap(), vec![1]);
    let before = host.snapshot();
    assert!(
        host.decline_personal_exchanges(&[game_market::Decision {
            id: 1,
            actor: 4,
            outcome: game_market::Outcome::Accepted
        }])
        .is_err()
    );
    assert_eq!(host.snapshot(), before);
    host.decline_personal_exchanges(&[game_market::Decision {
        id: 1,
        actor: 3,
        outcome: game_market::Outcome::Withdrawn,
    }])
    .unwrap();
    assert!(host.snapshot().market.as_ref().unwrap().offers.is_empty());
    assert_eq!(
        host.snapshot().core.physical.custody,
        before.core.physical.custody
    );
}

#[test]
fn scheduled_personal_exchange_emerges_from_separate_choices() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut snapshot=personal_exchange_fixture(true,false);
        snapshot.market.as_mut().unwrap().policies.push(serde_json::from_value(serde_json::json!({"person":3,"enabled":true,"propose":true,"min_gain":1,"values":[{"good":1,"value":1},{"good":2,"value":10}]})).unwrap());
        let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap(); host.enable_schedule(500,1).unwrap();
        let first=host.advance_scheduled(0,&[]).unwrap(); assert_eq!(first.failure,None);
        assert!(first.events.iter().any(|event| matches!(event,game_economy::core_interval::CoreRunEvent::ExchangeOffers(ids) if ids == &[1])));
        let saved=serde_json::to_string(&host.snapshot()).unwrap(); let mut restored=CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
        let second=host.advance_scheduled(500,&[]).unwrap(); let other=restored.advance_scheduled(500,&[]).unwrap();
        assert_eq!(second,other); assert_eq!(second.failure,None);
        assert!(second.events.iter().any(|event| matches!(event,game_economy::core_interval::CoreRunEvent::Exchanges(ids) if ids == &[1])));
        let state=host.snapshot(); assert_eq!(state,restored.snapshot());
        let a=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Person(3)).unwrap();
        let b=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Person(4)).unwrap();
        assert_eq!((a.lots.iter().filter(|lot|lot.good==1).map(|lot|lot.quantity).sum::<u64>(),a.lots.iter().filter(|lot|lot.good==2).map(|lot|lot.quantity).sum::<u64>(),b.lots.iter().filter(|lot|lot.good==1).map(|lot|lot.quantity).sum::<u64>(),b.lots.iter().filter(|lot|lot.good==2).map(|lot|lot.quantity).sum::<u64>()),(1,1,1,0));
        serde_json::to_value(state).unwrap()
    })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn a_hungry_recipient_selects_the_preferred_later_offer_from_the_same_person() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = personal_exchange_fixture(true, false);
                snapshot.core.people[3].hunger = snapshot.core.rules.max_work_hunger + 1;
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                for quantity in [1, 2] {
                    let proposal = game_market::Proposal {
                        proposer: 3,
                        recipient: 4,
                        give: vec![Amount { good: 1, quantity }],
                        receive: vec![Amount {
                            good: 2,
                            quantity: 1,
                        }],
                    };
                    assert_eq!(
                        host.propose_personal_exchanges(&[proposal]).unwrap(),
                        [quantity]
                    );
                }
                let result = host.respond_to_personal_exchanges(&[]).unwrap();
                assert_eq!(result.offers, [2]);
                let state = host.snapshot();
                let market = state.market.as_ref().unwrap();
                assert_eq!(market.offers.len(), 1);
                assert_eq!(market.offers[0].id, 1);
                let buyer = state
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|row| row.place == Place::Person(4))
                    .unwrap();
                assert_eq!(buyer.lots.len(), 1);
                assert_eq!((buyer.lots[0].good, buyer.lots[0].quantity), (1, 2));
                let saved = serde_json::to_string(&state).unwrap();
                assert_eq!(
                    CoreHost::resume(serde_json::from_str(&saved).unwrap())
                        .unwrap()
                        .snapshot(),
                    state
                );
                state
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn independent_personal_exchanges_settle_together() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = personal_exchange_fixture(true, false);
                let mut a = snapshot.core.people[2].clone();
                a.id = 5;
                let mut b = snapshot.core.people[3].clone();
                b.id = 6;
                snapshot.core.people.extend([a, b]);
                snapshot.core.physical.custody.containers.push(
                    Container::new(
                        Place::Person(5),
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 2,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                snapshot.core.physical.custody.containers.push(
                    Container::new(
                        Place::Person(6),
                        10,
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 2,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap(),
                );
                snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .sort_by_key(|row| row.place);
                let mut policy = snapshot.market.as_ref().unwrap().policies[0].clone();
                policy.person = 6;
                snapshot.market.as_mut().unwrap().policies.push(policy);
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let proposals: Vec<_> = [(3, 4), (5, 6)]
                    .into_iter()
                    .map(|(proposer, recipient)| game_market::Proposal {
                        proposer,
                        recipient,
                        give: vec![Amount {
                            good: 1,
                            quantity: 2,
                        }],
                        receive: vec![Amount {
                            good: 2,
                            quantity: 1,
                        }],
                    })
                    .collect();
                assert_eq!(
                    host.propose_personal_exchanges(&proposals).unwrap(),
                    vec![1, 2]
                );
                let result = host.respond_to_personal_exchanges(&[]).unwrap();
                assert_eq!(result.offers, vec![1, 2]);
                let state = host.snapshot();
                assert!(state.market.as_ref().unwrap().offers.is_empty());
                for id in [3, 5] {
                    assert_eq!(
                        state
                            .core
                            .physical
                            .custody
                            .containers
                            .iter()
                            .find(|row| row.place == Place::Person(id))
                            .unwrap()
                            .lots
                            .iter()
                            .filter(|lot| lot.good == 2)
                            .map(|lot| lot.quantity)
                            .sum::<u64>(),
                        1
                    );
                }
                serde_json::to_value(state).unwrap()
            })
    };
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual personal exchange scaling benchmark"]
fn core_host_personal_exchange_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let concentrated = std::env::var_os("LEGACY_EXCHANGE_CONTEST").is_some();
    assert!(count >= 4 && count.is_multiple_of(2));
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut person = template.clone();
            person.id = id;
            person
        })
        .collect();
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    core.physical
        .custody
        .containers
        .extend((2..=count).map(|person| {
            let good = if concentrated {
                if person == count { 2 } else { 1 }
            } else if person <= count / 2 {
                1
            } else {
                2
            };
            Container::new(
                Place::Person(person),
                10,
                vec![Lot {
                    batch: None,
                    item: None,
                    good,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }],
            )
            .unwrap()
        }));
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let owner: game_market::Market =
        serde_json::from_value(serde_json::json!({"next_id":1,"policies":[]})).unwrap();
    let proposers = if concentrated {
        2..=count - 1
    } else {
        2..=count / 2
    };
    let proposals: Vec<_> = proposers
        .map(|proposer| game_market::Proposal {
            proposer,
            recipient: if concentrated {
                count
            } else {
                proposer + count / 2
            },
            give: vec![Amount {
                good: 1,
                quantity: 1,
            }],
            receive: vec![Amount {
                good: 2,
                quantity: 1,
            }],
        })
        .collect();
    let (mut market, _) = owner.propose_batch(&proposals, 0).unwrap();
    let recipients: Vec<_> = if concentrated {
        vec![count]
    } else {
        (count / 2 + 2..=count).collect()
    };
    market.policies = recipients
        .into_iter()
        .map(|person| game_market::Policy {
            person,
            enabled: true,
            propose: false,
            request_help: false,
            min_gain: 1,
            help_value: 0,
            opinion_weights: None,
            values: vec![
                game_market::Value { good: 1, value: 10 },
                game_market::Value { good: 2, value: 1 },
            ],
            influences: vec![],
        })
        .collect();
    let mut snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core":core})).unwrap();
    snapshot.market = Some(market);
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
        let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();
        let start=std::time::Instant::now(); let result=host.respond_to_personal_exchanges(&[]).unwrap(); let elapsed=start.elapsed();
        assert_eq!(result.offers.len(),if concentrated {1} else {(count/2-1) as usize});
        let mut hash=std::collections::hash_map::DefaultHasher::new(); serde_json::to_vec(&host.snapshot()).unwrap().hash(&mut hash);
        println!("workers={workers} candidates={} trades={} concentrated={concentrated} elapsed={:.6} fingerprint={:016x}",proposals.len(),result.offers.len(),elapsed.as_secs_f64(),hash.finish());
    });
}

#[test]
fn personal_exchange_enforces_each_persons_actual_capacity_atomically() {
    fn run(workers: usize, capacity: u64) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = personal_exchange_fixture(true, false);
                let a = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(3))
                    .unwrap();
                *a = Container::new(
                    Place::Person(3),
                    capacity,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let b = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::Person(4))
                    .unwrap();
                *b = Container::new(
                    Place::Person(4),
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 2,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let proposal = game_market::Proposal {
                    proposer: 3,
                    recipient: 4,
                    give: vec![Amount {
                        good: 1,
                        quantity: 1,
                    }],
                    receive: vec![Amount {
                        good: 2,
                        quantity: 2,
                    }],
                };
                host.propose_personal_exchanges(&[proposal]).unwrap();
                let before = host.snapshot();
                let result = host.respond_to_personal_exchanges(&[]).unwrap();
                let state = host.snapshot();
                assert_eq!(result.offers, if capacity == 1 { vec![] } else { vec![1] });
                if capacity == 1 {
                    assert_eq!(state, before);
                } else {
                    assert!(state.market.as_ref().unwrap().offers.is_empty());
                }
                serde_json::to_value(state).unwrap()
            })
    }
    for capacity in [1, 2] {
        assert_eq!(run(1, capacity), run(6, capacity));
    }
}

fn text_writing_fixture(supplied: bool) -> CoreHostSnapshot {
    let mut core = fixture();
    core.people[1].region = Some(1);
    let mut reader = core.people[0].clone();
    reader.id = 3;
    core.people.push(reader);
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    for (id, name) in [(3, "paper"), (4, "ink"), (5, "page")] {
        core.physical.goods.push(Good {
            maturation: None,
            id,
            name: name.into(),
            food: None,
        });
    }
    let lots = if supplied {
        vec![
            Lot {
                batch: None,
                item: None,
                good: 3,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
            Lot {
                batch: None,
                item: None,
                good: 4,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
        ]
    } else {
        vec![Lot {
            batch: None,
            item: None,
            good: 3,
            quantity: 1,
            freshness: Default::default(),
            expires_at: None,
        }]
    };
    core.physical
        .custody
        .containers
        .push(Container::new(Place::Person(2), 10, lots).unwrap());
    core.physical
        .custody
        .containers
        .push(Container::new(Place::Person(3), 10, vec![]).unwrap());
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    serde_json::from_value(serde_json::json!({"core":core,"writing":{
        "paper":3,"ink":4,"page":5,"paper_quantity":1,"ink_quantity":1,"next_item":1,
        "literacy":[{"person":2,"script":1,"read":true,"write":true},{"person":3,"script":1,"read":true,"auto_read":true}],
        "text_templates":[{"id":1,"text":"The river is cold."}],"text_authors":[{"person":2,"script":1,"template":1,"enabled":true}],
        "text_retention":[{"person":2,"capacity":2,"enabled":true},{"person":3,"capacity":2,"enabled":true}]
    }})).unwrap()
}

#[test]
fn text_pages_require_real_materials_and_readers_keep_their_own_memories() {
    fn run(workers: usize, supplied: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = CoreHost::begin(text_writing_fixture(supplied), &[(1, 1)]).unwrap();
                let before = host.snapshot();
                let result = host.write_texts_autonomously(&[]).unwrap();
                assert_eq!(result.actors, vec![2]);
                assert_eq!(result.items, if supplied { vec![1] } else { vec![] });
                if !supplied {
                    let state = host.snapshot();
                    assert_eq!(state.core.physical.custody, before.core.physical.custody);
                    assert!(state.writing.as_ref().unwrap().pages.is_empty());
                    assert_eq!(state.writing.as_ref().unwrap().text_authors[0].retry_at, 8);
                    return serde_json::to_value(state).unwrap();
                }
                let state = host.snapshot();
                let writing = state.writing.as_ref().unwrap();
                assert_eq!(writing.pages[0].text.as_deref(), Some("The river is cold."));
                assert_eq!(writing.text_memories[0].person, 2);
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                host.progress(250).unwrap();
                restored.progress(250).unwrap();
                let action = game_lots::Transaction {
                    id: 1,
                    movements: vec![game_lots::Movement {
                        batch: None,
                        id: 1,
                        from: Place::Person(2),
                        to: Some(Place::Person(3)),
                        good: 5,
                        quantity: 1,
                        item: Some(1),
                    }],
                    creations: vec![],
                };
                let first = host.transfer_goods(std::slice::from_ref(&action)).unwrap();
                let second = restored.transfer_goods(&[action]).unwrap();
                assert_eq!(first.transactions, second.transactions);
                assert!(first.transactions[0].accepted);
                assert_eq!(host.read_texts_autonomously(&[]).unwrap().items, vec![1]);
                assert_eq!(
                    restored.read_texts_autonomously(&[]).unwrap().items,
                    vec![1]
                );
                let state = host.snapshot();
                assert_eq!(state, restored.snapshot());
                assert!(
                    state
                        .writing
                        .as_ref()
                        .unwrap()
                        .text_memories
                        .iter()
                        .any(|row| row.person == 3 && &*row.text == "The river is cold.")
                );
                assert!(host.read_texts_autonomously(&[]).unwrap().items.is_empty());
                serde_json::to_value(state).unwrap()
            })
    }
    for supplied in [false, true] {
        assert_eq!(run(1, supplied), run(6, supplied));
    }
}

#[test]
#[ignore = "manual physical writing and reading scaling benchmark"]
fn core_host_text_writing_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let reading = std::env::var_os("LEGACY_TEXT_READING").is_some();
    let practicing = std::env::var_os("LEGACY_WRITING_PRACTICE").is_some();
    let claims = std::env::var_os("LEGACY_WRITTEN_CLAIMS").is_some();
    assert!(count > 1);
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut p = template.clone();
            p.id = id;
            p
        })
        .collect();
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    for (id, name) in [(3, "paper"), (4, "ink"), (5, "page")] {
        core.physical.goods.push(Good {
            maturation: None,
            id,
            name: name.into(),
            food: None,
        });
    }
    core.physical
        .custody
        .containers
        .extend((2..=count).map(|person| {
            let lots = if reading {
                vec![Lot {
                    batch: None,
                    item: Some(person - 1),
                    good: 5,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                }]
            } else {
                vec![
                    Lot {
                        batch: None,
                        item: None,
                        good: 3,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    },
                    Lot {
                        batch: None,
                        item: None,
                        good: 4,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    },
                ]
            };
            Container::new(Place::Person(person), 10, lots).unwrap()
        }));
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let literacy:Vec<_>=(2..=count).map(|person|serde_json::json!({"person":person,"script":1,"read":true,"write":!practicing,"auto_read":reading})).collect();
    let authors: Vec<_> = if reading || practicing || claims {
        vec![]
    } else {
        (2..=count).map(|person|serde_json::json!({"person":person,"script":1,"template":1,"enabled":true})).collect()
    };
    let pages: Vec<_> = if reading && claims {
        (2..=count).map(|person|serde_json::json!({"item":person-1,"author":person,"script":1,"written_at":0,"claim":{"region":2,"food":10,"observed_at":0,"witness":person}})).collect()
    } else if reading {
        (2..=count).map(|person|serde_json::json!({"item":person-1,"author":person,"script":1,"written_at":0,"text":"A note."})).collect()
    } else {
        vec![]
    };
    let retention: Vec<_> = (2..=count)
        .map(|person| serde_json::json!({"person":person,"capacity":1,"enabled":true}))
        .collect();
    let practice: Vec<_> = if practicing {
        (2..=count).map(|person| serde_json::json!({"person":person,"script":1,"required":1,"enabled":true})).collect()
    } else {
        vec![]
    };
    let claim_authors: Vec<_> = if claims && !reading {
        (2..=count)
            .map(|person| serde_json::json!({"person":person,"script":1,"region":2,"food_delta":1}))
            .collect()
    } else {
        vec![]
    };
    let knowledge = if claims {
        serde_json::json!({"max_records":2,"minds":(2..=count).map(|person| if reading { serde_json::json!({"person":person}) } else {serde_json::json!({"person":person,"records":[{"region":2,"food":10,"observed_at":0,"witness":person}]})}).collect::<Vec<_>>()})
    } else {
        serde_json::Value::Null
    };
    let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"knowledge":knowledge,"writing":{"paper":3,"ink":4,"page":5,"paper_quantity":1,"ink_quantity":1,"next_item":if reading {count} else {1},"literacy":literacy,"pages":pages,"text_templates":[{"id":1,"text":"A note."}],"text_authors":authors,"authors":claim_authors,"text_retention":retention,"practice":practice}})).unwrap();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let completed = if practicing {
                host.practice_writing_autonomously(&[])
                    .unwrap()
                    .practiced
                    .len()
            } else if reading {
                host.read_texts_autonomously(&[]).unwrap().items.len()
            } else if claims {
                host.write_claims_autonomously(&[]).unwrap().items.len()
            } else {
                host.write_texts_autonomously(&[]).unwrap().items.len()
            };
            let elapsed = start.elapsed();
            assert_eq!(completed, (count - 1) as usize);
            let state = host.snapshot();
            if practicing {
                assert_eq!(
                    state
                        .writing
                        .as_ref()
                        .unwrap()
                        .practice
                        .iter()
                        .filter(|row| row.progress == 1)
                        .count(),
                    (count - 1) as usize
                );
            } else if claims {
                assert_eq!(
                    state.writing.as_ref().unwrap().pages.len(),
                    (count - 1) as usize
                );
                if reading {
                    assert!(
                        state
                            .knowledge
                            .as_ref()
                            .unwrap()
                            .minds
                            .iter()
                            .all(|mind| mind.records.len() == 1)
                    );
                }
            } else {
                assert_eq!(
                    state.writing.as_ref().unwrap().text_memories.len(),
                    (count - 1) as usize
                );
            }
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&state).unwrap().hash(&mut hash);
            println!(
                "workers={workers} people={} reading={reading} elapsed={:.6} fingerprint={:016x}",
                count - 1,
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
fn literacy_study_depends_on_personal_choice_encounter_and_a_physical_page() {
    fn run(
        workers: usize,
        enabled: bool,
        page_present: bool,
        partner_literate: bool,
    ) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = text_writing_fixture(false);
                snapshot.core.physical.custody.tick = 1;
                let writing = snapshot.writing.as_mut().unwrap();
                writing.text_authors = Default::default();
                writing.literacy = std::sync::Arc::new(vec![game_economy::Literacy {
                    person: 2,
                    script: 1,
                    read: partner_literate,
                    write: partner_literate,
                    auto_read: false,
                }]);
                writing.study = std::sync::Arc::new(vec![game_economy::WritingStudy {
                    person: 3,
                    script: 1,
                    required: 1,
                    progress: 0,
                    enabled,
                }]);
                if page_present {
                    writing.next_item = 2;
                    writing.pages = std::sync::Arc::new(vec![game_economy::WrittenPage {
                        surface: None,
                        item: 1,
                        author: 2,
                        script: 1,
                        written_at: 0,
                        claim: None,
                        text: Some("A page".into()),
                        marks: None,
                        work: None,
                    }]);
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
                        10,
                        vec![Lot {
                            batch: None,
                            item: Some(1),
                            good: 5,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }],
                    )
                    .unwrap();
                }
                snapshot.social = Some(game_economy::core_interval::CoreSocial {
                    stock_questions: None,
                    personal_inquiry: None,
                    wellbeing: None,
                    elapsed: None,
                    language: None,
                    signals: None,
                    owner: game_social::Social {
                        inherit_births: false,
                        rules: game_social::Rules {
                            interval: 1,
                            min_health: 1,
                            max_hunger: 10,
                            familiarity_gain: 1,
                            familiarity_max: 10,
                            relationship_retention: None,
                        },
                        participants: vec![
                            game_social::Participant {
                                person: 2,
                                willing: true,
                            },
                            game_social::Participant {
                                person: 3,
                                willing: true,
                            },
                        ],
                        pressures: vec![],
                        relationships: vec![],
                        events: vec![],
                        needs: None,
                    },
                    last_tick: None,
                });
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                assert_eq!(host.meet_autonomously(&[]).unwrap().len(), 1);
                let state = host.snapshot();
                let writing = state.writing.as_ref().unwrap();
                let learned = enabled && page_present && partner_literate;
                assert_eq!(writing.study[0].progress, u32::from(learned));
                assert_eq!(writing.can_read(3, 1), learned);
                let saved = serde_json::to_string(&state).unwrap();
                let mut restored = CoreHost::resume(serde_json::from_str(&saved).unwrap()).unwrap();
                assert!(restored.meet_autonomously(&[]).unwrap().is_empty());
                assert_eq!(restored.snapshot(), state);
                serde_json::to_value(state).unwrap()
            })
    }
    for (enabled, page, literate) in [
        (true, true, true),
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        assert_eq!(
            run(1, enabled, page, literate),
            run(6, enabled, page, literate)
        );
    }
}

#[test]
fn writing_practice_consumes_supplies_only_when_personally_chosen() {
    fn run(workers: usize, enabled: bool, supplied: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = text_writing_fixture(supplied);
                let writing = snapshot.writing.as_mut().unwrap();
                writing.text_authors = Default::default();
                writing.literacy = std::sync::Arc::new(vec![game_economy::Literacy {
                    person: 2,
                    script: 1,
                    read: true,
                    write: false,
                    auto_read: false,
                }]);
                writing.practice = std::sync::Arc::new(vec![game_economy::WritingPractice {
                    person: 2,
                    script: 1,
                    required: 1,
                    progress: 0,
                    enabled,
                    retry_at: 0,
                }]);
                let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
                let before = host.snapshot();
                let result = host.practice_writing_autonomously(&[]).unwrap();
                let success = enabled && supplied;
                assert_eq!(result.actors, if enabled { vec![2] } else { vec![] });
                assert_eq!(result.practiced, if success { vec![2] } else { vec![] });
                let state = host.snapshot();
                let writing = state.writing.as_ref().unwrap();
                assert_eq!(writing.can_write(2, 1), success);
                assert_eq!(writing.practice[0].progress, u32::from(success));
                assert_eq!(
                    writing.practice[0].retry_at,
                    if enabled && !supplied { 8 } else { 0 }
                );
                if !success {
                    assert_eq!(state.core.physical.custody, before.core.physical.custody);
                }
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),
                )
                .unwrap();
                assert!(
                    restored
                        .practice_writing_autonomously(&[])
                        .unwrap()
                        .actors
                        .is_empty()
                );
                assert_eq!(restored.snapshot(), state);
                serde_json::to_value(state).unwrap()
            })
    }
    for (enabled, supplied) in [(true, true), (true, false), (false, true)] {
        assert_eq!(run(1, enabled, supplied), run(6, enabled, supplied));
    }
}

#[test]
fn written_claims_can_lie_and_readers_independently_accept_the_author() {
    fn run(workers: usize, trust: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut value = serde_json::to_value(text_writing_fixture(true)).unwrap();
            value["writing"]["text_authors"] = serde_json::json!([]);
            value["writing"]["authors"] = serde_json::json!([{"person":2,"script":1,"region":2,"food_delta":-7}]);
            value["knowledge"] = serde_json::json!({"max_records":4,"minds":[{"person":3},{"person":2,"records":[{"region":2,"food":20,"observed_at":0,"witness":2}]}]});
            if !trust {
                value["opinions"] = serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1,"minimum_report_trust":1},"records":[]});
            }
            let snapshot: CoreHostSnapshot = serde_json::from_value(value).unwrap();
            let mut host = CoreHost::begin(snapshot, &[(1,1)]).unwrap();
            let result = host.write_claims_autonomously(&[]).unwrap();
            assert_eq!(result.items, vec![1]);
            let written = host.snapshot();
            assert_eq!(written.writing.as_ref().unwrap().pages[0].claim.as_ref().unwrap().food,13);
            assert_eq!(written.knowledge.as_ref().unwrap().minds.iter().find(|mind|mind.person==2).unwrap().records[0].food,20);
            let mut restored = CoreHost::resume(serde_json::from_str(&serde_json::to_string(&written).unwrap()).unwrap()).unwrap();
            assert_eq!(host.progress(250).unwrap(),250);
            assert_eq!(restored.progress(250).unwrap(),250);
            let transfer = game_lots::Transaction { id:1, movements:vec![game_lots::Movement { batch: None,id:1,from:Place::Person(2),to:Some(Place::Person(3)),good:5,quantity:1,item:Some(1)}],creations:vec![] };
            assert_eq!(host.transfer_goods(std::slice::from_ref(&transfer)).unwrap().transactions, restored.transfer_goods(&[transfer]).unwrap().transactions);
            assert_eq!(host.read_texts_autonomously(&[]).unwrap().items,vec![1]);
            assert_eq!(restored.read_texts_autonomously(&[]).unwrap().items,vec![1]);
            let state=host.snapshot();
            assert_eq!(state,restored.snapshot());
            let records=&state.knowledge.as_ref().unwrap().minds.iter().find(|mind|mind.person==3).unwrap().records;
            if trust { assert_eq!(records.len(),1); assert_eq!(records[0].food,13); assert_eq!(records[0].learned_from,Some(2)); } else { assert!(records.is_empty()); }
            assert!(state.writing.as_ref().unwrap().reads.contains(&(3,1)));
            assert!(host.read_texts_autonomously(&[]).unwrap().items.is_empty());
            serde_json::to_value(state).unwrap()
        })
    }
    for trust in [true, false] {
        assert_eq!(run(1, trust), run(6, trust));
    }
}

#[test]
fn consumed_written_pages_are_retired_but_personal_memories_survive() {
    fn run(workers: usize, early: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut snapshot = text_writing_fixture(false);
                snapshot.core.physical.recipes[0].inputs = vec![Amount {
                    good: 5,
                    quantity: 1,
                }];
                snapshot.core.physical.work[0].job.reserved = snapshot.core.physical.recipes[0]
                    .inputs
                    .iter()
                    .cloned()
                    .collect();
                let input = snapshot
                    .core
                    .physical
                    .custody
                    .containers
                    .iter_mut()
                    .find(|row| row.place == Place::JobInput(1))
                    .unwrap();
                *input = Container::new(
                    Place::JobInput(1),
                    2,
                    vec![Lot {
                        batch: None,
                        item: Some(1),
                        good: 5,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap();
                let writing = snapshot.writing.as_mut().unwrap();
                writing.next_item = 2;
                writing.text_authors = Default::default();
                writing.pages = std::sync::Arc::new(vec![game_economy::WrittenPage {
                    surface: None,
                    item: 1,
                    author: 2,
                    script: 1,
                    written_at: 0,
                    claim: None,
                    text: Some("remembered words".into()),
                    marks: None,
                    work: None,
                }]);
                writing.text_memories = std::sync::Arc::new(vec![game_economy::TextMemory {
                    person: 2,
                    item: 1,
                    text: "remembered words".into(),
                    first_read_at: 0,
                    read_at: 0,
                }]);
                let mut host =
                    CoreHost::begin(snapshot, &[(1, if early { 2 } else { 1 })]).unwrap();
                let opening = host.snapshot();
                let mut restored = CoreHost::resume(
                    serde_json::from_str(&serde_json::to_string(&opening).unwrap()).unwrap(),
                )
                .unwrap();
                let elapsed = if early { 500 } else { 1000 };
                assert_eq!(host.progress(elapsed).unwrap(), elapsed);
                assert_eq!(restored.progress(elapsed).unwrap(), elapsed);
                if early {
                    assert_eq!(
                        host.publish_early_work().unwrap().unwrap().finished,
                        vec![1]
                    );
                    restored.publish_early_work().unwrap();
                } else {
                    host.settle().unwrap();
                    restored.settle().unwrap();
                }
                let state = host.snapshot();
                assert_eq!(state, restored.snapshot());
                let writing = state.writing.as_ref().unwrap();
                assert!(writing.pages.is_empty());
                assert_eq!(&*writing.text_memories[0].text, "remembered words");
                assert!(
                    state
                        .core
                        .physical
                        .custody
                        .containers
                        .iter()
                        .all(|holder| holder.lots.iter().all(|lot| lot.item != Some(1)))
                );
                if early {
                    CoreHost::resume(state.clone()).unwrap();
                } else {
                    CoreHost::begin(state.clone(), &[]).unwrap();
                }
                serde_json::to_value(state).unwrap()
            })
    }
    for early in [true, false] {
        assert_eq!(run(1, early), run(6, early));
    }
}

#[test]
#[ignore = "manual written page consumption scaling benchmark"]
fn core_host_written_page_consumption_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(count > 1);
    let mut core = fixture();
    let person = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut row = person.clone();
            row.id = id;
            row
        })
        .collect();
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    for (id, name) in [(3, "paper"), (4, "ink"), (5, "page")] {
        core.physical.goods.push(Good {
            maturation: None,
            id,
            name: name.into(),
            food: None,
        });
    }
    core.physical.recipes[0].inputs = vec![Amount {
        good: 5,
        quantity: 1,
    }];
    core.physical.work[0].job.reserved = core.physical.recipes[0].inputs.iter().cloned().collect();
    let input = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::JobInput(1))
        .unwrap();
    *input = Container::new(
        Place::JobInput(1),
        2,
        vec![Lot {
            batch: None,
            item: Some(1),
            good: 5,
            quantity: 1,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    let output = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 2 })
        .unwrap();
    *output = Container::new(output.place, count + 10, vec![]).unwrap();
    core.physical.custody.containers.push(
        Container::new(
            Place::Stock { region: 1, good: 5 },
            count,
            (2..=count)
                .map(|item| Lot {
                    batch: None,
                    item: Some(item),
                    good: 5,
                    quantity: 1,
                    freshness: Default::default(),
                    expires_at: None,
                })
                .collect(),
        )
        .unwrap(),
    );
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let mut physical = Runtime::compile(core.physical).unwrap();
    let starts: Vec<_> = (2..=count)
        .map(|id| Start {
            id,
            worker: id,
            region: 1,
            recipe: 1,
            units: 1,
        })
        .collect();
    assert!(
        physical
            .start(&starts, core.seed)
            .unwrap()
            .iter()
            .all(|row| row.1)
    );
    core.physical = physical.snapshot();
    let pages:Vec<_>=(1..=count).map(|item|serde_json::json!({"item":item,"author":item,"script":1,"written_at":0,"text":"A page"})).collect();
    let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"writing":{"paper":3,"ink":4,"page":5,"paper_quantity":1,"ink_quantity":1,"next_item":count+1,"pages":pages}})).unwrap();
    let rates: Vec<_> = (1..=count).map(|id| (id, 2)).collect();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &rates).unwrap();
            assert_eq!(host.progress(500).unwrap(), 500);
            let start = std::time::Instant::now();
            let finished = host.publish_early_work().unwrap().unwrap();
            let elapsed = start.elapsed();
            assert_eq!(finished.finished.len(), count as usize);
            let state = host.snapshot();
            assert!(state.writing.as_ref().unwrap().pages.is_empty());
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&state).unwrap().hash(&mut hash);
            println!(
                "workers={workers} pages={count} elapsed={:.6} fingerprint={:016x}",
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
fn written_page_retirement_rolls_back_when_another_item_has_no_owner() {
    let mut snapshot = text_writing_fixture(false);
    snapshot.core.physical.recipes[0].inputs = vec![
        Amount {
            good: 5,
            quantity: 1,
        },
        Amount {
            good: 1,
            quantity: 1,
        },
    ];
    snapshot.core.physical.work[0].job.reserved = snapshot.core.physical.recipes[0]
        .inputs
        .iter()
        .cloned()
        .collect();
    let input = snapshot
        .core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::JobInput(1))
        .unwrap();
    *input = Container::new(
        Place::JobInput(1),
        2,
        vec![
            Lot {
                batch: None,
                item: Some(1),
                good: 5,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
            Lot {
                batch: None,
                item: Some(2),
                good: 1,
                quantity: 1,
                freshness: Default::default(),
                expires_at: None,
            },
        ],
    )
    .unwrap();
    let writing = snapshot.writing.as_mut().unwrap();
    writing.next_item = 3;
    writing.text_authors = Default::default();
    writing.pages = std::sync::Arc::new(vec![game_economy::WrittenPage {
        surface: None,
        item: 1,
        author: 2,
        script: 1,
        written_at: 0,
        claim: None,
        text: Some("A page".into()),
        marks: None,
        work: None,
    }]);
    let mut host = CoreHost::begin(snapshot, &[(1, 2)]).unwrap();
    assert_eq!(host.progress(500).unwrap(), 500);
    let before = host.snapshot();
    assert!(host.publish_early_work().is_err());
    assert_eq!(host.snapshot(), before);
}

#[test]
fn local_carrying_uses_personal_custody_and_willingness_or_fear() {
    fn run(workers: usize, willing: bool, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);core.travel=None;core.nutrition=None;core.pending_food.clear();
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();
            *stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:5,freshness: Default::default(), expires_at:None}]).unwrap();
            core.physical.custody.containers.push(Container::new(Place::Person(2),10,vec![]).unwrap());
            core.physical.custody.containers.push(Container::new(Place::Inventory(1),10,vec![]).unwrap());
            core.physical.custody.containers.sort_by_key(|row|row.place);
            let mut snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"local_transport":{
                "stores":[{"id":1,"region":1,"name":"Store"}],
                "policies":[{"person":2,"region":1,"source":{"kind":"stock"},"destination":{"kind":"store","id":1},"good":1,"quantity":2,"willing":willing,"pressured_by":if pressured {Some(1)} else {None},"pressure_threshold":if pressured {Some(1)} else {None}}]
            }})).unwrap();
            if pressured { snapshot.opinions=Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":1,"trust":0,"fear":2}]})).unwrap()); }
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();
            let first=host.carry_locally_autonomously(&[]).unwrap();let accepts=willing||pressured;
            assert_eq!(first.actors,if accepts {vec![2]} else {vec![]});
            if accepts {assert_eq!(first.events.len(),1);assert!(first.events[0].moved);}
            let saved=host.snapshot();let mut restored=CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap()).unwrap();
            let second=host.carry_locally_autonomously(&[]).unwrap();let resumed=restored.carry_locally_autonomously(&[]).unwrap();assert_eq!(second,resumed);
            let state=host.snapshot();assert_eq!(state,restored.snapshot());
            let store=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Inventory(1)).unwrap();
            assert_eq!(store.lots.iter().map(|lot|lot.quantity).sum::<u64>(),if accepts {2} else {0});
            serde_json::to_value(state).unwrap()
        })
    }
    for (willing, pressured) in [(true, false), (false, true), (false, false)] {
        assert_eq!(run(1, willing, pressured), run(6, willing, pressured));
    }
}

#[test]
#[ignore = "manual local carrying scaling benchmark"]
fn core_host_local_carrying_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let concentrated = std::env::var_os("LEGACY_LOCAL_CONTEST").is_some();
    assert!(count > 1);
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut p = template.clone();
            p.id = id;
            p
        })
        .collect();
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    let stock = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count,
        if concentrated {
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: count - 1,
                freshness: Default::default(),
                expires_at: None,
            }]
        } else {
            vec![]
        },
    )
    .unwrap();
    core.physical
        .custody
        .containers
        .extend((2..=count).flat_map(|person| {
            [
                Container::new(Place::Person(person), 10, vec![]).unwrap(),
                Container::new(
                    Place::Inventory(person),
                    10,
                    if concentrated {
                        vec![]
                    } else {
                        vec![Lot {
                            batch: None,
                            item: None,
                            good: 1,
                            quantity: 1,
                            freshness: Default::default(),
                            expires_at: None,
                        }]
                    },
                )
                .unwrap(),
            ]
        }));
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let stores: Vec<_> = (2..=count)
        .map(|person| serde_json::json!({"id":person,"region":1,"name":"Store"}))
        .collect();
    let policies:Vec<_>=(2..=count).map(|person|serde_json::json!({"person":person,"region":1,"source":if concentrated {serde_json::json!({"kind":"stock"})} else {serde_json::json!({"kind":"store","id":person})},"destination":if concentrated {serde_json::json!({"kind":"store","id":person})} else {serde_json::json!({"kind":"stock"})},"good":1,"quantity":1,"willing":true})).collect();
    let snapshot: CoreHostSnapshot = serde_json::from_value(
        serde_json::json!({"core":core,"local_transport":{"stores":stores,"policies":policies}}),
    )
    .unwrap();
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
        let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let start=std::time::Instant::now();
        let result=host.carry_locally_autonomously(&[]).unwrap();let elapsed=start.elapsed();
        assert_eq!(result.events.len(),(count-1) as usize);assert!(result.events.iter().all(|event|event.moved));
        let state=host.snapshot();let mut hash=std::collections::hash_map::DefaultHasher::new();serde_json::to_vec(&state).unwrap().hash(&mut hash);
        println!("workers={workers} carriers={} concentrated={concentrated} elapsed={:.6} fingerprint={:016x}",count-1,elapsed.as_secs_f64(),hash.finish());
    });
}

#[test]
fn local_carrying_arbitrates_real_shared_stock_without_overdraft() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);let mut third=core.people[1].clone();third.id=3;core.people.push(third);
            core.travel=None;core.nutrition=None;core.pending_food.clear();
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();
            *stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            for person in 2..=3 {core.physical.custody.containers.push(Container::new(Place::Person(person),10,vec![]).unwrap());}
            core.physical.custody.containers.push(Container::new(Place::Inventory(1),10,vec![]).unwrap());core.physical.custody.containers.sort_by_key(|row|row.place);
            let policies:Vec<_>=(2..=3).map(|person|serde_json::json!({"person":person,"region":1,"source":{"kind":"stock"},"destination":{"kind":"store","id":1},"good":1,"quantity":2,"willing":true})).collect();
            let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"local_transport":{"stores":[{"id":1,"region":1,"name":"Store"}],"policies":policies}})).unwrap();
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let result=host.carry_locally_autonomously(&[]).unwrap();
            assert_eq!(result.actors,vec![2,3]);assert_eq!(result.events.iter().filter(|event|event.moved).count(),1);
            let state=host.snapshot();let stock=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();
            assert_eq!(stock.lots.iter().map(|lot|lot.quantity).sum::<u64>(),1);
            let carried:u64=state.core.physical.custody.containers.iter().filter(|row|matches!(row.place,Place::Person(2)|Place::Person(3))).flat_map(|row|row.lots.iter()).map(|lot|lot.quantity).sum();
            assert_eq!(carried,2);serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn personal_construction_consumes_kits_and_preserves_recoverable_material() {
    fn run(workers: usize, willing: bool, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);core.travel=None;core.nutrition=None;core.pending_food.clear();
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();
            *stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            let mut snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,
                "sites":{"facilities":{"next_id":1,"sites":[],"requirements":[],"bindings":[]},"maintenance":{"rules":[{"kind":"mill","wear_limit":10,"wear_per_slot":1,"repair_good":1,"repair_quantity":1}]}},
                "construction":{"blueprints":[{"id":1,"name":"Mill","kind":"mill","capacity":2,"kit":1,"quantity":2,"salvage":1}],
                    "policies":[{"person":2,"blueprint":1,"target_sites":1,"willing":willing,"pressured_by":if pressured {Some(1)} else {None},"pressure_threshold":if pressured {Some(1)} else {None}}]}
            })).unwrap();
            if pressured {snapshot.opinions=Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":1,"trust":0,"fear":2}]})).unwrap());}
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let result=host.build_sites_autonomously(&[]).unwrap();let built=willing||pressured;
            assert_eq!(result.actors,if built {vec![2]} else {vec![]});
            let state=host.snapshot();assert_eq!(state.sites.as_ref().unwrap().facilities.sites.len(),usize::from(built));
            let stock=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();assert_eq!(stock.lots.iter().map(|lot|lot.quantity).sum::<u64>(),if built {1} else {3});
            if built {assert_eq!(state.sites.as_ref().unwrap().maintenance.as_ref().unwrap().conditions[0].wear,0);let site=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Site(1)).unwrap();assert_eq!(site.lots.iter().map(|lot|lot.quantity).sum::<u64>(),1);assert_eq!(state.construction.as_ref().unwrap().materials.len(),1);}
            let mut restored=CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();assert!(restored.build_sites_autonomously(&[]).unwrap().actors.is_empty());assert_eq!(restored.snapshot(),state);
            serde_json::to_value(state).unwrap()
        })
    }
    for (willing, pressured) in [(true, false), (false, true), (false, false)] {
        assert_eq!(run(1, willing, pressured), run(6, willing, pressured));
    }
}

#[test]
fn competing_builders_do_not_publish_failed_sites_or_empty_custody() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);let mut third=core.people[1].clone();third.id=3;core.people.push(third);core.travel=None;core.nutrition=None;core.pending_food.clear();
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();*stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            let policies:Vec<_>=(2..=3).map(|person|serde_json::json!({"person":person,"blueprint":1,"target_sites":1,"willing":true})).collect();
            let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"sites":{"facilities":{"next_id":1,"sites":[],"requirements":[],"bindings":[]}},"construction":{"blueprints":[{"id":1,"name":"Mill","kind":"mill","capacity":2,"kit":1,"quantity":2,"salvage":1}],"policies":policies}})).unwrap();
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let result=host.build_sites_autonomously(&[]).unwrap();
            assert_eq!(result.actors,vec![2,3]);assert_eq!(result.events.iter().filter(|event|event.site.is_some()).count(),1);
            let state=host.snapshot();assert_eq!(state.sites.as_ref().unwrap().facilities.sites.len(),1);assert_eq!(state.construction.as_ref().unwrap().materials.len(),1);
            assert_eq!(state.core.physical.custody.containers.iter().filter(|row|matches!(row.place,Place::Site(_))).count(),1);
            CoreHost::resume(state.clone()).unwrap();serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
#[ignore = "manual site construction scaling benchmark"]
fn core_host_site_construction_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let concentrated = std::env::var_os("LEGACY_CONSTRUCTION_CONTEST").is_some();
    let existing = std::env::var("LEGACY_CONSTRUCTION_EXISTING")
        .ok()
        .map_or(0, |value| value.parse::<u64>().unwrap());
    assert!(count > 1);
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut row = template.clone();
            row.id = id;
            row
        })
        .collect();
    core.travel = None;
    core.nutrition = None;
    core.pending_food.clear();
    let stock = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count * 2,
        if concentrated {
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: (count - 1) * 2,
                freshness: Default::default(),
                expires_at: None,
            }]
        } else {
            vec![]
        },
    )
    .unwrap();
    if !concentrated {
        core.physical
            .custody
            .containers
            .extend((2..=count).map(|person| {
                Container::new(
                    Place::Person(person),
                    10,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 2,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap()
            }));
    }
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let policies:Vec<_>=(2..=count).map(|person|serde_json::json!({"person":person,"blueprint":1,"target_sites":1,"willing":true})).collect();
    let sites: Vec<_> = (1..=existing)
        .map(|id| serde_json::json!({"id":id,"region":1,"kind":"house","capacity":1}))
        .collect();
    let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"sites":{"facilities":{"next_id":existing + 1,"sites":sites,"requirements":[],"bindings":[]}},"construction":{"blueprints":[{"id":1,"name":"Mill","kind":"mill","capacity":2,"kit":1,"quantity":2,"salvage":1}],"policies":policies}})).unwrap();
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
        let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let start=std::time::Instant::now();let result=host.build_sites_autonomously(&[]).unwrap();let elapsed=start.elapsed();
        assert_eq!(result.events.len(),(count-1) as usize);assert!(result.events.iter().all(|event|event.site.is_some()));
        let state=host.snapshot();assert_eq!(state.construction.as_ref().unwrap().materials.len(),(count-1) as usize);
        let mut hash=std::collections::hash_map::DefaultHasher::new();serde_json::to_vec(&state).unwrap().hash(&mut hash);
        assert_eq!(state.sites.as_ref().unwrap().facilities.sites.len() as u64, existing + count - 1);
        println!("workers={workers} builders={} existing={existing} concentrated={concentrated} elapsed={:.6} fingerprint={:016x}",count-1,elapsed.as_secs_f64(),hash.finish());
    });
}

#[test]
fn personal_hauling_moves_real_cargo_across_a_route_without_compulsion() {
    fn run(workers: usize, willing: bool, pressured: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);core.nutrition=None;core.pending_food.clear();
            let travel=core.travel.as_mut().unwrap();travel.journeys.clear();travel.routes.push(Route{source:2,destination:1,ticks:1});
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();*stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            core.physical.custody.containers.push(Container::new(Place::Person(2),10,vec![]).unwrap());core.physical.custody.containers.sort_by_key(|row|row.place);
            let mut snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"hauling":{"policies":[{"person":2,"source":1,"destination":2,"good":1,"quantity":2,"willing":willing,"pressured_by":if pressured {Some(1)} else {None},"pressure_threshold":if pressured {Some(1)} else {None}}]}})).unwrap();
            if pressured {snapshot.opinions=Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":1,"trust":0,"fear":2}]})).unwrap());}
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();host.enable_schedule(250,1).unwrap();
            let initial=host.advance_continuous(500,&[]).unwrap();assert_eq!(initial.failure,None);
            let moved=willing||pressured;assert_eq!(initial.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingDepartures(rows) if rows.iter().any(|row|row.person==2 && row.departed))),moved);
            let saved=host.snapshot();let mut restored=CoreHost::resume(serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap()).unwrap();
            let a=host.advance_continuous(1000,&[]).unwrap();let b=restored.advance_continuous(1000,&[]).unwrap();assert_eq!(a,b);assert_eq!(a.failure,None);
            let state=host.snapshot();assert_eq!(state,restored.snapshot());let stock=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Stock{region:2,good:1}).unwrap();
            assert_eq!(stock.lots.iter().map(|lot|lot.quantity).sum::<u64>(),if moved {2} else {0});serde_json::to_value(state).unwrap()
        })
    }
    for (willing, pressured) in [(true, false), (false, true), (false, false)] {
        assert_eq!(run(1, willing, pressured), run(6, willing, pressured));
    }
}

#[test]
#[ignore = "manual inter-region hauling pickup scaling benchmark"]
fn core_host_hauling_pickup_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let departure = std::env::var_os("LEGACY_HAUL_DEPARTURE").is_some();
    let concentrated = departure || std::env::var_os("LEGACY_HAUL_CONTEST").is_some();
    assert!(count > 1);
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut row = template.clone();
            row.id = id;
            row
        })
        .collect();
    core.nutrition = None;
    core.pending_food.clear();
    let travel = core.travel.as_mut().unwrap();
    travel.journeys.clear();
    travel.routes.push(Route {
        source: 2,
        destination: 1,
        ticks: 1,
    });
    let stock = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count,
        if concentrated {
            vec![Lot {
                batch: None,
                item: None,
                good: 1,
                quantity: count - 1,
                freshness: Default::default(),
                expires_at: None,
            }]
        } else {
            vec![]
        },
    )
    .unwrap();
    core.physical
        .custody
        .containers
        .extend((2..=count).map(|person| {
            Container::new(
                Place::Person(person),
                10,
                if departure {
                    vec![Lot {
                        batch: None,
                        item: None,
                        good: 1,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }]
                } else {
                    vec![]
                },
            )
            .unwrap()
        }));
    if !concentrated {
        for person in 2..=count {
            let good = u32::try_from(person + 1).unwrap();
            core.physical.goods.push(Good {
                maturation: None,
                id: good,
                name: format!("kit-{person}"),
                food: None,
            });
            core.physical.custody.containers.push(
                Container::new(
                    Place::Stock { region: 1, good },
                    1,
                    vec![Lot {
                        batch: None,
                        item: None,
                        good,
                        quantity: 1,
                        freshness: Default::default(),
                        expires_at: None,
                    }],
                )
                .unwrap(),
            );
            core.physical
                .custody
                .containers
                .push(Container::new(Place::Stock { region: 2, good }, 1, vec![]).unwrap());
        }
    }
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let policies:Vec<_>=(2..=count).map(|person|serde_json::json!({"person":person,"source":1,"destination":2,"good":if concentrated {1} else {person+1},"quantity":1,"willing":true})).collect();
    let snapshot: CoreHostSnapshot =
        serde_json::from_value(serde_json::json!({"core":core,"hauling":{"policies":policies}}))
            .unwrap();
    rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
        let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let start=std::time::Instant::now();let result=host.haul_autonomously(&[]).unwrap();let elapsed=start.elapsed();
        if departure { assert_eq!(result.departures.len(), (count-1) as usize); assert!(result.departures.iter().all(|row|row.departed)); }
        else { assert_eq!(result.transfers.len(),(count-1) as usize);assert!(result.transfers.iter().all(|row|row.accepted)); }
        let state=host.snapshot();let mut hash=std::collections::hash_map::DefaultHasher::new();serde_json::to_vec(&state).unwrap().hash(&mut hash);
        println!("workers={workers} haulers={} concentrated={concentrated} elapsed={:.6} fingerprint={:016x}",count-1,elapsed.as_secs_f64(),hash.finish());
    });
}

#[test]
fn competing_haulers_cannot_overdraw_a_shared_source() {
    fn run(workers: usize) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);let mut third=core.people[1].clone();third.id=3;core.people.push(third);core.nutrition=None;core.pending_food.clear();
            let travel=core.travel.as_mut().unwrap();travel.journeys.clear();travel.routes.push(Route{source:2,destination:1,ticks:1});
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();*stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            for person in 2..=3 {core.physical.custody.containers.push(Container::new(Place::Person(person),10,vec![]).unwrap());}core.physical.custody.containers.sort_by_key(|row|row.place);
            let policies:Vec<_>=(2..=3).map(|person|serde_json::json!({"person":person,"source":1,"destination":2,"good":1,"quantity":2,"willing":true})).collect();
            let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"hauling":{"policies":policies}})).unwrap();
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();let result=host.haul_autonomously(&[]).unwrap();assert_eq!(result.actors,vec![2,3]);assert_eq!(result.transfers.iter().filter(|row|row.accepted).count(),1);
            let state=host.snapshot();let stock=state.core.physical.custody.containers.iter().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();assert_eq!(stock.lots.iter().map(|lot|lot.quantity).sum::<u64>(),1);
            let carried:u64=state.core.physical.custody.containers.iter().filter(|row|matches!(row.place,Place::Person(2)|Place::Person(3))).flat_map(|row|row.lots.iter()).map(|lot|lot.quantity).sum();assert_eq!(carried,2);serde_json::to_value(state).unwrap()
        })
    }
    assert_eq!(run(1), run(6));
}

#[test]
fn hauling_requests_do_not_bind_carriers_and_can_motivate_through_fear() {
    fn run(workers: usize, willing: bool, fear: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);let mut requester=core.people[1].clone();requester.id=3;core.people.push(requester);core.nutrition=None;core.pending_food.clear();
            let travel=core.travel.as_mut().unwrap();travel.journeys.clear();travel.routes.push(Route{source:2,destination:1,ticks:1});
            let stock=core.physical.custody.containers.iter_mut().find(|row|row.place==Place::Stock{region:1,good:1}).unwrap();*stock=Container::new(stock.place,10,vec![Lot{ batch: None,item:None,good:1,quantity:3,freshness: Default::default(), expires_at:None}]).unwrap();
            core.physical.custody.containers.push(Container::new(Place::Person(2),10,vec![]).unwrap());core.physical.custody.containers.sort_by_key(|row|row.place);
            let mut snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,"hauling":{
                "policies":[{"person":2,"source":1,"destination":2,"good":1,"quantity":2,"willing":willing,"requires_request":true,"request_pressure_threshold":1}],
                "asking":[{"person":3,"carrier":2,"source":1,"destination":2,"good":1,"enabled":true,"retry_ticks":5,"request_lifetime":1}]
            }})).unwrap();
            if fear {snapshot.opinions=Some(serde_json::from_value(serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":[{"observer":2,"target":3,"trust":0,"fear":2}]})).unwrap());}
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();host.enable_schedule(250,1).unwrap();
            let initial=host.advance_continuous(0,&[]).unwrap();assert_eq!(initial.failure,None);
            assert!(initial.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingRequests(rows) if rows==&[3])));
            let moves=willing||fear;assert_eq!(initial.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingTransfers(rows) if rows.iter().any(|row|row.accepted))),moves);
            let state=host.snapshot();assert_eq!(state.hauling.as_ref().unwrap().requests.len(),1);
            if willing && !fear {
                let mut changed=state.clone(); let policy=&mut changed.hauling.as_mut().unwrap().policies[0]; policy.willing=false; policy.request_pressure_threshold=None;
                let mut withdrawn=CoreHost::resume(changed).unwrap(); let result=withdrawn.advance_continuous(250,&[]).unwrap();
                assert!(!result.events.iter().any(|event|matches!(event,game_economy::core_interval::CoreRunEvent::HaulingDepartures(_))));
                let view=withdrawn.snapshot(); assert_eq!(view.core.people.iter().find(|person|person.id==2).unwrap().region,Some(1));
            }

            let mut restored=CoreHost::resume(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap()).unwrap();
            let a=host.advance_continuous(2100,&[]).unwrap();let b=restored.advance_continuous(2100,&[]).unwrap();assert_eq!(a,b);assert_eq!(a.failure,None);
            let state=host.snapshot();assert_eq!(state,restored.snapshot());assert!(state.hauling.as_ref().unwrap().requests.is_empty());
            serde_json::to_value(state).unwrap()
        })
    }
    for (willing, fear) in [(true, false), (false, true), (false, false)] {
        assert_eq!(run(1, willing, fear), run(6, willing, fear));
    }
}

#[test]
#[ignore = "manual personal hauling request scaling benchmark"]
fn core_host_hauling_requests_benchmark() {
    use std::hash::{Hash, Hasher};
    let count = std::env::var("LEGACY_PEOPLE")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(50_000);
    let workers = std::env::var("LEGACY_WORKERS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!(count >= 4 && count.is_multiple_of(2));
    let fear = std::env::var_os("LEGACY_HAUL_REQUEST_FEAR").is_some();
    let mut core = fixture();
    let template = core.people[0].clone();
    core.people = (1..=count)
        .map(|id| {
            let mut row = template.clone();
            row.id = id;
            row
        })
        .collect();
    core.nutrition = None;
    core.pending_food.clear();
    let travel = core.travel.as_mut().unwrap();
    travel.journeys.clear();
    travel.routes.push(Route {
        source: 2,
        destination: 1,
        ticks: 1,
    });
    let pairs = (count - 2) / 2;
    let stock = core
        .physical
        .custody
        .containers
        .iter_mut()
        .find(|row| row.place == Place::Stock { region: 1, good: 1 })
        .unwrap();
    *stock = Container::new(
        stock.place,
        count,
        vec![Lot {
            batch: None,
            item: None,
            good: 1,
            quantity: pairs,
            freshness: Default::default(),
            expires_at: None,
        }],
    )
    .unwrap();
    core.physical.custody.containers.extend(
        (2..count)
            .step_by(2)
            .map(|person| Container::new(Place::Person(person), 10, vec![]).unwrap()),
    );
    core.physical
        .custody
        .containers
        .sort_by_key(|row| row.place);
    let policies:Vec<_>=(2..count).step_by(2).map(|person|serde_json::json!({"person":person,"source":1,"destination":2,"good":1,"quantity":1,"willing":!fear,"requires_request":true,"request_pressure_threshold":if fear {Some(1)} else {None}})).collect();
    let asking:Vec<_>=(2..count).step_by(2).map(|person|serde_json::json!({"person":person+1,"carrier":person,"source":1,"destination":2,"good":1,"enabled":true,"retry_ticks":5,"request_lifetime":3})).collect();
    let opinions = if fear {
        serde_json::json!({"rules":{"minimum":-10,"maximum":10,"initial":0,"fulfilled_gain":1,"default_loss":1},"records":(2..count).step_by(2).map(|person|serde_json::json!({"observer":person,"target":person+1,"trust":0,"fear":2})).collect::<Vec<_>>()})
    } else {
        serde_json::Value::Null
    };
    let snapshot: CoreHostSnapshot = serde_json::from_value(
        serde_json::json!({"core":core,"opinions":opinions,"hauling":{"policies":policies,"asking":asking}}),
    )
    .unwrap();
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .unwrap()
        .install(|| {
            let mut host = CoreHost::begin(snapshot, &[(1, 1)]).unwrap();
            let start = std::time::Instant::now();
            let askers = host.request_hauling_autonomously(&[]).unwrap();
            let result = host.haul_autonomously(&askers).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(askers.len(), pairs as usize);
            assert_eq!(result.transfers.len(), pairs as usize);
            assert!(result.transfers.iter().all(|row| row.accepted));
            let state = host.snapshot();
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&state).unwrap().hash(&mut hash);
            println!(
                "workers={workers} requests={pairs} elapsed={:.6} fingerprint={:016x}",
                elapsed.as_secs_f64(),
                hash.finish()
            );
        });
}

#[test]
fn newborns_can_inherit_personal_social_inclinations_without_relationships() {
    fn run(workers: usize, inherit: bool, enroll: bool, willing: bool) -> serde_json::Value {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(||{
            let mut core=fixture();core.people[1].region=Some(1);core.travel=None;core.nutrition=None;core.pending_food.clear();
            let snapshot:CoreHostSnapshot=serde_json::from_value(serde_json::json!({"core":core,
                "family":{"rules":{"adult_age":12,"min_work_age":12,"fertile_until":40,"gestation":3,"birth_spacing":8,"lifespan_min":50,"lifespan_max":70,"conception_one_in":1,"minimum_health":1,"maximum_hunger":100,"newborn_health":100,"mutation_per_million":0,"mutation_step":0,"enroll_births":enroll},
                    "members":[{"id":1,"age":20,"genome":{"sex":"Male","alleles":[[500,500],[500,500],[500,500],[500,500]]}},
                    {"id":2,"age":20,"genome":{"sex":"Female","alleles":[[500,500],[500,500],[500,500],[500,500]]},"pregnancy":{"father":1,"due":1}}],"next_id":3},
                "social":{"owner":{"inherit_births":inherit,"rules":{"interval":1,"min_health":1,"max_hunger":100,"familiarity_gain":1,"familiarity_max":10},"participants":[{"person":1,"willing":false},{"person":2,"willing":willing}]}}
            })).unwrap();
            let mut host=CoreHost::begin(snapshot,&[(1,1)]).unwrap();assert_eq!(host.progress(1000).unwrap(),1000);host.settle().unwrap();
            let state=host.snapshot();let social=&state.social.as_ref().unwrap().owner;
            let child=social.participants.iter().find(|row|row.person==3);
            if inherit&&enroll {assert_eq!(child.unwrap().willing,willing);} else {assert!(child.is_none());}
            assert!(!social.relationships.iter().any(|row|row.a==3||row.b==3));assert!(!social.pressures.iter().any(|row|row.person==3));
            let resumed=CoreHost::begin(serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap(),&[]).unwrap();
            assert_eq!(resumed.snapshot().social,state.social);
            serde_json::to_value(state).unwrap()
        })
    }
    for (inherit, enroll, willing) in [
        (true, true, true),
        (true, true, false),
        (false, true, true),
        (true, false, true),
    ] {
        assert_eq!(
            run(1, inherit, enroll, willing),
            run(6, inherit, enroll, willing)
        );
    }
}
