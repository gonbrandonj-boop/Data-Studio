//! Extracting an old client's files, and opening a folder of them, without a project.
//!
//! An extraction writes the client's files, all of them or the selected files and folders with all they hold, into a new
//! `<chosen>\Extracted at <date time>\Data`: never into the client's folder, never over a file, each file whole (a
//! Cancel stops between files). The earlier copy of a path held twice is left out, and named. "Decrypt SData"
//! (off by default) writes an enveloped SData decrypted, and a plain one as it is.
//!
//! A folder of extracted files opens in the client view a data.sah gets, the folder its source: its edits wait for Save in its place's change list, and the old files
//! a save replaces or removes are kept in the place's work folder ([`super::extracted`]).

use std::collections::{BTreeSet, HashSet};
use std::io::ErrorKind;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::archive::extract::{ExtractOptions, ExtractReport};
use studio_formats::archive::folder::FolderListing;
use studio_formats::file_name::{basename, decode_ansi, folder_of};
use studio_formats::sah::{Sah, name_text};
use tauri::{AppHandle, State};

use super::folder_facts;
use super::places::{self, Place, PlaceKind};
use super::tree::{self, FolderNode};
use crate::commands::archive::{self, ArchiveView};
use crate::error::{CommandError, CommandResult};
use crate::project::now_ms;
use crate::state::{AppState, OpenArchive};

/// What the refusals call the chosen folder.
const WHAT: &str = "The extraction folder";

/// An extraction ready to start.
pub(crate) struct Plan {
    /// The entries, in the index's order.
    pub indices: Vec<usize>,
    /// `<chosen>\Extracted at <date time>\Data`, in a folder made for it.
    pub data: PathBuf,
    pub options: ExtractOptions,
    /// The earlier copies of a path held twice among the entries: not written.
    pub left_out: Vec<String>,
}

/// What the page is told of an extraction that started.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extracting {
    pub job_id: u64,
    /// Where the files go.
    pub folder: PathBuf,
    /// The entries the job goes through.
    pub files: usize,
    pub left_out: Vec<String>,
}

/// Starts extracting the client `id`'s `files` and `folders` (all of it when both are empty) into a new folder in
/// `dest`; progress and the result arrive as the job's events.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn legacy_extract(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    files: Vec<usize>,
    folders: Vec<usize>,
    dest: PathBuf,
    decrypt: bool,
    at: String,
) -> CommandResult<Extracting> {
    let (opened, plan) = plan(&state, id, &files, &folders, &dest, decrypt, &at)?;
    let (folder, files, left_out) = (plan.data.clone(), plan.indices.len(), plan.left_out);
    // The folder's place keeps the client's episode and the files as written.
    let episode8 = opened.pack.client().index().version == 1;
    let client = places::client_name(opened.pack.path());
    let (profile, data) = (state.profile.clone(), plan.data.clone());
    let kept = move |_: &ExtractReport| {
        super::folder_facts::extracted_into(profile.as_deref(), &data, episode8, &client, &at)
    };
    let job_id = archive::start_extract(
        app,
        &state,
        opened,
        plan.indices,
        plan.data,
        plan.options,
        kept,
    );
    Ok(Extracting {
        job_id,
        folder,
        files,
        left_out,
    })
}

/// Opens the folder of extracted files `path` in the client view, without a project. `episode8`: the user's answer
/// when the folder asked which episode its files are of ([`super::folder_facts::episode`]).
#[tauri::command]
pub async fn legacy_open_folder(
    app: AppHandle,
    path: PathBuf,
    episode8: Option<bool>,
) -> CommandResult<ArchiveView> {
    let view =
        crate::state::on_state(&app, move |state| open_folder(state, &path, episode8)).await?;
    crate::commands::legacy_assets::index_in_background(&app, view.id);
    Ok(view)
}

/// The words an extraction adds to [`crate::commands::extract_words::extract_message`]: every file that failed and every
/// envelope that did not open, by name, and why it stopped.
pub(crate) fn named(report: &ExtractReport) -> String {
    let mut words = String::new();
    if !report.failed_names.is_empty() {
        words += &format!("; failed: {}", list(&report.failed_names));
    }
    if !report.as_stored.is_empty() {
        words += &format!(
            "; written as stored, as their envelope does not open: {}",
            list(&report.as_stored)
        );
    }
    if let Some(why) = &report.stopped {
        words += &format!("; then stopped: {why}");
    }
    words
}

