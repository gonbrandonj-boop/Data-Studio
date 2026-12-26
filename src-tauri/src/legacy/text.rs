//! An old client's text files in the text editor, and any of its files in hex. A file in
//! data.saf is read as the change list has it (its copy there, else the client's), and a save keeps it there as a
//! Replace, "saved from its editor": only Save writes into the client. A file beside data.sah (the "Client folder") is
//! written in place through a temporary file once the old one is kept in the place's `kept` folder.
//!
//! Every save is of the bytes the editor showed (their SHA-256), in the encoding it read them in: a file that changed
//! since, or a place whose code page changed since, is refused. The text is put back in the file's own
//! encoding ([`studio_formats::config::legacy_text`]); a character it cannot store refuses the
//! save, naming its line, and nothing is written.

use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::config::legacy_text::{
    decode_legacy_text, default_page, encode_legacy_text_as, is_text_name,
};
use studio_formats::crypto::sha256;
use studio_formats::file_name::decode_ansi;
use studio_formats::tables::text::{CODE_PAGES, CodePage};

use super::changes::{
    self, Change, ClientChanges, Imported, client_seen, commit, current, hold, refuse,
    remove_copies, shown, work_of,
};
use super::hold::{Copying, part_of};
use super::rebase::{Which, refuse_deleted, staged_copy};
use crate::error::{CommandError, CommandResult};
use crate::guard::key_material;
use crate::state::{AppState, OpenArchive};

/// The largest file the text editor or the hex view shows (past it, the hex view's rows outgrow what the window scrolls).
const MAX_SHOWN: u64 = 16 * 1024 * 1024;
/// The bytes a page of the hex view holds at most.
pub(crate) const HEX_PAGE: u64 = 64 * 1024;
/// The folder of the place where a file beside data.sah is kept before a save writes over it.
pub(super) const KEPT: &str = "kept";
/// A save beside data.sah writes its new bytes first to `.studio-save-<n>.tmp` beside the file, so a person knows it.
/// A studio killed before it took the file's place leaves it; the next open of the client removes it.
pub(super) const SAVING: (&str, &str) = (".studio-save-", ".tmp");

/// A file in data.saf (its entry), or one beside data.sah (its name), or one of the old server's folder linked to the
/// client (its full path: [`super::server`]).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextAt {
    Entry(usize),
    Root(String),
    Server(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootFile {
    pub name: String,
    pub size: u64,
    /// It opens as text; every file opens in hex.
    pub text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFile {
    pub name: String,
    pub text: String,
    pub encoding: String,
    /// The client's code page it was read with (its label): a save after the client's code page changed is refused.
    pub page: String,
    pub read_only: Option<String>,
    /// The SHA-256 of the bytes shown: the save is refused once the file holds others.
    pub sha256: String,
    /// The index the client showed.
    pub seen: String,
    /// It shows its copy in the change list.
    pub staged: bool,
    pub size: u64,
}

/// What a tab showed of its file: the client's index and the bytes it read it from, the encoding it read them in and
/// the client's code page then. A save over anything else is refused.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub seen: String,
    pub sha256: String,
    pub encoding: String,
    pub page: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSaved {
    pub sha256: String,
    pub message: String,
    pub changes: Option<ClientChanges>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HexPage {
    pub size: u64,
    pub offset: u64,
    pub hex: String,
}

/// The folder data.sah is in. An extracted folder has none; its files are all in its tree.
fn folder_of(archive: &OpenArchive) -> CommandResult<PathBuf> {
    if archive.pack.client().is_folder() {
        return Err(refuse(
            "An extracted folder has no data.sah, so no files beside it: every file of the folder is in its tree."
                .to_owned(),
        ));
    }
    let sah = archive.pack.path();
    Ok(sah
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf))
}

/// The code page of the client's text files: the one chosen for the client ([`super::route::page_of`]), else its
/// Original client project's, when that is the project open, else Korean (949). What a client's tables tell of their
/// page is not taken for its text files: those are other files, often left in the game's first language.
pub(crate) fn page_of(state: &AppState, archive: &OpenArchive) -> CodePage {
    page_set(state, archive).unwrap_or_else(default_page)
}

/// The page [`page_of`] has from a choice: the client's, or its project's. `None`: Korean is only what is fallen
/// back on, and a text file read in it with letters past ASCII may be in another page.
pub(crate) fn page_set(state: &AppState, archive: &OpenArchive) -> Option<CodePage> {
    if let Some(page) = super::route::page_of::chosen_for(state, archive) {
        return Some(page);
    }
    let ours = |p: &crate::project::Project| {
        (p.manifest.archives.iter())
            .any(|a| std::fs::canonicalize(a).is_ok_and(|a| a == archive.canonical))
    };
    (state.project().ok().filter(ours))
        .and_then(|p| p.manifest.text_code_page)
        .and_then(|label| CodePage::from_label(&label).ok())
}

/// The file `name` beside data.sah: a plain name of a file there (not a link), never key material.
pub(crate) fn root_path(archive: &OpenArchive, name: &str) -> CommandResult<PathBuf> {
    let plain =
        !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/', ':', '\0']);
    if !plain {
        return Err(refuse(format!(
            "{name:?} is not the name of a file beside data.sah"
        )));
    }
    let path = studio_formats::disk::below(&folder_of(archive)?, name);
    if let Some(why) = key_material(&path) {
        return Err(refuse(format!("{name}: {why}")));
    }
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_file() => Ok(path),
        Ok(_) => Err(refuse(format!("{name} is not a file beside data.sah"))),
        Err(e) => Err(CommandError::new("not_found", format!("{name}: {e}"))),
    }
}

fn io(path: &Path, e: impl std::fmt::Display) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

/// The files beside data.sah of the client open as `id`, by name; key material is left out.
pub(crate) fn root_files(state: &AppState, id: u64) -> CommandResult<Vec<RootFile>> {
    let archive = state.archive(id)?;
    let dir = folder_of(&archive)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| io(&dir, e))? {
        let entry = entry.map_err(|e| io(&dir, e))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.file_type().is_file() && key_material(&entry.path()).is_none() {
            let text = is_text_name(&name);
            out.push(RootFile {
                name,
                size: meta.len(),
                text,
            });
        }
    }
    out.sort_by_key(|f| f.name.to_lowercase());
    Ok(out)
}

