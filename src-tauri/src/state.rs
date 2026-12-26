//! Application state shared by commands: the open project, open archives, and running jobs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use studio_formats::archive::ClientArchive;

use crate::error::{CommandError, CommandResult};
use crate::project::Project;

/// One row of an archive listing, precomputed at open so filtering never touches the pack.
#[derive(Debug, Clone)]
pub struct EntryRow {
    pub index: usize,
    pub name: String,
    pub name_lower: String,
    pub folder: String,
    pub extension: String,
    pub size: u64,
    pub format_id: &'static str,
    pub category: studio_formats::registry::FormatCategory,
}

/// An open table and the archive entry it came from.
pub struct TableDoc {
    pub session: studio_formats::tables::Session,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    /// Opened from (or last saved to) the archive's staged changes rather than the pack.
    pub from_staged: bool,
    /// The SHA-256 of the bytes it was opened from or last saved as: the file in a folder of extracted files, or the
    /// entry of an old client, which a stage into the client's change list checks first.
    pub on_disk: Option<[u8; 32]>,
    /// The form an old client's table was read in and the SHA-256 of the bytes it was found for, kept so its save
    /// does not read those bytes as a table again ([`crate::legacy::changes_table::kept_form`]).
    pub(crate) read_as: Option<([u8; 32], crate::legacy::route::Form)>,
    /// Why it is read-only when it is an older release's copy ([`crate::packages::older_release`]) or a server map that
    /// is not edited ([`crate::server_maps::read_only`]), or a game map in the world ([`crate::world_store::read_only`]).
    pub older: Option<String>,
    /// The file on disk it was opened from instead of an archive (`archive_id` is then 0). An old client's server map
    /// has one too, named after its entry, with its client's `archive_id`: it is never saved as a
    /// file ([`crate::legacy::client_map::refuse_file`]).
    pub file: Option<crate::commands::table_files::TableFile>,
    /// The old server's database beside an old client's table, once it was read.
    pub database: crate::legacy::db::marks::Kept,
    /// Where the page its texts are shown in came from, and whether they may be shown wrong
    /// ([`crate::legacy::route::page_of`]).
    pub(crate) page_told: crate::legacy::route::page_of::Told,
}

pub struct OpenArchive {
    pub pack: ClientArchive,
    pub rows: Vec<EntryRow>,
    /// The file it was opened from, canonical (the path as given when that fails), taken once at open: an open of the
    /// same file under another spelling finds it by this, without canonicalising every open archive's path.
    pub canonical: std::path::PathBuf,
}