/// The first fifty names, then how many more.
fn list(names: &[String]) -> String {
    const SHOWN: usize = 50;
    let shown = names[..names.len().min(SHOWN)].join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Whether `at` is a local date and time as the page sends it, `2026-12-11 14.05.33`: the folder's name holds it.
fn is_time(at: &str) -> bool {
    at.len() == 19
        && at.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b' ',
            13 | 16 => b == b'.',
            _ => b.is_ascii_digit(),
        })
}

fn refuse(why: String) -> CommandError {
    CommandError::new("invalid_input", why)
}

/// The extraction of the open client `id`'s `files` and `folders` (all of it when both are empty) into a new folder in
/// `chosen`, named by the page's local time `at`, made here. Refused before anything is written: `chosen` in this or
/// any client's folder (or a folder the studio never writes into), and a folder of that name there already.
pub(crate) fn plan(
    state: &AppState,
    id: u64,
    files: &[usize],
    folders: &[usize],
    chosen: &Path,
    decrypt: bool,
    at: &str,
) -> CommandResult<(Arc<OpenArchive>, Plan)> {
    // Key material, by name or as Windows resolves it, before anything is made or logged; the words name no path.
    crate::commands::extract_job::refuse_key_material(chosen)?;
    if !is_time(at) {
        return Err(refuse(format!(
            "{at:?} is not a date and time such as 2026-12-11 14.05.33; nothing was extracted"
        )));
    }
    let opened = state.archive(id)?;
    let pack = &opened.pack;
    let client = pack.client();
    let indices = entries(client.index(), pack.entries().len(), files, folders)?;
    // An extracted folder is never extracted into itself.
    let client_folder = match client.is_folder() {
        true => pack.path(),
        false => pack.path().parent().unwrap_or(pack.path()),
    };
    crate::project::refuse_export_into(state, chosen, WHAT)?;
    crate::project::refuse_inside_client(chosen, client_folder, WHAT)?;
    // Another client's folder, open or not, is refused as this one's is.
    if let Some(other) = super::client_at_or_above(chosen) {
        return Err(refuse(format!(
            "{WHAT} {} is in the old client's folder {}: the studio never writes into a client. Choose a folder \
             outside it.",
            chosen.display(),
            other.display()
        )));
    }
    let made = chosen.join(format!("Extracted at {at}"));
    if let Err(e) = std::fs::create_dir(&made) {
        let why = match e.kind() {
            ErrorKind::AlreadyExists => {
                "is there already: nothing was extracted. Try again in a moment.".to_owned()
            }
            _ => format!("could not be made: {e}"),
        };
        return Err(CommandError::new("io", format!("{} {why}", made.display())));
    }
    let left_out = indices
        .iter()
        .filter(|&&i| pack.is_shadowed(i))
        .map(|&i| pack.display_name(i))
        .collect();
    let options = ExtractOptions {
        overwrite: false,
        strip_root: name_text(&client.index().root.name).to_vec(),
        decrypt_sdata: decrypt,
        // Set by the job ([`crate::commands::extract_job::extract_locked`]).
        key_material: None,
    };
    // No path in the log.
    tracing::info!(
        "extracting {} files of the open client into a new folder{}",
        indices.len(),
        if decrypt { ", SData decrypted" } else { "" }
    );
    let plan = Plan {
        indices,
        data: made.join("Data"),
        options,
        left_out,
    };
    Ok((opened, plan))
}

/// The entries of `files`, and of `folders` with every folder below them, in the index's order; all of them when both
/// are empty.
pub(crate) fn entries(
    index: &Sah,
    count: usize,
    files: &[usize],
    folders: &[usize],
) -> CommandResult<Vec<usize>> {
    if files.is_empty() && folders.is_empty() {
        return Ok((0..count).collect());
    }
    if let Some(file) = files.iter().find(|&&f| f >= count) {
        return Err(CommandError::not_found(format!("entry {file}")));
    }
    let nodes = tree::nodes(index);
    let mut chosen: BTreeSet<usize> = files.iter().copied().collect();
    for &folder in folders {
        chosen.extend(subtree(&nodes, folder)?);
    }
    Ok(chosen.into_iter().collect())
}

