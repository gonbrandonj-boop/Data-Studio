//! A scene's source project as a file: layouts 2 and 3 of `.shmodel`.
//!
//! The file is the history's log ([`super::history`]) and nothing else: `SHMODEL\0`, the layout's number, then
//! records framed as layout 1 frames them (length, CRC-32, bytes whose first names the record):
//! - `H`: the head, as JSON ([`Head`]). Once, first.
//! - `X`: a file that steps name by its SHA-256.
//! - `O`: a step, as JSON, after a word saying how many of the steps before it are kept.
//! - `D`: how many of the steps are in effect (a word).
//! - `C`: a checkpoint, as JSON: its number, its name and when it was made.
//! - `K`: a checkpoint let go (a word).
//! - `F` (layout 3): the numbers the scene gives from, as JSON ([`super::Numbering`]), for the step that follows.
//!
//! The log only grows, so a project is saved by adding the records made since the last save to the file's end
//! ([`entry`]), and a save that stops halfway leaves every earlier record whole.
//!
//! **What does not read ends the reading, and is said** ([`Read::unread`]); [`Read::good`] says where the records
//! that were read end. Four things are told apart, here and in [`super::history::History::from_log_through`]:
//! an end that is no whole record (the studio stopped while it wrote); a record that does not match its sum (the
//! file was damaged); a whole record that does not read or is of a kind this studio does not know (a later studio
//! wrote it); and a step that reads and can no longer be made. In each, everything before it opens, nothing after
//! it is made (every step builds on the one before), and the file is never written: what opened saves to a new
//! file.
//!
//! **Layouts.** Layout 1 ([`crate::edit::project`]) held one mesh and its steps. Layout 2 is the log above without
//! `F`: an object made after an undo took the number the undone one had. Layout 3 writes `F` before a step made
//! after an undo, so no number names two things, and holds the steps of M7.3. An earlier layout is read for good
//! by making, in memory, the log that makes the same thing ([`from_layout_1`]; a layout 2 log is read as it is) and
//! its file is not touched: what is saved is a new file in layout 3. A file of a later layout than this studio
//! knows is refused whole, in words.

use serde::{Deserialize, Serialize};

use super::history::{Entry, History, Step};
use super::mesh::{Blobs, MeshStep, blob, keep_blob};
use super::ops::SceneOp;
use crate::edit::project::{
    self as v1, FRAME, MAGIC, Next, Unread, Wrong, leading, next, no, record, word,
};
use crate::error::Result;

/// The layout this studio writes for scenes.
pub const VERSION: u32 = 3;
/// The scene layout before it: the same records without `F`.
pub const LAYOUT_2: u32 = 2;

/// What a project says of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub title: String,
    /// The studio that wrote it.
    pub studio: String,
    /// When it was started, in milliseconds since 1970.
    pub at: u64,
    /// Only in a file of steps a studio keeps while it works, never in a saved project: the project file those steps
    /// were last saved to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_of: Option<String>,
    /// Only in a file of kept steps too, and only of a scene with no project file it saves to: the folder its
    /// pictures are named from (the folder of the file it was opened from). A file without it reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_from: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Check {
    id: u32,
    name: String,
    at: u64,
}

/// A project as read.
#[derive(Debug, Clone)]
pub struct Read {
    pub head: Head,
    pub log: Vec<Entry>,
    pub blobs: Blobs,
    /// The layout the file is in.
    pub layout: u32,
    /// A record that was not whole: it and what follows it are not in `log`.
    pub unread: Option<Unread>,
    /// How many of the file's bytes are whole records: where a save adds its records.
    pub good: usize,
}

/// The first bytes of a project: its layout and its head.
pub fn start(head: &Head) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(head).map_err(|e| no(format!("its head: {e}")))?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&record(b'H', &[&json]));
    Ok(out)
}

