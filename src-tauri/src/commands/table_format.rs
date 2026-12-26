//! An open old table saved in another episode's format ([`episode`]). The dialog asks
//! first with `dry`: the whole change runs in memory, nothing is written, and it shows what the format cannot hold and
//! what it fills in. Then the files are written as new ones ([`write_outputs`]: never over a file, never into a client,
//! key or install folder, never an open table's file), or the table's own client entry is replaced as one change of its
//! list ([`changes_table::stage_converted`]). The table, its edits and its file never change. A new
//! file's Undo removes exactly the files that change wrote, while they are as written and no tab has them open.
//!
//! Episode 8's BinarySData items, skills and monsters (DBItemData, DBSkillData, DBNpcSkillData or DBMonsterData with its
//! text file, opened from the disk) are a source too, and so is a client's, read with its text file
//! (as the same files from the disk, to new files). As a target they are seven files written over the ones
//! of a folder the user chooses ([`episode::base_of`]) as new files, or, from a client's table, over its client's own
//! files of those names as one change of its list ([`set`]). EP6's `Skill4.SData` and `Skill5.SData` are skill
//! tables from a client too ([`Kind::of_file`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::episode::{self, Change};
use studio_formats::sdata::{Kind, Output, envelope};
use studio_formats::tables::TableDocument;
use studio_formats::tables::text::CodePage;
use tauri::State;

use super::archive::canonical;
use super::table_files::FileFormat;
use super::tables::{StageResult, with_doc};
use super::working::same_file;
use crate::error::{CommandError, CommandResult};
use crate::file_io::write_new as write_file;
use crate::legacy::changes_table;
use crate::project::{comparable, refuse_export_into};
use crate::state::AppState;

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// A format the table can be saved in.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatTarget {
    pub id: &'static str,
    pub label: String,
    pub file: &'static str,
    /// Said beside it (a layout no sample proves).
    pub note: Option<&'static str>,
    /// The files of a folder the user chooses it is written over (Episode 8's BinarySData); none for most.
    pub base: Vec<String>,
    /// What "Into this client" replaces when that is not the table's own file: the client's own files of a target of
    /// several files; none for others.
    pub replaces: Option<String>,
    /// A new file of it can be written encrypted or not ([`either`]): whether it is by default (the target episode's
    /// envelope); `None` when it has no such choice.
    pub sealed: Option<bool>,
}

/// The formats of an open table, and whether it can go into its own client as one change.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatTargets {
    pub targets: Vec<FormatTarget>,
    /// The client's file the table is, when it is an old client's table (`Item\Item.SData`).
    pub client: Option<String>,
}

/// Where a changed table goes.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FormatTo {
    /// New files in `dir` (none on a dry run); `base`, the folder of the files a target of several files is written over.
    NewFile {
        dir: Option<PathBuf>,
        base: Option<PathBuf>,
    },
    /// One Replace of the table's own entry in its client's change list; for a target over Episode 8's own files (Task
    /// 33x), a Replace of each of the client's files of those names, as one change.
    Client,
    /// The same, made over the file of the table's name in the folder `base` (an `.ITM` file's IT2).
    ClientOver { base: PathBuf },
}

/// A file a change wrote, as its Undo checks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WrittenFile {
    pub path: PathBuf,
    pub sha256: String,
}

/// One field of a record in a change of format (`episode::Fared`), as the review lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldFared {
    pub what: String,
    /// `dropped`, `cut`, `filled`, `mapped`, `moved` or `copied`.
    pub fate: &'static str,
    /// What a row is: `item`, `skill level`.
    pub unit: &'static str,
    /// The rows of the table, and those of them whose value is not kept.
    pub rows: usize,
    pub changed: usize,
}

