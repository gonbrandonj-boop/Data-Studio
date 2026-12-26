//! A model's source project: the file its steps began on and every step made since, in order.
//!
//! One layout serves two uses. Written a record at a time as the steps are made, it is what a studio that stops
//! leaves behind; written whole, it is a `.shmodel` file somebody keeps. Either is read by [`read`], and what it
//! gives is made again by the same code that made the steps the first time: nothing in a project is believed, every
//! step is run.
//!
//! The file: `SHMODEL\0`, the layout's number, then records. A record is its length (8 bytes), the CRC-32 of its
//! bytes (4) and the bytes, whose first names what it is:
//! - `H`: the head, as JSON ([`Head`]). Once, first.
//! - `B`: the file the steps began on. Once, second; its SHA-256 is in the head.
//! - `S`: a step, as JSON, after a word saying how many of the steps before it are kept (a step made after an undo
//!   drops the undone ones).
//! - `R`: a mesh taken from a model file: the word of kept steps, the model file's name (a word, then UTF-8), the
//!   mesh.
//! - `D`: how many of the steps are in effect (a word). After a step, all of them are until a `D` says otherwise.
//! - `L`: the SHA-256 (32 bytes) of the file the document last put into its client's change list, when that is
//!   another than the one the steps began on. The last one stands. A project whose client holds that very file is
//!   brought back on the file its steps began on, which the project carries itself.
//!
//! A record that is not whole ends the reading, and what it is and where is said ([`Read::unread`]): an end that is
//! cut off (the studio stopped while it wrote), or a record that no longer matches its sum (the file was damaged
//! after it was written). So does a record that is whole and still does not read ([`Wrong`]): one whose content is
//! no step, or says what cannot be, and one of a kind this studio does not know. No record after it is read: every
//! step builds on the one before. What stood before it is a project, and the file is never written to.
//!
//! Layouts: this one is 1. A later studio that changes what a record holds takes the next number, keeps reading every
//! earlier one by turning its records into its own, and writes its own only; a file of a later layout than a studio
//! knows is refused in words, never guessed at. The record `L` was added to layout 1 before any studio that writes
//! it was given out: a file without one reads as before. So were the steps of the kinds M7.3 made (inset, bevel and
//! the others of `ops.rs`): a studio that does not know a step's kind stops at it and says which kind it is.

use serde::{Deserialize, Serialize};
use studio_base::crypto::sha256;

use super::ops::Op;
use super::{Kind, refuse};
use crate::error::Result;
use crate::legacy::convert::Reshape;

pub(crate) const MAGIC: &[u8; 8] = b"SHMODEL\0";
/// The layout this studio writes.
pub const VERSION: u32 = 1;
/// The most steps a project is read with: far above what a document keeps, so that a long history of undone steps
/// still reads.
const MOST_STEPS: usize = 100_000;
/// A model file's name is no longer than this.
const MOST_NAME: usize = 1024;
pub(crate) const FRAME: usize = 12;

/// What a project says of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub kind: Kind,
    /// The file's name in its client.
    pub title: String,
    /// The studio that wrote it.
    pub studio: String,
    /// The SHA-256 of the file the steps began on, in hex.
    pub base: String,
    /// When it was started, in milliseconds since 1970.
    pub at: u64,
}

/// One step of a project.
#[derive(Debug, Clone, PartialEq)]
pub enum SourceStep {
    Reshape(Reshape),
    /// The whole mesh taken from the model file `from`.
    Replace {
        from: String,
        bytes: Vec<u8>,
    },
    Edit(Op),
}

/// The steps that are JSON in the file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Plain {
    Reshape(Reshape),
    Edit(Op),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub head: Head,
    /// The file the steps began on.
    pub base: Vec<u8>,
    pub steps: Vec<SourceStep>,
    /// How many of the steps are in effect.
    pub done: usize,
    /// The SHA-256 of the file the document last put into its client's change list, when it put one there.
    pub listed: Option<[u8; 32]>,
}

