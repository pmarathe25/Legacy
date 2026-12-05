//! Personal text pages and physical reading.
use super::*;
mod works;
pub use works::{CoreWorkEdition, CoreWorkInscription, CoreWorkObservation};
use std::sync::Arc;

enum GlyphPage {
    Form(Vec<u32>),
    Work(Vec<Vec<u32>>, Option<crate::WrittenEditionSource>),
}

fn writing_action(
    owner: &crate::Writing,
    index: usize,
    writer: u64,
    item: u64,
) -> game_lot_runtime::WritingPage {
    let surface = owner.surface_for(writer);
    game_lot_runtime::WritingPage {
        action: index as u64 + 1,
        writer,
        blank: surface.blank,
        pigment: surface.pigment,
        page: surface.page,
        item,
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreWritingResults {
    pub actors: Vec<u64>,
    pub items: Vec<u64>,
}

/// A person's chosen spoken form to inscribe using their own marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreMarkInscription {
    pub person: u64,
    pub sounds: Vec<u8>,
}

/// What one person sees and can personally interpret on a carried page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreMarkObservation {
    pub marks: Vec<u32>,
    pub meanings: Vec<game_language::Meaning>,
}

impl CoreHost {
    pub(super) fn can_inscribe_current_surface(&self, writer: u64) -> bool {
        let Some(owner) = &self.writing else {
            return false;
        };
        let physical = &self.core.physical;
        let Some(holder) = physical.custody(game_lots::Place::Person(writer)) else {
            return false;
        };
        if self.pastimes.as_ref().is_some_and(|pastimes| pastimes.session(writer).is_some()) {
            return false;
        }
        let surface = owner.surface_for(writer);
        let (blank, blanks) = surface.blank;
        let instant = physical.lot_instant(physical.tick());
        let footprints = physical.footprints();
        let mut blank_available = 0u128;
        let mut pigment_available = 0u128;
        let mut free = u128::from(holder.capacity - holder.used);
        for lot in &holder.lots {
            if lot.expires_at.is_some_and(|at| at <= instant) {
                free += footprints.occupied(lot.good, lot.quantity);
                continue;
            }
            if lot.good == blank {
                blank_available += u128::from(lot.quantity);
            }
            if surface.pigment.is_some_and(|(pigment, _)| pigment == lot.good) {
                pigment_available += u128::from(lot.quantity);
            }
        }
        let extra_blanks = surface.pigment
            .filter(|(pigment, _)| *pigment == blank)
            .map_or(0, |(_, quantity)| quantity);
        if blank_available < u128::from(blanks) + u128::from(extra_blanks)
            || surface.pigment.is_some_and(|(_, quantity)| pigment_available < u128::from(quantity))
        {
            return false;
        }
        let freed = footprints.occupied(blank, blanks)
            + surface.pigment.map_or(0, |(pigment, quantity)| footprints.occupied(pigment, quantity));
        footprints.occupied(surface.page, 1) <= free + freed
    }

    pub fn controlled_writing_surfaces(&self, person: u64) -> Result<(u32, Vec<u32>), String> {
        self.controlled_person(person)?;
        let writing = self.writing.as_ref().ok_or("physical writing is disabled")?;
        let available = std::iter::once(writing.page)
            .chain(writing.surfaces.iter().map(|surface| surface.page))
            .collect();
        Ok((writing.surface_for(person).page, available))
    }

    pub fn choose_controlled_writing_surface(
        &mut self,
        person: u64,
        page: Option<u32>,
    ) -> Result<(), String> {
        if self.controlled_person(person)?.health == 0 {
            return Err("the controlled person cannot choose a surface while incapacitated".into());
        }
        self.writing
            .as_mut()
            .ok_or("physical writing is disabled")?
            .choose_surface(person, page)
    }