/// The entries of folder `at` and of every folder below it: one run, as the index lists a folder's own files, then its
/// folders' (the tree lists each folder before its own).
fn subtree(nodes: &[FolderNode], at: usize) -> CommandResult<Range<usize>> {
    let node = nodes
        .get(at)
        .ok_or_else(|| CommandError::not_found(format!("folder {at}")))?;
    let below = |mut j: usize| loop {
        if j == at {
            break true;
        }
        match nodes[j].parent {
            Some(parent) => j = parent,
            None => break false,
        }
    };
    let end = (at + 1..nodes.len())
        .find(|&j| !below(j))
        .unwrap_or(nodes.len());
    let files: usize = nodes[at..end].iter().map(|n| n.files).sum();
    Ok(node.first..node.first + files)
}

/// Whether the file `lower` (a name in the folder, folded to lower case) is an old client's `data.sah` or `data.saf`:
/// a folder holding one is a client's.
fn client_file(lower: &[u8]) -> bool {
    matches!(basename(lower), b"data.sah" | b"data.saf")
}

/// Whether the file `lower` (a name in the folder, folded to lower case) is a server's: a `Map.ini` or `Map\*.svmap` in
/// any folder, an `NpcQuest.SData` at the top. A folder holding one is a server's `Data` (a client keeps its quests in
/// `NPC\` and its maps in `World\`).
fn server_file(lower: &[u8]) -> bool {
    let base = basename(lower);
    let svmap = folder_of(lower) == b"map" && base.ends_with(b".svmap");
    base == b"map.ini" || svmap || lower == b"npcquest.sdata"
}

/// Refuses a folder that holds an old client ([`client_file`] in it or below it) or a server's files ([`server_file`]):
/// opened as a folder of extracted files, a place's or a project's, its files would be written in place. Read from the folder's own `listing`, the files it leaves out included: a
/// client in a folder whose name has no Windows-1252 spelling, or with a data.saf over 4 GiB, counts too.
/// [`refuse_client_files`] keeps a folder project from writing either kind.
pub(crate) fn refuse_client_or_server(root: &Path, listing: &FolderListing) -> CommandResult<()> {
    let listed = listing.files.iter().map(|file| decode_ansi(&file.name));
    for shown in listed.chain(listing.left_out_paths.iter().cloned()) {
        let lower = shown.to_ascii_lowercase().into_bytes();
        if client_file(&lower) {
            return Err(refuse(format!(
                "{} holds an old client's data.sah or data.saf ({shown}): the studio never writes into a client's \
                 folder. Open the client with “Open a client archive…”, or pick its extracted Data folder.",
                root.display()
            )));
        }
        if server_file(&lower) {
            return Err(refuse(format!(
                "{} holds a server's file ({shown}), so it does not open as a folder of extracted files. A server's \
                 .svmap and .SData files open one at a time with “Open a table file”, and the game's own server maps \
                 under Server maps on the Worlds page of an open project.",
                root.display()
            )));
        }
    }
    Ok(())
}

/// The code of the refusal of a client's own folder; its token, when there is one, is the extracted `Data` beside it.
pub(crate) const CLIENT_FOLDER: &str = "client_folder";

/// The folder `picked` means (the user's pick): its own `Data` (any case) when it is the folder above one, as the
/// studio's "Extracted at …" is, so the paths are the game's and not one level deeper; else `picked`.
fn data_folder_of(picked: &Path) -> PathBuf {
    let named_data = picked
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("data"));
    (!named_data)
        .then(|| child_named(picked, "data"))
        .flatten()
        .unwrap_or_else(|| picked.to_path_buf())
}

/// `dir`'s folder named `name` (any case), never through a link.
fn child_named(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| {
            e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name().eq_ignore_ascii_case(name)
        })
        .map(|e| e.path())
}

