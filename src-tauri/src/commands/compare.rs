//! An open table beside another file of it (B5): what differs, and taking a line of it. The other file is read once, when
//! the comparison starts, and never written. What differs is looked for once for each revision of the table, outside the
//! lock on the open tables.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::tables::Session;
use studio_formats::tables::path::Path;
use studio_formats::tables::session::{ChangeKind, Changes, Differences};
use tauri::AppHandle;

use crate::commands::legacy_stage::{client, table_told};
use crate::commands::table_files::read_file;
use crate::commands::tables::{TableState, labels_read, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::file_io::shown;
use crate::legacy::compare::still;
use crate::state::AppState;
use crate::state::on_state;

/// What a table is compared with.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Other {
    File {
        path: PathBuf,
    },
    /// A table of an open old client, as it is now with what is not saved. `index` and `own`: the indexes that client and
    /// the table's own had when the two were compared, which the entry numbers are of ([`still`]).
    Entry {
        archive_id: u64,
        entry: usize,
        index: String,
        own: String,
    },
}

/// The other file of a comparison, as it was read.
pub struct Beside {
    /// Another for each start, so that a line is taken from the file it was shown of.
    run: u64,
    /// Read in the page its own table tells ([`Session::beside_in`]).
    other: Session,
    /// The page the open table had when the comparison started: it ends when the table is shown in another.
    page: &'static str,
    /// What was found last, by the number of the page that asked for it.
    found: Mutex<(u64, Option<Arc<Differences>>)>,
    asked: AtomicU64,
}

impl Beside {
    /// Keeps `found`, which the page numbered `asked` looked for, unless a later page's is kept.
    fn keep(&self, asked: u64, found: Arc<Differences>) {
        let mut held = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        if asked > held.0 {
            *held = (asked, Some(found));
        }
    }
}

static RUNS: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    pub name: String,
    pub run: u64,
    /// The code page the other file's texts are read as, when they hold letters that depend on it.
    pub code_page: Option<&'static str>,
}

/// Reads `other` for the comparison with the open table, in the place of the one before.
#[tauri::command]
pub async fn table_compare_start(
    app: AppHandle,
    table_id: u64,
    other: Other,
) -> CommandResult<Started> {
    on_state(&app, move |state| start(state, table_id, &other)).await
}

pub(crate) fn start(state: &AppState, table_id: u64, other: &Other) -> CommandResult<Started> {
    // The other file with the page its own table tells: its texts are shown in it, not in the open table's.
    let (name, (doc, theirs)) = match other {
        Other::File { path } => {
            let session = read_file(state, path)?.0;
            let page = session.code_page;
            (shown(path), (session.doc, page))
        }
        Other::Entry {
            archive_id,
            entry,
            index,
            own,
        } => {
            let archive = client(state, *archive_id)?;
            still(state, *archive_id, index)?;
            still(state, with_doc(state, table_id, |t| Ok(t.archive_id))?, own)?;
            let read = table_told(state, &archive, *archive_id, *entry)
                .map_err(|e| CommandError::new("invalid_data", e))?;
            let path = archive.pack.display_name(*entry);
            (format!("{path} of {}", shown(archive.pack.path())), read)
        }
    };
    let (other, own) = with_doc(state, table_id, |t| {
        Ok((
            t.session.beside_in(doc, theirs)?,
            t.session.code_page.label(),
        ))
    })?;
    let code_page = other.needs_code_page().then_some(theirs.label());
    let run = RUNS.fetch_add(1, Ordering::Relaxed);
    let beside = Beside {
        run,
        other,
        page: own,
        found: Mutex::default(),
        asked: AtomicU64::new(0),
    };
    let open: Vec<u64> = state.tables().keys().copied().collect();
    let mut held = lock(state);
    held.retain(|id, _| open.contains(id));
    held.insert(table_id, Arc::new(beside));
    Ok(Started {
        name,
        run,
        code_page,
    })
}

