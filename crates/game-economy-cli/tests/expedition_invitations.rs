use game_economy::core_interval::{CoreHost, ExpeditionReplyKind};

#[test]
fn joining_a_trip_and_keeping_its_rendezvous_are_two_personal_choices() {
    use game_economy::core_interval::{CoreRunEvent, ExpeditionEventKind};
    let simulate = |workers, join_rendezvous, join_return| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let template = std::fs::read_to_string(root.join("content/scenarios/economy-core-player.toml")).unwrap();
            let mut source = template.split_once("[hauling]").unwrap().0
                .replace("controlled = true", "controlled = false");
            source.push_str(r#"
[[people]]
id = 2
region = 1
health = 100
hunger = 0
willing_to_work = false
seek_meals = false

[missions]
next_id = 2
entries = [{ id = 1, person = 1, origin = 1, destination = 2, visit_ticks = 8, phase = "ready" }]

[[expedition_departures]]
person = 1
after_millis = 1000

[[expedition_rendezvous]]
person = 1
group = 82
minimum_companions = 1
wait_millis = 3000

[[expedition_return_rendezvous]]
person = 1
group = 83
minimum_companions = 1
wait_millis = 5000

[[expedition_invitation_initiatives]]
person = 1
companions = [{ person = 2, value = 10 }]

[[expedition_invitation_preferences]]
person = 2
destination = 2
willing = true
return_after_visit = true
"#);
            if join_rendezvous {
                source.push_str("rendezvous = { minimum_companions = 0, wait_millis = 0 }\n");
            }
            if join_return {
                source.push_str("return_rendezvous = { minimum_companions = 1, wait_millis = 5000 }\n");
            }
            let path = std::env::temp_dir().join(format!("legacy-invited-rendezvous-{}-{join_rendezvous}-{join_return}.toml", std::process::id()));
            std::fs::write(&path, source).unwrap();
            let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
            std::fs::remove_file(path).unwrap();
            let mut host = loaded.unwrap();
            let opening = host.advance_continuous(173, &[]).unwrap();
            assert_eq!(opening.failure, None);
            assert_eq!(host.expedition(2).unwrap().rendezvous.is_some(), join_rendezvous);
            assert_eq!(host.expedition(2).unwrap().return_rendezvous.map(|choice| choice.group), join_return.then_some(83));
            let saved = serde_json::to_vec(&host.snapshot()).unwrap();
            let mut host = CoreHost::resume(serde_json::from_slice(&saved).unwrap()).unwrap();
            let run = host.advance_continuous(19828, &[]).unwrap();
            assert_eq!(run.failure, None);
            let events: Vec<_> = run.events.into_iter().filter_map(|event| match event {
                CoreRunEvent::Expeditions(rows) => Some(rows),
                _ => None,
            }).flatten().collect();
            let departures: Vec<_> = events.iter().filter(|row| row.kind == ExpeditionEventKind::OutboundLeg)
                .map(|row| (row.person, row.at_millis)).collect();
            assert_eq!(departures, if join_rendezvous { vec![(1, 1000), (2, 1000)] } else { vec![(2, 1000), (1, 3000)] });
            assert_eq!(events.iter().filter(|row| matches!(row.kind, ExpeditionEventKind::CompanionsDeparted { group: 82, companions: 1 })).count(), if join_rendezvous { 2 } else { 0 });
            assert_eq!(events.iter().filter(|row| matches!(row.kind, ExpeditionEventKind::CompanionsDeparted { group: 83, companions: 1 })).count(), if join_return { 2 } else { 0 });
            events
        })
    };
    for join_rendezvous in [false, true] {
        for join_return in [false, true] {
            assert_eq!(simulate(1, join_rendezvous, join_return), simulate(6, join_rendezvous, join_return));
        }
    }
}

