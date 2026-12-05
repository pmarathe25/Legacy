use game_economy::core_interval::CoreHostSnapshot;
use game_lots::Place;
use std::path::Path;

#[test]
fn a_seeded_world_builds_reachable_biomes_and_stocks_actual_founders() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let path = content.join("scenarios/economy-generated-world.toml");
    let build = |workers, seed| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                game_economy_cli::core_scenario_with_options(&path, &content, seed, None)
                    .unwrap()
                    .snapshot()
            })
    };
    let state = build(1, None);
    assert_eq!(state, build(6, Some(1701)));
    assert_ne!(state.core.travel, build(6, Some(14)).core.travel);
    assert_eq!(state.core.people.len(), 64);
    let travel = state.core.travel.as_ref().unwrap();
    assert_eq!(travel.routes.len(), 14);
    for destination in 2..=8 {
        let parents: Vec<_> = travel
            .routes
            .iter()
            .filter(|row| row.destination == destination && row.source < destination)
            .collect();
        assert_eq!(parents.len(), 1);
        let route = parents[0];
        assert!((60..=360).contains(&route.ticks));
        assert!(travel.routes.iter().any(|reverse| {
            reverse.source == route.destination
                && reverse.destination == route.source
                && reverse.ticks == route.ticks
        }));
    }

    let climates = &state
        .environment
        .as_ref()
        .unwrap()
        .thermal
        .as_ref()
        .unwrap()
        .climates;
    assert_eq!(climates.len(), 8);
    assert!(climates.iter().any(|climate| climate.ambient_celsius == 7));
    assert!(climates.iter().any(|climate| climate.ambient_celsius == 17));
    for climate in climates {
        let stock = |name| stock_in(&state, climate.region, name);
        let founders = state
            .core
            .people
            .iter()
            .filter(|person| person.region == Some(climate.region))
            .count() as u64;
        let (timber, grain) = match climate.ambient_celsius {
            7 => (20, 12),
            17 => (60, 25),
            temperature => panic!("unexpected biome temperature {temperature}"),
        };
        assert_eq!(stock("timber"), timber);
        assert_eq!(stock("grain"), grain * founders);
        let node = state
            .gathering
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .find(|node| node.region == climate.region)
            .unwrap();
        assert_eq!(
            node.capacity,
            if climate.ambient_celsius == 7 { 35 } else { 80 }
        );
    }
    assert!(state.agreements.is_none());
    assert!(state.opinions.is_none());
    let saved = serde_json::to_vec(&state).unwrap();
    let mut resumed =
        game_economy::core_interval::CoreHost::resume(serde_json::from_slice(&saved).unwrap())
            .unwrap();
    assert_eq!(resumed.snapshot(), state);
    assert_eq!(
        resumed.advance_continuous(60_000, &[]).unwrap().failure,
        None
    );

    let mut manual = resumed.snapshot();
    manual.core.people[0].controlled = true;
    let region = manual.core.people[0].region.unwrap();
    let node = manual
        .gathering
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|node| node.region == region)
        .unwrap()
        .clone();
    let mut resumed = game_economy::core_interval::CoreHost::resume(manual).unwrap();
    let mut player = game_economy_player::interval::Player::new(&mut resumed, 1).unwrap();
    assert_eq!(player.gather(node.id).unwrap().unwrap().quantity, 4);
    assert_eq!(player.advance(120_000).unwrap().failure, None);
    let state = resumed.snapshot();
    let after = state
        .gathering
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find(|row| row.id == node.id)
        .unwrap();
    assert_eq!(after.available, node.available - 3);
}

fn stock_in(state: &CoreHostSnapshot, region: u64, name: &str) -> u64 {
    let good = state
        .core
        .physical
        .goods
        .iter()
        .find(|good| good.name == name)
        .unwrap()
        .id;
    let place = Place::Stock { region, good };
    state
        .core
        .physical
        .custody
        .containers
        .iter()
        .filter(|row| row.place == place)
        .flat_map(|row| &row.lots)
        .map(|lot| lot.quantity)
        .sum()
}
