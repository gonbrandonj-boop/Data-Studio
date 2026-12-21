//! Whole records: rows copied as a header line of column keys and one line per row, and such text pasted over rows of
//! the view (each row keeps the fields that identify it) or added as new rows, all or nothing, as one undo step.

use serde::{Deserialize, Serialize};

use super::block::typed;
use super::monsters::monsters_left;
use super::numbers::{Chosen, GOODS_ID, Pasted};
use super::records_json::{format_json, is_json, json_lines};
use super::{
    ColumnView, Edit, GridView, LabelSource, Result, RowView, Session, Span, Step, refuse,
};
use crate::tables::clipboard::{format_tsv, parse_tsv};

/// Where pasted records go: over the rows at `spans` of the view, or as new rows from document index `at` (the end
/// when `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RecordTarget {
    Over { spans: Vec<Span> },
    New { at: Option<usize> },
}

/// Whether a first row is a header: any non-empty cell, trimmed, equals one of `keys` (case aside). The one header rule
/// of record pastes and imports.
pub(super) fn is_header_row(cells: &[String], keys: &[&str]) -> bool {
    cells
        .iter()
        .map(|c| c.trim())
        .any(|c| !c.is_empty() && keys.iter().any(|k| k.eq_ignore_ascii_case(c)))
}

/// Why line `line` does not fit its first line (`first`, which has `width` cells): it is blank, or has more or fewer
/// values. The one rule of record pastes and imports for lines that would otherwise be dropped or misread.
pub(super) fn uneven(line: usize, record: &[String], width: usize, first: &str) -> Option<String> {
    if record.iter().all(|v| v.trim().is_empty()) {
        return Some(format!("line {line} is blank"));
    }
    let n = record.len();
    let s = if n == 1 { "" } else { "s" };
    (n != width).then(|| format!("line {line} has {n} value{s}, {first} has {width}"))
}

/// Refuses a record line that does not fit the header, by its line on the clipboard (the header is line 1): a blank
/// line, more or fewer values than the header has cells, or a value under a blank header cell. Nothing is dropped or
/// left as it was without a word.
fn check_lines(header: &[String], records: &[Vec<String>]) -> Result<()> {
    for (i, record) in records.iter().enumerate() {
        let line = i + 2;
        if let Some(why) = uneven(line, record, header.len(), "the header") {
            return Err(refuse(why));
        }
        let n = record.len();
        if let Some(j) = (0..n).find(|&j| header[j].trim().is_empty() && !record[j].is_empty()) {
            return Err(refuse(format!(
                "line {line}: value {} has no column (its header cell is blank)",
                j + 1
            )));
        }
    }
    Ok(())
}

/// The columns of a view that records carry: every typed one, in schema order.
fn typed_columns(view: &GridView) -> Vec<usize> {
    (0..view.columns.len())
        .filter(|&c| typed(view.columns[c].kind))
        .collect()
}

/// The rows of a view as records' lines: the text of each of `cols`.
fn record_lines(view: &GridView, cols: &[usize]) -> Vec<Vec<String>> {
    view.rows
        .iter()
        .map(|r| cols.iter().map(|&c| r.cells[c].text.clone()).collect())
        .collect()
}

impl Session {
    /// The view's rows at the spans' positions, each once, in view order (one page per run of positions).
    pub(super) fn span_view(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        spans: &[Span],
    ) -> Result<GridView> {
        self.rows_at(list, filter, sort, labels, spans)?; // checks every span against the view
        let mut at: Vec<usize> = spans.iter().flat_map(|s| s.top..s.top + s.rows).collect();
        at.sort_unstable();
        at.dedup();
        let mut view = self.view_sorted(list, 0, 0, filter, sort, labels)?;
        for run in at.chunk_by(|a, b| a + 1 == *b) {
            view.rows.extend(
                self.view_sorted(list, run[0], run.len(), filter, sort, labels)?
                    .rows,
            );
        }
        Ok(view)
    }

