//! Summaries of attributed actions in the archive, outside simulation state.
#[path = "chronicle/crew_turnover.rs"]
mod crew_turnover;
#[path = "chronicle/infrastructure.rs"]
mod infrastructure;
#[path = "chronicle/technologies.rs"]
mod technologies;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SupplyGroup {
    recipient: u64,
    suppliers: Vec<u64>,
}

struct SupplyEpisode {
    first: u64,
    last: u64,
}

struct ExpeditionParticipation {
    first_year: u64,
    latest_year: u64,
    people: BTreeSet<u64>,
    joined: u64,
    joined_under_pressure: u64,
}

#[derive(Default)]
struct CrewParticipation {
    helpers: BTreeSet<u64>,
    starts: u64,
    years: BTreeMap<u64, CrewYear>,
}

#[derive(Default)]
struct CrewYear {
    helpers: BTreeMap<u64, u64>,
    starts: u64,
}

impl CrewParticipation {
    fn record(&mut self, year: u64, helper: u64) {
        self.starts = self.starts.saturating_add(1);
        self.helpers.insert(helper);
        let annual = self.years.entry(year).or_default();
        annual.starts = annual.starts.saturating_add(1);
        let starts = annual.helpers.entry(helper).or_default();
        *starts = starts.saturating_add(1);
    }

    fn summary(&self, lead: u64) -> Value {
        let peak = self
            .years
            .iter()
            .max_by_key(|(year, row)| (row.starts, row.helpers.len(), std::cmp::Reverse(**year)))
            .map(|(year, row)| {
                json!({
                    "year": year, "starts": row.starts, "helpers": row.helpers.len()
                })
            });
        json!({
            "lead": lead, "helpers": self.helpers, "starts": self.starts,
            "first_year": self.years.first_key_value().map(|(year, _)| year),
            "last_year": self.years.last_key_value().map(|(year, _)| year),
            "peak": peak,
            "years": self.years.iter().map(|(year, row)| json!({
                "year": year, "starts": row.starts, "helpers": row.helpers.keys().collect::<Vec<_>>()
            })).collect::<Vec<_>>(),
        })
    }
}

struct RecipeTransmission {
    first_year: u64,
    last_year: u64,
    teachers: BTreeSet<u64>,
    learners: BTreeSet<u64>,
}

#[derive(Default)]
pub(super) struct Chronicle {
    recipes: BTreeMap<u64, String>,
    lexicon: super::lexicon::LexiconHistory,
    coordination: super::coordination::History,
    inherited_traits: super::named_traits::History,
    recipe_learning: BTreeMap<u64, RecipeTransmission>,
    crews: BTreeMap<u64, CrewParticipation>,
    counts: BTreeMap<&'static str, u64>,
    people: BTreeMap<u64, BTreeMap<&'static str, u64>>,
    selected: Vec<Value>,
    previous_delivered: BTreeMap<u64, u64>,
    active_ties: BTreeMap<(u64, u64), u64>,
    repeated_ties: BTreeMap<(u64, u64), (u64, u64, u64)>,
    supply_episodes: BTreeMap<SupplyGroup, Vec<SupplyEpisode>>,
    expedition_participation: BTreeMap<u64, ExpeditionParticipation>,
    invited_departures: BTreeMap<u64, (u64, u64)>,
    mechanical_findings: std::collections::VecDeque<Value>,
    technologies: technologies::Technologies,
    infrastructure: infrastructure::Infrastructure,
}

#[derive(Clone, Copy)]
struct Receipt {
    label: &'static str,
    actor: Option<u64>,
    other: Option<u64>,
}

