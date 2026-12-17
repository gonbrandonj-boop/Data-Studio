//! Copy, paste and clear of rectangular blocks, addressed by position in the filtered, sorted view of a list (what
//! the grid shows), so a block may span rows the grid never loaded.

use serde::{Deserialize, Serialize};

use super::{
    At, CellKind, Edit, GridView, Inline, LabelSource, Result, Scalar, Session, Step, Vector,
    as_shown, default_bits, refuse, resolve, show_scalar,
};
use crate::tables::clipboard::{format_tsv, parse_tsv};

/// A block of cells: `top` is a row of the view, `left` a column of `GridView.columns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub top: usize,
    pub left: usize,
    pub rows: usize,
    pub cols: usize,
}

/// `rows` positions from `top` in the filtered, sorted view of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub top: usize,
    pub rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    pub cleared: usize,
    pub skipped: usize,
}

/// Cells whose text can be typed (the others open a list or record, or have no editor).
pub(super) fn typed(kind: CellKind) -> bool {
    matches!(
        kind,
        CellKind::Integer
            | CellKind::Float
            | CellKind::Bool
            | CellKind::Utf8
            | CellKind::CodePage
            | CellKind::Numbers
    )
}

impl Session {
    /// The order of a list view (no row is built when it is cached), or why the path is not a list.
    fn list_order(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
    ) -> Result<std::sync::Arc<Vec<usize>>> {
        let (view, order) = self.view_page(list, 0, 0, filter, sort, labels)?;
        if !matches!(view.kind, "tables" | "structs" | "scalars" | "strings") {
            return Err(refuse("only lists have rows to map"));
        }
        Ok(order)
    }

    /// The document row of every view position the spans cover, each once, in view order.
    pub fn rows_at(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        spans: &[Span],
    ) -> Result<Vec<usize>> {
        let order = self.list_order(list, filter, sort, labels)?;
        let mut taken = vec![false; order.len()];
        for span in spans {
            let end = span
                .top
                .checked_add(span.rows)
                .filter(|&e| e <= order.len());
            let Some(end) = end else {
                return Err(refuse(format!(
                    "the rows {} to {} are past the {} rows the view shows",
                    span.top,
                    span.top.saturating_add(span.rows),
                    order.len()
                )));
            };
            taken[span.top..end].fill(true);
        }
        Ok(order
            .iter()
            .zip(taken)
            .filter_map(|(&row, t)| t.then_some(row))
            .collect())
    }

    /// Each document row's position in the view; `None` when the filter hides it or the list has no such row.
    pub fn positions_of(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        rows: &[usize],
    ) -> Result<Vec<Option<usize>>> {
        let order = self.list_order(list, filter, sort, labels)?;
        let at: std::collections::HashMap<usize, usize> =
            order.iter().enumerate().map(|(p, &r)| (r, p)).collect();
        Ok(rows.iter().map(|r| at.get(r).copied()).collect())
    }

    /// The rows of `block` as the view shows them, with the schema column of each block column (`columns` lists the
    /// displayed columns in display order; empty means every column in schema order), or why the block does not fit.
    #[allow(clippy::too_many_arguments)]
    fn block_view(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        block: Block,
        columns: &[usize],
    ) -> Result<(GridView, Vec<usize>)> {
        let view = self.view_sorted(list, block.top, block.rows, filter, sort, labels)?;
        if !matches!(view.kind, "tables" | "structs" | "scalars" | "strings") {
            return Err(refuse("only lists take blocks"));
        }
        if view.rows.len() < block.rows {
            return Err(refuse(format!(
                "the block needs {} rows from row {} but the list shows only {}",
                block.rows, block.top, view.matched
            )));
        }
        let shown = if columns.is_empty() {
            view.columns.len()
        } else {
            columns.len()
        };
        let Some(end) = block.left.checked_add(block.cols) else {
            return Err(refuse("the block's columns run past the end of the list"));
        };
        if end > shown {
            return Err(refuse(format!(
                "the block needs columns {} to {} but the list has {}",
                block.left, end, shown
            )));
        }
        let map: Vec<usize> = (block.left..end)
            .map(|d| if columns.is_empty() { d } else { columns[d] })
            .collect();
        if let Some(&i) = map.iter().find(|&&i| i >= view.columns.len()) {
            return Err(refuse(format!(
                "the block names column {i} but the list has {}",
                view.columns.len()
            )));
        }
        Ok((view, map))
    }

    fn cell_path(list: &[Step], view: &GridView, r: usize, c: usize) -> Vec<Step> {
        let mut path = list.to_vec();
        path.push(view.rows[r].step.clone());
        path.extend(view.columns[c].step.clone());
        path
    }

    /// The cells of `block` as tab-separated clipboard text (a list cell gives its summary).
    pub fn copy_block(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        block: Block,
        columns: &[usize],
    ) -> Result<String> {
        let (view, map) = self.block_view(list, filter, sort, labels, block, columns)?;
        let rows: Vec<Vec<String>> = view
            .rows
            .iter()
            .map(|r| map.iter().map(|&c| r.cells[c].text.clone()).collect())
            .collect();
        Ok(format_tsv(&rows))
    }

