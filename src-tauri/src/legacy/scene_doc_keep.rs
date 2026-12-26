//! The steps of a scene kept on disk while its project file lacks some of them.
//!
//! The kept file is a project file like any other (`studio_formats::scene::project`), in the studio's own folder,
//! named `scene-<ms>-<pid>-<n>.shmodel` and held by the studio that writes it. Its head also says which project file
//! the scene was last saved to. It is written as the log grows and removed when the scene is saved or closed with
//! nothing lost. What can leave one behind, and how the next studio tells them apart, is in `kept_names.rs`: a
//! studio that stopped leaves the name as it was, one closed on purpose with unsaved steps leaves `.kept`, and one
//! that could be brought back only in part is set `.aside`.
//!
//! A kept file is never changed by reading it. Bringing one back opens it as a scene that keeps its own steps in a
//! file of its own first; only then is the left one settled ([`kept_names::settle`]).

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use studio_formats::scene::history::History;
use studio_formats::scene::project::{self, Head};

use super::{SUFFIX, SceneDoc, SceneView, of_bytes, refuse};
use crate::error::{CommandError, CommandResult};
use crate::legacy::kept_names::{self, LeftHow};
use crate::legacy::mesh_doc::keep::{MOST_FILE, held, left, now_ms};
use crate::state::AppState;
use crate::table_journal::remove_held;

pub(crate) const FOLDER: &str = "scenes";
const PREFIX: &str = "scene-";
static NEXT: AtomicU32 = AtomicU32::new(0);

#[derive(Debug)]
struct Own {
    path: PathBuf,
    file: File,
    /// How many entries of the log it holds.
    entries: usize,
    /// How many bytes it holds.
    len: u64,
}

/// A scene's own file of kept steps.
#[derive(Debug)]
pub(crate) struct Keeper {
    dir: Option<PathBuf>,
    own: Option<Own>,
    /// Why the steps are not on disk, when they are not.
    unkept: Option<String>,
    /// Files of this scene that took no more steps and were set aside, each whole as far as it goes. They are of
    /// use only while the steps are in no other file: they go when the scene is saved, given up, or kept whole.
    aside: Vec<PathBuf>,
    /// The most bytes a kept file has. A larger one is read back by no studio ([`left`]), so none is written.
    most: u64,
}

/// What a kept file that would grow past what is read back says.
fn too_large(most: u64) -> std::io::Error {
    std::io::Error::other(format!(
        "their file would be larger than the studio reads back ({} MiB)",
        most >> 20
    ))
}

impl Keeper {
    pub(crate) fn of(state: &AppState) -> Self {
        Self {
            dir: dir(state),
            own: None,
            unkept: None,
            aside: Vec::new(),
            most: MOST_FILE,
        }
    }

    pub(crate) fn unkept(&self) -> Option<String> {
        self.unkept.clone()
    }

    /// A kept file has at most `most` bytes from now on: for the tests of a scene too large to keep.
    #[cfg(test)]
    pub(crate) fn most(&mut self, most: u64) {
        self.most = most;
    }

    /// The files set aside go: the steps in them are in another file by now, or were given up.
    fn aside_goes(&mut self) {
        for path in self.aside.drain(..) {
            if let Err(e) = remove_held(&path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("{}: a file set aside was not removed: {e}", path.display());
            }
        }
    }

    fn begin(&mut self, head: &Head, history: &History) -> std::io::Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        std::fs::create_dir_all(dir)?;
        let name = format!(
            "{PREFIX}{}-{}-{}{SUFFIX}",
            now_ms(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = dir.join(name);
        // Counted before the file is built, and so before a byte is written: a file no studio reads back keeps
        // nothing, and a scene too large to keep must not cost a copy of itself at every step to find that out.
        let len = project::start(head).map_err(std::io::Error::other)?.len() as u64
            + project::added_len(history, 0).map_err(std::io::Error::other)?;
        if len > self.most {
            return Err(too_large(self.most));
        }
        let bytes = project::whole(head, history).map_err(std::io::Error::other)?;
        let mut file = held(&path)?;
        if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_data()) {
            drop(file);
            let _ = remove_held(&path);
            return Err(e);
        }
        self.own = Some(Own {
            path,
            file,
            entries: history.log().len(),
            len: bytes.len() as u64,
        });
        // The new file holds every step: what was set aside before it is in it.
        self.aside_goes();
        Ok(())
    }