    /// The rows at `spans` of the view as records: a header of the keys of every typed column (schema order), then one
    /// line per row in view order, as clipboard text.
    pub fn copy_records(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        spans: &[Span],
    ) -> Result<String> {
        let view = self.span_view(list, filter, sort, labels, spans)?;
        let cols = typed_columns(&view);
        let mut lines = vec![cols.iter().map(|&c| view.columns[c].key.clone()).collect()];
        lines.extend(record_lines(&view, &cols));
        Ok(format_tsv(&lines))
    }

    /// [`Session::copy_records`] as JSON: a list of objects, one a record, named by the same column keys in the same
    /// order. Pasted back it is the same records ([`Session::paste_records`] reads either).
    pub fn copy_records_json(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        spans: &[Span],
    ) -> Result<String> {
        let view = self.span_view(list, filter, sort, labels, spans)?;
        let cols = typed_columns(&view);
        let keys: Vec<String> = cols.iter().map(|&c| view.columns[c].key.clone()).collect();
        let kinds: Vec<_> = cols.iter().map(|&c| view.columns[c].kind).collect();
        Ok(format_json(&keys, &kinds, &record_lines(&view, &cols)))
    }

    /// Pastes records (clipboard text whose first line names this list's columns) over the rows at the spans of the
    /// view, or as new rows keyed as an inserted row is. Values go to typed, editable columns other than the fields
    /// that identify a row (`protected_fields`); the others are skipped, or refused when locked
    /// (`locked_note`). The header names each column once and every line fits it (`check_lines`). Over rows, n records
    /// fill n rows in view order, or one record fills every row. Every value is checked before anything is kept: a
    /// refusal names the record and column and changes nothing. One undo step. Returns the rows changed (over) or added (new).
    pub fn paste_records(
        &mut self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        text: &str,
        target: &RecordTarget,
    ) -> Result<usize> {
        self.require_editable()?;
        let columns = self.view_sorted(list, 0, 0, "", &[], None)?.columns;
        let keys: Vec<&str> = columns.iter().map(|c| c.key.as_str()).collect();
        let json = is_json(text);
        let mut clip = if json {
            json_lines(text)?
        } else {
            parse_tsv(text)
        };
        let wider = clip
            .first()
            .is_some_and(|header| self.of_wider_monsters(header, &columns));
        let mut cut = Vec::new();
        if wider {
            let header = clip[0].clone();
            let stays = |h: &String| {
                let column = columns
                    .iter()
                    .find(|c| c.key.eq_ignore_ascii_case(h.trim()));
                h.trim().is_empty() || column.is_some_and(|c| !self.shown_colour(c))
            };
            cut = self.cut_monsters(&header, &columns, clip.iter_mut().skip(1));
            // A line of another length stays so, and is refused below.
            for line in &mut clip {
                let mut at = 0..;
                line.retain(|_| at.next().and_then(|i| header.get(i)).is_none_or(stays));
            }
        }
        self.note = None;
        let Some((header, records)) = clip.split_first().filter(|(h, _)| is_header_row(h, &keys))
        else {
            return Err(refuse(if json {
                "the JSON records name none of this list's columns"
            } else {
                "the clipboard holds no records: its first line must name this list's columns"
            }));
        };
        let column = |name: &str| {
            keys.iter()
                .position(|k| k.eq_ignore_ascii_case(name.trim()))
        };
        let unknown: Vec<&str> = header
            .iter()
            .map(|h| h.trim())
            .filter(|h| !h.is_empty() && column(h).is_none())
            .collect();
        if !unknown.is_empty() {
            return Err(refuse(format!(
                "the records name columns this list does not have: {}",
                unknown.join(", ")
            )));
        }
        let mut named = Vec::new();
        for ci in header.iter().filter_map(|h| column(h)) {
            if named.contains(&ci) {
                return Err(refuse(format!(
                    "column {} appears twice in the header",
                    keys[ci]
                )));
            }
            named.push(ci);
        }
        if records.is_empty() {
            return Err(refuse("the clipboard names columns but holds no records"));
        }
        check_lines(header, records)?;
        // What numbers a row is its own, or given with a new one (`Session::pasted`): never written over it.
        let mut protected = self.protected_fields(list);
        protected.extend(self.number_columns(list).unwrap_or_default());
        protected.extend(self.place_column(list).map(|(field, _)| field));
        protected.extend(self.packed(list).iter().flat_map(|packed| packed.names));
        // (record cell, column) of every value that goes in.
        let fields: Vec<(usize, usize)> = header
            .iter()
            .enumerate()
            .filter_map(|(hi, h)| {
                let ci = column(h)?;
                let c = &columns[ci];
                (typed(c.kind)
                    && (c.editable || self.locked_note(list, &c.key).is_some())
                    && !protected.contains(&c.key.as_str()))
                .then_some((hi, ci))
            })
            .collect();
        let done = match target {
            RecordTarget::Over { spans } => {
                let view = self.span_view(list, filter, sort, labels, spans)?;
                let (n, m) = (records.len(), view.rows.len());
                if n != 1 && n != m {
                    return Err(refuse(format!(
                        "{n} records for {m} selected rows: select as many rows as records, or copy one record"
                    )));
                }
                let (mut edits, mut changed) = (Vec::new(), 0);
                for (i, row) in view.rows.iter().enumerate() {
                    let k = if n == 1 { 0 } else { i };
                    let row_edits =
                        self.record_edits(list, &columns, row, &records[k], &fields, k + 1)?;
                    changed += usize::from(!row_edits.is_empty());
                    edits.extend(row_edits);
                }
                if !edits.is_empty() {
                    self.commit(Edit::Group(edits))?;
                }
                Ok(changed)
            }
            RecordTarget::New { at } => {
                let mut applied = Vec::new();
                match self.add_records(list, *at, header, records, &columns, &fields, &mut applied)
                {
                    Ok(added) => self.record(Edit::Group(applied)).map(|()| added),
                    Err(e) => {
                        // Undone newest first, and counted: the document changed twice.
                        self.count(true);
                        self.apply(&Edit::Group(applied).inverse())?;
                        Err(e)
                    }
                }
            }
        };
        if wider && done.is_ok() {
            self.note = self.note.take().or(Some(monsters_left(&cut)));
        }
        done
    }