/// Refuses a client's own folder (its data.sah or data.saf at the top) in words that name the extracted `Data` folders
/// in the folders beside them; the one there is, if only one, is the refusal's token, which the page offers to open.
/// A folder that cannot be read is left to the checks after, which say so.
fn refuse_client_folder(root: &Path) -> CommandResult<()> {
    let Ok(read) = std::fs::read_dir(root) else {
        return Ok(());
    };
    let entries: Vec<_> = read.flatten().collect();
    let holds = entries.iter().any(|e| {
        e.file_type().is_ok_and(|t| t.is_file())
            && client_file(e.file_name().to_ascii_lowercase().as_encoded_bytes())
    });
    if !holds {
        return Ok(());
    }
    let found: Vec<PathBuf> = entries
        .iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| child_named(&e.path(), "data"))
        .collect();
    let start = format!(
        "{} holds an old client's data.sah or data.saf: it is the client's own folder, and the studio never writes \
         into it.",
        root.display()
    );
    let message = match found.as_slice() {
        [] => format!(
            "{start} Open the client with “Open a client archive…”, or pick the Data folder of its extracted files."
        ),
        [one] => format!(
            "{start} Its extracted files are in {}: open that folder, or the client.",
            one.display()
        ),
        many => format!(
            "{start} Its extracted files are in more than one folder: {}. Pick the Data folder you mean.",
            many.iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("; ")
        ),
    };
    let mut error = CommandError::new(CLIENT_FOLDER, message);
    if let [one] = found.as_slice() {
        error.token = Some(one.display().to_string());
    }
    Err(error)
}

/// Refuses, in any folder project, a place's or not, a write, replace or removal of a file named `data.sah` or
/// `data.saf`, or of a program (`.exe`): a client's own files are never written from an extracted folder. Also a server's file ([`server_file`]) `written` (not removed): the folder would no longer open
/// ([`refuse_client_or_server`]).
pub(crate) fn refuse_client_files<'a>(
    changes: impl IntoIterator<Item = (&'a [u8], bool)>,
) -> CommandResult<()> {
    for (name, written) in changes {
        let lower = name.to_ascii_lowercase();
        if client_file(&lower) || basename(&lower).ends_with(b".exe") {
            return Err(refuse(format!(
                "{}: a client's data.sah, data.saf and programs (.exe) are never written from an extracted folder; \
                 nothing was changed.",
                decode_ansi(name)
            )));
        }
        if written && server_file(&lower) {
            return Err(refuse(format!(
                "{} is a server's file (a Map.ini, a Map\\*.svmap, or an NpcQuest.SData at the top): with it, this \
                 folder would no longer open as a folder of extracted files. Nothing was changed.",
                decode_ansi(name)
            )));
        }
    }
    Ok(())
}

/// Refuses a write into `root` once it holds a client's data.sah or data.saf at its top or in a folder a change goes
/// into: copied in since the folder opened, the open's check ([`refuse_client_or_server`]) never saw it
///. One look at each name, no listing; a client above `root` is not looked for.
pub(crate) fn refuse_gained_client<'a>(
    root: &Path,
    changes: impl IntoIterator<Item = (&'a [u8], bool)>,
) -> CommandResult<()> {
    let mut folders = BTreeSet::from([Vec::new()]);
    for (name, _) in changes {
        let parts = name.iter().enumerate().filter(|&(_, &b)| b == b'\\');
        folders.extend(parts.map(|(at, _)| name[..at].to_vec()));
    }
    for folder in folders {
        let dir = studio_formats::disk::below(root, decode_ansi(&folder));
        if let Some(index) = ["data.sah", "data.saf"]
            .into_iter()
            .find(|n| studio_formats::disk::below(&dir, n).is_file())
        {
            return Err(refuse(format!(
                "{} holds a client's {index} now: the studio never writes into a client's folder, so nothing was \
                 written. Take it out of the folder, then save again.",
                dir.display()
            )));
        }
    }
    Ok(())
}

