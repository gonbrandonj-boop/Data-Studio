//! The old server's `Data` folder linked to a client: its files listed, and nothing
//! above it, each opened in an editor the studio has: a `.svmap` in the Server maps editor and an `.SData` through the
//! built-in layout (both as table files), the text kinds in the text editor ([`super::text`]), the rest in hex only.
//!
//! A save is judged by where its file lies, however it was opened: any file in a server folder linked to a client
//! ([`may_save`]) is refused on a PC that runs the live game (its setting), its old bytes are kept in that client's
//! place, and the words say the server reads it at its start. Its own saves write through a temporary file.
//!
//! Refused as the server's folder: a drive's top, a key folder, the studio's own folders, an open client's
//! folder or a client below it, and a folder with none of the old server's marks ([`refused_folder`], [`refused_link`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::sdata::file::kind_of;

use super::changes::{refuse, work_of};
use super::places;
use super::text::{self, Shown, TextSaved};
use crate::commands::legacy_open::is_key_file;
use crate::error::{CommandError, CommandResult};
use crate::file_io::shown;
use crate::guard::key_material;
use crate::state::AppState;

/// The words that say when the server takes a save.
pub(crate) const AT_START: &str =
    "The server reads these files at its start: it takes a saved file when it starts again.";
/// The setting's words, this PC's in general, and where it is
/// switched (the Server root, as no project is needed).
const LIVE_GAME: &str = "This PC runs the live game, so nothing that could change a live game is written from here: \
     saves into the old server's Data folder are refused. Nothing was saved. Switch “This PC runs the live game” off \
     (under the Server root) only on a PC that runs no live game.";
/// Key folders and files are never listed, opened or named.
const KEY_FOLDER: &str = "The folder chosen is in a key folder or holds key material: the studio never lists, opens or \
     names one.";
const KEY_FILE: &str = "A key file, or a file in a key folder, was asked for: the studio never opens or names one. \
     Nothing was read.";
/// The server's text files (its `.ini`, `Lua\*.lua`, `FlightRoutes.txt`, the `*_string.DB`
/// strings and the AI scripts `.ai .ac .afs .ah .alo .H .PAI .FDB`), opened in the text editor.
const TEXT: [&str; 12] = [
    "ini", "lua", "txt", "db", "ai", "ac", "afs", "ah", "alo", "h", "pai", "fdb",
];
/// More than an old server's `Data` holds (349 files in a real copy): past it the folder is not listed.
const MAX_ENTRIES: usize = 20_000;

/// How a file of the server's folder opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Opens {
    /// A `.svmap`, in the Server maps editor.
    Map,
    /// An `.SData` whose name starts with a table's (`KillStatus-Original.SData`), through the built-in layout.
    Table,
    /// One of [`TEXT`], in the text editor.
    Text,
    /// Anything else (`vssver.scc`, a `monsterEx.SData` no reader knows yet): kept as it is, shown in hex.
    Hex,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFile {
    /// Its path in the folder, `\` between folders.
    pub path: String,
    pub size: u64,
    pub opens: Opens,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFiles {
    /// The `Data` folder, as Windows names it.
    pub folder: String,
    /// Its folders, by their paths in it.
    pub folders: Vec<String>,
    pub files: Vec<ServerFile>,
    /// Files a save of the studio's left when it did not finish (`.studio-save-<n>.tmp`, `<file>.partial`): named,
    /// never removed, never read by the server.
    pub leftovers: Vec<String>,
    /// Folders below the top that could not be read, each with why: left out, as is all
    /// they hold.
    pub unread: Vec<String>,
}

fn io(path: &Path, e: impl std::fmt::Display) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

/// Whether the folder holds one of the old server's marks: `Map.ini` or `NpcQuest.SData` at its top, or an `.svmap` in
/// its `Map` folder (three looks and one listing of `Map`, nothing above).
fn has_marks(folder: &Path) -> bool {
    let svmap = |e: std::fs::DirEntry| {
        Path::new(&e.file_name())
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("svmap"))
            && e.file_type().is_ok_and(|t| t.is_file())
    };
    folder.join("Map.ini").is_file()
        || folder.join("NpcQuest.SData").is_file()
        || (std::fs::symlink_metadata(folder.join("Map")).is_ok_and(|m| m.is_dir())
            && std::fs::read_dir(folder.join("Map"))
                .is_ok_and(|mut d| d.any(|e| e.is_ok_and(svmap))))
}

