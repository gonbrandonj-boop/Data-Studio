//! The "Original client" project. "Keep as a project…" moves an old client's work (its change
//! list, its copies and its setup) from its place in the local profile into a folder the user picks, as a project
//! (manifest v4) that opens from Recent. The move copies, flushes, reads back and writes the project file; only then
//! does it keep each list beside a note in the old folder, so a command that still had that folder in hand is refused
//! in words, and it switches the place to the project in one write. The old folder is kept with every file in it: the
//! studio never deletes it. Refused or failed at any step, the move changes nothing; stopped at any step, it loses
//! nothing and leaves a client that works.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use studio_formats::archive::extract::write_atomically;
use studio_formats::archive::folder_write::LOCK;

use super::changes::{self, COPIES};
use super::hold;
use super::places::{self, PLACE_FILE, PlaceKind, Record};
use crate::error::{CommandError, CommandResult};
use crate::project::{MANIFEST_VERSION, Project, ProjectManifest, depth_below, now_ms};
use crate::state::AppState;

/// What a move of an open client's work into its project runs as ([`hold::running`]).
pub(crate) const KEPT: &str = "kept as a project";

/// The files a note takes the place of in the old folder, and the names they are kept under there.
const NOTED: [(&str, &str); 2] = [
    ("changes.json", "changes.before-project.json"),
    ("setup.json", "setup.before-project.json"),
];
/// How much of each file is compared at a time when it is read back.
const CHUNK: usize = 1 << 20;

#[cfg(test)]
type StepHook = Box<dyn Fn(&str, &AppState) -> bool>;

#[cfg(test)]
thread_local! {
    /// Test seam: called at each step of a move with its name; `true` fails the move there.
    pub(super) static AT_STEP: std::cell::RefCell<Option<StepHook>> = const { std::cell::RefCell::new(None) };
}

/// Fails the move at `name` when the test seam asks it to.
fn step(state: &AppState, name: &str) -> CommandResult<()> {
    #[cfg(test)]
    if AT_STEP.with(|hook| hook.borrow().as_ref().is_some_and(|stop| stop(name, state))) {
        return Err(CommandError::new(
            "io",
            format!("the move was stopped at {name}"),
        ));
    }
    let _ = (state, name);
    Ok(())
}

fn refuse(message: String) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// The words of a note before and after the project's folder ([`note_of`], [`noted`]).
const NOTE_HEAD: &str = "This client's change list and settings were moved into its project ";
const NOTE_TAIL: &str = ": open that project to go on with them. The files that were here are kept beside this note, \
                         named before-project.";

/// The words of a note: where the list went.
fn note_of(dir: &Path) -> Vec<u8> {
    // Forward slashes: a list that does not read is named with its words escaped, which would double each backslash.
    let to = dir.display().to_string().replace('\\', "/");
    serde_json::to_vec(&format!("{NOTE_HEAD}{to}{NOTE_TAIL}")).unwrap_or_default()
}

/// The project folder the note in `file` names, as Windows spells it; `None` when `file` holds no note of a move.
fn noted(file: &Path) -> Option<PathBuf> {
    let words: String = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let to = words.strip_prefix(NOTE_HEAD)?.strip_suffix(NOTE_TAIL)?;
    std::path::absolute(to).ok()
}

/// Whether `file` holds a list or a setup of its own: one there that is not a note.
fn live(file: &Path) -> bool {
    std::fs::read(file).is_ok_and(|bytes| serde_json::from_slice::<String>(&bytes).is_err())
}

/// Whether `a` and `b` name one folder.
fn same(a: &Path, b: &Path) -> bool {
    depth_below(a, b) == Some(0)
}

/// A list a note takes the place of in the old folder: the file, its before-project name, and how far the move got.
struct Noted {
    file: PathBuf,
    aside: PathBuf,
    /// The list was copied to its before-project name.
    copied: bool,
    /// The note was written over it.
    noted: bool,
}

/// What a move wrote, to take back when it fails.
#[derive(Default)]
struct Done {
    /// Folders it made, the first made first.
    dirs: Vec<PathBuf>,
    /// Files it wrote in the project folder.
    files: Vec<PathBuf>,
    noted: Vec<Noted>,
    /// The place's record as it was before the switch.
    record: Option<Vec<u8>>,
    note: Vec<u8>,
}

