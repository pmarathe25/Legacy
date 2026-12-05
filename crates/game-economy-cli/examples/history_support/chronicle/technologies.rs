//! Trace the recorded use of an identified physical apparatus.
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Technologies(BTreeMap<u64, ApparatusHistory>);

#[derive(Default)]
struct ApparatusHistory {
    assembly: Option<AssemblyHistory>,
    disassembly: Option<DisassemblyHistory>,
    users: BTreeSet<u64>,
    first_test: Option<u64>,
    last_test: Option<u64>,
    trials: u64,
    transfers: u64,
    processed_batches: u64,
    largest_moved_load: Option<u64>,
}

struct AssemblyHistory {
    person: u64,
    year: u64,
    copied_from: Option<u64>,
}

struct DisassemblyHistory {
    person: u64,
    year: u64,
    reusable_parts: Vec<u64>,
    broken_parts: Vec<u64>,
}

impl Technologies {
    pub(super) fn observe(&mut self, kind: &str, row: &Value, year: u64) {
        if kind == "mechanical_assemblies" {
            if row["accepted"].as_bool() == Some(true)
                && let (Some(assembly), Some(actor)) =
                    (row["apparatus"].as_u64(), row["actor"].as_u64())
            {
                self.0
                    .entry(assembly)
                    .or_default()
                    .assembly
                    .get_or_insert(AssemblyHistory {
                        person: actor,
                        year,
                        copied_from: row["copied_from"].as_u64(),
                    });
            }
            return;
        }
        if kind == "mechanical_disassemblies" {
            if row["accepted"].as_bool() == Some(true)
                && let (Some(apparatus), Some(person)) = (row["apparatus"].as_u64(), row["actor"].as_u64())
            {
                let parts = |field: &str| row[field].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                self.0.entry(apparatus).or_default().disassembly.get_or_insert(DisassemblyHistory {
                    person,
                    year,
                    reusable_parts: parts("reusable_parts"),
                    broken_parts: parts("broken_parts"),
                });
            }
            return;
        }
        let measurement = if kind == "mechanical_loads" {
            &row["observation"]
        } else {
            row
        };
        let outcome = measurement["outcome"].as_str();
        if !matches!(outcome, Some("moved" | "stalled" | "broken")) {
            return;
        }
        let (Some(apparatus), Some(actor)) = (
            measurement["apparatus"].as_u64(),
            measurement["actor"].as_u64(),
        ) else {
            return;
        };
        let history = self.0.entry(apparatus).or_default();
        history.first_test.get_or_insert(year);
        history.last_test = Some(year);
        history.users.insert(actor);
        history.trials = history.trials.saturating_add(1);
        if outcome == Some("moved") {
            history.largest_moved_load = history
                .largest_moved_load
                .max(measurement["load_force"].as_u64());
        }
        if kind == "mechanical_loads" && row["outcome"].as_str() == Some("moved") {
            history.transfers = history.transfers.saturating_add(1);
        }
        if kind == "mechanical_loads" && row["outcome"].as_str() == Some("processed") {
            history.processed_batches = history.processed_batches.saturating_add(1);
        }
    }

    pub(super) fn summary(&self) -> Vec<Value> {
        let peers = |history: &ApparatusHistory| {
            let author_used = history
                .assembly
                .as_ref()
                .is_some_and(|assembly| history.users.contains(&assembly.person));
            history.users.len() - usize::from(author_used)
        };
        let mut rows: Vec<_> = self.0.iter().collect();
        rows.sort_unstable_by_key(|&(&id, history)| {
            (
                Reverse(peers(history)),
                Reverse(history.transfers),
                Reverse(history.processed_batches),
                Reverse(history.trials),
                id,
            )
        });
        rows.into_iter()
            .take(10)
            .map(|(&id, history)| {
                let assembly = history.assembly.as_ref().map(|assembly| {
                    json!({
                        "person": assembly.person,
                        "year": assembly.year,
                        "copied_from": assembly.copied_from,
                    })
                });
                let mut summary = json!({
                    "apparatus": id, "assembly": assembly, "experimenters": history.users,
                    "first_test_year": history.first_test, "last_test_year": history.last_test,
                    "trials": history.trials, "actual_transfers": history.transfers,
                    "processed_batches": history.processed_batches,
                    "largest_moved_load_force": history.largest_moved_load,
                });
                if let Some(disassembly) = &history.disassembly {
                    summary["disassembly"] = json!({
                        "person": disassembly.person,
                        "year": disassembly.year,
                        "reusable_parts": disassembly.reusable_parts,
                        "broken_parts": disassembly.broken_parts,
                    });
                }
                summary
            })
            .collect()
    }
}

