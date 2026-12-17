//! Making a patch of an old client: `ps` and four digits, a
//! Stored ZIP of `update.sah` and `update.saf` in EP4's form for every episode ([`studio_formats::patch`]), made from
//! the open client's saved changes since its last patch, from an earlier patch with those changes, or from a folder of
//! files. A patch cannot delete: what was deleted or renamed is named, and what the change list holds unsaved too.
//! Nothing is ever written over a file or into a client's folder; no `Version.ini` or `UpdateVersion.ini` is written
//! (the updater's server side is not the studio's).
//!
//! "Since its last patch": the client's index as it was when the last patch was made here, kept in its place's folder
//! (`patch.json`, `patch.sah`); before any, the oldest index a save kept beside `data.sah` (`data.sah.before-…`).

use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use studio_formats::FormatError;
use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::file_name::{decode_ansi, fold};
use studio_formats::patch::{self, MAX_NUMBER, Patch, file_name};
use studio_formats::sah::build::{self, Sink, Step, Written};
use studio_formats::sah::{Sah, name_text};

use super::build::{self as client_build, is_key_material, refuse};
use super::build_pin::{Pinned, pinned, read_inside};
use super::changes::{client_seen, current, hold, work_of};
use super::hold::{Running, running};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// What the patch's folder is called in words.
const WHAT: &str = "The folder for the patch";
/// What a client being read for a patch runs as: no save of it runs meanwhile.
const PATCHED: &str = "read for a patch";
/// The record of the last patch made of a client, in its place's folder, and the index it was made at.
const RECORD_FILE: &str = "patch.json";
const BASELINE: &str = "patch.sah";
/// The most names a plan or a message lists.
const NAMES_SHOWN: usize = 200;
/// `Version.ini` is a few lines: a bigger file is not read as one.
const MAX_INI: u64 = 64 * 1024;
pub(crate) const LABEL: &str = "Make a patch";

/// Where a patch's files come from.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PatchFrom {
    /// The open client `id`'s saved changes since its last patch, as its index `seen` holds them.
    #[serde(rename_all = "camelCase")]
    Client { id: u64, seen: String },
    /// The earlier patch `patch` as it was shown (`token`, its SHA-256), with the open client's saved changes since
    /// its last patch put over it.
    #[serde(rename_all = "camelCase")]
    Patch {
        id: u64,
        seen: String,
        patch: PathBuf,
        token: String,
    },
    /// Every file below `folder`.
    #[serde(rename_all = "camelCase")]
    Folder { folder: PathBuf },
}

/// What a patch of the open client's saved changes would hold, and the number it is offered.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchPlan {
    pub number: u32,
    /// `CurrentVersion` of the `Version.ini` beside `data.sah`, when there is one (EP4, EP5).
    pub version_ini: Option<u32>,
    /// The number of the last patch made here of this client.
    pub last: Option<u32>,
    /// What the changes are counted from, in words; `None`: nothing to count them from.
    pub since: Option<String>,
    pub files: Vec<String>,
    pub count: usize,
    pub bytes: u64,
    pub deleted: Vec<String>,
    pub deleted_count: usize,
    /// Changes the change list holds, not saved: a patch holds none of them.
    pub unsaved: usize,
    /// The index this plan was read from: a patch of another is refused.
    pub index_sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    number: u32,
    index_sha256: String,
}

/// Where a file of the new patch is read from.
#[derive(Debug, Clone, Copy)]
enum Piece {
    /// The open client's entry.
    Client(usize),
    /// The earlier patch's file, by its place in its index.
    Earlier(usize),
}

/// A file of the new patch: its path below the top folder, its size, where its bytes are.
struct Listed {
    path: Vec<u8>,
    size: u32,
    piece: Piece,
}

/// The open client's saved changes, counted.
struct Counted {
    /// The index they were counted at, kept as the next patch's baseline: of an extracted folder, its prints
    /// ([`super::folder_facts::prints`]).
    at: Sah,
    since: Option<String>,
    changed: Vec<Listed>,
    deleted: Vec<Vec<u8>>,
    unsaved: usize,
    version_ini: Option<u32>,
    last: Option<u32>,
}

#[allow(clippy::large_enum_variant)] // one per patch being made, moved, not copied in bulk
enum Reader {
    Listed {
        client: Option<Arc<OpenArchive>>,
        earlier: Option<Patch>,
        pieces: Vec<Piece>,
    },
    Folder {
        from: Pinned,
        files: Vec<PathBuf>,
    },
}