impl Done {
    /// Puts everything back as it was; what could not be is named. When a list cannot go back over its note, the
    /// project is kept (`true`): its copy of the list is whole and read back, and the note names it.
    fn undo(self, own: &Path) -> (Vec<String>, bool) {
        let mut failed = Vec::new();
        let mut stuck = false;
        let mut put = |what: &Path, done: std::io::Result<()>| {
            if let Err(e) = done {
                failed.push(format!("{}: {e}", what.display()));
            }
        };
        if let Some(bytes) = &self.record {
            let file = own.join(PLACE_FILE);
            put(
                &file,
                write_atomically(&file, bytes).map_err(std::io::Error::other),
            );
        }
        for n in self.noted.iter().rev() {
            // Only this move's own note is taken back. The list goes back over it in one rename (a Windows rename
            // replaces), so the list is never missing, not even between two calls.
            let ours = std::fs::read(&n.file).is_ok_and(|bytes| bytes == self.note);
            match (n.noted && ours, n.copied) {
                (true, true) => {
                    let back = std::fs::rename(&n.aside, &n.file);
                    if back.is_err() {
                        // The lists left go on as notes too, so the project, kept, takes all of them up.
                        put(&n.aside, back);
                        stuck = true;
                        break;
                    }
                }
                (true, false) => put(&n.file, std::fs::remove_file(&n.file)),
                (false, true) if !n.noted => match std::fs::remove_file(&n.aside) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => put(&n.aside, Err(e)),
                    _ => {}
                },
                _ => {}
            }
        }
        if stuck {
            return (failed, true);
        }
        for file in self.files.iter().rev() {
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => put(file, Err(e)),
                _ => {}
            }
        }
        for dir in self.dirs.iter().rev() {
            put(dir, std::fs::remove_dir(dir));
        }
        (failed, false)
    }

    /// Makes the folders of `path` that are not there, each named to be taken back.
    fn make_dirs(&mut self, path: &Path) -> CommandResult<()> {
        let missing: Vec<&Path> = path.ancestors().take_while(|a| !a.exists()).collect();
        for dir in missing.into_iter().rev() {
            std::fs::create_dir(dir)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))?;
            self.dirs.push(dir.to_path_buf());
        }
        Ok(())
    }
}

/// "Keep as a project…": moves the work of the client `picked` names (its data.sah or data.saf) into the empty or new
/// folder `dir`, as its Original client project, and gives that project. A save or a rebuild of the client refuses it
/// and is refused by it.
pub(crate) fn keep(state: &AppState, picked: &Path, dir: &Path) -> CommandResult<Project> {
    let profile = places::profile(state)?;
    let sah = places::sah_of(picked)?;
    let canonical = crate::commands::archive::canonical(&sah);
    let id = places::id_of(&canonical);
    // Claimed first, before anything is read or written; never queued.
    let _claims = claim(state, &canonical)?;
    let own = places::own(profile, &id);
    kept_place(&own)?;
    let _held = hold::hold(&own)?;
    // Held until the switch is written (or undone), so a setup change under way is written first and goes with
    // the rest, and one after it finds the note.
    let _setup = setup_lock();
    // Again under the hold: another move may have kept it meanwhile.
    let record = kept_place(&own)?;
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    refuse_target(state, profile, &record, &dir)?;
    refuse_copying(&own)?;
    refuse_asides(&own)?;
    let mut done = Done {
        note: note_of(&dir),
        ..Done::default()
    };
    match run(state, &own, record, &dir, &mut done) {
        Ok(project) => Ok(project),
        Err(e) => {
            let (failed, kept) = done.undo(&own);
            if kept {
                return Err(CommandError::new(
                    e.code,
                    format!(
                        "{} The move stopped halfway, and these could not be put back: {}. The client's work is whole \
                         in the project {}: open it with Open a project to go on.",
                        e.message,
                        failed.join("; "),
                        dir.display()
                    ),
                ));
            }
            let back = if failed.is_empty() {
                "the client's work stays where it was".to_owned()
            } else {
                format!("these could not be put back: {}", failed.join("; "))
            };
            Err(CommandError::new(
                e.code,
                format!("{} Nothing was moved: {back}.", e.message),
            ))
        }
    }
}

/// Setup's lock ([`super::setup::CHANGING`]): one change of a setup at a time, and none while a move writes its notes.
/// A move stopped at any step leaves nothing half done, so a panic in one does not keep the lock from the next.
fn setup_lock() -> std::sync::MutexGuard<'static, ()> {
    (super::setup::CHANGING.lock()).unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The claim of each open tab of the client at `canonical`.