    /// The log as it is now is on disk when this returns, or [`Keeper::unkept`] says why not.
    pub(crate) fn keep(&mut self, head: &Head, history: &History) {
        let most = self.most;
        let kept = match &mut self.own {
            None => self.begin(head, history),
            Some(own) => project::added_len(history, own.entries)
                .map_err(std::io::Error::other)
                .and_then(|more| {
                    // Counted first: what does not fit is not built.
                    if own.len + more > most {
                        return Err(too_large(most));
                    }
                    let added =
                        project::added(history, own.entries).map_err(std::io::Error::other)?;
                    own.file.write_all(&added)?;
                    own.file.sync_data()?;
                    own.entries = history.log().len();
                    own.len += added.len() as u64;
                    Ok(())
                }),
        };
        self.unkept = match kept {
            Ok(()) if self.dir.is_some() => None,
            Ok(()) => Some(
                "This studio has no folder of its own here: the steps are in memory only until the scene is saved."
                    .to_owned(),
            ),
            Err(e) => {
                tracing::warn!("a scene's steps were not kept on disk: {e}");
                // What is on disk is whole as far as it goes; a whole new file is begun with the next step.
                if let Some(own) = self.own.take() {
                    drop(own.file);
                    // Remembered: it goes with the scene's other kept steps, once they are safe elsewhere.
                    let at = kept_names::mark(&own.path, SUFFIX, LeftHow::Aside).unwrap_or(own.path);
                    self.aside.push(at);
                }
                Some(format!(
                    "The steps since the last save are not kept on disk ({e}): if the studio stops now, they are \
                     lost. Save the scene."
                ))
            }
        };
    }

    /// Nothing is kept any more: the scene's project file holds all of it, or what it lacks was given up. Answers
    /// why the file could not be removed, when it could not.
    pub(crate) fn nothing(&mut self) -> Result<(), String> {
        self.unkept = None;
        self.aside_goes();
        let Some(own) = self.own.take() else {
            return Ok(());
        };
        drop(own.file);
        remove_held(&own.path).map_err(|e| {
            format!(
                "{} could not be removed ({e}): the next studio will offer the steps in it again.",
                crate::file_io::shown(&own.path)
            )
        })
    }

    /// The steps no project file holds were given up for closing the studio: the file goes ([`Self::nothing`]), and
    /// a studio that stays open after all says that they are on no disk until the next step keeps them again.
    pub(crate) fn discarded(&mut self) -> Result<(), String> {
        let gone = self.nothing();
        self.unkept = Some(crate::legacy::clip_doc::DISCARDED_FOR_CLOSING.to_owned());
        gone
    }

    /// Whether the steps no project file holds are on disk now, whole.
    pub(crate) fn whole(&self) -> bool {
        self.unkept.is_none() && self.own.is_some()
    }

