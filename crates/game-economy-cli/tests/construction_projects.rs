use game_economy::{
    construction_projects::{Event, Outcome},
    core_interval::{CoreHost, CoreRunEvent},
};
use game_lots::Place;
use std::{
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

const SCENE: &str = r#"
seed = 17
tick_millis = 1000
decision_period_millis = 250
elapsed_spoilage = true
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

[storage_climate]
ambient_celsius = 20
aging_rates = [{ from_celsius = -50, per_thousand = 1000 }]

[[people]]
id = 1
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = true
goods = { grain = 2 }

[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
controlled = true
goods = { grain = 3 }

[work_sites]

[[construction.blueprints]]
id = 1
name = "Cellar"
kind = "cellar"
capacity = 4
kit = "grain"
quantity = 4
salvage = 1
assembly_millis = 1475
storage = { capacity = 15, celsius = 7, walk_millis = 100 }
"#;

fn scene(config: &str) -> CoreHost {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "legacy-construction-project-{}-{}.toml",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, config).unwrap();
    let result = game_economy_cli::core_scenario(
        &path,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
    );
    std::fs::remove_file(path).unwrap();
    result.unwrap()
}

fn elapsed(host: &mut CoreHost, pieces: &[u64]) -> Vec<Event> {
    pieces
        .iter()
        .flat_map(|&step| {
            let result = host.advance_continuous(step, &[]).unwrap();
            assert_eq!(result.elapsed_millis, step);
            assert_eq!(result.failure, None);
            result.events.into_iter().flat_map(|event| match event {
                CoreRunEvent::ConstructionProjects(rows) => rows,
                _ => Vec::new(),
            })
        })
        .collect()
}

#[test]
fn partial_contributions_and_independent_work_resume_after_checkpoint() {
    let run = |workers, pieces: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(SCENE);
                let project = host.propose_controlled_project(1, 1).unwrap();
                assert_eq!(project.outcome, Outcome::Proposed);
                let site = project.site;
                assert!(host.build_controlled_site(1, 1).is_err());
                assert_eq!(
                    host.contribute_controlled_project(1, site, 2)
                        .unwrap()
                        .contributed,
                    Some(2)
                );
                assert_eq!(
                    host.contribute_controlled_project(2, site, 3)
                        .unwrap()
                        .contributed,
                    Some(2)
                );
                assert!(host.contribute_controlled_project(2, site, 1).is_err());
                assert!(host.snapshot().sites.unwrap().facilities.sites.is_empty());
                assert!(host.snapshot().local_transport.is_none());
                assert_eq!(
                    host.start_controlled_project_labor(1, site)
                        .unwrap()
                        .outcome,
                    Outcome::WorkStarted
                );
                assert!(host.start_controlled_project_labor(2, site).is_err());
                assert!(elapsed(&mut host, &[402]).is_empty());

                let checkpoint = serde_json::to_vec(&host.snapshot()).unwrap();
                let mut host =
                    CoreHost::resume(serde_json::from_slice(&checkpoint).unwrap()).unwrap();
                assert_eq!(
                    host.stop_controlled_project_labor(1).unwrap().at_millis,
                    402
                );
                assert_eq!(
                    host.construction_project(site).unwrap().remaining_millis,
                    1073
                );
                assert!(elapsed(&mut host, &[72]).is_empty());
                host.start_controlled_project_labor(2, site).unwrap();
                let events = elapsed(&mut host, pieces);
                assert_eq!(events.len(), 1);
                assert_eq!(events[0].outcome, Outcome::Completed);
                assert_eq!(events[0].at_millis, 1547);
                assert_eq!(events[0].actor, 2);
                let saved = host.snapshot();
                assert_eq!(saved.sites.as_ref().unwrap().facilities.sites[0].id, site);
                assert_eq!(saved.local_transport.as_ref().unwrap().stores.len(), 1);
                let custody = saved
                    .core
                    .physical
                    .custody
                    .containers
                    .iter()
                    .find(|container| container.place == Place::Site(site))
                    .unwrap();
                assert_eq!(custody.lots[0].quantity, 1);
                assert!(host.construction_project(site).is_none());
                CoreHost::resume(saved.clone()).unwrap();
                (events, serde_json::to_vec(&saved).unwrap())
            })
    };
    assert_eq!(run(1, &[1190]), run(6, &[21, 500, 553, 116]));
}

