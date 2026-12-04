use game_economy::core_interval::{CoreChoiceOutcome, CoreHost, CoreRunEvent};
use std::path::Path;

#[test]
fn people_can_choose_local_gathering_or_set_out_using_the_same_food_report() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-food-search-activity-choice.toml");
    let run = |workers, quantum, steps: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut state = game_economy_cli::core_scenario(&scenario, &content)
                    .unwrap()
                    .snapshot();
                state.core.physical.tick_millis = quantum;
                let mut host = CoreHost::resume(state).unwrap();
                let mut departures = Vec::new();
                let mut harvests = Vec::new();
                let mut decisions = Vec::new();
                let mut reported = Vec::new();
                for &elapsed in steps {
                    let advance = host.advance_continuous(elapsed, &[]).unwrap();
                    assert_eq!(advance.failure, None);
                    for event in advance.events {
                        match event {
                            CoreRunEvent::FoodSearch(rows) => departures
                                .extend(rows.into_iter().map(|row| (row.person, row.departed))),
                            CoreRunEvent::ElapsedGathering { at_millis, events } => harvests
                                .extend(
                                    events
                                        .into_iter()
                                        .map(|row| (at_millis, row.person, row.quantity)),
                                ),
                            CoreRunEvent::ChosenFoodDepartures { at_millis, events } => {
                                reported.extend(events.into_iter().map(|row| {
                                    (
                                        at_millis,
                                        row.trip.person,
                                        row.trip.destination,
                                        row.trip
                                            .evidence
                                            .map(|record| (record.food, record.witness)),
                                        row.departed,
                                    )
                                }));
                            }
                            CoreRunEvent::PersonalChoices(rows) => {
                                decisions.extend(rows.into_iter().filter_map(|row| {
                                    let key = row.key.filter(|row| row.domain == 33)?;
                                    Some((row.actor, key.action, row.outcome))
                                }))
                            }
                            _ => (),
                        }
                    }
                    let saved = serde_json::to_vec(&host.snapshot()).unwrap();
                    host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
                }
                assert_eq!(host.core().person(1).unwrap().region, Some(1));
                assert_eq!(host.core().person(2).unwrap().region, Some(2));
                assert_eq!(departures, [(2, true)]);
                assert_eq!(harvests, [(0, 1, 1)]);
                assert_eq!(decisions, [(2, 2, CoreChoiceOutcome::Accepted)]);
                assert_eq!(reported, [(0, 2, 2, Some((12, 3)), true)]);
                let search = host.snapshot().food_search.unwrap().search;
                assert_eq!(search.people[0].next_review_millis, None);
                assert_eq!(search.people[1].next_review_millis, Some(83));
                (departures, harvests, decisions)
            })
    };
    assert_eq!(run(1, 37, &[62]), run(6, 119, &[5, 19, 32, 6]));
}