#[test]
fn autonomous_invitations_arbitrate_by_the_recipients_own_preferences() {
    use game_economy::core_interval::{CoreRunEvent, ExpeditionEventKind};
    let simulate = |workers, willing, obligation| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let template = std::fs::read_to_string(root.join("content/scenarios/economy-core-player.toml")).unwrap();
            let mut source = template.split_once("[hauling]").unwrap().0.replace("controlled = true", "controlled = false");
            for id in 2..=3 {
                source.push_str(&format!("\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = false\n"));
            }
            source.push_str(&format!(r#"
[[expedition_invitation_preferences]]
person = 2
destination = 2
willing = {willing}
return_after_visit = true

[[expedition_departures]]
person = 1
after_millis = 1000

[[expedition_invitation_initiatives]]
person = 1
companions = [{{ person = 2, value = 20 }}]

[[expedition_invitation_initiatives]]
person = 3
companions = [{{ person = 2, value = 30 }}]

[opinions.rules]
minimum = -100
maximum = 100
initial = 0
fulfilled_gain = 1
default_loss = 1
affinity = {{ limit = 100 }}

[[opinions.records]]
observer = 2
target = 1
trust = 0
affinity = 10
obligation = {obligation}

[[opinions.records]]
observer = 2
target = 3
trust = 0
affinity = -7

[missions]
next_id = 3
pressure_threshold = 3
entries = [
    {{ id = 1, person = 1, origin = 1, destination = 2, visit_ticks = 2, phase = "ready" }},
    {{ id = 2, person = 3, origin = 1, destination = 2, visit_ticks = 3, phase = "ready" }},
]
"#));
            let path = std::env::temp_dir().join(format!("legacy-npc-invitation-{}.toml", std::process::id()));
            std::fs::write(&path, source).unwrap();
            let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
            std::fs::remove_file(path).unwrap();
            let mut host = loaded.unwrap();
            let run = host.advance_continuous(57, &[]).unwrap();
            assert_eq!(run.failure, None);
            let expected = if willing { ExpeditionReplyKind::Joined } else if obligation >= 3 { ExpeditionReplyKind::JoinedUnderPressure } else { ExpeditionReplyKind::Declined };
            let receipts: Vec<_> = run.events.iter().filter_map(|row| {
                if let CoreRunEvent::Expeditions(events) = row { Some(events) } else { None }
            }).flatten().filter_map(|event| {
                if let ExpeditionEventKind::Invitation { recipient, response, .. } = event.kind {
                    Some((event.person, recipient, response))
                } else { None }
            }).collect();
            assert_eq!(receipts, [(1, 2, Some(expected))]);
            if expected == ExpeditionReplyKind::Declined {
                assert!(host.expedition(2).is_none());
            } else {
                let joined = host.expedition(2).unwrap();
                assert_ne!(joined.id, 1);
                assert_eq!(joined.visit_millis, 2000);
                assert_eq!(joined.depart_after_millis, Some(1_000));
                assert_eq!(joined.stage, game_economy::core_interval::ExpeditionStage::Ready);
                assert!(joined.head_home);
            }
            assert_eq!(host.expedition(1).unwrap().stage, game_economy::core_interval::ExpeditionStage::Ready);
            assert!(host.expedition(3).is_some());
            let snapshot = host.snapshot();
            let mut resumed = CoreHost::resume(serde_json::from_value(serde_json::to_value(&snapshot).unwrap()).unwrap()).unwrap();
            let run = host.advance_continuous(1943, &[]).unwrap();
            assert_eq!(run.failure, None);
            let departures: Vec<_> = run.events.iter().filter_map(|row| {
                if let CoreRunEvent::Expeditions(events) = row { Some(events) } else { None }
            }).flatten().filter_map(|event| {
                matches!(event.kind, ExpeditionEventKind::OutboundLeg)
                    .then_some((event.person, event.at_millis))
            }).collect();
            assert!(departures.contains(&(1, 1_000)));
            assert_eq!(departures.contains(&(2, 1_000)), expected != ExpeditionReplyKind::Declined);
            assert_eq!(resumed.advance_continuous(1943, &[]).unwrap().failure, None);
            assert_eq!(host.snapshot(), resumed.snapshot());
            serde_json::to_value(host.snapshot()).unwrap()
        })
    };
    for (willing, obligation) in [(true, 0), (false, 0), (false, 4)] {
        assert_eq!(
            simulate(1, willing, obligation),
            simulate(4, willing, obligation)
        );
    }
}

