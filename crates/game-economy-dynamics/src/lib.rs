//! Personal encounters and infectious disease over the economic world's people.
use game_disease::Disease;
use game_economy_person::Person;
use game_social::{Contact, Social};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::HashSet};
mod friendship;
mod mission_meetings;
mod openings;
mod pressure;
mod travel_social;
pub use game_economy_claims as claims;
pub use game_economy_treatment as treatment;
pub use game_economy_treatment::{configure_remedies, prepare_treatment};
pub use game_personality as personality;
pub use treatment::Policy as TreatmentPolicy;
pub fn participant(person: u64, willing: bool) -> game_social::Participant {
    game_social::Participant { person, willing }
}
#[macro_export]
macro_rules! validate_world {
    ($state:expr, $ids:expr, $goods:expr, $view:expr, $physical:expr) => {
        if let Some(dynamics) = &$state.dynamics {
            dynamics.validate(&$ids, &$goods, &$view, $physical.tick())?;
        }
    };
}
/// Keep promise and meeting observations from this boundary together.
pub fn learn_social(
    opinions: &mut Option<game_opinions::Opinions>,
    dynamics: Option<&Dynamics>,
    tick: u64,
) {
    let Some((opinions, social)) = opinions
        .as_mut()
        .zip(dynamics.and_then(|d| d.social.as_ref()))
    else {
        return;
    };
    if (opinions.rules.encounter_gain == 0 && !opinions.tracks_affinity_encounters())
        || social.events.is_empty()
    {
        return;
    }
    let previous = std::mem::take(&mut opinions.events);
    opinions.advance_with_social(&[], &[], &social.events, tick);
    opinions.events.extend(previous);
}
pub fn next_opinions(
    opinions: &Option<game_opinions::Opinions>,
) -> Option<game_opinions::Opinions> {
    opinions.as_ref().map(|old| {
        let mut next = old.clone();
        next.events.clear();
        next
    })
}
/// Personal sensitivity records may each own private relationship cases.
pub fn reclaim_opinions(owner: Option<game_opinions::Opinions>) {
    if let Some(mut owner) = owner {
        let sensitivities = std::mem::take(&mut owner.sensitivities);
        if let Ok(rows) = std::sync::Arc::try_unwrap(sensitivities) {
            rows.into_par_iter().for_each(drop);
        }
        drop(owner);
    }
}