/// A patch ready to be written ([`run`]).
pub(crate) struct Making {
    /// The new patch, as the folder was chosen.
    pub patch: PathBuf,
    out: Pinned,
    index: Sah,
    read: Reader,
    /// The place's folder, the number and the index to record once it is made.
    record: Option<(PathBuf, u32, Vec<u8>)>,
    notes: Vec<String>,
    _running: Option<Running>,
}

/// The words for a folder that is or lies in key material: no path.
fn into_key_material() -> CommandError {
    refuse(format!(
        "{WHAT} is, or lies in, a folder holding key material: the studio never writes there. Nothing was written."
    ))
}

/// The words for a folder to make a patch from that holds key material: no path.
fn from_key_material() -> CommandError {
    refuse(
        "The folder chosen is, holds, or lies in a folder holding key material: the studio never opens a key, so it \
         makes no patch of it. Nothing was read or written."
            .to_owned(),
    )
}

/// `out` held ([`Pinned`]), refused when it is not a folder, when the studio never writes there, when it is or lies in
/// an old client's folder (a `data.sah` or `data.saf` at it or above it) or a folder a client was extracted into.
fn checked_out(state: &AppState, out: &Path) -> CommandResult<Pinned> {
    let out = std::path::absolute(out).unwrap_or_else(|_| out.to_path_buf());
    if is_key_material(&out) {
        return Err(into_key_material());
    }
    if !out.is_dir() {
        return Err(refuse(format!("{WHAT} {} is not a folder", out.display())));
    }
    // The studio's own refusals run on the folder held.
    let pin = pinned(out, WHAT, into_key_material)?;
    crate::project::refuse_export_into(state, &pin.chosen, WHAT)?;
    pin.still(WHAT)?;
    if let Some(client) = [&pin.chosen, &pin.real]
        .into_iter()
        .find_map(|dir| super::client_at_or_above(dir))
    {
        return Err(refuse(format!(
            "{WHAT} {} is or lies in the old client's folder {}: making a patch never writes into a client's folder. \
             Choose a folder outside it.",
            pin.chosen.display(),
            client.display()
        )));
    }
    Ok(pin)
}

/// The checks a patch numbered `number` from `from` into `out` passes before its job starts; the new patch's path.
pub(crate) fn checked(
    state: &AppState,
    from: &PatchFrom,
    out: &Path,
    number: u32,
) -> CommandResult<PathBuf> {
    if !(1..=MAX_NUMBER).contains(&number) {
        return Err(refuse(format!(
            "A patch is numbered 1 to {MAX_NUMBER} (ps and four digits): {number} is not one"
        )));
    }
    if let PatchFrom::Folder { folder } = from {
        let input = std::path::absolute(folder).unwrap_or_else(|_| folder.clone());
        if is_key_material(&input) {
            return Err(from_key_material());
        }
        if !input.is_dir() {
            return Err(refuse(format!("{} is not a folder", input.display())));
        }
        let out = std::path::absolute(out).unwrap_or_else(|_| out.to_path_buf());
        if !is_key_material(&out) && crate::project::depth_below(&out, &input).is_some() {
            return Err(refuse(format!(
                "{WHAT} {} is inside the folder the patch is made from, {}: the patch would be among its files. \
                 Choose a folder outside it.",
                out.display(),
                input.display()
            )));
        }
    }
    let pin = checked_out(state, out)?;
    let target = pin.chosen.join(file_name(number));
    if target.symlink_metadata().is_ok() {
        return Err(refuse(format!(
            "{} is there already: a patch is never written over a file. Choose another number or folder.",
            target.display()
        )));
    }
    Ok(target)
}

/// `CurrentVersion` of the `Version.ini` beside the client's `sah` (EP4's and EP5's updaters keep it there).
fn version_ini(sah: &Path) -> Option<u32> {
    let ini = sah.parent()?.join("Version.ini");
    if std::fs::metadata(&ini).ok()?.len() > MAX_INI {
        return None;
    }
    let text = String::from_utf8_lossy(&std::fs::read(ini).ok()?).into_owned();
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("CurrentVersion")
            .then(|| value.trim().parse().ok())?
    })
}

