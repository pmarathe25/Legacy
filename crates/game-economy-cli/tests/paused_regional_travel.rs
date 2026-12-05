use game_economy::core_interval::{
    CoreHost, CoreHostSnapshot, CoreRunEvent, ExpeditionEventKind, ExpeditionReturnReview,
};
use game_economy_player::interval::Player;
use std::path::Path;
use std::sync::Arc;

fn scene(label: &str) -> CoreHostSnapshot {
    let path = std::env::temp_dir().join(format!("legacy-travel-{label}-{}.toml", std::process::id()));
    std::fs::write(&path, r#"
seed = 7
tick_millis = 1000
travel_unit_millis = 100
decision_period_millis = 200
fatigue_rate_period_millis = 100
elapsed_fatigue = true
stock_capacity = 100
food_relief_divisor = 20

[rules]
hunger_per_tick = 0
meal_threshold = 5
starvation_threshold = 50
starvation_damage = 1
max_health = 100
carrying_capacity = 20
max_work_hunger = 20

[[regions]]
id = 1
stock = {}
[[regions]]
id = 2
stock = {}
[[regions]]
id = 3
stock = {}
[[routes]]
source = 1
destination = 2
ticks = 5
[[routes]]
source = 2
destination = 1
ticks = 5
[[routes]]
source = 2
destination = 3
ticks = 5

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = true

[fatigue.rules]
capacity = 30
baseline_gain = 1
work_gain = 2
travel_gain = 1
idle_recovery = 1
rest_recovery = 5
rest_at = 15
resume_at = 5
exhaustion_at = 25
exhaustion_damage = 1

[missions]
next_id = 1
entries = []
"#).unwrap();
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let loaded = game_economy_cli::core_scenario(&path, &content);
    std::fs::remove_file(path).unwrap();
    loaded.unwrap().snapshot()
}

#[test]
fn a_traveler_can_pause_midroute_and_resume_from_the_same_position() {
    let opening = scene("pause");
    let run = |workers, pauses: &[u64]| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = CoreHost::resume(opening.clone()).unwrap();
            let mut player = Player::new(&mut host, 1).unwrap();
            assert!(player.depart(2).unwrap());
            assert_eq!(player.advance(125).unwrap().failure, None);
            assert!(player.pause_travel(true).unwrap());
            assert!(!player.pause_travel(true).unwrap());
            let paused = player.view().unwrap().journey.unwrap();
            assert!(paused.paused);
            assert_eq!(paused.remaining, 4);
            assert_eq!(paused.progress_millis, 25);
            for &duration in pauses {
                assert_eq!(host.advance_continuous(duration, &[]).unwrap().failure, None);
                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            }
            let mut player = Player::new(&mut host, 1).unwrap();
            assert_eq!(player.view().unwrap().journey, Some(paused));
            assert!(player.pause_travel(false).unwrap());
            assert_eq!(player.advance(374).unwrap().failure, None);
            assert!(player.view().unwrap().person.region.is_none());
            assert_eq!(player.advance(1).unwrap().failure, None);
            let arrived = player.view().unwrap();
            assert_eq!(arrived.person.region, Some(2));
            assert!(arrived.journey.is_none());
            host.snapshot()
        })
    };
    assert_eq!(run(1, &[1_003]), run(6, &[17, 903, 83]));
    let choose_rest = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = CoreHost::resume(opening.clone()).unwrap();
            assert!(Player::new(&mut host, 1).unwrap().depart(2).unwrap());
            assert_eq!(host.advance_continuous(125, &[]).unwrap().failure, None);
            let mut state = host.snapshot();
            state.core.people[0].controlled = false;
            let profile = |domain| serde_json::from_value(serde_json::json!([{
                "id": 1, "idle": 0, "preferences": [{"domain": domain, "enabled": true, "bias": 100}]
            }])).unwrap();
            state.schedule.as_mut().unwrap().personal_choices = Some(Arc::new(profile(21)));
            let mut host = CoreHost::resume(state).unwrap();
            let pause = host.advance_continuous(76, &[]).unwrap();
            assert_eq!(pause.failure, None);
            let mut paused = host.snapshot();
            assert!(paused.core.travel.as_ref().unwrap().journeys[0].paused);
            assert_eq!(paused.core.travel.as_ref().unwrap().journeys[0].remaining, 3);
            paused.schedule.as_mut().unwrap().personal_choices = Some(Arc::new(profile(22)));
            let mut host = CoreHost::resume(paused).unwrap();
            assert_eq!(host.advance_continuous(199, &[]).unwrap().failure, None);
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            assert!(!host.snapshot().core.travel.as_ref().unwrap().journeys[0].paused);
            assert_eq!(host.advance_continuous(298, &[]).unwrap().failure, None);
            assert!(host.core().person(1).unwrap().region.is_none());
            assert_eq!(host.advance_continuous(1, &[]).unwrap().failure, None);
            assert_eq!(host.core().person(1).unwrap().region, Some(2));
            host.snapshot()
        })
    };
    assert_eq!(choose_rest(1), choose_rest(6));
}