    /// Inserts one row per record from `at` (the end when `None`) and writes its values, applying each piece as it goes
    /// (counted: the view order cache keys on the revision) and keeping it in `applied`; stops at the first refusal.
    /// The records whose numbers are free go in first, so that no other one is given theirs; each goes to its own place.
    #[allow(clippy::too_many_arguments)]
    fn add_records(
        &mut self,
        list: &[Step],
        at: Option<usize>,
        header: &[String],
        records: &[Vec<String>],
        columns: &[ColumnView],
        fields: &[(usize, usize)],
        applied: &mut Vec<Edit>,
    ) -> Result<usize> {
        let first = at
            .unwrap_or(usize::MAX)
            .min(self.view_sorted(list, 0, 0, "", &[], None)?.count);
        let (mut others, mut whys) = (Vec::new(), Vec::new());
        for (k, record) in records.iter().enumerate() {
            let cell = |name: &str| {
                let mut names = header.iter();
                let at = names.position(|h| h.trim().eq_ignore_ascii_case(name))?;
                Some(record[at].clone())
            };
            let mut pasted = self.pasted(list, cell)?;
            match pasted.own.take() {
                Some(own) => {
                    let at = first + k - others.len();
                    self.add_record(
                        list,
                        at,
                        None,
                        Some(own),
                        (k, record),
                        columns,
                        fields,
                        applied,
                    )?;
                }
                None => {
                    whys.extend(pasted.why.take());
                    others.push((k, pasted));
                }
            }
        }
        let mut without = None;
        for (k, Pasted { like, shared, .. }) in others {
            let next = shared.map(|s| self.next_in(list, s)).transpose()?;
            let record = (k, &records[k]);
            self.add_record(
                list,
                first + k,
                like,
                next,
                record,
                columns,
                fields,
                applied,
            )?;
            without = without.or_else(|| self.without_code(list, first + k));
        }
        self.note = match &whys[..] {
            [] => None,
            [why, ..] if without.is_some() => without.map(|none| format!("{why}. {none}")),
            [why] => Some(format!("{why}: it got the next free one")),
            [why, ..] => Some(format!(
                "{} rows got the next free number: {why}, …",
                whys.len()
            )),
        };
        Ok(records.len())
    }