/// The record of one entry of the log.
pub fn entry(entry: &Entry, blobs: &Blobs) -> Result<Vec<u8>> {
    Ok(match entry {
        Entry::Blob(name) => record(b'X', &[blob(blobs, name)?.as_slice()]),
        Entry::Step { keep, step } => {
            let json = serde_json::to_vec(step).map_err(|e| no(format!("a step: {e}")))?;
            record(b'O', &[&word(*keep)?, &json])
        }
        Entry::Done(n) => record(b'D', &[&word(*n)?]),
        Entry::Check { id, name, at } => {
            let check = Check {
                id: *id,
                name: name.clone(),
                at: *at,
            };
            let json = serde_json::to_vec(&check).map_err(|e| no(format!("a checkpoint: {e}")))?;
            record(b'C', &[&json])
        }
        Entry::Drop(id) => record(b'K', &[&id.to_le_bytes()]),
        Entry::Floor(from) => {
            let json = serde_json::to_vec(from).map_err(|e| no(format!("a numbering: {e}")))?;
            record(b'F', &[&json])
        }
    })
}

/// How many bytes the records of the entries from `from` on take, without making them.
pub fn added_len(history: &History, from: usize) -> Result<u64> {
    let mut len = 0u64;
    for e in history.log().iter().skip(from) {
        let body = match e {
            Entry::Blob(name) => blob(history.blobs(), name)?.len() as u64,
            // A step's text is made to be measured: it is small beside the files steps name.
            other => (entry(other, history.blobs())?.len() - FRAME - 1) as u64,
        };
        len = len.saturating_add(FRAME as u64 + 1 + body);
    }
    Ok(len)
}

/// The records of the entries from `from` on: what a save adds to a file that holds the ones before.
pub fn added(history: &History, from: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for e in history.log().iter().skip(from) {
        out.extend_from_slice(&entry(e, history.blobs())?);
    }
    Ok(out)
}

/// A project written whole.
pub fn whole(head: &Head, history: &History) -> Result<Vec<u8>> {
    let mut out = start(head)?;
    out.extend_from_slice(&added(history, 0)?);
    Ok(out)
}

/// The log that makes what a layout 1 project makes: its first file as the first object, then its steps on that
/// object's mesh, and as many of them in effect.
pub fn from_layout_1(project: &v1::Project) -> (Vec<Entry>, Blobs) {
    let mut blobs = Blobs::new();
    let base = keep_blob(&mut blobs, project.base.clone());
    let title = &project.head.title;
    let name = match title.rsplit(['/', '\\']).next() {
        Some(last) if !last.trim().is_empty() => last.trim(),
        _ => "Model",
    };
    let mut log = vec![
        Entry::Blob(base.clone()),
        Entry::Step {
            keep: 0,
            step: Step::Op {
                op: SceneOp::AddFile {
                    kind: project.head.kind,
                    name: name.chars().take(super::MOST_NAME).collect(),
                    from: title.clone(),
                    blob: base,
                },
            },
        },
    ];
    for (at, step) in project.steps.iter().enumerate() {
        let step = match step {
            v1::SourceStep::Reshape(edit) => MeshStep::Reshape { edit: *edit },
            v1::SourceStep::Edit(op) => MeshStep::Edit { op: op.clone() },
            v1::SourceStep::Replace { from, bytes } => {
                let blob = keep_blob(&mut blobs, bytes.clone());
                if !log.contains(&Entry::Blob(blob.clone())) {
                    log.push(Entry::Blob(blob.clone()));
                }
                MeshStep::Replace {
                    from: from.clone(),
                    blob,
                }
            }
        };
        log.push(Entry::Step {
            keep: at + 1,
            step: Step::Op {
                op: SceneOp::Mesh { object: 0, step },
            },
        });
    }
    // The first object is a step of its own, before the project's.
    log.push(Entry::Done(project.done + 1));
    (log, blobs)
}

fn read_1(bytes: &[u8]) -> Result<Read> {
    let read = v1::read(bytes)?;
    let (log, blobs) = from_layout_1(&read.project);
    Ok(Read {
        head: Head {
            title: read.project.head.title.clone(),
            studio: read.project.head.studio.clone(),
            at: read.project.head.at,
            kept_of: None,
            named_from: None,
        },
        log,
        blobs,
        layout: v1::VERSION,
        good: read.unread.as_ref().map_or(bytes.len(), |u| u.at as usize),
        unread: read.unread,
    })
}

