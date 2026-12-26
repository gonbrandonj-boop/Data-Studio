//! New pairs: an old client rebuilt ([`rebuilt`]), a folder of files built
//! ([`of_files`]), an empty client ([`empty`]). [`write_pair`] writes one into a folder that holds no `data.sah` or
//! `data.saf`, through temporary files there, reads both back whole, then renames them into place: never over a file,
//! and a failure or a Cancel leaves the folder as it was. A process killed while it writes leaves its two `.part` files,
//! named by the build's token; killed between the two renames, it leaves a lone `data.saf`, which the next build names and keeps. Each file is written and read back a
//! piece at a time ([`PIECE`]). A rebuilt client is only read.

use std::collections::HashMap;
use std::io::{BufWriter, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, fold, name_problem};

use super::{Folder, MAX_INDEX_BYTES, Saf, Sah, SahFile, name_hash, name_text};

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;

/// The most files the game reads from one index.
const MAX_FILES: usize = 100_000;
/// An empty free list, as EP6's compact client and EP8's layout have it: a count of 0, then a last dword of 0.
const EMPTY_FREE_LIST: [u8; 8] = [0; 8];

/// What [`write_pair`] is doing: each file is written, then read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Writing,
    ReadingBack,
}

/// What [`write_pair`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// Files written (when cancelled: before the Cancel; none of them is kept).
    pub files: usize,
    pub bytes: u64,
    pub cancelled: bool,
}

/// How many bytes of a file are written, or read back, at a time.
pub const PIECE: usize = 1 << 20;

/// What a source gives a file's bytes to, a piece at a time ([`write_pair`]).
pub type Sink<'a> = dyn FnMut(&[u8]) -> Result<()> + 'a;

/// Gives `sink` the `size` bytes of `saf` from `offset`, a [`PIECE`] at a time (an entry of a per-entry recipe: its
/// plain bytes, whole). Refused for an entry whose plain size is not confirmed: a new archive would rely on it.
pub fn pieces_of_saf(saf: &Saf, offset: u64, size: u32, sink: &mut Sink<'_>) -> Result<()> {
    // An entry of a per-entry recipe opens only whole, and its plain bytes need not be `size` long.
    if saf.crypt().is_some_and(|c| c.per_entry()) {
        let plain = saf.read(offset, size)?;
        if let Some(why) = saf.unconfirmed(offset, size)? {
            return Err(FormatError::invalid(format!(
                "the entry at offset {offset}: {why}, so it is not written into another archive"
            )));
        }
        return sink(&plain);
    }
    let mut done = 0u32;
    while done < size {
        let piece = (size - done).min(PIECE as u32);
        sink(&saf.read(offset + u64::from(done), piece)?)?;
        done += piece;
    }
    Ok(())
}

/// Gives `sink` the bytes of `file`, opened by `path`, a [`PIECE`] at a time.
pub fn pieces_of_file(mut file: std::fs::File, path: &Path, sink: &mut Sink<'_>) -> Result<()> {
    let mut piece = vec![0u8; PIECE];
    loop {
        match file.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(n) => sink(&piece[..n])?,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(FormatError::io(path, e)),
        }
    }
}