/// The record of the last patch made here, and the index it was made at; `Err` gives why it does not read.
fn recorded(work: &Path) -> Option<Result<(u32, Sah), String>> {
    let text = match std::fs::read(work.join(RECORD_FILE)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        other => other,
    };
    let read = || -> Result<(u32, Sah), String> {
        let record: Record =
            serde_json::from_slice(&text.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let bytes = std::fs::read(work.join(BASELINE)).map_err(|e| e.to_string())?;
        if hex::encode(sha256(&bytes)) != record.index_sha256 {
            return Err("its index is not the one it names".to_owned());
        }
        Ok((
            record.number,
            Sah::parse(&bytes).map_err(|e| e.to_string())?,
        ))
    };
    Some(read())
}

/// The oldest index a save kept beside the client's `sah` (`data.sah.before-<date time>`, which sort by their time).
fn first_kept(sah: &Path) -> Option<(String, Sah)> {
    let prefix = format!("{}.before-", super::build::name_of(sah)).to_lowercase();
    let mut kept: Vec<String> = std::fs::read_dir(sah.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().starts_with(&prefix))
        .collect();
    kept.sort();
    let name = kept.into_iter().next()?;
    let path = sah.with_file_name(&name);
    if std::fs::metadata(&path).ok()?.len() > studio_formats::sah::MAX_INDEX_BYTES {
        return None;
    }
    // An encrypted client's kept index is encrypted too: read with the data.sah keys.
    let bytes = std::fs::read(&path).ok()?;
    let index = Sah::parse_with_keys(&bytes, &crate::commands::prefs::sah_keys()).ok()?;
    Some((name, index))
}

/// The index the saved changes of the client `sah` (its place's folder `work`) are counted from, with words saying
/// which; the number of the last patch made here. A record that does not read counts from the first kept index: a
/// patch holding more files than it needs harms nothing, one holding fewer would. Of an extracted folder (`folder`),
/// the first is the listing its place keeps from its extraction or first open.
fn baseline(work: &Path, sah: &Path, folder: bool) -> (Option<(Sah, String)>, Option<u32>) {
    let broken = match recorded(work) {
        Some(Ok((number, index))) => {
            let words = format!("the last patch made here, {}", file_name(number));
            return (Some((index, words)), Some(number));
        }
        Some(Err(why)) => Some(why),
        None => None,
    };
    let first = match folder {
        true => super::folder_facts::base(work).map(|(index, what)| (what, index)),
        false => first_kept(sah).map(|(name, index)| {
            (
                format!("the index kept before the first save, {name}"),
                index,
            )
        }),
    };
    let first = first.map(|(what, index)| {
        let words = match &broken {
            Some(why) => format!("{what} (the record of the last patch did not read: {why})"),
            None => what,
        };
        (index, words)
    });
    (first, None)
}

/// The path of `path` (a full name of `index`) below its top folder.
fn below_root<'a>(index: &Sah, path: &'a [u8]) -> &'a [u8] {
    let root = name_text(&index.root.name);
    match path.strip_prefix(root) {
        Some(rest) if !root.is_empty() => rest.strip_prefix(b"\\").unwrap_or(rest),
        _ => path,
    }
}

/// Each file of `index` the game reads, by its folded path below the top folder: the later of twins. Its entry,
/// path, offset and size.
fn read_files(index: &Sah) -> BTreeMap<Vec<u8>, (usize, Vec<u8>, u64, u32)> {
    (index.files().into_iter().enumerate())
        .map(|(entry, (path, file))| {
            let path = below_root(index, &path).to_vec();
            (fold(&path), (entry, path, file.offset, file.size))
        })
        .collect()
}

/// The files of `now` that are not in `base` where they were (a save never writes over a byte, so a replaced file
/// lies elsewhere), and the paths of `base` that `now` has not.
fn saved_changes(base: &Sah, now: &Sah) -> (Vec<Listed>, Vec<Vec<u8>>) {
    let (before, after) = (read_files(base), read_files(now));
    let changed = (after.iter())
        .filter(|(key, (_, _, offset, size))| {
            before
                .get(*key)
                .is_none_or(|(_, _, o, s)| (o, s) != (offset, size))
        })
        .map(|(_, (entry, path, _, size))| Listed {
            path: path.clone(),
            size: *size,
            piece: Piece::Client(*entry),
        })
        .collect();
    let deleted = (before.iter())
        .filter(|(key, _)| !after.contains_key(*key))
        .map(|(_, (_, path, _, _))| path.clone())
        .collect();
    (changed, deleted)
}

