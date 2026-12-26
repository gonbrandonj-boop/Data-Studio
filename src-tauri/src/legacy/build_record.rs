//! The records of builds before a build makes its `.part` files it records their token in
//! the local profile, and notes each part's file id as it is made, so that a later build into the folder removes the
//! parts of a stopped one, and only those ([`clear_stopped`]).

use std::collections::HashMap;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use studio_formats::sah::build;

use super::build::{cleared_words, io, name_of, real_of, refuse, told};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The folder of the local profile where builds record their tokens.
pub(crate) fn records_of(state: &AppState) -> CommandResult<PathBuf> {
    Ok(super::places::profile(state)?
        .join(crate::edition::NAME)
        .join("builds"))
}

/// The words for a folder of records that cannot be used.
fn unusable(records: &Path, e: &std::io::Error) -> CommandError {
    refuse(format!(
        "The studio keeps a note of each build in {} and cannot use it ({e}), so nothing was built. Make sure it is a \
         folder you can write to (move away a file of that name), then build again.",
        records.display()
    ))
}

/// The file id of `file` (its volume, and its number there) as text: the same file gives the same id
/// however it is reached, and no other file has it while that one is there. `file` is closed once read.
pub(crate) fn file_id(file: std::fs::File) -> std::io::Result<String> {
    /// Keeps the bytes it is given: `same_file` gives a file's id to a hasher only.
    struct Bytes(Vec<u8>);
    impl std::hash::Hasher for Bytes {
        fn write(&mut self, bytes: &[u8]) {
            self.0.extend_from_slice(bytes);
        }
        fn finish(&self) -> u64 {
            0
        }
    }
    let mut bytes = Bytes(Vec::new());
    // Linux gives a removed file's number to the next one made; when it was made tells the two apart.
    #[cfg(not(windows))]
    if let Ok(made) = file.metadata().and_then(|m| m.created())
        && let Ok(at) = made.duration_since(std::time::UNIX_EPOCH)
    {
        bytes.0.extend_from_slice(&at.as_nanos().to_le_bytes());
    }
    std::hash::Hash::hash(&same_file::Handle::from_file(file)?, &mut bytes);
    Ok(hex::encode(bytes.0))
}

/// Notes in `record` the file id of the `.part` file `part`, open as `file`, as soon as it is made.
pub(crate) fn note(record: &Path, part: &Path, file: &std::fs::File) -> std::io::Result<()> {
    let id = file_id(file.try_clone()?)?;
    let mut notes = std::fs::OpenOptions::new().append(true).open(record)?;
    notes.write_all(format!("{}\t{id}\n", name_of(part)).as_bytes())?;
    notes.sync_all()
}

/// Records, in `records`, a new token for a build into `out` before any of its `.part` files is made, naming the
/// folder as Windows finally opens it; each part is noted in it as it is made ([`note`]). The token and
/// the record.
pub(crate) fn record(records: &Path, out: &Path) -> CommandResult<(String, PathBuf)> {
    let real = real_of(out)?;
    std::fs::create_dir_all(records).map_err(|e| unusable(records, &e))?;
    let token = build::new_token()?;
    let path = records.join(&token);
    let mut file = std::fs::File::create_new(&path).map_err(|e| unusable(records, &e))?;
    file.write_all(format!("{}\n", real.to_string_lossy()).as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| unusable(records, &e))?;
    Ok((token, path))
}

/// The file ids `record` notes, by `.part` file name, when it names the folder `real`; `None` when it names another,
/// or cannot be read (then nothing of its build is removed, and it stays for a later build).
fn recorded(record: &Path, real: &Path) -> Option<HashMap<String, String>> {
    let text = match std::fs::read_to_string(record) {
        Ok(text) => text,
        Err(e) => {
            tracing::warn!("the record of a build was not read: {e}");
            return None;
        }
    };
    let mut lines = text.lines();
    (lines.next()? == real.to_string_lossy()).then(|| {
        lines
            .filter_map(|line| line.split_once('\t'))
            .map(|(name, id)| (name.to_owned(), id.to_owned()))
            .collect()
    })
}

/// The `.part` files of the stopped build `token` in the folder `real` that may be removed: each one there is the very
/// file `ids` notes for its name, and no build holds it open. `None` keeps both.
fn stopped_parts(real: &Path, token: &str, ids: &HashMap<String, String>) -> Option<Vec<PathBuf>> {
    let mut parts = Vec::new();
    for part in build::parts_of(real, token) {
        let file = match studio_formats::share::open(
            std::fs::OpenOptions::new().read(true),
            &part,
            studio_formats::share::Hold::Alone,
        ) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        let id = file_id(file).ok()?;
        if ids.get(&name_of(&part)) != Some(&id) {
            return None;
        }
        parts.push(part);
    }
    Some(parts)
}

/// Removes the `.part` files of each stopped build recorded in `records` for the folder
/// `out`, and its record. Only a record named by a token of the studio's own form ([`build::is_token`]) that names the
/// folder as Windows finally opens it counts, and then only parts that are the files noted as they were made
/// ([`stopped_parts`]). The names removed; an error after one was removed says so. No other file is touched.
pub(super) fn clear_stopped(records: &Path, out: &Path) -> CommandResult<Vec<String>> {
    let real = real_of(out)?;
    let entries = match std::fs::read_dir(records) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(unusable(records, &e)),
    };
    let mut cleared = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| told(unusable(records, &e), cleared_words(&cleared, &[])))?;
        let token = entry.file_name().to_string_lossy().into_owned();
        if !build::is_token(&token) {
            continue;
        }
        let Some(ids) = recorded(&entry.path(), &real) else {
            continue;
        };
        let Some(parts) = stopped_parts(&real, &token, &ids) else {
            continue;
        };
        for part in parts {
            std::fs::remove_file(&part)
                .map_err(|e| told(io(&part, e), cleared_words(&cleared, &[])))?;
            cleared.push(name_of(&part));
        }
        if let Err(e) = std::fs::remove_file(entry.path()) {
            // Harmless, its parts are gone; a later build removes it.
            tracing::warn!("the record of build {token} was not removed: {e}");
        }
    }
    Ok(cleared)
}

/// The names of the files in `out` named like a build's `.part` files ([`build::leftovers`]).
pub(super) fn look_alikes(out: &Path) -> Vec<String> {
    let mut names: Vec<String> = build::leftovers(out)
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}