#[macro_export]
macro_rules! social_choice_method {
    () => {
        /// Change this person's own inclination to seek voluntary meetings.
        pub fn set_social_choice(&mut self, person: u64, willing: bool) -> Result<(), String> {
            if !self
                .people
                .iter()
                .any(|row| row.id == person && row.health > 0)
            {
                return Err("person must be alive".into());
            }
            let participant = self
                .dynamics
                .as_mut()
                .and_then(|owner| owner.social.as_mut())
                .and_then(|social| {
                    social
                        .participants
                        .iter_mut()
                        .find(|row| row.person == person)
                })
                .ok_or("person has no social preference")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            participant.willing = willing;
            self.epoch = epoch;
            Ok(())
        }
        /// Change this person's own inclination to yield to pressure.
        pub fn set_social_pressure(&mut self, person: u64, enabled: bool) -> Result<(), String> {
            if !self
                .people
                .iter()
                .any(|row| row.id == person && row.health > 0)
            {
                return Err("person must be alive".into());
            }
            let policy = self
                .dynamics
                .as_mut()
                .and_then(|owner| owner.social.as_mut())
                .and_then(|social| social.pressures.iter_mut().find(|row| row.person == person))
                .ok_or("person has no social pressure preference")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            policy.enabled = enabled;
            self.epoch = epoch;
            Ok(())
        }
        /// Change this person's own inclination to take their medicine.
        pub fn set_treatment_choice(&mut self, person: u64, willing: bool) -> Result<(), String> {
            if !self
                .people
                .iter()
                .any(|row| row.id == person && row.health > 0)
            {
                return Err("person must be alive".into());
            }
            let policy = self
                .dynamics
                .as_mut()
                .and_then(|owner| owner.treatment.iter_mut().find(|row| row.person == person))
                .ok_or("person has no treatment preference")?;
            let epoch = self
                .epoch
                .checked_add(1)
                .ok_or("economic generation overflow")?;
            policy.willing = willing;
            self.epoch = epoch;
            Ok(())
        }
    };
}
#[macro_export]
macro_rules! prepare_dynamics {
    ($world:expr, $person:expr, $busy:expr, $tick:expr, $treatment:expr, $physical:expr, $care:expr, $interaction:expr, $medical:expr, $combat:expr, $partition:expr, $contact:expr, $speak:expr, $opening:expr, $local:expr) => {{
        let exposure = $world
            .dynamics
            .as_ref()
            .filter(|owner| owner.disease.is_some())
            .map_or_else(Vec::new, |_| {
                game_economy_exposure::prepare(
                    $physical.events(),
                    $care.as_ref(),
                    &$world.people,
                    $world.seed,
                    $interaction
                        .as_ref()
                        .filter(|p| p.encounter.is_some())
                        .map_or(&[][..], |p| p.actors.as_slice()),
                    &$medical.contacts($physical.events()),
                    $world.travel.as_ref(),
                )
            });
        let combat_contacts = if $world
            .dynamics
            .as_ref()
            .and_then(|owner| owner.disease.as_ref())
            .is_some_and(|disease| {
                !disease.cases.is_empty()
                    && disease
                        .strains
                        .par_iter()
                        .any(|strain| strain.combat_transmission_per_million > 0)
            }) {
            $combat
                .as_ref()
                .map_or_else(Vec::new, |combat| combat.contacts())
        } else {
            Vec::new()
        };
        #[cfg(feature = "profile")]
        let inquiry_intents_phase = game_diagnostics::span("economy.inquiries.intents");
        let inquiry_meetings = $world
            .taking
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.inquiry_meetings($tick));
        #[cfg(feature = "profile")]
        drop(inquiry_intents_phase);
        let mut next = $world
            .dynamics
            .as_ref()
            .map(|owner| {
                owner.prepare(
                    &$world.people,
                    &mut $person.people,
                    &$busy,
                    $world.opinions.as_ref(),
                    (
                        &exposure,
                        $interaction
                            .as_ref()
                            .and_then(|plan| plan.encounter.as_ref()),
                        &combat_contacts,
                    ),
                    $crate::Clock {
                        seed: $world.seed,
                        tick: $tick,
                        social_round: None,
                        travel: $world.travel.as_ref(),
                        partition: $partition,
                        local: $local,
                        contact: $contact,
                        speak: $speak,
                        opening: $opening,
                        missions: $world.missions.as_ref(),
                        inquiry_meetings: &inquiry_meetings,
                        personality_override: None,
                        encounter_choice: None,
                    },
                )
            })
            .transpose()?;
        $crate::treatment::apply(
            next.as_mut().and_then(|d| d.disease.as_mut()),
            &$treatment,
            $physical.events(),
        );
        next
    }};
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dynamics {
    #[serde(default)]
    pub social: Option<Social>,
    #[serde(default)]
    pub personality: Option<personality::Personality>,
    #[serde(default)]
    pub disease: Option<Disease>,
    #[serde(default)]
    pub treatment: Vec<TreatmentPolicy>,
    #[serde(default)]
    pub claims: Option<claims::Claims>,
}
/// Contact receipts use the physical generation while social history retains
/// its own encounter ordinal. Speaking across a barrier is not direct contact.
pub fn contacts_for_disease<'a>(
    meetings: &'a [game_social::Encounter],
    tick: u64,
    touch: Option<&(dyn Fn(u64, u64) -> bool + Sync)>,
) -> Cow<'a, [game_social::Encounter]> {
    let reachable = |event: &game_social::Encounter| touch.is_none_or(|check| check(event.a, event.b));
    if meetings.par_iter().all(|event| event.tick == tick && reachable(event)) {
        return Cow::Borrowed(meetings);
    }
    Cow::Owned(meetings.par_iter().filter(|event| reachable(event)).map(|event| {
        game_social::Encounter { tick, ..event.clone() }
    }).collect())
}

