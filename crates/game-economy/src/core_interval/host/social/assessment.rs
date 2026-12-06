//! A listener can use their interpretation of a private conversation as social evidence.
use super::*;
use game_language::{Language, Meaning};
use game_opinions::PersonalChange;

impl CoreHost {
    pub(super) fn stage_spoken_assessments(
        &self,
        opening: &Language,
        next: &mut Language,
    ) -> Result<Vec<PersonalChange>, String> {
        let Some(opinions) = &self.opinions else {
            return Ok(Vec::new());
        };
        if !next.events.par_iter().any(|event| {
            matches!(event.meaning, Meaning::Person(subject) if subject != event.speaker && subject != event.listener)
        }) {
            return Ok(Vec::new());
        }
        let mut policies: Vec<_> = opinions
            .sensitivities
            .par_iter()
            .filter(|row| row.assessment_speech.is_some() || row.assessment_affinity.is_some())
            .collect();
        if policies.is_empty() {
            return Ok(Vec::new());
        }
        if policies
            .par_windows(2)
            .any(|rows| rows[0].person > rows[1].person)
        {
            policies.par_sort_unstable_by_key(|row| row.person);
        }
        let policy = |id| {
            if person(&self.core.people, id)?.controlled {
                return None;
            }
            policies
                .binary_search_by_key(&id, |row| row.person)
                .ok()
                .map(|index| policies[index])
        };
        let index = opinions.ordered_index();
        next.express_assessments(opening, self.core.seed, |speaker, subject| {
            policy(speaker)?
                .assessment_speech?
                .stance(index.affinity(speaker, subject))
        })?;
        let reactions = opinions.report_filter();
        Ok(next
            .events
            .par_iter()
            .filter_map(|event| {
                let favorable = event.assessment.as_ref()?.interpreted?;
                let Meaning::Person(subject) = event.interpreted? else {
                    return None;
                };
                if subject == event.speaker
                    || subject == event.listener
                    || reactions
                        .as_ref()
                        .is_some_and(|filter| !filter.accepts(event.listener, event.speaker))
                {
                    return None;
                }
                let reaction = policy(event.listener)?.assessment_affinity?;
                let affinity = if favorable {
                    reaction
                } else {
                    reaction.saturating_neg()
                };
                (affinity != 0).then_some(PersonalChange {
                    observer: event.listener,
                    target: subject,
                    trust: 0,
                    affinity,
                    fear: 0,
                    obligation: 0,
                })
            })
            .collect())
    }
}
