//! Bringing new bytes into an old client's change list: files and folders
//! imported, and a file replaced, each copied first into the studio's own folder for the client ([`super::changes`]),
//! never left pointing at the user's files. Key material is refused by its name, as chosen and as Windows resolves it
//! (the guard's one rule), before anything is read or copied; an SData goes in the envelope the client reads it in.
//!
//! What is imported is worked out with no hold on the list; its numbers are reserved under the hold,
//! the files copied outside it, and the changes kept under it again once the client is checked to be as it was.

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder::list_folder;
use studio_formats::crypto::{sha256, sha256_file};
use studio_formats::file_name::{basename, decode_ansi, encode_ansi, fold, name_problem};
use studio_formats::sah::{Sah, SahFile, path_twins};
use studio_formats::sdata::{envelope, file as sdata_file};

use super::changes::{
    Change, ChangeList, ClientChanges, Imported, Which, client_seen, commit, current, find_file,
    folder_path, folder_paths, has_folder, hold, join, name_bytes, refuse, refuse_twin,
    remove_copies, shown, twin_words, work_of, write,
};
use super::hold::{Copying, part_of};
use super::rebase::{after_save, at_save, refuse_deleted};
use super::tables::folder_is;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFile {
    pub from: PathBuf,
    pub path: String,
    /// A file of that name is in the client: it is replaced, unless the user says not to.
    pub replaces: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub folder: String,
    pub files: Vec<ImportFile>,
    /// Imported folders the client has already: their contents are merged.
    pub merges: Vec<String>,
    /// Imported folders that hold nothing: each is made, empty.
    pub empty: Vec<String>,
    pub left_out: usize,
    pub left_out_names: Vec<String>,
    /// New files Episode 8's game could not tell from another one, each in words ([`path_twins`]).
    pub alike: Vec<String>,
    /// What this plan imports, as the import is given it back: an import of anything else is refused.
    pub token: String,
}

// shortcut: 2 GiB, keep the copies of an import on disk as they are read once that is too little.
const MOST_HELD: u64 = 2 << 30;

/// Whether files of these sizes are more than the studio holds in memory at once.
pub(crate) fn too_much(sizes: impl IntoIterator<Item = u64>) -> bool {
    sizes.into_iter().fold(0, u64::saturating_add) > MOST_HELD
}

/// The words of the key material refusal: no path, so no key path is ever shown or logged.
const KEY_MATERIAL: &str = "A file or folder holding key material was chosen: key material is never copied into a \
                            client. Nothing was imported.";

/// Refuses key material by its name alone, never reading it: the guard's one rule
/// ([`crate::guard::key_material`]) on the path as chosen, then on the path Windows resolves it to (junctions, a subst
/// drive, 8.3 names, trailing dots and spaces, streams).
pub(crate) fn refuse_key(path: &Path) -> CommandResult<()> {
    let key = crate::guard::key_material(path).or_else(|| {
        let resolved = std::fs::canonicalize(path).ok()?;
        crate::guard::key_material(&resolved)
    });
    match key {
        Some(_) => Err(refuse(KEY_MATERIAL)),
        None => Ok(()),
    }
}

/// Refuses `from` when it has other names on disk, opened only for its attributes (the copy asks again as it opens it:
/// [`open_own`]).
fn refuse_linked(from: &Path) -> CommandResult<()> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", from.display()));
    match crate::hard_links::has_other_names(from).map_err(io)? {
        true => Err(other_names(from)),
        false => Ok(()),
    }
}

/// The refusal of `from`, a file with other names on disk.
fn other_names(from: &Path) -> CommandError {
    refuse(format!(
        "{}: {}. Nothing was imported.",
        from.display(),
        crate::hard_links::OTHER_NAMES
    ))
}