/// A new token for a build's `.part` files: `studio-` and 16 random hexadecimal digits.
pub fn new_token() -> Result<String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes)
        .map_err(|e| FormatError::invalid(format!("no random token: {e}")))?;
    Ok(format!(
        "studio-{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ))
}

/// Whether `token` is of [`new_token`]'s form, the only one that names a build's `.part` files:
/// `studio-` and 16 lowercase hexadecimal digits.
pub fn is_token(token: &str) -> bool {
    token.strip_prefix("studio-").is_some_and(|hex| {
        hex.len() == 16 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Refuses a token that is not [`is_token`]: it becomes part of two file names.
fn check_token(token: &str) -> Result<()> {
    if is_token(token) {
        Ok(())
    } else {
        Err(FormatError::invalid(format!("{token:?} is no build token")))
    }
}

/// The two `.part` files of the build with `token` in `out`, as [`write_pair`] names them.
pub fn parts_of(out: &Path, token: &str) -> [PathBuf; 2] {
    ["data.saf", "data.sah"].map(|pair| out.join(format!("{pair}.{token}.part")))
}

/// An index with no file in the layout of EP4 to EP6 (version 0, an empty root) or of EP8 (`ep8`: version 1, the root
/// `data`), as the samples have them: plain, the 40 reserved bytes zero, an empty free list.
pub fn empty(ep8: bool) -> Sah {
    Sah {
        version: u32::from(ep8),
        reserved: [0; 40],
        root: Folder {
            name: if ep8 { b"data\0".to_vec() } else { vec![0] },
            files: Vec::new(),
            folders: Vec::new(),
        },
        tail: EMPTY_FREE_LIST.to_vec(),
        keyed: None,
        protection: None,
    }
}

/// The index of a folder's `files` (each its path below the folder, ANSI parts split by `\`, and its size) in
/// [`empty`]'s layout, each in its folder in the order given, its last dword 0 (as EP6's and EP8's), laid out
/// ([`laid_out`]). Folders whose names differ only in letter case are one folder, as the game reads them. Refused
/// before anything is written: a path the game skips with EP8's `data\` in front, and
/// two files of one folder whose names have the same hash, as the game would keep the later for both
/// ([`name_hash`]).
pub fn of_files(files: &[(Vec<u8>, u64)], ep8: bool) -> Result<Sah> {
    let mut index = empty(ep8);
    // The game's key of a file: its folder's path folded, and its name's hash; with the path that holds it.
    let mut keys: HashMap<(Vec<u8>, u32), &[u8]> = HashMap::new();
    for (path, size) in files {
        let full = if ep8 {
            [b"data\\", path.as_slice()].concat()
        } else {
            path.clone()
        };
        if name_problem(&full).is_some() {
            return Err(FormatError::invalid(format!(
                "{} is a path the game skips: at most 240 bytes and 32 parts, EP8's data\\ in front counted, and no \
                 name Windows reserves. Shorten or rename it, then build again. Nothing was written.",
                decode_ansi(&full)
            )));
        }
        let size = u32::try_from(*size).map_err(|_| {
            FormatError::invalid(format!(
                "{} is {size} bytes: an old client holds no file above 4 GiB",
                decode_ansi(path)
            ))
        })?;
        let mut parts: Vec<&[u8]> = path.split(|&b| b == b'\\').collect();
        let name = parts.pop().unwrap_or_default();
        let parent = &path[..path.len() - name.len()];
        if let Some(twin) = keys.insert((fold(parent), name_hash(name)), path) {
            return Err(FormatError::invalid(format!(
                "{} and {} would be one file to the game: it finds a folder's files by a hash of their names, these two \
                 names have the same one, and for both it reads only the later file in data.sah. Built from these \
                 files the game would read {} for both. If they came from a client, open it in the studio: its tree \
                 marks the one the game does not read today. Keep the other, remove that one, then build again. \
                 Nothing was written.",
                decode_ansi(twin),
                decode_ansi(path),
                decode_ansi(path)
            )));
        }
        let mut folder = &mut index.root;
        for part in parts {
            let found = folder
                .folders
                .iter()
                .position(|f| fold(name_text(&f.name)) == fold(part));
            let at = match found {
                Some(at) => at,
                None => {
                    folder.folders.push(Folder {
                        name: [part, b"\0"].concat(),
                        files: Vec::new(),
                        folders: Vec::new(),
                    });
                    folder.folders.len() - 1
                }
            };
            folder = &mut folder.folders[at];
        }
        folder.files.push(SahFile {
            name: [name, b"\0"].concat(),
            offset: 0,
            size,
            kept: 0,
        });
    }
    laid_out(index)
}

/// `client` rebuilt: the same tree, names, last dwords, version and reserved bytes, every file laid out from offset 0
/// ([`laid_out`]), and its free list emptied; bytes after the tree that are not a free
/// list are kept as read. An index read through the game's EP8 keying opens read only: not rebuilt.
/// Twins the client holds stay in its order, so the game reads the rebuilt client as it read the client: a
/// rebuild never makes a new one.
pub fn rebuilt(client: &Sah) -> Result<Sah> {
    if let Some(reason) = client.read_only_reason() {
        return Err(FormatError::Unsupported(format!(
            "{reason}: it opens read only, so it is not rebuilt"
        )));
    }
    let mut index = client.clone();
    if index.free_list().is_some() {
        index.tail = EMPTY_FREE_LIST.to_vec();
    }
    laid_out(index)
}

/// `index` with every file's offset set in the tree's order ([`Sah::files`]), one after another from 0, checked
/// before a byte is written: the game reads at most [`MAX_FILES`] files and 32 MiB, and the index reads back as it is
/// (names at most 1,024 bytes, folders at most 32 deep).
fn laid_out(mut index: Sah) -> Result<Sah> {
    fn lay_out(folder: &mut Folder, at: &mut u64) {
        for file in &mut folder.files {
            file.offset = *at;
            *at += u64::from(file.size);
        }
        for child in &mut folder.folders {
            lay_out(child, at);
        }
    }
    let count = index.files().len();
    if count > MAX_FILES {
        return Err(FormatError::invalid(format!(
            "{count} files: the game reads at most {MAX_FILES} from one client, so none was written"
        )));
    }
    lay_out(&mut index.root, &mut 0);
    let bytes = index.to_bytes()?;
    if bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(FormatError::invalid(format!(
            "the new data.sah would be {} bytes: the game reads at most 32 MiB, so none was written",
            bytes.len()
        )));
    }
    if index.reparse(&bytes)? != index {
        return Err(FormatError::invalid(
            "the new data.sah does not read back as it was made, so none was written",
        ));
    }
    Ok(index)
}

/// Whether `path` is certainly not there (a folder that cannot be looked into counts as holding it).
fn absent(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false))
}

/// Refuses the folder `out` when it holds a `data.sah` or a `data.saf` (Windows finds either in any letter case): a new
/// pair is never written over one, nor beside half of one.
pub fn refuse_pair_in(out: &Path) -> Result<()> {
    if absent(&studio_base::disk::below(out, "data.sah"))
        && absent(&studio_base::disk::below(out, "data.saf"))
    {
        return Ok(());
    }
    let half = leftovers(out)
        .into_iter()
        .find(|part| part_of(part) == Some("data.sah"));
    if let Some(half) = half.filter(|_| absent(&studio_base::disk::below(out, "data.sah"))) {
        return Err(FormatError::invalid(format!(
            "{} holds a data.saf with no data.sah, beside {}: a build into this folder was stopped before it ended. \
             Delete both, or choose another folder.",
            out.display(),
            half.display()
        )));
    }
    Err(FormatError::invalid(format!(
        "{} holds a data.sah or data.saf: a client is never written over one. Choose a folder without a client.",
        out.display()
    )))
}

/// The files in `out` named like a build's `.part` files (`data.saf.….part`, `data.sah.….part`, any letter case): a
/// build's, or someone else's that only looks like one. Only named, never removed here.
pub fn leftovers(out: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(out) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| part_of(path).is_some())
        .collect()
}

