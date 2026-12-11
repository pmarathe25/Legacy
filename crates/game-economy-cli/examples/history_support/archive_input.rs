//! Stream checkpointed history across independently written archive segments.
use serde::Deserialize;
use serde_json::{Value, json, value::RawValue};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

struct Reader {
    path: PathBuf,
    input: BufReader<Box<dyn Read>>,
    line: String,
    number: u64,
}

impl Reader {
    fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let input: Box<dyn Read> = if path
            .extension()
            .is_some_and(|part| part.eq_ignore_ascii_case("gz"))
        {
            Box::new(flate2::read::MultiGzDecoder::new(file))
        } else {
            Box::new(file)
        };
        Ok(Self {
            path: path.to_owned(),
            input: BufReader::with_capacity(64 * 1024, input),
            line: String::new(),
            number: 0,
        })
    }

    fn read_row(&mut self) -> Result<bool, String> {
        loop {
            self.line.clear();
            self.number += 1;
            let bytes = self
                .input
                .read_line(&mut self.line)
                .map_err(|error| self.describe(error))?;
            if bytes == 0 {
                return Ok(false);
            }
            if !self.line.trim().is_empty() {
                return Ok(true);
            }
        }
    }

    fn describe(&self, error: impl std::fmt::Display) -> String {
        format!("{} line {}: {error}", self.path.display(), self.number)
    }

    fn row(&mut self) -> Result<Option<Value>, String> {
        if !self.read_row()? {
            return Ok(None);
        }
        serde_json::from_str(&self.line)
            .map(Some)
            .map_err(|error| self.describe(error))
    }
}

/// Extract the saved JSON unchanged, including integers wider than 64 bits.
pub(super) fn checkpoint(path: &Path, year: u64) -> Result<Box<RawValue>, String> {
    #[derive(Deserialize)]
    struct Entry<'a> {
        kind: &'a str,
        year: Option<u64>,
        #[serde(borrow)]
        snapshot: Option<&'a RawValue>,
    }

    let mut reader = Reader::open(path)?;
    metadata(&mut reader)?;
    while reader.read_row()? {
        let entry: Entry<'_> =
            serde_json::from_str(&reader.line).map_err(|error| reader.describe(error))?;
        if entry.kind == "year" && entry.year == Some(year) {
            return entry
                .snapshot
                .map(RawValue::to_owned)
                .ok_or_else(|| reader.describe("missing annual checkpoint"));
        }
    }
    Err(format!(
        "{} has no checkpoint at year {year}",
        path.display()
    ))
}

struct Continuation {
    start: u64,
    reader: Reader,
}

pub(super) struct Rows {
    reader: Reader,
    remaining: VecDeque<Continuation>,
    metadata: Option<Value>,
    first_year: u64,
    final_segment_start: Option<u64>,
    done: bool,
}

fn metadata(reader: &mut Reader) -> Result<Value, String> {
    reader
        .row()?
        .filter(|row| row["kind"] == "metadata")
        .ok_or_else(|| format!("{} must start with archive metadata", reader.path.display()))
}

fn interval(row: &Value) -> Result<(u64, u64), String> {
    let start = row["start_year"]
        .as_u64()
        .ok_or("missing archive opening year")?;
    let years = row["years_requested"]
        .as_u64()
        .filter(|&years| years > 0)
        .ok_or("missing archive duration")?;
    Ok((
        start,
        start.checked_add(years).ok_or("archive year overflow")?,
    ))
}

impl Rows {
    pub(super) fn open(path: &Path, later: &[PathBuf]) -> Result<Self, String> {
        let mut rows = Self {
            reader: Reader::open(path)?,
            remaining: VecDeque::new(),
            metadata: None,
            first_year: 0,
            final_segment_start: None,
            done: false,
        };
        if later.is_empty() {
            return Ok(rows);
        }

        let mut initial = metadata(&mut rows.reader)?;
        let (start, mut requested_end) = interval(&initial)?;
        rows.first_year = start;
        let mut segment_start = start;
        let provenance = |path: &Path, row: &Value| {
            json!({
                "path": path, "start_year": row["start_year"], "years_requested": row["years_requested"],
                "source_kind": row["source_kind"], "git_revision": row["git_revision"],
                "tick_millis": row["tick_millis"], "step_millis": row["step_millis"],
            })
        };
        let mut sources = vec![provenance(path, &initial)];
        for path in later {
            let mut reader = Reader::open(path)?;
            let next = metadata(&mut reader)?;
            let (start, end) = interval(&next)?;
            if next["source_kind"] != "checkpoint"
                || next["seed"] != initial["seed"]
                || next["calendar"] != initial["calendar"]
                || next["year_millis"] != initial["year_millis"]
                || start <= segment_start
                || start > requested_end
            {
                return Err(format!(
                    "{} has incompatible continuation metadata",
                    path.display()
                ));
            }
            sources.push(provenance(path, &next));
            rows.remaining.push_back(Continuation { start, reader });
            segment_start = start;
            requested_end = end;
        }
        initial["years_requested"] = json!(requested_end - rows.first_year);
        initial["segments"] = json!(sources);
        rows.final_segment_start = Some(segment_start);
        rows.metadata = Some(initial);
        Ok(rows)
    }

    fn row(&mut self) -> Result<Option<Value>, String> {
        if let Some(metadata) = self.metadata.take() {
            return Ok(Some(metadata));
        }
        let row = self.reader.row()?;
        if let Some(join) = self.remaining.front() {
            let boundary = join.start;
            let row = row.ok_or_else(|| {
                format!("{} ends before year {boundary}", self.reader.path.display())
            })?;
            if row["kind"] == "year" && row["year"] == boundary {
                let mut next = self
                    .remaining
                    .pop_front()
                    .expect("known continuation")
                    .reader;
                let opening = next
                    .row()?
                    .ok_or("continuation has no opening checkpoint")?;
                if opening["kind"] != "initial"
                    || opening["year"] != boundary
                    || opening["at_millis"].is_null()
                    || opening["at_millis"] != row["at_millis"]
                    || row["snapshot"].is_null()
                    || opening["snapshot"] != row["snapshot"]
                {
                    return Err(format!(
                        "{} diverges from the saved state at year {boundary}",
                        next.path.display()
                    ));
                }
                self.reader = next;
            } else if row["kind"] == "complete"
                || (row["kind"] == "year"
                    && row["year"].as_u64().is_some_and(|year| year > boundary))
            {
                return Err(format!(
                    "{} has no checkpoint at year {boundary}",
                    self.reader.path.display()
                ));
            }
            return Ok(Some(row));
        }
        let row = match (row, self.final_segment_start) {
            (Some(mut row), Some(start)) if row["kind"] == "complete" => {
                let years = row["years"]
                    .as_u64()
                    .ok_or("continuation completion has no duration")?;
                let total = (start - self.first_year)
                    .checked_add(years)
                    .ok_or("archive duration overflow")?;
                row["years"] = json!(total);
                Some(row)
            }
            (row, _) => row,
        };
        Ok(row)
    }
}

impl Iterator for Rows {
    type Item = Result<Value, String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.row() {
            Ok(Some(row)) => Some(Ok(row)),
            Ok(None) => None,
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }
}