/// The user's file `from` opened to be copied, refused when it has other names on disk as opened. The import's checks ([`refuse_key`], [`refuse_linked`]) run again just before, and on the handle
/// as opened: it must be the file the path led to as checked, as Windows finally opens it (as named on a drive that
/// gives no final path). A link swapped in since the plan is refused before a byte is read.
fn open_own(from: &Path) -> CommandResult<std::fs::File> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", from.display()));
    refuse_key(from)?;
    refuse_linked(from)?;
    let checked = std::fs::canonicalize(from).ok();
    // lg-50 review: a link swapped in after `refuse_key` must not lead into key material the project does not know.
    if checked
        .as_deref()
        .is_some_and(|c| crate::guard::key_material(c).is_some())
    {
        return Err(refuse(KEY_MATERIAL));
    }
    let file = crate::hard_links::open_own(from)
        .map_err(io)?
        .ok_or_else(|| other_names(from))?;
    let now = std::fs::canonicalize(from).ok();
    let at = now.as_deref().unwrap_or(from);
    if now != checked || !super::build_pin::is_at(&file, at).map_err(io)? {
        return Err(refuse(format!(
            "{} leads to another file than the one checked a moment before (a link was put there meanwhile), so none \
             of it was read. Nothing was imported.",
            from.display()
        )));
    }
    Ok(file)
}

/// The user's own file `from`, whole, opened as an import opens it; refused above `most` bytes before any is kept.
pub(super) fn read_own(_state: &AppState, from: &Path, most: u64) -> CommandResult<Vec<u8>> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", from.display()));
    let file = open_own(from)?;
    let size = file.metadata().map_err(io)?.len();
    let mut bytes = Vec::new();
    if size <= most {
        // One byte more shows a file that grew meanwhile.
        file.take(most + 1).read_to_end(&mut bytes).map_err(io)?;
    }
    match size > most || bytes.len() as u64 > most {
        true => Err(refuse(format!(
            "{} is larger than {} MB: it was not read",
            from.display(),
            most >> 20
        ))),
        false => Ok(bytes),
    }
}

/// Copies the user's file `from` into the place as change `n`'s unfinished copy (`<n>.part`).
fn copy_file(work: &Path, n: u64, from: &Path) -> CommandResult<Imported> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", from.display()));
    let mut source = open_own(from)?;
    if source.metadata().map_err(io)?.len() > u64::from(u32::MAX) {
        return Err(refuse(format!(
            "{} is larger than 4 GiB: data.sah cannot name a file that big",
            from.display()
        )));
    }
    // Copied by hand, not with fs::copy: a read-only file's copy would keep the attribute and never go.
    let part = part_of(work, n);
    let kept = std::fs::File::create(&part)
        .and_then(|mut target| {
            let size = std::io::copy(&mut source, &mut target)?;
            target.sync_all()?;
            Ok(size)
        })
        .map_err(io)
        .and_then(|size| Ok((size, sha256_file(&part)?)));
    let (size, sha) = kept.inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })?;
    Ok(Imported {
        file: format!("{n}.copy"),
        size,
        sha256: hex::encode(sha),
        from: Some(from.to_path_buf()),
        sealed: false,
        opened: false,
        paired: None,
    })
}

fn copy_bytes(
    work: &Path,
    n: u64,
    bytes: &[u8],
    from: &Path,
    stored: Stored,
) -> CommandResult<Imported> {
    write_atomically(&part_of(work, n), bytes)?;
    Ok(Imported {
        file: format!("{n}.copy"),
        size: bytes.len() as u64,
        sha256: hex::encode(sha256(bytes)),
        from: Some(from.to_path_buf()),
        sealed: stored == Stored::Sealed,
        opened: stored == Stored::Opened,
        paired: None,
    })
}

/// What became of an SData's bytes on their way into the list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stored {
    AsIs,
    Sealed,
    Opened,
}

/// One file to copy into the list: the user's file, its path in the client, the entry it replaces (with whether that
/// entry is enveloped, and which copy of its path it is) or none for a new file.
struct Planned {
    n: u64,
    from: PathBuf,
    path: Vec<u8>,
    over: Option<(usize, bool)>,
    which: Option<Which>,
}

