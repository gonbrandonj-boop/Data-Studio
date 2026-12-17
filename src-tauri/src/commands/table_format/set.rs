//! A client's table changed into Episode 8's format of several files (its `BinarySData`, or its
//! quests with their six text files) goes into its own client over the client's files of those names, as one change of
//! its list (the paired stage of a client's files): Undo takes every file back, and when any file is refused none
//! is staged. The files are those the new-file path writes over a folder of the same files, each read again in its form and compared with
//! the table before it is staged ([`episode::change`]).

use studio_formats::crypto::sha256;
use studio_formats::sdata::Kind;
use studio_formats::sdata::episode::{self, Change};
use studio_formats::tables::Issue;

use super::{FormatResult, files_named, invalid, shown};
use crate::commands::tables::{StageResult, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes_table::{self, ClientSet};
use crate::legacy::tables::{Part, stage_files};
use crate::state::AppState;

/// The client's folder of `kind`'s files of Episode 8: the game reads its quests from `Npc`'s pair.
fn folder_of(kind: Kind) -> &'static str {
    match kind {
        Kind::NpcQuest => "Npc",
        _ => "BinarySData",
    }
}

/// What the format `target` written over Episode 8's own files replaces in a client, in words; `None` for a format with
/// no such files, which replaces the table's own.
pub(super) fn replaces(kind: Kind, target: &str) -> Option<String> {
    let names = episode::base_of(kind, target);
    let folder = folder_of(kind);
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("Data\\{folder}\\{one}")),
        _ => Some(format!("Data\\{folder}\\{}", files_named(&names))),
    }
}

/// The client table `table_id` (its entry's bytes `was`, its own with its edits `own`) changed into `kind`'s format
/// `target` of several files, staged into its client over the client's own files of those names; on a dry run, only
/// what it would lose and fill in.
pub(super) fn into_client(
    state: &AppState,
    table_id: u64,
    (kind, target): (Kind, &str),
    (was, own): (&[u8], &[u8]),
    dry: bool,
) -> CommandResult<FormatResult> {
    let names = episode::base_of(kind, target);
    let why = format!(
        "this format is Episode 8's {}, and it goes into a client only over the client's own files of those names. \
         Nothing was staged: save it as new files",
        files_named(&names)
    );
    let Some(set) = changes_table::client_files(state, table_id, folder_of(kind), &names, &why)?
    else {
        return Err(invalid(
            "this table is not an old client's: save it as new files",
        ));
    };
    let base: Vec<(String, Vec<u8>)> = (set.files.iter())
        .map(|f| (f.name.clone(), f.bytes.clone()))
        .collect();
    let source = [(kind.file_name().to_owned(), own.to_vec())];
    // The DB writers keep each base file's own envelope, so `None` gives the new-file path's bytes.
    let change = episode::change(kind, &source, target, None, &base).map_err(|e| {
        let e = CommandError::from(e);
        let over = replaces(kind, target).unwrap_or_default();
        let words = format!(
            "{} (into this client over its {over}). Nothing was staged",
            e.message
        );
        CommandError::new(e.code, words)
    })?;
    if dry {
        return Ok(shown(&change, Vec::new(), None));
    }
    let (parts, changed) = parts_of(&set, &change, was)?;
    let id = set.id;
    unsaved_elsewhere(
        state,
        table_id,
        &set,
        &replaces(kind, target).unwrap_or_default(),
    )?;
    let staged = stage_files(state, id, parts)?;
    let note = |message: String| Issue {
        severity: "warning",
        message,
        path: Vec::new(),
    };
    let mut warnings = Vec::new();
    let added = staged.is_some();
    match staged {
        Some(view) => warnings.extend(view.note.map(note)),
        None => warnings.push(note(format!(
            "{} {} these values already: nothing was added to the change list.",
            replaces(kind, target).unwrap_or_default(),
            if names.len() > 1 { "hold" } else { "holds" }
        ))),
    }
    if added && set.episode != Some(8) {
        // Allowed, said.
        warnings.push(note(
            "This client's data.sah is not known as Episode 8's: its game may read these files in another form, or not \
             at all."
                .to_owned(),
        ));
    }
    tracing::info!(
        "table changed into another format and staged in its old client's change list as one change: {}",
        changed
            .iter()
            .map(|f| f.shown.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let result = StageResult {
        state: with_doc(state, table_id, |doc| Ok(state_of(&doc.session)))?,
        size: changed.iter().map(|f| f.size).sum(),
        warnings,
        files: changed.iter().map(|f| f.name.clone()).collect(),
        tables: Vec::new(),
    };
    let mut made = shown(&change, Vec::new(), None);
    made.staged = Some(result);
    made.added = added;
    made.own_kept = !changed.iter().any(|f| f.entry == set.entry);
    Ok(made)
}

/// Refused, naming them, when tabs other than `table_id` hold unsaved edits of the client's files of `set`
/// (`over` in words): replaced under them, those edits could only be typed again. Tables alone open these files.
fn unsaved_elsewhere(
    state: &AppState,
    table_id: u64,
    set: &ClientSet,
    over: &str,
) -> CommandResult<()> {
    let tabs: Vec<String> = (state.tables().iter())
        .filter(|&(&t, d)| t != table_id && d.archive_id == set.id && d.file.is_none())
        .filter(|(_, d)| d.session.dirty() && set.files.iter().any(|f| f.entry == d.entry))
        .map(|(_, d)| d.title.clone())
        .collect();
    match tabs.is_empty() {
        true => Ok(()),
        false => Err(invalid(format!(
            "unsaved edits are open in {}, on this client's {over}: save or close them first. Nothing was staged",
            tabs.join(", ")
        ))),
    }
}

/// A client's file a change gives new bytes: its entry, its name, its path as the change list shows it and its new size.
struct Changed {
    entry: usize,
    name: String,
    shown: String,
    size: usize,
}

/// The parts the paired stage takes for `change`'s files over the client's `set`: each over the client's file of
/// its name, which must be as it was read; with the table's own entry `was`, unchanged, when the set does not hold it,
/// so a table whose file changed meanwhile stages nothing. Also the client's files that change, with their new bytes.
fn parts_of(
    set: &ClientSet,
    change: &Change,
    was: &[u8],
) -> CommandResult<(Vec<Part>, Vec<Changed>)> {
    let mut parts = Vec::new();
    let mut changed = Vec::new();
    for output in &change.outputs {
        let Some(file) = (set.files.iter()).find(|f| f.name.eq_ignore_ascii_case(&output.name))
        else {
            return Err(invalid(format!(
                "{} is no file this format goes over in a client: nothing was staged",
                output.name
            )));
        };
        if file.entry == set.entry && file.bytes != was {
            return Err(invalid(format!(
                "{} is not the file this table was opened from any more: nothing was staged",
                file.shown
            )));
        }
        if output.bytes != file.bytes {
            changed.push(Changed {
                entry: file.entry,
                name: file.name.clone(),
                shown: file.shown.clone(),
                size: output.bytes.len(),
            });
        }
        parts.push(Part {
            entry: file.entry,
            was: sha256(&file.bytes),
            bytes: output.bytes.clone(),
        });
    }
    if !parts.iter().any(|p| p.entry == set.entry) {
        parts.push(Part {
            entry: set.entry,
            was: sha256(was),
            bytes: was.to_vec(),
        });
    }
    Ok((parts, changed))
}
