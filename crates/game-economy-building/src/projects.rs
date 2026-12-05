//! Unfinished physical sites and separately chosen construction labor.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Labor {
    pub person: u64,
    pub started_at_millis: u128,
    pub finishes_at_millis: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub site: u64,
    pub region: u64,
    pub blueprint: u32,
    pub proposer: u64,
    pub remaining_millis: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub labor: Option<Labor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Proposed,
    Contributed,
    WorkStarted,
    WorkStopped,
    MaterialsMissing,
    Abandoned,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at_millis: u128,
    pub actor: u64,
    pub site: u64,
    pub blueprint: u32,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contributed: Option<u64>,
}

/// A person's current interest in this kind of unfinished work.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Initiative {
    pub person: u64,
    pub blueprint: u32,
    #[serde(default)]
    pub propose: bool,
    #[serde(default)]
    pub contribute: bool,
    #[serde(default)]
    pub labor: bool,
    #[serde(default)]
    pub min_affinity: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_hunger: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed_site: Option<u64>,
}

#[derive(Default)]
pub struct Clock {
    by_time: BTreeMap<(u128, u64), u64>,
    by_person: BTreeMap<u64, (u128, u64)>,
    local: BTreeSet<(u64, u32, u64)>,
}

impl Clock {
    pub fn compile(projects: &BTreeMap<u64, Project>, now: u128) -> Result<Self, String> {
        let mut clock = Self::default();
        for project in projects.values() {
            clock.add(project);
            if let Some(labor) = project.labor {
                if labor.started_at_millis > now || clock.site_of(labor.person).is_some() {
                    return Err("invalid active construction labor".into());
                }
                clock.insert(project.site, labor);
            }
        }
        Ok(clock)
    }

    pub fn add(&mut self, project: &Project) {
        self.local
            .insert((project.region, project.blueprint, project.site));
    }

    pub fn finish(&mut self, project: &Project) {
        self.local
            .remove(&(project.region, project.blueprint, project.site));
    }

    pub fn nearby(&self, region: u64, blueprint: u32) -> impl Iterator<Item = u64> + '_ {
        self.local
            .range((region, blueprint, 0)..=(region, blueprint, u64::MAX))
            .map(|&(_, _, site)| site)
    }

    pub fn people(&self) -> impl Iterator<Item = u64> + '_ {
        self.by_person.keys().copied()
    }

    pub fn site_of(&self, person: u64) -> Option<u64> {
        self.by_person.get(&person).map(|&(_, site)| site)
    }

    pub fn next(&self) -> Option<u128> {
        self.by_time
            .first_key_value()
            .map(|(&(finish, _), _)| finish)
    }

    pub fn due(&self, now: u128) -> impl Iterator<Item = u64> + '_ {
        self.by_time
            .range(..=(now, u64::MAX))
            .map(|(&(_, site), _)| site)
    }

    pub fn insert(&mut self, site: u64, labor: Labor) {
        let time = (labor.finishes_at_millis, site);
        let previous = self.by_person.insert(labor.person, time);
        debug_assert!(previous.is_none());
        self.by_time.insert(time, labor.person);
    }

    pub fn remove(&mut self, person: u64) {
        if let Some(time) = self.by_person.remove(&person) {
            self.by_time.remove(&time);
        }
    }
}

impl Project {
    pub fn event(&self, at_millis: u128, actor: u64, outcome: Outcome) -> Event {
        Event {
            at_millis,
            actor,
            site: self.site,
            blueprint: self.blueprint,
            outcome,
            contributed: None,
        }
    }

    pub fn begin(&mut self, actor: u64, now: u128) -> Result<Labor, &'static str> {
        if self.labor.is_some() {
            return Err("someone is already working at the project");
        }
        let finishes_at_millis = now
            .checked_add(u128::from(self.remaining_millis))
            .ok_or("construction deadline overflow")?;
        let work = Labor {
            person: actor,
            started_at_millis: now,
            finishes_at_millis,
        };
        self.labor = Some(work);
        Ok(work)
    }

    pub fn stop(&mut self, now: u128) -> Option<Labor> {
        let labor = self.labor.take()?;
        self.remaining_millis = u64::try_from(labor.finishes_at_millis.saturating_sub(now))
            .expect("remaining work fits its authored duration");
        Some(labor)
    }
}
