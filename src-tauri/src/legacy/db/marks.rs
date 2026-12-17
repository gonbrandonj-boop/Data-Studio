//! An open client table's values marked beside the old server's database: the same there, or not. The database's table
//! is read once per connection ([`super::sync::Pair`]) and kept with the open document, so the grid, the form and a
//! typed value are compared with what was read, and nothing waits for the database.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use studio_formats::server_link::{Held, Link as Paired, Rows};
use studio_formats::tables::session::GridView;
use studio_formats::tables::{Session as Table, Step};

use super::sync::{Pair, client_of, refuse, whole_in};
use super::{browse, lock};
use crate::commands::tables::with_doc;
use crate::error::CommandResult;
use crate::legacy::monster_ex::unmatched;
use crate::legacy::setup::Connection;
use crate::state::AppState;

/// The rows read while the table is held.
const PART: usize = 1000;

/// The database's side of an open table, and how often it was asked for: the last asked is the one kept.
#[derive(Default)]
pub struct Kept {
    asked: u64,
    side: Option<Arc<Side>>,
    /// The number of the list's first row in the database ([`Paired::first_row`]), and the table's revision it was
    /// found at.
    first: Mutex<Option<(u64, Option<usize>)>>,
}

struct Side {
    paired: Paired,
    /// Which of the paired columns the database has.
    has: Vec<bool>,
    rows: Rows,
    table: String,
    connection: Connection,
    /// The window's count of saves and connects when it was read.
    stamp: u64,
}

/// What the marks say of the whole table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Marks {
    pub table: String,
    pub database: String,
    pub differ: usize,
    /// The client's rows the database lacks: not compared.
    pub missing: usize,
}