/// The bytes of `entry` as the change list has them: its copy there, else the client's.
fn entry_bytes(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    entry: usize,
) -> CommandResult<(Vec<u8>, bool)> {
    match staged_copy(state, id, entry) {
        Some(path) => Ok((std::fs::read(&path).map_err(|e| io(&path, e))?, true)),
        None => Ok((archive.pack.read_entry(entry)?, false)),
    }
}

/// The entry `entry`'s full name in the index, refused unless it opens as text.
fn text_entry(archive: &OpenArchive, entry: usize) -> CommandResult<(Vec<u8>, String, u64)> {
    let index = archive.pack.client().index();
    let files = index.files();
    let (path, file) = files
        .get(entry)
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let name = shown(index, path);
    if !is_text_name(&decode_ansi(path)) {
        return Err(refuse(format!(
            "{name} does not open as text: the hex view shows it (up to 16 MiB)"
        )));
    }
    Ok((path.clone(), name, u64::from(file.size)))
}

/// Refuses a file larger than the editor and the hex view show (`what` names which).
pub(super) fn too_large(name: &str, size: u64, what: &str) -> CommandResult<()> {
    match size > MAX_SHOWN {
        true => Err(refuse(format!(
            "{name} holds {size} bytes, more than {what} shows (16 MiB). Extract it to look at it with another tool."
        ))),
        false => Ok(()),
    }
}

/// The file `at` of the client open as `id`, as text.
pub(crate) fn open(state: &AppState, id: u64, at: &TextAt) -> CommandResult<TextFile> {
    let archive = state.archive(id)?;
    let seen = hex::encode(archive.pack.client().index_sha256());
    let (name, bytes, staged) = match at {
        TextAt::Entry(entry) => {
            let (_, name, size) = text_entry(&archive, *entry)?;
            too_large(&name, size, "the text editor")?;
            let (bytes, staged) = entry_bytes(state, id, &archive, *entry)?;
            (name, bytes, staged)
        }
        TextAt::Root(name) => {
            let path = root_path(&archive, name)?;
            if !is_text_name(name) {
                return Err(refuse(format!(
                    "{name} does not open as text: the hex view shows it (up to 16 MiB)"
                )));
            }
            too_large(
                name,
                std::fs::metadata(&path).map_err(|e| io(&path, e))?.len(),
                "the text editor",
            )?;
            (
                name.clone(),
                std::fs::read(&path).map_err(|e| io(&path, e))?,
                false,
            )
        }
        TextAt::Server(path) => {
            let (name, bytes) = super::server::text_bytes(state, id, path)?;
            (name, bytes, false)
        }
    };
    let page = page_of(state, &archive);
    let shown = decode_legacy_text(&bytes, page);
    Ok(TextFile {
        name,
        text: shown.text,
        encoding: shown.encoding,
        page: page.label().to_owned(),
        read_only: shown.read_only,
        sha256: hex::encode(sha256(&bytes)),
        seen,
        staged,
        size: bytes.len() as u64,
    })
}