#[test]
fn unfinished_site_can_wait_for_material_after_its_labor_finishes() {
    let mut host = scene(
        &SCENE
            .replace("assembly_millis = 1475", "assembly_millis = 1000")
            .replace("salvage = 1", "salvage = 0"),
    );
    let site = host.propose_controlled_project(1, 1).unwrap().site;
    host.contribute_controlled_project(1, site, 2).unwrap();
    host.start_controlled_project_labor(2, site).unwrap();
    let events = elapsed(&mut host, &[1000, 1]);
    assert_eq!(events[0].at_millis, 1000);
    assert_eq!(events[0].outcome, Outcome::MaterialsMissing);
    let project = host.construction_project(site).unwrap();
    assert_eq!(project.remaining_millis, 0);
    assert_eq!(project.labor, None);
    host.contribute_controlled_project(2, site, 2).unwrap();
    host.start_controlled_project_labor(2, site).unwrap();
    let events = elapsed(&mut host, &[1]);
    assert_eq!(events[0].at_millis, 1001);
    assert_eq!(events[0].outcome, Outcome::Completed);
    let saved = host.snapshot();
    assert!(
        saved
            .core
            .physical
            .custody
            .containers
            .iter()
            .all(|container| container.place != Place::Site(site))
    );
    CoreHost::resume(saved).unwrap();
}

#[test]
fn autonomous_contributors_choose_independently_and_keep_a_shared_site_deterministic() {
    let config = SCENE
        .replace("controlled = true", "controlled = false")
        .replace("goods = { grain = 3 }", "goods = { grain = 2 }")
        .replace(
            "[work_sites]",
            r#"
[[people]]
id = 3
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false
goods = { grain = 8 }

[work_sites]
"#,
        );
    let config = format!(
        "{config}{}",
        r#"
[[construction.project_initiatives]]
person = 1
blueprint = 1
propose = true
contribute = true

[[construction.project_initiatives]]
person = 2
blueprint = 1
contribute = true
labor = true

[[construction.project_initiatives]]
person = 3
blueprint = 1
contribute = true
labor = true
min_affinity = 1
"#
    );
    let run = |workers, pieces: &[u64]| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut host = scene(&config);
                let events = elapsed(&mut host, pieces);
                assert_eq!(
                    events
                        .iter()
                        .map(|row| (row.outcome, row.actor, row.at_millis, row.contributed))
                        .collect::<Vec<_>>(),
                    vec![
                        (Outcome::Proposed, 1, 0, None),
                        (Outcome::Contributed, 1, 250, Some(2)),
                        (Outcome::Contributed, 2, 250, Some(2)),
                        (Outcome::WorkStarted, 2, 500, None),
                        (Outcome::Completed, 2, 1975, None),
                    ]
                );
                let saved = host.snapshot();
                assert_eq!(saved.sites.as_ref().unwrap().facilities.sites.len(), 1);
                (events, serde_json::to_vec(&saved).unwrap())
            })
    };
    assert_eq!(run(1, &[2200]), run(6, &[147, 103, 247, 1110, 593]));
}

#[test]
fn clearing_an_unfinished_site_leaves_deposits_recoverable() {
    use game_economy_player::interval::Player;
    let mut host = scene(SCENE);
    let site = Player::new(&mut host, 1)
        .unwrap()
        .propose_project(1)
        .unwrap()
        .site;
    let person = &mut Player::new(&mut host, 2).unwrap();
    person.contribute_project(site, 3).unwrap();
    assert!(person.abandon_project(site).is_err());
    person.work_on_project(site).unwrap();
    assert!(
        Player::new(&mut host, 1)
            .unwrap()
            .abandon_project(site)
            .is_err()
    );
    Player::new(&mut host, 2)
        .unwrap()
        .stop_project_work()
        .unwrap();
    assert_eq!(
        Player::new(&mut host, 1)
            .unwrap()
            .abandon_project(site)
            .unwrap()
            .outcome,
        Outcome::Abandoned
    );
    host = CoreHost::resume(host.snapshot()).unwrap();
    let snapshot = host.snapshot();
    assert!(snapshot.sites.unwrap().facilities.sites.is_empty());
    let custody = snapshot
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|holder| holder.place == Place::Site(site))
        .unwrap();
    let good = custody.lots[0].good;
    assert_eq!(custody.lots[0].quantity, 3);
    assert!(
        Player::new(&mut host, 2)
            .unwrap()
            .salvage(site, good, 3)
            .unwrap()
    );
    assert!(
        host.snapshot()
            .core
            .physical
            .custody
            .containers
            .iter()
            .all(|holder| holder.place != Place::Site(site))
    );
}

