use game_agreements::{Decision, Delivery, Proposal};
use game_autowork::requests::{ElapsedLifetime, Request};
use game_economy::core_interval::{CoreHost, CoreRunEvent, WorkTermsTransition};
use std::path::Path;

#[test]
fn remembered_work_and_gifts_can_inspire_terms_that_each_person_can_reconsider() {
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let scenario = content.join("scenarios/economy-elapsed-work-practices.toml");
    let run = |workers, quantum, steps: &[u64], deliver: bool| {
        rayon::ThreadPoolBuilder::new().num_threads(workers).build().unwrap().install(|| {
            let mut state = game_economy_cli::core_scenario(&scenario, &content).unwrap().snapshot();
            state.core.physical.tick_millis = quantum;
            let bread = state.core.physical.goods.iter().find(|good| good.name == "bread").unwrap().id;
            let fixture = state.core.physical.recipes.iter_mut().find(|recipe| recipe.name == "fixture-tool").unwrap();
            fixture.ticks = 2;
            let recipe = fixture.id;
            let requests = state.autowork.as_mut().unwrap().requests.as_mut().unwrap();
            let ordinary = Request { id: 1, requester: 2, worker: 1, region: 1, recipe, created_at: 0,
                expires: 0, elapsed: Some(ElapsedLifetime { posted_at: 0, ends_at: 110 }) };
            requests.next_id = 2;
            requests.register_elapsed_requests(std::slice::from_ref(&ordinary));
            requests.pending.push(ordinary);
            let mut host = CoreHost::resume(state).unwrap();
            let opening = host.advance_continuous(11, &[]).unwrap();
            assert_eq!(opening.failure, None);
            let ids = host.propose_agreements(&[Proposal { debtor: 2, creditor: 1, good: bread,
                quantity: 1, due: 100 }]).unwrap();
            let contract = ids[0];
            host.decide_agreements(&[Decision { contract, actor: 1, accept: true }]).unwrap();
            let gifts = host.deliver_agreements(&[Delivery { contract, actor: 2, quantity: 1 }]).unwrap();
            assert!(gifts[0].accepted);

            let mut transitions = Vec::new();
            let mut diagnostic = opening.events;
            for &step in steps {
                let advance = host.advance_continuous(step, &[]).unwrap();
                assert_eq!(advance.failure, None);
                for event in advance.events {
                    if let CoreRunEvent::ElapsedWorkTerms { at_millis, events } = event {
                        transitions.extend(events.into_iter().map(|event| (at_millis, event)));
                    } else if matches!(event, CoreRunEvent::Requests(_) | CoreRunEvent::Work(_) | CoreRunEvent::ElapsedEncounters { .. }) {
                        diagnostic.push(event);
                    }
                }
                let mut snapshot = host.snapshot();
                if !deliver && snapshot.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work.as_ref().unwrap().engagement.is_some() {
                    let minds = &mut snapshot.giving.as_mut().unwrap().practices.as_mut().unwrap().minds;
                    std::sync::Arc::make_mut(minds[1].work.as_mut().unwrap()).willing = false;
                }
                host = CoreHost::resume(serde_json::from_slice(&serde_json::to_vec(&snapshot).unwrap()).unwrap()).unwrap();
            }
            let final_state = host.snapshot();
            let mind = &final_state.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[0];
            let experiences = &mind.work.as_ref().unwrap().experiences;
            assert!(transitions.iter().any(|(when, row)| matches!(row, WorkTermsTransition::Proposed { terms }
                if *when == 166 && terms.created == 166 && terms.expires == 661 && terms.good == bread && terms.quantity == 1 && terms.recipe == recipe)),
                "terms={transitions:?} evidence={diagnostic:?} requests={:?} work={:?}",
                final_state.autowork.as_ref().unwrap().requests.as_ref().unwrap().memories,
                final_state.giving.as_ref().unwrap().practices.as_ref().unwrap().minds[1].work);
            assert!(transitions.iter().any(|(when, row)| *when == 249 && matches!(row,
                WorkTermsTransition::Responded { actor: 1, author: 2, approved: true, .. })), "{transitions:?}");
            let experience = experiences.iter().find(|experience| experience.request == 2).unwrap();
            assert!(experience.started >= 249);
            assert!(experience.completed.is_some());
            assert!(experience.assessed);
            assert_eq!(experience.received, u64::from(deliver));
            let opinions = final_state.opinions.as_ref().unwrap().index();
            assert_eq!(opinions.trust(1, 2), if deliver { 3 } else { -2 });
            assert_eq!(opinions.affinity(1, 2), if deliver { 0 } else { 3 });
            assert_eq!(transitions.iter().filter(|(_, row)| matches!(row,
                WorkTermsTransition::Gift { request: 2, gift } if gift.giver == 2 && gift.recipient == 1)).count(), usize::from(deliver));
            (experience.clone(), transitions)
        })
    };
    assert_eq!(
        run(1, 37, &[240, 180], true),
        run(6, 119, &[4, 236, 54, 126], true)
    );
    run(4, 119, &[240, 180], false);
}