/// Whether the game reads an SData named `name` raw, with no envelope: GuildHouse.SData (read raw, no SEED header), NpcQuestTrans (ps0032 0x486EE0), and Episode 8's DB tables but the four of its own
/// envelope (the other DB tables are opened without an envelope). Taken by
/// the name's first word, as [`sdata_file::own_envelope`] takes it.
pub(super) fn read_raw(name: &str) -> bool {
    let word = (name.split(|c: char| !c.is_ascii_alphanumeric()).next()).unwrap_or_default();
    let db = word.len() > 2 && word.get(..2).is_some_and(|w| w.eq_ignore_ascii_case("DB"));
    ["GuildHouse", "NpcQuestTrans"]
        .iter()
        .any(|raw| word.eq_ignore_ascii_case(raw))
        || (db && !sdata_file::own_envelope(name))
}

/// The bytes an SData named `name` goes into the client as.
/// - `raw` (a name the game reads raw, or one over a plain entry the game read plain, not of Episode 8's own envelope):
///   an enveloped file is opened, from either form, and kept as its plain body.
/// - Otherwise an enveloped one is kept when it opens in the form its name takes ([`sdata_file::own_envelope`]:
///   Episode 8's DB form or the legacy one), and one in the other form is opened and sealed again in that form; a plain
///   one is sealed when `seal_plain`.
///
/// One whose envelope opens in neither form is refused.
fn sdata_as(
    name: &str,
    bytes: Vec<u8>,
    raw: bool,
    seal_plain: bool,
    shown: &str,
) -> CommandResult<(Vec<u8>, Stored)> {
    if !envelope::is_enveloped(&bytes) {
        return match seal_plain && !raw {
            true => Ok((sdata_file::sealed_as(name, &bytes)?, Stored::Sealed)),
            false => Ok((bytes, Stored::AsIs)),
        };
    }
    let neither = || {
        refuse(format!(
            "{shown}: the chosen file's envelope does not open in either SData form (the legacy one or Episode 8's DB \
             one), so the game could not read it. Nothing was imported."
        ))
    };
    if raw {
        let plain = sdata_file::unsealed_as(name, &bytes).map_err(|_| neither())?;
        return Ok((plain, Stored::Opened));
    }
    type Open = fn(&[u8]) -> studio_formats::Result<Vec<u8>>;
    let (own, other): (Open, Open) = match sdata_file::own_envelope(name) {
        true => (envelope::open_db, envelope::open),
        false => (envelope::open, envelope::open_db),
    };
    if own(&bytes).is_ok() {
        return Ok((bytes, Stored::AsIs));
    }
    match other(&bytes) {
        Ok(plain) => Ok((sdata_file::sealed_as(name, &plain)?, Stored::Sealed)),
        Err(_) => Err(neither()),
    }
}

/// Whether entry `entry` of the client is an enveloped SData, by its first bytes alone: whatever its size.
fn enveloped(archive: &OpenArchive, entry: usize, path: &[u8]) -> CommandResult<bool> {
    if !is_sdata(path) {
        return Ok(false);
    }
    let head = archive
        .pack
        .read_entry_prefix(entry, envelope::SIGNATURE.len())?;
    Ok(envelope::is_enveloped(&head))
}

fn is_sdata(path: &[u8]) -> bool {
    fold(basename(path)).ends_with(b".SDATA")
}

