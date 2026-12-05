use game_nutrition::{FoodEffect, Nutrition, Person, Rules};

#[test]
fn dense_and_sparse_intake_update_the_same_reserves() {
    let state = Nutrition {
        rules: Rules {
            interval: 0,
            interval_millis: Some(100),
            health_effect_delay_millis: None,
            capacity: [9; 6],
            initial: [1; 6],
            metabolism: [0; 6],
            minimum: [0; 6],
            deficiency_damage: 0,
            scalar_meal: [0; 6],
            named: Default::default(),
        },
        people: (2..=120)
            .step_by(2)
            .map(|person| Person {
                person,
                reserves: [3; 6],
                named: vec![],
            })
            .collect(),
    };
    let intake: Vec<_> = (1..=80)
        .rev()
        .map(|person| FoodEffect {
            person,
            at: 0,
            at_millis: None,
            health: 0,
            nutrients: [7; 6],
            nutrient_source: None,
        })
        .collect();
    let mut dense = state.clone();
    dense.commit_intake(dense.prepare_intake(&intake, &[]));
    let mut sparse = state;
    for batch in intake.chunks(3) {
        sparse.commit_intake(sparse.prepare_intake(batch, &[]));
    }
    assert_eq!(dense, sparse);
    assert_eq!(dense.people.len(), 100);
    assert_eq!(dense.people[0].reserves, [8; 6]);
    assert_eq!(dense.people[1].reserves, [9; 6]);
    assert_eq!(dense.people[80].person, 82);
    assert_eq!(dense.people[80].reserves, [3; 6]);
}