pub type OpeningLocator<'a> = dyn Fn(u64) -> Option<(u64, u8, u64, bool)> + Sync + 'a;
pub type EncounterChoice<'a> = dyn Fn(u64, u64, bool) -> bool + Sync + 'a;

pub struct Clock<'a> {
    pub seed: u64,
    pub tick: u64,
    pub social_round: Option<u64>,
    pub travel: Option<&'a game_economy_person::travel::Travel>,
    pub partition: Option<&'a (dyn Fn(u64) -> (u64, u64) + Sync)>,
    /// The index is into the opening people slice supplied to `prepare`.
    pub local: Option<&'a (dyn Fn(usize, u64) -> (u8, u64) + Sync)>,
    pub contact: Option<&'a (dyn Fn(u64, u64) -> bool + Sync)>,
    pub speak: Option<&'a (dyn Fn(u64, u64) -> bool + Sync)>,
    pub opening: Option<&'a OpeningLocator<'a>>,
    pub missions: Option<&'a game_missions::Missions>,
    pub inquiry_meetings: &'a [(u64, u64)],
    /// Borrow a host-owned personality generation without cloning it.
    pub personality_override: Option<&'a personality::Personality>,
    /// Compare this offered partner with the individual's other available activities.
    pub encounter_choice: Option<&'a EncounterChoice<'a>>,
}
impl Dynamics {
    pub fn validate(
        &self,
        people: &HashSet<u64>,
        goods: &HashSet<u32>,
        view: &game_lots::View,
        tick: u64,
    ) -> Result<(), String> {
        if let Some(social) = &self.social {
            social.validate(people, tick).map_err(str::to_owned)?;
        }
        if let Some(personality) = &self.personality {
            personality.validate(people).map_err(str::to_owned)?;
        }
        if let Some(disease) = &self.disease {
            disease.validate(people, tick)?;
            if disease
                .treatments
                .iter()
                .any(|t| !goods.contains(&t.medicine))
            {
                return Err("unknown medicine".into());
            }
        }
        treatment::validate(&self.treatment, self.disease.as_ref(), people, goods)?;
        if let Some(claims) = &self.claims {
            claims.validate(people, view, tick)?;
        }
        Ok(())
    }
    /// Contacts use tick-start locations and choices; damage publishes with the same draft.
    pub fn prepare(
        &self,
        old: &[Person],
        next: &mut [Person],
        busy: &[u64],
        opinions: Option<&game_opinions::Opinions>,
        encounters: (
            &[game_social::Encounter],
            Option<&game_social::Encounter>,
            &[(u64, u64)],
        ),
        clock: Clock<'_>,
    ) -> Result<Self, String> {
        let (state, damage) = self.prepare_effects(old, busy, opinions, encounters, clock)?;
        if !damage.is_empty() {
            next.par_iter_mut().for_each(|person| {
                if let Ok(index) = damage.binary_search_by_key(&person.id, |row| row.person) {
                    person.health = person.health.saturating_sub(damage[index].amount);
                }
            });
        }
        Ok(state)
    }

