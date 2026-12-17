//! What keeps a copy opened outside the studio, and what clears it. Each copy's
//! note (`open\<n>.json`), held while the studio runs, finds it again at the next start; at close only the copy's
//! own file goes, while it holds what the studio wrote or put back, then its folder when nothing else is in it, never
//! through a link. A copy put back goes only while its Replace is still staged, and
//! a note goes only with its folder.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;

use super::{Copies, Copy, Offered, Outside, bind, new_dir};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, Change, ChangeList, work_of};
use crate::legacy::route;
use crate::state::AppState;

/// No bytes' SHA-256: a copy whose note says it wrote this is offered whatever it holds.
const NOTHING: [u8; 32] = [0; 32];

/// A copy's note: what finds it again at the next start.
#[derive(Serialize, Deserialize)]
struct Note {
    pack: PathBuf,
    /// The file's path in the client's index, as its bytes (hex).
    path: String,
    shown: String,
    name: String,
    base: String,
    written: String,
    /// [`Copy::put`].
    #[serde(default)]
    put: Option<String>,
}

impl Outside {
    /// The copies another run of the studio left (closed with them changed, or ended without closing), each taken
    /// up from its note; a note a studio still running holds is its own, and stays with it.
    pub(super) fn adopt(&self, copies: &mut Copies) {
        let Ok(listed) = std::fs::read_dir(&self.root) else {
            return;
        };
        for item in listed.flatten() {
            let name = item.file_name();
            let Some(n) = (name.to_str())
                .and_then(|s| s.strip_suffix(".json"))
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            if copies.made.iter().any(|c| c.n == n) {
                continue;
            }
            let note = item.path();
            let Ok(held) = hold(&note, false) else {
                continue;
            };
            match Copy::from_note(&self.root, n, held) {
                Some(copy) => copies.made.push(copy),
                None => tracing::warn!("{} is not a copy's note: left as it is", note.display()),
            }
        }
    }
}

/// The note at `path`, held while this studio runs: no other studio writes, takes up or removes it meanwhile (Windows
/// refuses them while this handle is open, and closes it when the studio ends, however it ends).
pub(super) fn hold(path: &Path, create: bool) -> std::io::Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create(create)
        .truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(1); // FILE_SHARE_READ
    }
    options.open(path)
}

impl Copy {
    /// The copy a note held now names; `None` when it is not a note of the studio's.
    pub(super) fn from_note(root: &Path, n: u64, mut held: File) -> Option<Self> {
        let mut text = Vec::new();
        held.read_to_end(&mut text).ok()?;
        let note: Note = serde_json::from_slice(&text).ok()?;
        let sha = |h: &str| -> Option<[u8; 32]> { hex::decode(h).ok()?.try_into().ok() };
        let mut parts = Path::new(&note.name).components();
        if !matches!(
            (parts.next(), parts.next()),
            (Some(Component::Normal(_)), None)
        ) {
            return None;
        }
        Some(Self {
            n,
            file: root.join(n.to_string()).join(&note.name),
            held: Some(held),
            pack: note.pack,
            id: None,
            seen: String::new(),
            entry: 0,
            path: hex::decode(&note.path).ok()?,
            shown: note.shown,
            base: sha(&note.base)?,
            written: sha(&note.written)?,
            put: note.put,
            quiet: None,
            asked: Offered::No,
        })
    }

