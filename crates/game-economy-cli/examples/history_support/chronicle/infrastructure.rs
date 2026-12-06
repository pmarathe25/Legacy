//! Attribute a site's construction, upkeep, and end to recorded physical actions.
use serde::Serialize;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Infrastructure {
    sites: BTreeMap<u64, Site>,
    open_proposers: BTreeMap<u64, u64>,
}

#[derive(Default, Serialize)]
struct Site {
    proposed: Option<ActorYear>,
    donated_by: BTreeMap<u64, u64>,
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
    pub(super) fn seed_projects(&mut self, state: &Value) {
        self.open_proposers.extend(
            state
                .pointer("/construction/projects")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|projects| projects.values())
                .filter_map(|project| {
                    Some((project["site"].as_u64()?, project["proposer"].as_u64()?))
                }),
        );
    }

    pub(super) fn project_contribution(&self, row: &Value) -> Option<(u64, u64)> {
        let meaningful = match row["outcome"].as_str()? {
            "contributed" => row["contributed"].as_u64()? > 0,
            "completed" => true,
            _ => false,
        };
        if meaningful {
            let proposer = self.open_proposers.get(&row["site"].as_u64()?)?;
            Some((*proposer, row["actor"].as_u64()?))
        } else {
            None
        }
    }

    pub(super) fn observe(&mut self, kind: &str, row: &Value, year: u64) {
        let actor = if matches!(kind, "collapse" | "construction_projects") {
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
            "construction_projects" => matches!(
                row["outcome"].as_str(),
                Some("proposed" | "contributed" | "completed" | "abandoned")
            ),
            "site_repairs" => row["repaired"].as_bool() == Some(true),
            "demolition" => row["destroyed"].as_bool() == Some(true),
            "collapse" => row["collapsed"].as_bool() == Some(true),
            "salvage" => row["recovered"].as_bool() == Some(true),
            _ => false,
        };
        if !accepted {
            return;
        }
        let site = self.sites.entry(id).or_default();
        match kind {
            "construction" => {
                site.built.get_or_insert(ActorYear { person, year });
            }
            "construction_projects" => match row["outcome"].as_str() {
                Some("proposed") => {
                    site.proposed.get_or_insert(ActorYear { person, year });
                    self.open_proposers.entry(id).or_insert(person);
                }
                Some("contributed") => {
                    if let Some(quantity) = row["contributed"].as_u64() {
                        let delivered = site.donated_by.entry(person).or_default();
                        *delivered = delivered.saturating_add(quantity);
                    }
                }
                Some("completed") => {
                    site.built.get_or_insert(ActorYear { person, year });
                    self.open_proposers.remove(&id);
                }
                Some("abandoned") => {
                    self.open_proposers.remove(&id);
                    site.end.get_or_insert(SiteEnd {
                        kind: "abandonment",
                        activity: ActorYear { person, year },
                    });
                }
                _ => {}
            },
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
        let mut sites: Vec<_> = self.sites.iter().collect();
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
        if let Some(person) = activity["proposed"]["person"].as_u64() {
            write!(
                text,
                " Person {person} proposed it in year {}.",
                activity["proposed"]["year"]
            )
            .unwrap();
        }
        if let Some(donations) = activity["donated_by"]
            .as_object()
            .filter(|rows| !rows.is_empty())
        {
            let participants = people_and_counts(donations);
            write!(text, " People {participants} deposited construction materials. The numbers are units contributed.").unwrap();
        }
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
            let people = people_and_counts(people);
            write!(
                text,
                " People {people} made repairs from year {} through year {}.",
                activity["first_repair"], activity["last_repair"],
            )
            .unwrap();
        }
        let end = &activity["end"];
        if let Some(person) = end["activity"]["person"].as_u64() {
            let verb = match end["kind"].as_str() {
                Some("collapse") => "caused it to collapse",
                Some("abandonment") => "cleared the unfinished site",
                _ => "demolished it",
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

fn people_and_counts(rows: &serde_json::Map<String, Value>) -> String {
    let mut counts: Vec<_> = rows
        .iter()
        .filter_map(|(id, count)| Some((id.parse::<u64>().ok()?, count.as_u64()?)))
        .collect();
    counts.sort_unstable();
    counts
        .into_iter()
        .map(|(person, count)| format!("{person} ({count})"))
        .collect::<Vec<_>>()
        .join(", ")
}