    /// Inscribe individually selected forms on real pages using carried materials.
    /// Rejected physical transactions create no page or writing record.
    pub fn inscribe_marks(
        &mut self,
        choices: &[CoreMarkInscription],
    ) -> Result<Vec<(u64, Option<u64>)>, String> {
        if choices
            .par_windows(2)
            .any(|pair| pair[0].person >= pair[1].person)
        {
            return Err("invalid inscription choices".into());
        }
        if choices.is_empty() {
            return Ok(Vec::new());
        }
        let forms = self.personal_glyph_forms()?;
        let pages = choices.par_iter().map(|choice| {
            let marks = forms.marks(choice.person, &choice.sounds)
                .ok_or("writer has no chosen marks for that form")?;
            Ok::<_, &str>((choice.person, GlyphPage::Form(marks.to_vec())))
        }).collect::<Result<Vec<_>, _>>()?;
        self.write_glyph_pages(pages)
    }

    fn personal_glyph_forms(&self) -> Result<&game_language::writing::Writing, String> {
        let language = self
            .social
            .as_ref()
            .and_then(|social| social.language.as_ref())
            .ok_or("personal language is disabled")?;
        language
            .writing
            .as_deref()
            .ok_or_else(|| "personal writing forms are disabled".into())
    }

    fn write_glyph_pages(&mut self, pages: Vec<(u64, GlyphPage)>) -> Result<Vec<(u64, Option<u64>)>, String> {
        if pages.is_empty() {
            return Ok(Vec::new());
        }
        u64::try_from(pages.len())
            .map_err(|_| "writing action overflow")?
            .checked_add(1)
            .ok_or("writing action overflow")?;
        let owner = self.writing.as_ref().ok_or("physical writing is disabled")?;
        let tick = self.writing_tick()?;
        let now = self.core.simulated_millis();
        let busy = self.writing_busy(&[]);
        pages
            .par_iter()
            .try_for_each(|(person, _)| {
                let actor = self
                    .core
                    .people
                    .binary_search_by_key(person, |person| person.id)
                    .ok()
                    .map(|index| &self.core.people[index])
                    .ok_or("unknown writer")?;
                if actor.health == 0
                    || actor.region.is_none()
                    || busy.binary_search(&actor.id).is_ok()
                    || self.pastimes.as_ref().is_some_and(|pastimes| pastimes.session(actor.id).is_some())
                {
                    return Err("writer cannot inscribe during their current activity");
                }
                Ok(())
            })?;
        let start = owner
            .next_item
            .max(self.tool_wear.as_ref().map_or(1, |wear| wear.next_item));
        let items = self
            .core
            .physical
            .next_unused_items(start, pages.len())
            .ok_or("item identity overflow")?;
        if items.last().is_some_and(|id| *id == u64::MAX) {
            return Err("item identity overflow".into());
        }
        let actions: Vec<_> = pages
            .par_iter()
            .zip(items.par_iter())
            .enumerate()
            .map(|(index, ((person, _), &item))| writing_action(owner, index, *person, item))
            .collect();
        let physical = self
            .core
            .physical
            .prepare_interval_writing(&actions, self.core.seed)?;
        let mut outcomes: Vec<_> = physical.transactions().par_iter().copied().collect();
        outcomes.par_sort_unstable_by_key(|outcome| outcome.id);
        let accepted: Vec<_> = actions
            .par_iter()
            .zip(pages.into_par_iter())
            .filter_map(|(action, (_, payload))| {
                outcomes
                    .binary_search_by_key(&action.action, |outcome| outcome.id)
                    .ok()
                    .filter(|&index| outcomes[index].accepted)
                    .map(|_| {
                        let (marks, work) = match payload {
                            GlyphPage::Form(marks) => (Some(marks), None),
                            GlyphPage::Work(forms, source) => (None, Some(crate::WrittenWork { created_at_millis: now, forms, source })),
                        };
                        crate::WrittenPage {
                            item: action.item, author: action.writer, script: 0, written_at: tick,
                            surface: (action.page != owner.page).then_some(action.page),
                            claim: None, text: None, marks, work,
                        }
                    })
            })
            .collect();
        let results: Vec<_> = actions
            .par_iter()
            .map(|action| {
                (
                    action.writer,
                    outcomes
                        .binary_search_by_key(&action.action, |outcome| outcome.id)
                        .ok()
                        .filter(|&index| outcomes[index].accepted)
                        .map(|_| action.item),
                )
            })
            .collect();
        let mut created = items;
        created.par_sort_unstable();
        let other_updates: Vec<_> = physical
            .item_updates()
            .par_iter()
            .filter(|(id, _)| created.binary_search(id).is_err())
            .copied()
            .collect();
        let tools = self.stage_tools(&[], None, &other_updates)?;
        if !accepted.is_empty() {
            self.core
                .physical
                .validate_interval_consumption(&physical)?;
            self.core.physical.commit_interval_consumption(physical)?;
        }
        let writing = self.writing.as_mut().expect("writing validated");
        if let Some(last) = accepted.last() {
            writing.next_item = writing.next_item.max(last.item + 1);
            Arc::make_mut(&mut writing.pages).extend(accepted);
        }
        writing.retire(&other_updates);
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        self.work_checked_revision = None;
        Ok(results)
    }