    /// The studio closes and leaves the file on purpose: its name says so. Refused in words when there is no file
    /// that holds the steps: a close must not pass for one that kept them.
    pub(crate) fn close_kept(&mut self) -> Result<(), String> {
        let Some(own) = self.own.take() else {
            return match (&self.dir, &self.unkept) {
                (Some(_), Some(why)) => Err(why.clone()),
                // A studio with no folder of its own keeps nothing anywhere, and says so while it runs.
                _ => Ok(()),
            };
        };
        drop(own.file);
        kept_names::mark(&own.path, SUFFIX, LeftHow::Closed)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

fn dir(state: &AppState) -> Option<PathBuf> {
    (state.profile.as_deref()).map(|p| crate::table_journal::Journals::dir(p).join(FOLDER))
}

/// A file of kept steps that no running studio holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneKept {
    /// Its name in the studio's folder.
    pub file: String,
    pub title: String,
    /// When the scene was started, in milliseconds since 1970.
    pub at: u64,
    pub steps: usize,
    pub done: usize,
    pub objects: usize,
    /// The project file the scene was last saved to.
    pub project: Option<String>,
    pub how: LeftHow,
    /// What of the file does not read, in words.
    pub damage: Option<String>,
    /// Why it cannot be brought back, when it cannot.
    pub why: Option<String>,
}

fn described(name: String, bytes: &[u8]) -> SceneKept {
    let how = kept_names::how(&name, SUFFIX);
    let mut out = SceneKept {
        file: name,
        title: String::new(),
        at: 0,
        steps: 0,
        done: 0,
        objects: 0,
        project: None,
        how,
        damage: None,
        why: None,
    };
    let read = match project::read(bytes) {
        Ok(read) => read,
        Err(e) => {
            out.why = Some(e.to_string());
            return out;
        }
    };
    out.title.clone_from(&read.head.title);
    out.at = read.head.at;
    out.project.clone_from(&read.head.kept_of);
    // As far as it can be made: what is listed is what bringing it back opens.
    let made = History::from_log_through(read.log, read.blobs);
    let (steps, done) = made.history.steps();
    out.steps = steps.len();
    out.done = done;
    out.objects = made.history.scene().objects.len();
    out.damage = match (
        made.stop.as_ref().map(|s| s.words()),
        read.unread.as_ref().map(|u| u.words()),
    ) {
        (Some(stopped), Some(unread)) => Some(format!("{stopped}. {unread}")),
        (stopped, unread) => stopped.or(unread),
    };
    out
}

/// The names of the files of kept steps in `dir`. A folder that is not there holds none; one that cannot be read is
/// not passed for an empty one: what a studio left in it is still on the disk.
fn names(dir: &Path) -> CommandResult<Vec<String>> {
    let unread = |e: std::io::Error| {
        CommandError::new(
            "io",
            format!(
                "The studio's folder of unsaved scenes cannot be read ({e}). What a studio left there is not \
                 shown here, and none of it was removed: it is still on the disk."
            ),
        )
    };
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unread(e)),
    };
    let mut names = Vec::new();
    for file in files {
        let name = file.map_err(unread)?.file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with(PREFIX) && name.ends_with(SUFFIX) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// The files of kept steps left by a studio that is not running, oldest first. One a running studio holds, this one
/// included, is not among them. Refused when the folder cannot be read: that is not the same as nothing left.
pub(crate) fn found(state: &AppState) -> CommandResult<Vec<SceneKept>> {
    let Some(dir) = dir(state) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for name in names(&dir)? {
        match left(&dir.join(&name)) {
            Ok(None) => {}
            Ok(Some(bytes)) => out.push(described(name, &bytes)),
            Err(e) => {
                let mut kept = described(name, b"");
                kept.why = Some(format!("It cannot be read: {e}."));
                out.push(kept);
            }
        }
    }
    Ok(out)
}

/// A name [`found`] gave, as a path in the studio's folder: nothing else is read or removed.
fn told(state: &AppState, file: &str) -> CommandResult<PathBuf> {
    let dir = dir(state).ok_or_else(|| refuse("This studio keeps no steps on disk."))?;
    if !names(&dir)?.iter().any(|n| n == file) {
        return Err(refuse(
            "That file of kept steps is no longer there: look at the list again.",
        ));
    }
    Ok(dir.join(file))
}

/// Brings the kept steps of `file` back as an open scene. The scene keeps its own steps first; then the left file is
/// removed when all of it was read, and set aside unchanged when not.
pub(crate) fn bring_back(state: &AppState, file: &str) -> CommandResult<SceneView> {
    let path = told(state, file)?;
    let bytes = left(&path)
        .map_err(|e| crate::file_io::io_error(file, &e))?
        .ok_or_else(|| refuse("A running studio holds that file: its scene is open there."))?;
    let read = project::read(&bytes)?;
    let project_file = read.head.kept_of.clone();
    let named_from = read.head.named_from.clone();
    let mut doc: SceneDoc = of_bytes(state, &bytes, &path)?;
    // All of it was read and made: nothing of the kept file is only in the kept file.
    let whole = doc.damage.is_none();
    // The steps came from the studio's own folder, which is no project file: the scene saves where it last did, when
    // that file still holds the start of this log, and else to a new file.
    doc.file = None;
    doc.came_from = None;
    // Its pictures stay named from where they were: the folder of the project file it last saved to, or the one
    // the kept steps say. The studio's own folder, where the kept file lies, is never that.
    doc.named_from = (project_file.as_deref())
        .and_then(|at| Path::new(at).parent().map(Path::to_path_buf))
        .or(named_from.map(PathBuf::from));
    doc.saved = 0;
    doc.notes.clear();
    if let Some(at) = project_file.map(PathBuf::from) {
        match attach(&mut doc, &at) {
            Ok(true) => {}
            Ok(false) => doc.notes.push(format!(
                "{} no longer holds the start of these steps: this scene is saved as a new file.",
                crate::file_io::shown(&at)
            )),
            Err(why) => doc.notes.push(format!(
                "{} could not be read ({why}): this scene is saved as a new file.",
                crate::file_io::shown(&at)
            )),
        }
    }
    doc.keep();
    if doc.keeper.unkept().is_some() {
        doc.notes.push(
            "The kept file stays where it is, unchanged: this scene's own steps are not on disk yet.".to_owned(),
        );
    } else {
        doc.notes
            .extend(kept_names::settle(&path, SUFFIX, whole).words());
    }
    let id = state.next_id();
    let view = doc.view(id)?;
    super::opened(state, id, doc);
    Ok(view)
}

/// Makes `at` the project file of `doc` when the file is whole and holds the first entries of the document's log.
fn attach(doc: &mut SceneDoc, at: &Path) -> Result<bool, String> {
    let bytes = match std::fs::read(at) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    let Ok(read) = project::read(&bytes) else {
        return Ok(false);
    };
    let log = doc.history.log();
    if read.layout != project::VERSION
        || read.unread.is_some()
        || read.log.len() > log.len()
        || read.log[..] != log[..read.log.len()]
    {
        return Ok(false);
    }
    doc.saved = read.log.len();
    doc.file = Some(super::FileAt {
        path: at.to_path_buf(),
        entries: read.log.len(),
        len: bytes.len() as u64,
        sha: studio_formats::crypto::sha256(&bytes),
    });
    Ok(true)
}

/// Removes the kept file `file` for good.
pub(crate) fn discard(state: &AppState, file: &str) -> CommandResult<()> {
    let path = told(state, file)?;
    // Only a file a running studio holds is kept from this. One that cannot be read (it is larger than any the
    // studio reads back, or the disk refuses) was listed with that reason, and can be removed like any other: a
    // file that cannot be brought back must not be one that cannot be got rid of either.
    if matches!(left(&path), Ok(None)) {
        return Err(refuse(
            "A running studio holds that file: its scene is open there. Nothing was removed.",
        ));
    }
    remove_held(&path).map_err(|e| crate::file_io::io_error(file, &e))
}