/// The saved changes of the open client `archive` since its last patch.
fn counted(state: &AppState, archive: &OpenArchive) -> CommandResult<Counted> {
    let work = work_of(state, archive)?;
    let client = archive.pack.client();
    let sah = archive.pack.path();
    let (base, last) = baseline(&work, sah, client.is_folder());
    // An extracted folder's offsets stand for its paths; what changed is counted on its files' bytes.
    let at = match client.is_folder() {
        true => super::folder_facts::prints(&archive.pack)?,
        false => client.index().clone(),
    };
    let unsaved = {
        let _held = hold(&work)?;
        current(archive, &work)?.changes.len()
    };
    let (since, (changed, deleted)) = match base {
        Some((base, words)) => (Some(words), saved_changes(&base, &at)),
        None => (None, (Vec::new(), Vec::new())),
    };
    Ok(Counted {
        at,
        since,
        changed,
        deleted,
        unsaved,
        version_ini: version_ini(sah),
        last,
    })
}

/// "Data\…" for a path below the top folder.
fn shown(path: &[u8]) -> String {
    format!("Data\\{}", decode_ansi(path))
}

fn first_shown(paths: impl Iterator<Item = Vec<u8>>) -> Vec<String> {
    paths.take(NAMES_SHOWN).map(|p| shown(&p)).collect()
}

/// What a patch of the open client `id`'s saved changes since its last patch would hold.
pub(crate) fn plan(state: &AppState, id: u64) -> CommandResult<PatchPlan> {
    let archive = state.archive(id)?;
    let index_sha256 = hex::encode(archive.pack.client().index_sha256());
    let counted = counted(state, &archive)?;
    Ok(PatchPlan {
        number: counted.version_ini.max(counted.last).map_or(1, |n| n + 1),
        version_ini: counted.version_ini,
        last: counted.last,
        since: counted.since,
        count: counted.changed.len(),
        bytes: counted.changed.iter().map(|l| u64::from(l.size)).sum(),
        files: first_shown(counted.changed.iter().map(|l| l.path.clone())),
        deleted_count: counted.deleted.len(),
        deleted: first_shown(counted.deleted.into_iter()),
        unsaved: counted.unsaved,
        index_sha256,
    })
}

/// The words for a client whose saved changes have nothing to be counted from.
const NO_BASELINE: &str = "The studio has no index of this client from before its saved changes (no patch was made of \
                           it here, and no data.sah.before-… is kept beside it), so it cannot tell what changed. Make \
                           the patch from a folder of the changed files instead. Nothing was written.";
/// [`NO_BASELINE`] of an extracted folder.
const NO_FOLDER_BASE: &str = "The studio has no listing of this folder's files from before its saved changes (no patch \
                              was made of it here, and none was kept as it was extracted or first opened), so it \
                              cannot tell what changed. Make the patch from a folder of the changed files instead. \
                              Nothing was written.";

/// The new patch's index of `listed` (EP4's form, laid out from 0), and where each of its files is read from.
fn index_of(listed: Vec<Listed>) -> CommandResult<(Sah, Vec<Piece>)> {
    let sized: Vec<(Vec<u8>, u64)> = (listed.iter())
        .map(|l| (l.path.clone(), u64::from(l.size)))
        .collect();
    let index = build::of_files(&sized, false)?;
    let mut by_path: HashMap<Vec<u8>, Piece> =
        listed.into_iter().map(|l| (l.path, l.piece)).collect();
    let pieces = (index.files().iter())
        .map(|(path, _)| by_path.remove(path))
        .collect::<Option<Vec<Piece>>>()
        .ok_or_else(|| {
            refuse("the patch's index does not name the files it was made of".to_owned())
        })?;
    Ok((index, pieces))
}

/// The words of what `counted` leaves out of a patch.
fn left_out_notes(counted: &Counted) -> Vec<String> {
    let mut notes = Vec::new();
    if !counted.deleted.is_empty() {
        notes.push(format!(
            "A patch cannot delete: {} files deleted or renamed since {} stay on players' clients: {}{}",
            counted.deleted.len(),
            counted.since.as_deref().unwrap_or("then"),
            first_shown(counted.deleted.iter().cloned()).join(", "),
            if counted.deleted.len() > NAMES_SHOWN { " …" } else { "" }
        ));
    }
    if counted.unsaved > 0 {
        notes.push(format!(
            "{} changes in the change list are not saved, so the patch holds none of them: save them, then make \
             another patch",
            counted.unsaved
        ));
    }
    notes
}