pub(super) fn write_world(text: &mut String, rows: &Value) {
    let Some(rows) = rows.as_array().filter(|rows| !rows.is_empty()) else {
        return;
    };
    text.push_str("## Mechanical apparatus histories\n\n");
    for row in rows {
        write!(text, "- Apparatus {}", row["apparatus"]).unwrap();
        if let Some(person) = row["assembly"]["person"].as_u64() {
            write!(
                text,
                " was assembled by person {person} in year {}",
                row["assembly"]["year"]
            )
            .unwrap();
            if let Some(source) = row["assembly"]["copied_from"].as_u64() {
                write!(text, " as a copy of apparatus {source}").unwrap();
            }
        } else {
            text.push_str(" appears in recorded trials");
        }
        text.push('.');
        if row["first_test_year"].is_number() {
            let people = row["experimenters"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .map(|person| person.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            write!(
                text,
                " People {people} made {} recorded trials from year {} through year {}.",
                row["trials"], row["first_test_year"], row["last_test_year"]
            )
            .unwrap();
        }
        if row["largest_moved_load_force"].is_number() {
            write!(
                text,
                " The greatest recorded load force it moved was {}.",
                row["largest_moved_load_force"]
            )
            .unwrap();
        }
        if let Some(count) = row["actual_transfers"].as_u64().filter(|&count| count > 0) {
            let noun = if count == 1 { "transfer" } else { "transfers" };
            write!(
                text,
                " The archive records {count} successful {noun} of physical goods using it."
            )
            .unwrap();
        }
        if let Some(count) = row["processed_batches"].as_u64().filter(|&count| count > 0) {
            let noun = if count == 1 { "batch" } else { "batches" };
            write!(text, " People used it to process {count} {noun} of material.").unwrap();
        }
        if let Some(person) = row["disassembly"]["person"].as_u64() {
            let disassembly = &row["disassembly"];
            let sound = disassembly["reusable_parts"].as_array().map_or(0, Vec::len);
            let broken = disassembly["broken_parts"].as_array().map_or(0, Vec::len);
            let noun = |count| if count == 1 { "part" } else { "parts" };
            write!(text, " Person {person} disassembled it in year {}, leaving {sound} reusable {} and {broken} broken {}.", disassembly["year"], noun(sound), noun(broken)).unwrap();
        }
        text.push('\n');
    }
    text.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_outside_experiments_from_successful_physical_transfers() {
        let mut technology = Technologies::default();
        technology.observe(
            "mechanical_assemblies",
            &json!({"accepted":true,"actor":1,"apparatus":7,"copied_from":6}),
            2,
        );
        technology.observe(
            "mechanical_experiments",
            &json!({
                "actor":1,"apparatus":7,"outcome":"moved","load_force":8
            }),
            2,
        );
        technology.observe(
            "mechanical_experiments",
            &json!({
                "actor":2,"apparatus":7,"outcome":"contended","load_force":80
            }),
            3,
        );
        technology.observe(
            "mechanical_loads",
            &json!({
                "outcome":"insufficient_travel",
                "observation":{"actor":3,"apparatus":7,"outcome":"moved","load_force":6}
            }),
            3,
        );
        technology.observe(
            "mechanical_loads",
            &json!({
                "outcome":"moved",
                "observation":{"actor":4,"apparatus":7,"outcome":"moved","load_force":5}
            }),
            4,
        );
        let summary = technology.summary();
        assert_eq!(
            summary,
            [json!({
                "apparatus":7,"assembly":{"person":1,"year":2,"copied_from":6},"experimenters":[1,3,4],
                "first_test_year":2,"last_test_year":4,"trials":3,"actual_transfers":1,
                "processed_batches":0,
                "largest_moved_load_force":8,
            })]
        );
        let mut narrative = String::new();
        write_world(&mut narrative, &json!(summary));
        assert!(narrative.contains("Apparatus 7 was assembled by person 1 in year 2 as a copy of apparatus 6."));
        assert!(narrative.contains("People 1, 3, 4 made 3 recorded trials"));
        assert!(narrative.contains("1 successful transfer of physical goods"));
        technology.observe(
            "mechanical_disassemblies",
            &json!({"accepted":true,"actor":4,"apparatus":7,"reusable_parts":[63,64],"broken_parts":[62]}),
            5,
        );
        let summary = technology.summary();
        assert_eq!(summary[0]["disassembly"]["reusable_parts"], json!([63,64]));
        let mut narrative = String::new();
        write_world(&mut narrative, &json!(summary));
        assert!(narrative.contains("Person 4 disassembled it in year 5, leaving 2 reusable parts and 1 broken part."));
    }
}