/// What makes `real` (a folder as Windows names it) one of the studio's own, or an open client's, or `None` (an open
/// project in both orders, as this runs at every use).
fn studio_folder(state: &AppState, real: &Path) -> Option<&'static str> {
    let overlap = |other: &Path| {
        std::fs::canonicalize(other).is_ok_and(|o| real.starts_with(&o) || o.starts_with(real))
    };
    if places::profile(state).is_ok_and(|p| overlap(&p.join(crate::edition::NAME))) {
        return Some("is in or holds the studio's own folder of places");
    }
    if real
        .ancestors()
        .any(|a| a.join(places::PLACE_FILE).is_file())
    {
        return Some("is in a client's place, where the studio keeps its work");
    }
    if let Ok(project) = state.project()
        && (overlap(&project.dir) || overlap(&project.manifest.client_root))
    {
        return Some("is in or holds the open project's folder");
    }
    let Ok(clients) = super::client_folders(state) else {
        return Some("cannot be told apart from the open clients' folders");
    };
    let mut clients = clients.iter().filter_map(|c| std::fs::canonicalize(c).ok());
    clients
        .any(|c| real.starts_with(c))
        .then_some("is in an open client's folder")
}

/// What the top of `real` holds that refuses it: key material (a key folder, never named) or an old client.
fn top_refusal(folder: &Path, real: &Path) -> Option<String> {
    for entry in std::fs::read_dir(real).ok()?.flatten() {
        let file = entry.file_type().is_ok_and(|t| t.is_file());
        if file && key_material(&entry.path()).is_some() {
            return Some(KEY_FOLDER.to_owned());
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if file && (name == "data.sah" || name == "data.saf") {
            return Some(format!(
                "{} holds an old client's {name}: the studio never writes into a client's folder.",
                folder.display()
            ));
        }
    }
    None
}

/// Why the folder `folder` is not an old server's `Data` folder, or `None`: a key folder, a drive's top, one of the
/// studio's own ([`studio_folder`]), one with none of the old server's marks, or one holding key material or a client
/// at its top. Run at Choose, at a drop and at every use. Key folders are never named.
pub(crate) fn refused_folder(state: &AppState, folder: &Path) -> Option<String> {
    if is_key_file(folder) {
        return Some(KEY_FOLDER.to_owned());
    }
    let named = |what: &str| {
        Some(format!(
            "{} {what}: the Server root takes only an old Shaiya server's Data folder.",
            folder.display()
        ))
    };
    if folder.parent().is_none() {
        return named("is a drive's top");
    }
    let real = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    // A link to a key folder: refused by the name Windows opens, before anything in it is looked at.
    if is_key_file(&real) {
        return Some(KEY_FOLDER.to_owned());
    }
    if real.parent().is_none() {
        return named("is a drive's top");
    }
    if let Some(what) = studio_folder(state, &real) {
        return named(what);
    }
    if !has_marks(&real) {
        return named(
            "holds none of the old server's Map.ini, NpcQuest.SData or Map\\*.svmap: it is not its Data folder",
        );
    }
    top_refusal(folder, &real)
}

/// [`refused_folder`], then a client or a place anywhere below the folder, or more files than an old server holds
/// At Choose and at a drop.
pub(crate) fn refused_link(state: &AppState, folder: &Path) -> Option<String> {
    refused_folder(state, folder).or_else(|| {
        let real = std::fs::canonicalize(folder).ok()?;
        walk(&real).err().map(|e| e.message)
    })
}

/// The `Data` folder linked to the client open as `id`, as Windows names it; refused when none is linked, it is gone,
/// or it is not an old server's.
pub(crate) fn linked(state: &AppState, id: u64) -> CommandResult<PathBuf> {
    let folder = super::setup::setup_of(state, id)?.server.ok_or_else(|| {
        refuse("No server folder is linked to this client: choose the old server's Data folder under the Server root")
    })?;
    if let Some(gone) = folder.gone {
        return Err(CommandError::new("not_found", gone));
    }
    if let Some(why) = refused_folder(state, &folder.path) {
        return Err(refuse(format!(
            "{why} Its files are not listed: unlink it, or choose the old server's Data folder."
        )));
    }
    std::fs::canonicalize(&folder.path).map_err(|e| io(&folder.path, e))
}

/// How the file `path` (a path in the folder) opens.
pub(crate) fn opens(path: &str) -> Opens {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let extension = name
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    // As `sdata::file::open` knows a table, by its name alone.
    let table = kind_of(name, &[]).is_some();
    match extension.as_str() {
        "svmap" => Opens::Map,
        "sdata" if table => Opens::Table,
        e if TEXT.contains(&e) => Opens::Text,
        _ => Opens::Hex,
    }
}

/// The files and folders of the server's folder linked to the client open as `id`, by path ([`walk`]).
pub(crate) fn files(state: &AppState, id: u64) -> CommandResult<ServerFiles> {
    walk(&linked(state, id)?)
}

/// Whether the file `lower` (a name, folded to lower case) is one a save of the studio's leaves when it does not finish:
/// The text editor's `.studio-save-<n>.tmp`, or a `<file>.partial` beside its file (sounds, textures, tables) (in
/// `names`).
fn leftover(lower: &str, names: &HashSet<String>) -> bool {
    let (start, end) = text::SAVING;
    (lower.starts_with(start) && lower.ends_with(end))
        || lower
            .strip_suffix(".partial")
            .is_some_and(|file| names.contains(file))
}

/// The files and folders of the folder `root` (as Windows names it), by path. Left out: links (they can lead out of
/// it), names that are not text, key files and key folders (a `Keys` folder, or one holding key material: nothing in it
/// is listed). Refused: a key folder at its top, a client or a place below it, more than [`MAX_ENTRIES`].
fn walk(root: &Path) -> CommandResult<ServerFiles> {
    let (mut folders, mut files, mut leftovers) = (Vec::new(), Vec::new(), Vec::new());
    let mut unread = Vec::new();
    let mut todo = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, at)) = todo.pop() {
        let entries: Vec<_> =
            match std::fs::read_dir(&dir).and_then(|d| d.collect::<Result<_, _>>()) {
                Ok(entries) => entries,
                Err(e) if at.is_empty() => return Err(io(&dir, e)),
                Err(e) => {
                    folders.retain(|f| f != &at);
                    unread.push(format!("{at} ({e})"));
                    continue;
                }
            };
        let file = |e: &std::fs::DirEntry| e.file_type().is_ok_and(|t| t.is_file());
        if entries
            .iter()
            .any(|e| file(e) && key_material(&e.path()).is_some())
        {
            if at.is_empty() {
                return Err(refuse(KEY_FOLDER));
            }
            folders.retain(|f| f != &at);
            continue;
        }
        let lower = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().to_lowercase();
        let names: HashSet<String> = entries.iter().filter(|e| file(e)).map(lower).collect();
        for entry in &entries {
            let (Ok(name), Ok(meta)) = (
                entry.file_name().into_string(),
                entry.path().symlink_metadata(),
            ) else {
                continue;
            };
            if is_key_file(&entry.path()) {
                continue;
            }
            let path = if at.is_empty() {
                name
            } else {
                format!("{at}\\{name}")
            };
            let low = lower(entry);
            if meta.is_file()
                && (low == "data.sah" || low == "data.saf" || low == places::PLACE_FILE)
            {
                return Err(refuse(format!(
                    "{} holds an old client or a client's place below it ({path}): the studio never writes into either.",
                    shown(root)
                )));
            }
            if meta.is_dir() {
                folders.push(path.clone());
                todo.push((entry.path(), path));
            } else if meta.is_file() {
                if leftover(&low, &names) {
                    leftovers.push(path.clone());
                }
                let opens = opens(&path);
                files.push(ServerFile {
                    path,
                    size: meta.len(),
                    opens,
                });
            }
            if folders.len() + files.len() > MAX_ENTRIES {
                return Err(refuse(format!(
                    "{} holds more than {MAX_ENTRIES} files and folders: an old server's Data folder holds a few \
                     hundred. Choose its Data folder.",
                    shown(root)
                )));
            }
        }
    }
    folders.sort_by_key(|f: &String| f.to_lowercase());
    files.sort_by_key(|f| f.path.to_lowercase());
    leftovers.sort_by_key(|f: &String| f.to_lowercase());
    Ok(ServerFiles {
        folder: shown(root),
        folders,
        files,
        leftovers,
        unread,
    })
}