/// The entry a whole record holds, or why it was not read.
fn entry_of(body: &[u8], blobs: &mut Blobs, layout: u32) -> std::result::Result<Entry, Wrong> {
    let rest = &body[1..];
    let short = |_| Wrong::Content("it ends before its number".to_owned());
    Ok(match body[0] {
        b'X' => Entry::Blob(keep_blob(blobs, rest.to_vec())),
        b'O' => {
            let (keep, json) = leading(rest).map_err(short)?;
            Entry::Step {
                keep,
                step: serde_json::from_slice(json).map_err(|e| Wrong::of_step(&e))?,
            }
        }
        b'D' => Entry::Done(leading(rest).map_err(short)?.0),
        b'C' => {
            let c: Check = serde_json::from_slice(rest)
                .map_err(|e| Wrong::Content(format!("a checkpoint: {e}")))?;
            Entry::Check {
                id: c.id,
                name: c.name,
                at: c.at,
            }
        }
        b'K' => Entry::Drop(leading(rest).map_err(short)?.0 as u32),
        b'F' if layout >= VERSION => Entry::Floor(
            serde_json::from_slice(rest)
                .map_err(|e| Wrong::Content(format!("a numbering: {e}")))?,
        ),
        other => {
            return Err(Wrong::Unknown(format!(
                "a record of the kind \"{}\"",
                other.escape_ascii()
            )));
        }
    })
}

fn read_2(rest: &[u8], len: usize, layout: u32) -> Result<Read> {
    let (head, mut rest) = match next(rest) {
        Next::Record(body, after) if body[0] == b'H' => (body, after),
        _ => return Err(no("its head is not whole")),
    };
    let head: Head =
        serde_json::from_slice(&head[1..]).map_err(|e| no(format!("its head: {e}")))?;
    let (mut log, mut blobs) = (Vec::new(), Blobs::new());
    // The head is record 1.
    let (mut at, mut unread) = (2usize, None);
    loop {
        let (body, after) = match next(rest) {
            Next::Record(body, after) => (body, after),
            Next::End => break,
            not => {
                let cut = matches!(not, Next::Cut);
                unread = Some(Unread::at(at, len - rest.len(), len, cut));
                break;
            }
        };
        match entry_of(body, &mut blobs, layout) {
            Ok(entry) => log.push(entry),
            Err(why) => {
                unread = Some(Unread::whole(at, len - rest.len(), len, why));
                break;
            }
        }
        rest = after;
        at += 1;
    }
    Ok(Read {
        head,
        log,
        blobs,
        layout,
        unread,
        good: len - rest.len(),
    })
}

/// Reads a project of layout 1, 2 or 3. Refused: bytes that are no project, one of a later layout, one whose head
/// is not whole. Not refused: a record that is not whole or does not read; it ends the reading and is named.
pub fn read(bytes: &[u8]) -> Result<Read> {
    let rest = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| no("the file is no source project of the studio"))?;
    let (version, rest) = rest
        .split_at_checked(4)
        .ok_or_else(|| no("it ends before its layout is named"))?;
    match u32::from_le_bytes([version[0], version[1], version[2], version[3]]) {
        v1::VERSION => read_1(bytes),
        layout @ (LAYOUT_2 | VERSION) => read_2(rest, bytes.len(), layout),
        newer if newer > VERSION => Err(no(format!(
            "it is in layout {newer}, written by a later studio; this one reads up to layout {VERSION}. Nothing \
             of it was changed"
        ))),
        other => Err(no(format!("layout {other} was never written by a studio"))),
    }
}

/// Where the first record of a project begins: after the name and the layout's number.
pub const FIRST_RECORD: usize = MAGIC.len() + 4;
const _: () = assert!(FRAME == 12);

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "kept_tests.rs"]
mod kept_tests;

#[cfg(test)]
#[path = "numbers_tests.rs"]
mod numbers_tests;