/// The copy of `planned` (an SData read whole, stored as [`sdata_as`] says; any other file streamed), opened as
/// [`open_own`] says.
fn copy_planned(work: &Path, planned: &Planned, shown: &str) -> CommandResult<Imported> {
    let Planned {
        n,
        from,
        path,
        over,
        ..
    } = planned;
    if !is_sdata(path) {
        return copy_file(work, *n, from);
    }
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", from.display()));
    let name = decode_ansi(basename(path));
    let (own, raw) = (sdata_file::own_envelope(&name), read_raw(&name));
    let mut source = open_own(from)?;
    let size = source.metadata().map_err(io)?.len();
    // The bound is the legacy reader's (`DecodeLegacySData`); Episode 8's `DecodeEnvelope` has none, nor has a raw
    // read.
    if !own && !raw && size > envelope::MAX_FILE as u64 {
        return Err(refuse(format!(
            "{} is over 16 MiB: the legacy SData reader (DecodeLegacySData) does not read a file that big",
            from.display()
        )));
    }
    if too_much([size]) {
        return Err(refuse(format!(
            "{} is larger than 2 GiB: an SData is read whole, and more than 2 GiB is not held at once",
            from.display()
        )));
    }
    // Over a plain entry the game read it plain, but in Episode 8's own envelope, which it reads alone.
    let raw = raw || (matches!(over, Some((_, false))) && !own);
    let mut read = Vec::new();
    std::io::Read::read_to_end(&mut source, &mut read).map_err(io)?;
    // A new Npc\NpcQuest.SData gets its envelope: Episodes 5, 6 and 8 refuse a plain one (EP5 0x47B2A1, EP6 0x48A399,
    // ps0032 0x485E20), and Episode 4 has a reader for each (0x477D45).
    let quest = over.is_none()
        && name.eq_ignore_ascii_case("NpcQuest.SData")
        && folder_is(&decode_ansi(path), "Npc")
        && sdata_file::is_npc_quest(&read);
    let seal_plain = matches!(over, Some((_, true))) || own || quest;
    let (bytes, stored) = sdata_as(&name, read, raw, seal_plain, shown)?;
    copy_bytes(work, *n, &bytes, from, stored)
}

/// The files and folders `paths` bring into a folder: (the user's file, its path in the client).
#[derive(Default, Serialize)]
struct Expanded {
    files: Vec<(PathBuf, Vec<u8>)>,
    empty: Vec<Vec<u8>>,
    merges: Vec<Vec<u8>>,
    #[serde(skip)]
    left_out: usize,
    #[serde(skip)]
    left_out_names: Vec<String>,
}

impl Expanded {
    /// What the plan imports, for the import to compare.
    fn token(&self) -> String {
        hex::encode(sha256(&serde_json::to_vec(self).unwrap_or_default()))
    }
}

/// The folders below `root` that hold nothing to import (no file listed, no folder), never through a link,
/// as names relative to `root`; those whose names the client cannot hold are left out (`left`).
fn empty_folders(
    root: &Path,
    files: &[Vec<u8>],
    left: &mut Vec<String>,
) -> CommandResult<Vec<Vec<u8>>> {
    let mut folders: Vec<String> = Vec::new();
    let mut walk = vec![String::new()];
    while let Some(folder) = walk.pop() {
        let path = studio_formats::disk::below(root, &folder);
        let entries = std::fs::read_dir(&path)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))?;
        for entry in entries.filter_map(Result::ok) {
            let is_folder = entry.file_type().is_ok_and(|t| t.is_dir());
            if let (true, Some(own)) = (is_folder, entry.file_name().to_str()) {
                let name = match folder.as_str() {
                    "" => own.to_owned(),
                    folder => format!("{folder}\\{own}"),
                };
                walk.push(name.clone());
                folders.push(name);
            }
        }
    }
    let inside = |outer: &[u8], inner: &[u8]| {
        inner.len() > outer.len() && inner.starts_with(outer) && inner[outer.len()] == b'\\'
    };
    let encoded: Vec<(String, Option<Vec<u8>>)> = (folders.into_iter())
        .map(|f| {
            let bytes = encode_ansi(&f).filter(|b| name_problem(b).is_none());
            (f, bytes)
        })
        .collect();
    let mut out = Vec::new();
    for (name, bytes) in &encoded {
        let Some(bytes) = bytes else {
            left.push(name.clone());
            continue;
        };
        let holds_folder =
            (encoded.iter()).any(|(_, b)| b.as_deref().is_some_and(|b| inside(bytes, b)));
        if !holds_folder && !files.iter().any(|f| inside(bytes, f)) {
            out.push(bytes.clone());
        }
    }
    Ok(out)
}

