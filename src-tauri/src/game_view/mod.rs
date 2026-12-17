//! The game view: the game's own Direct3D 11 picture of the open map, drawn by
//! the view tool (`native_world_view`) and shown under the page by `studio-view`'s compositor.
//!
//! - [`protocol`]: the view protocol, version 1. [`service`]: the tool's process, requests, frames and events.
//! - The map page names a world file ([`GameFile`]): its own client is the source and its `world\<n>.wld` the map
//!   ([`file_source`], [`file_args`]).
//! - A save of a client first stops a tool that holds it ([`save_client`]), and no start opens that client until the
//!   save is done.
//! - A client whose names all start with `data\` (Episode 8's) is shown through a stand-in pair without it, or from its
//!   `Data` folder ([`data_root`]).
//! - [`CompositorSink`]: the compositor on its own thread, as [`service::FrameSink`].
//! - The game view draws the old-client page's edits as Save would stage them ([`edits`]).

pub mod actor_source;
#[cfg(test)]
mod actor_source_tests;
pub mod actors;
#[cfg(test)]
mod actors_tests;
pub mod data_root;
#[cfg(test)]
mod data_root_tests;
pub mod edits;
#[cfg(test)]
mod edits_tests;
#[cfg(test)]
mod file_more_tests;
#[cfg(test)]
mod file_tests;
pub mod protocol;
pub mod service;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use serde::{Deserialize, Serialize};
use studio_view::{Compositor, Rect, ViewError};

use crate::commands::archive::canonical;
use crate::error::{CommandError, CommandResult};
use crate::legacy::save::SaveOutcome;
use crate::state::AppState;
use protocol::{Hello, Keys, OpenArgs};
use service::{FrameSink, Service};

/// What the page and Settings are told about the view tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameViewInfo {
    /// The tool's build name (`public` for the one that ships); `None` when no tool answers.
    pub build: Option<String>,
    /// `0x<16 hex>`: the adapter the running tool draws on.
    pub luid: Option<String>,
    pub adapter: Option<String>,
    pub warp: Option<bool>,
    /// Shown as the plain path: `.resource_dir` gives `\\?\` paths on Windows.
    #[serde(serialize_with = "serialize_plain")]
    pub tool_path: PathBuf,
    /// A tool is bundled with the studio ([`bundled`]): Settings names none otherwise.
    pub bundled: bool,
    /// The running tool draws the page's edits (its hello says `world`).
    pub draws_edits: bool,
    /// The running tool draws monsters and NPCs (its hello says `actors`).
    pub draws_actors: bool,
    /// Why the start shows the map as saved, without the page's edits.
    pub edits_refused: Option<String>,
}

/// `path` as a person writes it: without the verbatim `\\?\` prefix (`\\?\UNC\` becomes `\\`). For showing only.
pub fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[allow(clippy::ptr_arg)] // serde passes the field's own type
fn serialize_plain<S: serde::Serializer>(path: &PathBuf, s: S) -> Result<S::Ok, S::Error> {
    plain_path(path).serialize(s)
}

impl GameViewInfo {
    pub fn running(hello: Hello, tool_path: PathBuf, bundled: bool) -> Self {
        Self {
            draws_edits: hello.world,
            draws_actors: hello.actors,
            build: Some(hello.build),
            luid: Some(hello.luid),
            adapter: Some(hello.adapter),
            warp: Some(hello.warp),
            tool_path,
            bundled,
            edits_refused: None,
        }
    }
}

/// Whether `path` names a client's data.sah or data.saf (any case).
fn is_pair(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sah") || e.eq_ignore_ascii_case("saf"))
}

/// The view tool: the one Settings names (`prefs.view_tool`), else the one bundled in `resources`.
pub fn tool_path(view_tool: Option<PathBuf>, resources: &Path) -> PathBuf {
    view_tool.unwrap_or_else(|| resources.join("view-tool").join("native_world_view.exe"))
}

/// Whether the studio has a view tool bundled in `resources`: a studio delivered without `view-tool\` has none.
pub fn bundled(resources: &Path) -> bool {
    tool_path(None, resources).is_file()
}

/// Why the view tool does not find map `map` held as `name` under a folder `data` that holds not every file.
fn under_data(map: u16, name: &str) -> String {
    format!(
        "The game view cannot show map {map} of this client: it holds the map as {name}, under its folder data, and the \
         view tool reads world\\{map}.wld only."
    )
}