#[test]
fn a_traveler_can_choose_to_end_an_expedition_midway_and_return_via_a_waypoint() {
    let opening = scene("turnaround");
    let run = |workers| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = CoreHost::resume(opening.clone()).unwrap();
            let mut traveler = Player::new(&mut host, 1).unwrap();
            traveler.plan_expedition(3, 500, None).unwrap();
            let departure = traveler.continue_expedition().unwrap();
            assert!(departure.iter().any(|event| event.kind == ExpeditionEventKind::OutboundLeg && event.region == 2));
            assert_eq!(traveler.advance(125).unwrap().failure, None);
            let decision = traveler.return_from_expedition().unwrap();
            assert!(decision.iter().any(|event| event.kind == ExpeditionEventKind::ReturnChosen && event.at_millis == 125));
            assert!(decision.iter().all(|event| event.kind != ExpeditionEventKind::ReturnLeg));
            assert_eq!(traveler.view().unwrap().journey.unwrap().destination, 2);
            let saved = serde_json::to_vec(&host.snapshot()).unwrap();
            let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            let mut traveler = Player::new(&mut host, 1).unwrap();
            assert_eq!(traveler.advance(375).unwrap().failure, None);
            assert_eq!(traveler.view().unwrap().person.region, Some(2));
            let returning = traveler.continue_expedition().unwrap();
            assert!(returning.iter().any(|event| event.kind == ExpeditionEventKind::ReturnLeg && event.region == 1));
            assert_eq!(traveler.advance(500).unwrap().failure, None);
            let returned = traveler.view().unwrap();
            assert_eq!(returned.person.region, Some(1));
            assert!(returned.expedition.is_none());
            host.snapshot()
        })
    };
    assert_eq!(run(1), run(6));
}

#[test]
fn autonomous_travelers_reconsider_their_outbound_plans_using_personal_values() {
    let opening = scene("autonomous-turnaround");
    let run = |workers, hunger, partitions: &[u64]| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut host = CoreHost::resume(opening.clone()).unwrap();
            let mut traveler = Player::new(&mut host, 1).unwrap();
            traveler.plan_expedition(3, 500, None).unwrap();
            traveler.continue_expedition().unwrap();
            assert_eq!(traveler.advance(125).unwrap().failure, None);
            let mut state = host.snapshot();
            state.core.people[0].controlled = false;
            state.core.people[0].hunger = hunger;
            state.expeditions.as_mut().unwrap().return_reviews = vec![ExpeditionReturnReview {
                person: 1,
                continue_value: 10,
                return_value: 2,
                hunger_weight: 5,
                fatigue_weight: 0,
            }];
            let mut host = CoreHost::resume(state).unwrap();
            let mut decisions = Vec::new();
            for &part in partitions {
                let progress = host.advance_continuous(part, &[]).unwrap();
                assert_eq!(progress.failure, None);
                decisions.extend(progress.events.into_iter().filter_map(|event| match event {
                    CoreRunEvent::Expeditions(rows) => Some(rows),
                    _ => None,
                }).flatten().filter(|row| row.kind == ExpeditionEventKind::ReturnChosen));
                let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            }
            assert_eq!(decisions.len(), usize::from(hunger != 0));
            if let Some(decision) = decisions.first() {
                assert_eq!(decision.at_millis, 200);
            }
            let state = host.snapshot();
            assert_eq!(state.core.travel.as_ref().unwrap().journeys[0].destination, 2);
            assert_eq!(host.advance_continuous(400, &[]).unwrap().failure, None);
            let state = host.snapshot();
            assert_eq!(state.core.travel.as_ref().unwrap().journeys[0].destination, if hunger == 0 { 3 } else { 1 });
            (state, decisions)
        })
    };
    assert_eq!(run(1, 4, &[76]), run(6, 4, &[17, 59]));
    run(6, 0, &[76]);
}