/// `fields` for the page, the worst first and each fate in the record's order.
pub(crate) fn fared(fields: &[episode::Fared]) -> Vec<FieldFared> {
    let word = |fate| match fate {
        episode::Fate::Dropped => "dropped",
        episode::Fate::Cut => "cut",
        episode::Fate::Filled => "filled",
        episode::Fate::Mapped => "mapped",
        episode::Fate::Moved => "moved",
        episode::Fate::Copied => "copied",
    };
    let mut sorted: Vec<&episode::Fared> = fields.iter().collect();
    sorted.sort_by_key(|f| f.fate);
    let shown = |f: &episode::Fared| FieldFared {
        what: f.what.clone(),
        fate: word(f.fate),
        unit: f.unit,
        rows: f.rows,
        changed: f.changed,
    };
    sorted.into_iter().map(shown).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatResult {
    /// What the format cannot hold, a line each ("Not kept").
    pub lost: Vec<String>,
    /// What it fills in, with the value and why ("Filled in").
    pub filled: Vec<String>,
    /// The format is the table's own: only the envelope may change.
    pub same: bool,
    /// What becomes of each field of a record, the worst first; none where the table has no such account.
    pub fields: Vec<FieldFared>,
    pub written: Vec<WrittenFile>,
    pub staged: Option<StageResult>,
    /// A change was added to the client's change list (`staged` holds its warnings, or why none was added).
    pub added: bool,
    /// The table took the staged file as its own: its Save goes on from it.
    pub taken: bool,
    /// The change went over other files of the client, not the table's own, whose Save goes on.
    pub own_kept: bool,
}

/// The files changes of format wrote in this run of the studio: Undo removes no other.
static WRITTEN: Mutex<Vec<WrittenFile>> = Mutex::new(Vec::new());

/// The table `table_id` is: an old client's (its file's name, the entry's bytes, the table's own with its edits), or
/// files (each named, as the table writes them with its edits): on the disk, or Episode 8's BinarySData read in its
/// client.
enum Source {
    Client {
        file: String,
        was: Vec<u8>,
        own: Vec<u8>,
    },
    File {
        files: Vec<(String, Vec<u8>)>,
    },
}

/// The files of the open table `table_id` as a save would write them now: the data file, then its texts.
pub(crate) fn files(state: &AppState, table_id: u64) -> CommandResult<Vec<(String, Vec<u8>)>> {
    match source(state, table_id)?.1 {
        Source::File { files } => Ok(files),
        Source::Client { file, own, .. } => Ok(vec![(file, own)]),
    }
}

fn source(state: &AppState, table_id: u64) -> CommandResult<(Kind, Source)> {
    if let Some(changes_table::ClientBytes {
        file,
        was,
        own,
        texts,
    }) = changes_table::client_bytes(state, table_id)?
    {
        let name = file.rsplit(['\\', '/']).next().unwrap_or_default();
        // Episode 8's BinarySData read in its client, with the text file it was read with, is the
        // files the same table from the disk is: its data file by its format's name, then that text file. Its quests'
        // name is also the old clients': those are theirs unless read with their text file (the name alone is
        // matched, so any code page does).
        let ep8 = Ep8Format::of_name(name, CodePage::default())
            .filter(|(f, text)| !text && (f.data != "NpcQuest" || texts.is_some()));
        if let Some((format, _)) = ep8 {
            let kind = switch::ep8_kind(format).ok_or_else(|| invalid(no_format(name)))?;
            let mut files = vec![(format!("{}.SData", format.data), own)];
            files.extend(texts);
            return Ok((kind, Source::File { files }));
        }
        let Some(kind) = Kind::of_file(name) else {
            return Err(invalid(no_format(name)));
        };
        return Ok((kind, Source::Client { file, was, own }));
    }
    with_doc(state, table_id, |doc| {
        let Some(file) = &doc.file else {
            return Err(invalid(no_format(&doc.title)));
        };
        let table = || -> CommandResult<TableDocument> {
            let table = doc.session.save_bytes(&file.layouts)?;
            Ok(TableDocument::decode(&table, &file.layouts)?)
        };
        let named = |path: &Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        // After a change of format in place, the table as its save writes it now.
        match file.now(&doc.session) {
            (FileFormat::SData(format), from) => {
                let own = format.write(&table()?, &from, &file.layouts, &mut Vec::new())?;
                let files = vec![(format.kind.file_name().to_owned(), own)];
                Ok((format.kind, Source::File { files }))
            }
            (FileFormat::Ep8(format), _)
                if format.data == "DBItemData"
                    || format.data == "DBMonsterData"
                    || format.data == "NpcQuest"
                    || switch::small_db(format.data).is_some()
                    || format.half().is_some() =>
            {
                let texts = file.texts.as_ref().map(|t| &*t.opened);
                let (data, own_texts) = format.write(
                    &table()?,
                    &file.data.opened,
                    texts,
                    &file.layouts,
                    &mut Vec::new(),
                )?;
                // A copy's name (`DBItemData (2).SData`) is not the format's: the data file goes by its format's name.
                let mut files = vec![(format!("{}.SData", format.data), data)];
                if let (Some(text), Some(bytes)) = (&file.texts, own_texts) {
                    files.push((named(&text.path), bytes));
                }
                let kind = match format.data {
                    "DBMonsterData" => Kind::Monster,
                    "NpcQuest" => Kind::NpcQuest,
                    data => (switch::small_db(data).or(format.half())).unwrap_or(Kind::Item),
                };
                Ok((kind, Source::File { files }))
            }
            _ => Err(invalid(no_format(&doc.title))),
        }
    })
}

/// The files of `dir` a change into `target` is written over, those it has (the change names one it lacks).
fn base_files(
    kind: Kind,
    target: &str,
    dir: Option<&Path>,
) -> CommandResult<Vec<(String, Vec<u8>)>> {
    let names = episode::base_of(kind, target);
    let Some(dir) = dir.filter(|_| !names.is_empty()) else {
        return match names.is_empty() {
            false => Err(invalid(format!(
                "choose the folder of Episode 8's own files this is written over ({})",
                files_named(&names)
            ))),
            true => Ok(Vec::new()),
        };
    };
    let mut files = Vec::new();
    for name in names {
        match std::fs::read(studio_formats::disk::below(dir, &name)) {
            Ok(bytes) => files.push((name, bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(invalid(format!("{name} cannot be read: {e}"))),
        }
    }
    Ok(files)
}

/// Episode 8's files `names` ([`episode::base_of`]) in words: its data file, and its six text files when it has them.
fn files_named(names: &[String]) -> String {
    match names {
        [data] => format!("{data}, which has no text files"),
        [data, ..] => format!("{data} and its six text files"),
        [] => String::new(),
    }
}

/// Whether a new file of `target` can be written in the legacy envelope or plain, as the user chooses. The client's
/// legacy reader takes both: `DecodeLegacySData` reads a file without the envelope's signature as plain
/// (as `envelope::open` follows it), and a file some client keeps sealed is read through it
/// (`episode::sealed`, step 0's samples). Not: Episode 8's BinarySData, sealed by its own rule (`file::own_envelope`),
/// nor a file no client seals, as GuildHouse.SData, which the client reads raw (as
/// `file::sealed_as` cites it).
fn either(kind: Kind, target: &episode::Target) -> bool {
    episode::base_of(kind, target.id).is_empty() && sealed_somewhere(target.file)
}

/// Whether some episode's client keeps the legacy SData `file` in the envelope ([`either`]).
pub(crate) fn sealed_somewhere(file: &str) -> bool {
    use studio_formats::sdata::episode::Episode::{Ep4, Ep5, Ep6, Ep8};
    [Ep4, Ep5, Ep6, Ep8]
        .into_iter()
        .any(|e| episode::sealed(e, file))
}

fn no_format(name: &str) -> String {
    format!("{name} has no other episode's format here yet")
}

/// The formats the open table `table_id` can be saved in.
#[tauri::command]
pub async fn table_format_targets(
    state: State<'_, AppState>,
    table_id: u64,
) -> CommandResult<FormatTargets> {
    format_targets(&state, table_id)
}

pub(crate) fn format_targets(state: &AppState, table_id: u64) -> CommandResult<FormatTargets> {
    if let Some(raw) = raw::of(state, table_id)? {
        return Ok(raw::targets(raw));
    }
    let (kind, source) = source(state, table_id)?;
    // Episode 8's BinarySData is not offered to a table that is those files already.
    let own: Vec<&str> = match &source {
        Source::File { files } => files.iter().map(|(name, _)| name.as_str()).collect(),
        Source::Client { .. } => Vec::new(),
    };
    // Episode 6's NpcQuest.SData alone has the name of Episode 8's quest body, and is not those files.
    let alone = matches!(&own[..], [one] if one.eq_ignore_ascii_case(kind.file_name()));
    let other = |t: &&episode::Target| {
        let base = episode::base_of(kind, t.id);
        alone
            || !base
                .iter()
                .any(|b| own.iter().any(|o| o.eq_ignore_ascii_case(b)))
    };
    let client = matches!(source, Source::Client { .. });
    // One entry per format, as the menu (targets of the same bytes are one).
    let targets = episode::formats(kind)
        .into_iter()
        .filter(|f| other(&f[0]))
        .map(|f| FormatTarget {
            id: f[0].id,
            label: episode::label_of(&f),
            file: f[0].file,
            note: f.iter().find_map(|t| t.note),
            base: episode::base_of(kind, f[0].id),
            replaces: set::replaces(kind, f[0].id).filter(|_| client),
            sealed: either(kind, f[0]).then(|| episode::sealed(f[0].episode, f[0].file)),
        });
    Ok(FormatTargets {
        targets: targets.collect(),
        client: match source {
            Source::Client { file, .. } => Some(file),
            Source::File { .. } => None,
        },
    })
}

/// The open table `table_id` in the format `target`, written `to` new files or its client; with `dry`, nothing is
/// written or staged and the result says what the change would not keep and would fill in. `sealed`: a new `.SData`
/// file encrypted or not, as the user chose ([`either`]); `None`, the target's own.
#[tauri::command]
pub async fn table_change_format(
    state: State<'_, AppState>,
    table_id: u64,
    target: String,
    to: FormatTo,
    dry: bool,
    sealed: Option<bool>,
) -> CommandResult<FormatResult> {
    change_format_as(&state, table_id, &target, &to, dry, sealed)
}

fn shown(
    change: &Change,
    written: Vec<WrittenFile>,
    staged: Option<(StageResult, bool, bool)>,
) -> FormatResult {
    let (added, taken) = staged.as_ref().map_or((false, false), |s| (s.1, s.2));
    FormatResult {
        lost: change.lost.iter().map(episode::Lost::line).collect(),
        filled: change.filled.clone(),
        same: change.same,
        fields: fared(&change.fields),
        written,
        staged: staged.map(|(staged, ..)| staged),
        added,
        taken,
        own_kept: false,
    }
}

#[cfg(test)]
pub(crate) fn change_format(
    state: &AppState,
    table_id: u64,
    target: &str,
    to: &FormatTo,
    dry: bool,
) -> CommandResult<FormatResult> {
    change_format_as(state, table_id, target, to, dry, None)
}

/// [`change_format`], a new file encrypted or not as `sealed` says; refused, with nothing written, where a new file
/// has no such choice ([`either`]) or the change goes into a client (its Replace keeps the entry's envelope).
pub(crate) fn change_format_as(
    state: &AppState,
    table_id: u64,
    target: &str,
    to: &FormatTo,
    dry: bool,
    sealed: Option<bool>,
) -> CommandResult<FormatResult> {
    let raw = raw::of(state, table_id)?;
    let (kind, source) = match raw {
        Some(_) if sealed.is_some() => return Err(not_either()),
        Some(raw) => return raw::change(state, table_id, raw, target, to, dry),
        None => source(state, table_id)?,
    };
    if sealed.is_some() {
        let found = episode::targets(kind).iter().find(|t| t.id == target);
        if !matches!(to, FormatTo::NewFile { .. }) || !found.is_some_and(|t| either(kind, t)) {
            return Err(not_either());
        }
    }
    let base = match to {
        FormatTo::NewFile { base, .. } => base_files(kind, target, base.as_deref())?,
        FormatTo::Client | FormatTo::ClientOver { .. } => Vec::new(),
    };
    let change = |files: &[(String, Vec<u8>)], sealed: Option<bool>| -> CommandResult<Change> {
        Ok(episode::change(kind, files, target, sealed, &base)?)
    };
    let made = |own: &[u8], sealed: Option<bool>| {
        change(&[(kind.file_name().to_owned(), own.to_vec())], sealed)
    };
    match (to, source) {
        (FormatTo::ClientOver { .. }, _) => Err(invalid(
            "only a weapon list goes into its client over another file: save this table as new files",
        )),
        (FormatTo::Client, Source::File { .. }) => Err(invalid(
            "this table's other formats are written as new files, not into a client: save it as a new file",
        )),
        (FormatTo::Client, Source::Client { was, own, .. })
            if !episode::base_of(kind, target).is_empty() =>
        {
            set::into_client(state, table_id, (kind, target), (&was, &own), dry)
        }
        (FormatTo::Client, Source::Client { was, own, .. }) => {
            // A Replace keeps the entry's envelope.
            let sealed = Some(envelope::is_enveloped(&was));
            let change = made(&own, sealed)?;
            if dry {
                return Ok(shown(&change, Vec::new(), None));
            }
            let staged = changes_table::stage_converted(state, table_id, |was, own| {
                let change = made(own, Some(envelope::is_enveloped(was)))?;
                let mut outputs = change.outputs.into_iter();
                match (outputs.next(), outputs.next()) {
                    (Some(one), None) => Ok((one.bytes, false)),
                    _ => Err(invalid(
                        "this format is not one file, and a client's entry takes one: nothing was staged",
                    )),
                }
            })?;
            Ok(shown(&change, Vec::new(), staged))
        }
        (FormatTo::NewFile { dir, .. }, source) => {
            let change = match source {
                Source::Client { own, .. } => made(&own, sealed)?,
                Source::File { files } => change(&files, sealed)?,
            };
            let Some(dir) = dir.as_deref().filter(|_| !dry) else {
                return Ok(shown(&change, Vec::new(), None));
            };
            let written = write_new(state, &change, dir)?;
            Ok(shown(&change, written, None))
        }
    }
}

fn not_either() -> CommandError {
    invalid("this format is not an .SData file that can be encrypted or not: nothing was written")
}

/// Writes each output as a new file in `dir`, in the folder its name gives (`NPC/...`). Everything is checked before
/// anything is written: the folder exists, no client or open table has the file, no two outputs share a name and no
/// target exists. A failed write removes the files this call wrote.
fn write_outputs(state: &AppState, dir: &Path, outputs: &[Output]) -> CommandResult<Vec<PathBuf>> {
    if !dir.is_dir() {
        return Err(invalid(format!("{} is not a folder", dir.display())));
    }
    let open: Vec<_> = (state.tables().values())
        .flat_map(|d| d.file.iter().flat_map(|f| f.files()))
        .map(|f| comparable(&f.path))
        .collect();
    let mut targets: Vec<PathBuf> = Vec::with_capacity(outputs.len());
    for output in outputs {
        let path: PathBuf = std::iter::once(dir.as_os_str())
            .chain(output.name.split('/').map(AsRef::as_ref))
            .collect();
        if targets.contains(&path) {
            return Err(invalid(format!("two files would be {}", output.name)));
        }
        refuse_export_into(state, &path, "The copy")?;
        // Also with its file gone from the disk: opening the copy would bring up that table.
        if open.contains(&comparable(&path)) {
            return Err(invalid(format!(
                "{} belongs to an open table: choose another folder for the copy",
                path.display()
            )));
        }
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(CommandError::new(
                "exists",
                format!(
                    "{} already exists: choose another folder or move it first (a copy is never written over a file)",
                    path.display()
                ),
            ));
        }
        targets.push(path);
    }
    let mut written: Vec<PathBuf> = Vec::with_capacity(targets.len());
    for (output, path) in outputs.iter().zip(targets) {
        if let Err(e) = write_file(&path, &output.bytes) {
            for done in &written {
                if let Err(gone) = std::fs::remove_file(done) {
                    tracing::warn!(
                        "{} could not be removed after a failed write: {gone}",
                        done.display()
                    );
                }
            }
            return Err(e);
        }
        written.push(path);
    }
    Ok(written)
}

/// `change`'s files written as new ones into `dir`, all or none, and noted for Undo.
fn write_new(state: &AppState, change: &Change, dir: &Path) -> CommandResult<Vec<WrittenFile>> {
    let paths = write_outputs(state, dir, &change.outputs)?;
    let written: Vec<WrittenFile> = paths
        .into_iter()
        .zip(&change.outputs)
        .map(|(path, output)| WrittenFile {
            path,
            sha256: hex::encode(sha256(&output.bytes)),
        })
        .collect();
    let mut kept = WRITTEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    kept.extend(written.iter().cloned());
    Ok(written)
}

/// Removes the files a change of format wrote, when every one of them is as it was written and no tab has it open;
/// otherwise removes none and says why.
#[tauri::command]
pub async fn table_format_undo(
    state: State<'_, AppState>,
    files: Vec<WrittenFile>,
) -> CommandResult<Vec<PathBuf>> {
    format_undo(&state, &files)
}

pub(crate) fn format_undo(state: &AppState, files: &[WrittenFile]) -> CommandResult<Vec<PathBuf>> {
    let mut kept = WRITTEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let tables = state.tables();
    // Compared as open archives are: canonical, so another spelling of an open tab's file is found too.
    let open: Vec<PathBuf> = (tables.values().filter_map(|d| d.file.as_ref()))
        .flat_map(|f| std::iter::once(&f.data).chain(&f.texts))
        .map(|d| canonical(&d.path))
        .collect();
    drop(tables);
    for file in files {
        let name = file.path.display();
        if !kept.contains(file) {
            return Err(invalid(format!(
                "{name} was not written by a change of format here: nothing was removed"
            )));
        }
        let at = canonical(&file.path);
        if open.iter().any(|o| same_file(o, &at)) {
            return Err(invalid(format!(
                "{name} is open in a tab: close it first. Nothing was removed"
            )));
        }
        let now = std::fs::read(&file.path)
            .map_err(|e| invalid(format!("{name} cannot be read ({e}): nothing was removed")))?;
        if hex::encode(sha256(&now)) != file.sha256 {
            return Err(invalid(format!(
                "{name} changed since it was written: it was kept, and nothing was removed"
            )));
        }
    }
    let mut removed: Vec<PathBuf> = Vec::new();
    for file in files {
        if let Err(e) = std::fs::remove_file(&file.path) {
            let before: Vec<String> = removed.iter().map(|p| p.display().to_string()).collect();
            let before = match before.is_empty() {
                true => "Nothing was removed".to_owned(),
                false => format!("Removed before it: {}", before.join(", ")),
            };
            return Err(CommandError::new(
                "io",
                format!(
                    "{} could not be removed ({e}). {before}",
                    file.path.display()
                ),
            ));
        }
        kept.retain(|k| k != file);
        removed.push(file.path.clone());
    }
    Ok(removed)
}

pub(crate) mod raw;
mod set;
pub(crate) mod switch;

#[cfg(test)]
mod db_tests;
#[cfg(test)]
#[cfg(test)]
#[cfg(test)]
mod monster_tests;
#[cfg(test)]
mod quest_tests;
#[cfg(test)]
mod skill_tests;
#[cfg(test)]
mod small_tests;
#[cfg(test)]
mod switch_tests;
#[cfg(test)]
mod tests;