/// Makes ready the patch `number` of `from` in `out`, dated `at` ([`run`] writes it). A folder is read here, so a Cancel
/// stops it (`None`).
pub(crate) fn making(
    state: &AppState,
    from: &PatchFrom,
    out: &Path,
    number: u32,
    cancel: &AtomicBool,
) -> CommandResult<Option<Making>> {
    let target = checked(state, from, out, number)?;
    let (id, seen, earlier) = match from {
        PatchFrom::Folder { folder } => return from_folder(state, folder, out, target, cancel),
        PatchFrom::Client { id, seen } => (*id, seen, None),
        PatchFrom::Patch {
            id,
            seen,
            patch,
            token,
        } => (*id, seen, Some(earlier_patch(patch, token)?)),
    };
    // No save of the client runs while it is read for the patch; never queued.
    let claim = running(state, id, PATCHED).map_err(|other| {
        refuse(format!(
            "This client is being {other} right now. Nothing was written: make the patch when that is done."
        ))
    })?;
    let archive = client_seen(state, id, seen)?;
    let counted = counted(state, &archive)?;
    let no_baseline = match archive.pack.client().is_folder() {
        true => NO_FOLDER_BASE,
        false => NO_BASELINE,
    };
    if counted.since.is_none() && earlier.is_none() {
        return Err(refuse(no_baseline.to_owned()));
    }
    let mut notes = left_out_notes(&counted);
    let mut listed: BTreeMap<Vec<u8>, Listed> = BTreeMap::new();
    if let Some(earlier) = &earlier {
        for (i, (path, file)) in earlier.index.files().into_iter().enumerate() {
            let piece = Piece::Earlier(i);
            listed.insert(
                fold(&path),
                Listed {
                    path,
                    size: file.size,
                    piece,
                },
            );
        }
        if counted.since.is_none() {
            notes.push(no_baseline.replace(
                "Make the patch from a folder of the changed files instead. Nothing was written.",
                "The patch holds the earlier patch's files alone.",
            ));
        }
    }
    let changed = counted.changed.len();
    listed.extend(counted.changed.into_iter().map(|l| (fold(&l.path), l)));
    if listed.is_empty() {
        return Err(refuse(format!(
            "Nothing changed since {}: a patch holds at least one file. Nothing was written.",
            counted.since.as_deref().unwrap_or("then")
        )));
    }
    if earlier.is_some() {
        notes.insert(
            0,
            format!(
                "{changed} of its files are saved changes of the client, over the earlier patch's"
            ),
        );
    }
    let (index, pieces) = index_of(listed.into_values().collect())?;
    let mut plain = counted.at;
    plain.keyed = None;
    plain.protection = None;
    let record = Some((work_of(state, &archive)?, number, plain.to_bytes()?));
    Ok(Some(Making {
        patch: target,
        out: checked_out(state, out)?,
        index,
        read: Reader::Listed {
            client: Some(archive),
            earlier,
            pieces,
        },
        record,
        notes,
        _running: Some(claim),
    }))
}

/// The earlier patch `path` as it was shown (`token`): key material is refused by its name, before it is opened.
fn earlier_patch(path: &Path, token: &str) -> CommandResult<Patch> {
    super::patch_apply::refuse_key(path)?;
    let patch = super::patch_apply::opened_patch(path)?;
    if !hex::encode(patch.sha256).eq_ignore_ascii_case(token) {
        return Err(refuse(format!(
            "{} has changed since it was shown: nothing was written. Open it again.",
            path.display()
        )));
    }
    Ok(patch)
}

