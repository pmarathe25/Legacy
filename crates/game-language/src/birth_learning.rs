//! Seed a personal learning inclination from a named inherited trait.
use super::{Language, Mind};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BirthLearning {
    pub locus: u32,
    /// Starting adoption likelihood per thousand at zero expression.
    pub minimum: u16,
    /// Starting adoption likelihood per thousand at full expression.
    pub maximum: u16,
}

impl BirthLearning {
    pub(super) fn valid(self) -> bool {
        self.locus > 0 && self.minimum <= self.maximum && self.maximum <= 1000
    }

    fn inclination(self, expression: u16) -> u16 {
        let range = u32::from(self.maximum - self.minimum);
        self.minimum + (range * u32::from(expression.min(1000)) / 1000) as u16
    }
}

impl Language {
    /// The birth batch contains fresh person IDs and their expressed aptitude.
    pub fn enroll_birth_learning(&mut self, newborns: &[(u64, u16)]) {
        let Some(profile) = self.rules.birth_learning.filter(|profile| profile.valid()) else {
            return;
        };
        let last = self.minds.last().map_or(0, |mind| mind.person);
        let fresh = |&(person, expression): &(u64, u16)| {
            if person == 0
                || (person <= last
                    && self
                        .minds
                        .binary_search_by_key(&person, |mind| mind.person)
                        .is_ok())
            {
                return None;
            }
            let mut mind = Mind::fresh(person);
            mind.adoption = profile.inclination(expression);
            Some(mind)
        };
        let mut incoming: Vec<_> = if newborns.len() < 32 {
            newborns.iter().filter_map(fresh).collect()
        } else {
            newborns.par_iter().filter_map(fresh).collect()
        };
        incoming.sort_unstable_by_key(|mind| mind.person);
        incoming.dedup_by_key(|mind| mind.person);
        let needs_merge = incoming.first().is_some_and(|mind| mind.person < last);
        self.minds.extend(incoming);
        if needs_merge {
            self.minds.par_sort_unstable_by_key(|mind| mind.person);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Meaning, Rules, Word};

    #[test]
    fn birth_enrolls_aptitude_with_empty_language_and_preserves_existing_minds() {
        let mut known = Mind::fresh(3);
        known.words.push(Word {
            meaning: Meaning::Place(1),
            sounds: vec![0],
        });
        let mut language = Language {
            rules: Rules {
                sounds: vec!["a".into()],
                word_length: 1,
                capacity: 8,
                topic_defaults: None,
                birth_learning: Some(BirthLearning {
                    locus: 23,
                    minimum: 100,
                    maximum: 900,
                }),
            },
            writing: None,
            minds: vec![known.clone()],
            events: Vec::new(),
        };
        language.enroll_birth_learning(&[(5, 1000), (2, 0), (4, 500), (3, 0)]);
        assert_eq!(language.minds[1], known);
        assert_eq!(
            language
                .minds
                .iter()
                .map(|mind| (mind.person, mind.adoption))
                .collect::<Vec<_>>(),
            [(2, 100), (3, 500), (4, 500), (5, 900)],
        );
        assert!(
            language
                .minds
                .iter()
                .filter(|mind| mind.person != 3)
                .all(|mind| mind.words.is_empty() && mind.syntax.is_none())
        );
    }
}