fn lock(state: &AppState) -> MutexGuard<'_, HashMap<u64, Arc<Beside>>> {
    state
        .compared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The comparison `run` of the table, with what was found last.
fn held(
    state: &AppState,
    table_id: u64,
    run: u64,
) -> CommandResult<(Arc<Beside>, Option<Arc<Differences>>)> {
    let held = lock(state).get(&table_id).cloned();
    let held =
        held.ok_or_else(|| CommandError::not_found("choose the file to compare with again"))?;
    if held.run != run {
        return Err(CommandError::new(
            "conflict",
            "another file was chosen since: look at its list",
        ));
    }
    let found = held.found.lock().unwrap_or_else(PoisonError::into_inner);
    let known = found.1.clone();
    drop(found);
    Ok((held, known))
}

/// Ends the comparison when the table is read another way than the other file was: their values no longer compare.
fn fits(state: &AppState, table_id: u64, session: &Session, held: &Beside) -> CommandResult<()> {
    if session.code_page.label() == held.page && session.still_beside_in(&held.other) {
        return Ok(());
    }
    stop(state, table_id);
    Err(CommandError::new(
        "conflict",
        "the table's code page or format changed, so this comparison ended: choose the file again",
    ))
}

/// A page of what differs: an added row is only in the open table, a removed one only in the other file.
#[tauri::command]
pub async fn table_compare(
    app: AppHandle,
    table_id: u64,
    run: u64,
    offset: usize,
    limit: usize,
) -> CommandResult<Changes> {
    on_state(&app, move |state| page(state, table_id, run, offset, limit)).await
}

pub(crate) fn page(
    state: &AppState,
    table_id: u64,
    run: u64,
    offset: usize,
    limit: usize,
) -> CommandResult<Changes> {
    let (held, known) = held(state, table_id, run)?;
    let labels = labels_read(state, table_id)?;
    let known = known.filter(|k| k.holds(offset, limit));
    let copy = with_doc(state, table_id, |doc| {
        let s = &doc.session;
        fits(state, table_id, s, &held)?;
        Ok(match known.filter(|k| k.revision() == s.revision()) {
            Some(known) => Ok(s.compare_with(&held.other, &known, offset, limit, &*labels)),
            // Numbered while the tables are held: a later number never is of an earlier state of the table.
            None => Err((
                held.asked.fetch_add(1, Ordering::Relaxed) + 1,
                s.for_changes(),
            )),
        })
    })?;
    let (asked, copy) = match copy {
        Ok(page) => return Ok(page),
        Err(copy) => copy,
    };
    let found = Arc::new(copy.differences(&held.other, offset));
    let page = copy.compare_with(&held.other, &found, offset, limit, &*labels);
    held.keep(asked, found);
    Ok(page)
}

/// Makes one line of the list read at revision `seen` as it is in the other file, as one undo step.
#[tauri::command]
pub async fn table_compare_use(
    app: AppHandle,
    table_id: u64,
    run: u64,
    seen: u64,
    kind: ChangeKind,
    path: Path,
) -> CommandResult<TableState> {
    on_state(&app, move |state| {
        take(state, table_id, run, seen, kind, &path)
    })
    .await
}

pub(crate) fn take(
    state: &AppState,
    table_id: u64,
    run: u64,
    seen: u64,
    kind: ChangeKind,
    path: &Path,
) -> CommandResult<TableState> {
    let (held, known) = held(state, table_id, run)?;
    with_edit(state, table_id, |doc| {
        fits(state, table_id, &doc.session, &held)?;
        (doc.session).use_from(&held.other, known.as_deref(), seen, kind, path)?;
        Ok(state_of(&doc.session))
    })
}

/// Ends the comparison.
#[tauri::command]
pub fn table_compare_stop(state: tauri::State<'_, AppState>, table_id: u64) {
    stop(&state, table_id);
}

pub(crate) fn stop(state: &AppState, table_id: u64) {
    lock(state).remove(&table_id);
}