/// Marks the client table `table_id` beside connection `index` of its client, or takes its marks away (`None`). What
/// was read at `stamp` from the same connection is kept and only counted again. `None`: no marks, or a later call's.
pub(crate) fn read(
    state: &AppState,
    table_id: u64,
    index: Option<usize>,
    stamp: u64,
) -> CommandResult<Option<Marks>> {
    let (id, schema_id) = client_of(state, table_id)?;
    let open = match index {
        Some(index) => super::opened(state, id, index),
        None => {
            with_doc(state, table_id, |doc| {
                doc.database.asked += 1;
                doc.database.side = None;
                Ok(())
            })?;
            return Ok(None);
        }
    };
    let (asked, kept) = with_doc(state, table_id, |doc| {
        let kept = &mut doc.database;
        kept.asked += 1;
        let (connection, _) = open.as_ref().map_err(|e| {
            kept.side = None;
            e.clone()
        })?;
        kept.side = (kept.side.take()).filter(|s| s.stamp == stamp && &s.connection == connection);
        Ok((kept.asked, kept.side.clone()))
    })?;
    let side = match kept {
        Some(side) => side,
        None => {
            let (connection, session) = open?;
            let session = &mut lock(&session);
            let pair = Pair::of(session, &schema_id, whole_in(state, table_id)?)?;
            let rows = browse::rows(session, &pair.table, &pair.columns)?;
            let rows = (pair.paired.server(&pair.csv(&rows)))
                .map_err(|e| refuse(format!("{}: {e}", pair.table)))?;
            let has = (pair.paired.columns.iter())
                .map(|c| pair.column(&c.server).is_some())
                .collect();
            Arc::new(Side {
                has,
                rows,
                table: pair.table,
                paired: pair.paired,
                connection,
                stamp,
            })
        }
    };
    // The rows are read in parts, so nothing else waits long for the table, and compared beside it; all again when it was
    // edited meanwhile.
    'again: loop {
        let mut client = Rows::default();
        let (mut at, mut read_at) = (0, None);
        loop {
            let part = with_doc(state, table_id, |doc| {
                let s = &doc.session;
                if doc.database.asked != asked {
                    return Ok(None);
                }
                let (revision, first) = match read_at {
                    Some(read_at) => read_at,
                    None => {
                        let now = s.revision();
                        let Some(first) = side.paired.first_row(&s.doc, &side.rows)? else {
                            // Kept, without marks: an edit of the list may settle it.
                            doc.database.keep(asked, &side, (now, None), now);
                            return Err(unmatched("the database"));
                        };
                        (now, first)
                    }
                };
                read_at = Some((revision, first));
                let fits = revision == s.revision();
                let part = at..at + PART;
                let more = fits
                    && (side.paired).client_part(&s.doc, s.code_page, first, part, &mut client)?;
                Ok(Some((fits, more)))
            })?;
            match part {
                None => return Ok(None),
                Some((false, _)) => continue 'again,
                Some((true, false)) => break,
                Some((true, true)) => {
                    at += PART;
                    // A lock taken again at once is never handed to one that waits for it.
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        let (differ, missing) = side.paired.tally(&client, &side.rows, &side.has);
        let kept = with_doc(state, table_id, |doc| {
            let now = doc.session.revision();
            Ok(read_at
                .is_some_and(|(at, first)| doc.database.keep(asked, &side, (at, Some(first)), now)))
        })?;
        if kept {
            return Ok(Some(Marks {
                table: side.table.clone(),
                database: side.connection.database.clone(),
                differ,
                missing,
            }));
        }
    }
}

impl Kept {
    /// Keeps `side` for the call `asked`, unless a later one came or the table moved on from the revision in `first`.
    fn keep(
        &mut self,
        asked: u64,
        side: &Arc<Side>,
        first: (u64, Option<usize>),
        now: u64,
    ) -> bool {
        let fits = self.asked == asked && first.0 == now;
        if fits {
            self.side = Some(Arc::clone(side));
            self.first = Mutex::new(Some(first));
        }
        fits
    }

    /// The number of the list's first row in the database of `side`; `None` when it cannot be told.
    fn first(&self, session: &Table, side: &Side) -> Option<usize> {
        let mut found = self.first.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((revision, first)) = *found
            && revision == session.revision()
        {
            return first;
        }
        let first = side.paired.first_row(&session.doc, &side.rows).ok()?;
        *found = Some((session.revision(), first));
        first
    }

    /// Marks the cells of `view` that pair with a value of the database.
    pub(crate) fn mark(&self, session: &Table, list: &[Step], view: &mut GridView) {
        let Some(side) = self.side.as_deref().filter(|s| s.paired.shows(list)) else {
            return;
        };
        let Some(number) = self.first(session, side) else {
            return;
        };
        let first = side.paired.first_only(list);
        for shown in view.rows.iter_mut().filter(|r| !first || r.index == 0) {
            let Some(row) = session.row(list, shown.index) else {
                continue;
            };
            let beside = side.paired.beside(
                &session.doc.schema,
                number + shown.index,
                row,
                session.code_page,
                &side.rows,
                &side.has,
            );
            for b in beside {
                let at = view.columns.iter().position(|c| c.key == b.column);
                if let Some(cell) = at.and_then(|at| shown.cells.get_mut(at)) {
                    cell.agrees = Some(b.agrees);
                    cell.server = b.text;
                    cell.server_whole = b.whole;
                }
            }
        }
    }
}

/// What the database kept with the table has for the rows `rows` of `list`, or for all of them; nothing without marks.
pub(crate) fn values(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: Option<usize>,
) -> CommandResult<Vec<Vec<Held>>> {
    with_doc(state, table_id, |doc| {
        let s = &doc.session;
        let side = doc.database.side.as_deref();
        let Some(side) = side.filter(|x| x.paired.shows(list)) else {
            return Ok(Vec::new());
        };
        let Some(number) = doc.database.first(s, side) else {
            return Ok(Vec::new());
        };
        let count = if side.paired.first_only(list) {
            1
        } else {
            usize::MAX
        };
        let rows = row.map_or(0..count, |r| r..r.saturating_add(1));
        Ok(rows
            .map_while(|at| Some((at, s.row(list, at)?)))
            .map(|(at, row)| {
                side.paired.held(
                    &s.doc.schema,
                    number + at,
                    row,
                    s.code_page,
                    &side.rows,
                    &side.has,
                )
            })
            .collect())
    })
}
