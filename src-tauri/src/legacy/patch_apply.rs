//! Opening and applying patches. Open shows a patch read only. Apply puts every
//! file of the patches chosen, in their number order, into the open client's change list as an Add or a Replace, each
//! copied first into the studio's own folder for the client: it never writes the client, the list's own save does. A
//! patch that is refused, or one changed since it was shown, changes nothing: all are opened and checked before a
//! number is reserved, and all are kept in the list at once.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256_file;
use studio_formats::file_name::{decode_ansi, name_problem};
use studio_formats::patch::{Patch, number_of};
use studio_formats::sah::name_text;

use super::build::{is_key_material, name_of};
use super::changes::{
    Change, ClientChanges, Imported, Which, client_seen, commit, current, find_file, hold, refuse,
    refuse_twin, remove_copies, shown, work_of, write,
};
use super::hold::{Copying, part_of};
use super::rebase::refuse_deleted;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// One file of a patch, as Open shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchFile {
    /// Its path in the client (`Data\…`).
    pub path: String,
    pub size: u32,
    /// Whether the open client has a file there, which it replaces; `None` with no client.
    pub replaces: Option<bool>,
}

/// A patch, read only.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchView {
    pub path: PathBuf,
    pub name: String,
    /// The number its name gives (`ps0056.patch`); `None` for another name.
    pub number: Option<u32>,
    pub files: Vec<PatchFile>,
    pub bytes: u64,
    /// An old tool's Deflate patch.
    pub deflated: bool,
    /// The SHA-256 of the patch as it was read: an apply of another is refused.
    pub token: String,
    /// The index of the client `replaces` was read against.
    pub index_sha256: Option<String>,
}

/// A patch to apply, as it was shown.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub path: PathBuf,
    pub token: String,
}

/// Refuses key material by its name alone, as chosen and as Windows resolves it, never opening it; the words name
/// no path.
pub(super) fn refuse_key(path: &Path) -> CommandResult<()> {
    match is_key_material(path) {
        true => Err(refuse(
            "A file holding key material was chosen: the studio never opens a key as a patch. Nothing was read.",
        )),
        false => Ok(()),
    }
}

/// The patch `path`, its refusal in words naming it.
pub(super) fn opened_patch(path: &Path) -> CommandResult<Patch> {
    Patch::open(path).map_err(|e| {
        let code = CommandError::from(e);
        CommandError {
            message: format!(
                "{} is not a patch the studio reads: {}. Nothing was changed.",
                path.display(),
                code.message
            ),
            ..code
        }
    })
}

/// The path in the client of `path`, a file of a patch: below the client's top folder.
fn in_client(root: &[u8], path: &[u8]) -> Vec<u8> {
    match root.is_empty() {
        true => path.to_vec(),
        false => [root, b"\\", path].concat(),
    }
}

/// The patch `path`, read only; with the open client `id`, whether each file replaces one of its own.
pub(crate) fn open(state: &AppState, path: &Path, id: Option<u64>) -> CommandResult<PatchView> {
    refuse_key(path)?;
    let patch = opened_patch(path)?;
    let archive = id.map(|id| state.archive(id)).transpose()?;
    let client = archive.as_deref().map(|a| a.pack.client());
    let files = patch.index.files();
    let view = |p: &[u8], size| match client {
        Some(client) => {
            let index = client.index();
            let target = in_client(name_text(&index.root.name), p);
            // The copy replaced is shown as the client spells it (the later of same-folded copies).
            let all = index.files();
            let replaced = find_file(&all, &target);
            PatchFile {
                path: shown(index, replaced.map_or(&target, |i| &all[i].0)),
                size,
                replaces: Some(replaced.is_some()),
            }
        }
        None => PatchFile {
            path: format!("Data\\{}", decode_ansi(p)),
            size,
            replaces: None,
        },
    };
    Ok(PatchView {
        name: name_of(path),
        number: number_of(&name_of(path)),
        bytes: files.iter().map(|(_, f)| u64::from(f.size)).sum(),
        files: files.iter().map(|(p, f)| view(p, f.size)).collect(),
        deflated: patch.deflated,
        token: hex::encode(patch.sha256),
        index_sha256: client.map(|c| hex::encode(c.index_sha256())),
        path: path.to_path_buf(),
    })
}

/// One file to copy into the list: its patch and its place there, its path in the client, the entry it replaces.
struct Planned {
    n: u64,
    patch: usize,
    file: usize,
    path: Vec<u8>,
    over: Option<usize>,
    which: Option<Which>,
}

/// The patches `shown`, opened and checked, in their number order.
fn in_order(shown: &[Shown]) -> CommandResult<Vec<(u32, PathBuf, Patch)>> {
    if shown.is_empty() {
        return Err(refuse("No patch was chosen: nothing was changed"));
    }
    let mut patches = Vec::new();
    for s in shown {
        refuse_key(&s.path)?;
        let name = name_of(&s.path);
        let number = number_of(&name).ok_or_else(|| {
            refuse(format!(
                "{name} is not named ps and a number (.patch), so its place among patches is not known: name it as \
                 the updater asks for it. Nothing was changed."
            ))
        })?;
        let patch = opened_patch(&s.path)?;
        if !hex::encode(patch.sha256).eq_ignore_ascii_case(&s.token) {
            return Err(refuse(format!(
                "{} has changed since it was shown: nothing was changed. Open it again.",
                s.path.display()
            )));
        }
        patches.push((number, s.path.clone(), patch));
    }
    patches.sort_by_key(|(number, _, _)| *number);
    if let Some(w) = patches.windows(2).find(|w| w[0].0 == w[1].0) {
        return Err(refuse(format!(
            "{} and {} are both patch {}: apply one of them. Nothing was changed.",
            name_of(&w[0].1),
            name_of(&w[1].1),
            w[0].0
        )));
    }
    Ok(patches)
}