#[derive(Default)]
pub struct AppState {
    pub project: RwLock<Option<Project>>,
    pub archives: RwLock<HashMap<u64, Arc<OpenArchive>>>,
    pub jobs: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    /// The process each job is running, by job id: its pid, kept only while the runner holds the process's handle
    /// ([`crate::process`]), so `job_cancel` can kill its tree ([`AppState::cancel_job`]). Shared with each
    /// [`crate::process::PipedChild`], which forgets its own pid when it is dropped.
    pub children: Arc<Mutex<HashMap<u64, u32>>>,
    /// Open tables by id.
    pub tables: Mutex<HashMap<u64, TableDoc>>,
    /// The journal of each open table of a client: its steps, kept for a studio that stops
    /// ([`crate::table_journal`]). Locked after `tables`, never before.
    pub(crate) journals: crate::table_journal::Journals,
    /// Open textures by id.
    pub textures: Mutex<HashMap<u64, crate::commands::textures::TextureDoc>>,
    /// Open sounds by id.
    pub sounds: Mutex<HashMap<u64, crate::commands::sounds::SoundDoc>>,
    /// Open model, animation and effect views by id (read-only).
    pub models: Mutex<HashMap<u64, crate::commands::models::ModelDoc>>,
    /// The item meshes being edited, one document a file ([`crate::legacy::mesh_doc`]).
    pub mesh_docs: Mutex<HashMap<u64, crate::legacy::mesh_doc::MeshDoc>>,
    /// The scenes being built: source projects of models, which belong to no client. Each has a lock of its own
    /// ([`crate::legacy::scene_doc::Slot`]); this one is held only to find, add or remove a scene, never while a
    /// scene works or a disk is waited for.
    pub scene_docs: Mutex<HashMap<u64, Arc<crate::legacy::scene_doc::Slot>>>,
    /// The pictures being painted, one document a file ([`crate::legacy::paint_doc`]).
    pub paint_docs: Mutex<HashMap<u64, crate::legacy::paint_doc::PaintDoc>>,
    /// The clips being changed, one document a file ([`crate::legacy::clip_doc`]).
    pub clip_docs: Mutex<HashMap<u64, crate::legacy::clip_doc::ClipDoc>>,
    /// The studio's own settings folder, set at startup; `None` in tests (and when `%APPDATA%` is unset). The game's maps
    /// are backed up in it ([`crate::server_maps`]).
    pub settings: Option<std::path::PathBuf>,
    /// Held while a table file is saved: one save at a time, whatever asks for it.
    pub file_save: Mutex<()>,
    /// Each open monsterEx.SData as it was opened ([`crate::legacy::monster_ex`]).
    pub monster_ex: Mutex<HashMap<u64, crate::legacy::monster_ex::First>>,
    /// The file each open table is compared with ([`crate::commands::compare`]).
    pub compared: Mutex<HashMap<u64, Arc<crate::commands::compare::Beside>>>,
    /// The names an old client's maps show, kept for its next map ([`crate::legacy::map_names::KeptNames`]).
    pub(crate) map_names: crate::legacy::map_names::KeptNames,
    /// The code page chosen for, and told by, each open old client ([`crate::legacy::route::page_of`]). Never held
    /// while a table is read.
    pub(crate) client_pages: crate::legacy::route::page_of::KeptPages,
    /// The table files on the disk whose page chosen by hand could not be kept on when the studio wrote them
    /// ([`crate::legacy::route::file_pages`]).
    pub(crate) owed_pages: crate::legacy::route::file_pages::Owed,
    /// What refers to what in each open old client, as last read ([`crate::checks::graph`]).
    pub(crate) graphs: crate::checks::graph::KeptGraphs,
    /// The forms found in the open old clients' clips, effects and meshes ([`crate::legacy::file_format`]).
    pub(crate) file_forms: crate::legacy::file_format::FileForms,
    /// What runs on each open old client, by archive id: saves or rebuilds, and how many
    /// (`crate::legacy::hold::running`).
    pub(crate) client_runs: Arc<Mutex<HashMap<u64, (&'static str, usize)>>>,
    /// `%LOCALAPPDATA%`, where this PC's sign-in keys for hubs are; set at startup, `None` in tests that set none.
    pub profile: Option<std::path::PathBuf>,
    next_id: AtomicU64,
    /// Bumped whenever any archive's staged changes move: a document opened while they moved is stale.
    change_generation: AtomicU64,
}

impl AppState {
    /// The replacement of one entry in its client's change list, if any (cheap: its bytes are shared).
    pub fn staged_replacement(&self, id: u64, entry: usize) -> Option<std::path::PathBuf> {
        crate::legacy::changes::staged_copy(self, id, entry)
    }

    pub fn change_generation(&self) -> u64 {
        self.change_generation.load(Ordering::SeqCst)
    }

