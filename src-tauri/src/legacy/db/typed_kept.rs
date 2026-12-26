//! Values typed for the server's database and not sent yet (a monster's EXP, gold and drop places), kept in the
//! client's own place on the disk so that a studio that stops loses none of them: one file per client, written whole
//! on every change, removed when none waits.
//!
//! The studio keeps them as the window gives them and reads nothing into them. What comes back is checked by the
//! window as a file's content is (`serverDrafts.ts`, `draftsFromKept`), comes back as typed and waiting, and is sent
//! by nothing but a review's plan ([`super::review`]).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;

use crate::error::{CommandError, CommandResult};
use crate::legacy::changes;
use crate::state::AppState;

/// The file's name in the client's place.
const FILE: &str = "server-typed.json";
/// The form of the file this studio writes; another is not read.
const VERSION: u32 = 1;
/// The most the values typed for one client may take, in bytes; more is refused, and said.
const MOST: usize = 4 << 20;

#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// When it was written, in milliseconds since 1970.
    at_ms: u64,
    /// The window's list of them, by monster.
    drafts: serde_json::Value,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

fn io(path: &std::path::Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", path.display()))
}

fn path_of(state: &AppState, archive_id: u64) -> CommandResult<PathBuf> {
    let archive = state.archive(archive_id)?;
    Ok(changes::work_of(state, &archive)?.join(FILE))
}

/// Keeps `kept`, the values typed for the server of the client `archive_id` as the window lists them (a JSON object),
/// in place of what was kept before; `None`: none waits any more, and the file goes.
pub(crate) fn keep(state: &AppState, archive_id: u64, kept: Option<&str>) -> CommandResult<()> {
    let path = path_of(state, archive_id)?;
    let Some(text) = kept else {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(&path, e)),
            _ => Ok(()),
        };
    };
    if text.len() > MOST {
        return Err(refuse(format!(
            "more than {} MiB of them wait: save or drop some in Review changes",
            MOST >> 20
        )));
    }
    let drafts: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| refuse(format!("they are not a list of values ({e})")))?;
    if !drafts.is_object() {
        return Err(refuse("they are not a list of values by monster"));
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
    }
    let file = Kept {
        version: VERSION,
        at_ms: crate::project::now_ms(),
        drafts,
    };
    write_atomically(&path, &serde_json::to_vec(&file)?)?;
    Ok(())
}

/// Sets a file that was not read aside under another name, so the next [`keep`] writes over nothing: the words
/// that name it, for the refusal.
fn aside(path: &std::path::Path, why: &str) -> CommandError {
    let kept = path.with_file_name(format!(
        "server-typed.unread-{}.json",
        crate::project::now_ms()
    ));
    match std::fs::rename(path, &kept) {
        Ok(()) => refuse(format!("{why}. It is kept, unread, as {}", kept.display())),
        Err(e) => refuse(format!(
            "{why}. It could not be set aside ({e}), and the next value typed for the server replaces it: {}",
            path.display()
        )),
    }
}

/// What [`keep`] left for the client `archive_id`, as the window gave it; `None`: nothing was left. A file that is
/// not one of this studio's, or is larger than any it writes, is refused in words and set aside under another name:
/// it is never read, and never written over.
pub(crate) fn found(state: &AppState, archive_id: u64) -> CommandResult<Option<String>> {
    let path = path_of(state, archive_id)?;
    let size = match std::fs::metadata(&path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(&path, e)),
    };
    // The file's own head and the text's escapes are in it too.
    if size > 2 * MOST as u64 {
        return Err(aside(
            &path,
            "the file of values typed for the server is larger than any the studio writes, so it was not read",
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| io(&path, e))?;
    let kept = match serde_json::from_slice::<Kept>(&bytes) {
        Ok(kept) if kept.version == VERSION && kept.drafts.is_object() => kept,
        Ok(kept) => {
            let why = format!(
                "the file of values typed for the server is of another form (version {}), so it was not read",
                kept.version
            );
            return Err(aside(&path, &why));
        }
        Err(e) => {
            let why = format!("the file of values typed for the server does not read ({e})");
            return Err(aside(&path, &why));
        }
    };
    Ok(Some(serde_json::to_string(&kept.drafts)?))
}
