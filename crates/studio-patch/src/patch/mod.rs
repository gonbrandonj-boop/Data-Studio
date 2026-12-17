//! A patch of an old client: the file EP4's `Updater.exe` downloads as
//! `ps%.4u.patch`, a ZIP holding exactly `update.sah` and `update.saf` at its root, in
//! EP4's layout (version 0, an unnamed top folder) with only the files it adds or replaces: a patch cannot delete a
//! file. The studio writes it Stored and reads Stored and Deflate (the old tools' Ionic.Zip writes Deflate).
//! Nothing past 4 GiB: the ZIP64 form is neither written nor read.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use sha2::{Digest, Sha256};

use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, fold};
use crate::fileio::read_exact_at;
use crate::sah::build::{PIECE, Sink, Written};
use crate::sah::encryption::saf::SafCrypt;
use crate::sah::saf_store::Store;
use crate::sah::{Folder, MAX_INDEX_BYTES, Sah, SahFile, SahKey, name_hash, name_text};

mod write;
mod zip;

#[cfg(test)]
mod tests;

pub use write::{write_new, write_new_with_keys};
pub use zip::Crc;

/// The two entries a patch holds, in the order Ionic.Zip writes them (v2.2 `Save_Patch`).
pub const SAH: &str = "update.sah";
pub const SAF: &str = "update.saf";
/// The highest number `ps` and four digits name.
pub const MAX_NUMBER: u32 = 9999;
/// Windows: others may read the patch while it is open, and neither write, move nor delete it.
const SHARE_READ: u32 = 1;

/// The file name of patch `number`: `ps` and four digits (more when it needs them), as the updater asks for it.
pub fn file_name(number: u32) -> String {
    format!("ps{number:04}.patch")
}

/// The number a patch's file name gives (`ps<digits>.patch`, any letter case; the 2011 tool writes no leading zeros).
pub fn number_of(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let digits = lower.strip_prefix("ps")?.strip_suffix(".patch")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// What is wrong with a name a patch holds (a ZIP entry's, or a path in its `update.sah`), in the words of its
/// refusal; `None` when none of these: key material by its name alone (a `.key`, `.p8` or `.dpapi` file: the studio's guard's
/// names), checked first so its words never show it; a part `..` or `.`;
/// a drive or a root.
fn name_problem(name: &[u8]) -> Option<&'static str> {
    let parts: Vec<&[u8]> = name.split(|&b| b == b'\\' || b == b'/').collect();
    let read: Vec<Vec<u8>> = parts.iter().copied().map(as_windows_reads).collect();
    // Windows drops an empty, `.` or dots-and-spaces part after a name, so `x.key\` is `x.key` (t10-fix1-review n1).
    let last = (read.iter().rev().find(|p| !p.is_empty())).map_or(&[][..], Vec::as_slice);
    let key_file = [".key", ".p8", ".dpapi"]
        .iter()
        .any(|end| last.ends_with(end.as_bytes()));
    if key_file {
        return Some(KEY_MATERIAL);
    }
    if parts.iter().any(|p| *p == b".." || *p == b".") {
        return Some("a name with .. or . in it, which leads out of the folder it lands in");
    }
    if matches!(name.first(), Some(b'\\' | b'/')) || name.contains(&b':') {
        return Some("a drive or root name");
    }
    None
}

/// A part of a name as Windows reads it, the studio's guard's rule: a stream after `:` and
/// trailing dots and spaces dropped, in lower case.
fn as_windows_reads(part: &[u8]) -> Vec<u8> {
    let part = part.split(|&b| b == b':').next().unwrap_or_default();
    let end = (part.iter())
        .rposition(|&b| b != b'.' && b != b' ')
        .map_or(0, |at| at + 1);
    part[..end].to_ascii_lowercase()
}

const KEY_MATERIAL: &str = "a name of key material (a .key, .p8 or .dpapi file)";

/// `why` with the name it is about; a name of key material is never shown.
fn described(name: &[u8], why: &str) -> String {
    match why == KEY_MATERIAL {
        true => why.to_owned(),
        false => format!("{why}: {}", decode_ansi(name)),
    }
}