/// The file `path` (a full path) of the server's folder linked to the client open as `id`: that folder, the file as
/// Windows names it, and its path in the folder. Refused unless it is a file in that folder, never key material.
pub(crate) fn file_of(
    state: &AppState,
    id: u64,
    path: &str,
) -> CommandResult<(PathBuf, PathBuf, String)> {
    let root = linked(state, id)?;
    let outside = || {
        refuse(format!(
            "{path} is not a file of the server's Data folder linked to this client: nothing above or beside that \
             folder is opened"
        ))
    };
    // The page puts a file's name (parts split by `\`) after the folder's path.
    let native = if cfg!(windows) {
        path.to_owned()
    } else {
        path.replace('\\', "/")
    };
    let given = Path::new(&native);
    if !given.is_absolute() {
        return Err(outside());
    }
    // A key's refusal names no path.
    if is_key_file(given) {
        return Err(refuse(KEY_FILE));
    }
    // By its words first (`..` taken out, any letter case): a path above or beside the folder is never looked at.
    // Off Windows `..` is not taken out by words alone, as it may follow a link: it is refused.
    let up = given
        .components()
        .any(|c| c == std::path::Component::ParentDir);
    let words = |p: &Path| shown(p).to_lowercase();
    let inside = (cfg!(windows) || !up)
        && std::path::absolute(given)
            .is_ok_and(|p| Path::new(&words(&p)).starts_with(words(&root)));
    if !inside {
        return Err(outside());
    }
    let file = std::fs::canonicalize(given)
        .map_err(|e| CommandError::new("not_found", format!("{path}: {e}")))?;
    let name = file.strip_prefix(&root).map_err(|_| outside())?;
    let meta = file.symlink_metadata().map_err(|e| io(&file, e))?;
    if !meta.is_file() || name.as_os_str().is_empty() {
        return Err(outside());
    }
    // Nor a file in a key folder, at any depth below the Data folder (the listing leaves those out).
    let key_folder = |dir: &Path| {
        std::fs::read_dir(dir).is_ok_and(|mut d| {
            d.any(|e| {
                e.is_ok_and(|e| {
                    e.file_type().is_ok_and(|t| t.is_file()) && key_material(&e.path()).is_some()
                })
            })
        })
    };
    let folders = file.ancestors().skip(1).take_while(|a| *a != root);
    if is_key_file(&file) || folders.into_iter().any(key_folder) {
        return Err(refuse(KEY_FILE));
    }
    let name = studio_formats::disk::client_name(name);
    Ok((root, file, name))
}