/// Lists what `paths` import into `base`, refusing key material and a file with other names on disk before
/// anything is read or copied.
fn expand(index: &Sah, base: &[u8], paths: &[PathBuf]) -> CommandResult<Expanded> {
    let folders = folder_paths(index);
    let mut out = Expanded::default();
    for path in paths {
        refuse_key(path)?;
        let own = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let target = join(base, &name_bytes(own.as_deref().unwrap_or_default())?);
        let meta = std::fs::metadata(path)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))?;
        if !meta.is_dir() {
            refuse_linked(path)?;
            out.files.push((path.clone(), target));
            continue;
        }
        let listing = list_folder(path)?;
        if let Some(key) = &listing.key_file {
            refuse_key(&studio_formats::disk::below(path, key))?;
        }
        for file in &listing.files {
            let from = studio_formats::disk::below(path, decode_ansi(&file.name));
            refuse_key(&from)?;
            refuse_linked(&from)?;
            out.files.push((from, join(&target, &file.name)));
        }
        let names: Vec<Vec<u8>> = listing.files.iter().map(|f| f.name.clone()).collect();
        let mut left = Vec::new();
        let inner = empty_folders(path, &names, &mut left)?;
        if has_folder(&folders, &target) {
            out.merges.push(target.clone());
        } else if listing.files.is_empty() && inner.is_empty() {
            out.empty.push(target.clone());
        }
        let inner = inner.iter().map(|f| join(&target, f));
        out.empty.extend(inner.filter(|f| !has_folder(&folders, f)));
        out.left_out += listing.left_out + left.len();
        out.left_out_names.extend(listing.left_out_names);
        out.left_out_names.extend(left);
    }
    Ok(out)
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// What importing `paths` into folder `folder` would do: nothing is copied or kept.
pub(crate) fn import_plan(
    state: &AppState,
    id: u64,
    seen: &str,
    folder: usize,
    paths: &[PathBuf],
) -> CommandResult<ImportPlan> {
    let archive = client_seen(state, id, seen)?;
    let index = archive.pack.client().index();
    let base = folder_path(index, folder)?;
    let expanded = expand(index, &base, paths)?;
    let files = index.files();
    let work = work_of(state, &archive)?;
    let list = {
        let _held = hold(&work)?;
        current(&archive, &work)?
    };
    let planned = expanded.files.iter().map(|(_, path)| path);
    refuse_into_deleted(&list, index, &base, planned, &expanded.empty, |path| {
        find_file(&files, path)
    })?;
    let alike = alike(index, &files, &list, &expanded.files);
    Ok(ImportPlan {
        folder: shown(index, &base),
        token: expanded.token(),
        files: (expanded.files.into_iter())
            .map(|(from, path)| {
                // The copy replaced is shown as the client spells it (the later of same-folded copies, n3).
                let replaced = find_file(&files, &path);
                ImportFile {
                    replaces: replaced.is_some(),
                    path: shown(index, replaced.map_or(&path, |i| &files[i].0)),
                    from,
                }
            })
            .collect(),
        merges: expanded.merges.iter().map(|p| shown(index, p)).collect(),
        empty: expanded.empty.iter().map(|p| shown(index, p)).collect(),
        left_out: expanded.left_out,
        alike,
        left_out_names: expanded.left_out_names,
    })
}