#[test]
fn invitees_choose_distinct_itineraries_and_can_decline_or_leave() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let template =
        std::fs::read_to_string(root.join("content/scenarios/economy-core-player.toml")).unwrap();
    let mut source = template.split_once("[hauling]").unwrap().0.to_owned();
    for id in 2..=5 {
        source.push_str(&format!(
            "\n[[people]]\nid = {id}\nregion = 1\nhealth = 100\nhunger = 0\nwilling_to_work = false\nseek_meals = false\ncontrolled = {}\n",
            id == 4,
        ));
    }
    source.push_str(
        r#"
[[expedition_invitation_preferences]]
person = 2
destination = 2
willing = true
return_after_visit = true

[opinions.rules]
minimum = -100
maximum = 100
initial = 0
fulfilled_gain = 1
default_loss = 1

[[opinions.records]]
observer = 3
target = 1
trust = 0
obligation = 4

[missions]
next_id = 1
entries = []
pressure_threshold = 3
"#,
    );
    let path = std::env::temp_dir().join(format!("legacy-invitation-{}.toml", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let loaded = game_economy_cli::core_scenario(&path, &root.join("content"));
    std::fs::remove_file(path).unwrap();
    let mut host = loaded.unwrap();
    host.plan_controlled_expedition(1, 2, 150, None).unwrap();
    host.schedule_controlled_departure(1, 1_000).unwrap();
    assert_eq!(
        host.invite_controlled_expedition(1, 2)
            .unwrap()
            .response
            .unwrap()
            .response,
        ExpeditionReplyKind::Joined
    );
    assert_eq!(
        host.invite_controlled_expedition(1, 3)
            .unwrap()
            .response
            .unwrap()
            .response,
        ExpeditionReplyKind::JoinedUnderPressure
    );
    assert_eq!(
        host.invite_controlled_expedition(1, 5)
            .unwrap()
            .response
            .unwrap()
            .response,
        ExpeditionReplyKind::Declined
    );
    assert!(host.expedition(5).is_none());
    assert!(host.expedition(2).unwrap().head_home);
    assert!(!host.expedition(3).unwrap().head_home);
    let offered = host.invite_controlled_expedition(1, 4).unwrap();
    assert!(offered.response.is_none());
    assert_eq!(offered.invitation.depart_after_millis, Some(1_000));
    assert!(host.expedition(4).is_none());

    let checkpoint = |host: &CoreHost| {
        CoreHost::resume(
            serde_json::from_str(&serde_json::to_string(&host.snapshot()).unwrap()).unwrap(),
        )
        .unwrap()
    };
    let mut host = checkpoint(&host);
    assert_eq!(
        host.expedition_invitations(4).unwrap(),
        [offered.invitation]
    );
    assert!(
        host.reply_controlled_expedition(1, offered.invitation.id, true)
            .is_err()
    );
    assert_eq!(
        host.reply_controlled_expedition(4, offered.invitation.id, false)
            .unwrap()
            .response,
        ExpeditionReplyKind::Declined
    );
    let mut host = checkpoint(&host);
    let other_offer = host.invite_controlled_expedition(1, 4).unwrap();
    assert!(other_offer.invitation.id > offered.invitation.id);
    let accepted = host
        .reply_controlled_expedition(4, other_offer.invitation.id, true)
        .unwrap();
    assert_eq!(accepted.response, ExpeditionReplyKind::Joined);
    assert_ne!(
        accepted.joined_itinerary,
        Some(other_offer.invitation.itinerary)
    );
    host.schedule_controlled_departure(4, 0).unwrap();
    assert_eq!(host.expedition(4).unwrap().depart_after_millis, None);
    assert_eq!(host.expedition(1).unwrap().depart_after_millis, Some(1_000));
    assert_eq!(host.expedition(2).unwrap().depart_after_millis, Some(1_000));
    host.abandon_controlled_expedition(4).unwrap();
    assert!(host.expedition(4).is_none());
    assert!(host.expedition(1).is_some());
    assert!(host.expedition(2).is_some());
}