fn claim(state: &AppState, canonical: &Path) -> CommandResult<Vec<hold::Running>> {
    let ids: Vec<u64> = (state.archives.read())
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .iter()
        .filter(|(_, a)| a.canonical == canonical)
        .map(|(id, _)| *id)
        .collect();
    ids.into_iter()
        .map(|id| {
            hold::running(state, id, KEPT).map_err(|other| {
                refuse(format!(
                    "This client is being {other} right now. Nothing was moved: keep it as a project when that is \
                     done."
                ))
            })
        })
        .collect()
}

/// The record of the client kept in `own`, refused when there is none or its work is kept as a project already.
fn kept_place(own: &Path) -> CommandResult<Record> {
    let record = places::record_of(own)
        .filter(|r| r.place.kind == PlaceKind::Client)
        .ok_or_else(|| {
            refuse(
                "The studio keeps no work for this client yet: open it from Home first. Nothing was moved.".to_owned(),
            )
        })?;
    if let Some(kept) = &record.kept {
        return Err(refuse(format!(
            "This client's work is kept as a project already, in {}: open that project. Nothing was moved.",
            kept.display()
        )));
    }
    Ok(record)
}

/// Refuses a project folder that holds files, or lies in the client's folder, an open client's, the studio's own
/// places or a key's folder.
fn refuse_target(
    state: &AppState,
    profile: &Path,
    record: &Record,
    dir: &Path,
) -> CommandResult<()> {
    // Key material is checked before any words name the folder, and these words never name it.
    if super::build::is_key_material(dir) {
        return Err(refuse(
            "The folder you picked is a folder of keys, or lies in one: choose another folder for the project. \
             Nothing was moved."
                .to_owned(),
        ));
    }
    let shown = dir.display();
    if let Some(client) = record.place.path.parent()
        && depth_below(dir, client).is_some()
    {
        return Err(refuse(format!(
            "{shown} is inside the client's folder {}: the studio never writes into a client's folder. Choose a \
             folder outside it. Nothing was moved.",
            client.display()
        )));
    }
    let root = places::root(profile);
    if depth_below(dir, &root).is_some() {
        return Err(refuse(format!(
            "{shown} is inside the studio's own folder of old clients' work, {}: choose a folder of your own. Nothing \
             was moved.",
            root.display()
        )));
    }
    super::refuse_into_clients(state, dir, "The project folder")?;
    if dir.exists() && !dir.is_dir() {
        return Err(refuse(format!(
            "{shown} is a file, not a folder. Nothing was moved."
        )));
    }
    if std::fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(refuse(format!(
            "{shown} holds files already: choose an empty folder, or make a new one. Nothing was moved."
        )));
    }
    Ok(())
}

/// Refuses while an import copies files into the list kept in `own` (its `.part` copies that no ended import left).
fn refuse_copying(own: &Path) -> CommandResult<()> {
    let left = hold::unnamed(own, &changes::read(own)?, "part");
    let copying = parts(own).into_iter().any(|part| !left.contains(&part));
    if copying {
        return Err(refuse(
            "An import is copying files into this client's change list right now. Nothing was moved: keep it as a \
             project when it is done."
                .to_owned(),
        ));
    }
    Ok(())
}

/// Refuses a list of `own` that is a note of an earlier move, and a set-aside list beside no list of its own: it may be
/// that list's only copy, so the studio never writes over it. A set-aside list beside a live one is what a move stopped
/// before its note left: the live list is the whole one, and the set-aside copy is made again from it.
fn refuse_asides(own: &Path) -> CommandResult<()> {
    for (name, aside) in NOTED {
        let (file, aside) = (own.join(name), own.join(aside));
        if file.exists() && !live(&file) {
            return Err(refuse(format!(
                "{} is the note of an earlier move: open the project it names. Nothing was moved.",
                file.display()
            )));
        }
        if aside.exists() && !file.exists() {
            return Err(refuse(format!(
                "{} is kept beside no {name}: the studio does not write over it. Nothing was moved.",
                aside.display()
            )));
        }
    }
    Ok(())
}

/// The names of the `.part` copies in `own`.
fn parts(own: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(own.join(COPIES)) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|name| name.ends_with(".part"))
        .collect()
}