    /// Stage contacts and return the health effects in person order so callers
    /// can publish them without copying unrelated people.
    pub fn prepare_effects(
        &self,
        old: &[Person],
        busy: &[u64],
        opinions: Option<&game_opinions::Opinions>,
        encounters: (
            &[game_social::Encounter],
            Option<&game_social::Encounter>,
            &[(u64, u64)],
        ),
        clock: Clock<'_>,
    ) -> Result<(Self, Vec<game_disease::Damage>), String> {
        #[cfg(feature = "profile")]
        let mut phase = game_diagnostics::span("dynamics.contacts");
        let Clock {
            seed,
            tick,
            social_round,
            travel,
            partition,
            local,
            contact,
            speak,
            opening,
            missions,
            inquiry_meetings,
            personality_override,
            encounter_choice,
        } = clock;
        let (exposure, requested, combat) = encounters;
        let mut occupied: Vec<_> = exposure.par_iter().flat_map_iter(|e| [e.a, e.b]).collect();
        occupied.par_sort_unstable();
        let locality = self
            .social
            .as_ref()
            .and_then(|_| travel_social::Locality::new(old, travel, partition, local));
        let make_contact = |p: &Person, region| Contact {
            person: p.id,
            region,
            health: p.health,
            hunger: p.hunger,
            busy: p.controlled
                || busy.binary_search(&p.id).is_ok()
                || occupied.binary_search(&p.id).is_ok(),
        };
        let contacts: Vec<_> = if let Some(aligned) = locality
            .as_ref()
            .and_then(|locations| locations.aligned(old))
        {
            old.par_iter()
                .zip(aligned.par_iter())
                .map(|(p, row)| make_contact(p, travel_social::Locality::slot_key(row.1)))
                .collect()
        } else {
            old.par_iter()
                .map(|p| {
                    make_contact(
                        p,
                        locality
                            .as_ref()
                            .map_or(p.region, |locations| locations.key(p)),
                    )
                })
                .collect()
        };
        let requested = requested.map(|encounter| {
            let mut encounter = encounter.clone();
            if locality.is_some() {
                encounter.region = old
                    .binary_search_by_key(&encounter.a, |p| p.id)
                    .ok()
                    .and_then(|i| contacts[i].region)
                    .expect("validated meeting location");
            }
            encounter
        });
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("dynamics.meetings_and_history");
        }
        let mut social = self
            .social
            .as_ref()
            .map(|social| {
                pressure::prepare(
                    social,
                    &contacts,
                    opinions,
                    personality_override.or(self.personality.as_ref()),
                    (seed, social_round.unwrap_or(tick)),
                    requested.as_ref(),
                    pressure::Access {
                        speak,
                        opening,
                        missions,
                        inquiry_meetings,
                        people: old,
                        encounter_choice,
                    },
                )
            })
            .transpose()
            .map_err(str::to_owned)?;
        if let (Some(locality), Some(social)) = (&locality, &mut social) {
            social
                .events
                .par_iter_mut()
                .for_each(|event| locality.restore(event));
        }
        #[cfg(feature = "profile")]
        {
            drop(phase);
            phase = game_diagnostics::span("dynamics.disease_and_damage");
        }
        let disease = self
            .disease
            .as_ref()
            .map(|disease| {
                // With no source case, no encounter or strike can introduce an
                // infection. The host has already validated the staged owners.
                if disease.cases.is_empty() {
                    return Ok(game_disease::Draft {
                        state: Disease {
                            time_unit_millis: disease.time_unit_millis,
                            strains: disease.strains.clone(),
                            treatments: disease.treatments.clone(),
                            cases: Vec::new(),
                            events: Vec::new(),
                        },
                        damage: Vec::new(),
                    });
                }
                let disease_people: Vec<_> = old
                    .par_iter()
                    .map(|p| game_disease::Person {
                        id: p.id,
                        health: p.health,
                    })
                    .collect();
                let meetings = social
                    .as_ref()
                    .map_or(&[][..], |social| social.events.as_slice());
                let meetings = contacts_for_disease(meetings, tick, contact);
                let combined: Option<Vec<_>> = (!exposure.is_empty()).then(|| {
                    let mut contacts: Vec<_> = meetings
                        .par_iter()
                        .chain(exposure.par_iter())
                        .cloned()
                        .collect();
                    if contacts
                        .par_windows(2)
                        .any(|pair| (pair[0].a, pair[0].b) > (pair[1].a, pair[1].b))
                    {
                        contacts.par_sort_unstable_by_key(|event| (event.a, event.b));
                    }
                    contacts
                        .par_chunk_by(|a, b| (a.a, a.b) == (b.a, b.b))
                        .map(|group| group[0].clone())
                        .collect()
                });
                disease.prepare_validated_with_combat(
                    &disease_people,
                    combined.as_deref().unwrap_or(&meetings),
                    combat,
                    seed,
                    tick - 1,
                )
            })
            .transpose()
            .map_err(str::to_owned)?;
        let (disease, mut damage) = disease.map_or_else(
            || (None, Vec::new()),
            |draft| (Some(draft.state), draft.damage),
        );
        damage.par_sort_unstable_by_key(|row| row.person);
        #[cfg(feature = "profile")]
        drop(phase);
        Ok((Self {
            social,
            personality: self.personality.clone(),
            disease,
            treatment: self.treatment.clone(),
            claims: self.claims.clone(),
        }, damage))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn conversational_access_does_not_supply_direct_physical_contact() {
        use super::contacts_for_disease;
        let meetings = [2, 3].map(|b| game_social::Encounter {
            tick: 1,
            a: 1,
            b,
            region: 1,
            pressured: None,
            also_pressured: None,
        });
        let contacts = contacts_for_disease(&meetings, 37, Some(&|_, b| b == 2));
        assert_eq!(contacts.len(), 1);
        assert_eq!((contacts[0].tick, contacts[0].a, contacts[0].b), (37, 1, 2));
        assert_eq!(meetings[0].tick, 1);
    }
    use super::*;
    use game_disease::{Case, Event, EventKind, Strain};

