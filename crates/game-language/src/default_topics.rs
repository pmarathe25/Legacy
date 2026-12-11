//! Personal inclinations for people without an explicit speech policy.
use crate::{Meaning, random};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TopicDefaults {
    pub idle: i64,
    pub place: Option<i64>,
    pub person: Option<i64>,
    pub object: Option<i64>,
    pub signal: Option<i64>,
    pub need: Option<i64>,
    /// Maximum individual variation in either direction around a category value.
    pub variation: u32,
}

pub(crate) fn category(meaning: Meaning) -> Option<u64> {
    Some(match meaning {
        Meaning::Place(_) => 1,
        Meaning::Person(_) => 2,
        Meaning::Object(_) => 3,
        Meaning::Signal(_) => 4,
        Meaning::Need(_) => 5,
        _ => return None,
    })
}

impl TopicDefaults {
    pub(crate) fn score(self, person: u64, meaning: Meaning, seed: u64) -> Option<i64> {
        let base = match meaning {
            Meaning::Place(_) => self.place,
            Meaning::Person(_) => self.person,
            Meaning::Object(_) => self.object,
            Meaning::Signal(_) => self.signal,
            Meaning::Need(_) => self.need,
            _ => None,
        }?;
        let width = u64::from(self.variation);
        let individual = random(seed ^ person.rotate_left(37) ^ random(category(meaning)?));
        let tilt = (individual % (width * 2 + 1)) as i64 - i64::from(self.variation);
        let value = base.saturating_add(tilt);
        (value > self.idle).then_some(value)
    }
}
