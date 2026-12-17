//! A save's independent check of the files it did not change: before anything is written, the SHA-256 of each file's
//! plain bytes as the client's own open gives them (through its recipes, an entry whole however long its recipe makes
//! it); after, each file the new index did not move must read back to the same hash at the same offset. The edited
//! files are checked apart, against the bytes the caller gave ([`super::Writing::run`]).

use std::collections::HashMap;

use sha2::{Digest as _, Sha256};

use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;

use super::super::encryption::saf::{EntryAt, PIECE, Proof, SafCrypt};
use super::super::saf_store::Store;
use super::super::{Sah, SahFile};
use super::{SaveStage, not_cancelled, progress};

/// A file's hash by its path, offset and size (a file the save keeps stays at its offset, its size as it was).
pub(super) type Hashes = HashMap<(Vec<u8>, u64, u32), [u8; 32]>;

/// The SHA-256 of `file`'s plain bytes (number `index`, path `name`) read through `crypt` from `raw`, streamed in
/// pieces through a whole-file recipe; an entry of a per-entry recipe opened whole (bounded by its recipe's cap). What it
/// opens to is shown to `proof`, when there is one.
fn hash_of(
    crypt: &SafCrypt,
    raw: &dyn Store,
    name: &[u8],
    index: usize,
    file: &SahFile,
    mut proof: Option<&mut Proof>,
) -> std::result::Result<[u8; 32], String> {
    let size = u64::from(file.size);
    let at = EntryAt {
        path: name,
        offset: file.offset,
        size,
        index: index as u64,
        time: Some(u64::from(file.kept)),
    };
    let mut h = Sha256::new();
    if crypt.per_entry() {
        let stored = crypt.read_stored(raw, file.offset, size)?;
        match crypt.open_entry(&stored, at) {
            Ok((plain, checked)) => {
                if let Some(p) = proof {
                    // One read only as far as it goes shows its key no more than one that does not open.
                    let strict = crypt.unconfirmed(file.offset, size).is_none();
                    p.saw(
                        raw,
                        &at,
                        0,
                        Some(&stored),
                        if strict { &plain } else { &[] },
                        checked,
                    )?;
                }
                h.update(plain);
            }
            // One that does not open is labelled ([`SafCrypt::unconfirmed`]): a save keeps its stored bytes as they
            // are, so those are what it must read back as.
            Err(_) if crypt.unconfirmed(file.offset, size).is_some() => {
                if let Some(p) = proof {
                    p.saw(raw, &at, 0, Some(&stored), &[], false)?;
                }
                h.update(b"stored, not opened");
                h.update(&stored);
            }
            Err(why) => return Err(why),
        }
        return Ok(h.finalize().into());
    }
    let mut done = 0u64;
    while done < size {
        super::super::encryption::not_cancelled()?;
        let n = (size - done).min(PIECE as u64);
        let piece = crypt.read_stored(raw, file.offset + done, n)?;
        if let Some(p) = &mut proof {
            p.saw(raw, &at, done, None, &piece, false)?;
        }
        h.update(piece);
        done += n;
    }
    Ok(h.finalize().into())
}

/// The hash of every file of `index` as `crypt` reads it from `raw` now; refused when they do not prove the key
/// ([`Proof`]), as a save would then seal new files under one that may be wrong.
pub(super) fn hashes(crypt: &SafCrypt, raw: &dyn Store, index: &Sah) -> Result<Hashes> {
    let mut out = Hashes::new();
    let files = index.files();
    let total = files.iter().map(|(_, f)| u64::from(f.size)).sum();
    let mut done = 0;
    let mut proof = crypt.proof();
    progress(SaveStage::Hashing, 0, total);
    for (i, (name, file)) in files.into_iter().enumerate() {
        // Before a byte is written: a cancel here leaves the client as it was.
        not_cancelled().map_err(|e| FormatError::invalid(format!("{e}. Nothing was saved.")))?;
        let h = hash_of(crypt, raw, &name, i, file, Some(&mut proof)).map_err(|why| {
            FormatError::Key(format!(
                "{} could not be read before the save: {why}. Nothing was saved.",
                decode_ansi(&name)
            ))
        })?;
        out.insert((name, file.offset, file.size), h);
        // shortcut: reported per file, so one huge file stands still while it is read; per piece needs hash_of to report.
        done += u64::from(file.size);
        progress(SaveStage::Hashing, done, total);
    }
    proof
        .check()
        .map_err(|why| FormatError::Key(format!("{why}. Nothing was saved.")))?;
    Ok(out)
}