/// The move, each step named in `done` as it is made.
fn run(
    state: &AppState,
    own: &Path,
    record: Record,
    dir: &Path,
    done: &mut Done,
) -> CommandResult<Project> {
    // the old folder is not touched until the project opens; the list's hold and setup's lock keep every change
    // out meanwhile.
    let copied = copy_all(state, own, dir, done)?;
    step(state, "read back")?;
    for (from, to) in &copied {
        read_back(from, to)?;
    }
    let project = project_of(&record, dir);
    done.files.push(dir.join(crate::project::MANIFEST_FILE));
    project.save()?;
    step(state, "manifest")?;
    leave_notes(state, own, done)?;
    for n in &done.noted {
        if std::fs::read(&n.file).ok().as_ref() != Some(&done.note) {
            return Err(CommandError::new(
                "conflict",
                format!("{} changed while the work was moved.", n.file.display()),
            ));
        }
    }
    step(state, "switch")?;
    done.record = Some(std::fs::read(own.join(PLACE_FILE)).map_err(|e| {
        CommandError::new("io", format!("{}: {e}", own.join(PLACE_FILE).display()))
    })?);
    places::write_record(
        own,
        &Record {
            kept: Some(dir.to_path_buf()),
            ..record
        },
    )?;
    Ok(project)
}

/// Copies each list of `own` to its before-project name, flushed and read back, then writes the note over the list in
/// one atomic write: at every moment the list is there whole, as itself or as its kept copy beside the note.
fn leave_notes(state: &AppState, own: &Path, done: &mut Done) -> CommandResult<()> {
    for (name, aside) in NOTED {
        let (file, aside) = (own.join(name), own.join(aside));
        let copied = file.exists();
        done.noted.push(Noted {
            file: file.clone(),
            aside: aside.clone(),
            copied,
            noted: false,
        });
        if copied {
            copy_flushed(&file, &aside)?;
            read_back(&file, &aside)?;
        }
        step(state, "notes")?;
        write_atomically(&file, &done.note)?;
        if let Some(n) = done.noted.last_mut() {
            n.noted = true;
        }
    }
    Ok(())
}

/// Copies `from` to `to` and flushes the copy to the disk.
fn copy_flushed(from: &Path, to: &Path) -> CommandResult<()> {
    let failed = |e: std::io::Error| {
        CommandError::new("io", format!("{} could not be copied: {e}", from.display()))
    };
    std::fs::copy(from, to).map_err(failed)?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(to)
        .and_then(|copy| copy.sync_all())
        .map_err(failed)
}

/// Copies every file of `own` into `dir`, each flushed to the disk, and gives each with its copy.
fn copy_all(
    state: &AppState,
    own: &Path,
    dir: &Path,
    done: &mut Done,
) -> CommandResult<Vec<(PathBuf, PathBuf)>> {
    let mut files = Vec::new();
    walk(own, own, &mut files)?;
    files.sort();
    let mut copied = Vec::new();
    for below in files {
        // A set-aside list a stopped move left is no part of the work: the live list beside it is.
        if NOTED.iter().any(|(_, aside)| below == Path::new(aside)) {
            continue;
        }
        let to = dir.join(&below);
        if let Some(parent) = to.parent() {
            done.make_dirs(parent)?;
        }
        let from = own.join(&below);
        done.files.push(to.clone());
        copy_flushed(&from, &to)?;
        copied.push((from, to));
        step(state, "copy")?;
    }
    if copied.is_empty() {
        done.make_dirs(dir)?;
    }
    Ok(copied)
}

/// The files below `dir`, by their path below `root`: neither the folder lock's file nor a `.part` copy.
fn walk(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> CommandResult<()> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))?;
    for entry in entries {
        let entry =
            entry.map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))?;
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            walk(root, &path, out)?;
        } else if name != *LOCK && !name.to_string_lossy().ends_with(".part") {
            out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
        }
    }
    Ok(())
}

/// Refuses a copy `to` that does not read back as `from`, byte for byte.
fn read_back(from: &Path, to: &Path) -> CommandResult<()> {
    let open = |path: &Path| {
        std::fs::File::open(path)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
    };
    let (mut a, mut b) = (open(from)?, open(to)?);
    let (mut x, mut y) = (vec![0; CHUNK], vec![0; CHUNK]);
    loop {
        let n = fill(&mut a, &mut x, from)?;
        let m = fill(&mut b, &mut y, to)?;
        if x[..n] != y[..m] {
            return Err(CommandError::new(
                "io",
                format!("{} does not read back as {}.", to.display(), from.display()),
            ));
        }
        if n == 0 {
            return Ok(());
        }
    }
}

