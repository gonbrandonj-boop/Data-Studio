//! A save through a recipe that writes the whole data.saf anew (a padded cipher, a trailer): the old one's plain bytes
//! and the moved files are written through it to `data.saf.new` beside it, which is opened again and read back whole,
//! and only then takes the old one's place (before the index takes its own). The old data.saf is not written; a
//! failure or a cancel removes the new one.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::crypto::sha256;
use crate::error::{FormatError, Result};

use super::super::encryption::saf::{PIECE, SafCrypt};
use super::super::saf_journal;
use super::super::saf_store::{RawSaf, Store as _};
use super::{
    Sah, SaveStage, Writing, bytes_of, not_cancelled, progress, shown, with_suffix, written_len,
};

/// The new data.saf while it is written and read back.
pub(super) struct Anew {
    pub(super) raw: RawSaf,
    /// Each new file and the old one it takes the place of (a split data.saf's parts, each beside its own).
    paths: Vec<(PathBuf, PathBuf)>,
}

/// The free bytes a new data.saf beside one of `stored` bytes needs, `appended` plain bytes added: headers, trailers, padding, and a margin.
fn room(stored: u64, appended: u64) -> u64 {
    stored
        .saturating_add(appended)
        .saturating_add(appended / 8)
        .saturating_add(1 << 20)
}

fn key(saf: &Path) -> impl Fn(String) -> FormatError + '_ {
    move |why| {
        FormatError::Key(format!(
            "{} could not be written anew through its recipe: {why}",
            shown(saf)
        ))
    }
}