    /// Inserts the row of one record (`k`: its place among them) at `at` and writes its values.
    #[allow(clippy::too_many_arguments)]
    fn add_record(
        &mut self,
        list: &[Step],
        at: usize,
        like: Option<u64>,
        chosen: Option<Chosen>,
        (k, record): (usize, &Vec<String>),
        columns: &[ColumnView],
        fields: &[(usize, usize)],
        applied: &mut Vec<Edit>,
    ) -> Result<()> {
        let (index, insert) = self.insert_keyed(list, Some(at), None, like, chosen)?;
        self.apply_kept(insert, applied)?;
        let row = self
            .view_sorted(list, index, 1, "", &[], None)?
            .rows
            .pop()
            .ok_or_else(|| refuse(format!("the new row {index} is missing")))?;
        // A goods id another product of Episode 8's item mall has is not taken over: the new one keeps its own.
        let taken = |&&(hi, ci): &&(usize, usize)| {
            columns[ci].key == GOODS_ID
                && self.new_goods_id(list).is_ok_and(|id| id.is_some())
                && (record[hi].trim().parse().ok()).is_none_or(|id| {
                    let ids = self.scalars_of(list, GOODS_ID).unwrap_or_default();
                    ids.contains(&id)
                })
        };
        let fields: Vec<_> = fields.iter().filter(|f| !taken(f)).copied().collect();
        for edit in self.record_edits(list, columns, &row, record, &fields, k + 1)? {
            self.apply_kept(edit, applied)?;
        }
        Ok(())
    }

    fn apply_kept(&mut self, edit: Edit, applied: &mut Vec<Edit>) -> Result<()> {
        self.count(edit.moves_rows());
        self.apply(&edit)?;
        applied.push(edit);
        Ok(())
    }

    /// The edits that write `record`'s values (`fields`: record cell, column) into `row` of the list; a value equal to
    /// the cell's text is left out. `n` numbers the record (from 1) in a refusal.
    fn record_edits(
        &self,
        list: &[Step],
        columns: &[ColumnView],
        row: &RowView,
        record: &[String],
        fields: &[(usize, usize)],
        n: usize,
    ) -> Result<Vec<Edit>> {
        let mut edits = Vec::new();
        for &(hi, ci) in fields {
            // `check_lines` gave every record one value per header cell.
            match self.cell_edit(list, columns, row, ci, &record[hi]) {
                Ok(edit) => edits.extend(edit),
                Err(why) => return Err(refuse(format!("record {n}, {}: {why}", columns[ci].key))),
            }
        }
        Ok(edits)
    }

    /// The edit that writes `value` into column `ci` of `row` of the list, `None` when the cell already holds it; a
    /// refusal says why, without the column's name.
    pub(super) fn cell_edit(
        &self,
        list: &[Step],
        columns: &[ColumnView],
        row: &RowView,
        ci: usize,
        value: &str,
    ) -> std::result::Result<Option<Edit>, String> {
        let (col, cell) = (&columns[ci], &row.cells[ci]);
        if value == cell.text {
            return Ok(None);
        }
        if !typed(cell.kind) || !cell.editable {
            return Err(match self.locked_note(list, &col.key) {
                Some(why) => format!("locked: {why}"),
                None => format!("row {} cannot take a value here", row.label),
            });
        }
        let mut path = list.to_vec();
        path.push(row.step.clone());
        path.extend(col.step.clone());
        self.edit_for(&path, value).map(Some).map_err(|e| {
            // The cell's own refusal often starts with the field name already.
            let why = e.to_string();
            why.strip_prefix(&format!("{}: ", col.key))
                .map_or_else(|| why.clone(), str::to_owned)
        })
    }
}