    /// Called whenever staged changes move.
    pub fn bump_change_generation(&self) {
        self.change_generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Drops every archive's documents and staged changes (the project changed and its archives were closed). A table
    /// opened from a file on disk belongs to no project and stays.
    pub fn clear_documents(&self) {
        self.textures().clear();
        self.sounds().clear();
        self.models().clear();
        self.mesh_docs().clear();
        self.paint_docs().clear();
        self.clip_docs().clear();
        self.tables().retain(|_, doc| doc.file.is_some());
        self.bump_change_generation();
    }

    /// The open tables. A panic while the lock was held must not make every open table unusable, so a poisoned
    /// lock is recovered (each command leaves a document consistent or returns an error before changing it).
    pub fn tables(&self) -> std::sync::MutexGuard<'_, HashMap<u64, TableDoc>> {
        self.tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The open textures (a poisoned lock is recovered, as for tables).
    pub fn textures(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::commands::textures::TextureDoc>> {
        self.textures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The open sounds (a poisoned lock is recovered, as for tables).
    pub fn sounds(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::commands::sounds::SoundDoc>> {
        self.sounds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The open model views (a poisoned lock is recovered, as for tables).
    pub fn models(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::commands::models::ModelDoc>> {
        self.models
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The item meshes being edited (a poisoned lock is recovered, as for tables).
    pub fn mesh_docs(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::legacy::mesh_doc::MeshDoc>> {
        self.mesh_docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The scenes being built (a poisoned lock is recovered, as for tables).
    pub fn scene_docs(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, Arc<crate::legacy::scene_doc::Slot>>> {
        self.scene_docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The pictures being painted (a poisoned lock is recovered, as for tables).
    pub fn paint_docs(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::legacy::paint_doc::PaintDoc>> {
        self.paint_docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The clips being changed (a poisoned lock is recovered, as for tables).
    pub fn clip_docs(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, crate::legacy::clip_doc::ClipDoc>> {
        self.clip_docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Drops every document of archive `id` (the archive is closing; its unsaved work was confirmed away by the UI).
    pub fn drop_archive_documents(&self, id: u64) {
        self.textures().retain(|_, t| t.archive_id != id);
        self.sounds().retain(|_, t| t.archive_id != id);
        self.models().retain(|_, t| t.archive_id != id);
        self.mesh_docs().retain(|_, t| t.archive_id != id);
        self.paint_docs().retain(|_, t| t.archive_id != id);
        self.clip_docs().retain(|_, t| t.archive_id != id);
        self.tables().retain(|_, t| t.archive_id != id);
    }

    /// The titles of the documents open on archive `id` (on its entry `entry` alone, when given), in no set order. Each
    /// document map is locked in turn, never two at once (the change list is locked
    /// first, then documents).
    pub fn open_documents(&self, id: u64, entry: Option<usize>) -> Vec<String> {
        let on = |a: u64, e: usize| a == id && entry.is_none_or(|x| x == e);
        let mut out: Vec<String> = Vec::new();
        out.extend(
            self.textures()
                .values()
                .filter(|t| on(t.archive_id, t.entry))
                .map(|t| t.title.clone()),
        );
        out.extend(
            self.sounds()
                .values()
                .filter(|t| on(t.archive_id, t.entry))
                .map(|t| t.title.clone()),
        );
        out.extend(
            self.models()
                .values()
                .filter(|t| on(t.archive_id, t.entry))
                .map(|t| t.title.clone()),
        );
        out.extend(
            self.tables()
                .values()
                .filter(|t| on(t.archive_id, t.entry))
                .map(|t| t.title.clone()),
        );
        // A mesh being edited whose steps are not in the change list: closing its views would lose them. (Its views
        // are open models, listed above: a document with nothing to lose adds nothing.)
        out.extend(
            self.mesh_docs()
                .values()
                .filter(|t| on(t.archive_id, t.entry) && t.changed())
                .map(|t| format!("{} (model steps not in the change list)", t.title)),
        );
        out.extend(
            self.paint_docs()
                .values()
                .filter(|t| on(t.archive_id, t.entry) && t.changed())
                .map(|t| format!("{} (painted strokes not in the change list)", t.title)),
        );
        out.extend(
            self.clip_docs()
                .values()
                .filter(|t| on(t.archive_id, t.entry) && t.changed())
                .map(|t| format!("{} (clip steps not in the change list)", t.title)),
        );
        out
    }

    pub fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn project(&self) -> CommandResult<Project> {
        self.project
            .read()
            .map_err(|_| CommandError::new("internal", "project lock poisoned"))?
            .clone()
            .ok_or_else(|| CommandError::new("no_project", "open or create a project first"))
    }

    pub fn archive(&self, id: u64) -> CommandResult<Arc<OpenArchive>> {
        self.archives
            .read()
            .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
            .get(&id)
            .cloned()
            .ok_or_else(|| CommandError::not_found(format!("archive {id} is not open")))
    }

    pub fn register_job(&self) -> (u64, Arc<AtomicBool>) {
        let id = self.next_id();
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.insert(id, flag.clone());
        }
        (id, flag)
    }

    pub fn finish_job(&self, id: u64) {
        if let Ok(mut jobs) = self.jobs.lock() {
            jobs.remove(&id);
        }
    }

    /// The pids of the processes jobs are running (a poisoned lock is recovered: the runner leaves the map consistent).
    pub fn children(&self) -> std::sync::MutexGuard<'_, HashMap<u64, u32>> {
        self.children
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Asks job `id` to stop: sets its cancel flag, then kills the process tree it is running, if any
    /// ([`crate::process::kill_tree`]), without waiting for the runner's next look at the flag. Returns whether the job
    /// is running.
    pub fn cancel_job(&self, id: u64) -> bool {
        let flag = self
            .jobs
            .lock()
            .ok()
            .and_then(|jobs| jobs.get(&id).cloned());
        let Some(flag) = flag else {
            return false;
        };
        flag.store(true, Ordering::SeqCst);
        // Killed under the lock: the runner forgets a pid (under this lock) before it lets go of the process's handle,
        // so a pid found here still names that process and was never handed to another.
        let children = self.children();
        if let Some(&pid) = children.get(&id) {
            crate::process::kill_tree(pid);
        }
        true
    }
}

/// Runs `work` with the app state on a blocking thread: reading a client or decoding tables must not hold up the window.
pub(crate) async fn on_state<T: Send + 'static>(
    app: &tauri::AppHandle,
    work: impl FnOnce(&AppState) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    use tauri::Manager;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>()))
        .await
        .map_err(|e| CommandError::new("internal", format!("a task failed: {e}")))?
}
