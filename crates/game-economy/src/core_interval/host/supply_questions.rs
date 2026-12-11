//! Meet in person to ask about remembered food or choose how to respond.
use super::*;
use game_economy_knowledge::{Knowledge, RecallIndex, Record, StockTime, queries};

struct Conversation<'a> {
    host: &'a CoreHost,
    knowledge: &'a Knowledge,
    language: Option<&'a game_language::Language>,
    attitudes: Option<game_opinions::Index<'a>>,
    recall: RecallIndex<'a>,
    now: StockTime,
}

impl Conversation<'_> {
    fn mind(&self, person: u64) -> Option<&game_economy_knowledge::Mind> {
        self.knowledge
            .minds
            .binary_search_by_key(&person, |row| row.person)
            .ok()
            .map(|index| &self.knowledge.minds[index])
    }
}

impl queries::EncounterView for Conversation<'_> {
    fn hunger(&self, person: u64) -> Option<u32> {
        let row = self.host.core.person(person)?;
        (!row.controlled && row.health > 0).then_some(row.hunger)
    }

    fn trust(&self, observer: u64, other: u64) -> i32 {
        self.attitudes
            .as_ref()
            .map_or(0, |view| view.trust(observer, other))
    }

    fn pressure(&self, observer: u64, other: u64) -> u64 {
        self.attitudes.as_ref().map_or(0, |view| {
            let (fear, obligation) = view.feelings(observer, other);
            fear.saturating_add(obligation)
        })
    }

    fn can_explain_region(&self, speaker: u64, listener: u64, region: u64) -> bool {
        can_explain_place(self.language, speaker, listener, region)
    }

    fn remember(&self, person: u64, region: u64) -> Option<Record> {
        let record = self
            .mind(person)?
            .records
            .iter()
            .find(|record| record.region == region)?;
        self.recall
            .remembers(person, record, self.now)
            .then(|| record.clone())
    }

    fn statement(&self, record: Record, speaker: u64, listener: u64) -> Record {
        record.stated_to(
            speaker,
            listener,
            self.mind(speaker).and_then(|mind| mind.misreport),
        )
    }
}

pub(super) fn can_explain_place(language: Option<&game_language::Language>, speaker: u64, listener: u64, region: u64) -> bool {
    let Some(language) = language else {
        return true;
    };
    let mind = |id| {
        language
            .minds
            .binary_search_by_key(&id, |row| row.person)
            .ok()
            .map(|index| &language.minds[index])
    };
    let (Some(source), Some(target)) = (mind(speaker), mind(listener)) else {
        return false;
    };
    let meaning = game_language::Meaning::Place(region);
    let Some(form) = source
        .words
        .binary_search_by_key(&meaning, |row| row.meaning)
        .ok()
        .map(|index| &source.words[index].sounds)
    else {
        return false;
    };
    if !source.speak || !target.hear {
        return false;
    }
    let mut readings = target.words.iter().filter(|word| word.sounds == *form);
    readings.next().is_some_and(|word| word.meaning == meaning) && readings.next().is_none()
}

impl CoreHost {
    pub fn enable_stock_questions(&mut self, questions: queries::Questions) -> Result<(), String> {
        let people = self.core.people.par_iter().map(|row| row.id).collect();
        let regions = self
            .core
            .physical
            .stock_view(self.core.physical.tick())?
            .regions()
            .iter()
            .copied()
            .collect();
        questions
            .validate(&people, &regions, self.core.simulated_millis())
            .map_err(str::to_owned)?;
        let Some(social) = self
            .social
            .as_mut()
            .filter(|social| social.elapsed.is_some())
        else {
            return Err("stock questions require elapsed meetings".into());
        };
        let Some(knowledge) = self.knowledge.as_mut() else {
            return Err("stock questions require personal knowledge".into());
        };
        knowledge.minds.par_sort_unstable_by_key(|row| row.person);
        social.stock_questions = Some(std::sync::Arc::new(questions));
        Ok(())
    }

    pub(super) fn stage_stock_questions(
        &self,
        meetings: &[game_social::Encounter],
        knowledge: Option<&mut Knowledge>,
    ) -> Result<Option<queries::Draft>, String> {
        let (Some(next), Some(questions)) = (
            knowledge,
            self.social
                .as_ref()
                .and_then(|social| social.stock_questions.as_deref()),
        ) else {
            return Ok(None);
        };
        if meetings.is_empty() {
            return Ok(None);
        }
        let opening = self.knowledge.as_ref().expect("staged stock memory");
        let now = self.stock_time();
        let view = Conversation {
            host: self,
            knowledge: opening,
            now,
            language: self
                .social
                .as_ref()
                .and_then(|social| social.language.as_ref()),
            attitudes: self
                .opinions
                .as_ref()
                .map(game_opinions::Opinions::ordered_index),
            recall: opening.recall_index(),
        };
        let draft = questions.prepare(meetings, self.core.simulated_millis(), &view);
        if draft.is_empty() {
            return Ok(None);
        }
        if !draft
            .events()
            .any(|event| matches!(event.outcome, queries::Outcome::Answered(_)))
        {
            return Ok(Some(draft));
        }
        let acceptance = self
            .opinions
            .as_ref()
            .and_then(game_opinions::Opinions::report_filter);
        let reports: Vec<_> = draft
            .events()
            .filter_map(|event| {
                let queries::Outcome::Answered(report) = &event.outcome else {
                    return None;
                };
                if acceptance
                    .as_ref()
                    .is_some_and(|view| !view.accepts(event.asker, event.request.respondent))
                {
                    return None;
                }
                Some((
                    event.asker,
                    report.clone(),
                    self.core.person(event.asker).and_then(|row| row.region),
                ))
            })
            .collect();
        if !reports.is_empty() {
            next.receive_reports_at_time(&reports, now)
                .map_err(str::to_owned)?;
        }
        Ok(Some(draft))
    }

    pub(super) fn publish_stock_questions(
        &mut self,
        draft: Option<queries::Draft>,
    ) -> Vec<queries::Event> {
        draft.map_or_else(Vec::new, |draft| {
            let owner = self
                .social
                .as_mut()
                .and_then(|social| social.stock_questions.as_mut())
                .expect("staged personal questions");
            draft.commit(std::sync::Arc::make_mut(owner))
        })
    }
}