/// The server's file `path` as the text editor reads it: its path in the folder, and its bytes.
pub(super) fn text_bytes(
    state: &AppState,
    id: u64,
    path: &str,
) -> CommandResult<(String, Vec<u8>)> {
    let (_, file, name) = file_of(state, id, path)?;
    if opens(&name) != Opens::Text {
        return Err(refuse(format!(
            "{name} does not open as text: the hex view shows it (up to 16 MiB)"
        )));
    }
    let size = file.metadata().map_err(|e| io(&file, e))?.len();
    text::too_large(&name, size, "the text editor")?;
    Ok((name, std::fs::read(&file).map_err(|e| io(&file, e))?))
}

/// Refuses a save into a server's folder on a PC set as running the live game, or whose preferences cannot be read.
fn refuse_live(state: &AppState) -> CommandResult<()> {
    let prefs = crate::prefs::of(state).map_err(|e| {
        refuse(format!(
            "This PC's preferences cannot be read ({}), so it is taken to run the live game. Nothing was saved.",
            e.message
        ))
    })?;
    match prefs.live_game_pc {
        true => Err(refuse(LIVE_GAME)),
        false => Ok(()),
    }
}

/// Keeps `old`, what the server's file `name` held, in the place `work`: `kept\<stamp>\server\<name>`, under a name no
/// earlier save there took.
fn keep(work: &Path, stamp: &str, name: &str, old: &[u8]) -> CommandResult<PathBuf> {
    let at = name
        .split('\\')
        .fold(work.join(text::KEPT).join(stamp).join("server"), |p, n| {
            p.join(n)
        });
    let folder = at.parent().unwrap_or(work);
    std::fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
    let kept = text::kept_path(folder, &crate::file_io::name_of(&at));
    write_atomically(&kept, old)?;
    Ok(kept)
}