impl Writing<'_> {
    /// The data.saf reads and writes go to: the new one once it is being written.
    pub(super) fn active(&self) -> &RawSaf {
        self.anew.as_ref().map_or(&self.raw, |a| &a.raw)
    }

    /// The old data.saf's plain bytes, then the moved files, written through its recipe to a new data.saf beside it;
    /// the old bytes read back from it as they were.
    /// `stored` is the new data.sah as it will be stored (a recipe may read from it).
    pub(super) fn write_anew(
        &mut self,
        moved: &[(usize, usize)],
        index: &Sah,
        stored: &[u8],
    ) -> Result<()> {
        let saf = self.saf_path.clone();
        let appended: u64 = moved
            .iter()
            .map(|&(_, e)| bytes_of(&self.edits[e]).len() as u64)
            .sum();
        let need = room(self.raw.len(), appended);
        let dir = saf.parent().unwrap_or(Path::new("."));
        let free = fs4::available_space(dir).map_err(|e| FormatError::io(dir, e))?;
        if free < need {
            return Err(FormatError::invalid(format!(
                "{}'s recipe writes it anew beside the old one: that needs {need} bytes free on its disk, and {free} \
                 are. Nothing was saved.",
                shown(&saf)
            )));
        }
        // A split data.saf is written anew in as many parts, each beside its own (`data.saf.001.new`), each but
        // the last as long as the old one.
        let olds: Vec<PathBuf> = match self.raw.is_split() {
            true => self
                .raw
                .paths()
                .into_iter()
                .map(Path::to_path_buf)
                .collect(),
            false => vec![saf.clone()],
        };
        let mut files = Vec::with_capacity(olds.len());
        let mut paths = Vec::with_capacity(olds.len());
        for old in olds {
            let path = with_suffix(&old, ".new");
            // A `.new` a killed save left is this save's name: removed and made anew, never written through.
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(FormatError::io(&path, e)),
                _ => {}
            }
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| FormatError::io(&path, e))?;
            self.made
                .push((path.clone(), "the data.saf this save writes anew"));
            files.push((file, path.clone()));
            paths.push((path, old));
        }
        let raw = match self.raw.is_split() {
            true => {
                let mut caps = self.raw.part_lens();
                caps.pop();
                RawSaf::fill(files, &caps)
            }
            false => RawSaf::of(files),
        }
        .map_err(|e| FormatError::io(&paths[0].0, e))?;
        self.anew = Some(Anew { raw, paths });
        let sum = self.copy_anew(moved, index, stored)?;
        self.check_anew(index, stored, sum)
    }

    /// Writes the new data.saf; the SHA-256 of the old plain bytes it copied.
    fn copy_anew(&self, moved: &[(usize, usize)], index: &Sah, stored: &[u8]) -> Result<[u8; 32]> {
        let (Some(old), Some(new)) = (&self.crypt, &self.anew) else {
            return Err(FormatError::invalid(
                "data.saf has no recipe to write it anew",
            ));
        };
        let key = key(&self.saf_path);
        let sealer = SafCrypt::create_with_index(index, stored, self.keys, &new.raw)
            .map_err(&key)?
            .ok_or_else(|| key("its recipe was not found".into()))?;
        let mut sums = Vec::new();
        let mut pos = 0u64;
        let files = index.files();
        let total = self.old_len + written_len(self.edits, moved, &files, self.old_len);
        progress(SaveStage::Writing, 0, total);
        while pos < self.old_len {
            not_cancelled()?;
            let n = (self.old_len - pos).min(PIECE as u64);
            let bytes = old.read_stored(&self.raw, pos, n).map_err(&key)?;
            sums.extend(sha256(&bytes));
            sealer.write(&new.raw, pos, &bytes).map_err(&key)?;
            pos += n;
            progress(SaveStage::Writing, pos, total);
        }
        for &(place, edit) in moved {
            not_cancelled()?;
            // Zeros up to where the plan aligned it, then its bytes.
            let gap = vec![0u8; (files[place].1.offset - pos) as usize];
            for bytes in [gap.as_slice(), bytes_of(&self.edits[edit])] {
                sealer.write(&new.raw, pos, bytes).map_err(&key)?;
                pos += bytes.len() as u64;
            }
            progress(SaveStage::Writing, pos, total);
        }
        sealer.flush(&new.raw).map_err(&key)?;
        new.raw
            .sync()
            .map_err(|e| FormatError::io(&new.paths[0].0, e))?;
        Ok(sha256(&sums))
    }

    /// The new data.saf opened again: its first bytes are the old one's plain bytes, read back whole.
    fn check_anew(&self, index: &Sah, stored: &[u8], sum: [u8; 32]) -> Result<()> {
        let Some(new) = &self.anew else {
            return Ok(());
        };
        let key = key(&self.saf_path);
        let reopened = SafCrypt::attach_with_index(index, stored, self.keys, &new.raw)
            .map_err(&key)?
            .ok_or_else(|| key("its recipe was not found".into()))?;
        let mut sums = Vec::new();
        let mut pos = 0u64;
        while pos < self.old_len {
            not_cancelled()?;
            let n = (self.old_len - pos).min(PIECE as u64);
            let bytes = reopened.read_stored(&new.raw, pos, n).map_err(&key)?;
            sums.extend(sha256(&bytes));
            pos += n;
            progress(SaveStage::CheckingCopy, pos, self.old_len);
        }
        if sha256(&sums) != sum {
            return Err(FormatError::invalid(format!(
                "the new {} does not read back as the old one's bytes",
                shown(&self.saf_path)
            )));
        }
        Ok(())
    }

    /// The new data.saf (each part), read back, and the new index (`index`'s `.new`, read back) take the old ones'
    /// places together under a save journal ([`saf_journal`]): the journal written, then both old files' holds let go
    /// and each renamed. Should this stop part-way, the next open finishes it, so a new data.saf is never read with
    /// the old index (its layout, IV or salt may be the new index's alone).
    pub(super) fn put_anew_in_place(&mut self, index: &Path) -> Result<()> {
        let Some(new) = &self.anew else {
            return Ok(());
        };
        let mut files: Vec<PathBuf> = new.paths.iter().map(|(_, to)| to.clone()).collect();
        files.push(index.to_path_buf());
        // With no journal the save is still taken back as any other.
        let at = |e| FormatError::io(&self.saf_path, e);
        saf_journal::write_journal(&self.saf_path, &files).map_err(at)?;
        // From here the new files are put in place, here or by the next open.
        self.resealed = true;
        self.index = None;
        if let Some(new) = self.anew.take() {
            self.raw = new.raw;
        }
        saf_journal::put_in_place(&self.saf_path, self.io.rename, true)
            .map_err(|e| FormatError::io(&self.saf_path, e))
    }
}