/// Refused when the save would rewrite or move a file of `old` whose plain size an open found not confirmed
/// ([`super::encryption::PLAIN_SIZE_UNCONFIRMED`]): one the new `index` holds by its path elsewhere, or among `moved`.
/// Kept at its place (its stored bytes untouched) or removed, it does not stop the save. Call after [`hashes`],
/// which opens every file.
pub(super) fn check_unconfirmed(
    crypt: &SafCrypt,
    old: &Sah,
    index: &Sah,
    moved: &[(usize, usize)],
) -> Result<()> {
    let new = index.files();
    for (name, f) in old.files() {
        let Some(why) = crypt.unconfirmed(f.offset, u64::from(f.size)) else {
            continue;
        };
        let mut same_path = new.iter().enumerate().filter(|(_, (n, _))| *n == name);
        let stays = same_path.clone().any(|(i, (_, g))| {
            (g.offset, g.size) == (f.offset, f.size) && !moved.iter().any(|&(p, _)| p == i)
        });
        if !stays && same_path.next().is_some() {
            return Err(FormatError::invalid(format!(
                "{}: {why}. This save would write it again or move it, so nothing was saved.",
                decode_ansi(&name)
            )));
        }
    }
    Ok(())
}

/// Refused unless each file of the new `index` not among `moved` (its places) reads back through `crypt` from `raw`
/// as `before` held it: same path, offset and plain bytes.
pub(super) fn check_kept(
    crypt: &SafCrypt,
    raw: &dyn Store,
    index: &Sah,
    moved: &[(usize, usize)],
    before: &Hashes,
) -> Result<()> {
    let kept = |i: usize| !moved.iter().any(|&(place, _)| place == i);
    let files = index.files();
    let total = files
        .iter()
        .enumerate()
        .filter(|&(i, _)| kept(i))
        .map(|(_, (_, f))| u64::from(f.size))
        .sum();
    let mut done = 0;
    progress(SaveStage::CheckingFiles, 0, total);
    for (i, (name, file)) in files.into_iter().enumerate() {
        if !kept(i) {
            continue;
        }
        not_cancelled()?;
        let changed = || {
            FormatError::invalid(format!(
                "{} does not read back as it was before the save, so nothing was saved",
                decode_ansi(&name)
            ))
        };
        let was = before
            .get(&(name.clone(), file.offset, file.size))
            .ok_or_else(changed)?;
        let now = hash_of(crypt, raw, &name, i, file, None).map_err(|why| {
            FormatError::Key(format!(
                "{} does not read back after the save: {why}",
                decode_ansi(&name)
            ))
        })?;
        if now != *was {
            return Err(changed());
        }
        done += u64::from(file.size);
        progress(SaveStage::CheckingFiles, done, total);
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// A test's fault: the planned index gives its first kept file one byte less (a wrong size the check must catch).
    pub(super) static SKEW_KEPT_SIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`SKEW_KEPT_SIZE`] applied to `index` (the first file not among `moved`).
#[cfg(test)]
pub(super) fn skew(index: &mut Sah, moved: &[(usize, usize)]) {
    if !SKEW_KEPT_SIZE.with(std::cell::Cell::get) {
        return;
    }
    fn walk(f: &mut super::super::Folder, i: &mut usize, moved: &[(usize, usize)]) -> bool {
        for file in &mut f.files {
            let here = *i;
            *i += 1;
            if file.size > 0 && !moved.iter().any(|&(p, _)| p == here) {
                file.size -= 1;
                return true;
            }
        }
        f.folders.iter_mut().any(|c| walk(c, i, moved))
    }
    walk(&mut index.root, &mut 0, moved);
}

#[cfg(test)]
#[path = "edit_verify_tests.rs"]
mod tests;
