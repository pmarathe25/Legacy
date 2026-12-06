//! Compose and interpret a page through personal phonemes and marks.
use super::*;
use crate::writing::{EditionMode, EditionPreference, EditionSource};
use std::cmp::Reverse;
use std::collections::HashSet;
mod editions;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreWorkInscription {
    pub person: u64,
    pub words: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreWorkObservation {
    pub item: u64,
    pub surface: Option<u32>,
    pub forms: Vec<CoreMarkObservation>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CoreWorkEdition {
    pub person: u64,
    pub item: u64,
    pub at_millis: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surface: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub improvised: bool,
    pub glyphs: Vec<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<EditionSource>,
}

impl CoreHost {
    pub fn inscribe_work(
        &mut self,
        choices: &[CoreWorkInscription],
    ) -> Result<Vec<(u64, Option<u64>)>, String> {
        if choices.is_empty() {
            return Ok(Vec::new());
        }
        if choices
            .par_windows(2)
            .any(|pair| pair[0].person >= pair[1].person)
        {
            return Err("invalid composition choices".into());
        }
        let forms = self.personal_glyph_forms()?;
        let pages = choices
            .par_iter()
            .map(|choice| {
                if !(2..=crate::writing::MAX_WORK_FORMS).contains(&choice.words.len()) {
                    return Err("a work requires between two and sixteen marked forms");
                }
                let page = work_marks(forms, choice.person, &choice.words)
                    .ok_or("writer has no chosen marks for a term in the work")?;
                Ok((choice.person, page))
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.write_glyph_pages(pages)
    }

    pub fn observe_written_work(
        &self,
        person: u64,
        item: u64,
    ) -> Result<CoreWorkObservation, String> {
        let page = self.held_written_page(person, item)?;
        let work = page.work.as_ref().ok_or("page has no composed work")?;
        let forms = work
            .forms
            .iter()
            .map(|marks| self.interpret_marks(person, marks))
            .collect();
        Ok(CoreWorkObservation {
            item,
            surface: page.surface,
            forms,
        })
    }

    pub(in crate::core_interval::host) fn compose_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<Vec<CoreWorkEdition>, String> {
        let Some(owner) = self
            .writing
            .as_ref()
            .filter(|owner| !owner.compositions.is_empty())
        else {
            return Ok(Vec::new());
        };
        let forms = self.personal_glyph_forms()?;
        let language = self
            .social
            .as_ref()
            .and_then(|owner| owner.language.as_ref())
            .expect("writing forms require personal language");
        let busy = self.writing_busy(blocked);
        let now = self.core.simulated_millis();
        let turn = self.core.decision_time_key();
        let opinions = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
        let pages = owner
            .compositions
            .par_iter()
            .filter_map(|intent| {
                if intent.completed
                    || intent.value <= intent.idle
                    || busy.binary_search(&intent.person).is_ok()
                {
                    return None;
                }
                let actor = self.core.person(intent.person)?;
                if actor.controlled || actor.health == 0 || actor.region.is_none() {
                    return None;
                }
                if self
                    .pastimes
                    .as_ref()
                    .is_some_and(|pastimes| pastimes.session(actor.id).is_some())
                {
                    return None;
                }
                let competing_value = self.pastimes.as_ref().and_then(|pastimes| {
                    pastimes.preferred_value(actor.id, now, |activity| {
                        self.pastime_ready(actor.id, activity, true)
                    })
                });
                if competing_value.is_some_and(|value| value >= intent.value) {
                    return None;
                }
                let affinity = |other| {
                    opinions
                        .as_ref()
                        .map_or(0, |index| index.affinity(intent.person, other))
                };
                let glyphs = if let Some(style) = intent.edition {
                    if !self.can_inscribe_current_surface(intent.person) {
                        return None;
                    }
                    editions::choose(self, owner, language, intent.person, style, affinity)?
                } else if let Some(style) = intent.improvisation {
                    let index = language
                        .minds
                        .binary_search_by_key(&intent.person, |row| row.person)
                        .ok()?;
                    improvised_work(
                        forms,
                        &language.minds[index].words,
                        intent,
                        style,
                        self.core.seed,
                        turn,
                        affinity,
                    )?
                } else if intent.topics.is_empty() {
                    work_marks(forms, intent.person, &intent.words)?
                } else {
                    let index = language
                        .minds
                        .binary_search_by_key(&intent.person, |row| row.person)
                        .ok()?;
                    let words = &language.minds[index].words;
                    let marked = intent
                        .topics
                        .iter()
                        .map(|meaning| {
                            let index = words
                                .binary_search_by_key(meaning, |word| word.meaning)
                                .ok()?;
                            forms
                                .marks(intent.person, &words[index].sounds)
                                .map(<[u32]>::to_vec)
                        })
                        .collect::<Option<Vec<_>>>()?;
                    GlyphPage::Work(marked, None)
                };
                Some((intent.person, glyphs))
            })
            .collect::<Vec<_>>();
        let results = self.write_glyph_pages(pages)?;
        let writing = self.writing.as_mut().expect("composition owner exists");
        let receipts: Vec<_> = results
            .into_iter()
            .filter_map(|(person, item)| {
                let item = item?;
                let page = writing.page(item).expect("accepted edition exists");
                let work = page.work.as_ref().expect("edition has physical marks");
                Some(CoreWorkEdition {
                    person,
                    item,
                    at_millis: now,
                    surface: page.surface,
                    improvised: writing
                        .compositions
                        .binary_search_by_key(&person, |row| row.person)
                        .ok()
                        .is_some_and(|index| writing.compositions[index].improvisation.is_some()),
                    glyphs: work.forms.clone(),
                    source: work.source,
                })
            })
            .collect();
        if !receipts.is_empty() {
            Arc::make_mut(&mut writing.compositions)
                .par_iter_mut()
                .for_each(|intent| {
                    if receipts
                        .binary_search_by_key(&intent.person, |row| row.person)
                        .is_ok()
                    {
                        intent.completed = true;
                    }
                });
        }
        Ok(receipts)
    }
}

fn improvised_work(
    forms: &game_language::writing::Writing,
    words: &[game_language::Word],
    intent: &crate::writing::Composition,
    style: crate::writing::Improvisation,
    seed: u64,
    turn: u64,
    affinity: impl Fn(u64) -> i32,
) -> Option<GlyphPage> {
    let mut candidates: Vec<_> = words
        .iter()
        .enumerate()
        .filter_map(|(index, word)| {
            let marks = forms.marks(intent.person, &word.sounds)?;
            let topic = intent
                .topics
                .iter()
                .position(|topic| *topic == word.meaning)
                .unwrap_or(usize::MAX);
            let interest = match word.meaning {
                game_language::Meaning::Person(other) => {
                    i64::from(affinity(other)) * i64::from(style.affinity_weight)
                }
                _ => 0,
            };
            let tie = game_genetics::random(seed ^ intent.person, turn, index as u64);
            Some(((topic, Reverse(interest), tie, index), marks))
        })
        .collect();
    candidates.sort_unstable_by_key(|(rank, _)| *rank);
    let length = usize::from(style.length);
    let distinct = length - usize::from(style.refrain);
    let mut seen = HashSet::new();
    let mut chosen: Vec<_> = candidates
        .into_iter()
        .filter_map(|(_, marks)| seen.insert(marks).then_some(marks.to_vec()))
        .take(distinct)
        .collect();
    if chosen.len() != distinct {
        return None;
    }
    if style.refrain {
        chosen.push(chosen[0].clone());
    }
    Some(GlyphPage::Work(chosen, None))
}

fn work_marks(
    forms: &game_language::writing::Writing,
    person: u64,
    words: &[Vec<u8>],
) -> Option<GlyphPage> {
    words
        .iter()
        .map(|sounds| forms.marks(person, sounds).map(<[u32]>::to_vec))
        .collect::<Option<Vec<_>>>()
        .map(|forms| GlyphPage::Work(forms, None))
}