    /// Interpret a carried physical page through the reader's own associations.
    pub fn observe_marked_page(
        &self,
        person: u64,
        item: u64,
    ) -> Result<CoreMarkObservation, String> {
        let page = self.held_written_page(person, item)?;
        let marks = page.marks.as_ref().ok_or("page has no personal marks")?;
        Ok(self.interpret_marks(person, marks))
    }

    fn held_written_page(&self, person: u64, item: u64) -> Result<&crate::WrittenPage, String> {
        let actor = self
            .core
            .people
            .binary_search_by_key(&person, |row| row.id)
            .ok()
            .map(|index| &self.core.people[index])
            .ok_or("unknown reader")?;
        if actor.health == 0 {
            return Err("reader cannot observe while incapacitated".into());
        }
        if self
            .core
            .physical
            .custody(game_lots::Place::Person(person))
            .is_none_or(|holder| !holder.lots.iter().any(|lot| lot.item == Some(item)))
        {
            return Err("reader does not carry that page".into());
        }
        self.writing
            .as_ref()
            .and_then(|owner| owner.page(item))
            .ok_or_else(|| "unknown written page".into())
    }

    fn interpret_marks(&self, person: u64, marks: &[u32]) -> CoreMarkObservation {
        let mut meanings: Vec<_> = self
            .social
            .as_ref()
            .and_then(|social| social.language.as_ref())
            .map_or_else(Vec::new, |language| {
                let sounds = language
                    .writing
                    .as_ref()
                    .map_or_else(Vec::new, |forms| forms.interpretations(person, marks));
                language
                    .minds
                    .binary_search_by_key(&person, |mind| mind.person)
                    .ok()
                    .map_or_else(Vec::new, |index| {
                        language.minds[index]
                            .words
                            .iter()
                            .filter(|word| sounds.contains(&word.sounds))
                            .map(|word| word.meaning)
                            .collect()
                    })
            });
        meanings.sort_unstable();
        meanings.dedup();
        CoreMarkObservation {
            marks: marks.to_vec(),
            meanings,
        }
    }

    fn writing_busy(&self, blocked: &[u64]) -> Vec<u64> {
        let mut busy = self
            .blocked_with_rest(blocked)
            .unwrap_or_else(|| blocked.to_vec());
        busy.par_extend(
            self.core
                .physical
                .work()
                .par_iter()
                .filter(|work| work.phase == game_lot_runtime::Phase::Working)
                .map(|work| work.job.worker),
        );
        busy.par_sort_unstable();
        busy.dedup();
        busy
    }
    fn writing_tick(&self) -> Result<u64, String> {
        let tick = self.core.physical.tick();
        let offset = self.core.elapsed_millis().ok_or("no physical interval")?;
        if offset >= self.core.physical.tick_millis()
            || self.core.next_deadline(None)?.after_millis == 0
        {
            return Err("publish pending interval events before writing".into());
        }
        Ok(tick)
    }