/// `data.saf` or `data.sah` when `path` is named like one of [`temporary`]'s files.
fn part_of(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    let stem = name.strip_suffix(".part")?;
    ["data.saf", "data.sah"].into_iter().find(|pair| {
        stem.strip_prefix(pair)
            .is_some_and(|rest| rest.starts_with('.'))
    })
}

/// A new temporary file in `out` for `name`, named by the build's `token` ([`parts_of`]), made only when no file has
/// that name, and removed unless it is renamed into place.
fn temporary(out: &Path, name: &str, token: &str) -> Result<NamedTempFile> {
    tempfile::Builder::new()
        .prefix(&format!("{name}.{token}"))
        .suffix(".part")
        .rand_bytes(0)
        .tempfile_in(out)
        .map_err(|e| FormatError::io(out, e))
}

/// [`write_pair`], telling `made` of each `.part` file as soon as it is made, before a byte goes into it. A failure
/// of `made` leaves `out` as it was.
pub fn write_pair_noting(
    index: &Sah,
    out: &Path,
    token: &str,
    mut read: impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    mut made: impl FnMut(&Path, &std::fs::File) -> Result<()>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Step, usize, usize),
) -> Result<Written> {
    check_token(token)?;
    refuse_pair_in(out)?;
    let files = index.files();
    let total = files.len();
    let mut at = 0u64;
    for (_, file) in &files {
        if file.offset != at {
            return Err(FormatError::invalid(
                "the new data.sah is not laid out from offset 0, so nothing was written",
            ));
        }
        at += u64::from(file.size);
    }
    let stopped = |files| {
        Ok(Written {
            files,
            bytes: 0,
            cancelled: true,
        })
    };
    let mut saf = temporary(out, "data.saf", token)?;
    made(saf.path(), saf.as_file())?;
    let saf_temp = saf.path().to_path_buf();
    let mut sums = Vec::with_capacity(total);
    let mut bytes = 0u64;
    {
        let mut writer = BufWriter::with_capacity(1 << 20, saf.as_file_mut());
        for (i, (name, file)) in files.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return stopped(i);
            }
            let mut hasher = Sha256::new();
            let mut got = 0u64;
            read(i, &mut |piece: &[u8]| {
                got += piece.len() as u64;
                hasher.update(piece);
                writer
                    .write_all(piece)
                    .map_err(|e| FormatError::io(&saf_temp, e))
            })?;
            if got != u64::from(file.size) {
                return Err(FormatError::invalid(format!(
                    "{} gave {got} bytes where {} were listed: it changed while the new client was written, so none \
                     was kept",
                    decode_ansi(name),
                    file.size
                )));
            }
            sums.push(<[u8; 32]>::from(hasher.finalize()));
            bytes += got;
            progress(Step::Writing, i + 1, total);
        }
        writer.flush().map_err(|e| FormatError::io(&saf_temp, e))?;
    }
    saf.as_file()
        .sync_all()
        .map_err(|e| FormatError::io(saf.path(), e))?;
    let mut sah = temporary(out, "data.sah", token)?;
    made(sah.path(), sah.as_file())?;
    sah.write_all(&index.to_bytes()?)
        .map_err(|e| FormatError::io(sah.path(), e))?;
    sah.as_file()
        .sync_all()
        .map_err(|e| FormatError::io(sah.path(), e))?;
    {
        let back = index
            .reparse(&std::fs::read(sah.path()).map_err(|e| FormatError::io(sah.path(), e))?)?;
        let data = Saf::open(saf.path())?;
        if back != *index || data.len() != bytes {
            return Err(FormatError::invalid(
                "the new data.sah or data.saf did not read back as written, so neither was kept",
            ));
        }
        for (i, (name, file)) in back.files().iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return stopped(total);
            }
            let mut hasher = Sha256::new();
            pieces_of_saf(&data, file.offset, file.size, &mut |piece| {
                hasher.update(piece);
                Ok(())
            })?;
            if <[u8; 32]>::from(hasher.finalize()) != sums[i] {
                return Err(FormatError::invalid(format!(
                    "{} did not read back from the new data.saf as written, so neither file was kept",
                    decode_ansi(name)
                )));
            }
            progress(Step::ReadingBack, i + 1, total);
        }
    }
    let saf_path = out.join("data.saf");
    saf.persist_noclobber(&saf_path)
        .map_err(|e| FormatError::io(&saf_path, e.error))?;
    let sah_path = out.join("data.sah");
    if let Err(e) = sah.persist_noclobber(&sah_path) {
        // The data.saf just renamed is this write's own: without its index it is taken back.
        let back = match std::fs::remove_file(&saf_path) {
            Ok(()) => "it was taken back".to_owned(),
            Err(gone) => format!("it could not be taken back ({gone}): delete it"),
        };
        return Err(FormatError::invalid(format!(
            "{} could not be written ({}), so the new data.saf beside it is no client: {back}",
            sah_path.display(),
            e.error
        )));
    }
    Ok(Written {
        files: total,
        bytes,
        cancelled: false,
    })
}

/// Writes the pair of `index` (from [`rebuilt`], [`of_files`] or [`empty`]) into the folder `out`: the bytes of each
/// file, which `read` gives `sink` by its place in [`Sah::files`] a piece at a time and which must be its size, into a
/// new `data.saf` at its offset; then `index` as `data.sah`. Both are written as `.part` files named by `token`
/// ([`parts_of`]), read back (the index parsed and compared, each file's SHA-256 against the bytes given), then renamed
/// into place, `data.saf` first, neither over a file. Refused first when `out` holds a pair ([`refuse_pair_in`]). No
/// other file of `out` is touched. A failure, or a Cancel between files, leaves `out` as it was; `progress` hears each
/// file.
pub fn write_pair(
    index: &Sah,
    out: &Path,
    token: &str,
    read: impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    cancel: &AtomicBool,
    progress: impl FnMut(Step, usize, usize),
) -> Result<Written> {
    write_pair_noting(index, out, token, read, |_, _| Ok(()), cancel, progress)
}
