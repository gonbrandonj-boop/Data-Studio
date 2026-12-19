//! What a map save keeps in its client's work folder. The tab's edits, while the save runs: a save the program did not
//! live to end leaves them there, and the next start offers them ([`left_of`]). And, for a save into the change list,
//! the map's `.orig` and `.bak` ([`backup_of`]): the list replaces no file, so there is none to keep them beside.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::{clear_unfinished, write_atomically, write_new};
use studio_formats::crypto::sha256;
use tauri::AppHandle;

use super::{Op, refuse_other};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{refuse, work_of};
use crate::legacy::route::bytes_now;
use crate::state::AppState;

const SAVES: &str = "map-saves";
const BACKUPS: &str = "map-backups";

/// The name the kept files of the map `title` go by: the hash of its path in the client (any case), then its own name
/// with every character but letters, digits, `.`, `-` and `_` as `_`. A client's index is not the studio's: its
/// names never choose a folder here.
fn kept_name(title: &str) -> String {
    let own = title.rsplit(['\\', '/']).next().unwrap_or(title);
    let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let own: String = (own.chars())
        .map(|c| if safe(c) { c } else { '_' })
        .collect();
    let hash = sha256(title.to_lowercase().as_bytes());
    format!("{}-{own}", hex::encode(&hash[..4]))
}

/// Where a save into the change list keeps the `.orig` and `.bak` of the map `title`: beside this path, in `work`.
pub(super) fn backup_of(work: &Path, title: &str) -> PathBuf {
    work.join(BACKUPS).join(kept_name(title))
}

fn file_of(work: &Path, title: &str) -> PathBuf {
    work.join(SAVES).join(format!("{}.json", kept_name(title)))
}

/// A save as it runs, as its file keeps it.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Left {
    title: String,
    /// The SHA-256 of the file the edits began on.
    base: String,
    ops: Vec<Op>,
    /// The file a Save as was writing; `None` for a save into the change list.
    target: Option<PathBuf>,
    /// The SHA-256 of the bytes it was saving.
    saving: String,
    /// When it began, in seconds since 1970.
    at: u64,
}

/// The edits of a save, kept until it ends, however it ends: a program that stops first leaves them.
pub(super) struct Running(Option<PathBuf>);

impl Running {
    /// Keeps the edits `ops` (on the file `base`) of a save of `bytes` as the map `title`, to `target` or the change
    /// list. Refused while other edits, of a save that did not end, are still kept: they are not written over. The
    /// same edits kept already are this save's again.
    pub(super) fn start(
        work: &Path,
        (title, base): (&str, &str),
        ops: &[Op],
        target: Option<&Path>,
        bytes: &[u8],
    ) -> CommandResult<Self> {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let left = Left {
            title: title.to_owned(),
            base: base.to_owned(),
            ops: ops.to_vec(),
            target: target.map(Path::to_path_buf),
            saving: hex::encode(sha256(bytes)),
            at: at.map_or(0, |d| d.as_secs()),
        };
        let file = file_of(work, title);
        let kept = serde_json::to_vec_pretty(&left)?;
        if !write_new(&file, &kept)? {
            // One that does not read is not the same: it is said in the Edit view, and dropped there.
            let same = (std::fs::read(&file).ok())
                .and_then(|was| serde_json::from_slice::<Left>(&was).ok())
                .is_some_and(|was| {
                    was.base == left.base && was.ops == left.ops && was.target == left.target
                });
            if !same {
                return Err(refuse(format!(
                    "The edits of an earlier save of {title} are still kept on the disk: that save did not end \
                     well. Open the map's Edit view and bring them back or drop them first. Nothing was saved."
                )));
            }
            write_atomically(&file, &kept)?;
        }
        Ok(Self(Some(file)))
    }

    /// The save left a file it could not put right: its edits stay kept, as after a program that stopped.
    pub(super) fn keep(&mut self) {
        self.0 = None;
    }

    /// The save ended well: its edits are kept no longer. What to tell when they could not be removed.
    pub(super) fn end(mut self) -> String {
        match self
            .0
            .take()
            .map(|file| (std::fs::remove_file(&file), file))
        {
            Some((Err(e), file)) if e.kind() != ErrorKind::NotFound => format!(
                " The edits kept on the disk while it ran could not be removed ({}: {e}): drop them in the map's \
                 Edit view.",
                file.display()
            ),
            _ => String::new(),
        }
    }
}