fn refused(why: String) -> FormatError {
    FormatError::invalid(why)
}

/// An opened patch: its `update.sah`, and its `update.saf` read through one handle, which no other program may write
/// while the patch is open. Every byte is checked against its CRC-32 when it opens.
pub struct Patch {
    pub index: Sah,
    /// Whether an entry is Deflate (an old tool's patch): its `update.saf` was inflated into a temporary file.
    pub deflated: bool,
    /// The SHA-256 of the whole `.patch` file as it was read.
    pub sha256: [u8; 32],
    /// `update.saf` within the file read (or the file it was inflated into).
    body: Body,
    /// Its recipes, when it was opened with keys that have them ([`Patch::open_with_keys`]).
    crypt: Option<SafCrypt>,
    /// Stops its reads through a recipe once set ([`Patch::set_cancel`]).
    cancel: Option<std::sync::Arc<AtomicBool>>,
}

/// `update.saf`'s bytes: `len` of them from `at` in `file`. Read only.
struct Body {
    file: File,
    at: u64,
    len: u64,
}

impl Store for Body {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, pos: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let inside = pos
            .checked_add(buf.len() as u64)
            .is_some_and(|end| end <= self.len);
        if !inside {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "past the end of update.saf",
            ));
        }
        read_exact_at(&self.file, self.at + pos, buf)
    }

    fn write_at(&self, _: u64, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::other("a patch is not written in place"))
    }
}

impl Patch {
    /// Opens the patch at `path`. Refused, in words, when it is not exactly a ZIP of `update.sah` and `update.saf`
    /// (an extra entry, a name with `..`, a drive or root, key material), when an entry is encrypted, compressed with
    /// another method than Stored or Deflate, or does not give its CRC-32, and when its `update.sah` is not plain, has a
    /// named top folder, or names a file past its `update.saf` or a name of those kinds.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_keys(path, &[])
    }

    /// [`Self::open`] of a patch protected by its own server's keys: its `update.sah` opened with the first of `keys`
    /// that opens it ([`Sah::parse_with_keys`]), its `update.saf` read through their recipes for a data.saf or its
    /// entries ([`SafCrypt`]).
    pub fn open_with_keys(path: &Path, keys: &[SahKey]) -> Result<Self> {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ)
            .open(path)
            .map_err(|e| FormatError::io(path, e))?;
        Self::read(file, path, keys)
    }

    fn read(file: File, path: &Path, keys: &[SahKey]) -> Result<Self> {
        // One script host child for the open: its index and its update.saf's recipes.
        let _host = studio_script::host_scope();
        let len = file.metadata().map_err(|e| FormatError::io(path, e))?.len();
        if len > u64::from(u32::MAX) {
            return Err(refused(
                "it is over 4 GiB: such a ZIP needs the ZIP64 form, which EP4's updater is not known to read, so the \
                 studio does not read it"
                    .to_owned(),
            ));
        }
        let sha256 = hashed(&file, len)?;
        let entries = zip::entries(&file, len)?;
        let [sah, saf] = the_two(&entries)?;
        if u64::from(sah.size) > MAX_INDEX_BYTES {
            return Err(refused(format!(
                "its update.sah is {} bytes: an index above 32 MiB is not read",
                sah.size
            )));
        }
        let mut bytes = Vec::with_capacity(sah.size as usize);
        zip::data(&file, sah, SAH, &mut |piece| {
            bytes.extend_from_slice(piece);
            Ok(())
        })?;
        let index = match keys.is_empty() {
            true => Sah::parse(&bytes),
            false => Sah::parse_for_saf(&bytes, keys, u64::from(saf.size), &Default::default()),
        }
        .map_err(|e| refused(format!("its update.sah does not read: {e}")))?;
        let (file, at) = match saf.method {
            zip::STORED => {
                zip::data(&file, saf, SAF, &mut |_| Ok(()))?;
                (file, saf.data)
            }
            _ => (inflated(&file, saf)?, 0),
        };
        let body = Body {
            file,
            at,
            len: u64::from(saf.size),
        };
        let crypt = SafCrypt::attach(&index, keys, &body)
            .map_err(|why| refused(format!("its update.saf does not open: {why}")))?;
        checked(&index, crypt.as_ref().map_or(body.len, |c| c.len(&body)))?;
        Ok(Self {
            index,
            deflated: entries.iter().any(|e| e.method == zip::DEFLATE),
            sha256,
            body,
            crypt,
            cancel: None,
        })
    }

    /// Gives `sink` the bytes of `file` (one of [`Sah::files`] of [`Self::index`]), a [`PIECE`] at a time.
    /// Through its recipes when it has them: an entry's plain bytes, whole for a per-entry recipe.
    pub fn pieces(&self, file: &SahFile, sink: &mut Sink<'_>) -> Result<()> {
        let _cancel = self
            .cancel
            .as_ref()
            .map(crate::sah::encryption::cancel_scope);
        let unread = |why: String| refused(format!("its update.saf could not be read: {why}"));
        if let Some(c) = self.crypt.as_ref().filter(|c| c.per_entry()) {
            let plain = c
                .read(&self.body, file.offset, u64::from(file.size))
                .map_err(unread)?;
            // A patch would write it as long as it decoded: refused when nothing states that length.
            if let Some(why) = c.unconfirmed(file.offset, u64::from(file.size)) {
                return Err(refused(format!("an entry of its update.saf: {why}")));
            }
            return sink(&plain);
        }
        let mut done = 0u32;
        while done < file.size {
            let piece = (file.size - done).min(PIECE as u32);
            let at = file.offset + u64::from(done);
            let buf = match &self.crypt {
                Some(c) => c
                    .read_stored(&self.body, at, u64::from(piece))
                    .map_err(unread)?,
                None => {
                    let mut buf = vec![0u8; piece as usize];
                    self.body
                        .read_at(at, &mut buf)
                        .map_err(|e| unread(e.to_string()))?;
                    buf
                }
            };
            sink(&buf)?;
            done += piece;
        }
        Ok(())
    }
}

