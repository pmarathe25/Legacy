//! Personal meetings, subjective relationships, and communicated observations.
use super::*;
use game_personal_choice::{Key, rank};
mod assessment;

fn meeting_key(partner: u64) -> Key {
    Key {
        domain: personal_choice::MEETING,
        action: partner,
    }
}

fn person(people: &[game_economy_person::Person], id: u64) -> Option<&game_economy_person::Person> {
    people
        .first()
        .and_then(|first| id.checked_sub(first.id))
        .and_then(|offset| usize::try_from(offset).ok())
        .filter(|&index| people.get(index).is_some_and(|person| person.id == id))
        .or_else(|| people.binary_search_by_key(&id, |person| person.id).ok())
        .map(|index| &people[index])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreSocial {
    pub owner: game_social::Social,
    #[serde(default)]
    pub last_tick: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed: Option<EncounterClock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<game_language::Language>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_questions: Option<std::sync::Arc<game_economy_knowledge::queries::Questions>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_inquiry: Option<std::sync::Arc<game_economy_knowledge::inquiry::book::Notebooks>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signals: Option<game_signals::Signals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wellbeing: Option<game_social::affect::Wellbeing>,
}

impl CoreSocial {
    pub(super) fn remembers(&self, row: &game_social::Relationship, round: u64) -> bool {
        row.encounters > 0
            && self
                .owner
                .rules
                .relationship_retention
                .is_none_or(|retention| round.saturating_sub(row.last_met) <= retention)
    }
}

impl CoreHost {
    pub(super) fn knows_stocking_place(&self, person: u64, region: u64, store: u64) -> bool {
        self.local_transport.as_ref().is_some_and(|owner| {
            owner.stores.binary_search_by_key(&store, |row| row.id)
                .is_ok_and(|slot| owner.stores[slot].region == region)
                && self.walking().is_none_or(|walking| walking.present(
                    person, region, game_economy_local_transport::Endpoint::Store { id: store },
                ))
        })
    }
}

/// The authored interval and the last completed opportunity to meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EncounterClock {
    pub period_millis: u64,
    pub completed: u64,
}

impl EncounterClock {
    pub(super) fn last_at(self) -> u128 {
        u128::from(self.completed) * u128::from(self.period_millis)
    }

    fn next_at(self) -> u128 {
        self.last_at() + u128::from(self.period_millis)
    }

    pub(super) fn valid_at(self, now: u128) -> bool {
        self.period_millis > 0 && self.last_at() <= now && now <= self.next_at()
    }
}

impl CoreSocial {
    pub(super) fn legacy_due(&self, tick: u64) -> bool {
        self.elapsed.is_none() && tick > 0 && self.last_tick != Some(tick)
    }

    pub(super) fn recent_contact(&self, tick: u64, now: u128) -> bool {
        self.elapsed.map_or_else(
            || {
                tick.checked_sub(1)
                    .is_some_and(|previous| self.last_tick == Some(previous))
            },
            |clock| clock.completed > 0 && clock.last_at() < now && now <= clock.next_at(),
        )
    }