impl Drop for Running {
    /// A save that was refused or failed: its edits are in the tab still, and kept on the disk no longer.
    fn drop(&mut self) {
        if let Some(file) = &self.0
            && let Err(e) = std::fs::remove_file(file)
            && e.kind() != ErrorKind::NotFound
        {
            tracing::warn!(
                "the kept edits of a map save that failed stay: {}: {e}",
                file.display()
            );
        }
    }
}

/// What a save that did not end left, for the page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftView {
    /// What happened and where the file stands, in words.
    pub words: String,
    pub title: String,
    pub base: String,
    /// The edits it kept; none when its file does not read.
    pub ops: Vec<Op>,
}

/// [`legacy_map_save_left`] on the app state: what a save of the map at `place.0` (refused when it is not the file
/// `place.1` names) left when the program stopped before it ended; `None` when none did. A temporary file it left
/// beside a Save as's file is removed. With `forget`, what it kept is removed instead. While a save runs for the
/// client, what is kept is that save's: nothing is said of it, and nothing removed.
pub(crate) fn left_of(
    state: &AppState,
    id: u64,
    (entry, name): (usize, Option<&str>),
    forget: bool,
) -> CommandResult<Option<LeftView>> {
    let archive = state.archive(id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    refuse_other(name, &title)?;
    // shortcut: a save asked for in this moment is told another one runs; give the kept edits their own lock if
    // that is ever seen.
    let Ok(_none_runs) = super::Saving::start(&archive.canonical) else {
        return match forget {
            true => Err(refuse(
                "A save is running for this client: try again when it ends. Nothing was dropped.",
            )),
            false => Ok(None),
        };
    };
    let work = work_of(state, &archive)?;
    drop(archive);
    let file = file_of(&work, &title);
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", file.display()));
    if forget {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(io(e)),
            _ => Ok(None),
        };
    }
    let kept = match std::fs::read(&file) {
        Ok(kept) => kept,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(e)),
    };
    let left: Left = match serde_json::from_slice(&kept) {
        Ok(left) => left,
        Err(e) => {
            return Ok(Some(LeftView {
                words: format!(
                    "A save of {title} did not end, and what was kept of its edits does not read ({e}): they \
                     cannot be brought back."
                ),
                title,
                base: String::new(),
                ops: Vec::new(),
            }));
        }
    };
    // Whether the saved map is where the save was putting it; a place that cannot be read is said to be that.
    let holds = |read: Result<Vec<u8>, String>, yes: &str, no: &str| match read {
        Ok(bytes) if hex::encode(sha256(&bytes)) == left.saving => yes.to_owned(),
        Ok(_) => no.to_owned(),
        Err(e) => {
            format!("could not be read ({e}), so it is not known whether it holds the saved map.")
        }
    };
    let stands = match &left.target {
        Some(target) => {
            // A folder that cannot be looked through is said: the kept edits are offered all the same.
            let cleared = match clear_unfinished(target) {
                Ok(0) => String::new(),
                Ok(_) => " The unfinished file the save left beside it was removed.".to_owned(),
                Err(e) => format!(
                    " Its folder could not be looked through for an unfinished file of the save ({e})."
                ),
            };
            let read = match std::fs::read(target) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(e.to_string()),
                read => Ok(read.unwrap_or_default()),
            };
            format!(
                "{} {}{}",
                target.display(),
                holds(
                    read,
                    "holds the saved map whole: the save had put it in place.",
                    "does not hold the saved map: that save put nothing in its place."
                ),
                cleared
            )
        }
        None => format!(
            "The client's change list {}",
            holds(
                bytes_now(state, id, entry).map_err(|e| e.message),
                "holds the saved map whole.",
                "does not hold the saved map: that save staged nothing."
            )
        ),
    };
    let count = left.ops.len();
    Ok(Some(LeftView {
        words: format!(
            "A save of {title} did not end well: the program stopped during it, a file it changed could not be put \
             back, or what it kept could not be removed. {stands} The {count} edit{} of that save {} kept.",
            if count == 1 { "" } else { "s" },
            if count == 1 { "was" } else { "were" },
        ),
        title,
        base: left.base,
        ops: left.ops,
    }))
}

/// What a save of the world file `entry` left when the program stopped before it ended, or `None`; with `forget`,
/// what it kept is removed.
#[tauri::command]
pub async fn legacy_map_save_left(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: Option<String>,
    forget: bool,
) -> CommandResult<Option<LeftView>> {
    crate::state::on_state(&app, move |state| {
        left_of(state, archive_id, (entry, name.as_deref()), forget)
    })
    .await
}
