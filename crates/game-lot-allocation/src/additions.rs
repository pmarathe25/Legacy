//! Add empty custody to an already planned physical boundary.
use game_lot_model::{Container, State};
use rayon::prelude::*;

pub fn add(
    state: &State,
    additions: &mut Vec<Container>,
    changes: &mut [(usize, Container)],
    mut new: Vec<Container>,
) -> Result<(), String> {
    if new.is_empty() {
        return Ok(());
    }
    new.par_sort_unstable_by_key(|row| row.place);
    let prior_len = state.containers.len() + additions.len();
    if new
        .par_windows(2)
        .any(|rows| rows[0].place == rows[1].place)
        || new.par_iter().any(|row| {
            row.validate().is_err()
                || row.used != 0
                || state
                    .containers
                    .binary_search_by_key(&row.place, |row| row.place)
                    .is_ok()
                || additions
                    .binary_search_by_key(&row.place, |row| row.place)
                    .is_ok()
        })
        || changes.par_iter().any(|(index, _)| *index >= prior_len)
    {
        return Err("invalid or existing new custody".into());
    }
    // Every change retains the place at its old index. New rows shift it
    // only by the number of added places that precede it.
    changes.par_iter_mut().for_each(|(index, changed)| {
        *index += new.partition_point(|row| row.place < changed.place);
    });
    additions.extend(new);
    additions.par_sort_unstable_by_key(|row| row.place);
    Ok(())
}