    /// Writes the copy's note through the handle that holds it.
    pub(super) fn write_note(&mut self) -> CommandResult<()> {
        let note = Note {
            pack: self.pack.clone(),
            path: hex::encode(&self.path),
            shown: self.shown.clone(),
            name: (self.file.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            base: hex::encode(self.base),
            written: hex::encode(self.written),
            put: self.put.clone(),
        };
        let text =
            serde_json::to_vec(&note).map_err(|e| CommandError::new("internal", e.to_string()))?;
        let Some(held) = self.held.as_mut() else {
            return Ok(());
        };
        (held.set_len(0).and_then(|()| held.rewind()))
            .and_then(|()| held.write_all(&text))
            .map_err(|e| {
                CommandError::new("io", format!("the note of {}: {e}", self.file.display()))
            })
    }
}

/// When the studio closes: each copy's own file goes while it holds what the studio wrote, or what it put back while
/// that Replace is still staged, then its folder when nothing else is in it, and only then its note;
/// never through a link. A copy holding other bytes stays, with its note, and is offered again at the next start; so
/// does a copy whose put-back is no longer staged; anything else in its folder stays, and so does the folder.
pub(crate) fn clear(state: &AppState, outside: &Outside) {
    let Ok(mut copies) = outside.copies.lock() else {
        return;
    };
    for mut copy in copies.made.drain(..) {
        let folder = outside.root.join(copy.n.to_string());
        let gone = match copy.put.clone() {
            Some(put) => unstaged(state, &mut copy, &put),
            None => Ok(()),
        }
        .and_then(|()| remove_copy(&outside.root, &folder, &copy));
        if let Err(why) = gone {
            tracing::warn!("kept {}: {why}", copy.file.display());
            continue;
        }
        if let Err(e) = std::fs::remove_dir(&folder)
            && e.kind() != ErrorKind::NotFound
        {
            tracing::warn!(
                "kept {} and its note: something else is in it, or it is in use ({e})",
                folder.display()
            );
            continue;
        }
        drop(copy.held.take());
        let note = outside.note_of(copy.n);
        if let Err(e) = std::fs::remove_file(&note)
            && e.kind() != ErrorKind::NotFound
        {
            tracing::warn!("kept {}: {e}", note.display());
        }
    }
}

/// `Ok` while the Replace `copy`'s last put-back staged (`put`) is still in its client's change list. Else
/// the copy stays: with its client open, its note then says the studio wrote what it shows now, so the next start
/// offers the copy as a change from that; with its client not open, its note stays as it is, for the next close.
fn unstaged(state: &AppState, copy: &mut Copy, put: &str) -> Result<(), String> {
    let Some(id) = bind(state, copy) else {
        return Err(
            "its client is not open, so whether what was put back is still staged is not known"
                .to_owned(),
        );
    };
    let list = state.archive(id).and_then(|a| {
        let now = hex::encode(a.pack.client().index_sha256());
        Ok(Some(changes::read(&work_of(state, &a)?)?).filter(|l| l.index_sha256 == now))
    });
    if list.is_ok_and(|l| l.is_some_and(|l| staged(&l, put))) {
        return Ok(());
    }
    let now = shown_now(state, id, &copy.path).map(|b| sha256(&b));
    (copy.written, copy.base) = match now {
        Some(sha) => (sha, sha),
        None => (NOTHING, copy.base),
    };
    copy.put = None;
    if let Err(e) = copy.write_note() {
        tracing::warn!("{}", e.message);
    }
    Err("what was put back from it is no longer staged (an Undo, a later change): it is offered again".to_owned())
}

/// Whether `list` holds, unlost, the Replace whose copy is `put` (only that put-back made it: Undo removes it, and
/// every Replace has a copy of its own), with no later change of its file or folder.
fn staged(list: &ChangeList, put: &str) -> bool {
    let mut later = Vec::new();
    for s in list.changes.iter().rev() {
        match &s.change {
            Change::Replace {
                entry, path, copy, ..
            } if copy.file == put => {
                let touched = later.iter().any(|c: &&Change| match c {
                    Change::Replace { entry: e, .. } | Change::DeleteFile { entry: e, .. } => {
                        e == entry
                    }
                    Change::DeleteFolder { path: folder, .. } => {
                        path.starts_with(folder) && path.get(folder.len()) == Some(&b'\\')
                    }
                    _ => false,
                });
                return s.lost.is_none() && !touched;
            }
            other => later.push(other),
        }
    }
    false
}

/// The bytes the editors show now for the file at `path` of client `id`.
fn shown_now(state: &AppState, id: u64, path: &[u8]) -> Option<Vec<u8>> {
    let archive = state.archive(id).ok()?;
    let entry = (archive.pack.client().index().files().iter()).rposition(|(p, _)| p == path)?;
    drop(archive);
    route::bytes_now(state, id, entry).ok()
}

/// Removes `copy`'s own file when it holds the bytes the studio wrote or put back; `Ok` once it is gone. Never through a
/// link. The file is first moved into a new folder of the studio's (`open\<n>.clearing<k>`) and checked again there, so
/// a save that comes meanwhile makes a new file, which stays; bytes found changed there go back under their name.
fn remove_copy(root: &Path, folder: &Path, copy: &Copy) -> Result<(), String> {
    if std::fs::symlink_metadata(folder).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        return Ok(());
    }
    if !plain(folder, true) {
        return Err(
            "its folder is a link now, or cannot be read: nothing in it is touched".to_owned(),
        );
    }
    if std::fs::symlink_metadata(&copy.file).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        return Ok(());
    }
    if !holds(&copy.file, copy.written) {
        return Err("it holds bytes the studio did not write or put back".to_owned());
    }
    let aside = new_dir(root, &format!("{}.clearing", copy.n)).map_err(|e| e.to_string())?;
    let moved = aside.join(copy.file.file_name().unwrap_or_default());
    let result = match std::fs::rename(&copy.file, &moved) {
        Err(e) => Err(format!("it could not be moved to be removed ({e})")),
        Ok(()) if holds(&moved, copy.written) => {
            std::fs::remove_file(&moved).map_err(|e| e.to_string())
        }
        // Saved again in the instant it moved: back under its name, never over a file saved there since.
        Ok(()) => Err(
            match std::fs::hard_link(&moved, &copy.file).and_then(|()| std::fs::remove_file(&moved))
            {
                Ok(()) => "it changed as it was being removed".to_owned(),
                Err(e) => format!(
                    "it changed as it was being removed, and stays at {} ({e})",
                    moved.display()
                ),
            },
        ),
    };
    // Empty unless the bytes stayed there, which the words say.
    let _ = std::fs::remove_dir(&aside);
    result
}

