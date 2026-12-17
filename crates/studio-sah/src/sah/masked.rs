//! An index whose records' numbers alone are masked: it reads as a plain one, its files past data.saf's end, as a
//! plain index does whose data.saf was cut short. A recipe that puts every file within data.saf is a guess between the
//! two, so the client opens by it to read, and no save writes the index through it until a file shows its place right.

use std::collections::HashSet;

use super::encryption::saf::{EntryAt, SafCrypt, signature};
use super::saf_store::RawSaf;
use super::saf_store::Store as _;
use super::{Protection, Sah};

/// The most files opened for the proof, and the bytes of one that tell its format.
const TRIES: usize = 64;
const HEAD: u64 = 16;
/// The largest entry read whole for the proof: an `entry` recipe opens none larger.
const MAX_ENTRY: u64 = 32 << 20;

impl Sah {
    /// Whether no two files share bytes, but files laid whole over each other (one offset and size).
    pub(super) fn files_apart(&self) -> bool {
        let mut ranges: Vec<(u64, u64)> = self
            .files()
            .iter()
            .filter(|(_, f)| f.size > 0)
            .map(|(_, f)| (f.offset, f.offset.saturating_add(u64::from(f.size))))
            .collect();
        ranges.sort_unstable();
        ranges.dedup();
        ranges.windows(2).all(|w| w[0].1 <= w[1].0)
    }

    /// Lets an index read by its recipe only because that puts its files within data.saf ([`Sah::parse_for_saf`]) be
    /// saved when a file proves it: one whose numbers the recipe changed from those `stored` (data.sah as it is) holds,
    /// that ends where the next file or data.saf does, and that a tag or codec of its own checks, or that is a media
    /// file opening to its format's first bytes. None tried may open otherwise: a recipe right for some records only would
    /// have a save write the others' wrong places. Any other index is left as it is.
    pub fn confirm_places(&mut self, stored: &[u8], crypt: Option<&SafCrypt>, raw: &RawSaf) {
        let waits = matches!(&self.protection, Some(Protection::Layered(l)) if l.unplaced);
        if waits
            && self.places_proven(stored, crypt, raw)
            && let Some(Protection::Layered(l)) = &mut self.protection
        {
            l.unplaced = false;
        }
    }

    fn places_proven(&self, stored: &[u8], crypt: Option<&SafCrypt>, raw: &RawSaf) -> bool {
        let Ok(masked) = Sah::parse_plain(stored) else {
            return false;
        };
        let (was, files) = (masked.files(), self.files());
        let mut ends: HashSet<u64> = files.iter().map(|(_, f)| f.offset).collect();
        ends.insert(crypt.map_or_else(|| raw.len(), |c| c.len(raw)));
        let per_entry = crypt.filter(|c| c.per_entry());
        let telling = files.iter().enumerate().filter(|(i, (name, f))| {
            let moved = was
                .get(*i)
                .is_none_or(|(_, w)| (w.offset, w.size) != (f.offset, f.size));
            f.size > 0
                && moved
                && ends.contains(&f.offset.saturating_add(u64::from(f.size)))
                && match per_entry {
                    Some(_) => u64::from(f.size) <= MAX_ENTRY,
                    None => signature(name, &[], u64::from(f.size)).is_some(),
                }
        });
        let mut right = false;
        for (i, (name, f)) in telling.take(TRIES) {
            let size = u64::from(f.size);
            let read = |n: u64| match crypt {
                Some(c) => c.read_stored(raw, f.offset, n),
                None => {
                    let mut head = vec![0; n as usize];
                    raw.read_at(f.offset, &mut head)
                        .map_err(|e| e.to_string())
                        .map(|()| head)
                }
            };
            let told = match per_entry {
                Some(c) => {
                    let at = EntryAt {
                        path: name,
                        offset: f.offset,
                        size,
                        index: i as u64,
                        time: Some(u64::from(f.kept)),
                    };
                    match read(size).and_then(|b| c.open_entry(&b, at)) {
                        Ok((_, true)) => Some(true),
                        Ok((plain, false)) => signature(name, &plain, plain.len() as u64),
                        Err(_) => Some(false),
                    }
                }
                None => read(size.min(HEAD)).map_or(Some(false), |b| signature(name, &b, size)),
            };
            if told == Some(false) {
                return false;
            }
            right |= told == Some(true);
        }
        right
    }
}

#[cfg(test)]
#[path = "masked_tests.rs"]
mod tests;