/// The first record of a kept file that is not whole, and with it everything after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// Which record it is, counted from 1 (the head is the first).
    pub record: usize,
    /// Where it begins in the file.
    pub at: u64,
    /// How many bytes, from there to the file's end, were not read.
    pub bytes: u64,
    /// It ends before the length it names: the file's end is cut off. Otherwise it is all there and does not match
    /// its sum, or is whole and wrong in another way (`why`).
    pub cut: bool,
    /// The record is whole (all there, matching its sum) and still was not read: why.
    pub why: Option<Wrong>,
}

/// Why a whole record was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// What it holds does not read as what its kind holds, or says what cannot be.
    Content(String),
    /// It is a step, or a record, of a kind this studio does not know: a later studio wrote it. The kind's name.
    Unknown(String),
}

impl Wrong {
    /// What reading a step's text failed for: a kind of step this studio has no name for, or text that is no step.
    pub fn of_step(e: &serde_json::Error) -> Self {
        let said = e.to_string();
        match (said.strip_prefix("unknown variant `")).and_then(|rest| rest.split('`').next()) {
            Some(name) => Self::Unknown(format!("a step of the kind \"{name}\"")),
            None => Self::Content(format!("a step: {said}")),
        }
    }
}

impl Unread {
    /// The record at `at` of a file of `len` bytes.
    pub fn at(record: usize, at: usize, len: usize, cut: bool) -> Self {
        Self {
            record,
            at: at as u64,
            bytes: len.saturating_sub(at) as u64,
            cut,
            why: None,
        }
    }

    /// The whole record at `at` of a file of `len` bytes, which was not read for `why`.
    pub fn whole(record: usize, at: usize, len: usize, why: Wrong) -> Self {
        Self {
            why: Some(why),
            ..Self::at(record, at, len, false)
        }
    }

    /// What is wrong, where, and what follows from it.
    pub fn words(&self) -> String {
        let Self {
            record, at, bytes, ..
        } = self;
        let some = if *bytes == 1 { "byte" } else { "bytes" };
        if let Some(why) = &self.why {
            let rest = format!(
                "It and what follows it, {bytes} {some} to the file's end, were not read, and nothing after it was \
                 made, since every step builds on the one before. The file itself is as it was."
            );
            return match why {
                Wrong::Content(what) => format!(
                    "Record {record}, at byte {at}, is whole and does not read: {what}. {rest}"
                ),
                Wrong::Unknown(what) => format!(
                    "Record {record}, at byte {at}, is {what}, which this studio does not know: a later studio \
                     wrote it. {rest}"
                ),
            };
        }
        if self.cut {
            format!(
                "Record {record}, at byte {at}, is cut off: the last {bytes} {some} of the file are no whole record. \
                 The studio stopped while it wrote it, or the file was damaged there. What stood there was not read."
            )
        } else {
            format!(
                "Record {record}, at byte {at}, does not match its checksum: the file was damaged after it was \
                 written. The {bytes} {some} from there to its end were not read, and nothing after that record \
                 was made, since every step builds on the one before."
            )
        }
    }
}

/// A project as read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub project: Project,
    /// A record was not whole: it and what follows it are not in `project`.
    pub torn: bool,
    /// Which record that is, and where.
    pub unread: Option<Unread>,
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

static CRC: [u32; 256] = crc_table();

/// CRC-32 as zip and PNG count it.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, &b| {
        CRC[usize::from((crc as u8) ^ b)] ^ (crc >> 8)
    })
}

