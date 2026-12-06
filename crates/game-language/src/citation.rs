//! Two known words joined by a personal report marker during an actual encounter.
use crate::{Meaning, Mind, syntax::location::Placement};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub attributed_to: u64,
    pub store: u64,
    pub good: u32,
    pub support: bool,
    pub value: i64,
}

impl Offer {
    pub(super) fn meaning(self) -> Meaning {
        Meaning::Stocking {
            store: self.store,
            good: self.good,
            support: self.support,
        }
    }

    pub(super) fn valid(self, a: u64, b: u64) -> bool {
        self.attributed_to != 0
            && self.attributed_to != a
            && self.attributed_to != b
            && self.store != 0
            && self.good != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub attributed_to: u64,
    pub store: u64,
    pub good: u32,
    pub support: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub tick: u64,
    pub speaker: u64,
    pub listener: u64,
    pub parts: [Vec<u8>; 3],
    pub heard: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpreted: Option<Reading>,
}

fn word(mind: &Mind, meaning: Meaning) -> Option<Vec<u8>> {
    let index = mind
        .words
        .binary_search_by_key(&meaning, |row| row.meaning)
        .ok()?;
    let sounds = &mind.words[index].sounds;
    (mind.phonemes.is_empty()
        || sounds
            .iter()
            .all(|sound| mind.phonemes.binary_search(sound).is_ok()))
    .then(|| sounds.clone())
}

fn decode(mind: &Mind, sounds: &[u8]) -> Option<Meaning> {
    let mut matches = mind.words.iter().filter(|row| row.sounds == sounds);
    let reading = matches.next()?.meaning;
    matches.next().is_none().then_some(reading)
}

fn read(target: &Mind, parts: &[Vec<u8>; 3], reporter: u64) -> Option<Reading> {
    let frame = target.syntax.as_ref()?.report.as_ref()?.frame?;
    if parts[1].as_slice() != [frame.marker] {
        return None;
    }
    let (name, claim) = match frame.placement {
        Placement::First => (&parts[0], &parts[2]),
        Placement::Last => (&parts[2], &parts[0]),
    };
    let Meaning::Person(attributed_to) = decode(target, name)? else {
        return None;
    };
    let Meaning::Stocking {
        store,
        good,
        support,
    } = decode(target, claim)?
    else {
        return None;
    };
    (attributed_to != reporter && attributed_to != target.person).then_some(Reading {
        attributed_to,
        store,
        good,
        support,
    })
}

pub(super) fn pronounce(source: &Mind, target: &Mind, quote: Offer, tick: u64) -> Option<Event> {
    let frame = source.syntax.as_ref()?.report.as_ref()?.frame?;
    if !source.phonemes.is_empty() && source.phonemes.binary_search(&frame.marker).is_err() {
        return None;
    }
    let name = word(source, Meaning::Person(quote.attributed_to))?;
    let claim = word(source, quote.meaning())?;
    let marker = vec![frame.marker];
    let parts = match frame.placement {
        Placement::First => [name, marker, claim],
        Placement::Last => [claim, marker, name],
    };
    Some(Event {
        tick,
        speaker: source.person,
        listener: target.person,
        interpreted: target
            .hear
            .then(|| read(target, &parts, source.person))
            .flatten(),
        parts,
        heard: target.hear,
    })
}
