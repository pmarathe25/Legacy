//! Inspect streamed annual history without treating inferred groups as simulation entities.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
#[path = "history_support/archive_input.rs"]
mod archive_input;
#[path = "history_support/chronicle.rs"]
mod chronicle;
#[path = "history_support/coordination.rs"]
mod coordination;
#[path = "history_support/networks.rs"]
mod networks;
#[path = "history_support/cultivars.rs"]
mod cultivars;
#[path = "history_support/lexicon.rs"]
mod lexicon;
#[path = "history_support/named_traits.rs"]
mod named_traits;

#[derive(Clone, Copy)]
enum Focus {
    Summary,
    Person(u64),
    Animal(u64),
}

fn id(row: &Value) -> Option<u64> {
    row.get("id")?.as_u64()
}
fn genome_means<'a>(genomes: impl Iterator<Item = &'a Value>) -> Option<Vec<f64>> {
    let mut sums = [0.0; 4];
    let mut count = 0u64;
    for genome in genomes {
        let alleles = genome.get("alleles")?.as_array()?;
        if alleles.len() != 4 {
            return None;
        }
        for (index, locus) in alleles.iter().enumerate() {
            let pair = locus.as_array()?;
            if pair.len() != 2 {
                return None;
            }
            sums[index] += (pair[0].as_f64()? + pair[1].as_f64()?) / 2.0;
        }
        count += 1;
    }
    (count > 0).then(|| sums.into_iter().map(|sum| sum / count as f64).collect())
}
fn mate_desire_mean<'a>(genomes: impl Iterator<Item = &'a Value>) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0u64);
    for genome in genomes {
        // Earlier snapshots predate the separate locus and load as neutral.
        let value = match genome.get("mate_desire") {
            None => 500.0,
            Some(pair) => {
                let pair = pair.as_array()?;
                (pair.first()?.as_f64()? + pair.get(1)?.as_f64()?) / 2.0
            }
        };
        sum += value;
        count += 1;
    }
    (count > 0).then_some(sum / count as f64)
}
fn animal_species_samples(animals: &[Value], species: &[Value]) -> Vec<Value> {
    let mut groups: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for definition in species {
        if let Some(id) = definition["id"].as_u64() {
            groups.entry(id).or_default();
        }
    }
    for animal in animals {
        if animal["health"].as_u64().unwrap_or(0) > 0
            && let Some(id) = animal["species"].as_u64()
        {
            groups.entry(id).or_default().push(animal);
        }
    }
    groups.into_iter().map(|(id, members)| {
        let name = species.iter().find(|row| row["id"].as_u64() == Some(id)).map_or(Value::Null, |row| row["name"].clone());
        let means = genome_means(members.iter().map(|animal| &animal["genome"]));
        let desire = mate_desire_mean(members.iter().map(|animal| &animal["genome"]));
        let mut regions: BTreeMap<u64, u64> = BTreeMap::new();
        for animal in &members {
            if let Some(region) = animal["region"].as_u64() {
                *regions.entry(region).or_default() += 1;
            }
        }
        json!({"species":id,"name":name,"living":members.len(),"regions":regions,"locus_means":means,"mate_desire_mean":desire})
    }).collect()
}

#[derive(Default)]
struct WildlifeMortality {
    all: BTreeMap<String, u64>,
    identified: BTreeMap<u64, u64>,
    pending: BTreeMap<u64, Vec<String>>,
    by_species: BTreeMap<u64, BTreeMap<String, u64>>,
}

impl WildlifeMortality {
    fn death(&mut self, animal: Option<u64>, cause: &str) {
        *self.all.entry(cause.to_owned()).or_default() += 1;
        let Some(animal) = animal else {
            return;
        };
        if let Some(&species) = self.identified.get(&animal) {
            *self
                .by_species
                .entry(species)
                .or_default()
                .entry(cause.to_owned())
                .or_default() += 1;
        } else {
            self.pending
                .entry(animal)
                .or_default()
                .push(cause.to_owned());
        }
    }

    fn identify(&mut self, animals: &[Value]) {
        for animal in animals {
            let (Some(id), Some(species)) = (animal["id"].as_u64(), animal["species"].as_u64())
            else {
                continue;
            };
            self.identified.insert(id, species);
            if let Some(causes) = self.pending.remove(&id) {
                let totals = self.by_species.entry(species).or_default();
                for cause in causes {
                    *totals.entry(cause).or_default() += 1;
                }
            }
        }
    }
}

