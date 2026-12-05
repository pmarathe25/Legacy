//! Rebuild a known arrangement with different identified physical parts.
use crate::{Apparatus, Part};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_REPLICATION_PARTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replica {
    pub source: u64,
    /// Replacement item for each source part, in ascending source-part ID order.
    pub replacements: Vec<u64>,
}

impl Replica {
    pub fn rebuild(&self, source: &Apparatus, id: u64) -> Option<Apparatus> {
        if source.id != self.source
            || id == source.id
            || source.parts.len() != self.replacements.len()
            || source.parts.is_empty()
            || source.parts.len() > MAX_REPLICATION_PARTS
            || self
                .replacements
                .iter()
                .enumerate()
                .any(|(index, item)| *item == 0 || self.replacements[..index].contains(item))
        {
            return None;
        }
        let mut parts = Vec::with_capacity(source.parts.len());
        for (part, &item) in source.parts.iter().zip(&self.replacements) {
            let parent = match part.parent {
                Some(parent) => {
                    let index = source
                        .parts
                        .binary_search_by_key(&parent, |row| row.id)
                        .ok()?;
                    Some(self.replacements[index])
                }
                None => None,
            };
            parts.push(Part {
                id: item,
                component: part.component,
                parent,
                share_per_mille: part.share_per_mille,
                adjustment: part.adjustment,
                broken: false,
            });
        }
        parts.sort_unstable_by_key(|row| row.id);
        Some(Apparatus {
            id,
            parts: Arc::new(parts),
        })
    }
}