/// Saves `text`, typed over the server's file `path` as the text editor `shown` it, in place once the old one is kept in
/// the client's place (`stamp`, the local date and time, names where).
pub(super) fn save_text(
    state: &AppState,
    id: u64,
    path: &str,
    shown: &Shown,
    text: &str,
    stamp: &str,
) -> CommandResult<TextSaved> {
    text::check_stamp(stamp)?;
    let archive = state.archive(id)?;
    let (root, file, name) = file_of(state, id, path)?;
    if opens(&name) != Opens::Text {
        return Err(refuse(format!(
            "{name} does not open as text: nothing was saved"
        )));
    }
    refuse_live(state)?;
    let work = work_of(state, &archive)?;
    let _folder = match FolderLock::take_for(
        &root,
        "a save of a file in the old server's Data folder",
    )? {
        Ok(lock) => lock,
        Err(by) => {
            return Err(CommandError::new(
                "conflict",
                format!(
                    "The server's Data folder is being written by {by} right now. Nothing was saved: save again when \
                     it is done."
                ),
            ));
        }
    };
    let old = std::fs::read(&file).map_err(|e| io(&file, e))?;
    text::unchanged(&name, &old, &shown.sha256)?;
    let bytes = text::encoded_as_read(&name, &old, text::page_of(state, &archive), shown, text)?;
    let sha256 = hex::encode(sha256(&bytes));
    if bytes == old {
        let message = format!("{name} is as it was: nothing to save.");
        return Ok(TextSaved {
            sha256,
            message,
            changes: None,
        });
    }
    let kept = keep(&work, stamp, &name, &old)?;
    text::write_in_place(file.parent().unwrap_or(&root), &file, &bytes)?;
    Ok(TextSaved {
        sha256,
        message: format!(
            "{name} is saved in the old server's Data folder. {AT_START} The file as it was is kept in {}.",
            kept.display()
        ),
        changes: None,
    })
}