pub fn hex(sum: &[u8; 32]) -> String {
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

/// A record: its length, the CRC-32 of its bytes, then the kind `tag` and `parts` one after the other.
pub fn record(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let len = 1 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut body = Vec::with_capacity(len);
    body.push(tag);
    parts.iter().for_each(|p| body.extend_from_slice(p));
    let mut out = Vec::with_capacity(FRAME + len);
    out.extend_from_slice(&(len as u64).to_le_bytes());
    out.extend_from_slice(&crc32(&body).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub(crate) fn word(n: usize) -> Result<[u8; 4]> {
    u32::try_from(n)
        .map(u32::to_le_bytes)
        .map_err(|_| refuse("A project holds no more than 4,294,967,295 of anything"))
}

/// The first bytes of a project: its layout, its head and the file its steps begin on. `head.base` is set here.
pub fn start(head: &Head, base: &[u8]) -> Result<Vec<u8>> {
    let head = Head {
        base: hex(&sha256(base)),
        ..head.clone()
    };
    let json = serde_json::to_vec(&head).map_err(|e| refuse(format!("The project's head: {e}")))?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&record(b'H', &[&json]));
    out.extend_from_slice(&record(b'B', &[base]));
    Ok(out)
}

/// The record of `step`, made after the first `keep` steps.
pub fn step(keep: usize, step: &SourceStep) -> Result<Vec<u8>> {
    let keep = word(keep)?;
    let plain = |p: &Plain| {
        serde_json::to_vec(p).map_err(|e| refuse(format!("A step of the project: {e}")))
    };
    Ok(match step {
        SourceStep::Reshape(edit) => record(b'S', &[&keep, &plain(&Plain::Reshape(*edit))?]),
        SourceStep::Edit(op) => record(b'S', &[&keep, &plain(&Plain::Edit(op.clone()))?]),
        SourceStep::Replace { from, bytes } => {
            record(b'R', &[&keep, &word(from.len())?, from.as_bytes(), bytes])
        }
    })
}

/// The record that says `done` of the steps are in effect.
pub fn done(done: usize) -> Result<Vec<u8>> {
    Ok(record(b'D', &[&word(done)?]))
}

/// The record that says the document put the file of the SHA-256 `sha` into its client's change list.
pub fn listed(sha: &[u8; 32]) -> Vec<u8> {
    record(b'L', &[sha])
}

/// A project written whole.
pub fn whole(project: &Project) -> Result<Vec<u8>> {
    let mut out = start(&project.head, &project.base)?;
    for (at, s) in project.steps.iter().enumerate() {
        out.extend_from_slice(&step(at, s)?);
    }
    out.extend_from_slice(&done(project.done)?);
    if let Some(sha) = &project.listed {
        out.extend_from_slice(&listed(sha));
    }
    Ok(out)
}

/// What stands next in a file's bytes.
pub(crate) enum Next<'a> {
    /// A whole record, and what follows it.
    Record(&'a [u8], &'a [u8]),
    /// Nothing more.
    End,
    /// Bytes that end before the record they begin does.
    Cut,
    /// A record that is all there and does not match its sum, or holds nothing.
    Damaged,
}

pub(crate) fn next(bytes: &[u8]) -> Next<'_> {
    if bytes.is_empty() {
        return Next::End;
    }
    let Some((head, rest)) = bytes.split_at_checked(FRAME) else {
        return Next::Cut;
    };
    let mut len = [0u8; 8];
    len.copy_from_slice(&head[..8]);
    let sum = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
    let whole = usize::try_from(u64::from_le_bytes(len))
        .ok()
        .and_then(|len| rest.split_at_checked(len));
    match whole {
        None => Next::Cut,
        Some((body, rest)) if !body.is_empty() && crc32(body) == sum => Next::Record(body, rest),
        Some(_) => Next::Damaged,
    }
}

/// The next record when it is whole.
fn record_of(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    match next(bytes) {
        Next::Record(body, rest) => Some((body, rest)),
        _ => None,
    }
}

pub(crate) fn no(what: impl std::fmt::Display) -> crate::error::FormatError {
    refuse(format!("The source project does not read: {what}"))
}

/// A word at the start of `body`, and the rest.
pub(crate) fn leading(body: &[u8]) -> Result<(usize, &[u8])> {
    let (w, rest) = body
        .split_at_checked(4)
        .ok_or_else(|| no("a record ends before its number"))?;
    Ok((u32::from_le_bytes([w[0], w[1], w[2], w[3]]) as usize, rest))
}

/// The step of a record `S` or `R` and how many steps before it are kept, or why the record does not read.
fn step_of(tag: u8, body: &[u8]) -> std::result::Result<(usize, SourceStep), Wrong> {
    let short = |_| Wrong::Content("it ends before its number".to_owned());
    let content = |what: &str| Wrong::Content(what.to_owned());
    let (keep, rest) = leading(body).map_err(short)?;
    let step = match tag {
        b'S' => match serde_json::from_slice(rest).map_err(|e| Wrong::of_step(&e))? {
            Plain::Reshape(edit) => SourceStep::Reshape(edit),
            Plain::Edit(op) => SourceStep::Edit(op),
        },
        _ => {
            let (len, rest) = leading(rest).map_err(short)?;
            let (name, bytes) = rest
                .split_at_checked(len)
                .filter(|_| len <= MOST_NAME)
                .ok_or_else(|| content("a model file's name is cut off"))?;
            SourceStep::Replace {
                from: String::from_utf8(name.to_vec())
                    .map_err(|_| content("a model file's name is no text"))?,
                bytes: bytes.to_vec(),
            }
        }
    };
    Ok((keep, step))
}