/// The words for an extracted folder inside a client's folder: its edits change its own files.
pub(crate) fn inside_client(root: &Path) -> Option<String> {
    // A folder reached through a junction lies where Windows resolves it.
    let real = std::fs::canonicalize(root).ok();
    let client = [Some(root), real.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(Path::parent)
        .find_map(super::client_at_or_above)?;
    let name = client.file_name().map(|n| n.to_string_lossy().into_owned());
    Some(format!(
        "This folder is inside the client {}: edits change these files, not data.sah or data.saf.",
        name.unwrap_or_else(|| client.display().to_string())
    ))
}

/// [`legacy_open_folder`] on the app state: the folder of extracted files `picked` opened as the client it was
/// extracted from, or the one open there already, and kept as a place for Recent. Refused before
/// anything is kept: a folder that holds the profile, a drive, an installed client, a folder holding a client's
/// data.sah or data.saf, or a server's files, or holding an open client. One inside a client's folder opens
/// (it is the user's own copy): its header says what its edits change ([`inside_client`]). Its files are read as
/// the episode its place keeps, else as they prove, else as `episode8` (the user's answer) says; with none, refused
/// with the question. Its first open takes the listing Make patch counts from, when no extraction kept one.
pub(crate) fn open_folder(
    state: &AppState,
    picked: &Path,
    episode8: Option<bool>,
) -> CommandResult<ArchiveView> {
    let profile = places::profile(state)?;
    let root = std::path::absolute(picked).unwrap_or_else(|_| picked.to_path_buf());
    let root = data_folder_of(&root);
    refuse_client_folder(&root)?;
    let canonical = archive::canonical(&root);
    let archives = state
        .archives
        .read()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .iter()
        .map(|(id, a)| (*id, a.clone()))
        .collect::<Vec<_>>();
    let folders = archives.iter().filter(|(_, a)| a.pack.client().is_folder());
    // Two open extracted folders, one inside the other, would each save over the other's files.
    if let Some((_, other)) = folders.clone().find(|(_, a)| {
        a.canonical != canonical
            && (crate::project::depth_below(&a.canonical, &canonical).is_some()
                || crate::project::depth_below(&canonical, &a.canonical).is_some())
    }) {
        return Err(refuse(format!(
            "{} lies in or holds the extracted folder {} open here: close that folder's tab first.",
            root.display(),
            other.pack.path().display()
        )));
    }
    let open = archives.iter().find(|(_, a)| a.canonical == canonical);
    match open.cloned() {
        Some((id, opened)) if opened.pack.client().is_folder() => {
            return Ok(archive::archive_view(id, opened.pack.path(), &opened));
        }
        _ => {}
    }
    let id = places::id_of(&canonical);
    let work = places::folder(profile, &id);
    places::refuse_under(&work, &root, PlaceKind::Folder)?;
    crate::folder::check(&root, &work)?;
    let clients = super::client_folders(state)?;
    let refused = |listing: &FolderListing| {
        refuse_client_or_server(&root, listing)?;
        super::refuse_holding_client(&clients, &root)
    };
    let (listing, cut_off) =
        crate::folder::list_repaired(&root, &work, Vec::new(), &HashSet::new(), refused)?;
    let kept = folder_facts::read(&work);
    let mut facts = kept.clone();
    let episode8 = folder_facts::episode(&mut facts, &listing, episode8)?;
    let pack = ClientArchive::from_extracted(&root, &listing, u32::from(episode8))?;
    let client = pack.client();
    let place = Place {
        id,
        kind: PlaceKind::Folder,
        name: places::folder_name(&root),
        path: root.clone(),
        opened_ms: now_ms(),
        index_sha256: hex::encode(client.index_sha256()),
        saf_bytes: client.saf_len(),
    };
    let rows = archive::build_rows(&pack);
    let opened = OpenArchive {
        pack,
        rows,
        canonical,
    };
    let (archive_id, opened, newly) = archive::keep_open(state, opened)?;
    let based = facts
        .base
        .is_none()
        .then(|| first_base(&work, &mut facts, &opened.pack));
    let recorded = places::record(profile, &place).and_then(|()| match facts != kept {
        true => folder_facts::write(&work, &facts),
        false => Ok(()),
    });
    if let Err(e) = recorded {
        if newly {
            archive::forget_open(state, archive_id, &opened);
        }
        return Err(e);
    }
    tracing::info!(
        "opened the extracted folder {} ({} files) in the client view; its old files go to {}",
        place.path.display(),
        opened.pack.entries().len(),
        work.display()
    );
    let mut view = archive::archive_view(archive_id, &root, &opened);
    if let Some(facts) = view.client.as_mut() {
        facts.cut_off = cut_off;
        facts.base_taken = based;
    }
    Ok(view)
}

/// Takes the listing Make patch counts the folder `pack`'s changes from, at its first open; what the view says of
/// it once.
fn first_base(work: &Path, facts: &mut folder_facts::Facts, pack: &ClientArchive) -> String {
    let at = crate::server_maps::time_text(std::time::SystemTime::now());
    let what = format!("the files as they were when the folder first opened here, {at}");
    match folder_facts::take_base(work, facts, pack, what) {
        Ok(()) => "Make patch counts this folder's changes from its files as they are now: no listing of them was kept \
                   before (the studio keeps one when it extracts a client)."
            .to_owned(),
        Err(e) => format!(
            "Make patch has no listing of this folder's files to count its changes from ({}): one is taken when the \
             folder opens again.",
            e.message
        ),
    }
}