    /// Pastes clipboard `text` into the view: one value fills the whole `selection`, a larger block lands at its top
    /// left with its own size. Every target is checked first; the first refusal is returned and nothing changes.
    /// One undo step. Returns the number of cells changed.
    #[allow(clippy::too_many_arguments)]
    pub fn paste_block(
        &mut self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        selection: Block,
        text: &str,
        columns: &[usize],
    ) -> Result<usize> {
        self.require_editable()?;
        let clip = parse_tsv(text);
        let width = clip.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return Err(refuse("the clipboard holds nothing to paste"));
        }
        let single = clip.len() == 1 && width == 1;
        let block = if single {
            selection
        } else {
            Block {
                rows: clip.len(),
                cols: width,
                ..selection
            }
        };
        let (view, map) = self.block_view(list, filter, sort, labels, block, columns)?;
        let mut edits = Vec::new();
        for r in 0..block.rows {
            for c in 0..block.cols {
                let value = if single {
                    &clip[0][0]
                } else if let Some(v) = clip[r].get(c) {
                    v
                } else {
                    continue;
                };
                let (row, col) = (&view.rows[r], &view.columns[map[c]]);
                let cell = &row.cells[map[c]];
                // The cell's own refusal often starts with the field name already.
                let fail = |why: String| {
                    let why = why.strip_prefix(&format!("{}: ", col.key)).unwrap_or(&why);
                    refuse(format!("row {}, {}: {why}", row.label, col.key))
                };
                if !typed(cell.kind) || !cell.editable || !col.editable {
                    return Err(fail(match self.locked_note(list, &col.key) {
                        Some(why) => format!("locked: {why}"),
                        None => "this cell cannot be pasted into".to_owned(),
                    }));
                }
                if *value == cell.text {
                    continue;
                }
                if block.rows * block.cols > 1 {
                    self.refuse_key_copy(list, &col.key)
                        .map_err(|e| fail(e.to_string()))?;
                }
                let path = Self::cell_path(list, &view, r, map[c]);
                edits.push(
                    self.edit_for(&path, value)
                        .map_err(|e| fail(e.to_string()))?,
                );
            }
        }
        let count = edits.len();
        if count > 0 {
            self.commit(Edit::Group(edits))?;
        }
        Ok(count)
    }

    /// Resets the cells of `block`: numbers to their field's default, text and variable-length number lists to
    /// empty. Read-only, list, record and fixed-length cells are skipped and counted, and so are the fields that
    /// identify the rows (`protected_fields`: a key changes only by typing a new one); a block of those only, or
    /// of locked columns only (`locked_note`), is refused, saying why. One undo step; with nothing to clear there is no
    /// undo entry.
    #[allow(clippy::too_many_arguments)]
    pub fn clear_block(
        &mut self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        block: Block,
        columns: &[usize],
    ) -> Result<Cleared> {
        self.require_editable()?;
        let (view, map) = self.block_view(list, filter, sort, labels, block, columns)?;
        let protected = self.protected_fields(list);
        let keys: Vec<&str> = map
            .iter()
            .map(|&c| view.columns[c].key.as_str())
            .filter(|k| protected.contains(k))
            .collect();
        if !keys.is_empty() && keys.len() == map.len() {
            return Err(refuse(format!(
                "Nothing cleared: the rows are identified by {}; type a new value to change one",
                keys.join(", ")
            )));
        }
        let locked = map.iter().map(|&c| &view.columns[c].key);
        let locked: Option<Vec<_>> = locked.map(|k| self.locked_note(list, k)).collect();
        if let Some(why) = locked.as_ref().and_then(|l| l.first()) {
            return Err(refuse(format!("Nothing cleared, locked: {why}")));
        }
        let mut edits = Vec::new();
        let mut skipped = 0;
        for r in 0..block.rows {
            for &c in &map {
                let (col, cell) = (&view.columns[c], &view.rows[r].cells[c]);
                if !typed(cell.kind)
                    || !cell.editable
                    || !col.editable
                    || protected.contains(&col.key.as_str())
                {
                    skipped += 1;
                    continue;
                }
                let path = Self::cell_path(list, &view, r, c);
                let empty = match cell.kind {
                    CellKind::Integer | CellKind::Float | CellKind::Bool => {
                        self.default_text(&path)?
                    }
                    _ => String::new(),
                };
                if empty == cell.text {
                    continue;
                }
                match self.edit_for(&path, &empty) {
                    Ok(edit) => edits.push(edit),
                    // A list that must keep its length refuses to become empty.
                    Err(_) if cell.kind == CellKind::Numbers => skipped += 1,
                    Err(e) => return Err(e),
                }
            }
        }
        let cleared = edits.len();
        if cleared > 0 {
            self.commit(Edit::Group(edits))?;
        }
        Ok(Cleared { cleared, skipped })
    }

    /// The text of the default of the number at `path`.
    fn default_text(&self, path: &[Step]) -> Result<String> {
        Ok(match resolve(self.schema(), &self.doc.root, path)? {
            At::Slot(t, i) => {
                let object = self.schema().object(t.object)?;
                let field = &object.fields[i];
                let default = Scalar::new(field.ty.base, default_bits(field));
                show_scalar(as_shown(self.field_kind(object, field), default))
            }
            At::Bytes(_, Inline::Scalar(b)) => show_scalar(Scalar::new(b, 0)),
            At::Element(Vector::Scalars { base, .. }, _) => show_scalar(Scalar::new(*base, 0)),
            _ => return Err(refuse("that value is not a number")),
        })
    }
}