/// Reads a project. Refused: bytes that are no project, one of a layout this studio does not know, one whose head
/// or first file is missing or not whole, a record that says what cannot be. Not refused: an end that is not whole.
pub fn read(bytes: &[u8]) -> Result<Read> {
    let rest = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| no("the file is no source project of the studio"))?;
    let (version, rest) = rest
        .split_at_checked(4)
        .ok_or_else(|| no("it ends before its layout is named"))?;
    let version = u32::from_le_bytes([version[0], version[1], version[2], version[3]]);
    match version {
        VERSION => read_1(rest, bytes.len()),
        newer if newer > VERSION => Err(no(format!(
            "it is in layout {newer}, written by a later studio; this one reads up to layout {VERSION}"
        ))),
        other => Err(no(format!("layout {other} was never written by a studio"))),
    }
}

/// The records of layout 1.
fn read_1(rest: &[u8], len: usize) -> Result<Read> {
    let (head, rest) = record_of(rest)
        .filter(|(body, _)| body[0] == b'H')
        .ok_or_else(|| no("its head is not whole"))?;
    let head: Head =
        serde_json::from_slice(&head[1..]).map_err(|e| no(format!("its head: {e}")))?;
    let (base, mut rest) = record_of(rest)
        .filter(|(body, _)| body[0] == b'B')
        .ok_or_else(|| no("the file its steps began on is not whole"))?;
    let base = base[1..].to_vec();
    if hex(&sha256(&base)) != head.base {
        return Err(no(
            "the file its steps began on is not the one its head names",
        ));
    }
    let (mut steps, mut done, mut listed) = (Vec::new(), 0usize, None);
    // The head and the first file are records 1 and 2.
    let (mut record, mut unread) = (3usize, None);
    loop {
        let (body, after) = match next(rest) {
            Next::Record(body, after) => (body, after),
            Next::End => break,
            not => {
                let cut = matches!(not, Next::Cut);
                unread = Some(Unread::at(record, len - rest.len(), len, cut));
                break;
            }
        };
        // A whole record that does not read ends the reading there, as one that is not whole does: what stood
        // before it is a project, and nothing after it is made.
        let mut taken = || -> std::result::Result<(), Wrong> {
            match body[0] {
                tag @ (b'S' | b'R') => {
                    let (keep, step) = step_of(tag, &body[1..])?;
                    if keep > steps.len() || keep >= MOST_STEPS {
                        return Err(Wrong::Content(format!(
                            "a step follows {keep} others where {} stand",
                            steps.len()
                        )));
                    }
                    steps.truncate(keep);
                    steps.push(step);
                    done = steps.len();
                }
                b'D' => {
                    let (n, _) = leading(&body[1..])
                        .map_err(|_| Wrong::Content("it ends before its number".to_owned()))?;
                    if n > steps.len() {
                        return Err(Wrong::Content(format!(
                            "{n} steps are said to be in effect of {}",
                            steps.len()
                        )));
                    }
                    done = n;
                }
                b'L' => {
                    let sha: [u8; 32] = (body[1..].try_into()).map_err(|_| {
                        Wrong::Content(
                            "a record of what went into the change list is no SHA-256".to_owned(),
                        )
                    })?;
                    listed = Some(sha);
                }
                other => {
                    return Err(Wrong::Unknown(format!(
                        "a record of the kind \"{}\"",
                        other.escape_ascii()
                    )));
                }
            }
            Ok(())
        };
        if let Err(why) = taken() {
            unread = Some(Unread::whole(record, len - rest.len(), len, why));
            break;
        }
        rest = after;
        record += 1;
    }
    Ok(Read {
        project: Project {
            head,
            base,
            steps,
            done,
            listed,
        },
        torn: unread.is_some(),
        unread,
    })
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
