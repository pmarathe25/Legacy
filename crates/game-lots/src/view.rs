//! Read-only physical quantities for compatibility with decision owners.
use game_lot_model::{Container, Footprints, Place, PlaceIndex, State};
use rayon::prelude::*;
use std::{borrow::Cow, sync::Arc};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Balance {
    pub good: u32,
    pub quantity: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerView {
    pub place: Place,
    pub capacity: u64,
    pub used: u64,
    pub goods: Vec<Balance>,
}
impl ContainerView {
    pub fn quantity(&self, good: u32) -> u64 {
        self.goods
            .binary_search_by_key(&good, |row| row.good)
            .map_or(0, |index| self.goods[index].quantity)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub boundary: u64,
    pub revision: u64,
    pub containers: Vec<ContainerView>,
    pub region_ids: Option<Arc<[u64]>>,
    pub footprints: Footprints,
}
impl View {
    /// Quantity of this good that fits in the holder's remaining physical space.
    pub fn remaining_quantity(&self, holder: &ContainerView, good: u32) -> u64 {
        self.footprints.fit(holder.capacity - holder.used, good)
    }

    pub fn regions(&self) -> Cow<'_, [u64]> {
        if let Some(regions) = &self.region_ids {
            return Cow::Borrowed(regions);
        }
        let mut regions = Vec::new();
        for row in &self.containers {
            if let Place::Stock { region, .. } = row.place
                && regions.last() != Some(&region)
            {
                regions.push(region);
            }
        }
        Cow::Owned(regions)
    }

    pub fn container(&self, place: Place) -> Option<&ContainerView> {
        self.containers
            .binary_search_by_key(&place, |row| row.place)
            .ok()
            .map(|index| &self.containers[index])
    }
}
pub fn prepare(state: &State, boundary: u64, instant: u64) -> Result<View, String> {
    prepare_rows(state, boundary, instant, &state.containers)
}
/// A view containing only regional stock, with the same expiry boundary.
pub fn prepare_stocks(state: &State, boundary: u64, instant: u64) -> Result<View, String> {
    let start = state
        .containers
        .partition_point(|row| row.place < (Place::Stock { region: 0, good: 0 }));
    let end = state
        .containers
        .partition_point(|row| row.place < Place::Person(0));
    prepare_rows(state, boundary, instant, &state.containers[start..end])
}
impl super::Store {
    /// Read only the named personal custody and the world's maximum carrying capacity.
    pub fn personal_view(
        &self,
        boundary: u64,
        people: &[u64],
    ) -> Result<(View, Option<u64>), String> {
        prepare_people(
            &self.state,
            boundary,
            self.state.expiry_millis.unwrap_or(boundary),
            people,
        )
    }
}

/// Project only the sorted people participating in a decision. Carrying
/// capacity summarizes every personal holder for aggregate compatibility.
fn prepare_people(
    state: &State,
    boundary: u64,
    instant: u64,
    people: &[u64],
) -> Result<(View, Option<u64>), String> {
    validate_boundary(state, boundary)?;
    if people.par_windows(2).any(|rows| rows[0] >= rows[1]) {
        return Err("physical view needs ordered people".into());
    }
    let start = state
        .containers
        .partition_point(|row| row.place < Place::Person(0));
    let end = state
        .containers
        .partition_point(|row| row.place < Place::Site(0));
    let holders = &state.containers[start..end];
    let index = PlaceIndex::new(holders, |container| container.place);
    let (containers, capacity) = rayon::join(
        || {
            people
                .par_iter()
                .filter_map(|&person| {
                    let container = &holders[index.locate(Place::Person(person))?];
                    Some(project(container, &state.footprints, instant))
                })
                .collect()
        },
        || holders.par_iter().map(|container| container.capacity).max(),
    );
    Ok((view(state, boundary, containers), capacity))
}

fn validate_boundary(state: &State, boundary: u64) -> Result<(), String> {
    if boundary != state.tick && state.tick.checked_add(1) != Some(boundary) {
        return Err("invalid physical view boundary".into());
    }
    Ok(())
}

fn prepare_rows(
    state: &State,
    boundary: u64,
    instant: u64,
    rows: &[Container],
) -> Result<View, String> {
    validate_boundary(state, boundary)?;
    let containers = rows
        .par_iter()
        .map(|container| project(container, &state.footprints, instant))
        .collect();
    Ok(view(state, boundary, containers))
}

fn view(state: &State, boundary: u64, containers: Vec<ContainerView>) -> View {
    View {
        region_ids: None,
        footprints: state.footprints.clone(),
        boundary,
        revision: state.revision,
        containers,
    }
}

fn project(container: &Container, footprints: &Footprints, instant: u64) -> ContainerView {
    if container.lots.len() >= 2048 {
        let goods: Vec<_> = container
            .lots
            .par_chunk_by(|a, b| a.good == b.good)
            .filter_map(|group| {
                let quantity = group
                    .par_iter()
                    .filter(|lot| lot.expires_at.is_none_or(|at| at > instant))
                    .map(|lot| lot.quantity)
                    .sum();
                (quantity > 0).then_some(Balance {
                    good: group[0].good,
                    quantity,
                })
            })
            .collect();
        let used = goods
            .iter()
            .map(|row| footprints.admitted(row.good, row.quantity))
            .sum();
        return ContainerView {
            place: container.place,
            capacity: container.capacity,
            used,
            goods,
        };
    }
    // Containers are already independent parallel work units and their
    // cohorts are ordered by good. A local scan avoids scheduling and
    // allocating a separate parallel task for each tiny inventory.
    let mut goods: Vec<Balance> = Vec::new();
    let mut used = 0;
    for lot in &container.lots {
        if lot.expires_at.is_some_and(|at| at <= instant) {
            continue;
        }
        used += footprints.admitted(lot.good, lot.quantity);
        match goods.last_mut() {
            Some(last) if last.good == lot.good => last.quantity += lot.quantity,
            _ => goods.push(Balance {
                good: lot.good,
                quantity: lot.quantity,
            }),
        }
    }
    ContainerView {
        place: container.place,
        capacity: container.capacity,
        used,
        goods,
    }
}