    fn writing_retry_window(&self, owner: &crate::Writing, tick: u64) -> Result<(u64, u64), String> {
        if let Some(duration) = owner.retry_millis {
            let now = u64::try_from(self.core.simulated_millis())
                .map_err(|_| "writing time exhausted")?;
            Ok((now, now.saturating_add(duration.get())))
        } else {
            Ok((tick, tick.saturating_add(8)))
        }
    }

    /// A person reads only an actual page they currently carry and understand.
    pub fn read_texts_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreWritingResults, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.writing.as_ref() else {
            return Ok(CoreWritingResults::default());
        };
        if owner.pages.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        let tick = self.writing_tick()?;
        let busy = self.writing_busy(blocked);
        let reads = owner.auto_reads(&self.core.people, &busy, &self.core.physical);
        self.publish_read_texts(reads, tick)
    }

    /// Revalidate chosen pages against current possession and capability.
    pub(super) fn read_selected_texts(
        &mut self,
        requests: &[(u64, u64)],
        blocked: &[u64],
    ) -> Result<CoreWritingResults, String> {
        let Some(owner) = &self.writing else {
            return Ok(CoreWritingResults::default());
        };
        if requests.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        let tick = self.writing_tick()?;
        let busy = self.writing_busy(blocked);
        let reads: Vec<_> = requests
            .par_iter()
            .copied()
            .filter(|&(person, item)| {
                self.core.physical.item_place(item) == Some(game_lots::Place::Person(person))
                    && self
                        .core
                        .people
                        .binary_search_by_key(&person, |row| row.id)
                        .ok()
                        .map(|index| &self.core.people[index])
                        .zip(owner.page(item))
                        .is_some_and(|(actor, page)| {
                            owner.can_choose_read(actor, page, &busy, false)
                        })
            })
            .collect();
        self.publish_read_texts(reads, tick)
    }

    fn publish_read_texts(
        &mut self,
        reads: Vec<(u64, u64)>,
        tick: u64,
    ) -> Result<CoreWritingResults, String> {
        if reads.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        let owner = self.writing.as_ref().expect("reads require writing");
        let actors = reads.par_iter().map(|row| row.0).collect();
        let items = reads.par_iter().map(|row| row.1).collect();
        let mut next = owner.clone();
        next.record_reads(&reads);
        next.remember_text(&reads, tick);
        let filter = self
            .opinions
            .as_ref()
            .and_then(|opinions| opinions.report_filter());
        let reports: Vec<_> = reads
            .par_iter()
            .filter_map(|&(person, item)| {
                let page = owner.page(item)?;
                if filter
                    .as_ref()
                    .is_some_and(|filter| !filter.accepts(person, page.author))
                {
                    return None;
                }
                let mut claim = page.claim.clone()?;
                claim.learned_from = if page.author == person {
                    claim.learned_from.filter(|&source| source != person)
                } else {
                    Some(page.author)
                };
                let region = self
                    .core
                    .people
                    .binary_search_by_key(&person, |p| p.id)
                    .ok()
                    .and_then(|index| self.core.people[index].region);
                Some((person, claim, region))
            })
            .collect();
        let knowledge = if reports.is_empty() {
            None
        } else {
            let owner = self
                .knowledge
                .as_ref()
                .ok_or("written claims require personal knowledge")?;
            let mut next = game_economy_knowledge::Knowledge {
                max_records: owner.max_records,
                minds: owner.minds.par_iter().cloned().collect(),
                retention: owner.retention.par_iter().cloned().collect(),
                episodes: owner.episodes.clone(),
            };
            next.receive_reports_at_time(&reports, self.stock_time())
                .map_err(str::to_owned)?;
            Some(next)
        };
        self.writing = Some(next);
        if let Some(knowledge) = knowledge {
            self.knowledge = Some(knowledge);
        }
        Ok(CoreWritingResults { actors, items })
    }
    /// Each author may consume their own paper and ink to create an identified page.
    pub fn write_texts_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreWritingResults, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.writing.as_ref() else {
            return Ok(CoreWritingResults::default());
        };
        if owner.text_authors.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        let tick = self.writing_tick()?;
        let (retry_now, next_retry) = self.writing_retry_window(owner, tick)?;
        let busy = self.writing_busy(blocked);
        let chosen: Vec<_> = owner
            .text_authors
            .par_iter()
            .filter_map(|author| {
                let person = &self.core.people[self
                    .core
                    .people
                    .binary_search_by_key(&author.person, |p| p.id)
                    .ok()?];
                if !author.enabled
                    || author.completed
                    || author.retry_at > retry_now
                    || person.controlled
                    || person.health == 0
                    || person.region.is_none()
                    || busy.binary_search(&person.id).is_ok()
                    || !owner.can_write(person.id, author.script)
                {
                    return None;
                }
                let template = &owner.text_templates[owner
                    .text_templates
                    .binary_search_by_key(&author.template, |t| t.id)
                    .ok()?];
                Some((person.id, author.script, template.text.clone()))
            })
            .collect();
        if chosen.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        u64::try_from(chosen.len())
            .map_err(|_| "writing action overflow")?
            .checked_add(1)
            .ok_or("writing action overflow")?;
        let start = owner
            .next_item
            .max(self.tool_wear.as_ref().map_or(1, |wear| wear.next_item));
        let items = self
            .core
            .physical
            .next_unused_items(start, chosen.len())
            .ok_or("item identity overflow")?;
        if items.last().is_some_and(|&id| id == u64::MAX) {
            return Err("item identity overflow".into());
        }
        let pages: Vec<_> = chosen
            .par_iter()
            .zip(items.par_iter())
            .enumerate()
            .map(
                |(index, ((person, _, _), &item))| writing_action(owner, index, *person, item),
            )
            .collect();
        let physical = self
            .core
            .physical
            .prepare_interval_writing(&pages, self.core.seed)?;
        let mut outcomes: Vec<_> = physical.transactions().par_iter().copied().collect();
        outcomes.par_sort_unstable_by_key(|row| row.id);
        let accepted: Vec<_> = pages
            .par_iter()
            .zip(chosen.par_iter())
            .filter_map(|(page, (person, script, text))| {
                outcomes
                    .binary_search_by_key(&page.action, |row| row.id)
                    .ok()
                    .filter(|&i| outcomes[i].accepted)
                    .map(|_| crate::WrittenPage {
                        item: page.item,
                        author: *person,
                        surface: (page.page != owner.page).then_some(page.page),
                        script: *script,
                        written_at: tick,
                        claim: None,
                        text: Some(text.clone()),
                        marks: None,
                        work: None,
                    })
            })
            .collect();
        let mut next = owner.clone();
        let mut statuses: Vec<_> = pages
            .par_iter()
            .zip(chosen.par_iter())
            .map(|(page, (person, _, _))| {
                (
                    *person,
                    outcomes
                        .binary_search_by_key(&page.action, |row| row.id)
                        .ok()
                        .is_some_and(|i| outcomes[i].accepted),
                )
            })
            .collect();
        statuses.par_sort_unstable_by_key(|row| row.0);
        let mut authors: Vec<_> = owner.text_authors.par_iter().cloned().collect();
        authors.par_iter_mut().for_each(|author| {
            if let Ok(i) = statuses.binary_search_by_key(&author.person, |row| row.0) {
                author.completed = statuses[i].1;
                if !author.completed {
                    author.retry_at = next_retry;
                }
            }
        });
        next.text_authors = Arc::new(authors);
        if let Some(last) = accepted.last() {
            next.next_item = next.next_item.max(last.item + 1);
        }
        let experiences: Vec<_> = accepted
            .par_iter()
            .map(|page| (page.author, page.item))
            .collect();
        if !accepted.is_empty() {
            let mut pages: Vec<_> = owner.pages.par_iter().cloned().collect();
            pages.par_extend(accepted.par_iter().cloned());
            next.pages = Arc::new(pages);
        }
        next.remember_text(&experiences, tick);
        let mut created: Vec<_> = items.par_iter().copied().collect();
        created.par_sort_unstable();
        let other_updates: Vec<_> = physical
            .item_updates()
            .par_iter()
            .filter(|(id, _)| created.binary_search(id).is_err())
            .copied()
            .collect();
        let tools = self.stage_tools(&[], None, &other_updates)?;
        if !accepted.is_empty() {
            self.core
                .physical
                .validate_interval_consumption(&physical)?;
            self.core.physical.commit_interval_consumption(physical)?;
        }
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        let actors = chosen.par_iter().map(|row| row.0).collect();
        let items = accepted.par_iter().map(|page| page.item).collect();
        self.writing = Some(next);
        self.work_checked_revision = None;
        Ok(CoreWritingResults { actors, items })
    }
    /// An author can write a remembered report, including their chosen misstatement.
    pub fn write_claims_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreWritingResults, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.writing.as_ref() else {
            return Ok(CoreWritingResults::default());
        };
        if owner.authors.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        let tick = self.writing_tick()?;
        let (retry_now, next_retry) = self.writing_retry_window(owner, tick)?;
        let busy = self.writing_busy(blocked);
        let knowledge = self
            .knowledge
            .as_ref()
            .ok_or("written claims require personal knowledge")?;
        let recall = knowledge.recall_index();
        let now = self.stock_time();
        let mut minds: Vec<_> = knowledge.minds.par_iter().collect();
        if minds
            .par_windows(2)
            .any(|pair| pair[0].person > pair[1].person)
        {
            minds.par_sort_unstable_by_key(|mind| mind.person);
        }
        let chosen: Vec<_> = owner
            .authors
            .par_iter()
            .filter_map(|author| {
                let person = &self.core.people[self
                    .core
                    .people
                    .binary_search_by_key(&author.person, |p| p.id)
                    .ok()?];
                let mind = minds[minds
                    .binary_search_by_key(&author.person, |row| row.person)
                    .ok()?];
                if author.completed
                    || author.retry_at > retry_now
                    || person.controlled
                    || person.health == 0
                    || person.region.is_none()
                    || busy.binary_search(&person.id).is_ok()
                    || !owner.can_write(person.id, author.script)
                {
                    return None;
                }
                let mut claim = mind
                    .records
                    .iter()
                    .find(|record| {
                        record.region == author.region
                            && recall.remembers(author.person, record, now)
                    })?
                    .clone();
                claim.food = (i128::from(claim.food) + i128::from(author.food_delta))
                    .clamp(0, i128::from(u32::MAX)) as u32;
                Some((person.id, author.script, claim))
            })
            .collect();
        if chosen.is_empty() {
            return Ok(CoreWritingResults::default());
        }
        u64::try_from(chosen.len())
            .map_err(|_| "writing action overflow")?
            .checked_add(1)
            .ok_or("writing action overflow")?;
        let start = owner
            .next_item
            .max(self.tool_wear.as_ref().map_or(1, |wear| wear.next_item));
        let items = self
            .core
            .physical
            .next_unused_items(start, chosen.len())
            .ok_or("item identity overflow")?;
        if items.last().is_some_and(|&id| id == u64::MAX) {
            return Err("item identity overflow".into());
        }
        let pages: Vec<_> = chosen
            .par_iter()
            .zip(items.par_iter())
            .enumerate()
            .map(
                |(index, ((person, _, _), &item))| writing_action(owner, index, *person, item),
            )
            .collect();
        let physical = self
            .core
            .physical
            .prepare_interval_writing(&pages, self.core.seed)?;
        let mut outcomes: Vec<_> = physical.transactions().par_iter().copied().collect();
        outcomes.par_sort_unstable_by_key(|row| row.id);
        let accepted: Vec<_> = pages
            .par_iter()
            .zip(chosen.par_iter())
            .filter_map(|(page, (person, script, text))| {
                outcomes
                    .binary_search_by_key(&page.action, |row| row.id)
                    .ok()
                    .filter(|&i| outcomes[i].accepted)
                    .map(|_| crate::WrittenPage {
                        item: page.item,
                        author: *person,
                        surface: (page.page != owner.page).then_some(page.page),
                        script: *script,
                        written_at: tick,
                        claim: Some(text.clone()),
                        text: None,
                        marks: None,
                        work: None,
                    })
            })
            .collect();
        let mut next = owner.clone();
        let mut statuses: Vec<_> = pages
            .par_iter()
            .zip(chosen.par_iter())
            .map(|(page, (person, _, _))| {
                (
                    *person,
                    outcomes
                        .binary_search_by_key(&page.action, |row| row.id)
                        .ok()
                        .is_some_and(|i| outcomes[i].accepted),
                )
            })
            .collect();
        statuses.par_sort_unstable_by_key(|row| row.0);
        let mut authors: Vec<_> = owner.authors.par_iter().cloned().collect();
        authors.par_iter_mut().for_each(|author| {
            if let Ok(i) = statuses.binary_search_by_key(&author.person, |row| row.0) {
                author.completed = statuses[i].1;
                if !author.completed {
                    author.retry_at = next_retry;
                }
            }
        });
        next.authors = Arc::new(authors);
        if let Some(last) = accepted.last() {
            next.next_item = next.next_item.max(last.item + 1);
        }
        if !accepted.is_empty() {
            let mut pages: Vec<_> = owner.pages.par_iter().cloned().collect();
            pages.par_extend(accepted.par_iter().cloned());
            next.pages = Arc::new(pages);
        }
        let mut created: Vec<_> = items.par_iter().copied().collect();
        created.par_sort_unstable();
        let other_updates: Vec<_> = physical
            .item_updates()
            .par_iter()
            .filter(|(id, _)| created.binary_search(id).is_err())
            .copied()
            .collect();
        let tools = self.stage_tools(&[], None, &other_updates)?;
        if !accepted.is_empty() {
            self.core
                .physical
                .validate_interval_consumption(&physical)?;
            self.core.physical.commit_interval_consumption(physical)?;
        }
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        let actors = chosen.par_iter().map(|row| row.0).collect();
        let items = accepted.par_iter().map(|page| page.item).collect();
        self.writing = Some(next);
        self.work_checked_revision = None;
        Ok(CoreWritingResults { actors, items })
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CoreWritingPracticeResults {
    pub actors: Vec<u64>,
    pub practiced: Vec<u64>,
}
impl CoreHost {
    /// Each learner independently consumes paper and ink to practice a known script.
    pub fn practice_writing_autonomously(
        &mut self,
        blocked: &[u64],
    ) -> Result<CoreWritingPracticeResults, String> {
        if blocked.par_windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("invalid occupied people".into());
        }
        let Some(owner) = self.writing.as_ref() else {
            return Ok(CoreWritingPracticeResults::default());
        };
        if owner.practice.is_empty() {
            return Ok(CoreWritingPracticeResults::default());
        }
        let tick = self.writing_tick()?;
        let (retry_now, next_retry) = self.writing_retry_window(owner, tick)?;
        let busy = self.writing_busy(blocked);
        let chosen: Vec<_> = owner
            .practice
            .par_iter()
            .filter(|policy| {
                let Ok(index) = self
                    .core
                    .people
                    .binary_search_by_key(&policy.person, |p| p.id)
                else {
                    return false;
                };
                let person = &self.core.people[index];
                policy.enabled
                    && policy.progress < policy.required
                    && policy.retry_at <= retry_now
                    && !person.controlled
                    && person.health > 0
                    && person.region.is_some()
                    && busy.binary_search(&person.id).is_err()
                    && owner.can_read(person.id, policy.script)
                    && !owner.can_write(person.id, policy.script)
            })
            .map(|policy| (policy.person, policy.script))
            .collect();
        if chosen.is_empty() {
            return Ok(CoreWritingPracticeResults::default());
        }
        u64::try_from(chosen.len())
            .map_err(|_| "practice action overflow")?
            .checked_mul(2)
            .ok_or("practice action overflow")?;
        let actions: Vec<_> = chosen
            .par_iter()
            .enumerate()
            .map(|(index, &(person, _))| {
                let movement = index as u64 * 2 + 1;
                let surface = owner.surface_for(person);
                game_lots::Transaction {
                    id: index as u64 + 1,
                    movements: std::iter::once(surface.blank)
                        .chain(surface.pigment)
                        .enumerate()
                        .map(|(index, (good, quantity))| game_lots::Movement {
                            batch: None,
                            id: movement + index as u64,
                            from: game_lots::Place::Person(person),
                            to: None,
                            good,
                            quantity,
                            item: None,
                        })
                        .collect(),
                    creations: vec![],
                }
            })
            .collect();
        let physical = self
            .core
            .physical
            .prepare_interval_consumption(&actions, self.core.seed)?;
        let mut outcomes: Vec<_> = physical.transactions().par_iter().copied().collect();
        outcomes.par_sort_unstable_by_key(|row| row.id);
        let mut statuses: Vec<_> = chosen
            .par_iter()
            .enumerate()
            .map(|(index, &(person, script))| {
                let accepted = outcomes
                    .binary_search_by_key(&(index as u64 + 1), |row| row.id)
                    .ok()
                    .is_some_and(|i| outcomes[i].accepted);
                (person, script, accepted)
            })
            .collect();
        statuses.par_sort_unstable_by_key(|row| row.0);
        let mut practice: Vec<_> = owner.practice.par_iter().cloned().collect();
        practice.par_iter_mut().for_each(|policy| {
            if let Ok(index) = statuses.binary_search_by_key(&policy.person, |row| row.0) {
                if statuses[index].2 {
                    policy.progress += 1;
                } else {
                    policy.retry_at = next_retry;
                }
            }
        });
        let learned: Vec<_> = practice
            .par_iter()
            .filter(|policy| policy.progress == policy.required)
            .map(|policy| (policy.person, policy.script))
            .collect();
        let mut next = owner.clone();
        next.practice = Arc::new(practice);
        if !learned.is_empty() {
            let mut literacy: Vec<_> = owner.literacy.par_iter().cloned().collect();
            literacy.par_iter_mut().for_each(|row| {
                if learned.binary_search(&(row.person, row.script)).is_ok() {
                    row.write = true;
                }
            });
            next.literacy = Arc::new(literacy);
        }
        let tools = self.stage_tools(&[], None, physical.item_updates())?;
        let succeeded: Vec<_> = statuses
            .par_iter()
            .filter(|row| row.2)
            .map(|row| row.0)
            .collect();
        if !succeeded.is_empty() {
            self.core
                .physical
                .validate_interval_consumption(&physical)?;
            self.core.physical.commit_interval_consumption(physical)?;
        }
        if let Some(tools) = tools {
            self.tool_wear = Some(tools);
        }
        self.writing = Some(next);
        self.work_checked_revision = None;
        Ok(CoreWritingPracticeResults {
            actors: chosen.par_iter().map(|row| row.0).collect(),
            practiced: succeeded,
        })
    }
}
