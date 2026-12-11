//! Stage and publish small encounter batches without copying unrelated minds.
use super::Language;

impl Language {
    /// Copy only the opening minds used by a small batch of encounters.
    /// Use the full opening state when this returns `None`.
    pub fn project_encounters(
        &self,
        pairs: impl ExactSizeIterator<Item = (u64, u64)>,
    ) -> Option<Self> {
        let participants = pairs.len().saturating_mul(2);
        if participants > 64 || participants.saturating_mul(8) >= self.minds.len() {
            return None;
        }
        let mut minds: Vec<_> = pairs
            .flat_map(|(a, b)| [a, b])
            .filter_map(|person| {
                let slot = self
                    .minds
                    .binary_search_by_key(&person, |mind| mind.person)
                    .ok()?;
                Some(self.minds[slot].clone())
            })
            .collect();
        minds.sort_unstable_by_key(|mind| mind.person);
        minds.dedup_by_key(|mind| mind.person);
        Some(Self {
            rules: self.rules.clone(),
            writing: self.writing.clone(),
            minds,
            events: Vec::new(),
        })
    }

    /// Publish encounters prepared from a projection of this opening state.
    /// Existing unrelated minds keep their vocabularies and preferences.
    pub fn publish_projected_encounters(&mut self, staged: Self) {
        let slots: Vec<_> = staged
            .minds
            .iter()
            .map(|mind| {
                self.minds
                    .binary_search_by_key(&mind.person, |old| old.person)
            })
            .collect();
        let end = self.minds.len();
        if slots.iter().all(|slot| slot.is_ok() || *slot == Err(end)) {
            for (slot, mind) in slots.into_iter().zip(staged.minds) {
                match slot {
                    Ok(index) => self.minds[index] = mind,
                    Err(_) => self.minds.push(mind),
                }
            }
        } else {
            // New minds for previously unknown lower IDs enter in sorted order.
            // Move the retained minds instead of cloning their nested state.
            let mut incoming = staged.minds.into_iter().peekable();
            let additional = slots.iter().filter(|slot| slot.is_err()).count();
            let mut merged = Vec::with_capacity(end + additional);
            for old in std::mem::take(&mut self.minds) {
                while let Some(mind) = incoming.next_if(|mind| mind.person < old.person) {
                    merged.push(mind);
                }
                merged.push(
                    incoming
                        .next_if(|mind| mind.person == old.person)
                        .unwrap_or(old),
                );
            }
            merged.extend(incoming);
            self.minds = merged;
        }
        self.writing = staged.writing;
        self.events = staged.events;
    }
}