/// What a refused read of a copy says, after the copy's name and path: never where it leads.
pub(super) const NOT_READ: &str = "is not read: it is a link now, leads outside its folder or into key material, or has \
                                   other names on disk (hard links)";

/// The bytes of copy `n`'s file `file`, read only while it is a file as itself (no link,
/// junction or other reparse point) directly in its folder `open\<n>` of `root`, as Windows finally opens them (as
/// named on a drive that gives no final path), with no other name on disk and not key material: checked before it is
/// opened, and again on the handle, so a link swapped in is seen before a byte is read. `Ok(None)` when it is refused
/// ([`NOT_READ`]); an error when it is gone or cannot be read.
pub(super) fn read_copy(root: &Path, n: u64, file: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let folder = root.join(n.to_string());
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let home = real(root).join(n.to_string());
    let sound = |now: &Path| {
        plain(&folder, true)
            && plain(file, false)
            && now.parent() == Some(home.as_path())
            && !crate::legacy::build::is_key_material(now)
    };
    std::fs::symlink_metadata(file)?;
    if !sound(&real(file)) {
        return Ok(None);
    }
    let Some(mut opened) = crate::hard_links::open_own(file)? else {
        return Ok(None);
    };
    let now = real(file);
    if !sound(&now) || !crate::legacy::build_pin::is_at(&opened, &now)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    opened.read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}

/// Whether `file` is a file as itself (no link, no other name on disk, not key material) holding the bytes of SHA-256
/// `sha`, checked again on the handle before a byte is read.
fn holds(file: &Path, sha: [u8; 32]) -> bool {
    let now = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    if !plain(file, false) || crate::legacy::build::is_key_material(&now) {
        return false;
    }
    let Ok(Some(mut opened)) = crate::hard_links::open_own(file) else {
        return false;
    };
    let mut bytes = Vec::new();
    crate::legacy::build_pin::is_at(&opened, &now).unwrap_or(false)
        && opened.read_to_end(&mut bytes).is_ok()
        && sha256(&bytes) == sha
}

/// Whether `path` is a folder (`dir`) or a file as itself: no link, junction or other reparse point.
fn plain(path: &Path, dir: bool) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| !is_reparse(&m) && if dir { m.is_dir() } else { m.is_file() })
}

#[cfg(windows)]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt as _;
    meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[cfg(not(windows))]
fn is_reparse(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}