    pub(super) fn communication_time(&self, tick: u64, now: u128) -> Result<u64, String> {
        if self.elapsed.is_some() {
            u64::try_from(now).map_err(|_| "social timestamp exhausted".into())
        } else {
            Ok(tick)
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreHealth {
    pub owner: game_disease::Disease,
    #[serde(default)]
    pub treatment: Vec<game_economy_treatment::Policy>,
    #[serde(default)]
    pub last_tick: Option<u64>,
}
impl Clone for CoreHealth {
    fn clone(&self) -> Self {
        Self {
            owner: game_disease::Disease {
                time_unit_millis: self.owner.time_unit_millis,
                strains: self.owner.strains.par_iter().cloned().collect(),
                treatments: self.owner.treatments.par_iter().cloned().collect(),
                cases: self.owner.cases.par_iter().cloned().collect(),
                events: self.owner.events.par_iter().cloned().collect(),
            },
            treatment: self.treatment.par_iter().cloned().collect(),
            last_tick: self.last_tick,
        }
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreDynamicsResults {
    pub encounter_at_millis: Option<u128>,
    pub meetings: Vec<game_social::Encounter>,
    pub wellbeing: Vec<game_social::affect::Reaction>,
    pub disease_events: Vec<game_disease::Event>,
    pub written_explanations: Vec<game_language::writing::Explanation>,
    pub language_events: Vec<game_language::Event>,
    pub stocking_citations: Vec<game_language::citation::Event>,
    pub stock_questions: Vec<game_economy_knowledge::queries::Event>,
    pub personal_inquiry: Vec<game_economy_knowledge::inquiry::book::Event>,
    pub signal_events: Vec<game_signals::Event>,
    pub recipe_learning: Vec<game_economy_skills::recipe_knowledge::Learned>,
    pub peer_recognitions: Vec<game_economy_family::familiarity::PeerRecognition>,
    pub choices: Vec<CoreChoiceEvent>,
    pub storage_reports: Vec<game_economy_local_transport::preservation::testimony::Exchange>,
    pub restitution: Vec<RestitutionEvent>,
    pub inquiries: Vec<game_economy_taking::initiatives::Opened>,
}

impl CoreHost {
    /// A person chooses a visible form for a sound they personally know.
    /// This does not create a page or teach anyone else the association.
    pub fn choose_written_form(
        &mut self,
        person: u64,
        association: game_language::writing::Association,
    ) -> Result<(), String> {
        self.choose_written_forms(&[(person, association)])
    }

    /// Commit disjoint people’s independent written-form choices together.
    pub fn choose_written_forms(
        &mut self,
        choices: &[(u64, game_language::writing::Association)],
    ) -> Result<(), String> {
        if choices.par_windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err("invalid written-form choices".into());
        }
        if choices.is_empty() {
            return Ok(());
        }
        let language = self
            .social
            .as_ref()
            .and_then(|social| social.language.as_ref())
            .ok_or("personal language is disabled")?;
        if choices.par_iter().any(|(person, association)| {
            self.core
                .people
                .binary_search_by_key(person, |row| row.id)
                .ok()
                .is_none_or(|index| self.core.people[index].health == 0)
                || language
                    .minds
                    .binary_search_by_key(person, |mind| mind.person)
                    .ok()
                    .is_none_or(|index| {
                        !language.minds[index]
                            .words
                            .iter()
                            .any(|word| word.sounds == association.sounds)
                    })
        }) {
            return Err("person cannot choose that spoken form".into());
        }
        let language = self
            .social
            .as_mut()
            .and_then(|social| social.language.as_mut())
            .expect("language checked");
        std::sync::Arc::make_mut(
            language
                .writing
                .as_mut()
                .ok_or("personal writing forms are disabled")?,
        )
        .assign_batch(choices, language.rules.sounds.len())
        .map_err(str::to_owned)
    }

    /// Choose an association supported by each person's own retained observation.
    pub fn choose_remembered_forms(
        &mut self,
        choices: &[(u64, u64, game_language::writing::Association)],
    ) -> Result<(), String> {
        if choices.par_windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err("invalid remembered-form choices".into());
        }
        if choices.is_empty() {
            return Ok(());
        }
        let language = self
            .social
            .as_ref()
            .and_then(|social| social.language.as_ref())
            .ok_or("personal language is disabled")?;
        let forms = language
            .writing
            .as_ref()
            .ok_or("personal writing forms are disabled")?;
        if choices.par_iter().any(|(person, page, form)| {
            self.core
                .people
                .binary_search_by_key(person, |row| row.id)
                .ok()
                .is_none_or(|index| self.core.people[index].health == 0)
                || {
                    let key = (*person, *page);
                    let start = forms.observations.partition_point(|row| (row.person, row.page) < key);
                    !forms.observations[start..].iter()
                        .take_while(|row| (row.person, row.page) == key)
                        .any(|row| row.heard.as_ref() == Some(&form.sounds) && row.marks == form.marks)
                }
        }) {
            return Err("person lacks that remembered observation".into());
        }
        let assignments: Vec<_> = choices
            .par_iter()
            .map(|(person, _, form)| (*person, form.clone()))
            .collect();
        let language = self
            .social
            .as_mut()
            .and_then(|social| social.language.as_mut())
            .expect("language checked");
        std::sync::Arc::make_mut(language.writing.as_mut().expect("writing checked"))
            .assign_batch(&assignments, language.rules.sounds.len())
            .map_err(str::to_owned)
    }

    pub(super) fn next_social_encounter(&self) -> Option<u64> {
        let clock = self.social.as_ref()?.elapsed?;
        u64::try_from(clock.next_at().saturating_sub(self.core.simulated_millis())).ok()
    }

    /// Run a pending opportunity for personal social choices.
    pub fn meet_autonomously(
        &mut self,
        occupied: &[u64],
    ) -> Result<Vec<game_social::Encounter>, String> {
        Ok(self.advance_dynamics_autonomously(occupied)?.meetings)
    }
    /// Advance due social and legacy disease owners, sharing actual meetings.
    pub fn advance_dynamics_autonomously(
        &mut self,
        occupied: &[u64],
    ) -> Result<CoreDynamicsResults, String> {
        self.advance_dynamics_with_alternatives(occupied, false)
    }

    pub(super) fn advance_dynamics_with_alternatives(
        &mut self,
        occupied: &[u64],
        decision_due: bool,
    ) -> Result<CoreDynamicsResults, String> {
        if occupied.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            return Err("invalid occupied people".into());
        }
        let tick = self.core.physical.tick();
        let now = self.core.simulated_millis();
        let social = self.social.as_ref().filter(|owner| {
            owner.legacy_due(tick) || owner.elapsed.is_some_and(|clock| clock.next_at() == now)
        });
        let health = self.health.as_ref().filter(|owner| {
            tick > 0 && owner.last_tick != Some(tick) && owner.owner.time_unit_millis.is_none()
        });
        if social.is_none() && health.is_none() {
            return Ok(CoreDynamicsResults::default());
        }
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.has_due_event()?
        {
            return Err("publish pending interval events before social choices".into());
        }
        let rest = self.blocked_with_rest(occupied);
        let occupied = rest.as_deref().unwrap_or(occupied);
        let mut busy = occupied.to_vec();
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|row| row.phase == game_lot_runtime::Phase::Working && !self.work_is_voluntarily_paused(row.job.id))
                .map(|row| row.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        let profiles: Vec<_> = social
            .and(self.schedule.as_ref())
            .and_then(|schedule| schedule.personal_choices.as_ref())
            .map_or_else(Vec::new, |people| {
                people
                    .par_iter()
                    .filter(|person| {
                        person.preferences.binary_search_by_key(
                            &personal_choice::MEETING, |preference| preference.domain
                        ).is_ok() && busy.binary_search(&person.id).is_err()
                    })
                    .collect()
            });
        let mut domains: Vec<_> = if decision_due {
            profiles.par_iter().flat_map_iter(|person| {
                person.preferences.iter().filter_map(|preference| {
                    (preference.enabled && preference.domain != personal_choice::MEETING)
                        .then_some(preference.domain)
                })
            }).collect()
        } else {
            Vec::new()
        };
        domains.par_sort_unstable();
        domains.dedup();
        let alternatives = if !domains.is_empty() {
            self.choice_candidates(&busy, |domain| domains.binary_search(&domain).is_ok())?
        } else {
            Vec::new()
        };
        let seed = self.core.seed;
        let round = self.core.decision_time_key();
        let best: Vec<_> = profiles
            .par_iter()
            .map(|profile| {
                let start = alternatives.partition_point(|row| row.actor < profile.id);
                alternatives[start..]
                    .iter()
                    .take_while(|row| row.actor == profile.id)
                    .filter_map(|row| rank(profile, row.key, row.magnitude(), seed, round))
                    .max()
            })
            .collect();
        let opinions = self.opinions.as_ref()
            .filter(|_| !profiles.is_empty())
            .map(game_opinions::Opinions::ordered_index);
        let meeting_choice = |actor, partner, pressured| {
            let Ok(index) = profiles.binary_search_by_key(&actor, |profile| profile.id) else {
                return true;
            };
            let attitudes =
                opinions.as_ref().map_or((0, 0, 0, 0), |index| index.subjective(actor, partner));
            let (_, affinity, fear, obligation) = attitudes;
            let mood = social.and_then(|owner| owner.wellbeing.as_ref())
                .map_or(0, |owner| owner.meeting_motive(actor, now, attitudes, pressured));
            let incentive = if pressured {
                fear.saturating_add(obligation).min(i64::MAX as u64) as i64
            } else {
                0
            };
            rank(
                profiles[index],
                meeting_key(partner),
                i64::from(affinity).saturating_add(incentive).saturating_add(mood),
                seed,
                round,
            ).is_some_and(|rank| best[index].is_none_or(|alternative| rank > alternative))
        };
        let elapsed = social.and_then(|owner| owner.elapsed);
        let social_round = elapsed
            .map(|mut clock| {
                clock.completed = clock
                    .completed
                    .checked_add(1)
                    .ok_or("social clock exhausted")?;
                Ok::<_, &str>(clock)
            })
            .transpose()?;
        let communication_time =
            social.map_or(Ok(tick), |owner| owner.communication_time(tick, now))?;
        let opening = game_economy_dynamics::Dynamics {
            social: social.map(|owner| owner.owner.clone()),
            personality: None,
            disease: health.map(|owner| owner.clone().owner),
            treatment: vec![],
            claims: None,
        };
        let inquiry_meetings = self
            .taking
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.inquiry_meetings_at(tick, Some(now)));
        let partition = |person| self.local_partition(person);
        let contact = |a, b| self.same_local_endpoint(a, b);
        let walking = self.walking().is_some() || self.confinement().is_some();
        let (mut next, damage) = opening.prepare_effects(
            &self.core.people,
            &busy,
            self.opinions.as_ref(),
            (&[], None, &[]),
            game_economy_dynamics::Clock {
                seed: self.core.seed,
                tick,
                social_round: social_round.map(|clock| clock.completed),
                travel: None,
                partition: walking.then_some(&partition),
                local: None,
                contact: walking.then_some(&contact),
                speak: walking.then_some(&contact),
                opening: None,
                missions: None,
                inquiry_meetings: &inquiry_meetings,
                personality_override: self.personality.as_ref(),
                encounter_choice: (!profiles.is_empty()).then_some(&meeting_choice),
            },
        )?;
        if let (Some(previous), Some(disease)) = (health, &mut next.disease) {
            disease.events.par_extend(
                previous
                    .owner
                    .events
                    .par_iter()
                    .filter(|event| {
                        event.tick == tick && event.kind == game_disease::EventKind::Treated
                    })
                    .cloned(),
            );
            disease.events.par_sort_unstable_by_key(|event| {
                (
                    event.person,
                    event.strain,
                    match event.kind {
                        game_disease::EventKind::Recovered => 0,
                        game_disease::EventKind::Infected => 1,
                        game_disease::EventKind::Treated => 2,
                    },
                    event.source,
                )
            });
        }
        let meetings: Vec<_> = next
            .social
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.events.par_iter().cloned().collect());
        let mut choices: Vec<_> = if profiles.is_empty() {
            Vec::new()
        } else {
            meetings.par_iter().flat_map_iter(|meeting| {
                [(meeting.a, meeting.b), (meeting.b, meeting.a)]
                    .into_iter()
                    .filter(|(actor, _)| {
                        profiles.binary_search_by_key(actor, |profile| profile.id).is_ok()
                    })
                    .map(|(actor, partner)| CoreChoiceEvent {
                        tick,
                        offset_millis: offset,
                        actor,
                        key: Some(meeting_key(partner)),
                        outcome: CoreChoiceOutcome::Accepted,
                    })
            }).collect()
        };
        choices.par_sort_unstable_by_key(|event| event.actor);
        let (elapsed_health, elapsed_disease_events) = self
            .health
            .as_ref()
            .filter(|health| {
                health.owner.time_unit_millis.is_some()
                    && !meetings.is_empty()
                    && !health.owner.cases.is_empty()
                    && health
                        .owner
                        .strains
                        .iter()
                        .any(|strain| strain.transmission_per_million > 0)
            })
            .map(|health| {
                let contacts = game_economy_dynamics::contacts_for_disease(
                    &meetings, tick, walking.then_some(&contact),
                );
                self.stage_encounter_health(health, None, &contacts, tick)
            })
            .transpose()?
            .map_or_else(
                || (None, Vec::new()),
                |(staged, events)| (Some(staged), events),
            );
        let mechanical_claims = social
            .and_then(|owner| owner.language.as_ref())
            .and_then(|_| self.mechanical_claim_offers(&meetings));
        let proposed_quotes = (elapsed.is_some() && !meetings.is_empty())
            .then(|| self.stocking_quotes(&meetings, now)).flatten();
        let language_opening = social.and_then(|owner| owner.language.as_ref());
        let language_projection = language_opening.and_then(|owner| {
            owner.project_encounters(meetings.iter().map(|meeting| (meeting.a, meeting.b)))
        });
        let language_opening = language_projection.as_ref().or(language_opening);
        let (mut language, stocking_citations) = language_opening
            .map(|language| {
                let topic_defaults = language.rules.topic_defaults;
                if proposed_quotes.is_none() && topic_defaults.is_none() && language
                    .minds
                    .par_iter()
                    .all(|mind| mind.topic_policy.is_none())
                {
                    let rows: Vec<_> = meetings
                        .par_iter()
                        .map(|meeting| game_language::Meeting {
                            a: meeting.a,
                            b: meeting.b,
                            meaning: game_language::Meaning::Place(meeting.region),
                        })
                        .collect();
                    return language
                        .prepare(&rows, self.core.seed, communication_time)
                        .map(|language| (language, Vec::new()))
                        .map_err(str::to_owned);
                }
                // Topics use a person's own observations and interpretations. An
                // interpretation can differ from the signaler's private intention.
                let signal_topics = (topic_defaults.is_some_and(|preferences| {
                    preferences.signal.is_some() || preferences.need.is_some()
                }) || language
                    .minds
                    .par_iter()
                    .any(|mind| {
                        mind.topic_policy.as_ref().is_some_and(|policy| {
                            policy.preferences.iter().any(|row| {
                                row.enabled
                                    && matches!(
                                        row.meaning,
                                        game_language::Meaning::Signal(_)
                                            | game_language::Meaning::Need(_)
                                    )
                            })
                        })
                    }))
                    .then(|| {
                        let mut rows = Vec::new();
                        if let Some(signals) = social.and_then(|owner| owner.signals.as_ref()) {
                            rows.par_extend(
                                signals
                                    .events
                                    .par_iter()
                                    .filter(|event| {
                                        let preceding = elapsed.map_or_else(
                                            || tick.checked_sub(1),
                                            |clock| u64::try_from(clock.last_at()).ok(),
                                        );
                                        event.noticed && Some(event.tick) == preceding
                                    })
                                    .flat_map_iter(|event| {
                                        std::iter::once((
                                            event.observer,
                                            event.actor,
                                            game_language::Meaning::Signal(event.form),
                                        ))
                                        .chain(
                                            event.interpreted.map(|need| {
                                                (
                                                    event.observer,
                                                    event.actor,
                                                    game_language::Meaning::Need(need),
                                                )
                                            }),
                                        )
                                    }),
                            );
                            rows.par_extend(meetings.par_iter().flat_map_iter(|meeting| {
                                [meeting.a, meeting.b].into_iter()
                                    .filter_map(|person| {
                                        let slot = signals.minds
                                            .binary_search_by_key(&person, |mind| mind.person)
                                            .ok()?;
                                        Some(&signals.minds[slot])
                                    })
                                    .flat_map(|mind| mind.observations.iter().flat_map(move |event| {
                                        std::iter::once((
                                            mind.person,
                                            event.actor,
                                            game_language::Meaning::Signal(event.form),
                                        )).chain(event.interpreted.map(|need| (
                                            mind.person,
                                            event.actor,
                                            game_language::Meaning::Need(need),
                                        )))
                                    }))
                            }));
                            rows.par_sort_unstable();
                            rows.dedup();
                        }
                        rows
                    });
                let mechanical_topics = language
                    .minds
                    .par_iter()
                    .any(|mind| {
                        mind.topic_policy.as_ref().is_some_and(|policy| {
                            mind.mechanical_interest.is_some()
                                || policy.preferences.iter().any(|row| {
                                    row.enabled
                                        && matches!(
                                            row.meaning,
                                            game_language::Meaning::MechanicalResult { .. }
                                        )
                                })
                        })
                    })
                    .then(|| self.joint_mechanical_topics())
                    .flatten();
                let name_preferences = |person| {
                    language
                        .minds
                        .binary_search_by_key(&person, |mind| mind.person)
                        .ok()
                        .and_then(|index| language.minds[index].topic_policy.as_ref())
                        .into_iter()
                        .flat_map(|policy| &policy.preferences)
                        .filter_map(|row| match row.meaning {
                            game_language::Meaning::Person(target) if row.enabled => Some(target),
                            _ => None,
                        })
                };
                let stocking_preferences = |person| {
                    language.minds.binary_search_by_key(&person, |mind| mind.person).ok()
                        .and_then(|index| language.minds[index].topic_policy.as_ref())
                        .into_iter()
                        .flat_map(|policy| &policy.preferences)
                        .filter_map(|row| (row.enabled && matches!(row.meaning, game_language::Meaning::Stocking { .. }))
                            .then_some(row.meaning))
                };
                let remembers = |person: u64, target: u64| {
                    // The staged graph is ordered. Disjoint meetings cannot add a
                    // new pair between a participant and an absent subject.
                    let pair = (person.min(target), person.max(target));
                    next.social.as_ref().is_some_and(|next| {
                        next.relationships
                            .binary_search_by_key(&pair, |row| (row.a, row.b))
                            .ok()
                            .is_some_and(|index| {
                                social.is_some_and(|owner| owner.remembers(
                                    &next.relationships[index],
                                    social_round.map_or(tick, |clock| clock.completed),
                                ))
                            })
                    })
                };
                let topics = |person: u64, other: u64, region: u64| {
                    let mut topics = vec![game_language::Meaning::Place(region)];
                    topics.extend(stocking_preferences(person).chain(stocking_preferences(other)).filter(|&meaning| {
                        let game_language::Meaning::Stocking { store, .. } = meaning else { return false; };
                        self.knows_stocking_place(person, region, store)
                    }));
                    let mind = language
                        .minds
                        .binary_search_by_key(&person, |mind| mind.person)
                        .ok()
                        .map(|index| &language.minds[index]);
                    let policy = mind.and_then(|mind| mind.topic_policy.as_ref());
                    if policy.is_none() && let Some(defaults) = topic_defaults {
                        if defaults.person.is_some() {
                            topics.push(game_language::Meaning::Person(other));
                        }
                        if defaults.object.is_some()
                            && let Some(holder) =
                                self.core.physical.custody(game_lots::Place::Person(person))
                        {
                            let instant = self.core.physical.lot_instant(tick);
                            topics.extend(holder.lots.chunk_by(|a, b| a.good == b.good)
                                .filter_map(|lots| {
                                    lots.iter().any(|lot| lot.expires_at.is_none_or(|at| at > instant))
                                        .then_some(game_language::Meaning::Object(lots[0].good))
                                })
                                .take(8));
                        }
                        if (defaults.signal.is_some() || defaults.need.is_some())
                            && let Some(rows) = &signal_topics
                        {
                            let start = rows.partition_point(|row| (row.0, row.1) < (person, other));
                            topics.extend(rows[start..].iter()
                                .take_while(|row| (row.0, row.1) == (person, other))
                                .map(|row| row.2));
                        }
                    }
                    if let Some(policy) = policy
                        && policy.preferences.iter().any(|row| {
                            row.enabled && matches!(row.meaning, game_language::Meaning::Object(_))
                        })
                        && let Some(holder) =
                            self.core.physical.custody(game_lots::Place::Person(person))
                    {
                        for preference in &policy.preferences {
                            let game_language::Meaning::Object(good) = preference.meaning else {
                                continue;
                            };
                            if !preference.enabled {
                                continue;
                            }
                            let start = holder.lots.partition_point(|lot| lot.good < good);
                            if holder.lots[start..]
                                .iter()
                                .take_while(|lot| lot.good == good)
                                .any(|lot| {
                                    lot.expires_at.is_none_or(|expires| {
                                        expires > self.core.physical.lot_instant(tick)
                                    })
                                })
                            {
                                topics.push(preference.meaning);
                            }
                        }
                    }
                    topics.extend(
                        name_preferences(person)
                            .chain(name_preferences(other))
                            .filter(|&target| {
                                target == person
                                    || target == other
                                    || remembers(person, target)
                            })
                            .map(game_language::Meaning::Person),
                    );
                    if let Some(policy) = policy {
                        topics.extend(policy.preferences.iter().filter_map(|preference| {
                            match preference.meaning {
                                game_language::Meaning::Signal(_)
                                | game_language::Meaning::Need(_)
                                    if preference.enabled
                                        && signal_topics.as_ref().is_some_and(|rows| {
                                            rows.binary_search(&(person, other, preference.meaning))
                                                .is_ok()
                                        }) =>
                                {
                                    Some(preference.meaning)
                                }
                                game_language::Meaning::MechanicalResult { .. }
                                    if preference.enabled
                                        && mechanical_topics.as_ref().is_some_and(|rows| {
                                            rows.binary_search(&(
                                                person.min(other),
                                                person.max(other),
                                                preference.meaning,
                                            ))
                                            .is_ok()
                                        }) =>
                                {
                                    Some(preference.meaning)
                                }
                                _ => None,
                            }
                        }));
                    }
                    if mind.is_some_and(|mind| {
                        mind.mechanical_interest.is_some() && mind.topic_policy.is_some()
                    }) && let Some(rows) = &mechanical_topics
                    {
                        let pair = (person.min(other), person.max(other));
                        let begin = rows.partition_point(|row| (row.0, row.1) < pair);
                        topics.extend(
                            rows[begin..]
                                .iter()
                                .take_while(|row| (row.0, row.1) == pair)
                                .map(|row| row.2),
                        );
                    }
                    topics.sort_unstable();
                    topics.dedup();
                    topics
                };
                let rows: Vec<_> = meetings
                    .par_iter()
                    .map(|meeting| game_language::GroundedMeeting {
                        a: meeting.a,
                        b: meeting.b,
                        a_topics: topics(meeting.a, meeting.b, meeting.region),
                        b_topics: topics(meeting.b, meeting.a, meeting.region),
                    })
                    .collect();
                let opinions = language
                    .minds
                    .par_iter()
                    .any(|mind| mind.naming.is_some())
                    .then(|| self.opinions.as_ref().map(game_opinions::Opinions::ordered_index))
                    .flatten();
                let affinity = |observer, target| {
                    opinions
                        .as_ref()
                        .map_or(0, |index| index.affinity(observer, target))
                };
                language
                    .prepare_with_citations(
                        &rows,
                        mechanical_claims.as_deref(),
                        proposed_quotes.as_deref(),
                        self.core.seed,
                        communication_time,
                        &affinity,
                    )
                    .map_err(str::to_owned)
            })
            .transpose()?
            .map_or_else(|| (None, Vec::new()), |(language, citations)| (Some(language), citations));
        let assessment_changes = match (language_opening, language.as_mut()) {
            (Some(opening), Some(next)) => self.stage_spoken_assessments(opening, next)?,
            _ => Vec::new(),
        };
        let written_explanations = match (language_opening, language.as_mut()) {
            (Some(opening), Some(next)) => {
                self.stage_written_explanations(opening, next, &meetings, communication_time)?
            }
            _ => Vec::new(),
        };
        let signals = social
            .and_then(|social| social.signals.as_ref())
            .map(|signals| {
                let contacts: Vec<_> = meetings
                    .par_iter()
                    .filter_map(|meeting| {
                        let a = person(&self.core.people, meeting.a)
                            .expect("known meeting participant");
                        let b = person(&self.core.people, meeting.b)
                            .expect("known meeting participant");
                        (!a.controlled && !b.controlled).then_some(game_signals::Contact {
                            a: meeting.a,
                            b: meeting.b,
                            a_hunger: a.hunger,
                            b_hunger: b.hunger,
                        })
                    })
                    .collect();
                let locations =
                    game_economy_person::travel::Colocation::new(self.core.travel.as_ref());
                let directed: Vec<_> = signals
                    .directed_targets()
                    .into_par_iter()
                    .filter_map(|(actor, observer)| {
                        let a = person(&self.core.people, actor)?;
                        let b = person(&self.core.people, observer)?;
                        (!a.controlled
                            && a.health > 0
                            && b.health > 0
                            && locations
                                .region((a.id, a.region), (b.id, b.region))
                                .is_some()
                            && crate::local_walking::people_together(self.walking(), a, b))
                        .then_some(game_signals::Directed {
                            actor,
                            observer,
                            hunger: a.hunger,
                        })
                    })
                    .collect();
                signals
                    .prepare_with_directed_at(
                        &contacts, &directed, self.core.seed, communication_time,
                        Some(self.core.simulated_millis()),
                    )
                    .map_err(str::to_owned)
            })
            .transpose()?;
        let mut disease_events: Vec<_> = next
            .disease
            .as_ref()
            .map_or_else(Vec::new, |owner| owner.events.par_iter().cloned().collect());
        disease_events.par_extend(elapsed_disease_events);
        let mut opinions = next.social.as_ref().map(|_| self.opinions.clone());
        if let Some(opinions) = &mut opinions {
            game_economy_dynamics::learn_social(opinions, Some(&next), tick);
            if let Some(opinions) = opinions {
                opinions.apply_personal_changes(&assessment_changes, tick);
            }
        }
        if let Some(signals) = &signals {
            let changes: Vec<_> = signals
                .feeling_changes()
                .into_par_iter()
                .map(|change| game_opinions::PersonalChange {
                    observer: change.observer,
                    target: change.target,
                    trust: change.reaction.trust,
                    affinity: change.reaction.affinity,
                    fear: change.reaction.fear,
                    obligation: change.reaction.obligation,
                })
                .collect();
            if !changes.is_empty() {
                let current = opinions.get_or_insert_with(|| self.opinions.clone());
                if let Some(opinions) = current {
                    opinions.apply_personal_changes(&changes, tick);
                }
            }
        }
        let mut knowledge = if let (Some(owner), Some(_)) = (&self.knowledge, &next.social) {
            let view = self.core.physical.stock_view(tick)?;
            game_economy_knowledge::advance(
                Some(owner),
                &self.core.people,
                self.core.physical.goods(),
                &view,
                next.social.as_ref(),
                self.opinions.as_ref(),
                game_economy_knowledge::ObservationAccess {
                    now: self.stock_time(),
                    not_at_stock: self
                        .block_away_from_stock(&busy)
                        .as_deref()
                        .unwrap_or(&busy),
                },
            )?
        } else {
            None
        };
        let stock_question_draft = self.stage_stock_questions(&meetings, knowledge.as_mut())?;
        let (taking, restitution, inquiries) = self
            .taking
            .as_ref()
            .filter(|owner| {
                (!owner.report_policies.is_empty() && !meetings.is_empty())
                    || (!owner.inquiry_initiatives.is_empty() && !meetings.is_empty())
                    || !owner.complaints.is_empty()
            })
            .map_or_else(|| (None, Vec::new(), Vec::new()), |previous| {
                let mut owner = previous.clone();
                let contacts: Vec<_> = meetings
                    .par_iter()
                    .map(|event| (event.a, event.b))
                    .collect();
                let changes = self.stage_taking_contacts(&mut owner, &contacts, tick);
                let restitution = self.stage_restitution_recommendations(&mut owner, previous, &contacts);
                let inquiries = owner.initiate_inquiries(previous, &contacts, tick, now, self.core.seed, &|id| {
                    person(&self.core.people, id).is_some_and(|actor| !actor.controlled && actor.health != 0)
                });
                if !changes.is_empty() {
                    let current = opinions.get_or_insert_with(|| self.opinions.clone());
                    if let Some(opinions) = current {
                        opinions.apply_personal_changes(&changes, tick);
                    }
                }
                (Some(owner), restitution, inquiries)
            });
        let teaching = next
            .social
            .as_ref()
            .and_then(|social| self.stage_skill_teaching(social, tick));
        let recipe_learning = if let Some(knowledge) = self
            .skills
            .as_ref()
            .and_then(|skills| skills.owner.recipe_knowledge.as_ref())
        {
            let pairs: Vec<_> = meetings
                .par_iter()
                .filter(|event| {
                    [event.a, event.b].into_iter().all(|person| {
                        self.core
                            .people
                            .binary_search_by_key(&person, |row| row.id)
                            .ok()
                            .is_some_and(|index| {
                                !self.core.people[index].controlled
                                    && self.core.people[index].health > 0
                            })
                    })
                })
                .map(|event| (event.a, event.b))
                .collect();
            let pressured: std::collections::HashSet<_> = meetings
                .par_iter()
                .flat_map_iter(|event| {
                    event
                        .pressured_people()
                        .map(|person| (person, if person == event.a { event.b } else { event.a }))
                })
                .collect();
            let policies: std::collections::HashMap<_, _> = next
                .social
                .as_ref()
                .into_iter()
                .flat_map(|social| social.pressures.iter())
                .filter(|policy| policy.enabled)
                .map(|policy| (policy.person, policy))
                .collect();
            let opinions = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
            let staged = knowledge
                .meet(&pairs, tick, |teacher, student| {
                    pressured.contains(&(teacher, student))
                        || policies.get(&teacher).is_some_and(|policy| {
                            opinions.as_ref().is_some_and(|opinions| {
                                let (fear, obligation) = opinions.feelings(teacher, student);
                                policy.responds(fear, obligation)
                            })
                        })
                })
                .map_err(str::to_owned)?;
            staged.or_else(|| {
                (!knowledge.events.is_empty()).then(|| {
                    let mut cleared = knowledge.parallel_copy();
                    cleared.events.clear();
                    cleared
                })
            })
        } else {
            None
        };
        let mechanical_testimony =
            language
                .as_ref()
                .zip(mechanical_claims.as_ref())
                .and_then(|(language, offers)| {
                    self.stage_mechanical_testimony(&language.events, &meetings, offers, tick)
                });
        let writing = self.writing.as_ref().and_then(|opening| {
            if opening.study.is_empty() || meetings.is_empty() {
                return None;
            }
            let mut owner = opening.clone();
            owner.advance_study(opening, &self.core.physical, &[], &meetings, tick);
            Some(owner)
        });
        if let Some(frame) = &teaching
            && self
                .opinions
                .as_ref()
                .is_some_and(|owner| owner.tracks_teaching_reactions())
        {
            let current = opinions.get_or_insert_with(|| self.opinions.clone());
            if let Some(opinions) = current {
                opinions.learn_teaching_pairs(&frame.lessons, tick);
            }
        }
        let route_reports = self
            .core
            .travel
            .as_ref()
            .map(|travel| {
                crate::route_sharing::prepare(
                    travel,
                    &self.core.people,
                    self.opinions.as_ref(),
                    &meetings,
                )
            })
            .unwrap_or_default();
        let mut travel = (!route_reports.is_empty())
            .then(|| self.core.travel.clone().expect("reports need travel"));
        if let Some(travel) = &mut travel {
            travel.receive_reports(&route_reports);
        }
        let damage: Vec<_> = damage.par_iter().filter_map(|effect| {
            let index = self.core.people.binary_search_by_key(&effect.person, |row| row.id).ok()?;
            let health = self.core.people[index].health;
            let remaining = health.saturating_sub(effect.amount);
            (remaining != health).then_some((index, remaining))
        }).collect();
        let generation = if !damage.is_empty() {
            Some(
                self.core
                    .generation
                    .checked_add(1)
                    .ok_or("core revision overflow")?,
            )
        } else {
            None
        };
        let (language_events, signal_events, learned_recipes) = if elapsed.is_some() {
            (
                language
                    .as_ref()
                    .map_or_else(Vec::new, |owner| owner.events.clone()),
                signals
                    .as_ref()
                    .map_or_else(Vec::new, |owner| owner.events.clone()),
                recipe_learning
                    .as_ref()
                    .map_or_else(Vec::new, |owner| owner.events.clone()),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        let storage_reports = if let Some(transport) = &mut self.local_transport
            && elapsed.is_some()
            && !meetings.is_empty()
            && transport.has_storage_testimony()
        {
            let pairs: Vec<_> = meetings.par_iter().map(|event| (event.a, event.b)).collect();
            let reports = transport.share_storage_observations(
                &pairs, &self.core.people, self.opinions.as_ref(), now,
            );
            transport.receive_storage_reports(&reports);
            reports
        } else {
            Vec::new()
        };
        let heard_proposals: Vec<_> = if let Some(language) = &language
            && self.local_transport.as_ref().is_some_and(|owner| owner.discussion.is_some())
        {
            language.events.par_iter().filter_map(|event| {
                let game_language::Meaning::Stocking { store, good, support } = event.interpreted? else { return None; };
                let region = person(&self.core.people, event.listener)?.region?;
                self.knows_stocking_place(event.listener, region, store).then_some((
                    event.listener, store, good, game_economy_local_transport::discussion::Heard {
                        speaker: event.speaker, at_millis: now, support,
                    },
                ))
            }).collect()
        } else {
            Vec::new()
        };
        let discrepancies = self.remember_stocking_speech(&heard_proposals, &stocking_citations, now);
        if !discrepancies.is_empty()
            && self.opinions.as_ref().is_some_and(|owner| owner.tracks_report_discrepancy())
        {
            let stage = opinions.get_or_insert_with(|| self.opinions.clone());
            if let Some(owner) = stage {
                owner.learn_report_discrepancies(&discrepancies, tick);
            }
        }
        let mut wellbeing = Vec::new();
        if let Some(owner) = next.social {
            let social = self.social.as_mut().expect("prepared social owner");
            social.owner = owner;
            social.last_tick = elapsed.is_none().then_some(tick);
            social.elapsed = social_round;
            if language_projection.is_some() {
                social
                    .language
                    .as_mut()
                    .expect("language projection has an owner")
                    .publish_projected_encounters(language.expect("prepared language projection"));
            } else {
                social.language = language;
            }
            social.signals = signals;
            if !meetings.is_empty()
                && let Some(affect) = &mut social.wellbeing
            {
                let attitudes = self.opinions.as_ref().map(game_opinions::Opinions::ordered_index);
                wellbeing = affect.observe(&meetings, now, |person, other| {
                    attitudes.as_ref().map_or((0, 0, 0, 0), |index| index.subjective(person, other))
                });
            }
        }
        if let Some(owner) = next.disease {
            let treatment = self
                .health
                .as_mut()
                .map(|health| std::mem::take(&mut health.treatment))
                .unwrap_or_default();
            self.health = Some(CoreHealth {
                owner,
                treatment,
                last_tick: Some(tick),
            });
        }
        if let Some(staged) = elapsed_health {
            self.health = Some(staged);
        }
        if let Some(opinions) = opinions {
            self.opinions = opinions;
        }
        if let Some(taking) = taking {
            self.taking = Some(taking);
        }
        if let Some(frame) = teaching {
            if frame.rate_changed {
                self.skill_rates = Some(frame.skills.owner.index());
            }
            self.skills = Some(frame.skills);
        }
        if let Some(knowledge) = recipe_learning {
            self.skills
                .as_mut()
                .expect("recipe knowledge has a skill owner")
                .owner
                .recipe_knowledge = Some(knowledge);
        }
        if let Some(memories) = mechanical_testimony {
            self.publish_mechanical_testimony(memories);
        }
        if let Some(knowledge) = knowledge {
            self.knowledge = Some(knowledge);
        }
        let stock_questions = self.publish_stock_questions(stock_question_draft);
        if let Some(writing) = writing {
            self.writing = Some(writing);
        }
        if let Some(travel) = travel {
            self.core.travel = Some(travel);
        }
        if let Some(generation) = generation {
            for (index, health) in damage {
                self.core.people[index].health = health;
            }
            self.core.generation = generation;
            self.work_checked_revision = None;
        }
        self.remember_meetings(&meetings, now);
        let personal_inquiry = self.discuss_personal_facts(&meetings);
        let peer_recognitions = self.learn_from_childhood_meetings(&meetings, now);
        Ok(CoreDynamicsResults {
            encounter_at_millis: elapsed.map(|_| now),
            meetings,
            wellbeing,
            disease_events,
            written_explanations,
            language_events,
            stocking_citations,
            stock_questions,
            personal_inquiry,
            signal_events,
            recipe_learning: learned_recipes,
            peer_recognitions,
            choices,
            storage_reports,
            restitution,
            inquiries,
        })
    }
}
