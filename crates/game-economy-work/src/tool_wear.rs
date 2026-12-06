//! Physical, identified tools retain condition across changes of custody.
use crate::tools::Requirement;
use game_economy_person::Person;
use game_lot_runtime::Runtime;
use game_lots::{Movement, Place, Transaction, View};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub good: u32,
    pub durability: u64,
    pub wear: u64,
    pub repair_good: u32,
    pub repair_quantity: u64,
}
impl Rule {
    pub fn damage_after(&self, damage: u64, periods: u64) -> u64 {
        damage
            .saturating_add(self.wear.saturating_mul(periods))
            .min(self.durability)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub item: u64,
    pub good: u32,
    pub damage: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairChoice {
    pub person: u64,
    pub item: u64,
    pub willing: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairEvent {
    pub tick: u64,
    pub person: u64,
    pub item: u64,
    pub accepted: bool,
}
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolWear {
    /// Next candidate identity for newly produced tools; never moved backwards.
    #[serde(default = "first_item")]
    pub next_item: u64,
    pub rules: Vec<Rule>,
    pub conditions: Vec<Condition>,
    #[serde(default)]
    pub repairs: Vec<RepairChoice>,
    #[serde(default)]
    pub events: Vec<RepairEvent>,
}
fn first_item() -> u64 {
    1
}
impl Clone for ToolWear {
    fn clone(&self) -> Self {
        Self {
            next_item: self.next_item,
            rules: self.rules.par_iter().cloned().collect(),
            conditions: self.conditions.par_iter().cloned().collect(),
            repairs: self.repairs.par_iter().cloned().collect(),
            events: self.events.par_iter().cloned().collect(),
        }
    }
}
impl ToolWear {
    /// Stage identity and condition changes from a physical generation. The
    /// caller validates both drafts before committing either owner. Work wear
    /// and repair decisions are handled separately by `advance`.
    pub fn stage_identified_outputs(
        &self,
        items: &[game_lot_runtime::ProducedItem],
        next_item: u64,
        updates: &[(u64, Option<Place>)],
    ) -> Result<Self, String> {
        if next_item == 0
            || next_item < self.next_item
            || updates.first().is_some_and(|row| row.0 == 0)
            || updates.par_windows(2).any(|rows| rows[0].0 >= rows[1].0)
            || self
                .conditions
                .par_windows(2)
                .any(|rows| rows[0].item >= rows[1].item)
        {
            return Err("invalid staged tool identities".into());
        }
        let mut ids: Vec<_> = items.par_iter().map(|item| item.item).collect();
        ids.par_sort_unstable();
        if ids.par_windows(2).any(|rows| rows[0] == rows[1])
            || items.par_iter().any(|item| {
                item.item == 0
                    || item.job == 0
                    || item.item >= next_item
                    || self.rule(item.good).is_none()
                    || self
                        .conditions
                        .binary_search_by_key(&item.item, |row| row.item)
                        .is_ok()
                    || updates
                        .binary_search_by_key(&item.item, |row| row.0)
                        .ok()
                        .is_none_or(|index| updates[index].1.is_none())
            })
        {
            return Err("invalid produced tool metadata".into());
        }
        let highest = updates
            .par_iter()
            .filter_map(|(id, place)| place.map(|_| *id))
            .max();
        let next_item = if let Some(highest) = highest {
            next_item.max(highest.checked_add(1).ok_or("item identity overflow")?)
        } else {
            next_item
        };
        let mut next = self.clone();
        next.next_item = next_item;
        next.conditions = self
            .conditions
            .par_iter()
            .filter(|condition| {
                updates
                    .binary_search_by_key(&condition.item, |row| row.0)
                    .ok()
                    .is_none_or(|index| updates[index].1.is_some())
            })
            .cloned()
            .collect();
        next.repairs = self
            .repairs
            .par_iter()
            .filter(|choice| {
                next.conditions
                    .binary_search_by_key(&choice.item, |row| row.item)
                    .is_ok()
            })
            .cloned()
            .collect();
        next.conditions
            .par_extend(items.par_iter().map(|item| Condition {
                item: item.item,
                good: item.good,
                damage: 0,
            }));
        next.conditions.par_sort_unstable_by_key(|row| row.item);
        Ok(next)
    }
    pub fn validate(
        &self,
        physical: &Runtime,
        goods: &HashSet<u32>,
        people: &HashSet<u64>,
        tick: u64,
    ) -> Result<(), String> {
        if self.next_item == 0
            || self.rules.par_windows(2).any(|p| p[0].good >= p[1].good)
            || self
                .conditions
                .par_windows(2)
                .any(|p| p[0].item >= p[1].item)
            || self
                .repairs
                .par_windows(2)
                .any(|p| p[0].person >= p[1].person)
            || self.rules.par_iter().any(|r| {
                r.durability == 0
                    || r.wear == 0
                    || r.repair_quantity == 0
                    || !goods.contains(&r.good)
                    || !goods.contains(&r.repair_good)
                    || r.good == r.repair_good
            })
            || self.conditions.par_iter().any(|c| {
                self.rule(c.good).is_none_or(|r| c.damage > r.durability)
                    || physical
                        .item_place(c.item)
                        .and_then(|p| physical.custody(p))
                        .is_none_or(|holder| {
                            holder
                                .lots
                                .binary_search_by_key(&(c.good, true, 0, Some(c.item)), |lot| {
                                    (
                                        lot.good,
                                        lot.expires_at.is_none(),
                                        lot.expires_at.unwrap_or(0),
                                        lot.item,
                                    )
                                })
                                .is_err()
                        })
            })
            || self.repairs.par_iter().any(|p| {
                !people.contains(&p.person)
                    || self
                        .conditions
                        .binary_search_by_key(&p.item, |c| c.item)
                        .is_err()
            })
            || self
                .events
                .par_iter()
                .any(|e| e.tick > tick || !people.contains(&e.person))
        {
            return Err("invalid tool wear state".into());
        }
        Ok(())
    }
    pub fn condition(&self, item: u64) -> Option<&Condition> {
        self.conditions
            .binary_search_by_key(&item, |row| row.item)
            .ok()
            .map(|index| &self.conditions[index])
    }

    pub fn rule(&self, good: u32) -> Option<&Rule> {
        self.rules
            .binary_search_by_key(&good, |r| r.good)
            .ok()
            .map(|i| &self.rules[i])
    }
    /// Select actual working items in stable custody order. Unconfigured goods retain
    /// ordinary quantity semantics; configured goods require tracked identities.
    pub fn select(
        &self,
        requirements: &[Requirement],
        physical: &Runtime,
        view: &View,
        person: u64,
        recipe: u32,
    ) -> Option<Vec<u64>> {
        let first = requirements.partition_point(|r| r.recipe < recipe);
        let last = requirements.partition_point(|r| r.recipe <= recipe);
        let mut selected = Vec::new();
        for requirement in &requirements[first..last] {
            if let Some(rule) = self.rule(requirement.good) {
                let holder = physical.custody(Place::Person(person))?;
                let mut count = 0u64;
                let first = holder
                    .lots
                    .partition_point(|lot| lot.good < requirement.good);
                let last = holder
                    .lots
                    .partition_point(|lot| lot.good <= requirement.good);
                for lot in &holder.lots[first..last] {
                    if let Some(item) = lot.item
                        && self
                            .conditions
                            .binary_search_by_key(&item, |c| c.item)
                            .ok()
                            .is_some_and(|i| self.conditions[i].damage < rule.durability)
                    {
                        selected.push(item);
                        count += 1;
                        if count == requirement.quantity {
                            break;
                        }
                    }
                }
                if count < requirement.quantity {
                    return None;
                }
            } else if view
                .container(Place::Person(person))
                .is_none_or(|holder| holder.quantity(requirement.good) < requirement.quantity)
            {
                return None;
            }
        }
        Some(selected)
    }
    pub fn prepare_repairs(
        &self,
        physical: &Runtime,
        people: &[Person],
        busy: &[u64],
        paused_workers: &[u64],
        max_hunger: u32,
        base: u64,
    ) -> Result<Vec<(u64, u64, Transaction)>, String> {
        let choices: Vec<_> = self
            .repairs
            .par_iter()
            .filter_map(|choice| {
                let person = people
                    .binary_search_by_key(&choice.person, |p| p.id)
                    .ok()
                    .map(|i| &people[i])?;
                if !choice.willing
                    || person.controlled
                    || person.health == 0
                    || person.region.is_none()
                    || person.hunger > max_hunger
                    || (busy.binary_search(&choice.person).is_ok()
                        && paused_workers.binary_search(&choice.person).is_err())
                    || physical.item_place(choice.item) != Some(Place::Person(choice.person))
                {
                    return None;
                }
                let condition = self
                    .conditions
                    .binary_search_by_key(&choice.item, |c| c.item)
                    .ok()
                    .map(|i| &self.conditions[i])?;
                let rule = self.rule(condition.good)?;
                (condition.damage > 0).then_some((choice.person, choice.item, rule))
            })
            .collect();
        base.checked_add(choices.len() as u64)
            .ok_or("action count overflow")?;
        Ok(choices
            .into_par_iter()
            .enumerate()
            .map(|(i, (person, item, rule))| {
                (
                    person,
                    item,
                    Transaction {
                        id: base + i as u64,
                        movements: vec![Movement {
                            batch: None,
                            id: 1,
                            from: Place::Person(person),
                            to: None,
                            good: rule.repair_good,
                            quantity: rule.repair_quantity,
                            item: None,
                        }],
                        creations: vec![],
                    },
                )
            })
            .collect())
    }
    /// Prepare a controlled person's repair using the same physical material rules.
    pub fn prepare_manual_repair(
        &self,
        physical: &Runtime,
        people: &[Person],
        person: u64,
        item: u64,
        max_hunger: u32,
        action: u64,
    ) -> Result<(u64, u64, Transaction), String> {
        let actor = people
            .binary_search_by_key(&person, |p| p.id)
            .ok()
            .map(|i| &people[i])
            .ok_or("unknown person")?;
        if !actor.controlled
            || actor.health == 0
            || actor.region.is_none()
            || actor.hunger > max_hunger
        {
            return Err("person cannot repair an item now".into());
        }
        if physical.item_place(item) != Some(Place::Person(person)) {
            return Err("person does not carry that item".into());
        }
        let condition = self
            .conditions
            .binary_search_by_key(&item, |c| c.item)
            .ok()
            .map(|i| &self.conditions[i])
            .ok_or("unknown item condition")?;
        if condition.damage == 0 {
            return Err("item does not need repair".into());
        }
        let rule = self
            .rule(condition.good)
            .ok_or("unknown item condition rule")?;
        Ok((
            person,
            item,
            Transaction {
                id: action,
                movements: vec![Movement {
                    batch: None,
                    id: 1,
                    from: Place::Person(person),
                    to: None,
                    good: rule.repair_good,
                    quantity: rule.repair_quantity,
                    item: None,
                }],
                creations: vec![],
            },
        ))
    }
    /// Wear the identified items actually selected for committed work.
    pub fn wear_items(&mut self, selected: &[(u64, u64)]) {
        if selected.is_empty() {
            return;
        }
        let used = selected.par_iter().map(|row| (row.1, 1)).collect();
        self.wear_periods(used);
    }

    /// Apply one wear update per identified item. Production can name the
    /// same shared item repeatedly, so duplicate entries count only once.
    pub fn wear_periods(&mut self, mut used: Vec<(u64, u64)>) {
        if used.is_empty() {
            return;
        }
        let rules = &self.rules;
        let apply = |condition: &mut Condition, periods| {
            let rule = &rules[rules
                .binary_search_by_key(&condition.good, |row| row.good)
                .expect("validated rule")];
            condition.damage = rule.damage_after(condition.damage, periods);
        };
        if used.par_windows(2).any(|rows| rows[0] >= rows[1]) {
            used.par_sort_unstable();
            used.dedup_by(|next, previous| {
                if next.0 == previous.0 {
                    previous.1 = previous.1.max(next.1);
                    true
                } else {
                    false
                }
            });
        }
        if used.len() <= 64 {
            for (item, periods) in used {
                if let Ok(index) = self.conditions.binary_search_by_key(&item, |row| row.item) {
                    apply(&mut self.conditions[index], periods);
                }
            }
        } else {
            self.conditions.par_chunks_mut(256).for_each(|conditions| {
                let start = used.partition_point(|row| row.0 < conditions[0].item);
                let mut nearby = used[start..].iter().peekable();
                for condition in conditions {
                    while nearby.peek().is_some_and(|row| row.0 < condition.item) {
                        nearby.next();
                    }
                    let Some(&(item, periods)) = nearby.peek().copied() else {
                        break;
                    };
                    if item == condition.item {
                        apply(condition, periods);
                    }
                }
            });
        }
    }
    /// Both repairs and wear use opening-boundary custody; transfers take effect
    /// afterwards, so condition stays with the same physical identity.
    pub fn advance(
        &mut self,
        selected: &[(u64, u64)],
        repairs: &[(u64, u64, Transaction)],
        outcomes: &[game_lots::TransactionOutcome],
        item_updates: &[(u64, Option<Place>)],
        tick: u64,
    ) {
        self.wear_items(selected);
        self.events = repairs
            .par_iter()
            .map(|(person, item, action)| RepairEvent {
                tick,
                person: *person,
                item: *item,
                accepted: outcomes
                    .binary_search_by_key(&action.id, |outcome| outcome.id)
                    .ok()
                    .is_some_and(|i| outcomes[i].accepted),
            })
            .collect();
        let mut repaired: Vec<_> = self
            .events
            .par_iter()
            .filter(|e| e.accepted)
            .map(|e| e.item)
            .collect();
        if repaired.par_windows(2).any(|pair| pair[0] > pair[1]) {
            repaired.par_sort_unstable();
        }
        if repaired.len() <= 64 {
            for item in repaired {
                if let Ok(index) = self.conditions.binary_search_by_key(&item, |row| row.item) {
                    self.conditions[index].damage = 0;
                }
            }
        } else {
            self.conditions.par_iter_mut().for_each(|condition| {
                if repaired.binary_search(&condition.item).is_ok() {
                    condition.damage = 0;
                }
            });
        }
        if item_updates.par_iter().any(|row| row.1.is_none()) {
            self.conditions = self
                .conditions
                .par_iter()
                .filter(|condition| {
                    item_updates
                        .binary_search_by_key(&condition.item, |row| row.0)
                        .ok()
                        .is_none_or(|i| item_updates[i].1.is_some())
                })
                .cloned()
                .collect();
            self.repairs = self
                .repairs
                .par_iter()
                .filter(|choice| {
                    self.conditions
                        .binary_search_by_key(&choice.item, |condition| condition.item)
                        .is_ok()
                })
                .cloned()
                .collect();
        }
    }
}

#[cfg(test)]
mod staged_production_tests {
    use super::*;

    #[test]
    fn staged_conditions_follow_item_changes_and_reject_invalid_metadata() {
        let owner = ToolWear {
            next_item: 10,
            rules: vec![Rule {
                good: 2,
                durability: 10,
                wear: 1,
                repair_good: 1,
                repair_quantity: 1,
            }],
            conditions: vec![Condition {
                item: 5,
                good: 2,
                damage: 3,
            }],
            repairs: vec![RepairChoice {
                person: 1,
                item: 5,
                willing: true,
            }],
            events: vec![],
        };
        let item = game_lot_runtime::ProducedItem {
            job: 1,
            item: 10,
            good: 2,
        };
        let updates = [
            (5, None),
            (10, Some(Place::JobOutput(1))),
            (20, Some(Place::Person(1))),
        ];
        let next = owner
            .stage_identified_outputs(&[item], 11, &updates)
            .unwrap();
        assert_eq!(next.next_item, 21);
        assert_eq!(
            next.conditions,
            vec![Condition {
                item: 10,
                good: 2,
                damage: 0
            }]
        );
        assert!(next.repairs.is_empty());
        assert_eq!(owner.conditions[0].item, 5);
        assert!(
            owner
                .stage_identified_outputs(&[item, item], 11, &updates)
                .is_err()
        );
        assert!(
            owner
                .stage_identified_outputs(&[item], 10, &updates)
                .is_err()
        );
        assert!(
            owner
                .stage_identified_outputs(&[item], 11, &[(10, None)])
                .is_err()
        );
    }
}