/// A tab's own words for [`client_seen`]'s refusal: its entry numbers are of the index it opened the file in.
fn seen_words(e: CommandError) -> CommandError {
    match e.code {
        "conflict" => CommandError::new(
            "conflict",
            "data.sah changed since this tab opened the file (the client was saved or rebuilt). Nothing was saved: \
             copy what you typed, close the tab and open the file again.",
        ),
        _ => e,
    }
}

/// Refuses bytes other than those the editor showed.
pub(super) fn unchanged(name: &str, bytes: &[u8], shown: &str) -> CommandResult<()> {
    match hex::encode(sha256(bytes)) == shown.to_ascii_lowercase() {
        true => Ok(()),
        false => Err(CommandError::new(
            "conflict",
            format!(
                "{name} changed since its tab opened it (in the change list or on the disk). Nothing was saved: \
                 copy what you typed, close the tab and open the file again."
            ),
        )),
    }
}

/// A code page's words ("Korean (949)") from its label.
fn page_words(label: &str) -> &str {
    (CODE_PAGES.iter())
        .find(|(l, _)| l.eq_ignore_ascii_case(label))
        .map_or(label, |(_, words)| words)
}

/// `text` in the bytes it saves as, typed over `old`, which the tab `shown` read. Refused when the
/// client's code page changed since the tab read the file, so text read in one code page is never written in another;
/// else in the encoding the tab read it in ([`encode_legacy_text_as`]).
pub(super) fn encoded_as_read(
    name: &str,
    old: &[u8],
    page: CodePage,
    shown: &Shown,
    text: &str,
) -> CommandResult<Vec<u8>> {
    if !page.label().eq_ignore_ascii_case(&shown.page) {
        return Err(CommandError::new(
            "conflict",
            format!(
                "The code page changed since {name} opened: the client's code page was {}, and is now {}. Nothing \
                 was saved: copy what you typed, close the tab and open the file again.",
                page_words(&shown.page),
                page_words(page.label())
            ),
        ));
    }
    Ok(encode_legacy_text_as(old, page, &shown.encoding, text)?)
}

/// Saves `text`, typed over the file `at` of the client open as `id` as the tab `shown` it; `stamp`, the local date
/// and time, names where a file beside data.sah is kept.
pub(crate) fn save(
    state: &AppState,
    id: u64,
    at: &TextAt,
    shown: &Shown,
    text: &str,
    stamp: &str,
) -> CommandResult<TextSaved> {
    match at {
        TextAt::Entry(entry) => save_entry(state, id, *entry, shown, text),
        TextAt::Root(name) => save_root(state, id, name, shown, text, stamp),
        TextAt::Server(path) => super::server::save_text(state, id, path, shown, text, stamp),
    }
}

