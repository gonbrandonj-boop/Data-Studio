//! An old client's `.EFT` with other values, in the form it has (EFT, EF2 or EF3). The bodies of the records and of the
//! sequences are written over the file's own bytes: every name stays as it is stored, with its NUL or without one.

use super::Cursor;
use super::effect::eft;
use crate::effect::edit::{BEFORE_KEYS, Edits, apply, cells, key_rows, not_the_same, same};
use crate::effect::eft::{EftRecord, EftSequence};
use crate::error::{FormatError, Result};

/// A count as the file holds it; the game reads it as a signed number.
fn count(out: &mut Vec<u8>, n: usize) -> Result<()> {
    let n =
        i32::try_from(n).map_err(|_| FormatError::invalid("a list is too long for the file"))?;
    out.extend(n.to_le_bytes());
    Ok(())
}

fn rows<const N: usize>(out: &mut Vec<u8>, rows: &[[f32; N]]) -> Result<()> {
    count(out, rows.len())?;
    out.extend(rows.iter().flatten().flat_map(|v| v.to_le_bytes()));
    Ok(())
}

/// What follows a record's name.
fn record(r: &EftRecord, ef3: bool) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut plain = r.clone();
    for (name, cell) in cells(&mut plain) {
        if name != BEFORE_KEYS || ef3 {
            out.extend(cell.bits().into_iter().flat_map(u32::to_le_bytes));
        }
        if name == BEFORE_KEYS {
            let (color, velocity, size) = key_rows(r);
            rows(&mut out, &color)?;
            rows(&mut out, &velocity)?;
            rows(&mut out, &size)?;
        }
    }
    count(&mut out, r.texture_ids.len())?;
    out.extend(r.texture_ids.iter().flat_map(|id| id.to_le_bytes()));
    Ok(out)
}

/// What follows a sequence's name.
fn sequence(s: &EftSequence) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    count(&mut out, s.entries.len())?;
    for e in &s.entries {
        out.extend(e.effect_id.to_le_bytes());
        out.extend(e.time.to_le_bytes());
    }
    Ok(out)
}

/// The file being copied, and what is made of it.
struct Copy<'a> {
    from: Cursor<'a>,
    out: Vec<u8>,
}

impl Copy<'_> {
    /// Copies a count and gives it.
    fn count(&mut self) -> Result<usize> {
        let n = self.from.u32()?;
        self.out.extend(n.to_le_bytes());
        Ok(n as usize)
    }

    /// Copies a counted name; whether a NUL ends it.
    fn name(&mut self) -> Result<bool> {
        let n = self.count()?;
        let name = self.from.take(n)?;
        self.out.extend(name);
        Ok(name.last() == Some(&0))
    }

    /// Puts `new` where the file holds `old`.
    fn body(&mut self, old: &[u8], new: &[u8]) -> Result<()> {
        if self.from.take(old.len())? != old {
            return Err(FormatError::invalid(
                "This effect holds something the studio would not write back the same: it is not edited",
            ));
        }
        self.out.extend(new);
        Ok(())
    }
}

/// The `.EFT` `bytes` with `edits`, read again and compared. Without an edit, the same bytes.
pub fn edited(bytes: &[u8], edits: &Edits) -> Result<Vec<u8>> {
    let was = eft(bytes)?;
    let now = apply(&was, edits)?;
    let ef3 = was.signature == b"EF3";
    let mut copy = Copy {
        from: Cursor::new(bytes, |_| "Truncated EFT field".to_owned()),
        out: Vec::with_capacity(bytes.len()),
    };
    let signature = copy.from.take(3)?;
    copy.out.extend(signature);
    for _ in 0..copy.count()? {
        copy.name()?;
    }
    copy.from.u32()?;
    count(&mut copy.out, now.textures.len())?;
    // A name is added as the file ends its own; every reader takes one without its NUL as well.
    let mut ended = true;
    for _ in &was.textures {
        ended = copy.name()?;
    }
    for name in &now.textures[was.textures.len()..] {
        count(&mut copy.out, name.len() + usize::from(ended))?;
        copy.out.extend(name);
        copy.out.extend(ended.then_some(0));
    }
    copy.count()?;
    for (old, new) in was.records.iter().zip(&now.records) {
        copy.name()?;
        copy.body(&record(old, ef3)?, &record(new, ef3)?)?;
    }
    copy.count()?;
    for (old, new) in was.sequences.iter().zip(&now.sequences) {
        copy.name()?;
        copy.body(&sequence(old)?, &sequence(new)?)?;
    }
    if same(&eft(&copy.out)?, &now) {
        Ok(copy.out)
    } else {
        Err(not_the_same())
    }
}

#[cfg(test)]
#[path = "effect_write_tests.rs"]
mod tests;