impl Chronicle {
    pub(super) fn snapshot(&mut self, state: &Value, year: u64, opening: bool) {
        self.lexicon.observe(state, year);
        self.inherited_traits.observe(state, year);
        if opening {
            self.infrastructure.seed_projects(state);
            self.recipes = state
                .pointer("/core/physical/recipes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|row| Some((row["id"].as_u64()?, row["name"].as_str()?.to_owned())))
                .collect();
        }
        let Some(contracts) = state
            .pointer("/agreements/contracts")
            .and_then(Value::as_array)
        else {
            self.coordination.close_year(year);
            return;
        };
        let mut now_active = BTreeMap::new();
        let mut observed = BTreeMap::new();
        for contract in contracts {
            let (Some(id), Some(delivered)) =
                (contract["id"].as_u64(), contract["delivered"].as_u64())
            else {
                continue;
            };
            observed.insert(id, delivered);
            if opening || delivered <= self.previous_delivered.get(&id).copied().unwrap_or(0) {
                continue;
            }
            let (Some(sender), Some(recipient)) =
                (contract["debtor"].as_u64(), contract["creditor"].as_u64())
            else {
                continue;
            };
            if sender != recipient {
                now_active.insert((sender, recipient), year);
            }
        }
        let mut suppliers: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for &pair in now_active.keys() {
            self.coordination.observe(pair.1, pair.0, year, super::coordination::Evidence::Delivery);
            if let Some(&earlier) = self.active_ties.get(&pair)
                && earlier.checked_add(1) == Some(year)
            {
                let entry = self
                    .repeated_ties
                    .entry(pair)
                    .or_insert((earlier, earlier, 1));
                entry.2 += 1 + u64::from(entry.1 != earlier);
                entry.1 = year;
                suppliers.entry(pair.1).or_default().push(pair.0);
            }
        }
        for (recipient, people) in suppliers.into_iter().filter(|(_, people)| people.len() > 1) {
            let episodes = self
                .supply_episodes
                .entry(SupplyGroup {
                    recipient,
                    suppliers: people,
                })
                .or_default();
            let first = year.saturating_sub(1);
            if let Some(last) = episodes.last_mut().filter(|row| row.last == first) {
                last.last = year;
            } else {
                episodes.push(SupplyEpisode { first, last: year });
            }
        }
        self.previous_delivered = observed;
        self.active_ties = now_active;
        self.coordination.close_year(year);
    }

    pub(super) fn observe(&mut self, event: &Value, year: u64, focus: Option<u64>) {
        let Some(kind) = event["kind"].as_str() else {
            return;
        };
        if kind == "elapsed_fauna_events" {
            let count = event["migrations"].as_array().map_or(0, |rows| rows.len()) as u64;
            if count != 0 {
                *self
                    .counts
                    .entry("wildlife corridor crossings")
                    .or_default() += count;
            }
            return;
        }
        if kind == "settled_trades" {
            for row in event["events"].as_array().into_iter().flatten() {
                let (Some(proposer), Some(recipient)) =
                    (row["proposer"].as_u64(), row["recipient"].as_u64())
                else {
                    continue;
                };
                if proposer == 0 || recipient == 0 || proposer == recipient {
                    continue;
                }
                self.coordination.observe(proposer, recipient, year, super::coordination::Evidence::Trade);
                self.coordination.observe(recipient, proposer, year, super::coordination::Evidence::Trade);
                self.record(event, row, year, focus, Receipt {
                    label: "settled bilateral trades",
                    actor: Some(proposer),
                    other: Some(recipient),
                });
            }
            return;
        }
        if kind == "craft_inquiries" {
            for row in event["events"].as_array().into_iter().flatten() {
                let Some(person) = row["person"].as_u64().filter(|id| *id > 0) else {
                    continue;
                };
                let outcome = &row["attempt"]["outcome"];
                let (label, other) = if let Some(peer) = outcome["asked"]["peer"].as_u64() {
                    ("questions about missing craft components", Some(peer))
                } else if outcome["learned"]["plan"]["recipe"].as_u64().is_some() {
                    let learned = &outcome["learned"];
                    let other = learned["evidence"]["peer"].as_u64();
                    let label = if learned["plan"]["substitutes"].as_bool() == Some(true) {
                        "learned craft alternatives"
                    } else {
                        "learned ways to obtain craft components"
                    };
                    (label, other)
                } else if outcome.as_str() == Some("unanswered") {
                    ("unanswered craft questions", None)
                } else if outcome.as_str() == Some("reconsidered") {
                    ("reconsidered craft goals", None)
                } else {
                    continue;
                };
                self.record(event, row, year, focus, Receipt {
                    label, actor: Some(person), other,
                });
            }
            return;
        }
        if kind == "personal_inquiry" {
            for row in event["events"].as_array().into_iter().flatten() {
                let question = &row["question"];
                let (Some(asker), Some(respondent)) =
                    (question["asker"].as_u64(), question["respondent"].as_u64())
                else {
                    continue;
                };
                if asker == 0 || respondent == 0 || asker == respondent {
                    continue;
                }
                let outcome = &row["outcome"];
                let (label, actor, other) = match outcome.as_str() {
                    Some("asked") => ("personal questions about evidence", asker, respondent),
                    Some("declined") => ("declined questions about evidence", respondent, asker),
                    _ if outcome["stated"]["retained"].as_bool() == Some(true) => {
                        ("claims retained by a listener", respondent, asker)
                    }
                    _ if outcome["stated"].is_object() => {
                        ("claims heard and left unretained", respondent, asker)
                    }
                    _ => continue,
                };
                self.record(event, row, year, focus, Receipt {
                    label, actor: Some(actor), other: Some(other),
                });
            }
            return;
        }
        if kind == "work_succession" {
            for row in event["events"].as_array().into_iter().flatten() {
                let (Some(worker), Some(previous)) =
                    (row["worker"].as_u64(), row["previous_worker"].as_u64())
                else {
                    continue;
                };
                if worker == 0 || previous == 0 || worker == previous || row["job"].as_u64().is_none_or(|job| job == 0) {
                    continue;
                }
                self.record(event, row, year, focus, Receipt {
                    label: "takeovers of unfinished work",
                    actor: Some(worker),
                    other: Some(previous),
                });
            }
            return;
        }
        if kind == "crew_starts" {
            for row in event["events"].as_array().into_iter().flatten() {
                let (Some(helper), Some(lead)) = (row["helper"].as_u64(), row["lead"].as_u64())
                else {
                    continue;
                };
                if helper == 0 || lead == 0 || helper == lead {
                    continue;
                }
                self.crews.entry(lead).or_default().record(year, helper);
                self.coordination.observe(lead, helper, year, super::coordination::Evidence::Crew);
                self.record(
                    event,
                    row,
                    year,
                    focus,
                    Receipt {
                        label: if row["pressured"].as_bool() == Some(true) {
                            "decisions to join another person's work under pressure"
                        } else {
                            "decisions to join another person's work"
                        },
                        actor: Some(helper),
                        other: Some(lead),
                    },
                );
            }
            return;
        }
        if matches!(kind, "construction" | "site_repairs") {
            for row in event["events"].as_array().into_iter().flatten() {
                let label = if kind == "construction" && row["site"].as_u64().is_some() {
                    "completed construction"
                } else if kind == "site_repairs" && row["repaired"].as_bool() == Some(true) {
                    "successful site repairs"
                } else {
                    continue;
                };
                if focus.is_none() {
                    self.infrastructure.observe(kind, row, year);
                }
                self.record(event, row, year, focus, Receipt {
                    label,
                    actor: row["person"].as_u64(),
                    other: None,
                });
            }
            return;
        }
        if kind == "site_changes" {
            for (field, label, accepted) in [
                (
                    "demolished",
                    "successfully demolished sites",
                    Some("destroyed"),
                ),
                ("salvaged", "accepted salvage transfers", Some("recovered")),
                ("released", "releases from destroyed barriers", None),
            ] {
                for row in event[field].as_array().into_iter().flatten() {
                    if accepted.is_none_or(|key| row[key].as_bool() == Some(true)) {
                        if focus.is_none() {
                            match field {
                                "demolished" => self.infrastructure.observe("demolition", row, year),
                                "salvaged" => self.infrastructure.observe("salvage", row, year),
                                _ => {}
                            }
                        }
                        self.record(
                            event,
                            row,
                            year,
                            focus,
                            Receipt {
                                label,
                                actor: row["person"].as_u64(),
                                other: row["actor"].as_u64(),
                            },
                        );
                    }
                }
            }
            return;
        }
        if kind == "invocation_cost" {
            self.record(
                event,
                event,
                year,
                focus,
                Receipt {
                    label: "accepted invocation costs",
                    actor: event["person"].as_u64(),
                    other: None,
                },
            );
            return;
        }
        if kind == "incapacitations" {
            for row in event["people"].as_array().into_iter().flatten() {
                let Some(died) = row["died"].as_bool() else {
                    continue;
                };
                let label = if died {
                    match row["cause"].as_str() {
                        Some("starvation") => "deaths from starvation",
                        Some("exhaustion") => "deaths from exhaustion",
                        Some("nutrient_deficiency") => "deaths from nutrient deficiency",
                        Some("food_reaction") => "deaths from food reactions",
                        Some("exposure") => "deaths from exposure",
                        Some("illness") => "deaths from illness",
                        Some("deprivation") => "deaths from deprivation of purpose",
                        Some("natural_mortality") => "natural deaths",
                        _ if row["natural_mortality"].as_bool() == Some(true) => "natural deaths",
                        _ => "deaths with unspecified cause",
                    }
                } else {
                    "incapacitations survived"
                };
                self.record(
                    event,
                    row,
                    year,
                    focus,
                    Receipt { label, actor: row["person"].as_u64(), other: None },
                );
            }
            return;
        }
        if kind == "tactical" {
            for row in event["sites"].as_array().into_iter().flatten() {
                let label = if row["collapsed"].as_bool() == Some(true) {
                    if focus.is_none() {
                        self.infrastructure.observe("collapse", row, year);
                    }
                    "tactical strikes on collapsing sites"
                } else {
                    "tactical strikes that damaged sites"
                };
                self.record(
                    event,
                    row,
                    year,
                    focus,
                    Receipt {
                        label,
                        actor: row["actor"].as_u64(),
                        other: None,
                    },
                );
            }
        }
        if !matches!(
            kind,
            "campaign"
                | "care"
                | "care_recognitions"
                | "care_interruptions"
                | "personal_choices"
                | "peer_recognitions"
                | "expeditions"
                | "tactical"
                | "confinement"
                | "mechanical_experiments"
                | "mechanical_preparation"
                | "construction_projects"
                | "hearth_fuel"
                | "social_reactions"
                | "restitution"
                | "inquiries_opened"
                | "mechanical_conclusions"
                | "mechanical_assemblies"
                | "local_carrying"
                | "mechanical_disassemblies"
                | "mechanical_loads"
                | "harvest_products"
                | "elapsed_animal_feeding"
                | "elapsed_hunting"
                | "elapsed_animal_products"
                | "soil_amendments"
                | "pastimes"
                | "heard_performances"
                | "musical_phrases"
                | "work_requests"
                | "maturation"
                | "recipe_learning"
                | "language_events"
                | "stock_questions"
                | "written_explanations"
                | "written_works"
                | "storage_reports"
                | "farm_review"
                | "aspiration_reviews"
                | "elapsed_skill_practice"
                | "elapsed_taking"
                | "chosen_food_departures"
                | "personal_practices"
                | "elapsed_aid"
                | "elapsed_work_terms"
                | "elapsed_direct_giving"
                | "agreement_expiry"
                | "promise_transfers"
                | "promise_declines"
                | "personal_loans"
                | "ground_caches"
                | "trade_units"
                | "store_meals"
                | "endorsements"
        ) {
            return;
        }
        for row in event["events"].as_array().into_iter().flatten() {
            if matches!(kind, "elapsed_direct_giving" | "elapsed_aid" | "elapsed_work_terms")
                && row["kind"].as_str() == Some("gift")
                && row["gift"]["quantity"].as_u64().is_some_and(|quantity| quantity > 0)
                && let (Some(giver), Some(recipient)) = (
                    row["gift"]["giver"].as_u64(),
                    row["gift"]["recipient"].as_u64(),
                )
            {
                self.coordination.observe(recipient, giver, year, super::coordination::Evidence::Gift);
            }
            if focus.is_none() && matches!(kind, "mechanical_assemblies" | "mechanical_disassemblies" | "mechanical_experiments" | "mechanical_loads") {
                self.technologies.observe(kind, row, year);
            }
            if kind == "mechanical_conclusions"
                && focus.is_none_or(|person| row["person"].as_u64() == Some(person))
                && classify(kind, row).is_some()
            {
                if self.mechanical_findings.len() == 12 {
                    self.mechanical_findings.pop_front();
                }
                self.mechanical_findings.push_back(json!({ "year": year, "person": row["person"],
                    "at_millis": row["at_millis"], "evidence": row["evidence"] }));
            }
            if kind == "expeditions" {
                self.record_expedition_participation(row, year);
            }
            if kind == "construction_projects" && focus.is_none() {
                if let Some((proposer, collaborator)) = self.infrastructure.project_contribution(row) {
                    self.coordination.observe(proposer, collaborator, year, super::coordination::Evidence::Project);
                }
                self.infrastructure.observe(kind, row, year);
            }
            if kind == "recipe_learning"
                && let (Some(recipe), Some(teacher), Some(student)) = (
                    row["recipe"].as_u64(),
                    row["teacher"].as_u64(),
                    row["student"].as_u64(),
                )
            {
                let learning =
                    self.recipe_learning
                        .entry(recipe)
                        .or_insert_with(|| RecipeTransmission {
                            first_year: year,
                            last_year: year,
                            teachers: BTreeSet::new(),
                            learners: BTreeSet::new(),
                        });
                learning.first_year = learning.first_year.min(year);
                learning.last_year = learning.last_year.max(year);
                learning.teachers.insert(teacher);
                learning.learners.insert(student);
            }
            if let Some(receipt) = classify(kind, row) {
                self.record(event, row, year, focus, receipt);
            }
        }
    }

    fn record_expedition_participation(&mut self, row: &Value, year: u64) {
        let kind = &row["kind"];
        if let (Some(action), Some(itinerary)) = (kind.as_str(), row["itinerary"].as_u64())
            && matches!(action, "outbound_leg" | "died" | "abandoned")
            && let Some((inviter, recipient)) = self.invited_departures.remove(&itinerary)
            && action == "outbound_leg"
            && row["person"].as_u64() == Some(recipient)
        {
            self.coordination.observe(inviter, recipient, year, super::coordination::Evidence::Expedition);
        }
        let invitation = &kind["invitation"];
        let (Some(inviter), Some(recipient), Some(response)) = (
            row["person"].as_u64(),
            invitation["recipient"].as_u64(),
            invitation["response"].as_str(),
        ) else {
            return;
        };
        if !matches!(response, "joined" | "joined_under_pressure") {
            return;
        }
        if let Some(itinerary) = invitation["joined_itinerary"].as_u64() {
            self.invited_departures.insert(itinerary, (inviter, recipient));
        }
        let entry = self
            .expedition_participation
            .entry(inviter)
            .or_insert_with(|| ExpeditionParticipation {
                first_year: year,
                latest_year: year,
                people: BTreeSet::new(),
                joined: 0,
                joined_under_pressure: 0,
            });
        entry.latest_year = year;
        entry.people.insert(recipient);
        if response == "joined" {
            entry.joined += 1;
        } else {
            entry.joined_under_pressure += 1;
        }
    }

    fn record(
        &mut self,
        event: &Value,
        row: &Value,
        year: u64,
        focus: Option<u64>,
        receipt: Receipt,
    ) {
        *self.counts.entry(receipt.label).or_default() += 1;
        if let Some(actor) = receipt.actor {
            *self
                .people
                .entry(actor)
                .or_default()
                .entry(receipt.label)
                .or_default() += 1;
        }
        if focus
            .is_some_and(|person| receipt.actor == Some(person) || receipt.other == Some(person))
        {
            self.selected.push(json!({
                "category": receipt.label, "year": year,
                "at_millis": row.get("at_millis").or_else(|| event.get("at_millis")),
                "actor": receipt.actor, "other": receipt.other, "receipt": row
            }));
        }
    }

    pub(super) fn summary(&self) -> Value {
        let mut contributors: Vec<_> = self.people.iter().collect();
        contributors.sort_unstable_by_key(|&(person, counts)| {
            (std::cmp::Reverse(counts.values().sum::<u64>()), *person)
        });
        contributors.truncate(10);
        let mut ties: Vec<_> = self.repeated_ties.iter().collect();
        ties.sort_unstable_by_key(|&(pair, &(_, _, years))| (std::cmp::Reverse(years), *pair));
        ties.truncate(10);
        let mut supply: Vec<_> = self
            .supply_episodes
            .iter()
            .flat_map(|(people, episodes)| episodes.iter().map(move |years| (people, years)))
            .collect();
        supply.sort_unstable_by_key(|&(group, years)| {
            (
                std::cmp::Reverse(years.last - years.first),
                group,
                years.first,
            )
        });
        supply.truncate(10);
        let mut expeditions: Vec<_> = self.expedition_participation.iter().collect();
        expeditions
            .sort_unstable_by_key(|&(person, row)| (std::cmp::Reverse(row.people.len()), *person));
        expeditions.truncate(10);
        let mut transmissions: Vec<_> = self.recipe_learning.iter().collect();
        transmissions.sort_unstable_by_key(|&(recipe, learning)| {
            (std::cmp::Reverse(learning.learners.len()), *recipe)
        });
        transmissions.truncate(10);
        let mut crews: Vec<_> = self.crews.iter().collect();
        crews.sort_unstable_by_key(|&(lead, crew)| {
            (
                std::cmp::Reverse(crew.helpers.len()),
                std::cmp::Reverse(crew.starts),
                *lead,
            )
        });
        crews.truncate(10);
        json!({
            "shared_crews": crews.iter().map(|&(&lead, crew)| crew.summary(lead)).collect::<Vec<_>>(),
            "crew_turnover": crew_turnover::transitions(&self.crews),
            "counts": self.counts,
            "coordination_patterns": self.coordination.summary(),
            "cooperation_networks": self.coordination.networks(),
            "recent_mechanical_findings": self.mechanical_findings,
            "mechanical_apparatus": self.technologies.summary(),
            "infrastructure": self.infrastructure.summary(),
            "lexicon": self.lexicon.summary(),
            "named_inherited_traits": self.inherited_traits.summary(),
            "recipe_transmission": transmissions.iter().map(|&(&id, learning)| json!({
                "recipe": id, "name": self.recipes.get(&id),
                "first_year": learning.first_year, "last_year": learning.last_year,
                "teachers": learning.teachers, "learners": learning.learners
            })).collect::<Vec<_>>(),
            "people": contributors.iter().map(|&(person, counts)| json!({"person":person,"counts":counts})).collect::<Vec<_>>(),
            "recurring_deliveries": ties.iter().map(|&(&(sender, recipient), &(first, latest, years))| {
                json!({"sender":sender,"recipient":recipient,"first_year":first,"latest_year":latest,"recorded_years":years})
            }).collect::<Vec<_>>(),
            "recurring_supply": supply.iter().map(|&(group, years)| {
                json!({"recipient":group.recipient,"suppliers":group.suppliers,"first_year":years.first,"latest_year":years.last})
            }).collect::<Vec<_>>(),
            "expedition_participation": expeditions.iter().map(|&(&person, row)| {
                json!({"inviter":person,"participants":row.people,"joined":row.joined,"joined_under_pressure":row.joined_under_pressure,"first_year":row.first_year,"latest_year":row.latest_year})
            }).collect::<Vec<_>>()
        })
    }

    pub(super) fn selected(self) -> Vec<Value> {
        self.selected
    }
}

fn classify(kind: &str, row: &Value) -> Option<Receipt> {
    if kind == "personal_choices" {
        let label = match (row["key"]["domain"].as_u64()?, row["outcome"].as_str()?) {
            (39, "accepted") => "voluntary work breaks",
            (40, "accepted") => "voluntary returns to work",
            (41, "stopped") => "jobs voluntarily left",
            (42, "stopped") => "crew commitments voluntarily ended",
            _ => return None,
        };
        return Some(Receipt { label, actor: row["actor"].as_u64(), other: None });
    }
    if kind == "elapsed_taking" {
        return Some(Receipt {
            label: match row["outcome"].as_str()? {
                "transferred" => "possessions taken",
                "resisted" => "taking attempts resisted",
                _ => "taking attempts without a transfer",
            },
            actor: Some(row["actor"].as_u64()?),
            other: Some(row["target"].as_u64()?),
        });
    }
    if kind == "restitution" {
        let (label, other) = match row["outcome"].as_str()? {
            "recommended" => ("personally heard requests for restitution", "payer"),
            "paid" => ("chosen transfers in restitution", "payee"),
            "unavailable" => ("attempts at restitution without a completed transfer", "payee"),
            _ => return None,
        };
        return Some(Receipt {
            label,
            actor: row["actor"].as_u64(),
            other: row["recommendation"][other].as_u64(),
        });
    }
    if kind == "stock_questions" {
        let asker = Some(row["asker"].as_u64()?);
        let respondent = Some(row["request"]["respondent"].as_u64()?);
        let outcome = &row["outcome"];
        return Some(match outcome.as_str() {
            Some("asked") => Receipt {
                label: "questions about remembered food",
                actor: asker,
                other: respondent,
            },
            Some("declined") => Receipt {
                label: "declined food questions",
                actor: respondent,
                other: asker,
            },
            _ if outcome.get("answered").is_some() => Receipt {
                label: "answers about remembered food",
                actor: respondent,
                other: asker,
            },
            _ => return None,
        });
    }
    if kind == "inquiries_opened" {
        return Some(Receipt {
            label: "requests for someone to investigate a reported taking",
            actor: row["actor"].as_u64(),
            other: row["investigator"].as_u64(),
        });
    }
    if kind == "elapsed_skill_practice" {
        return Some(Receipt {
            label: "skill levels gained through practice",
            actor: Some(row["person"].as_u64()?),
            other: None,
        });
    }
    if kind == "aspiration_reviews" {
        return Some(Receipt {
            label: "personal production goals formed or renewed",
            actor: Some(row["person"].as_u64()?),
            other: None,
        });
    }
    if kind == "chosen_food_departures" {
        let label = match (row["departed"].as_bool()?, row["trip"]["frontier"].as_bool().unwrap_or(false)) {
            (true, true) => "departures to explore for food",
            (true, false) => "departures to look for food",
            (false, true) => "blocked departures to explore for food",
            (false, false) => "blocked departures to look for food",
        };
        return Some(Receipt {
            label,
            actor: Some(row["trip"]["person"].as_u64()?),
            other: None,
        });
    }
    if kind == "language_events" {
        if row["meaning"]["kind"].as_str() == Some("stocking") {
            return Some(Receipt {
                label: if row["meaning"]["id"]["support"].as_bool()? {
                    "spoken support for stocking a store"
                } else {
                    "spoken opposition to stocking a store"
                },
                actor: row["speaker"].as_u64(),
                other: row["listener"].as_u64(),
            });
        }
        if let Some(favorable) = row["assessment"]["favorable"].as_bool() {
            return Some(Receipt {
                label: if favorable { "spoken expressions of approval" } else { "spoken expressions of disapproval" },
                actor: row["speaker"].as_u64(),
                other: row["meaning"]["id"].as_u64(),
            });
        }
        let location = &row["clause"]["location"];
        let marker = &row["clause"]["role_marker"];
        let report = &row["clause"]["report"];
        let (label, adopted) = if report["adopted"].is_object() {
            ("personal reported-clause forms adopted", true)
        } else if location["adopted_placement"].is_string() {
            ("personal place-word orders adopted", true)
        } else if marker["adopted"].is_object() {
            ("personal role particles adopted", true)
        } else if report.is_object() {
            ("phrases spoken with an embedded report", false)
        } else if location.is_object() {
            ("three-word phrases spoken about a place", false)
        } else if marker.is_object() {
            ("role-marked phrases spoken", false)
        } else {
            return None;
        };
        return Some(Receipt {
            label,
            actor: row[if adopted { "listener" } else { "speaker" }].as_u64(),
            other: row[if adopted { "speaker" } else { "listener" }].as_u64(),
        });
    }
    if kind == "local_carrying" {
        return row["moved"].as_bool().filter(|moved| *moved).map(|_| Receipt {
            label: "local stock transfers completed",
            actor: row["person"].as_u64(),
            other: None,
        });
    }
    if kind == "mechanical_conclusions" {
        let evidence = &row["evidence"];
        let moved = evidence["largest_load_moved"].as_u64()?;
        let stalled = evidence["smallest_load_stalled"].as_u64()?;
        return Some(Receipt {
            label: if moved < stalled { "conditional load estimates recorded" } else { "contradictory mechanical comparisons recorded" },
            actor: Some(row["person"].as_u64()?),
            other: None,
        });
    }
    if kind == "elapsed_direct_giving" {
        let (label, actor, other) = match row["kind"].as_str()? {
            "asked" => ("personal requests for food", &row["request"]["requester"], &row["request"]["target"]),
            "expired" => ("food requests that expired", &row["request"]["requester"], &row["request"]["target"]),
            "gift" => ("accepted gifts", &row["gift"]["giver"], &row["gift"]["recipient"]),
            "signal_learned" => ("signal interpretations formed after gifts", &row["inference"]["observer"], &row["inference"]["actor"]),
            _ => return None,
        };
        return Some(Receipt { label, actor: actor.as_u64(), other: other.as_u64() });
    }
    if kind == "elapsed_work_terms" {
        let (label, actor, other) = match row["kind"].as_str()? {
            "proposed" => ("conditional work terms proposed", &row["terms"]["author"], &row["terms"]["worker"]),
            "responded" => ("responses to conditional work terms", &row["actor"], &row["author"]),
            "gift" => ("gifts after completed work", &row["gift"]["giver"], &row["gift"]["recipient"]),
            _ => return None,
        };
        return Some(Receipt { label, actor: actor.as_u64(), other: other.as_u64() });
    }
    if kind == "promise_transfers" {
        return Some(Receipt {
            label: "delivered promises",
            actor: Some(row["debtor"].as_u64()?),
            other: Some(row["creditor"].as_u64()?),
        });
    }
    if kind == "endorsements" {
        let (label, counterparty) = match row["outcome"].as_str()? {
            "proposed" => ("outstanding claims offered", "purchaser"),
            "purchased" => ("outstanding claims purchased", "seller"),
            "redirected" => ("borrowers recognized a new promise recipient", "purchaser"),
            "unavailable" => ("claim purchases that failed", "seller"),
            _ => return None,
        };
        return Some(Receipt {
            label, actor: row["actor"].as_u64(),
            other: row["endorsement"]["terms"][counterparty].as_u64(),
        });
    }
    if kind == "store_meals" {
        return Some(Receipt {
            label: "meals eaten at stores",
            actor: row["person"].as_u64(),
            other: None,
        });
    }
    if kind == "trade_units" {
        let source = &row["source"];
        return Some(Receipt {
            label: if source["taught"].is_object() { "exchange units learned from others" } else { "personal exchange units chosen" },
            actor: row["person"].as_u64(),
            other: source["taught"]["speaker"].as_u64(),
        });
    }
    if kind == "ground_caches" {
        return Some(Receipt {
            label: if row["created"].as_bool()? { "personal ground caches opened" } else { "ground caches replenished" },
            actor: row["person"].as_u64(),
            other: None,
        });
    }
    if kind == "personal_loans" {
        let outcome = &row["outcome"];
        let (label, counterparty) = if outcome["funded"]["promise"].as_u64().is_some() {
            ("personal loans funded", "lender")
        } else {
            match outcome.as_str()? {
                "offered" => ("personal loans offered", "borrower"),
                "unavailable" => ("personal loans with unavailable principal", "lender"),
                "declined" => ("personal loans declined", "lender"),
                "withdrawn" => ("personal loans withdrawn", "borrower"),
                _ => return None,
            }
        };
        return Some(Receipt {
            label,
            actor: row["actor"].as_u64(),
            other: row["offer"]["terms"][counterparty].as_u64(),
        });
    }
    if kind == "promise_declines" {
        return Some(Receipt {
            label: "promises declined",
            actor: Some(row["actor"].as_u64()?),
            other: None,
        });
    }
    if kind == "storage_reports" {
        let accepted = row["accepted"].as_bool()?;
        return Some(Receipt {
            label: if accepted { "storage reports retained" } else { "storage reports disregarded" },
            actor: row["report"]["listener"].as_u64(),
            other: row["report"]["speaker"].as_u64(),
        });
    }
    if kind == "written_works" {
        return Some(Receipt {
            label: match row["source"]["mode"].as_str() {
                Some("copy") => "written works copied",
                Some("rephrase") => "written works rephrased",
                _ if row["improvised"].as_bool() == Some(true) => "works composed from personal vocabulary",
                _ => "written works composed",
            },
            actor: Some(row["person"].as_u64()?),
            other: row["source"]["author"].as_u64(),
        });
    }
    if kind == "heard_performances" {
        return Some(Receipt {
            label: if row["attended_millis"].as_u64().is_some() {
                "performances heard with sustained attention"
            } else {
                "performances heard at their conclusion"
            },
            actor: Some(row["listener"].as_u64()?),
            other: Some(row["performer"].as_u64()?),
        });
    }
    if kind == "musical_phrases" {
        let label = match row["choice"].as_str()? {
            "composed" => "musical phrases composed",
            "replayed" => "musical phrases replayed",
            "adopted" => "musical phrases adopted",
            "varied" => "musical phrases varied",
            _ => return None,
        };
        return Some(Receipt { label, actor: row["person"].as_u64(), other: row["from"].as_u64() });
    }
    if kind == "peer_recognitions" {
        return Some(Receipt {
            label: "childhood peers recognized",
            actor: row["child"].as_u64(),
            other: row["peer"].as_u64(),
        });
    }
    if kind == "care_interruptions" {
        return Some(Receipt {
            label: if row["paused"].as_bool() == Some(true) {
                "jobs paused to give care"
            } else {
                "jobs left to give care"
            },
            actor: row["person"].as_u64(),
            other: None,
        });
    }
    if kind == "care_recognitions" {
        return Some(Receipt {
            label: "caregivers recognized from childhood experience",
            actor: Some(row["child"].as_u64()?),
            other: Some(row["caregiver"].as_u64()?),
        });
    }
    if kind == "care" {
        let child = row["child"].as_u64()?;
        let caregiver = row["caregiver"].as_u64();
        return Some(Receipt {
            label: if row.get("signal").is_some_and(|value| !value.is_null()) {
                "care visits prompted by interpreted signals"
            } else if caregiver.is_some() {
                "care visits"
            } else {
                "missed care visits"
            },
            actor: caregiver.or(Some(child)),
            other: caregiver.map(|_| child),
        });
    }
    if kind == "recipe_learning" {
        return Some(Receipt {
            label: if row["requested"].as_bool() == Some(true) {
                "recipe questions answered"
            } else {
                "recipe lessons recorded"
            },
            actor: Some(row["teacher"].as_u64()?),
            other: Some(row["student"].as_u64()?),
        });
    }
    if kind == "written_explanations" {
        let speaker = row["speaker"].as_u64()?;
        let listener = row["listener"].as_u64()?;
        let adoption = row["adopted"].as_object();
        let (label, actor, other) = match adoption {
            Some(_) if row["adopted"]["marks"] != row["marks"] => (
                "written forms adapted after an explanation",
                listener,
                speaker,
            ),
            Some(_) => (
                "written forms adopted after an explanation",
                listener,
                speaker,
            ),
            None => (
                "written explanations without recorded adoption",
                speaker,
                listener,
            ),
        };
        return Some(Receipt {
            label,
            actor: Some(actor),
            other: Some(other),
        });
    }
    if kind == "maturation" {
        let label = match row["outcome"].as_str()? {
            "matured" => "prepared batches matured",
            "unsuitable_temperature" => "prepared batches lost at unsuitable temperatures",
            "storage_unavailable" => "prepared batches lost without suitable storage",
            _ => return None,
        };
        let place = &row["place"];
        let holder = (place["kind"] == "person")
            .then(|| place["id"].as_u64())
            .flatten();
        return Some(Receipt {
            label,
            actor: None,
            other: holder,
        });
    }
    let person = row["person"].as_u64();
    let kind_value = &row["kind"];
    let category = kind_value
        .as_str()
        .or_else(|| {
            let fields = kind_value.as_object()?;
            (fields.len() == 1).then(|| fields.keys().next().expect("one variant").as_str())
        })
        .unwrap_or_default();
    let label = match (kind, category) {
        ("campaign", _) => match row["change"].as_str()? {
            "life_ended" => "incarnation deaths",
            "successor" => "incarnation successions",
            "guardian_met" => "guardian contacts",
            "mentorship_released" => "mentor release decisions",
            "control_suspended" => "accepted control suspensions",
            "control_restored" => "restorations of control",
            _ => return None,
        },
        ("expeditions", "reached_destination") => "expedition arrivals",
        ("expeditions", "departure_scheduled") => "expedition departure plans revised",
        ("expeditions", "rendezvous_changed") => "individual expedition rendezvous plans revised",
        ("expeditions", "companions_departed") => "expedition participants who departed together",
        ("expeditions", "supplies_acquired") => "expedition supplies acquired",
        ("expeditions", "provisions_packed") => "travelers packed food they could carry",
        ("expeditions", "invitation") => match kind_value["invitation"]["response"].as_str() {
            None => "expedition invitations without an immediate reply",
            Some("joined") => "expedition invitations accepted",
            Some("joined_under_pressure") => "expedition invitations accepted under pressure",
            Some("declined") => "expedition invitations declined",
            Some("withdrawn") => "expedition invitations withdrawn",
            _ => return None,
        },
        ("expeditions", "objective_met") => "completed expedition objectives",
        ("expeditions", "return_chosen") => "personal expedition return decisions",
        ("expeditions", "reached_origin") => "expedition returns",
        ("expeditions", "abandoned") => "abandoned expeditions",
        ("tactical", "started") => "tactical encounters started",
        ("tactical", "entered") => "tactical interventions",
        ("tactical", "withdrew") => "tactical withdrawals",
        ("confinement", "confined") => "captures",
        ("confinement", "released") => "releases from holds",
        ("mechanical_assemblies", _) if row["accepted"].as_bool() == Some(true) => {
            "mechanical apparatus assembled"
        }
        ("mechanical_disassemblies", _) if row["accepted"].as_bool() == Some(true) => {
            "mechanical apparatus disassembled"
        }
        ("mechanical_loads", _) if row["outcome"].as_str() == Some("moved") => {
            "physical loads moved with an apparatus"
        }
        ("mechanical_experiments", _) => match row["outcome"].as_str()? {
            "moved" => "mechanical tests that moved a load",
            "stalled" => "mechanical tests that stalled",
            "broken" | "broke" => "mechanical tests that broke a part",
            _ => return None,
        },
        ("hearth_fuel", _) => "hearths fueled with carried goods",
        ("social_reactions", _) => match row["appraisal"].as_i64()? {
            appraisal if appraisal > 0 => "satisfying encounters",
            _ => "stressful encounters",
        },
        ("construction_projects", _) => match row["outcome"].as_str()? {
            "proposed" => "construction projects proposed",
            "contributed" => "personal contributions of construction materials",
            "work_started" => "construction labor commitments taken up",
            "work_stopped" => "construction sessions ended early",
            "materials_missing" => "construction sites held up by missing material",
            "abandoned" => "unfinished construction sites cleared",
            "completed" => "staged construction projects completed",
            _ => return None,
        },
        ("mechanical_preparation", _) => match row["outcome"].as_str()? {
            "started" => "preparations for mechanical tests",
            "cancelled" => "mechanical tests people chose to abandon",
            "interrupted" => "mechanical tests interrupted before operation",
            "contended" => "mechanical tests blocked by simultaneous operation",
            _ => return None,
        },
        ("harvest_products", _) => "harvests with several physical products",
        ("elapsed_animal_feeding", _) => "animals given carried food",
        ("elapsed_animal_handling", _) => match row["outcome"].as_str()? {
            "accepted" => "animal handling attempts accepted",
            "refused" => "animal handling attempts refused",
            _ => return None,
        },
        ("thermal_injuries", _) => {
            if row["core_offset_millicelsius"].as_i64()? < 0 {
                "cold injuries"
            } else {
                "heat injuries"
            }
        }
        ("elapsed_hunting", _) => "successful hunts with physical yield",
        ("elapsed_animal_products", _) => match row["outcome"].as_str()? {
            "collected" => "renewable animal products collected",
            "refused" => "animal product collection refused",
            _ => return None,
        },
        ("soil_amendments", _) if row["accepted"].as_bool() == Some(true) => {
            "soil amendments completed"
        }
        ("farm_review", _) => match row["resulting_phase"].as_str()? {
            "growing" => "fields planted",
            "fallow" => "fields harvested",
            _ => return None,
        },
        ("pastimes", _) if row["outcome"].as_str() == Some("completed") => {
            "leisure or creative activities completed"
        }
        ("agreement_expiry", "defaulted") => "unfulfilled agreements that expired",
        ("agreement_expiry", "withdrawn") => "unaccepted proposals that expired",
        ("personal_practices", "aid_proposed") => "individual aid proposals",
        ("personal_practices", "work_proposed") => "individual work and goods proposals",
        ("personal_practices", "aid_response" | "work_response") => {
            match (row["decision"].as_str()?, row["approved"].as_bool()) {
                ("adopted", Some(false)) => "practices adopted without private approval",
                ("adopted", Some(true)) => "practices adopted with private approval",
                ("declined", _) => "practices declined",
                _ => return None,
            }
        }
        ("personal_practices", "readiness_statement") => match row["belief"].as_str()? {
            "believes" => "readiness statements believed",
            "disbelieves" => "readiness statements doubted",
            _ => return None,
        },
        ("work_requests", _) if row["outcome"]["kind"] == "started" => {
            "work starts following requests"
        }
        ("work_request_expiry", _) => "work requests that expired",
        ("elapsed_aid", "proposed") => "elapsed aid proposals",
        ("elapsed_aid", "responded") => match (row["decision"].as_str()?, row["approved"].as_bool()?) {
            ("adopted", true) => "elapsed aid proposals privately approved",
            ("adopted", false) => "elapsed aid proposals outwardly adopted",
            ("declined", _) => "elapsed aid proposals declined",
            _ => return None,
        },
        ("elapsed_aid", "readiness") => "elapsed claims about readiness to help",
        ("elapsed_aid", "gift") => "elapsed aid transfers",
        _ => return None,
    };
    let primary = row["actor"]
        .as_u64()
        .or(person)
        .or_else(|| row["gift"]["giver"].as_u64())
        .or_else(|| row["worker"].as_u64());
    let secondary = row["other"]
        .as_u64()
        .or_else(|| row["target"].as_u64())
        .or_else(|| row["gift"]["recipient"].as_u64())
        .or_else(|| kind_value[category]["recipient"].as_u64())
        .or(person.filter(|id| Some(*id) != primary));
    Some(Receipt {
        label,
        actor: primary,
        other: secondary,
    })
}

pub(super) fn write_world(text: &mut String, chronicle: &Value) {
    if let Some(rows) = chronicle["cooperation_networks"].as_array().filter(|rows| !rows.is_empty()) {
        text.push_str("## Networks of recurring cooperation\n\n");
        for row in rows {
            let names = |field: &str| row[field].as_array().into_iter().flatten()
                .filter_map(Value::as_u64).map(|id| id.to_string()).collect::<Vec<_>>().join(", ");
            if row["roster_changes"].as_u64().is_some_and(|count| count > 0) {
                writeln!(text, "- A network of recurring cooperation began with people {} in year {} and was observed through year {}. Membership changed in {} annual observations. The network reached {} people at its largest. Its last observed members were {}, with {} recurring links.",
                    names("founding_people"), row["first_year"], row["last_year"], row["roster_changes"],
                    row["peak_size"], names("people"), row["latest_recurring_links"]).unwrap();
            } else {
                writeln!(text,
                    "- People {} were connected by recurring cooperation from year {} through year {}. The final observed year had {} recurring links.",
                    names("founding_people"), row["first_year"], row["last_year"], row["latest_recurring_links"]).unwrap();
            }
            if row["observed_through_latest_year"] == false {
                text.push_str("  That group no longer appears in the latest complete year.\n");
            }
        }
        text.push('\n');
    }
    if let Some(patterns) = chronicle["coordination_patterns"].as_array().filter(|rows| !rows.is_empty()) {
        text.push_str("## Recurring cooperation\n\n");
        for row in patterns {
            let crew_choices = row["crew_choices"].as_u64().unwrap_or(0);
            let delivery_ties = row["annual_delivery_ties"].as_u64().unwrap_or(0);
            let gift_ties = row["annual_gift_ties"].as_u64().unwrap_or(0);
            let trade_ties = row["annual_trade_ties"].as_u64().unwrap_or(0);
            let projects = row["project_contributions"].as_u64().unwrap_or(0);
            let departures = row["departures_after_invitations"].as_u64().unwrap_or(0);
            let names = |field: &str| row[field].as_array().into_iter().flatten()
                .filter_map(Value::as_u64).map(|person| person.to_string()).collect::<Vec<_>>().join(", ");
            write!(text, "- Cooperation involving person {} appears in {} recorded years, between years {} and {}. People {} took part in the peak year, {}.",
                row["person"], row["active_years"], row["first_year"], row["latest_year"],
                names("peak_people"), row["peak_year"]).unwrap();
            if row["latest_year"] != row["peak_year"] {
                write!(text, " People {} took part in the latest recorded year.", names("latest_people")).unwrap();
            }
            if crew_choices > 0 {
                write!(text, " The archive recorded {crew_choices} accepted crew starts.").unwrap();
            }
            if delivery_ties > 0 {
                write!(text, " The archive recorded {delivery_ties} annual delivery relationships.").unwrap();
            }
            if gift_ties > 0 {
                write!(text, " The archive recorded {gift_ties} giver relationships across those years.").unwrap();
            }
            if trade_ties > 0 {
                write!(text, " The archive recorded {trade_ties} trading relationships across those years.").unwrap();
            }
            if projects > 0 {
                write!(text, " The archive recorded {projects} material contributions and completions at sites this person proposed.").unwrap();
            }
            if departures > 0 {
                write!(text, " The archive recorded {departures} departures by people who took up this person's invitation.").unwrap();
            }
            text.push('\n');
        }
        text.push('\n');
    }
    if let Some(rows) = chronicle["crew_turnover"].as_array().filter(|rows| !rows.is_empty()) {
        text.push_str("## Changes in who led crews\n\n");
        for row in rows {
            let workers = row["helpers"].as_array().into_iter().flatten()
                .filter_map(Value::as_u64).map(|id| id.to_string()).collect::<Vec<_>>();
            writeln!(text, "- People {} joined crews led most often by person {} in year {}, and by person {} in year {}.",
                workers.join(", "), row["previous_lead"], row["previous_year"], row["lead"], row["year"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(traits) = chronicle["named_inherited_traits"].as_array().filter(|rows| !rows.is_empty()) {
        text.push_str("## Named inherited traits\n\n");
        for row in traits {
            let name = row["name"].as_str().unwrap_or("unnamed trait");
            let subject = row["species_name"].as_str().map_or_else(
                || format!("{name} in people"),
                |species| format!("{name} in {species}"),
            );
            write!(text, "- The mean allele value for {subject} was {} among {} living individuals in year {} and {} among {} in year {}. The latest sample with living individuals recorded {} with an allele pair different from the catalog default.",
                row["first"]["mean"], row["first"]["people"], row["first"]["year"], row["latest"]["mean"],
                row["latest"]["people"], row["latest"]["year"], row["latest"]["variants"]).unwrap();
            if let Some(year) = row["first_year_without_living_members"].as_u64() {
                write!(text, " The year-{year} checkpoint recorded no living members of this population.").unwrap();
            }
            text.push('\n');
        }
        text.push('\n');
    }
    technologies::write_world(text, &chronicle["mechanical_apparatus"]);
    infrastructure::write_world(text, &chronicle["infrastructure"]);
    if let Some(findings) = chronicle["recent_mechanical_findings"].as_array().filter(|rows| !rows.is_empty()) {
        text.push_str("## Recent mechanical findings\n\n");
        for row in findings {
            let evidence = &row["evidence"];
            let conditions = &evidence["conditions"];
            let (Some(moved), Some(stalled)) = (evidence["largest_load_moved"].as_u64(), evidence["smallest_load_stalled"].as_u64()) else { continue };
            let assessment = if moved < stalled { "The trials suggest a boundary between those loads." } else { "The two results overlap, so the comparison does not establish a boundary." };
            writeln!(text, "- In year {}, person {} compared trials on apparatus {} at output {} with input force {} and travel {}. The largest observed load that moved was {moved}. The smallest that stalled was {stalled}. {assessment}",
                row["year"], row["person"], conditions["apparatus"], conditions["output_part"],
                conditions["input_force"], conditions["input_distance"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(counts) = chronicle["counts"]
        .as_object()
        .filter(|counts| !counts.is_empty())
    {
        text.push_str("## Recorded activity\n\n");
        for (label, count) in counts {
            writeln!(text, "- {count} {label}.").unwrap();
        }
        text.push('\n');
    }
    if let Some(people) = chronicle["people"]
        .as_array()
        .filter(|people| !people.is_empty())
    {
        text.push_str("People with the most attributed actions in these categories include the following.\n\n");
        for person in people.iter().take(5) {
            let Some(counts) = person["counts"].as_object() else {
                continue;
            };
            let labels: Vec<_> = counts
                .iter()
                .map(|(label, count)| format!("{count} {label}"))
                .collect();
            writeln!(
                text,
                "- Person {} recorded {}.",
                person["person"],
                labels.join(", ")
            )
            .unwrap();
        }
        text.push('\n');
    }
    if let Some(rows) = chronicle["shared_crews"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        text.push_str("## Shared work\n\n");
        for row in rows.iter().take(5) {
            let helpers = row["helpers"].as_array().map_or(0, |rows| rows.len());
            let years = row["years"].as_array().map_or(0, Vec::len);
            writeln!(text, "- {helpers} people chose to help with person {}'s jobs in {years} recorded years. The first start was in year {} and the latest was in year {}. Their busiest year was {}, with {} starts from {} helpers.",
                row["lead"], row["first_year"], row["last_year"], row["peak"]["year"],
                row["peak"]["starts"], row["peak"]["helpers"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(rows) = chronicle["recipe_transmission"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        text.push_str("## Recipe transmission\n\n");
        for row in rows.iter().take(5) {
            let name = row["name"]
                .as_str()
                .map_or_else(|| format!("recipe {}", row["recipe"]), str::to_owned);
            let teachers = row["teachers"].as_array().map_or(0, Vec::len);
            let learners = row["learners"].as_array().map_or(0, Vec::len);
            writeln!(text, "- {teachers} people taught {learners} learners {name}. The archive records those lessons from year {} through {}.", row["first_year"], row["last_year"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(ties) = chronicle["recurring_deliveries"]
        .as_array()
        .filter(|ties| !ties.is_empty())
    {
        text.push_str("## Recurring deliveries\n\n");
        for tie in ties.iter().take(5) {
            writeln!(text, "- Person {} repeatedly delivered goods to person {}. Recurring deliveries first appear in year {} and last appear in year {} across {} recorded years.",
                tie["sender"], tie["recipient"], tie["first_year"], tie["latest_year"], tie["recorded_years"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(episodes) = chronicle["recurring_supply"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        text.push_str("## Recurring sources of supply\n\n");
        for episode in episodes.iter().take(5) {
            let suppliers = episode["suppliers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .map(|person| person.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(text, "- Person {} received deliveries from people {suppliers} in successive years from {} through {}.", episode["recipient"], episode["first_year"], episode["latest_year"]).unwrap();
        }
        text.push('\n');
    }
    if let Some(entries) = chronicle["expedition_participation"]
        .as_array()
        .filter(|rows| !rows.is_empty())
    {
        text.push_str("## Expedition participation\n\n");
        for row in entries.iter().take(5) {
            let participants = row["participants"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .map(|person| person.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(text, "- People {participants} joined expeditions on person {}'s invitation from year {} through {}. The archive records {} replies to join and {} replies to join under pressure.", row["inviter"], row["first_year"], row["latest_year"], row["joined"], row["joined_under_pressure"]).unwrap();
        }
        text.push('\n');
    }
}

pub(super) fn write_person(text: &mut String, rows: &Value, time_name: fn(u64) -> String) {
    let Some(rows) = rows.as_array().filter(|rows| !rows.is_empty()) else {
        return;
    };
    let mut categories = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        let category = row["category"].as_str().unwrap_or_default();
        let (count, _, last) = categories.entry(category).or_insert((0, index, index));
        *count += 1;
        *last = index;
    }
    // Show one example of each kind first. Frequent daily activity can then
    // contribute a later example without displacing rarer events.
    const LIMIT: usize = 20;
    let mut examples: Vec<_> = categories.into_values().collect();
    examples.sort_unstable_by_key(|&(count, first, _)| (count, first));
    let mut selected: Vec<_> = examples.iter().take(LIMIT).map(|&(_, first, _)| first).collect();
    selected.extend(examples.iter().filter_map(|&(count, _, last)| (count > 1).then_some(last))
        .take(LIMIT - selected.len()));
    selected.sort_unstable();

    text.push_str("## Selected recorded actions\n\n");
    for &index in &selected {
        let row = &rows[index];
        let when = row["at_millis"]
            .as_u64()
            .map_or_else(|| format!("recorded year {}", row["year"]), time_name);
        let category = row["category"].as_str().unwrap_or_default();
        let receipt = &row["receipt"];
        if matches!(category, "claims retained by a listener" | "claims heard and left unretained") {
            let stated = &receipt["outcome"]["stated"];
            let claim = &stated["claim"];
            if let (Some(speaker), Some(listener), Some(value), Some(location)) = (
                claim["speaker"].as_u64(),
                row["other"].as_u64(),
                claim["value"]["quantity"].as_i64(),
                claim["condition"]["location"].as_u64(),
            ) && claim["topic"]["property"].as_u64() == Some(1) {
                writeln!(text, "- {when}, Person {speaker} reported a temperature of {value} degrees Celsius at store {location} to Person {listener}.").unwrap();
                continue;
            }
        }
        if matches!(category, "learned craft alternatives" | "learned ways to obtain craft components") {
            let learned = &receipt["attempt"]["outcome"]["learned"];
            if let (Some(person), Some(recipe)) =
                (receipt["person"].as_u64(), learned["plan"]["recipe"].as_u64())
            {
                let evidence = &learned["evidence"];
                if let Some(peer) = evidence["peer"].as_u64() {
                    writeln!(text, "- {when}, Person {person} learned recipe {recipe} from Person {peer}.").unwrap();
                    continue;
                }
                if let Some(page) = evidence["item"].as_u64() {
                    writeln!(text, "- {when}, Person {person} learned recipe {recipe} by consulting page {page}.").unwrap();
                    continue;
                }
            }
        }
        if category == "takeovers of unfinished work"
            && let (Some(worker), Some(previous), Some(job)) = (
                receipt["worker"].as_u64(),
                receipt["previous_worker"].as_u64(),
                receipt["job"].as_u64(),
            )
        {
            writeln!(text, "- {when}, Person {worker} took over unfinished job {job} from Person {previous}.").unwrap();
            continue;
        }
        if category == "settled bilateral trades"
            && let (Some(proposer), Some(recipient)) =
                (receipt["proposer"].as_u64(), receipt["recipient"].as_u64())
        {
            writeln!(text, "- {when}, Person {proposer} and Person {recipient} exchanged goods.").unwrap();
            continue;
        }
        if category == "signal interpretations formed after gifts"
            && let (Some(observer), Some(actor), Some(form), Some(meaning)) = (
                receipt["inference"]["observer"].as_u64(),
                receipt["inference"]["actor"].as_u64(),
                receipt["inference"]["form"].as_u64(),
                receipt["inference"]["meaning"].as_u64(),
            )
        {
            writeln!(text, "- {when}, after receiving a gift from Person {actor}, Person {observer} associated signal form {form} with meaning {meaning}.").unwrap();
            continue;
        }
        if let (Some(asker), Some(respondent), Some(region)) = (
            receipt["asker"].as_u64(),
            receipt["request"]["respondent"].as_u64(),
            receipt["request"]["region"].as_u64(),
        ) {
            match category {
                "questions about remembered food" => {
                    writeln!(text, "- {when}, Person {asker} asked Person {respondent} about food in region {region}.").unwrap();
                    continue;
                }
                "declined food questions" => {
                    writeln!(text, "- {when}, Person {respondent} declined Person {asker}'s question about food in region {region}.").unwrap();
                    continue;
                }
                "answers about remembered food" => {
                    let reported = &receipt["outcome"]["answered"];
                    if let Some(portions) = reported["food"].as_u64() {
                        writeln!(text, "- {when}, Person {respondent} told Person {asker} they remembered {portions} portions in region {region}.").unwrap();
                        continue;
                    }
                }
                _ => {}
            }
        }
        if let Some(site) = receipt["site"].as_u64() {
            writeln!(text, "- {when}, {category} at site {site}.").unwrap();
        } else if let (Some(source), Some(destination)) = (
            row["receipt"]["trip"]["source"].as_u64(),
            row["receipt"]["trip"]["destination"].as_u64(),
        ) {
            writeln!(text, "- {when}, {category} from region {source} toward region {destination}.").unwrap();
        } else if let Some(itinerary) = row["receipt"]["itinerary"].as_u64() {
            writeln!(text, "- {when}, {category} on itinerary {itinerary}.").unwrap();
        } else {
            writeln!(text, "- {when}, {category}.").unwrap();
        }
    }
    if rows.len() > selected.len() {
        writeln!(
            text,
            "\nThe archive contains {} additional attributed events for this person.",
            rows.len() - selected.len()
        )
        .unwrap();
    }
    text.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_actions_leave_room_for_rare_later_actions_in_a_biography() {
        let mut rows: Vec<_> = (0..25).map(|instant| {
            json!({"category": "care visits", "at_millis": instant})
        }).collect();
        rows.push(json!({"category": "takeovers of unfinished work", "at_millis": 25,
            "receipt": {"worker": 9, "previous_worker": 2, "job": 7}}));
        let mut biography = String::new();
        write_person(&mut biography, &Value::Array(rows), |instant| format!("At {instant} ms"));
        assert!(biography.contains("At 0 ms, care visits."));
        assert!(biography.contains("At 24 ms, care visits."));
        assert!(biography.contains("At 25 ms, Person 9 took over unfinished job 7 from Person 2."));
        assert!(biography.contains("23 additional attributed events"));
    }

    #[test]
    fn inquiry_history_attributes_advice_and_preserves_uncertain_claims() {
        let mut history = Chronicle::default();
        history.observe(&json!({
            "kind": "craft_inquiries",
            "events": [{"person": 4, "at_millis": 90, "attempt": {"goal": 9, "component": 3,
                "outcome": {"learned": {"evidence": {"kind": "text", "item": 12},
                    "plan": {"recipe": 7, "substitutes": false}}}}}],
        }), 2, Some(4));
        history.observe(&json!({
            "kind": "personal_inquiry",
            "events": [{"at_millis": 100, "question": {"asker": 4, "respondent": 6},
                "outcome": {"stated": {"retained": false, "claim": {"speaker": 6,
                    "topic": {"subject": 1, "property": 1}, "condition": {"location": 5},
                    "value": {"quantity": 30}}}}}],
        }), 2, Some(4));
        let summary = history.summary();
        assert_eq!(summary["counts"]["learned ways to obtain craft components"], 1);
        assert_eq!(summary["counts"]["claims heard and left unretained"], 1);
        let mut text = String::new();
        write_person(&mut text, &Value::Array(history.selected()), |instant| format!("At {instant} ms"));
        assert!(text.contains("Person 4 learned recipe 7 by consulting page 12."));
        assert!(text.contains("Person 6 reported a temperature of 30 degrees Celsius at store 5 to Person 4."));
    }

    #[test]
    fn confirmed_work_succession_names_both_people_and_the_original_job() {
        let mut history = Chronicle::default();
        history.observe(&json!({
            "kind": "work_succession",
            "at_millis": 125,
            "events": [
                {"job": 7, "previous_worker": 2, "worker": 9},
                {"job": 8, "previous_worker": 2, "worker": 2},
            ],
        }), 3, Some(2));
        assert_eq!(history.summary()["counts"]["takeovers of unfinished work"], 1);
        let selected = history.selected();
        assert_eq!(selected[0]["at_millis"], 125);
        let mut text = String::new();
        write_person(&mut text, &Value::Array(selected), |instant| format!("At {instant} ms"));
        assert!(text.contains("At 125 ms, Person 9 took over unfinished job 7 from Person 2."));
    }

    #[test]
    fn harvest_bundles_retain_the_person_field_and_goods_in_history() {
        let mut history = Chronicle::default();
        history.observe(&json!({
            "kind": "harvest_products",
            "at_millis": 131,
            "events": [{"person": 2, "field": 7, "products": [{"good": 1, "quantity": 9},
                {"good": 2, "quantity": 3}]}]
        }), 1, Some(2));
        let summary = history.summary();
        assert_eq!(summary["counts"]["harvests with several physical products"], 1);
        let selected = history.selected();
        assert_eq!(selected[0]["actor"], 2);
        assert_eq!(selected[0]["receipt"]["field"], 7);
        assert_eq!(selected[0]["receipt"]["products"][1]["quantity"], 3);
    }

    #[test]
    fn written_history_distinguishes_adoption_adaptation_and_hearing() {
        let mut history = Chronicle::default();
        history.observe(
            &json!({
                "kind":"written_explanations", "at_millis":17,
                "events":[
                    {"speaker":1,"listener":2,"marks":[4],"adopted":{"sounds":[0],"marks":[4]}},
                    {"speaker":1,"listener":3,"marks":[4],"adopted":{"sounds":[0],"marks":[7]}},
                    {"speaker":1,"listener":4,"marks":[4],"heard":true}
                ]
            }),
            1,
            Some(3),
        );
        let summary = history.summary();
        let counts = &summary["counts"];
        assert_eq!(counts["written forms adopted after an explanation"], 1);
        assert_eq!(counts["written forms adapted after an explanation"], 1);
        assert_eq!(counts["written explanations without recorded adoption"], 1);
        let personal = history.selected();
        assert_eq!(personal.len(), 1);
        assert_eq!(personal[0]["actor"], 3);
        assert_eq!(personal[0]["other"], 1);
        assert_eq!(personal[0]["at_millis"], 17);
    }

    #[test]
    fn site_history_connects_construction_upkeep_and_recovery_to_actual_people() {
        let mut history = Chronicle::default();
        let events = [
            (1, json!({"kind":"construction","events":[
                {"person":1,"site":10}, {"person":5,"site":null}
            ]})),
            (2, json!({"kind":"site_repairs","events":[
                {"person":2,"site":10,"repaired":true}, {"person":5,"site":10,"repaired":false}
            ]})),
            (3, json!({"kind":"site_repairs","events":[{"person":3,"site":10,"repaired":true}]})),
            (4, json!({"kind":"site_changes",
                "demolished":[{"person":4,"site":10,"destroyed":true}],
                "salvaged":[{"person":5,"site":10,"quantity":4,"recovered":true},
                            {"person":6,"site":10,"quantity":9,"recovered":false}]
            })),
        ];
        for (year, event) in events {
            history.observe(&event, year, None);
        }
        let summary = history.summary();
        let site = &summary["infrastructure"][0];
        assert_eq!(site["site"], 10);
        assert_eq!(site["activity"]["repaired_by"], json!({"2":1,"3":1}));
        assert_eq!(site["activity"]["end"]["activity"], json!({"person":4,"year":4}));
        assert_eq!(site["activity"]["recovered_units"], 4);
        assert_eq!(summary["counts"]["completed construction"], 1);
        assert_eq!(summary["counts"]["successful site repairs"], 2);
        let mut narrative = String::new();
        write_world(&mut narrative, &summary);
        assert!(narrative.contains("Person 1 built it in year 1."));
        assert!(narrative.contains("Person 4 demolished it in year 4."));
        assert!(narrative.contains("4 units recovered from its debris."));
    }

    #[test]
    fn staged_sites_record_proposers_donors_and_builders_separately() {
        let mut history = Chronicle::default();
        let records = [
            json!({"actor":1,"site":7,"outcome":"proposed"}),
            json!({"actor":2,"site":7,"outcome":"contributed","contributed":3}),
            json!({"actor":3,"site":7,"outcome":"contributed","contributed":4}),
            json!({"actor":4,"site":7,"outcome":"completed"}),
        ];
        history.observe(&json!({"kind":"construction_projects","events":records}), 2, None);
        let summary = history.summary();
        let site = &summary["infrastructure"][0]["activity"];
        assert_eq!(site["proposed"], json!({"person":1,"year":2}));
        assert_eq!(site["donated_by"], json!({"2":3,"3":4}));
        assert_eq!(site["built"], json!({"person":4,"year":2}));
        let mut narrative = String::new();
        write_world(&mut narrative, &summary);
        assert!(narrative.contains("Person 1 proposed it in year 2."));
        assert!(narrative.contains("People 2 (3), 3 (4) deposited construction materials."));
        assert!(narrative.contains("Person 4 built it in year 2."));
    }

    #[test]
    fn actual_project_contributions_and_departures_support_a_recurring_group() {
        let mut history = Chronicle::default();
        let opening = json!({"construction":{"projects":{"7":{"site":7,"proposer":1}}}});
        history.snapshot(&opening, 0, true);
        for (year, site) in [(1, 7), (2, 8)] {
            if year == 2 {
                history.observe(&json!({"kind":"construction_projects","events":[
                    {"actor":1,"site":site,"outcome":"proposed"}
                ]}), year, None);
            }
            history.observe(&json!({"kind":"construction_projects","events":[
                {"actor":2,"site":site,"outcome":"contributed","contributed":3},
                {"actor":6,"site":site,"outcome":"contributed","contributed":0},
                {"actor":3,"site":site,"outcome":"completed"}
            ]}), year, None);
            history.observe(&json!({"kind":"expeditions","events":[
                {"person":1,"kind":{"invitation":{"recipient":4,"response":"joined","joined_itinerary":year*10}}},
                {"person":1,"kind":{"invitation":{"recipient":5,"response":"joined","joined_itinerary":year*10+1}}},
                {"person":4,"itinerary":year*10,"kind":"outbound_leg"},
                {"person":5,"itinerary":year*10+1,"kind":"abandoned"}
            ]}), year, None);
            history.snapshot(&Value::Null, year, false);
        }
        let summary = history.summary();
        let cooperation = &summary["coordination_patterns"][0];
        assert_eq!(cooperation["person"], 1);
        assert_eq!(cooperation["project_contributions"], 4);
        assert_eq!(cooperation["departures_after_invitations"], 2);
        assert_eq!(summary["cooperation_networks"][0]["people"], json!([1, 2, 3, 4]));
        let mut narrative = String::new();
        write_world(&mut narrative, &summary);
        assert!(narrative.contains("2 departures by people who took up this person's invitation"));
    }

    #[test]
    fn crew_counts_come_from_attributed_accepted_starts() {
        let mut history = Chronicle::default();
        let join = |person| json!({"kind":"crew_starts","at_millis":120,"events":[{"helper":person,"lead":1,"job":7,"recipe":1}]});
        history.observe(&join(2), 3, Some(2));
        history.observe(&join(3), 4, None);
        history.observe(&join(2), 4, None);
        let summary = history.summary();
        let crew = &summary["shared_crews"][0];
        assert_eq!(crew["helpers"], json!([2, 3]));
        assert_eq!(crew["starts"], 3);
        assert_eq!(crew["first_year"], 3);
        assert_eq!(crew["last_year"], 4);
        assert_eq!(crew["peak"], json!({"year":4,"starts":2,"helpers":2}));
        assert_eq!(
            crew["years"],
            json!([
                {"year":3,"starts":1,"helpers":[2]},
                {"year":4,"starts":2,"helpers":[2,3]}
            ]),
        );
        assert_eq!(history.selected()[0]["other"], 1);
    }

    #[test]
    fn recurring_cooperation_identifies_actual_givers_in_each_observed_year() {
        let mut history = Chronicle::default();
        let gift = |stream, giver| json!({"kind": stream, "events": [{
            "kind": "gift", "gift": { "giver": giver, "recipient": 1, "good": 2, "quantity": 4 }
        }]});
        history.observe(&gift("elapsed_direct_giving", 2), 2, None);
        history.observe(&gift("elapsed_aid", 2), 2, None);
        history.observe(&gift("elapsed_work_terms", 3), 2, None);
        history.observe(&json!({"kind": "elapsed_aid", "events": [{
            "kind": "readiness", "actor": 4, "other": 1, "ready": true
        }]}), 3, None);
        history.observe(&gift("elapsed_direct_giving", 5), 4, None);
        let summary = history.summary();
        let record = &summary["coordination_patterns"][0];
        assert_eq!(record["person"], 1);
        assert_eq!(record["active_years"], 2);
        assert_eq!(record["peak_people"], json!([2, 3]));
        assert_eq!(record["latest_people"], json!([5]));
        assert_eq!(record["annual_gift_ties"], 3);
        let mut narrative = String::new();
        write_world(&mut narrative, &summary);
        assert!(narrative.contains("People 2, 3 took part in the peak year, 2."));
        assert!(narrative.contains("People 5 took part in the latest recorded year."));
    }

    #[test]
    fn repeated_trades_connect_observed_exchange_partners() {
        let mut history = Chronicle::default();
        for year in 1..=2 {
            history.observe(&json!({
                "kind": "settled_trades",
                "events": [
                    {"offer": year * 10, "proposer": 1, "recipient": 2},
                    {"offer": year * 10 + 1, "proposer": 2, "recipient": 1},
                    {"offer": year * 10 + 2, "proposer": 2, "recipient": 3}
                ]
            }), year, Some(2));
            history.snapshot(&json!({}), year, false);
        }
        let summary = history.summary();
        assert_eq!(summary["counts"]["settled bilateral trades"], 6);
        assert_eq!(summary["cooperation_networks"][0]["people"], json!([1, 2, 3]));
        assert_eq!(summary["coordination_patterns"][0]["person"], 2);
        assert_eq!(summary["coordination_patterns"][0]["annual_trade_ties"], 4);
        let mut biography = String::new();
        write_person(&mut biography, &json!(history.selected()), |time| time.to_string());
        assert!(biography.contains("Person 1 and Person 2 exchanged goods."));
    }

    #[test]
    fn food_journeys_attribute_the_route_and_preserve_the_persons_report() {
        let mut history = Chronicle::default();
        history.observe(&json!({
            "kind": "chosen_food_departures", "at_millis": 171,
            "events": [{ "trip": {
                "person": 1, "source": 6, "destination": 7,
                "evidence": {"witness": 3, "food": 8}, "target": 9
            }, "departed": true }]
        }), 1, Some(1));
        let selected = history.selected();
        assert_eq!(selected[0]["receipt"]["trip"]["evidence"]["witness"], 3);
        let mut narrative = String::new();
        write_person(&mut narrative, &json!(selected), |time| time.to_string());
        assert!(narrative.contains("departures to look for food from region 6 toward region 7"));
    }

    #[test]
    fn complete_archive_years_connect_distinct_kinds_of_real_cooperation() {
        let mut history = Chronicle::default();
        for year in 1..=2 {
            history.observe(&json!({
                "kind": "crew_starts",
                "events": [{"lead": 1, "helper": 2, "job": year, "recipe": 1}],
            }), year, None);
            history.observe(&json!({
                "kind": "elapsed_direct_giving",
                "events": [{"kind": "gift", "gift": {"giver": 3, "recipient": 2, "good": 2, "quantity": 10}}],
            }), year, None);
            history.snapshot(&json!({}), year, false);
        }
        assert_eq!(history.summary()["cooperation_networks"][0]["people"], json!([1, 2, 3]));
        history.snapshot(&json!({}), 3, false);
        let mut narrative = String::new();
        write_world(&mut narrative, &history.summary());
        assert!(narrative.contains("People 1, 2, 3 were connected by recurring cooperation from year 1 through year 2."));
        assert!(narrative.contains("That group no longer appears in the latest complete year."));
    }

    #[test]
    fn summarizes_consecutive_deliveries_and_attributes_only_accepted_recovery() {
        let mut history = Chronicle::default();
        let state = |delivered| {
            json!({
                "agreements":{"contracts":[{"id":1,"debtor":5,"creditor":6,"delivered":delivered}]}
            })
        };
        for (year, delivered) in [3, 4, 6, 6].into_iter().enumerate() {
            history.snapshot(&state(delivered), year as u64, year == 0);
        }
        assert_eq!(
            history.summary()["recurring_deliveries"],
            json!([
                {"sender":5,"recipient":6,"first_year":1,"latest_year":2,"recorded_years":2}
            ])
        );
        history.observe(&json!({
            "kind":"site_changes", "at_millis":172,
            "salvaged":[{"person":5,"site":4,"recovered":true}, {"person":5,"site":7,"recovered":false}]
        }), 1, Some(5));
        assert_eq!(history.summary()["counts"]["accepted salvage transfers"], 1);
        let events = history.selected();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["at_millis"], 172);
        assert_eq!(events[0]["receipt"]["site"], 4);
    }

    #[test]
    fn reports_successive_years_of_deliveries_from_multiple_people_and_typed_supply_events() {
        let mut history = Chronicle::default();
        for (year, first, second) in [(0, 0, 0), (1, 1, 1), (2, 2, 2), (3, 3, 3), (4, 4, 3)] {
            history.snapshot(
                &json!({"agreements":{"contracts":[
                    {"id":1,"debtor":5,"creditor":11,"delivered":first},
                    {"id":2,"debtor":8,"creditor":11,"delivered":second},
                    {"id":3,"debtor":3,"creditor":7,"delivered":0}
                ]}}),
                year,
                year == 0,
            );
        }
        history.observe(
            &json!({"kind":"expeditions","events":[{
                "kind":{"supplies_acquired":{"good":1,"quantity":2,"from":{"person":1}}},
                "at_millis":48,"person":5,"itinerary":20,"region":1
            }]}),
            4,
            Some(5),
        );
        assert_eq!(
            history.summary()["recurring_supply"],
            json!([
                {"recipient":11,"suppliers":[5,8],"first_year":1,"latest_year":3}
            ])
        );
        assert_eq!(
            history.summary()["counts"]["expedition supplies acquired"],
            1
        );
        assert_eq!(history.selected()[0]["at_millis"], 48);
    }

    #[test]
    fn summarizes_actual_learning_and_does_not_attribute_passive_ripening_as_work() {
        let mut history = Chronicle::default();
        history.snapshot(
            &json!({"core":{"physical":{"recipes":[{"id":4,"name":"salt-roots"}]}}}),
            0,
            true,
        );
        for (year, pupil) in [(2, 9), (3, 9), (5, 10)] {
            history.observe(&json!({"kind":"recipe_learning","events":[{"recipe":4,"teacher":1,"student":pupil}]}), year, Some(9));
        }
        history.observe(&json!({"kind":"maturation","at_millis":500,"events":[{"outcome":"matured","place":{"kind":"person","id":9}}]}), 5, Some(9));
        let summary = history.summary();
        assert_eq!(
            summary["recipe_transmission"][0],
            json!({"recipe":4,"name":"salt-roots","first_year":2,"last_year":5,"teachers":[1],"learners":[9,10]})
        );
        assert_eq!(summary["counts"]["prepared batches matured"], 1);
        assert_eq!(summary["people"].as_array().unwrap().len(), 1);
        assert_eq!(history.selected().last().unwrap()["at_millis"], 500);
    }

    #[test]
    fn preserves_known_and_unknown_causes_in_personal_history() {
        let mut history = Chronicle::default();
        history.observe(
            &json!({"kind":"incapacitations","at_millis":75,"people":[
                {"person":3,"died":true,"cause":"illness"},
                {"person":4,"died":true,"natural_mortality":false},
                {"person":5,"died":false,"cause":"exhaustion"}
            ]}),
            1,
            Some(3),
        );
        let counts = &history.summary()["counts"];
        assert_eq!(counts["deaths from illness"], 1);
        assert_eq!(counts["deaths with unspecified cause"], 1);
        assert_eq!(counts["incapacitations survived"], 1);
        let selected = history.selected();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0]["at_millis"], 75);
        assert_eq!(selected[0]["receipt"]["cause"], "illness");
    }

    #[test]
    fn remembered_signal_inferences_are_attributed_to_the_recipient() {
        let mut history = Chronicle::default();
        history.observe(&json!({
            "kind": "elapsed_direct_giving", "at_millis": 700,
            "events": [{"kind": "signal_learned", "inference": {
                "actor": 4, "observer": 2, "form": 6, "meaning": 8
            }}]
        }), 1, Some(2));
        let selected = history.selected();
        assert_eq!(selected[0]["actor"], 2);
        assert_eq!(selected[0]["other"], 4);
        let mut narrative = String::new();
        write_person(&mut narrative, &Value::Array(selected), |time| time.to_string());
        assert!(narrative.contains("Person 2 associated signal form 6 with meaning 8"));
    }

    #[test]
    fn food_question_history_attributes_each_choice_and_preserves_the_claim() {
        let request = json!({"respondent":2,"region":4,"asked_at":100,"expires_at":500});
        let event = json!({"kind":"stock_questions","events":[
            {"asker":1,"request":request,"at_millis":100,"outcome":"asked"},
            {"asker":1,"request":request,"at_millis":200,"outcome":{"answered":{
                "region":4,"food":17,"observed_at":80,"witness":3,"learned_from":2
            }}},
            {"asker":1,"request":request,"at_millis":300,"outcome":"declined"}
        ]});
        let mut history = Chronicle::default();
        history.observe(&event, 1, Some(1));
        let facts = history.summary();
        assert_eq!(facts["counts"]["questions about remembered food"], 1);
        assert_eq!(facts["counts"]["answers about remembered food"], 1);
        assert_eq!(facts["counts"]["declined food questions"], 1);
        let selected = history.selected();
        assert_eq!(selected[0]["actor"], 1);
        assert_eq!(selected[1]["actor"], 2);
        assert_eq!(selected[1]["receipt"]["outcome"]["answered"]["witness"], 3);
        let mut biography = String::new();
        write_person(&mut biography, &Value::Array(selected), |time| {
            format!("at {time} ms")
        });
        assert!(biography.contains("Person 2 told Person 1 they remembered 17 portions in region 4"));
        assert!(biography.contains("Person 2 declined Person 1's question"));
    }

    #[test]
    fn reports_participation_separately_from_refusal_and_pressure() {
        let mut history = Chronicle::default();
        let invitation = |recipient, response| json!({"person":5,"kind":{"invitation":{"recipient":recipient,"response":response}}});
        history.observe(&json!({"kind":"expeditions","events":[invitation(6, "declined"), invitation(3, "joined")]}), 2, None);
        history.observe(
            &json!({"kind":"expeditions","events":[invitation(8, "joined_under_pressure")]}),
            3,
            None,
        );
        let summary = history.summary();
        assert_eq!(summary["counts"]["expedition invitations declined"], 1);
        assert_eq!(
            summary["expedition_participation"],
            json!([{
                "inviter":5,"participants":[3,8],"joined":1,"joined_under_pressure":1,
                "first_year":2,"latest_year":3
            }])
        );
    }
}