/// The SHA-256 of the `len` bytes of `file`.
fn hashed(file: &File, len: u64) -> Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; PIECE];
    let mut done = 0u64;
    while done < len {
        let piece = (len - done).min(PIECE as u64) as usize;
        read_exact_at(file, done, &mut buf[..piece])
            .map_err(|e| refused(format!("it could not be read: {e}")))?;
        hasher.update(&buf[..piece]);
        done += piece as u64;
    }
    Ok(hasher.finalize().into())
}

/// `update.sah` and `update.saf` of the ZIP's `entries`, each once and nothing else, each Stored or Deflate and not
/// encrypted. Names of the kinds [`name_problem`] gives are refused first, each in its words.
fn the_two(entries: &[zip::Entry]) -> Result<[&zip::Entry; 2]> {
    if let Some((e, why)) = (entries.iter()).find_map(|e| name_problem(&e.name).map(|why| (e, why)))
    {
        return Err(refused(format!(
            "it holds an entry with {}",
            described(&e.name, why)
        )));
    }
    let named = |want: &str| -> Vec<&zip::Entry> {
        (entries.iter())
            .filter(|e| e.name.eq_ignore_ascii_case(want.as_bytes()))
            .collect()
    };
    let (sah, saf) = (named(SAH), named(SAF));
    let others: Vec<String> = (entries.iter())
        .filter(|e| {
            !e.name.eq_ignore_ascii_case(SAH.as_bytes())
                && !e.name.eq_ignore_ascii_case(SAF.as_bytes())
        })
        .map(|e| decode_ansi(&e.name))
        .collect();
    if !others.is_empty() {
        return Err(refused(format!(
            "it holds {} entries besides update.sah and update.saf ({}): a patch holds those two only",
            others.len(),
            others.join(", ")
        )));
    }
    let [sah, saf] = match (sah.as_slice(), saf.as_slice()) {
        ([sah], [saf]) => [*sah, *saf],
        _ => {
            return Err(refused(format!(
                "it holds update.sah {} times and update.saf {} times: a patch holds each once",
                sah.len(),
                saf.len()
            )));
        }
    };
    for (entry, name) in [(sah, SAH), (saf, SAF)] {
        if entry.flags & zip::ENCRYPTED != 0 {
            return Err(refused(format!(
                "its {name} is encrypted: a patch is never encrypted"
            )));
        }
        match entry.method {
            zip::STORED if entry.packed != entry.size => {
                return Err(refused(format!(
                    "its {name} is Stored, but its two sizes differ: the file is damaged"
                )));
            }
            zip::STORED | zip::DEFLATE => {}
            method => {
                return Err(refused(format!(
                    "its {name} is compressed with ZIP method {method}: the studio reads Stored and Deflate only"
                )));
            }
        }
    }
    Ok([sah, saf])
}