struct ObservationSink<'a> {
    focus: Focus,
    meetings: &'a mut BTreeMap<u64, u64>,
    meeting_count: &'a mut u64,
    animal_deaths: &'a mut WildlifeMortality,
    human_deaths: &'a mut BTreeMap<String, u64>,
    focal_events: &'a mut Vec<Value>,
    focal_incapacitations: &'a mut Vec<Value>,
    focal_opinions: &'a mut Vec<Value>,
    focal_language: &'a mut Vec<Value>,
    focal_quotes: &'a mut Vec<Value>,
    focal_signals: &'a mut Vec<Value>,
    focal_signal_learning: &'a mut Vec<Value>,
    focal_recipe_learning: &'a mut Vec<Value>,
    focal_choices: &'a mut Vec<Value>,
    focal_mechanics: &'a mut Vec<Value>,
    focal_strikes: &'a mut Vec<Value>,
    focal_meetings: &'a mut Vec<Value>,
    chronicle: &'a mut chronicle::Chronicle,
}
impl ObservationSink<'_> {
    fn record(&mut self, events: &[Value], year: u64) -> Result<(), String> {
        for event in events {
            if !matches!(self.focus, Focus::Animal(_)) {
                let person = match self.focus {
                    Focus::Person(id) => Some(id),
                    _ => None,
                };
                self.chronicle.observe(event, year, person);
            }
            if matches!(
                event["kind"].as_str(),
                Some("animal_deaths" | "elapsed_fauna_events")
            ) {
                let deaths = if event["kind"] == "animal_deaths" {
                    &event["events"]
                } else {
                    &event["deaths"]
                };
                for death in deaths.as_array().into_iter().flatten() {
                    if let Some(cause) = death["cause"].as_str() {
                        self.animal_deaths.death(death["animal"].as_u64(), cause);
                    }
                    if let Focus::Animal(animal) = self.focus
                        && death["animal"].as_u64() == Some(animal)
                    {
                        let mut observation = death.clone();
                        if let Some(at) = event.get("at_millis") {
                            observation["at_millis"] = at.clone();
                        }
                        self.focal_events.push(observation);
                    }
                }
                if let Focus::Animal(animal) = self.focus
                    && event["births"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row.as_u64() == Some(animal)))
                {
                    self.focal_events.push(json!({"kind":"animal_birth","animal":animal,"at_millis":event["at_millis"]}));
                }
                continue;
            }
            if event["kind"] == "animal_population" {
                if let Focus::Animal(animal) = self.focus {
                    let appeared = event["appeared"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| id(row) == Some(animal)));
                    let inactive = event["inactive"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row.as_u64() == Some(animal)));
                    if appeared || inactive {
                        self.focal_events.push(event.clone());
                    }
                }
                continue;
            }
            if event["kind"] == "family_events" || event["kind"] == "elapsed_family_events" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_events.extend(
                        rows.iter()
                            .filter(|row| {
                                row["people"].as_array().is_some_and(|people| {
                                    people.iter().any(|id| id.as_u64() == Some(person))
                                })
                            })
                            .map(|row| {
                                let mut row = row.clone();
                                if let Some(instant) = event.get("at_millis") {
                                    row["at_millis"] = instant.clone();
                                }
                                row
                            }),
                    );
                }
                continue;
            }
            if event["kind"] == "incapacitations" {
                for row in event["people"].as_array().into_iter().flatten() {
                    if matches!(self.focus, Focus::Summary) && row["died"].as_bool() == Some(true) {
                        let cause = row["cause"].as_str().or_else(|| {
                            (row["natural_mortality"].as_bool() == Some(true)).then_some("natural_mortality")
                        });
                        if let Some(cause) = cause {
                            *self.human_deaths.entry(cause.to_owned()).or_default() += 1;
                        }
                    }
                    if let Focus::Person(person) = self.focus
                        && row["person"].as_u64() == Some(person)
                    {
                        let mut observation = json!({"at_millis":event["at_millis"],
                            "died":row["died"], "natural_mortality":row["natural_mortality"]});
                        if let Some(cause) = row.get("cause") {
                            observation["cause"] = cause.clone();
                        }
                        self.focal_incapacitations.push(observation);
                    }
                }
                continue;
            }
            if event["kind"] == "opinion_changes" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_opinions.extend(
                        rows.iter()
                            .filter(|row| {
                                row["observer"].as_u64() == Some(person)
                                    || row["target"].as_u64() == Some(person)
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "stocking_citations" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_quotes.extend(rows.iter().filter(|row| {
                        row["speaker"].as_u64() == Some(person) || row["listener"].as_u64() == Some(person)
                    }).cloned());
                }
                continue;
            }
            if event["kind"] == "language_events" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_language.extend(
                        rows.iter()
                            .filter(|row| {
                                row["speaker"].as_u64() == Some(person)
                                    || row["listener"].as_u64() == Some(person)
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "signal_events" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_signals.extend(
                        rows.iter()
                            .filter(|row| {
                                row["actor"].as_u64() == Some(person)
                                    || row["observer"].as_u64() == Some(person)
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "signal_learning" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_signal_learning.extend(
                        rows.iter()
                            .filter(|row| {
                                row["actor"].as_u64() == Some(person)
                                    || row["observer"].as_u64() == Some(person)
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "recipe_learning" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_recipe_learning.extend(
                        rows.iter()
                            .filter(|row| {
                                row["teacher"].as_u64() == Some(person)
                                    || row["student"].as_u64() == Some(person)
                            })
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "personal_choices" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_choices.extend(
                        rows.iter()
                            .filter(|row| row["actor"].as_u64() == Some(person))
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "mechanical_experiments" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    self.focal_mechanics.extend(
                        rows.iter()
                            .filter(|row| row["actor"].as_u64() == Some(person))
                            .cloned(),
                    );
                }
                continue;
            }
            if event["kind"] == "personal_strikes" {
                if let Focus::Person(person) = self.focus
                    && let Some(rows) = event["events"].as_array()
                {
                    let strikes: Vec<_> = rows
                        .iter()
                        .filter(|row| {
                            row["actor"].as_u64() == Some(person)
                                || row["target"].as_u64() == Some(person)
                        })
                        .cloned()
                        .collect();
                    if !strikes.is_empty() {
                        let harm: Vec<_> = event["harm"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|row| row["target"].as_u64() == Some(person))
                            .cloned()
                            .collect();
                        self.focal_strikes.push(
                                            json!({"year":year,"tick":event.get("tick"),"events":strikes,"harm":harm}),
                                        );
                    }
                }
                continue;
            }
            if event["kind"] != "meetings" {
                continue;
            }
            if let Some(encounters) = event["events"].as_array() {
                for encounter in encounters {
                    let (Some(a), Some(b)) = (encounter["a"].as_u64(), encounter["b"].as_u64())
                    else {
                        return Err("invalid meeting identity".into());
                    };
                    *self.meetings.entry(a).or_default() += 1;
                    *self.meetings.entry(b).or_default() += 1;
                    *self.meeting_count += 1;
                    if matches!(self.focus,Focus::Person(person) if person==a||person==b) {
                        self.focal_meetings.push(encounter.clone());
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
fn inspect(path: &Path, focus: Focus, through_year: Option<u64>) -> Result<Value, String> {
    inspect_chained(path, &[], focus, through_year)
}

fn inspect_chained(
    path: &Path,
    continued: &[PathBuf],
    focus: Focus,
    through_year: Option<u64>,
) -> Result<Value, String> {
    let input = archive_input::Rows::open(path, continued)?;
    let mut metadata = Value::Null;
    let mut metadata_corrections = Vec::new();
    let mut complete = false;
    let mut expected_years = None;
    let mut completed_years = None;
    let mut years = 0u64;
    let mut first_year = None;
    let mut last_year = None;
    let mut peak_people = (0u64, 0u64);
    let mut peak_animals = (0u64, 0u64);
    let mut human_zero = None;
    let mut animal_zero = None;
    let mut species_history: BTreeMap<u64, (Value, u64, u64, Option<u64>)> = BTreeMap::new();
    let mut totals = Value::Null;
    let mut samples = Vec::new();
    let mut meetings: BTreeMap<u64, u64> = BTreeMap::new();
    let mut meeting_count = 0u64;
    let mut animal_deaths = WildlifeMortality::default();
    let mut human_deaths = BTreeMap::new();
    let mut focal_meetings = Vec::new();
    let mut focal_first = None;
    let mut focal_last_alive = None;
    let mut focal_last = None;
    let mut focal_person_state = None;
    let mut focal_events = Vec::new();
    let mut focal_incapacitations = Vec::new();
    let mut focal_opinions = Vec::new();
    let mut focal_language = Vec::new();
    let mut focal_quotes = Vec::new();
    let mut focal_names = Vec::new();
    let mut focal_signals = Vec::new();
    let mut focal_signal_learning = Vec::new();
    let mut focal_recipe_learning = Vec::new();
    let mut focal_choices = Vec::new();
    let mut focal_mechanics = Vec::new();
    let mut focal_strikes = Vec::new();
    let mut chronicle = chronicle::Chronicle::default();
    let mut previous_year = None;
    let mut pending_year = None;
    let mut batch_has_family_events = false;
    macro_rules! record_observations {
        ($events:expr, $year:expr) => {{
            let mut sink = ObservationSink {
                focus,
                meetings: &mut meetings,
                meeting_count: &mut meeting_count,
                animal_deaths: &mut animal_deaths,
                human_deaths: &mut human_deaths,
                focal_events: &mut focal_events,
                focal_incapacitations: &mut focal_incapacitations,
                focal_opinions: &mut focal_opinions,
                focal_language: &mut focal_language,
                focal_quotes: &mut focal_quotes,
                focal_signals: &mut focal_signals,
                focal_signal_learning: &mut focal_signal_learning,
                focal_recipe_learning: &mut focal_recipe_learning,
                focal_choices: &mut focal_choices,
                focal_mechanics: &mut focal_mechanics,
                focal_strikes: &mut focal_strikes,
                focal_meetings: &mut focal_meetings,
                chronicle: &mut chronicle,
            };
            sink.record($events, $year)?;
        }};
    }
    for row in input {
        let row = row?;
        if complete {
            return Err("history contains data after its completion record".into());
        }
        match row.get("kind").and_then(Value::as_str) {
            Some("observation_batch") => {
                let year = row["year"]
                    .as_u64()
                    .ok_or("observation batch has no year")?;
                if previous_year.is_none_or(|previous: u64| previous.checked_add(1) != Some(year)) {
                    return Err("observation batch is outside its annual interval".into());
                }
                if pending_year.is_some_and(|previous| previous != year) {
                    return Err("observation batches cross annual snapshots".into());
                }
                pending_year = Some(year);
                let events = row["observations"]
                    .as_array()
                    .ok_or("invalid observation batch")?;
                batch_has_family_events |=
                    events.iter().any(|event| event["kind"] == "family_events");
                record_observations!(events, year);
            }
            Some("metadata") => {
                if !metadata.is_null() {
                    return Err("history has duplicate metadata".into());
                }
                if row["limitations"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item.as_str()
                            == Some("animal parentage is not recorded by the current fauna owner")
                    })
                }) {
                    metadata_corrections.push("The source metadata incorrectly says animal parentage is absent. Animals born in these runs have recorded parent IDs; founders may not.");
                }
                expected_years = row["years_requested"].as_u64();
                metadata = json!({"calendar":row["calendar"],"tick_millis":row["tick_millis"],"step_millis":row["step_millis"],"ticks_per_year":row["ticks_per_year"],"year_millis":row["year_millis"],"seed":row["seed"],"git_revision":row["git_revision"],"git_revision_scope":row["git_revision_scope"],"tracked_source_modified":row["tracked_source_modified"],"executable":row["executable"],"source_kind":row["source_kind"],"limitations":row["limitations"]});
                if let Some(segments) = row.get("segments") {
                    metadata["segments"] = segments.clone();
                }
            }
            Some("complete") => {
                if pending_year.is_some() {
                    return Err("history ends before its annual snapshot".into());
                }
                complete = true;
                completed_years = row["years"].as_u64();
            }
            Some("initial" | "year") => {
                let year = row
                    .get("year")
                    .and_then(Value::as_u64)
                    .ok_or("history row has no year")?;
                if row["kind"] == "year"
                    && let Some(batch_year) = pending_year.take()
                    && batch_year != year
                {
                    return Err("observation batch has the wrong year".into());
                }
                if previous_year.is_some_and(|old: u64| old.checked_add(1) != Some(year)) {
                    return Err("history years are not consecutive".into());
                }
                previous_year = Some(year);
                first_year.get_or_insert(year);
                last_year = Some(year);
                if row["kind"] == "year" {
                    years += 1;
                }
                let state = row.get("snapshot").ok_or("history row has no snapshot")?;
                if matches!(focus, Focus::Summary) {
                    chronicle.snapshot(state, year, row["kind"] == "initial");
                }
                let people = state.pointer("/family/members").and_then(Value::as_array);
                let fauna = state.pointer("/fauna/animals").and_then(Value::as_array);
                let live_people = state
                    .pointer("/core/people")
                    .and_then(Value::as_array)
                    .ok_or("history snapshot has no people")?
                    .iter()
                    .filter(|person| person["health"].as_u64().unwrap_or(0) > 0)
                    .count() as u64;
                let live_animals = fauna.map_or(0, |items| {
                    items
                        .iter()
                        .filter(|animal| animal["health"].as_u64().unwrap_or(0) > 0)
                        .count() as u64
                });
                if matches!(focus, Focus::Summary)
                    && let Some(definitions) =
                        state.pointer("/fauna/species").and_then(Value::as_array)
                    && let Some(animals) = fauna
                {
                    let mut counts: BTreeMap<u64, u64> = BTreeMap::new();
                    for animal in animals
                        .iter()
                        .filter(|animal| animal["health"].as_u64().unwrap_or(0) > 0)
                    {
                        if let Some(species) = animal["species"].as_u64() {
                            *counts.entry(species).or_default() += 1;
                        }
                    }
                    for definition in definitions {
                        if let Some(id) = definition["id"].as_u64() {
                            let count = counts.get(&id).copied().unwrap_or(0);
                            let entry = species_history.entry(id).or_insert((
                                definition["name"].clone(),
                                year,
                                0,
                                None,
                            ));
                            if count > entry.2 {
                                entry.1 = year;
                                entry.2 = count;
                            }
                            if count == 0 && entry.3.is_none() {
                                entry.3 = Some(year);
                            }
                        }
                    }
                }
                if live_people > peak_people.1 {
                    peak_people = (year, live_people);
                }
                if live_animals > peak_animals.1 {
                    peak_animals = (year, live_animals);
                }
                if live_people == 0 && human_zero.is_none() {
                    human_zero = Some(year);
                }
                if live_animals == 0 && animal_zero.is_none() {
                    animal_zero = Some(year);
                }
                if !state["family"].is_null() {
                    totals = state["family"]["totals"].clone();
                }
                if let Some(animals) = fauna {
                    animal_deaths.identify(animals);
                }
                if matches!(focus, Focus::Summary) {
                    let human_means = people.and_then(|items| {
                        genome_means(
                            items
                                .iter()
                                .filter(|member| member["alive"] == true)
                                .map(|member| &member["genome"]),
                        )
                    });
                    let animal_means = fauna.and_then(|items| {
                        genome_means(
                            items
                                .iter()
                                .filter(|animal| animal["health"].as_u64().unwrap_or(0) > 0)
                                .map(|animal| &animal["genome"]),
                        )
                    });
                    let human_desire = people.and_then(|items| {
                        mate_desire_mean(
                            items
                                .iter()
                                .filter(|member| member["alive"] == true)
                                .map(|member| &member["genome"]),
                        )
                    });
                    let animal_desire = fauna.and_then(|items| {
                        mate_desire_mean(
                            items
                                .iter()
                                .filter(|animal| animal["health"].as_u64().unwrap_or(0) > 0)
                                .map(|animal| &animal["genome"]),
                        )
                    });
                    let animal_species = fauna.map(|items| {
                        animal_species_samples(
                            items,
                            state
                                .pointer("/fauna/species")
                                .and_then(Value::as_array)
                                .map_or(&[][..], Vec::as_slice),
                        )
                    });
                    let seed_lineages = cultivars::sample(state);
                    let wild_plants = cultivars::sample_wild(state);
                    samples.push(json!({"seed_lineages":seed_lineages,"wild_plants":wild_plants,"year":year,"living_people":live_people,"living_animals":live_animals,"human_locus_means":human_means,"animal_locus_means":animal_means,"human_mate_desire_mean":human_desire,"animal_mate_desire_mean":animal_desire,"animal_species":animal_species}));
                }
                if row["kind"] == "year" {
                    if let Some(events) = row["observations"].as_array() {
                        record_observations!(events, year);
                    }
                    if !batch_has_family_events
                        && !row["observations"].as_array().is_some_and(|events| {
                            events.iter().any(|event| event["kind"] == "family_events")
                        })
                        && let Focus::Person(person) = focus
                        && let Some(events) =
                            state.pointer("/family/events").and_then(Value::as_array)
                    {
                        focal_events.extend(
                            events
                                .iter()
                                .filter(|event| {
                                    event["people"].as_array().is_some_and(|people| {
                                        people.iter().any(|id| id.as_u64() == Some(person))
                                    })
                                })
                                .cloned(),
                        );
                    }
                    batch_has_family_events = false;
                }
                match focus {
                    Focus::Person(person) => {
                        let forms = lexicon::personal_forms(state, person);
                        if !forms.is_empty() {
                            focal_names.push(json!({"year":year,"forms":forms}));
                        }
                        if let Some(individual) = state
                            .pointer("/core/people")
                            .and_then(Value::as_array)
                            .and_then(|items| items.iter().find(|item| id(item) == Some(person)))
                        {
                            focal_first.get_or_insert(year);
                            if individual["health"].as_u64().unwrap_or(0) > 0 {
                                focal_last_alive = Some(year);
                            }
                            focal_person_state = Some(individual.clone());
                        }
                        if let Some(member) = people.and_then(|items| {
                            items.iter().find(|member| id(member) == Some(person))
                        }) {
                            focal_last = Some(member.clone());
                        }
                    }
                    Focus::Animal(animal) => {
                        if let Some(item) = fauna
                            .and_then(|items| items.iter().find(|item| id(item) == Some(animal)))
                        {
                            focal_first.get_or_insert(year);
                            if item["health"].as_u64().unwrap_or(0) > 0 {
                                focal_last_alive = Some(year);
                            }
                            focal_last = Some(item.clone());
                        }
                    }
                    Focus::Summary => {}
                }
                if through_year == Some(year) {
                    break;
                }
            }
            Some("failure") => {
                return Err(format!(
                    "history reports failure in year {}: {}",
                    row["year"], row["message"]
                ));
            }
            _ => {}
        }
    }
    if metadata.is_null() || first_year.is_none() {
        return Err("history has no metadata or initial state".into());
    }
    if let Some(year) = through_year
        && last_year != Some(year)
    {
        return Err(format!("history has no snapshot for year {year}"));
    }
    if complete
        && (expected_years.is_some_and(|expected| expected != years)
            || completed_years.is_some_and(|completed| completed != years))
    {
        return Err("history completion count does not match annual records".into());
    }
    let mut ranking: Vec<_> = meetings.into_iter().collect();
    ranking.sort_unstable_by_key(|&(person, count)| (std::cmp::Reverse(count), person));
    ranking.truncate(10);
    let scope = json!({"source":path,"complete":complete,"first_year":first_year,"last_year":last_year,"annual_records":years,"metadata":metadata,"metadata_corrections":metadata_corrections});
    match focus {
        Focus::Summary => Ok(
            json!({"scope":scope,"peak_people":{"year":peak_people.0,"count":peak_people.1},"peak_animals":{"year":peak_animals.0,"count":peak_animals.1},"first_zero_people":human_zero,"first_zero_animals":animal_zero,"human_deaths_by_cause":human_deaths,"animal_deaths_by_cause":animal_deaths.all,"animal_species_history":species_history.iter().map(|(id,(name,year,count,zero))|json!({"species":id,"name":name,"peak":{"year":year,"count":count},"first_zero":zero,"recorded_deaths":animal_deaths.by_species.get(id)})).collect::<Vec<_>>(),"family_totals":totals,"recorded_meetings":meeting_count,"most_recorded_meetings":ranking.iter().map(|(person,count)|json!({"person":person,"count":count})).collect::<Vec<_>>(),"genome_samples":samples,"chronicle":chronicle.summary(),"interpretation":"Meeting counts do not establish leadership; changes in allele means do not establish selection or causation."}),
        ),
        Focus::Person(person) => {
            if focal_first.is_none() {
                return Err(format!("person {person} was not found in this history"));
            }
            Ok(
                json!({"scope":scope,"person":person,"first_observed_year":focal_first,"last_year_alive":focal_last_alive,"last_recorded_person_state":focal_person_state,"last_recorded_family_state":focal_last,"family_events":focal_events,"incapacitations":focal_incapacitations,"opinion_changes":focal_opinions,"language_events":focal_language,"stocking_citations":focal_quotes,"spoken_name_samples":focal_names,"signal_events":focal_signals,"signal_learning":focal_signal_learning,"recipe_learning":focal_recipe_learning,"personal_choices":focal_choices,"mechanical_experiments":focal_mechanics,"personal_strikes":focal_strikes,"recorded_meetings":focal_meetings,"chronicle":chronicle.selected()}),
            )
        }
        Focus::Animal(animal) => {
            if focal_first.is_none() {
                return Err(format!("animal {animal} was not found in this history"));
            }
            Ok(
                json!({"scope":scope,"animal":animal,"first_observed_year":focal_first,"last_year_alive":focal_last_alive,"last_recorded_animal_state":focal_last,"recorded_population_events":focal_events,"interpretation":"Animals born in the simulation retain parent IDs; founders may lack recorded parents."}),
            )
        }
    }
}

fn narrative(report: &Value, focus: Focus) -> String {
    use std::fmt::Write;

    let scope = &report["scope"];
    let count = |field: &str| report[field].as_array().map_or(0, Vec::len);
    let mut text = String::new();
    match focus {
        Focus::Summary => {
            text.push_str("# World history\n\n");
            let people = &report["peak_people"];
            let animals = &report["peak_animals"];
            writeln!(text, "The largest recorded human population was {} in year {}. The largest recorded animal population was {} in year {}.\n", people["count"], people["year"], animals["count"], animals["year"]).unwrap();
            if let Some(year) = report["first_zero_people"].as_u64() {
                writeln!(
                    text,
                    "Year {year} is the first snapshot with nobody still alive.\n"
                )
                .unwrap();
            }
            let totals = &report["family_totals"];
            if let (Some(births), Some(deaths)) =
                (totals["births"].as_u64(), totals["deaths"].as_u64())
            {
                writeln!(text, "The final family counters record {births} births and {deaths} deaths. The history contains {} observed meetings.\n", report["recorded_meetings"]).unwrap();
            }
            if let (Some(conceptions), Some(losses)) = (
                totals["conceptions"].as_u64(),
                totals["pregnancy_losses"].as_u64(),
            ) {
                writeln!(text, "The family counters also record {conceptions} conceptions and {losses} pregnancy losses.\n").unwrap();
            }
            if let Some(causes) = report["animal_deaths_by_cause"]
                .as_object()
                .filter(|causes| !causes.is_empty())
            {
                let counts: Vec<_> = causes
                    .iter()
                    .map(|(cause, count)| format!("{count} from {}", death_cause(cause)))
                    .collect();
                writeln!(
                    text,
                    "Recorded animal deaths include {}.\n",
                    counts.join(", ")
                )
                .unwrap();
            }
            if let Some(causes) = report["human_deaths_by_cause"]
                .as_object()
                .filter(|causes| !causes.is_empty())
            {
                let counts: Vec<_> = causes.iter()
                    .map(|(cause, count)| format!("{count} from {}", death_cause(cause).replace('_', " ")))
                    .collect();
                writeln!(text, "Recorded human deaths include {}.\n", counts.join(", ")).unwrap();
            }
            for species in report["animal_species_history"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let name = species["name"].as_str().unwrap_or("Unnamed species");
                write!(
                    text,
                    "{name} peaked at {} in year {}.",
                    species["peak"]["count"], species["peak"]["year"]
                )
                .unwrap();
                if let Some(year) = species["first_zero"].as_u64() {
                    write!(
                        text,
                        " Its first recorded year without a living animal was {year}."
                    )
                    .unwrap();
                }
                text.push_str("\n\n");
                if let Some(deaths) = species["recorded_deaths"].as_object() {
                    let counts = deaths
                        .iter()
                        .filter_map(|(cause, count)| {
                            let count = count.as_u64()?;
                            let cause = if cause == "hunted" {
                                "hunting".to_owned()
                            } else {
                                cause.replace('_', " ")
                            };
                            Some(format!("{count} from {cause}"))
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    if !counts.is_empty() {
                        writeln!(
                            text,
                            "Recorded deaths for {} include {counts}.\n",
                            species["name"].as_str().unwrap_or("this species"),
                        )
                        .unwrap();
                    }
                }
            }
            cultivars::write_history(&mut text, &report["genome_samples"]);
            cultivars::write_wild_history(&mut text, &report["genome_samples"]);
            lexicon::write_history(&mut text, &report["chronicle"]["lexicon"]);
        }
        Focus::Person(person) => {
            writeln!(text, "# Person {person}\n").unwrap();
            observed_life(&mut text, report);
            if let Some(years) = report["spoken_name_samples"].as_array().filter(|years| !years.is_empty()) {
                text.push_str("## Spoken names in annual records\n\n");
                for year in years {
                    let forms: Vec<_> = year["forms"].as_array().into_iter().flatten().filter_map(|form| {
                        let holders = form["people"].as_u64()?;
                        let label = if holders == 1 { "living holder" } else { "living holders" };
                        Some(format!("**{}** ({holders} {label})", form["pronunciation"].as_str()?))
                    }).collect();
                    writeln!(text, "- Year {}. {}.", year["year"], forms.join(", ")).unwrap();
                }
                text.push('\n');
            }
            let incapacitations = report["incapacitations"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let exact_death = incapacitations
                .iter()
                .any(|event| event["died"].as_bool() == Some(true));
            for event in report["family_events"].as_array().into_iter().flatten() {
                let Some(tick) = event["tick"].as_u64() else {
                    continue;
                };
                let related: Vec<_> = event["people"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .collect();
                let other = related.iter().copied().find(|id| *id != person);
                let sentence = match (event["kind"].as_str(), related.as_slice()) {
                    (Some("birth"), [child, mother, father]) if *child == person => {
                        format!("Person {person} was born to people {mother} and {father}.")
                    }
                    (Some("birth"), [child, _, _]) => {
                        format!("their child, person {child}, was born.")
                    }
                    (Some("adulthood"), _) => "they reached adulthood.".to_owned(),
                    (Some("partnership"), _) if other.is_some() => {
                        format!("they formed a partnership with person {}.", other.unwrap())
                    }
                    (Some("separation"), _) if other.is_some() => {
                        format!("their partnership with person {} ended.", other.unwrap())
                    }
                    (Some("conception"), _) if other.is_some() => {
                        format!("they and person {} conceived a child.", other.unwrap())
                    }
                    (Some("pregnancy_loss"), _) => {
                        "a pregnancy involving them ended in loss.".to_owned()
                    }
                    (Some("death"), _) if !exact_death => "they died.".to_owned(),
                    _ => continue,
                };
                let when = event["at_millis"]
                    .as_u64()
                    .map_or_else(|| format!("tick {tick}"), simulated_time);
                writeln!(text, "At {when}, {sentence}\n").unwrap();
            }
            for event in incapacitations {
                let Some(time) = event["at_millis"].as_u64() else {
                    continue;
                };
                let died = event["died"].as_bool() == Some(true);
                let outcome = if died { "died" } else { "became incapacitated" };
                let result = match event["cause"].as_str() {
                    Some("natural_mortality") => format!("{outcome} of natural causes"),
                    Some(cause) => format!("{outcome} from {}", death_cause(cause).replace('_', " ")),
                    None if died && event["natural_mortality"].as_bool() == Some(true) => {
                        "died of natural causes".to_owned()
                    }
                    None => outcome.to_owned(),
                };
                writeln!(text, "At {}, they {result}.\n", simulated_time(time)).unwrap();
            }
            writeln!(text, "The recorded activity includes {} meetings, {} spoken exchanges, {} instances of recipe learning or teaching, and {} mechanical experiments involving them.\n",
                count("recorded_meetings"), count("language_events"), count("recipe_learning"), count("mechanical_experiments")).unwrap();
            for exchange in report["language_events"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|exchange| exchange["listener"].as_u64() == Some(person))
            {
                let order = match exchange["clause"]["adopted_order"].as_str() {
                    Some("holder_first") => "before the object",
                    Some("object_first") => "after the object",
                    _ => continue,
                };
                if let Some(speaker) = exchange["speaker"].as_u64() {
                    writeln!(text, "After hearing Person {speaker} demonstrate what they carried, they adopted a way of speaking that names the holder {order}.\n").unwrap();
                }
            }
            for quote in report["stocking_citations"].as_array().into_iter().flatten().take(5) {
                let (Some(reporter), Some(listener), Some(target), Some(store), Some(support)) = (
                    quote["speaker"].as_u64(),
                    quote["listener"].as_u64(),
                    quote["interpreted"]["attributed_to"].as_u64(),
                    quote["interpreted"]["store"].as_u64(),
                    quote["interpreted"]["support"].as_bool(),
                ) else { continue };
                let reading = if support { "supported" } else { "opposed" };
                let when = quote["tick"].as_u64().map(simulated_time).unwrap_or_else(|| "an unknown time".into());
                writeln!(text, "At {when}, Person {listener} understood Person {reporter} to say that Person {target} {reading} supplying store {store}.\n").unwrap();
            }
            for experiment in report["mechanical_experiments"]
                .as_array()
                .into_iter()
                .flatten()
                .take(5)
            {
                let Some(outcome) = experiment["outcome"].as_str() else {
                    continue;
                };
                if let Some(time) = experiment["at_millis"].as_u64() {
                    writeln!(text, "At {}, a mechanical experiment involving them recorded the outcome `{outcome}`.\n", simulated_time(time)).unwrap();
                } else if let Some(tick) = experiment["tick"].as_u64() {
                    writeln!(text, "At tick {tick}, a mechanical experiment involving them recorded the outcome `{outcome}`.\n").unwrap();
                }
            }
            chronicle::write_person(&mut text, &report["chronicle"], simulated_time);
        }
        Focus::Animal(animal) => {
            writeln!(text, "# Animal {animal}\n").unwrap();
            observed_life(&mut text, report);
            for event in report["recorded_population_events"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if event["kind"] == "animal_birth"
                    && let Some(at) = event["at_millis"].as_u64()
                {
                    writeln!(text, "They were born at {}.\n", simulated_time(at)).unwrap();
                } else if let (Some(at), Some(cause)) =
                    (event["at_millis"].as_u64(), event["cause"].as_str())
                {
                    writeln!(
                        text,
                        "At {}, they died from {}.\n",
                        simulated_time(at),
                        death_cause(cause)
                    )
                    .unwrap();
                } else if let (Some(tick), Some(cause)) =
                    (event["tick"].as_u64(), event["cause"].as_str())
                {
                    writeln!(
                        text,
                        "At tick {tick}, they died from {}.\n",
                        death_cause(cause)
                    )
                    .unwrap();
                }
            }
            let state = &report["last_recorded_animal_state"];
            if let Some(species) = state["species"].as_u64() {
                writeln!(
                    text,
                    "The last recorded state assigns them to species {species}.\n"
                )
                .unwrap();
            }
            if let Some(parents) = state["parents"]
                .as_array()
                .filter(|parents| parents.len() == 2)
            {
                writeln!(
                    text,
                    "Their recorded parents are animals {} and {}.\n",
                    parents[0], parents[1]
                )
                .unwrap();
            }
        }
    }
    if matches!(focus, Focus::Summary) {
        chronicle::write_world(&mut text, &report["chronicle"]);
    }
    if let (Some(first), Some(last)) = (scope["first_year"].as_u64(), scope["last_year"].as_u64()) {
        writeln!(
            text,
            "This account covers recorded years {first} through {last}."
        )
        .unwrap();
    }
    text
}

fn death_cause(cause: &str) -> &str {
    match cause {
        "old_age" => "old age",
        "hunted" => "hunting",
        "natural_mortality" => "natural causes",
        other => other,
    }
}

fn simulated_time(time: u64) -> String {
    let day = time / 86_400_000;
    let hour = time / 3_600_000 % 24;
    let minute = time / 60_000 % 60;
    let second = time / 1000 % 60;
    let millis = time % 1000;
    format!("{hour:02}:{minute:02}:{second:02}.{millis:03} on simulated day {day}")
}

fn observed_life(text: &mut String, report: &Value) {
    use std::fmt::Write;
    if let Some(first) = report["first_observed_year"].as_u64() {
        writeln!(text, "They first appear in the year {first} snapshot.\n").unwrap();
    }
    if let Some(last) = report["last_year_alive"].as_u64() {
        writeln!(
            text,
            "The last snapshot that records them alive is from year {last}.\n"
        )
        .unwrap();
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next().ok_or(
        "usage: inspect_history (summary FILE | person FILE ID | animal FILE ID) [--continue FILE]... [--narrative] [--through-year YEAR]\n       inspect_history checkpoint FILE YEAR",
    )?;
    let path = args.next().ok_or("missing history file")?;
    if command == "checkpoint" {
        let year = args
            .next()
            .and_then(|year| year.to_str()?.parse().ok())
            .ok_or("invalid or missing checkpoint year")?;
        if args.next().is_some() {
            return Err("unexpected checkpoint argument".into());
        }
        let snapshot = archive_input::checkpoint(Path::new(&path), year)?;
        println!("{}", snapshot.get());
        return Ok(());
    }
    let focus = match command.to_str() {
        Some("summary") => Focus::Summary,
        Some("person") => Focus::Person(
            args.next()
                .ok_or("missing person id")?
                .to_string_lossy()
                .parse::<u64>()
                .map_err(|e| e.to_string())?,
        ),
        Some("animal") => Focus::Animal(
            args.next()
                .ok_or("missing animal id")?
                .to_string_lossy()
                .parse::<u64>()
                .map_err(|e| e.to_string())?,
        ),
        _ => return Err("unknown history inspection command".into()),
    };
    let mut narrative_requested = false;
    let mut through_year = None;
    let mut continued = Vec::new();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--narrative") if !narrative_requested => narrative_requested = true,
            Some("--continue") => {
                continued.push(args.next().ok_or("missing continuation archive")?.into());
            }
            Some("--through-year") if through_year.is_none() => {
                through_year = Some(
                    args.next()
                        .and_then(|year| year.to_str()?.parse().ok())
                        .ok_or("invalid or missing history year")?,
                );
            }
            _ => return Err("unexpected argument".into()),
        }
    }
    let output = inspect_chained(Path::new(&path), &continued, focus, through_year)?;
    if narrative_requested {
        print!("{}", narrative(&output, focus));
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&output).map_err(|e| e.to_string())?
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn extracts_exact_annual_snapshot_before_an_incomplete_tail() {
        let path = std::env::temp_dir().join(format!(
            "legacy-recovered-checkpoint-{}.ndjson.gz",
            std::process::id()
        ));
        let mut first = flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        writeln!(first, "{}", r#"{"kind":"metadata"}"#).unwrap();
        writeln!(first, "{}", r#"{"kind":"observation_batch","year":1}"#).unwrap();
        let exact_snapshot = r#"{"core":{"elapsed":340282366920938463463374607431768211455}}"#;
        writeln!(
            first,
            r#"{{"kind":"year","year":1,"snapshot":{exact_snapshot}}}"#
        )
        .unwrap();
        let mut tail = flate2::write::GzEncoder::new(
            first.finish().unwrap(),
            flate2::Compression::fast(),
        );
        tail.write_all(br#"{"kind":"year","year":2,"snapshot":{"#)
            .unwrap();
        drop(tail.finish().unwrap());

        let recovered = archive_input::checkpoint(&path, 1).unwrap();
        assert_eq!(recovered.get(), exact_snapshot);
        assert!(archive_input::checkpoint(&path, 2).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn follows_a_verified_checkpoint_across_archives() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "legacy-resumed-inspector-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&directory).unwrap();
        let first = directory.join("original.ndjson");
        let next = directory.join("resumed.ndjson");
        let make_metadata = |start, years, source| json!({
            "kind": "metadata", "start_year": start, "years_requested": years,
            "calendar": "365-day years", "seed": 23, "year_millis": 31_536_000_000u64,
            "source_kind": source,
        });
        let world = |health| json!({"core":{"people":[{"id":1,"health":health}]}});
        let meeting = |year| json!({
            "kind": "observation_batch", "year": year,
            "observations": [{"kind":"meetings","events":[{"a":1,"b":2,"tick":year}]}],
        });
        let checkpoint = |kind, year, snapshot| json!({
            "kind":kind, "year":year, "at_millis":year * 31_536_000_000u64, "snapshot":snapshot,
        });
        let write_rows = |path: &Path, rows: &[Value]| {
            let mut file = File::create(path).unwrap();
            for row in rows {
                writeln!(file, "{row}").unwrap();
            }
            file
        };
        let mut opening = write_rows(&first, &[
            make_metadata(0, 6, "scenario"),
            checkpoint("initial", 0, world(100)),
            meeting(1),
            checkpoint("year", 1, world(90)),
        ]);
        writeln!(opening, "partially written next year").unwrap();
        drop(opening);

        let good_rows = [
            make_metadata(1, 1, "checkpoint"),
            checkpoint("initial", 1, world(90)),
            meeting(2),
            checkpoint("year", 2, world(60)),
            json!({"kind":"complete","years":1,"last_year":2}),
        ];
        drop(write_rows(&next, &good_rows));
        let summary =
            inspect_chained(&first, std::slice::from_ref(&next), Focus::Summary, None).unwrap();
        assert_eq!(summary["scope"]["complete"], true);
        assert_eq!(summary["scope"]["first_year"], 0);
        assert_eq!(summary["scope"]["last_year"], 2);
        assert_eq!(summary["scope"]["annual_records"], 2);
        assert_eq!(
            summary["scope"]["metadata"]["segments"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(summary["recorded_meetings"], 2);

        let mut wrong_rows = good_rows;
        wrong_rows[1] = checkpoint("initial", 1, world(91));
        drop(write_rows(&next, &wrong_rows));
        let error = inspect_chained(&first, std::slice::from_ref(&next), Focus::Summary, None)
            .unwrap_err();
        assert!(error.contains("diverges from the saved state at year 1"));
        fs::remove_file(first).unwrap();
        fs::remove_file(next).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn streams_population_and_individual_history_without_inventing_status() {
        let token = format!(
            "legacy-inspect-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let path = std::env::temp_dir().join(format!("{token}.ndjson"));
        let mut file = File::create(&path).unwrap();
        let genome = json!({"sex":"Female","alleles":[[100,200],[200,400],[300,500],[400,600]]});
        let snapshot = |alive: bool| json!({"core":{"people":[{"id":1,"health":if alive {100} else {0}}]},"family":{"members":[{"id":1,"alive":alive,"genome":genome}],"events":if alive {vec![json!({"kind":"partnership","people":[1,2],"tick":1})]} else {vec![]},"totals":{"births":0,"deaths":if alive {0} else {1}}},"fauna":{"species":[{"id":1,"name":"grazer"}],"animals":[{"id":1,"species":1,"health":if alive {100} else {0},"genome":genome}]}});
        for mut row in [
            json!({"kind":"metadata","calendar":"annual","seed":1,"limitations":["animal parentage is not recorded by the current fauna owner"]}),
            json!({"kind":"initial","year":0,"snapshot":snapshot(true)}),
            json!({"kind":"observation_batch","year":1,"observations":[{"kind":"mechanical_experiments","events":[{"actor":1,"outcome":"stalled","tick":1}]}]}),
            json!({"kind":"year","year":1,"snapshot":snapshot(true),"observations":[{"kind":"meetings","events":[{"a":1,"b":2,"tick":1}]},{"kind":"opinion_changes","events":[{"observer":1,"target":2,"tick":1,"before":0,"after":1}]},{"kind":"language_events","events":[{"speaker":1,"listener":2,"tick":1,"sounds":[0]}]},{"kind":"signal_events","events":[{"actor":2,"observer":1,"tick":1,"form":1,"noticed":true,"interpreted":2}]},{"kind":"signal_learning","events":[{"actor":2,"observer":1,"tick":1,"form":1,"good":4,"meaning":2}]},{"kind":"personal_choices","events":[{"actor":1,"outcome":"accepted","tick":1}]},{"kind":"mechanical_experiments","events":[{"actor":1,"outcome":"moved","tick":1}]},{"kind":"animal_population","tick":1,"appeared":[{"id":1,"parents":[2,3]}],"inactive":[]}]}),
            json!({"kind":"year","year":2,"snapshot":snapshot(false),"observations":[
            {"kind":"incapacitations","at_millis":40_000_000_000u64,"people":[
                {"person":1,"died":true,"natural_mortality":false,"cause":"starvation"},
                {"person":2,"died":false,"natural_mortality":false}
                ]},{"kind":"animal_deaths","events":[{"animal":1,"tick":2,"cause":"starvation"}]}]}),
            json!({"kind":"complete","years":2}),
        ] {
            if row["kind"] == "initial" {
                row["snapshot"]["core"]["people"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"id":2,"health":0}));
            }
            if row["kind"] == "year" && row["year"] == 1 {
                row["snapshot"]["family"]["totals"]["conceptions"] = json!(2);
                row["snapshot"]["family"]["totals"]["pregnancy_losses"] = json!(0);
                row["snapshot"]["social"]["language"] = json!({
                    "rules":{"sounds":["k","u"]},
                    "minds":[{"person":1,"words":[{"meaning":{"kind":"person","id":1},"sounds":[0,1]}]},
                        {"person":2,"words":[{"meaning":{"kind":"person","id":1},"sounds":[1]}]}]
                });
                row["observations"].as_array_mut().unwrap().push(json!({
                    "kind":"recipe_learning", "events":[{"teacher":1,"student":2,"recipe":3,"tick":1}]
                }));
                row["observations"].as_array_mut().unwrap().push(json!({
                    "kind":"personal_strikes",
                    "events":[{"actor":1,"target":2,"force":8,"defended":2,"harm":6},
                        {"actor":3,"target":2,"force":5,"defended":2,"harm":3}],
                    "harm":[{"target":2,"before":10,"after":1}]
                }));
            }
            writeln!(file, "{}", row).unwrap();
        }
        drop(file);
        let summary = inspect(&path, Focus::Summary, None).unwrap();
        let prefix = inspect(&path, Focus::Summary, Some(1)).unwrap();
        assert_eq!(prefix["scope"]["last_year"], 1);
        assert_eq!(prefix["scope"]["annual_records"], 1);
        assert_eq!(prefix["scope"]["complete"], false);
        assert!(inspect(&path, Focus::Summary, Some(3)).is_err());
        assert_eq!(summary["scope"]["complete"], true);
        assert_eq!(
            summary["scope"]["metadata_corrections"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(summary["first_zero_people"], 2);
        assert_eq!(summary["first_zero_animals"], 2);
        assert_eq!(summary["animal_species_history"][0]["first_zero"], 2);
        assert_eq!(
            summary["animal_species_history"][0]["recorded_deaths"]["starvation"],
            1
        );
        assert_eq!(summary["recorded_meetings"], 1);
        assert_eq!(summary["genome_samples"][0]["human_locus_means"][0], 150.0);
        assert_eq!(
            summary["genome_samples"][0]["animal_species"][0]["name"],
            "grazer"
        );
        assert_eq!(
            summary["genome_samples"][0]["animal_species"][0]["locus_means"][1],
            300.0
        );
        assert_eq!(
            animal_species_samples(&[], &[json!({"id": 1, "name": "grazer"})])[0]["living"],
            0
        );
        let person = inspect(&path, Focus::Person(1), None).unwrap();
        let life = narrative(&person, Focus::Person(1));
        assert!(life.contains("Year 1. **k.u** (1 living holder)."));
        assert_eq!(person["spoken_name_samples"][0]["forms"].as_array().unwrap().len(), 1);
        assert!(life.contains("formed a partnership with person 2"));
        assert!(life.contains("died from starvation"));
        assert!(life.contains("recorded the outcome `moved`"));
        assert!(!life.contains("became incapacitated"));
        let overview = narrative(&summary, Focus::Summary);
        assert!(narrative(&prefix, Focus::Summary).contains("2 conceptions and 0 pregnancy losses"));
        assert!(overview.contains("Year 2 is the first snapshot with nobody still alive"));
        assert!(overview.contains("grazer peaked at 1 in year 0"));
        assert!(overview.contains("1 from starvation"));
        assert!(overview.contains("Recorded human deaths include 1 from starvation"));
        assert_eq!(person["first_observed_year"], 0);
        assert_eq!(person["last_year_alive"], 1);
        assert_eq!(person["recorded_meetings"].as_array().unwrap().len(), 1);
        assert_eq!(person["family_events"].as_array().unwrap().len(), 1);
        assert_eq!(
            person["incapacitations"],
            json!([
                {"at_millis":40_000_000_000u64,"died":true,"natural_mortality":false,"cause":"starvation"}
            ])
        );
        assert_eq!(person["opinion_changes"].as_array().unwrap().len(), 1);
        assert_eq!(person["language_events"].as_array().unwrap().len(), 1);
        assert_eq!(person["signal_events"].as_array().unwrap().len(), 1);
        assert_eq!(person["signal_learning"].as_array().unwrap().len(), 1);
        assert_eq!(person["recipe_learning"].as_array().unwrap().len(), 1);
        assert_eq!(person["personal_choices"].as_array().unwrap().len(), 1);
        assert_eq!(person["personal_strikes"][0]["year"], 1);
        assert_eq!(
            person["personal_strikes"][0]["events"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(
            person["personal_strikes"][0]["harm"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let target = inspect(&path, Focus::Person(2), None).unwrap();
        assert_eq!(
            target["personal_strikes"][0]["events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(target["personal_strikes"][0]["harm"][0]["after"], 1);
        assert_eq!(
            person["mechanical_experiments"].as_array().unwrap().len(),
            2
        );
        let animal = inspect(&path, Focus::Animal(1), None).unwrap();
        assert!(
            narrative(&animal, Focus::Animal(1)).contains("At tick 2, they died from starvation")
        );
        assert_eq!(animal["last_year_alive"], 1);
        assert_eq!(
            animal["recorded_population_events"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let compressed = path.with_extension("ndjson.gz");
        let mut output = File::create(&compressed).unwrap();
        for row in BufReader::new(File::open(&path).unwrap()).lines() {
            let mut member = flate2::write::GzEncoder::new(&mut output, flate2::Compression::fast());
            writeln!(member, "{}", row.unwrap()).unwrap();
            member.finish().unwrap();
        }
        let mut decoded = inspect(&compressed, Focus::Summary, None).unwrap();
        decoded["scope"]["source"] = summary["scope"]["source"].clone();
        assert_eq!(decoded, summary);
        output.write_all(&[0x1f, 0x8b, 8]).unwrap();
        output.flush().unwrap();
        let mut compressed_prefix = inspect(&compressed, Focus::Summary, Some(1)).unwrap();
        compressed_prefix["scope"]["source"] = prefix["scope"]["source"].clone();
        assert_eq!(compressed_prefix, prefix);
        drop(output);
        fs::remove_file(compressed).unwrap();
        fs::remove_file(path).unwrap();
    }
}