/// The files of `new` that Episode 8's game could not tell from another one of the client or of `new`, in words: the
/// client as a save of `list` leaves it.
fn alike(
    index: &Sah,
    files: &[(Vec<u8>, &SahFile)],
    list: &ChangeList,
    new: &[(PathBuf, Vec<u8>)],
) -> Vec<String> {
    if index.version != 1 {
        return Vec::new();
    }
    let after = after_save(index, &list.changes);
    let mut all: Vec<Vec<u8>> = (files.iter().enumerate())
        .filter_map(|(i, (path, _))| after.moved.get(&i).cloned().unwrap_or(Some(path.clone())))
        .chain(after.added.into_iter().map(|(path, _)| path))
        .collect();
    let there = all.len();
    // One over a file of the client or of the list takes its place.
    let was: HashSet<Vec<u8>> = files.iter().map(|(path, _)| fold(path)).collect();
    let new = new.iter().map(|(_, path)| path);
    let new = at_save(&list.changes, new.filter(|path| !was.contains(&fold(path))));
    let now: HashSet<Vec<u8>> = all.iter().map(|path| fold(path)).collect();
    all.extend(new.into_iter().filter(|path| !now.contains(&fold(path))));
    let paths: Vec<&[u8]> = all.iter().map(|path| index.below_root(path)).collect();
    (path_twins(&paths).into_iter())
        .filter(|&(_, read)| read >= there)
        .map(|(lost, read)| twin_words(index, &all[lost], &all[read]))
        .collect()
}

/// Refuses an import into folder `base` (its `files`, the entry each replaces by `over`, and its `empty` folders)
/// when the list deletes that folder, one it lies in, or a file it replaces: before a number is reserved or anything
/// is copied.
fn refuse_into_deleted<'a>(
    list: &ChangeList,
    index: &Sah,
    base: &[u8],
    files: impl IntoIterator<Item = &'a Vec<u8>>,
    empty: &[Vec<u8>],
    over: impl Fn(&[u8]) -> Option<usize>,
) -> CommandResult<()> {
    refuse_deleted(&list.changes, index, base, None)?;
    for path in files {
        refuse_deleted(&list.changes, index, path, over(path))?;
    }
    (empty.iter()).try_for_each(|path| refuse_deleted(&list.changes, index, path, None))
}

/// Reserves `count` numbers of the list of `archive` kept in `work`, written at once so no other change takes them,
/// once `check` lets the list have them.
fn reserve_numbers(
    archive: &OpenArchive,
    work: &Path,
    count: usize,
    check: impl FnOnce(&ChangeList) -> CommandResult<()>,
) -> CommandResult<u64> {
    let _held = hold(work)?;
    let mut list = current(archive, work)?;
    check(&list)?;
    let first = list.next;
    list.next += count as u64;
    write(work, &list)?;
    Ok(first)
}