/// Refuses an `update.sah` that is not EP4's plain form with an unnamed top folder, that names a file past the
/// `saf_len` bytes of its `update.saf`, or a file or folder with a name [`name_problem`] refuses.
fn checked(index: &Sah, saf_len: u64) -> Result<()> {
    if let Some(reason) = index
        .read_only_reason()
        .or_else(|| index.protection_words())
    {
        return Err(refused(format!(
            "its update.{}: a patch's index is plain",
            reason.trim_start_matches("data.")
        )));
    }
    let root = name_text(&index.root.name);
    if !root.is_empty() {
        return Err(refused(format!(
            "its update.sah names its top folder {}: a patch in EP4's form leaves it unnamed",
            decode_ansi(root)
        )));
    }
    index.check_within(saf_len).map_err(|e| {
        refused(format!(
            "its update.sah names a file past its update.saf: {e}"
        ))
    })?;
    fn walk(folder: &Folder, prefix: &[u8], out: &mut Vec<Vec<u8>>) {
        for child in &folder.folders {
            let path = [prefix, name_text(&child.name)].concat();
            out.push(path.clone());
            walk(child, &[path.as_slice(), b"\\"].concat(), out);
        }
    }
    let files: Vec<Vec<u8>> = index.files().into_iter().map(|(name, _)| name).collect();
    let mut names = files.clone();
    walk(&index.root, b"", &mut names);
    if let Some((name, why)) = (names.iter()).find_map(|n| name_problem(n).map(|why| (n, why))) {
        return Err(refused(format!(
            "its update.sah holds {}",
            described(name, why)
        )));
    }
    // Of two files of one folder whose names hash alike the game keeps one; applied, both would be kept.
    let mut keys = HashMap::new();
    for path in &files {
        let at = path.iter().rposition(|&b| b == b'\\');
        let (folder, name) =
            at.map_or((&path[..0], &path[..]), |at| (&path[..at], &path[at + 1..]));
        if let Some(twin) = keys.insert((fold(folder), name_hash(name)), path) {
            return Err(refused(format!(
                "its update.sah holds {} and {}, which the game would read as one file (their names hash alike)",
                decode_ansi(twin),
                decode_ansi(path)
            )));
        }
    }
    Ok(())
}

/// The Deflate `update.saf` of an old tool's patch, inflated into a temporary file that goes when it is closed.
fn inflated(file: &File, saf: &zip::Entry) -> Result<File> {
    let temp = tempfile::tempfile().map_err(|e| FormatError::io(std::env::temp_dir(), e))?;
    let io = |e| FormatError::io(std::env::temp_dir(), e);
    let mut out = BufWriter::with_capacity(PIECE, &temp);
    zip::data(file, saf, SAF, &mut |piece| {
        out.write_all(piece).map_err(io)
    })?;
    out.flush().map_err(io)?;
    drop(out);
    Ok(temp)
}

/// A Cancel after `files` files: the `.part` file goes with its handle.
fn stopped(files: usize) -> Written {
    Written {
        files,
        bytes: 0,
        cancelled: true,
    }
}