/// A file of data.saf, kept in the change list as a Replace, as [`super::import::replace`] keeps a chosen file.
fn save_entry(
    state: &AppState,
    id: u64,
    entry: usize,
    shown: &Shown,
    text: &str,
) -> CommandResult<TextSaved> {
    let (seen, sha) = (&shown.seen, &shown.sha256);
    let archive = client_seen(state, id, seen).map_err(seen_words)?;
    let work = work_of(state, &archive)?;
    let (path, name, _) = text_entry(&archive, entry)?;
    let (old, _) = entry_bytes(state, id, &archive, entry)?;
    unchanged(&name, &old, sha)?;
    let bytes = encoded_as_read(&name, &old, page_of(state, &archive), shown, text)?;
    let new_sha = hex::encode(sha256(&bytes));
    if bytes == old {
        let message = format!("{name} is as it was: nothing to save.");
        return Ok(TextSaved {
            sha256: new_sha,
            message,
            changes: None,
        });
    }
    let index = archive.pack.client().index();
    let which = Which::at(&index.files(), entry);
    let n = {
        let _held = hold(&work)?;
        let mut list = current(&archive, &work)?;
        refuse_deleted(&list.changes, index, &path, Some(entry))?;
        let n = list.next;
        list.next += 1;
        changes::write(&work, &list)?;
        n
    };
    drop(archive);
    let part = part_of(&work, n);
    let _copying = Copying::new(vec![part.clone()]);
    let written = std::fs::File::create(&part)
        .and_then(|mut out| out.write_all(&bytes).and_then(|()| out.sync_all()))
        .map_err(|e| io(&part, e));
    let copy = format!("{n}.copy");
    let kept = written.and_then(|()| {
        let _held = hold(&work)?;
        let archive = client_seen(state, id, seen).map_err(seen_words)?;
        // Again under the list's hold: no other save of this file came between.
        unchanged(&name, &entry_bytes(state, id, &archive, entry)?.0, sha)?;
        let list = current(&archive, &work)?;
        let change = Change::Replace {
            entry,
            path,
            copy: Imported {
                file: copy.clone(),
                size: bytes.len() as u64,
                sha256: new_sha.clone(),
                from: None,
                sealed: false,
                opened: false,
                paired: None,
            },
            which,
        };
        commit(
            &work,
            &archive,
            id,
            list,
            vec![(n, change)],
            std::slice::from_ref(&copy),
        )
    });
    match kept {
        Ok(view) => Ok(TextSaved {
            sha256: new_sha,
            message: format!(
                "{name} is saved in the change list: save the client to write it into data.saf."
            ),
            changes: Some(view),
        }),
        Err(e) => {
            remove_copies(&work, &[format!("{n}.part")]);
            Err(e)
        }
    }
}

/// Refuses a time that is not digits, spaces, dots and dashes: it names a folder of the place.
pub(super) fn check_stamp(stamp: &str) -> CommandResult<()> {
    let fits = (1..=32).contains(&stamp.len())
        && stamp
            .bytes()
            .all(|b| b.is_ascii_digit() || b" .-".contains(&b))
        && stamp.ends_with(|c: char| c.is_ascii_digit());
    match fits {
        true => Ok(()),
        false => Err(refuse(format!(
            "{stamp:?} is not a date and time such as 2026-12-11 14.05.33. Nothing was saved."
        ))),
    }
}

