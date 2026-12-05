//! An optional place word in a person's spoken holding construction.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    First,
    Last,
}

impl Placement {
    pub(super) fn reversed(self) -> Self {
        match self {
            Self::First => Self::Last,
            Self::Last => Self::First,
        }
    }

    fn separate<T>(self, parts: &[T; 3]) -> (&T, [&T; 2]) {
        match self {
            Self::First => (&parts[0], [&parts[1], &parts[2]]),
            Self::Last => (&parts[2], [&parts[0], &parts[1]]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    placement: Placement,
    holding: Holdings,
    place: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mind {
    pub initiative: u16,
    pub inference: u16,
    pub reverse_on_adoption: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    example: Option<Example>,
}

impl Mind {
    pub(super) fn valid(&self) -> bool {
        self.initiative <= 1000
            && self.inference <= 1000
            && self
                .example
                .is_none_or(|row| self.placement.is_none() && row.place > 0)
    }

    pub(super) fn knows_examples(&self, people: &HashSet<u64>) -> bool {
        self.example
            .is_none_or(|example| example.holding.valid(people))
    }

    pub(super) fn speak(
        &mut self,
        place: u64,
        sound: &[u8],
        parts: &[Vec<u8>; 2],
        chance: u64,
        preference: u64,
    ) -> Option<Phrase> {
        if chance % 1000 >= u64::from(self.initiative) {
            return None;
        }
        let placement = *self.placement.get_or_insert(if preference & 1 == 0 {
            Placement::First
        } else {
            Placement::Last
        });
        self.example = None;
        let [first, second] = parts.clone();
        let parts = match placement {
            Placement::First => [sound.to_vec(), first, second],
            Placement::Last => [first, second, sound.to_vec()],
        };
        Some(Phrase {
            parts,
            place,
            interpreted: None,
            adopted_placement: None,
        })
    }

    pub(super) fn hear(
        &mut self,
        phrase: &mut Phrase,
        reader: &super::super::Mind,
        order: Option<Order>,
        holding: Holdings,
        demonstrated: bool,
        chance: u64,
    ) {
        if let Some(placement) = self.placement {
            phrase.interpreted = order.and_then(|order| phrase.reading(reader, placement, order));
            return;
        }
        if !demonstrated || chance % 1000 >= u64::from(self.inference) {
            return;
        }
        let expected = Scene {
            holding,
            place: phrase.place,
        };
        let mut relevant = [Placement::First, Placement::Last]
            .into_iter()
            .filter(|&placement| {
                [Order::HolderFirst, Order::ObjectFirst]
                    .into_iter()
                    .any(|order| phrase.reading(reader, placement, order) == Some(expected))
            });
        let Some(placement) = relevant.next() else {
            return;
        };
        if relevant.next().is_some() {
            return;
        }
        if self.example.is_some_and(|row| {
            row.placement == placement && (row.holding != holding || row.place != phrase.place)
        }) {
            let adopted = if self.reverse_on_adoption {
                placement.reversed()
            } else {
                placement
            };
            self.placement = Some(adopted);
            self.example = None;
            phrase.adopted_placement = Some(adopted);
        } else {
            self.example = Some(Example {
                placement,
                holding,
                place: phrase.place,
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub holding: Holdings,
    pub place: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    pub parts: [Vec<u8>; 3],
    pub place: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interpreted: Option<Scene>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adopted_placement: Option<Placement>,
}

impl Phrase {
    fn reading(
        &self,
        listener: &super::super::Mind,
        placement: Placement,
        order: Order,
    ) -> Option<Scene> {
        let (place, remainder) = placement.separate(&self.parts);
        let [holder, object] = order.arrange(remainder[0], remainder[1]);
        match (
            decode(listener, holder)?,
            decode(listener, object)?,
            decode(listener, place)?,
        ) {
            (Meaning::Person(holder), Meaning::Object(object), Meaning::Place(place)) => {
                Some(Scene {
                    holding: Holdings { holder, object },
                    place,
                })
            }
            _ => None,
        }
    }

    pub(super) fn valid(
        &self,
        clause: &Clause,
        heard: bool,
        people: &HashSet<u64>,
        sounds: usize,
    ) -> bool {
        self.place > 0
            && self.parts.iter().all(|part| {
                !part.is_empty()
                    && part.len() <= 16
                    && part.iter().all(|sound| usize::from(*sound) < sounds)
            })
            && [Placement::First, Placement::Last]
                .into_iter()
                .any(|placement| {
                    placement.separate(&self.parts).1 == [&clause.parts[0], &clause.parts[1]]
                })
            && self
                .interpreted
                .is_none_or(|scene| heard && scene.place > 0 && scene.holding.valid(people))
            && self
                .adopted_placement
                .is_none_or(|_| heard && clause.demonstrated)
    }
}
