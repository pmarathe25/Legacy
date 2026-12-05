//! Personal evaluations use separate name and stance forms.
use super::{Assessment, Language, Meaning, Word, syntax};
use rayon::prelude::*;

impl Language {
    /// Extend actual named utterances with each speaker's chosen evaluation.
    /// An ungrounded evaluation never teaches the listener an intended meaning.
    pub fn express_assessments(
        &mut self,
        opening: &Self,
        seed: u64,
        stance: impl Fn(u64, u64) -> Option<bool> + Sync,
    ) -> Result<(), &'static str> {
        let reports: Vec<_> = self
            .events
            .par_iter()
            .enumerate()
            .filter_map(|(index, event)| {
                let Meaning::Person(subject) = event.meaning else {
                    return None;
                };
                if subject == event.speaker || subject == event.listener {
                    return None;
                }
                let favorable = stance(event.speaker, subject)?;
                let meaning = Meaning::Stance(favorable);
                let source = &self.minds[self
                    .minds
                    .binary_search_by_key(&event.speaker, |mind| mind.person)
                    .ok()?];
                let (sounds, coined) = match source
                    .words
                    .binary_search_by_key(&meaning, |word| word.meaning)
                {
                    Ok(index) => (source.words[index].sounds.clone(), None),
                    Err(_) => {
                        let sounds = self.new_form(source, meaning, seed, event.tick, &|_, _| 0)?;
                        let word = Word {
                            meaning,
                            sounds: sounds.clone(),
                        };
                        (sounds, Some((source.person, word)))
                    }
                };
                let interpreted = event
                    .heard
                    .then(|| {
                        let index = opening
                            .minds
                            .binary_search_by_key(&event.listener, |mind| mind.person)
                            .ok()?;
                        match syntax::decode(&opening.minds[index], &sounds) {
                            Some(Meaning::Stance(favorable)) => Some(favorable),
                            _ => None,
                        }
                    })
                    .flatten();
                Some((
                    index,
                    Assessment {
                        favorable,
                        sounds,
                        interpreted,
                    },
                    coined,
                ))
            })
            .collect();
        let mut words: Vec<_> = reports.par_iter().filter_map(|row| row.2.clone()).collect();
        if !words.is_empty() {
            words.par_sort_unstable_by_key(|row| row.0);
            self.assign_words(&words)?;
        }
        for (index, report, _) in reports {
            self.events[index].assessment = Some(report);
        }
        Ok(())
    }
}