    #[test]
    fn empty_disease_fast_path_matches_normal_preparation_and_clears_old_events() {
        let first = Person {
            id: 1,
            region: Some(1),
            health: 100,
            hunger: 0,
            hunger_remainder: 0,
            starvation_remainder: 0,
            immortal: None,
            willing_to_work: false,
            seek_meals: false,
            controlled: false,
        };
        let people = vec![first.clone(), Person { id: 2, ..first }];
        let encounters = [game_social::Encounter {
            tick: 1,
            region: 1,
            a: 1,
            b: 2,
            pressured: None,
            also_pressured: None,
        }];
        for infected in [false, true] {
            let disease = Disease {
                time_unit_millis: None,
                strains: vec![Strain {
                    id: 1,
                    name: "fever".into(),
                    incubation: 0,
                    infectious_ticks: 3,
                    immunity_ticks: 2,
                    damage_per_tick: 3,
                    transmission_per_million: 1_000_000,
                    combat_transmission_per_million: 0,
                    birth_transmission_per_million: 0,
                }],
                treatments: vec![],
                cases: if infected {
                    vec![Case {
                        person: 1,
                        strain: 1,
                        infected_at: 0,
                        infected_at_millis: None,
                        source: None,
                    }]
                } else {
                    vec![]
                },
                events: vec![Event {
                    tick: 0,
                    person: 1,
                    strain: 1,
                    source: None,
                    at_millis: None,
                    kind: EventKind::Infected,
                }],
            };
            let expected = disease
                .prepare_validated_with_combat(
                    &[
                        game_disease::Person { id: 1, health: 100 },
                        game_disease::Person { id: 2, health: 100 },
                    ],
                    &encounters,
                    &[],
                    7,
                    0,
                )
                .unwrap();
            let dynamics = Dynamics {
                social: None,
                personality: None,
                disease: Some(disease),
                treatment: vec![],
                claims: None,
            };
            let mut next_people = people.clone();
            let result = dynamics
                .prepare(
                    &people,
                    &mut next_people,
                    &[],
                    None,
                    (&encounters, None, &[]),
                    Clock {
                        social_round: None,
                        seed: 7,
                        tick: 1,
                        travel: None,
                        partition: None,
                        local: None,
                        contact: None,
                        speak: None,
                        opening: None,
                        missions: None,
                        inquiry_meetings: &[],
                        personality_override: None,
                        encounter_choice: None,
                    },
                )
                .unwrap();
            assert_eq!(result.disease.unwrap(), expected.state);
            assert_eq!(next_people[0].health, if infected { 97 } else { 100 });
            assert_eq!(next_people[1].health, 100);
        }
    }
}