/// Copies file `p.file` of patch `patch` (read from `from`) into the place as change `p.n`'s unfinished copy.
fn copy_file(work: &Path, p: &Planned, patch: &Patch, from: &Path) -> CommandResult<Imported> {
    let part = part_of(work, p.n);
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", part.display()));
    let files = patch.index.files();
    let file = files[p.file].1;
    let copied = std::fs::File::create(&part)
        .map_err(io)
        .and_then(|mut out| {
            patch.pieces(file, &mut |piece| {
                out.write_all(piece)
                    .map_err(|source| studio_formats::FormatError::Io {
                        path: part.clone(),
                        source,
                    })
            })?;
            out.sync_all().map_err(io)?;
            Ok(sha256_file(&part)?)
        });
    let sha = copied.inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })?;
    Ok(Imported {
        file: format!("{}.copy", p.n),
        size: u64::from(file.size),
        sha256: hex::encode(sha),
        from: Some(from.to_path_buf()),
        // A patch holds the bytes as the client holds them: they go in as they are.
        sealed: false,
        opened: false,
        paired: None,
    })
}

/// Applies the patches `shown` (each as it was shown) to the open client `id`, as the view `seen` read it: every file of
/// each, in number order, kept in its change list as a Replace of the file it has there, else an Add.
pub(crate) fn apply(
    state: &AppState,
    id: u64,
    seen: &str,
    shown_patches: &[Shown],
) -> CommandResult<ClientChanges> {
    let patches = in_order(shown_patches)?;
    let archive = client_seen(state, id, seen)?;
    let work = work_of(state, &archive)?;
    let index = archive.pack.client().index();
    let files = index.files();
    let root = name_text(&index.root.name).to_vec();
    let mut planned = Vec::new();
    for (k, (_, _, patch)) in patches.iter().enumerate() {
        for (i, (path, _)) in patch.index.files().iter().enumerate() {
            let target = in_client(&root, path);
            let over = find_file(&files, &target);
            if over.is_none()
                && let Some(why) = name_problem(&target)
            {
                return Err(refuse(format!(
                    "{}: {why}. Nothing was changed.",
                    shown(index, &target)
                )));
            }
            planned.push(Planned {
                n: 0,
                patch: k,
                file: i,
                which: over.and_then(|entry| Which::at(&files, entry)),
                path: over.map_or(target, |entry| files[entry].0.clone()),
                over,
            });
        }
    }
    let first = {
        let _held = hold(&work)?;
        let mut list = current(&archive, &work)?;
        for p in &planned {
            refuse_deleted(&list.changes, index, &p.path, p.over)?;
            if p.over.is_none() {
                refuse_twin(index, &p.path, None, true)?;
            }
        }
        let first = list.next;
        list.next += planned.len() as u64;
        write(&work, &list)?;
        first
    };
    for (k, p) in planned.iter_mut().enumerate() {
        p.n = first + k as u64;
    }
    drop(files);
    drop(archive);
    let kept = copy_and_commit(state, id, seen, &work, &planned, &patches);
    kept.map(|mut view| {
        let names: Vec<String> = patches.iter().map(|(_, path, _)| name_of(path)).collect();
        let applied = format!(
            "{} files of {} are in the change list, in number order: save to write them into the client. Version.ini \
             is not changed.",
            planned.len(),
            names.join(", ")
        );
        view.note = Some(match view.note.take() {
            Some(note) => format!("{applied} {note}"),
            None => applied,
        });
        view
    })
}

/// Copies `planned` outside the list's hold, then keeps their changes under it, once the client is checked to be at the
/// index `seen` still. Refused, no copy stays.
fn copy_and_commit(
    state: &AppState,
    id: u64,
    seen: &str,
    work: &Path,
    planned: &[Planned],
    patches: &[(u32, PathBuf, Patch)],
) -> CommandResult<ClientChanges> {
    let _copying = Copying::new(planned.iter().map(|p| part_of(work, p.n)).collect());
    let mut made = Vec::new();
    let mut changes = Vec::new();
    let copied: CommandResult<()> = planned.iter().try_for_each(|p| {
        let (_, from, patch) = &patches[p.patch];
        let copy = copy_file(work, p, patch, from)?;
        made.push(copy.file.clone());
        changes.push((
            p.n,
            match p.over {
                Some(entry) => Change::Replace {
                    entry,
                    path: p.path.clone(),
                    copy,
                    which: p.which,
                },
                None => Change::Add {
                    path: p.path.clone(),
                    copy,
                },
            },
        ));
        Ok(())
    });
    let kept = copied.and_then(|()| {
        let _held = hold(work)?;
        let archive = client_seen(state, id, seen)?;
        let list = current(&archive, work)?;
        commit(work, &archive, id, list, changes, &made)
    });
    if kept.is_err() {
        let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
        remove_copies(work, &parts);
    }
    kept
}