/// A world file of an open archive, as the old-client map page names it to the game view: never a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFile {
    pub archive_id: u64,
    pub entry: usize,
}

/// What the view tool draws for the world file `file` of the old-client map page: the source, and
/// map n. The tool reads map n from `world\<n>.wld` (`WorldMapPath`) in a client's data.sah and data.saf,
/// or in its data folder as loose files, so the source is the file's own client: the archive's path, its data.sah or
/// an extracted client's data folder. The entry must be the file the tool reads there: named exactly so under the
/// index's root and the later of two of that name. Refused in words otherwise. A name under
/// `data\` is read without it when every file is (a data.sah's, through a stand-in pair, [`data_root`]), or from an
/// extracted client's `Data` folder, which is then the source.
pub fn file_source(state: &AppState, file: GameFile) -> CommandResult<(PathBuf, u16)> {
    // A save lets go of the client while it writes it (legacy/save.rs `let_go`): its own words, not "not open".
    if crate::legacy::save::is_running(state, file.archive_id) {
        return Err(CommandError::new("conflict", BEING_SAVED));
    }
    let open = state.archive(file.archive_id)?;
    let pack = &open.pack;
    let client = pack.client();
    if file.entry >= pack.entries().len() {
        let entry = file.entry;
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let name = pack.display_name(file.entry);
    let refused = |words: String| Err(CommandError::new("unsupported", words));
    let data = (name.get(..5)).is_some_and(|head| head.eq_ignore_ascii_case(r"data\"));
    let read = data && (client.is_folder() || data_root::data_folder(client.index()).is_some());
    let Some(map) = map_of(&name[if read { 5 } else { 0 }..]) else {
        return match data.then(|| map_of(&name[5..])).flatten() {
            Some(map) => refused(under_data(map, &name)),
            None => refused(format!(
                "The game reads a map only as world\\<number>.wld, numbered 0 to 65535 as the game writes it: this \
                 file is {name}."
            )),
        };
    };
    if pack.is_shadowed(file.entry) {
        return refused(format!(
            "This is an earlier copy of {name}, which the game does not read: it reads the later one in this client."
        ));
    }
    if let Some(why) = unread(client, file.entry) {
        return refused(format!(
            "The game does not read this file as map {map}. {why}."
        ));
    }
    // The client the studio pinned when it opened it, so a link re-pointed since cannot give the tool another.
    let source = plain_path(&open.canonical);
    let source = if read && client.is_folder() {
        source.join(&name[..4])
    } else {
        source
    };
    Ok((source, map))
}

/// Why the game reads another file than entry `entry` of the pair `client` by its name, or none: its 32-bit
/// NameHash taken by a later file of its folder, its folder listed again, or a
/// name it skips, as the client tree marks them. An extracted client's loose files are read by their path
/// (`root / name`), so none there.
fn unread(client: &studio_formats::archive::client::OpenedClient, entry: usize) -> Option<String> {
    if client.is_folder() {
        return None;
    }
    let mut flags = Vec::new();
    crate::legacy::check::names(client.index(), client.saf_len(), &mut flags);
    flags
        .into_iter()
        .find(|(_, i, _)| *i == entry)
        .map(|(_, _, why)| why)
}

/// What `game_view_file` answers the old-client page: the file's map, and what the page says beside the game's picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub map: u16,
    /// Beside a tool that draws the client as saved.
    pub note: Option<String>,
    /// Beside a tool that draws the page's edits: the change list's other changes, which it does not.
    pub drawn: Option<String>,
}

/// [`FileView`] of the world file `file`, or why the game draws none of it.
pub fn file_view(state: &AppState, file: GameFile) -> CommandResult<FileView> {
    let (_, map) = file_source(state, file)?;
    Ok(FileView {
        map,
        note: staged_note(state, file, map)?,
        drawn: drawn_note(state, file)?,
    })
}

/// A tool that draws the page's edits draws this file as Save would stage it, the change list's copy
/// included, but every other file as the client holds it: what the page says while the list holds other changes.
fn drawn_note(state: &AppState, file: GameFile) -> CommandResult<Option<String>> {
    use crate::legacy::changes::{Change, read, work_of};
    let open = state.archive(file.archive_id)?;
    let changes = read(&work_of(state, &open)?)?.changes;
    let own =
        |change: &Change| matches!(change, Change::Replace { entry, .. } if *entry == file.entry);
    let others = changes.iter().filter(|s| !own(&s.change)).count();
    let name = open.pack.display_name(file.entry);
    Ok((others > 0).then(|| {
        format!(
            "The game draws your edits to {name}: the {others} other change(s) in the change list show in the game \
             once the client is saved."
        )
    }))
}

/// The game draws the client as it holds it, the studio the change list's copy of a
/// file it holds one of (`AppState::staged_replacement`): what the page says beside the game's picture while the list
/// holds the map's own copy, or any other change (one the game may read for the map). None for an empty list.
fn staged_note(state: &AppState, file: GameFile, map: u16) -> CommandResult<Option<String>> {
    let open = state.archive(file.archive_id)?;
    if state
        .staged_replacement(file.archive_id, file.entry)
        .is_some()
    {
        let name = open.pack.display_name(file.entry);
        return Ok(Some(format!(
            "The game draws map {map} as the client holds it: the change list's copy of {name}, which the studio draws, \
             shows in the game once the client is saved."
        )));
    }
    let work = crate::legacy::changes::work_of(state, &open)?;
    let changes = crate::legacy::changes::read(&work)?.changes.len();
    Ok((changes > 0).then(|| {
        format!(
            "The game draws this client as it holds it: the {changes} change(s) in its change list show in the game \
             once the client is saved."
        )
    }))
}

/// A start's `open` for the world file `file` ([`file_source`]): at the studio
/// camera's place `at` (its look point's x and z, in the game's coordinates), so the tool settles there. `map` is
/// the page's, which must be the file's.
pub fn file_args(
    state: &AppState,
    file: GameFile,
    map: u16,
    at: [f32; 2],
    revision: u64,
) -> CommandResult<OpenArgs> {
    let (source, found) = file_source(state, file)?;
    if found != map {
        return Err(CommandError::new(
            "invalid_input",
            format!("The page asked for map {map}, but the file is map {found}."),
        ));
    }
    Ok(OpenArgs {
        source,
        keys: Keys::default(),
        map,
        x: at[0],
        z: at[1],
        revision,
        world: None,
        stand_in: None,
    })
}

/// n when `name` is `world\<n>.wld` (any case), n as `WorldMapPath` writes its `uint16_t` (`%d`): no sign, no leading
/// zero.
fn map_of(name: &str) -> Option<u16> {
    let head = name.get(..6)?;
    let rest = name.get(6..)?;
    let (digits, tail) = rest.split_at_checked(rest.len().checked_sub(4)?)?;
    let map: u16 = digits.parse().ok()?;
    let exact = map.to_string() == digits;
    (head.eq_ignore_ascii_case(r"world\") && tail.eq_ignore_ascii_case(".wld") && exact)
        .then_some(map)
}

/// What a start says while the old client it would open is being saved.
pub const BEING_SAVED: &str =
    "The client is being saved right now: press Start again once it is saved.";

/// The page's words for a picture the tool did not write at `path`, `words` its refusal: the
/// OS's own reason, found by opening `path` for writing as the tool does (WIC's
/// `InitializeFromFilename` with `GENERIC_WRITE`) without changing what is there: a file there is opened as it is, a new
/// one is made and taken away again. When that opens, the tool's step without its "could not be saved", which the page
/// says once.
pub fn not_saved_why(path: &Path, words: &str) -> String {
    probe(path, words, |made| std::fs::remove_file(made))
}

/// [`not_saved_why`], with `remove` taking away the file the probe made.
fn probe(path: &Path, words: &str, remove: impl FnOnce(&Path) -> std::io::Result<()>) -> String {
    let mut write = std::fs::OpenOptions::new();
    write.write(true);
    let opened = if path.exists() {
        write.open(path).map(|_| None)
    } else {
        // Made by the probe, so the only file it may delete; one it cannot is named.
        write.create_new(true).open(path).map(|made| {
            drop(made);
            remove(path).err()
        })
    };
    let step = words
        .strip_prefix("the picture could not be saved: ")
        .unwrap_or(words);
    match opened {
        Err(e) => e.to_string(),
        Ok(Some(kept)) => format!(
            "{step}. The empty file the studio made at that path to find out why could not be deleted ({kept}): \
             delete it"
        ),
        Ok(None) => step.to_owned(),
    }
}

/// What the page and a save say when a save of an old client stopped the view tool that held it.
pub const CLOSED_TO_SAVE: &str =
    "The game view was closed to save the client; press Start again to show it.";

/// Whether a view tool showing `source` holds the old client at `client`, its data.sah or an extracted
/// client's data folder: a `.sah` or `.saf` source opens both files of its pair for as long as the map
/// is shown; a folder source, the client's or its `Data` folder, reads its loose files, each opened for a read, so
/// while it opens a map (up to 30 s) one may be held.
fn holds(source: &Path, client: &Path) -> bool {
    let index = |path: &Path| canonical(&path.with_extension("sah"));
    match (is_pair(source), is_pair(client)) {
        (true, true) => index(source) == index(client),
        (false, false) => canonical(source).starts_with(canonical(client)),
        _ => false,
    }
}

/// Saves the change list of the old client `id` into it ([`crate::legacy::save::save_with`]), with the view tool beside
/// it: the tool holds a client's data.sah and data.saf shared for reading only, so
/// the save's write would fail. From its first check to its end the client is marked as being saved, so no start opens
/// it; just before the write, after every check that refuses a save, a tool that
/// holds it is stopped with [`CLOSED_TO_SAVE`] as its reason, and the save's words then end with it.
pub fn save_client(
    state: &AppState,
    service: &Service,
    id: u64,
    seen: &str,
    at: &str,
) -> CommandResult<SaveOutcome> {
    // No client open as `id`: save_with refuses the save before anything is read.
    let saving = state
        .archive(id)
        .ok()
        .map(|open| service.saving(open.pack.path()));
    let closed = Cell::new(false);
    let stop = |sah: &Path| {
        closed.set(service.stop_showing(|source| holds(source, sah), CLOSED_TO_SAVE));
    };
    let mut saved = crate::legacy::save::save_with(state, id, seen, at, &stop)?;
    drop(saving);
    if closed.get() {
        saved.message = format!("{} {CLOSED_TO_SAVE}", saved.message);
    }
    Ok(saved)
}

type Job = Box<dyn FnOnce(&mut Option<Compositor>) + Send>;

/// The compositor on its own thread (it is neither `Send` nor `Sync`), made on the tool's adapter when told it
/// ([`FrameSink::adapter`]). Dropping the sink ends the thread and waits for it: the compositor, and the picture with
/// it, are gone before the drop returns, so the window can take the next tool's at once.
pub struct CompositorSink {
    hwnd: isize,
    jobs: Option<mpsc::Sender<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CompositorSink {
    /// For the studio window `hwnd`; nothing is made until the adapter is told.
    pub fn new(hwnd: isize) -> Self {
        let (jobs, todo) = mpsc::channel::<Job>();
        let thread = std::thread::spawn(move || {
            let mut view = None;
            for job in todo {
                job(&mut view);
            }
        });
        Self {
            hwnd,
            jobs: Some(jobs),
            thread: Some(thread),
        }
    }

    /// Runs `work` on the compositor's thread and waits for it.
    fn run(
        &self,
        work: impl FnOnce(&mut Option<Compositor>) -> Result<(), ViewError> + Send + 'static,
    ) -> Result<(), ViewError> {
        let gone = || ViewError::Windows("the game view's picture thread ended".to_owned());
        let (to, done) = mpsc::channel();
        let job: Job = Box::new(move |view| {
            let _ = to.send(work(view));
        });
        let jobs = self.jobs.as_ref().ok_or_else(gone)?;
        jobs.send(job).map_err(|_| gone())?;
        done.recv().map_err(|_| gone())?
    }

    fn call(
        &self,
        work: impl FnOnce(&mut Compositor) -> Result<(), ViewError> + Send + 'static,
    ) -> Result<(), ViewError> {
        self.run(move |view| view.as_mut().ok_or(ViewError::NotOpen).and_then(work))
    }
}

impl Drop for CompositorSink {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl FrameSink for CompositorSink {
    fn show(&mut self, slot: u8) -> Result<(), ViewError> {
        self.call(move |view| view.show(slot))
    }
    fn skip(&mut self, slot: u8) -> Result<(), ViewError> {
        self.call(move |view| view.skip(slot))
    }
    fn open(&mut self, child: isize, handles: [u64; 2], w: u32, h: u32) -> Result<(), ViewError> {
        self.call(move |view| view.open_frames(child, handles, w, h))
    }
    fn place(&mut self, r: Rect) -> Result<(), ViewError> {
        self.call(move |view| view.place(r))
    }
    fn adapter(&mut self, luid: u64) -> Result<(), ViewError> {
        let hwnd = self.hwnd;
        self.run(move |view| {
            *view = Some(Compositor::new(hwnd, luid)?);
            Ok(())
        })
    }
}