#[cfg(test)]
thread_local! {
    /// The test seam: run as each file's copy starts, on the importing thread.
    pub(super) static COPY_HOOK: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// Copies `planned` outside the list's hold, then keeps their changes and `folders` (new folders) under it, once the
/// client is checked to be at the index `seen` still. Refused, no copy stays.
fn copy_and_commit(
    state: &AppState,
    id: u64,
    seen: &str,
    work: &Path,
    planned: Vec<(Planned, String)>,
    folders: Vec<(u64, Vec<u8>)>,
) -> CommandResult<ClientChanges> {
    let parts: Vec<PathBuf> = planned.iter().map(|(p, _)| part_of(work, p.n)).collect();
    let _copying = Copying::new(parts);
    let mut made = Vec::new();
    let mut changes = Vec::new();
    let copied: CommandResult<()> = planned.into_iter().try_for_each(|(p, shown)| {
        #[cfg(test)]
        COPY_HOOK.with(|hook| hook.borrow().as_ref().map(|hook| hook()));
        let copy = copy_planned(work, &p, &shown)?;
        made.push(copy.file.clone());
        changes.push((
            p.n,
            match p.over {
                Some((entry, _)) => Change::Replace {
                    entry,
                    path: p.path,
                    copy,
                    which: p.which,
                },
                None => Change::Add { path: p.path, copy },
            },
        ));
        Ok(())
    });
    let kept = copied.and_then(|()| {
        let _held = hold(work)?;
        let archive = client_seen(state, id, seen)?;
        let list = current(&archive, work)?;
        changes.extend(
            folders
                .into_iter()
                .map(|(n, path)| (n, Change::CreateFolder { path })),
        );
        commit(work, &archive, id, list, changes, &made)
    });
    if kept.is_err() {
        let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
        remove_copies(work, &parts);
    }
    kept
}

/// Imports `paths` (files and folders) into folder `folder`, but the files in `skip`: a file whose name the client has
/// replaces it, the others are added, each copied into the place first. `token` is the plan the user saw: an
/// import of anything else is refused.
pub(crate) fn import(
    state: &AppState,
    id: u64,
    seen: &str,
    folder: usize,
    paths: &[PathBuf],
    skip: &[PathBuf],
    token: Option<&str>,
) -> CommandResult<ClientChanges> {
    let archive = client_seen(state, id, seen)?;
    let work = work_of(state, &archive)?;
    let index = archive.pack.client().index();
    let base = folder_path(index, folder)?;
    let expanded = expand(index, &base, paths)?;
    if token.is_some_and(|t| t != expanded.token()) {
        return Err(refuse(
            "The files chosen have changed since the plan was shown: nothing was imported. Look at the plan again.",
        ));
    }
    let files = index.files();
    let chosen: Vec<&(PathBuf, Vec<u8>)> = (expanded.files.iter())
        .filter(|(from, _)| !skip.iter().any(|s| same_path(s, from)))
        .collect();
    if chosen.is_empty() && expanded.empty.is_empty() {
        return Err(refuse("Nothing to import: no file was chosen"));
    }
    let count = chosen.len() + expanded.empty.len();
    let first = reserve_numbers(&archive, &work, count, |list| {
        let paths = chosen.iter().map(|(_, path)| path);
        refuse_into_deleted(list, index, &base, paths, &expanded.empty, |path| {
            find_file(&files, path)
        })?;
        for (_, path) in &chosen {
            if find_file(&files, path).is_none() {
                refuse_twin(index, path, None, true)?;
            }
        }
        (expanded.empty.iter()).try_for_each(|path| refuse_twin(index, path, None, false))
    })?;
    let mut planned = Vec::new();
    for (k, (from, path)) in chosen.into_iter().enumerate() {
        let over = match find_file(&files, path) {
            Some(entry) => Some((entry, enveloped(&archive, entry, path)?)),
            None => None,
        };
        let path = over.map_or_else(|| path.clone(), |(entry, _)| files[entry].0.clone());
        let shown = shown(index, &path);
        let n = first + k as u64;
        planned.push((
            Planned {
                n,
                from: from.clone(),
                path,
                which: over.and_then(|(entry, _)| Which::at(&files, entry)),
                over,
            },
            shown,
        ));
    }
    let after = first + planned.len() as u64;
    let folders = (expanded.empty.into_iter().enumerate())
        .map(|(k, path)| (after + k as u64, path))
        .collect();
    // The copies may take long: the client is not held meanwhile, so a save can go on.
    drop(files);
    drop(archive);
    copy_and_commit(state, id, seen, &work, planned, folders)
}

/// Replaces file `entry` with the user's file `file`, copied into the place.
pub(crate) fn replace(
    state: &AppState,
    id: u64,
    seen: &str,
    entry: usize,
    file: &Path,
) -> CommandResult<ClientChanges> {
    refuse_key(file)?;
    refuse_linked(file)?;
    let archive = client_seen(state, id, seen)?;
    let work = work_of(state, &archive)?;
    let index = archive.pack.client().index();
    let path = index
        .files()
        .get(entry)
        .map(|(path, _)| path.clone())
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let over = Some((entry, enveloped(&archive, entry, &path)?));
    let which = Which::at(&index.files(), entry);
    let shown = shown(index, &path);
    let n = reserve_numbers(&archive, &work, 1, |list| {
        refuse_deleted(&list.changes, index, &path, Some(entry))
    })?;
    let from = file.to_path_buf();
    drop(archive);
    let planned = vec![(
        Planned {
            n,
            from,
            path,
            over,
            which,
        },
        shown,
    )];
    copy_and_commit(state, id, seen, &work, planned, Vec::new())
}
