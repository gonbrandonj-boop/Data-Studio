//! Find next: the next cell of a list view that holds a word of the filter, in the order the grid shows.

use super::{LabelSource, Result, Session, Step, refuse};

/// Rows read per page of the view.
const PAGE: usize = 300;

impl Session {
    /// The next cell after `from` (before it with `back`; from the first cell when `None`) whose text or label holds
    /// one of the filter's plain words, as (view position, display column). Rows run in view order, cells in the
    /// order of `columns` (indexes of `GridView.columns`; empty = schema order). The scan wraps once and never
    /// returns `from` itself; `None` when no other cell matches.
    #[allow(clippy::too_many_arguments)]
    pub fn find_cell(
        &self,
        list: &[Step],
        filter: &str,
        sort: &[(&str, bool)],
        labels: Option<&dyn LabelSource>,
        columns: &[usize],
        from: Option<(usize, usize)>,
        back: bool,
    ) -> Result<Option<(usize, usize)>> {
        let first = self.view_sorted(list, 0, PAGE, filter, sort, labels)?;
        if !matches!(first.kind, "tables" | "structs" | "scalars" | "strings") {
            return Err(refuse("only lists can be searched"));
        }
        if first.search.is_empty() {
            return Err(refuse("type a word in the filter to find it"));
        }
        let cols: Vec<usize> = if columns.is_empty() {
            (0..first.columns.len()).collect()
        } else {
            columns.to_vec()
        };
        if let Some(c) = cols.iter().find(|&&c| c >= first.columns.len()) {
            return Err(refuse(format!(
                "column {c} is past the {} the list has",
                first.columns.len()
            )));
        }
        let (width, total) = (cols.len(), first.matched * cols.len());
        let words = first.search.clone();
        let start = from
            .filter(|&(r, d)| r < first.matched && d < width)
            .map(|(r, d)| r * width + d);
        let (steps, mut at) = match start {
            Some(s) => (total.saturating_sub(1), s),
            None => (total, if back { 0 } else { total.saturating_sub(1) }),
        };
        let mut page = (0, first);
        for _ in 0..steps {
            at = if back {
                (at + total - 1) % total
            } else {
                (at + 1) % total
            };
            let (row, d) = (at / width, at % width);
            if row / PAGE != page.0 {
                let v = self.view_sorted(list, row / PAGE * PAGE, PAGE, filter, sort, labels)?;
                page = (row / PAGE, v);
            }
            let Some(cell) = page.1.rows.get(row % PAGE).map(|r| &r.cells[cols[d]]) else {
                continue;
            };
            let holds = |t: &str| {
                let t = t.to_lowercase();
                words.iter().any(|w| t.contains(w.as_str()))
            };
            if holds(&cell.text) || cell.label.as_deref().is_some_and(holds) {
                return Ok(Some((row, d)));
            }
        }
        Ok(None)
    }
}