#[test]
fn losing_the_worker_preserves_material_and_only_credits_elapsed_work() {
    let mut host = scene(SCENE);
    let site = host.propose_controlled_project(1, 1).unwrap().site;
    host.contribute_controlled_project(2, site, 3).unwrap();
    host.start_controlled_project_labor(1, site).unwrap();
    assert!(elapsed(&mut host, &[401]).is_empty());
    let result = host.advance_continuous(30, &[1]).unwrap();
    assert_eq!(result.failure, None);
    assert!(result.events.iter().any(|event| matches!(event,
        CoreRunEvent::ConstructionProjects(rows) if rows.iter().any(|row| row.outcome == Outcome::WorkStopped && row.at_millis == 401)
    )));
    let project = host.construction_project(site).unwrap();
    assert_eq!(project.remaining_millis, 1074);
    assert!(project.labor.is_none());
    let saved = host.snapshot();
    let holder = saved
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|holder| holder.place == Place::Site(site))
        .unwrap();
    assert_eq!(holder.lots[0].quantity, 3);
}

#[test]
#[ignore = "manual elapsed construction scaling benchmark"]
fn project_scaling() {
    use std::hash::{Hash, Hasher};
    let count: u64 = std::env::var("LEGACY_PROJECTS")
        .ok()
        .map_or(20_000, |value| value.parse().unwrap());
    let concentrated = std::env::var_os("LEGACY_PROJECT_CONTEST").is_some();
    let completed = if concentrated { 1 } else { count };
    let config = SCENE.replace("quantity = 4", "quantity = 2").replace(
        "storage = { capacity = 15, celsius = 7, walk_millis = 100 }",
        "",
    );
    let mut state = scene(&config).snapshot();
    let mut person = state.core.people[0].clone();
    person.controlled = false;
    let mut physical = state
        .core
        .physical
        .custody
        .containers
        .iter()
        .find(|row| row.place == Place::Person(1))
        .unwrap()
        .clone();
    let owner = state.construction.as_mut().unwrap();
    let profile: game_economy::construction_projects::Initiative = serde_json::from_value(
        serde_json::json!({"person":1,"blueprint":1,"propose":true,"contribute":true,"labor":true}),
    )
    .unwrap();
    state.core.people.clear();
    state
        .core
        .physical
        .custody
        .containers
        .retain(|row| !matches!(row.place, Place::Person(_)));
    for id in 1..=count {
        person.id = id;
        physical.place = Place::Person(id);
        state.core.people.push(person.clone());
        state
            .core
            .physical
            .custody
            .containers
            .push(physical.clone());
        let mut choice = profile.clone();
        choice.person = id;
        choice.propose = !concentrated || id == 1;
        owner.project_initiatives.push(choice);
    }
    let mut expected = None;
    for workers in [1, 2, 4, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        let mut times = Vec::new();
        for _ in 0..3 {
            pool.install(|| {
                let mut host = CoreHost::resume(state.clone()).unwrap();
                let start = std::time::Instant::now();
                let events = elapsed(&mut host, &[2200]);
                times.push(start.elapsed());
                assert_eq!(events.len() as u64, completed * 4);
                let checkpoint = host.snapshot();
                assert_eq!(
                    checkpoint.sites.as_ref().unwrap().facilities.sites.len() as u64,
                    completed
                );
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                serde_json::to_vec(&(events, checkpoint))
                    .unwrap()
                    .hash(&mut hash);
                assert_eq!(*expected.get_or_insert(hash.finish()), hash.finish());
            });
        }
        times.sort_unstable();
        println!(
            "workers={workers} people={count} constructed={completed} concentrated={concentrated} elapsed={:.6} fingerprint={:016x}",
            times[1].as_secs_f64(),
            expected.unwrap()
        );
    }
}
