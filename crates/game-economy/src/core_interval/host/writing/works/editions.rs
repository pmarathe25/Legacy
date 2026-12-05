//! Physically held sources and individually interpreted copies.
use super::*;

pub(super) fn choose(
    host: &CoreHost,
    owner: &crate::Writing,
    language: &game_language::Language,
    person: u64,
    preference: EditionPreference,
    affinity: impl Fn(u64) -> i32,
) -> Option<GlyphPage> {
    let holder = host
        .core
        .physical
        .custody(game_lots::Place::Person(person))?;
    let forms = language.writing.as_ref()?;
    let rephrasing = (preference.mode == EditionMode::Rephrase)
        .then(|| {
            let index = language
                .minds
                .binary_search_by_key(&person, |row| row.person)
                .ok()?;
            let start = forms
                .observations
                .partition_point(|row| row.person < person);
            let end = forms
                .observations
                .partition_point(|row| row.person <= person);
            Some((
                &language.minds[index].words[..],
                &forms.observations[start..end],
            ))
        })
        .flatten();
    if preference.mode == EditionMode::Rephrase && rephrasing.is_none() {
        return None;
    }
    let (source, marks) = holder
        .lots
        .iter()
        .filter_map(|lot| owner.page(lot.item?))
        .filter_map(|page| {
            let work = page.work.as_ref()?;
            let marks = if let Some((words, memories)) = rephrasing {
                let marks: Vec<_> = work
                    .forms
                    .iter()
                    .filter_map(|mark| rephrase_form(forms, person, words, memories, mark))
                    .collect();
                if marks.len() < 2 || marks == work.forms {
                    return None;
                }
                marks
            } else {
                work.forms.clone()
            };
            Some((page, marks))
        })
        .max_by_key(|(page, _)| {
            (
                i64::from(affinity(page.author)) * i64::from(preference.affinity_weight),
                Reverse(page.item),
            )
        })?;
    Some(GlyphPage::Work(
        marks,
        Some(EditionSource {
            item: source.item,
            author: source.author,
            mode: preference.mode,
        }),
    ))
}

fn rephrase_form(
    forms: &game_language::writing::Writing,
    person: u64,
    words: &[game_language::Word],
    memories: &[game_language::writing::Observation],
    marks: &[u32],
) -> Option<Vec<u32>> {
    let known_sounds = forms.interpretations(person, marks);
    if words.iter().any(|word| known_sounds.contains(&word.sounds)) {
        return Some(marks.to_vec());
    }
    memories
        .iter()
        .filter(|row| row.marks == marks)
        .filter_map(|row| {
            let sounds = row.heard.as_deref()?;
            words.iter().find(|word| word.sounds == sounds)?;
            Some((
                (row.seen_at, Reverse(row.page)),
                forms.marks(person, sounds)?,
            ))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, marks)| marks.to_vec())
}
