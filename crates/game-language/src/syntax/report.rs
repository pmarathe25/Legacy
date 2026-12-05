//! Personal ways to introduce a clause as a report, learned from demonstrations.
use super::{Holdings, Order, location::Placement, reading};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub placement: Placement,
    pub marker: u8,
}

impl Frame {
    fn valid(self, sounds: usize) -> bool {
        usize::from(self.marker) < sounds
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    frame: Frame,
    holding: Holdings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mind {
    pub initiative: u16,
    pub inference: u16,
    pub reverse_on_adoption: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    example: Option<Example>,
}

impl Mind {
    pub(super) fn valid(&self, sounds: usize) -> bool {
        self.initiative <= 1000
            && self.inference <= 1000
            && self.frame.is_none_or(|frame| frame.valid(sounds))
            && self
                .example
                .is_none_or(|row| self.frame.is_none() && row.frame.valid(sounds))
    }

    pub(super) fn knows_examples(&self, people: &HashSet<u64>) -> bool {
        self.example.is_none_or(|row| row.holding.valid(people))
    }

    pub(super) fn speak(
        &mut self,
        name: &[u8],
        inner: &[Vec<u8>; 2],
        chance: u64,
        preference: u64,
        phonemes: &[u8],
        sounds: usize,
    ) -> Option<Phrase> {
        if chance % 1000 >= u64::from(self.initiative) {
            return None;
        }
        if self.frame.is_none() {
            let available = if phonemes.is_empty() {
                sounds
            } else {
                phonemes.len()
            };
            let slot = (preference >> 1).checked_rem(available as u64)? as usize;
            let marker = if phonemes.is_empty() {
                u8::try_from(slot).ok()?
            } else {
                phonemes[slot]
            };
            self.frame = Some(Frame {
                placement: if preference & 1 == 0 {
                    Placement::First
                } else {
                    Placement::Last
                },
                marker,
            });
            self.example = None;
        }
        let frame = self.frame?;
        if !phonemes.is_empty() && phonemes.binary_search(&frame.marker).is_err() {
            return None;
        }
        let [first, second] = inner.clone();
        let marker = vec![frame.marker];
        let parts = match frame.placement {
            Placement::First => [name.to_vec(), marker, first, second],
            Placement::Last => [first, second, marker, name.to_vec()],
        };
        Some(Phrase {
            parts,
            interpreted: None,
            adopted: None,
        })
    }

    pub(super) fn hear(
        &mut self,
        phrase: &mut Phrase,
        listener: &super::super::Mind,
        order: Option<Order>,
        demonstrated: Option<Report>,
        chance: u64,
    ) {
        if let Some(frame) = self.frame {
            phrase.interpreted = order.and_then(|order| phrase.read(listener, frame, order));
            return;
        }
        let Some(scene) = demonstrated.filter(|_| chance % 1000 < u64::from(self.inference)) else {
            return;
        };
        let mut interpretations =
            [Placement::First, Placement::Last]
                .into_iter()
                .filter_map(|placement| {
                    let (_, marker, _) = phrase.components(placement);
                    let &[marker] = marker.as_slice() else {
                        return None;
                    };
                    let frame = Frame { placement, marker };
                    [Order::HolderFirst, Order::ObjectFirst]
                        .into_iter()
                        .any(|candidate| {
                            order.is_none_or(|known| candidate == known)
                                && phrase.read(listener, frame, candidate) == Some(scene)
                        })
                        .then_some(frame)
                });
        let Some(frame) = interpretations.next() else {
            return;
        };
        if interpretations.next().is_some() {
            return;
        }
        if self
            .example
            .is_some_and(|row| row.frame == frame && row.holding != scene.holding)
        {
            let placement = if self.reverse_on_adoption {
                frame.placement.reversed()
            } else {
                frame.placement
            };
            let adopted = Frame { placement, ..frame };
            self.frame = Some(adopted);
            self.example = None;
            phrase.adopted = Some(adopted);
        } else {
            self.example = Some(Example {
                frame,
                holding: scene.holding,
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub speaker: u64,
    pub holding: Holdings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    pub parts: [Vec<u8>; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpreted: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted: Option<Frame>,
}

impl Phrase {
    fn components(&self, placement: Placement) -> (&Vec<u8>, &Vec<u8>, &[Vec<u8>]) {
        match placement {
            Placement::First => (&self.parts[0], &self.parts[1], &self.parts[2..]),
            Placement::Last => (&self.parts[3], &self.parts[2], &self.parts[..2]),
        }
    }

    fn read(&self, listener: &super::super::Mind, frame: Frame, order: Order) -> Option<Report> {
        let (name, marker, inner) = self.components(frame.placement);
        if marker.as_slice() != [frame.marker] {
            return None;
        }
        let super::Meaning::Person(speaker) = super::decode(listener, name)? else {
            return None;
        };
        Some(Report {
            speaker,
            holding: reading(listener, inner.try_into().ok()?, order)?,
        })
    }

    pub(super) fn valid(
        &self,
        clause: &super::Clause,
        heard: bool,
        people: &HashSet<u64>,
        sounds: usize,
    ) -> bool {
        [Placement::First, Placement::Last]
            .into_iter()
            .any(|placement| {
                let (_, marker, parts) = self.components(placement);
                parts == clause.parts && marker.len() == 1
            })
            && self.parts.iter().all(|part| {
                !part.is_empty()
                    && part.len() <= 16
                    && part.iter().all(|&sound| usize::from(sound) < sounds)
            })
            && self.interpreted.is_none_or(|report| {
                heard && people.contains(&report.speaker) && report.holding.valid(people)
            })
            && self
                .adopted
                .is_none_or(|frame| heard && clause.demonstrated && frame.valid(sounds))
    }
}
