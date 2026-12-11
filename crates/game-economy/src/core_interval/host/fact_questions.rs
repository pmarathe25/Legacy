//! Ground questions in a person's physical observations and actual meetings.
use super::*;
use game_economy_knowledge::inquiry::{
    Condition, Observation, Topic, Value,
    book::{Event, Notebooks},
};
use game_economy_local_transport::{Endpoint, walking};
use game_lots::Place;
use std::sync::Arc;

const STORE_TEMPERATURE: u32 = 1;

impl CoreHost {
    pub fn enable_personal_inquiry(&mut self, mut inquiry: Notebooks) -> Result<(), String> {
        let people = self.core.people.par_iter().map(|row| row.id).collect();
        let now = self.core.simulated_millis();
        inquiry.0.par_sort_unstable_by_key(|row| row.person);
        if !inquiry.validate(&people, now) {
            return Err("invalid personal inquiry state".into());
        }
        let social = self
            .social
            .as_mut()
            .filter(|social| social.elapsed.is_some())
            .ok_or("personal inquiry requires elapsed meetings")?;
        social.personal_inquiry = Some(Arc::new(inquiry));
        Ok(())
    }

    pub(super) fn observe_arrival_facts(&mut self, arrivals: &[walking::Event]) {
        let Some(inquiry) = self
            .social
            .as_ref()
            .and_then(|social| social.personal_inquiry.as_deref())
        else {
            return;
        };
        let now = self.core.simulated_millis();
        let mut observations: Vec<_> = arrivals
            .par_iter()
            .filter_map(|event| {
                if event.outcome != walking::Outcome::Arrived || !inquiry.tracks(event.person) {
                    return None;
                }
                let Endpoint::Store { id } = event.destination else {
                    return None;
                };
                let observer = self.core.person(event.person)?;
                let region = observer.region?;
                if observer.health == 0 {
                    return None;
                }
                Some(Observation {
                    topic: Topic {
                        subject: region,
                        property: STORE_TEMPERATURE,
                    },
                    condition: Condition {
                        location: id,
                        setting: 0,
                    },
                    value: Value::Quantity(i64::from(
                        self.core.physical.storage_celsius(Place::Inventory(id)),
                    )),
                    witness: event.person,
                    observed_at_millis: now,
                })
            })
            .collect();
        if observations.is_empty() {
            return;
        }
        observations.par_sort_unstable_by_key(|sample| (sample.witness, sample.condition));
        let inquiry = self
            .social
            .as_mut()
            .and_then(|social| social.personal_inquiry.as_mut())
            .expect("observing inquiry owner");
        Arc::make_mut(inquiry).observe(&observations);
    }

    pub(super) fn discuss_personal_facts(
        &mut self,
        meetings: &[game_social::Encounter],
    ) -> Vec<Event> {
        if meetings.is_empty() {
            return Vec::new();
        }
        let Some(social) = self.social.as_mut() else {
            return Vec::new();
        };
        let Some(inquiry) = social.personal_inquiry.as_mut() else {
            return Vec::new();
        };
        let now = self.core.simulated_millis();
        let people = &self.core.people;
        let speaks = |id| {
            people
                .binary_search_by_key(&id, |row| row.id)
                .ok()
                .is_some_and(|index| {
                    let person = &people[index];
                    person.health > 0 && !person.controlled
                })
        };
        let language = social.language.as_ref();
        let attitudes = self
            .opinions
            .as_ref()
            .map(game_opinions::Opinions::ordered_index);
        let pressure = |respondent, asker| {
            attitudes.as_ref().map_or(0, |view| {
                let (fear, obligation) = view.feelings(respondent, asker);
                fear.saturating_add(obligation)
            })
        };
        let trust = |asker, respondent| {
            attitudes
                .as_ref()
                .map_or(0, |view| view.trust(asker, respondent))
        };
        let contacts: Vec<_> = meetings
            .par_iter()
            .filter(|meeting| inquiry.tracks(meeting.a) && inquiry.tracks(meeting.b))
            .map(|meeting| (meeting.a, meeting.b))
            .collect();
        if contacts.is_empty() {
            return Vec::new();
        }
        Arc::make_mut(inquiry).converse(
            &contacts,
            now,
            |speaker, listener, topic| {
                speaks(speaker)
                    && speaks(listener)
                    && supply_questions::can_explain_place(
                        language,
                        speaker,
                        listener,
                        topic.subject,
                    )
            },
            pressure,
            trust,
        )
    }
}
