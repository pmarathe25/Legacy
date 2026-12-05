//! Attribute a site's construction, upkeep, and end to recorded physical actions.
use serde::Serialize;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Infrastructure(BTreeMap<u64, Site>);

#[derive(Default, Serialize)]
struct Site {
    built: Option<ActorYear>,
    repaired_by: BTreeMap<u64, u64>,
    first_repair: Option<u64>,
    last_repair: Option<u64>,
    end: Option<SiteEnd>,
    recovered_units: u64,
}

#[derive(Serialize)]
struct ActorYear {
    person: u64,
    year: u64,
}

#[derive(Serialize)]
struct SiteEnd {
    kind: &'static str,
    activity: ActorYear,
}

impl Infrastructure {
    pub(super) fn observe(&mut self, kind: &str, row: &Value, year: u64) {
        let actor = if kind == "collapse" {
            "actor"
        } else {
            "person"
        };
        let Some(person) = row[actor].as_u64().filter(|&id| id > 0) else {
            return;
        };
        let Some(id) = row["site"].as_u64().filter(|&id| id > 0) else {
            return;
        };
        let accepted = match kind {
            "construction" => true,
            "site_repairs" => row["repaired"].as_bool() == Some(true),
            "demolition" => row["destroyed"].as_bool() == Some(true),
            "collapse" => row["collapsed"].as_bool() == Some(true),
            "salvage" => row["recovered"].as_bool() == Some(true),
            _ => false,
        };
        if !accepted {
            return;
        }
        let site = self.0.entry(id).or_default();
        match kind {
            "construction" => {
                site.built.get_or_insert(ActorYear { person, year });
            }
            "site_repairs" => {
                let count = site.repaired_by.entry(person).or_default();
                *count = count.saturating_add(1);
                site.first_repair.get_or_insert(year);
                site.last_repair = Some(year);
            }
            "demolition" | "collapse" => {
                site.end.get_or_insert(SiteEnd {
                    kind: if kind == "collapse" {
                        "collapse"
                    } else {
                        "demolition"
                    },
                    activity: ActorYear { person, year },
                });
            }
            "salvage" => {
                if let Some(quantity) = row["quantity"].as_u64() {
                    site.recovered_units = site.recovered_units.saturating_add(quantity);
                }
            }
            _ => {}
        }
    }

    pub(super) fn summary(&self) -> Vec<Value> {
        let mut sites: Vec<_> = self.0.iter().collect();
        sites.sort_unstable_by_key(|&(&id, site)| {
            (
                Reverse(site.repaired_by.len()),
                Reverse(site.last_repair),
                id,
            )
        });
        sites
            .into_iter()
            .take(12)
            .map(|(&id, site)| serde_json::json!({"site": id, "activity": site}))
            .collect()
    }
}

pub(super) fn write_world(text: &mut String, rows: &Value) {
    let Some(rows) = rows.as_array().filter(|rows| !rows.is_empty()) else {
        return;
    };
    text.push_str("## Construction and maintenance\n\n");
    for row in rows {
        let activity = &row["activity"];
        write!(text, "- Site {}.", row["site"]).unwrap();
        if let Some(person) = activity["built"]["person"].as_u64() {
            write!(
                text,
                " Person {person} built it in year {}.",
                activity["built"]["year"]
            )
            .unwrap();
        }
        if let Some(people) = activity["repaired_by"]
            .as_object()
            .filter(|rows| !rows.is_empty())
        {
            let mut repairs: Vec<_> = people
                .iter()
                .filter_map(|(id, count)| Some((id.parse::<u64>().ok()?, count.as_u64()?)))
                .collect();
            repairs.sort_unstable();
            let people = repairs
                .into_iter()
                .map(|(person, count)| format!("{person} ({count})"))
                .collect::<Vec<_>>()
                .join(", ");
            write!(
                text,
                " People {people} made repairs from year {} through year {}.",
                activity["first_repair"], activity["last_repair"],
            )
            .unwrap();
        }
        let end = &activity["end"];
        if let Some(person) = end["activity"]["person"].as_u64() {
            let verb = if end["kind"] == "collapse" {
                "caused it to collapse"
            } else {
                "demolished it"
            };
            write!(
                text,
                " Person {person} {verb} in year {}.",
                end["activity"]["year"]
            )
            .unwrap();
        }
        if let Some(units) = activity["recovered_units"]
            .as_u64()
            .filter(|&units| units > 0)
        {
            write!(
                text,
                " The archive records {units} units recovered from its debris."
            )
            .unwrap();
        }
        text.push('\n');
    }
    text.push('\n');
}