/// A patch of every file below `folder`, listed and read as a build from a folder is ([`client_build::from_folder`]).
fn from_folder(
    state: &AppState,
    folder: &Path,
    out: &Path,
    target: PathBuf,
    cancel: &AtomicBool,
) -> CommandResult<Option<Making>> {
    let Some(plan) = client_build::from_folder(state, folder, 4, out, cancel)? else {
        return Ok(None);
    };
    let client_build::Source::Folder { from, files } = plan.source else {
        return Err(refuse("a folder's build gave no folder".to_owned()));
    };
    if files.is_empty() {
        return Err(refuse(format!(
            "{} holds no file: a patch holds at least one. Nothing was written.",
            from.chosen.display()
        )));
    }
    let mut notes = Vec::new();
    if plan.left_out_count > 0 {
        notes.push(format!(
            "{} left out (a name the game cannot read, a link, a name another file has in other letter case, or a \
             studio temporary file): {}{}",
            plan.left_out_count,
            plan.left_out.join(", "),
            if plan.left_out_count > plan.left_out.len() { " …" } else { "" }
        ));
    }
    Ok(Some(Making {
        patch: target,
        out: plan.out,
        index: plan.index,
        read: Reader::Folder { from, files },
        record: None,
        notes,
        _running: None,
    }))
}

/// Gives `sink` the bytes of file `i` of the new patch.
fn read_file(read: &Reader, i: usize, sink: &mut Sink<'_>) -> Result<(), FormatError> {
    match read {
        Reader::Folder { from, files } => read_inside(from, &files[i], sink),
        Reader::Listed {
            client,
            earlier,
            pieces,
        } => match (pieces[i], client, earlier) {
            // Through the handle the open client holds, never by its path again.
            (Piece::Client(entry), Some(client), _) => {
                (client.pack.read_entry(entry)?.chunks(build::PIECE)).try_for_each(sink)
            }
            (Piece::Earlier(k), _, Some(earlier)) => {
                let files = earlier.index.files();
                earlier.pieces(files[k].1, sink)
            }
            _ => Err(FormatError::Invalid(
                "a file of the patch has no source".to_owned(),
            )),
        },
    }
}

/// Writes `making`'s patch ([`patch::write_new`]), holding its folder's lock, then records it as the client's last
/// patch. `cancel` stops it between files, leaving nothing.
pub(crate) fn run(
    making: &Making,
    at: &str,
    cancel: &AtomicBool,
    progress: impl FnMut(Step, usize, usize),
) -> CommandResult<Written> {
    making.out.still(WHAT)?;
    if let Reader::Folder { from, .. } = &making.read {
        from.still("The folder the patch is made from")?;
    }
    let _lock = FolderLock::take_waiting(&making.out.real, "a patch")?.map_err(|by| {
        refuse(format!(
            "{WHAT} {} is being written by {by}: wait until that ends, or choose another folder. Nothing was written.",
            making.out.chosen.display()
        ))
    })?;
    let target = making.out.real.join(super::build::name_of(&making.patch));
    let written = patch::write_new(
        &making.index,
        &target,
        at,
        |i, sink| read_file(&making.read, i, sink),
        cancel,
        progress,
    )
    .map_err(|e| super::build_pin::as_chosen(e.into(), &making.out))?;
    if !written.cancelled
        && let Some((work, number, index)) = &making.record
    {
        let record = Record {
            number: *number,
            index_sha256: hex::encode(sha256(index)),
        };
        // The patch is made: a record that is not kept only makes the next patch count from further back.
        let kept = std::fs::create_dir_all(work)
            .map_err(|e| e.to_string())
            .and_then(|()| write_atomically(&work.join(BASELINE), index).map_err(|e| e.to_string()))
            .and_then(|()| serde_json::to_vec_pretty(&record).map_err(|e| e.to_string()))
            .and_then(|json| {
                write_atomically(&work.join(RECORD_FILE), &json).map_err(|e| e.to_string())
            });
        if let Err(e) = kept {
            tracing::warn!("the record of the last patch was not kept: {e}");
        }
    }
    Ok(written)
}

/// What a patch that ended did, in words.
pub(crate) fn message(making: &Making, written: &Written) -> String {
    let folder = making.out.chosen.display();
    if written.cancelled {
        return format!("Cancelled: nothing was kept in {folder}");
    }
    let mut words = format!(
        "{} made in {folder}: {} files ({:.1} MiB), update.sah and update.saf Stored, read back whole.",
        super::build::name_of(&making.patch),
        written.files,
        written.bytes as f64 / 1_048_576.0
    );
    for note in &making.notes {
        words += &format!(" {note}.");
    }
    words
        + " No Version.ini or UpdateVersion.ini was written: the updater's server side is not the studio's."
}