/// Reads `file` into `buffer` until it is full or the file ends; how much it holds.
fn fill(file: &mut std::fs::File, buffer: &mut [u8], path: &Path) -> CommandResult<usize> {
    let mut at = 0;
    while at < buffer.len() {
        match file.read(&mut buffer[at..]) {
            Ok(0) => break,
            Ok(n) => at += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(CommandError::new("io", format!("{}: {e}", path.display()))),
        }
    }
    Ok(at)
}

/// The Original client project in `dir` of the client `record` names: no keys, its data.sah its one archive.
fn project_of(record: &Record, dir: &Path) -> Project {
    let sah = &record.place.path;
    let now = now_ms();
    Project {
        dir: dir.to_path_buf(),
        manifest: ProjectManifest {
            format_version: MANIFEST_VERSION,
            name: record.place.name.clone(),
            client_root: sah.parent().map_or_else(|| sah.clone(), Path::to_path_buf),
            archives: vec![sah.clone()],
            text_code_page: None,
            created_ms: now,
            modified_ms: now,
        },
    }
}

/// The old client's project `project`, opened from Recent or after it was moved by hand: its place follows it, so the
/// client's list is found there. Refused while the place's own folder keeps a list or a setup of its own, which the
/// project would hide.
pub(crate) fn adopt(profile: &Path, project: &Project) -> CommandResult<()> {
    let record = places::record_of(&project.dir)
        .filter(|r| r.place.kind == PlaceKind::Client)
        .ok_or_else(|| {
            refuse(format!(
                "{} has no {PLACE_FILE} of an old client: the project does not say which client is its own.",
                project.dir.display()
            ))
        })?;
    let place = &record.place;
    places::refuse_under_client(&project.dir, &place.path)?;
    if let Ok(canonical) = std::fs::canonicalize(&place.path)
        && places::id_of(&canonical) != place.id
    {
        return Err(refuse(format!(
            "{} names the client {}, which the studio now knows as another one: open the client from Home instead.",
            project.dir.display(),
            place.path.display()
        )));
    }
    let own = places::own(profile, &place.id);
    let _held = hold::hold(&own)?;
    let _setup = setup_lock();
    let current = places::record_of(&own);
    if current
        .as_ref()
        .and_then(|r| r.kept.as_deref())
        .is_some_and(|kept| same(kept, &project.dir))
    {
        return Ok(());
    }
    // A copy of the project while the project itself is still there: switching would hide the work done since.
    if let Some(kept) = current
        .as_ref()
        .and_then(|r| r.kept.as_deref())
        .filter(|kept| places::is_kept(kept, &place.id))
    {
        return Err(refuse(format!(
            "This client's work is kept in the project {}, which is still there: open that one. {} is another copy \
             of it, and the studio does not switch between copies.",
            kept.display(),
            project.dir.display()
        )));
    }
    let (list, setup) = (own.join(NOTED[0].0), own.join(NOTED[1].0));
    // The notes name another project that still opens as this client's. A newer move stopped before its
    // switch, and that project holds the newest work.
    if let Some(newer) =
        noted(&list).filter(|newer| !same(newer, &project.dir) && places::is_kept(newer, &place.id))
    {
        return Err(refuse(format!(
            "This client's newest work was moved into the project {}, which is still there: open that one. {} holds \
             older work, and the studio does not switch the client to it.",
            newer.display(),
            project.dir.display()
        )));
    }
    let note = note_of(&project.dir);
    // A move into this project stopped between its two notes: the setup left there is the newest. It goes into the
    // project, and is kept beside its note as the list is.
    let stopped = std::fs::read(&list).is_ok_and(|bytes| bytes == note) && live(&setup);
    if stopped {
        let bytes = std::fs::read(&setup)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", setup.display())))?;
        write_atomically(&project.dir.join(NOTED[1].0), &bytes)?;
        write_atomically(&own.join(NOTED[1].1), &bytes)?;
    } else if let Some((name, _)) = NOTED.iter().find(|(name, _)| live(&own.join(name))) {
        return Err(refuse(format!(
            "This client keeps a {name} of its own in {}, which this project would hide: open the client from Home \
             and keep that work as a project, or open the project where it was kept.",
            own.display()
        )));
    }
    for (name, _) in NOTED {
        write_atomically(&own.join(name), &note)?;
    }
    places::write_record(
        &own,
        &Record {
            place: current.map_or_else(|| place.clone(), |r| r.place),
            kept: Some(project.dir.clone()),
            episode: None,
        },
    )
}