/// The server's table or map `path`, to open as a table file: its full path. Its saves follow the same rules as any
/// file in a linked server folder's do ([`may_save`], [`back_up`]).
pub(crate) fn table(state: &AppState, id: u64, path: &str) -> CommandResult<String> {
    let (_, file, name) = file_of(state, id, path)?;
    if !matches!(opens(&name), Opens::Map | Opens::Table) {
        return Err(refuse(format!(
            "{name} is not a table or a map of the server"
        )));
    }
    Ok(shown(&file))
}

/// `path` as Windows names it; one not there yet (a copy's), by the nearest folder above it that is.
fn real(path: &Path) -> Option<PathBuf> {
    path.ancestors().find_map(|above| {
        let rest = path.strip_prefix(above).ok()?;
        let real = std::fs::canonicalize(above).ok()?;
        Some(if rest.as_os_str().is_empty() {
            real
        } else {
            real.join(rest)
        })
    })
}

/// The work folder of the client whose linked server folder holds `path`, any client's place, open or not, that folder
/// as Windows names it, and `path`'s place in it; `None` for a path in none (by where it lies, not by how it was
/// opened).
fn linked_at(state: &AppState, path: &Path) -> Option<(PathBuf, PathBuf, String)> {
    let at = real(path)?;
    let profile = places::profile(state).ok()?;
    let found = std::fs::read_dir(places::root(profile)).ok()?.flatten();
    found.into_iter().find_map(|place| {
        let work = places::folder(profile, place.file_name().to_str()?);
        let root = std::fs::canonicalize(super::setup::read(&work).ok()?.server?).ok()?;
        let name = studio_formats::disk::client_name(at.strip_prefix(&root).ok()?);
        Some((work, root, name))
    })
}

/// Whether `path` lies in an old server's Data folder linked to a client: an `.SData` there opens through the built-in
/// layout, also beside a layouts folder.
pub(crate) fn holds(state: &AppState, path: &Path) -> bool {
    linked_at(state, path).is_some()
}

/// The linked old server's Data folder that holds `path`, as Windows names it; its maps are
/// named from its own files ([`super::map_names`]).
pub(crate) fn data_of(state: &AppState, path: &Path) -> Option<PathBuf> {
    linked_at(state, path).map(|(_, data, _)| data)
}

/// A save, a copy or a write of `path`, before anything is written: `true` when it lies in an old server's Data folder
/// linked to a client, which is refused on a PC that runs the live game.
pub(crate) fn may_save(state: &AppState, path: &Path) -> CommandResult<bool> {
    match linked_at(state, path) {
        Some(_) => refuse_live(state).map(|()| true),
        None => Ok(false),
    }
}

/// Keeps `bytes`, what the table file `path` held when it was opened, when it lies in an old server's Data folder: in
/// its client's place, not beside it. `None` for any other file.
pub(crate) fn back_up(
    state: &AppState,
    path: &Path,
    bytes: &[u8],
) -> Option<CommandResult<PathBuf>> {
    let (work, _, name) = linked_at(state, path)?;
    let stamp = crate::server_maps::time_text(std::time::SystemTime::now());
    Some(keep(&work, &stamp, &name, bytes))
}

/// What [`back_up`] kept of the file `path`, and the text editor's saves of it.
pub(crate) fn backups(state: &AppState, path: &Path) -> Vec<PathBuf> {
    let Some((work, _, name)) = linked_at(state, path) else {
        return Vec::new();
    };
    let Ok(stamps) = std::fs::read_dir(work.join(text::KEPT)) else {
        return Vec::new();
    };
    let first = |stamp: PathBuf| {
        name.split('\\')
            .fold(stamp.join("server"), |p, n| p.join(n))
    };
    stamps
        .flatten()
        .flat_map(|stamp| {
            let first = first(stamp.path());
            let file = crate::file_io::name_of(&first);
            // As `text::kept_path` names them.
            let more = (2..).map({
                let first = first.clone();
                move |k: u32| first.with_file_name(format!("{file}.{k}"))
            });
            std::iter::once(first)
                .chain(more)
                .take_while(|p| p.is_file())
        })
        .collect()
}
