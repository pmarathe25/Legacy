use game_economy::core_interval::{
    CoreChoiceIntent, CoreChoiceOutcome, CoreHost, CoreRunEvent, DecisionPhase,
};
use serde_json::json;
use std::path::Path;

#[test]
fn a_stale_meal_does_not_consume_food_after_the_chooser_changes_state() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-meal-during-work.toml");
    let run = |workers, quantum| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let barley = state
                    .core
                    .physical
                    .goods
                    .iter()
                    .find(|row| row.name == "barley")
                    .unwrap();
                let good = barley.id;
                let quantity = barley.food.as_ref().unwrap().portion;
                let selected = |person| -> CoreChoiceIntent {
                    serde_json::from_value(json!({
                        "actor": person,
                        "key": {"domain": 7, "action": good},
                        "meal_value": 10,
                        "movement": {
                            "id": 0, "from": {"kind": "person", "id": person}, "to": null,
                            "good": good, "quantity": quantity, "item": null, "batch": null,
                        },
                    }))
                    .unwrap()
                };
                state.core.people[1].hunger = 20;
                let schedule = state.schedule.as_mut().unwrap();
                for profile in std::sync::Arc::make_mut(schedule.personal_choices.as_mut().unwrap())
                {
                    if let Some(preference) =
                        profile.preferences.iter_mut().find(|row| row.domain == 7)
                    {
                        preference.bias = 0;
                    }
                }
                schedule.phase = DecisionPhase::ChosenMeal {
                    meal_people: Vec::new(),
                    intents: vec![selected(1), selected(2)].into(),
                    remaining: 0,
                };
                let saved = serde_json::to_vec(&state).unwrap();
                let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                let result = host.advance_continuous(1, &[]).unwrap();
                assert_eq!(result.failure, None);
                let meals: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::Meals(rows) => Some(rows.iter().copied()),
                        _ => None,
                    })
                    .flatten()
                    .collect();
                let outcomes: Vec<_> = result
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        CoreRunEvent::PersonalChoices(rows) => {
                            Some(rows.iter().map(|row| (row.actor, row.outcome)))
                        }
                        _ => None,
                    })
                    .flatten()
                    .collect();
                assert_eq!(meals, [(1, good)]);
                assert_eq!(
                    outcomes,
                    [
                        (1, CoreChoiceOutcome::Accepted),
                        (2, CoreChoiceOutcome::Stale)
                    ]
                );
                assert_eq!(host.core().person(2).unwrap().hunger, 20);
                (meals, outcomes)
            })
    };
    assert_eq!(run(1, 37), run(6, 119));
}