/// Puts `bytes` in the place of `target`, a file in `folder`: written and synced as `.studio-save-<n>.tmp` in the same
/// folder, then renamed over it in one step (no folder above, and no other drive, is needed).
pub(super) fn write_in_place(folder: &Path, target: &Path, bytes: &[u8]) -> CommandResult<()> {
    let mut n = 1u32;
    let (temp, mut file) = loop {
        let temp = folder.join(format!("{}{n}{}", SAVING.0, SAVING.1));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(io(&temp, e)),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    match written.and_then(|()| studio_formats::share::replace(&temp, target)) {
        Ok(()) => Ok(()),
        Err(e) => {
            // One that cannot be removed now is removed at the client's next open.
            let _ = std::fs::remove_file(&temp);
            Err(io(target, e))
        }
    }
}

/// A name a save beside data.sah gives its new bytes for a moment: `.studio-save-<n>.tmp`, `<n>` digits.
fn is_leftover(name: &str) -> bool {
    (name.strip_prefix(SAVING.0))
        .and_then(|rest| rest.strip_suffix(SAVING.1))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Removes from the folder of the client `sah` the files a studio killed in a save beside data.sah left
/// (`.studio-save-<n>.tmp`) and nothing else, under the folder's lock, so never one a save is writing now. When the
/// folder is busy or a file cannot be removed, the next open tries again.
pub(crate) fn remove_leftovers(sah: &Path) {
    let Some(folder) = sah.parent() else { return };
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let leftovers: Vec<PathBuf> = (entries.flatten())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().is_some_and(is_leftover))
        .map(|e| e.path())
        .collect();
    if leftovers.is_empty() {
        return;
    }
    if let Ok(Ok(_folder)) = FolderLock::take_for(folder, "a removal of a save's leftover files") {
        for leftover in leftovers {
            let _ = std::fs::remove_file(leftover);
        }
    }
}

/// Where the file `name` is kept in `folder` (the place's `kept\<stamp>`): a name no earlier save there took.
pub(super) fn kept_path(folder: &Path, name: &str) -> PathBuf {
    std::iter::once(folder.join(name))
        .chain((2..=u32::MAX).map(|k| folder.join(format!("{name}.{k}"))))
        .find(|p| !p.exists())
        .unwrap_or_else(|| folder.join(name))
}

/// A file beside data.sah, written in place once its old bytes are kept in the place.
fn save_root(
    state: &AppState,
    id: u64,
    name: &str,
    shown: &Shown,
    text: &str,
    stamp: &str,
) -> CommandResult<TextSaved> {
    check_stamp(stamp)?;
    let archive = state.archive(id)?;
    let path = root_path(&archive, name)?;
    if !is_text_name(name) {
        return Err(refuse(format!(
            "{name} does not open as text: nothing was saved"
        )));
    }
    // A file in a linked old server's folder too is refused on a live game's PC.
    super::server::may_save(state, &path)?;
    let work = work_of(state, &archive)?;
    // The one folder lock saves, builds and extractions take.
    let folder = folder_of(&archive)?;
    let _folder = match FolderLock::take_for(&folder, "a save of a file beside data.sah")? {
        Ok(lock) => lock,
        Err(by) => {
            return Err(CommandError::new(
                "conflict",
                format!(
                    "The client's folder is being written by {by} right now. Nothing was saved: save again when it \
                     is done."
                ),
            ));
        }
    };
    let old = std::fs::read(&path).map_err(|e| io(&path, e))?;
    unchanged(name, &old, &shown.sha256)?;
    let bytes = encoded_as_read(name, &old, page_of(state, &archive), shown, text)?;
    let new_sha = hex::encode(sha256(&bytes));
    if bytes == old {
        let message = format!("{name} is as it was: nothing to save.");
        return Ok(TextSaved {
            sha256: new_sha,
            message,
            changes: None,
        });
    }
    let kept_in = work.join(KEPT).join(stamp);
    std::fs::create_dir_all(&kept_in).map_err(|e| io(&kept_in, e))?;
    let kept = kept_path(&kept_in, name);
    write_atomically(&kept, &old)?;
    write_in_place(&folder, &path, &bytes)?;
    Ok(TextSaved {
        sha256: new_sha,
        message: format!(
            "{name} is saved beside data.sah. The file as it was is kept in {}.",
            kept.display()
        ),
        changes: None,
    })
}

/// A page of the file `at` in hex: up to [`HEX_PAGE`] bytes from `offset`.
pub(crate) fn hex_page(
    state: &AppState,
    id: u64,
    at: &TextAt,
    offset: u64,
) -> CommandResult<HexPage> {
    let archive = state.archive(id)?;
    let (name, (size, bytes)) = match at {
        TextAt::Entry(entry) => {
            let entry = *entry;
            let index = archive.pack.client().index();
            let files = index.files();
            let (path, file) = (files.get(entry))
                .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
            let (name, size) = (shown(index, path), u64::from(file.size));
            let page = match staged_copy(state, id, entry) {
                Some(path) => file_page(&path, offset)?,
                // shortcut: each page reads the entry from its start (at most 16 MiB); read from data.saf at the
                // offset once pages deep in a large entry are slow.
                None => {
                    too_large(&name, size, "the hex view")?;
                    let end = offset.saturating_add(HEX_PAGE).min(size);
                    let read = archive
                        .pack
                        .read_entry_prefix(entry, usize::try_from(end).unwrap_or(usize::MAX))?;
                    (size, slice_page(&read, offset).1)
                }
            };
            (name, page)
        }
        TextAt::Root(name) => (
            name.clone(),
            file_page(&root_path(&archive, name)?, offset)?,
        ),
        TextAt::Server(path) => {
            let (_, file, name) = super::server::file_of(state, id, path)?;
            (name, file_page(&file, offset)?)
        }
    };
    // Past 16 MiB the rows outgrow what the window scrolls.
    too_large(&name, size, "the hex view")?;
    Ok(HexPage {
        size,
        offset,
        hex: hex::encode(bytes),
    })
}

fn slice_page(bytes: &[u8], offset: u64) -> (u64, Vec<u8>) {
    let size = bytes.len() as u64;
    let from = offset.min(size);
    let to = from.saturating_add(HEX_PAGE).min(size);
    (size, bytes[from as usize..to as usize].to_vec())
}

fn file_page(path: &Path, offset: u64) -> CommandResult<(u64, Vec<u8>)> {
    let mut file = std::fs::File::open(path).map_err(|e| io(path, e))?;
    let size = file.metadata().map_err(|e| io(path, e))?.len();
    let from = offset.min(size);
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(from)).map_err(|e| io(path, e))?;
    (file.take(HEX_PAGE))
        .read_to_end(&mut bytes)
        .map_err(|e| io(path, e))?;
    Ok((size, bytes))
}
