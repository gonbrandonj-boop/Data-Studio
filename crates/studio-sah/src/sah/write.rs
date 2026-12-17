//! Writing `data.sah`: the header, the tree and the tail as read. A keyed index is never written. A server's
//! protected index is written back protected as it was read: its counts scrambled again, or sealed again with its key.

use crate::error::{FormatError, Result};

use super::{Folder, Protection, Sah, Scramble};

impl Sah {
    /// The index's bytes. An index read through the game's EP8 keying is refused.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.to_bytes_noting().map(|(bytes, _)| bytes)
    }

    /// [`Self::to_bytes`], with what the save's owner should be told of them: a recipe that writes data combined
    /// directly with its key, saved with key writes allowed, says so.
    pub fn to_bytes_noting(&self) -> Result<(Vec<u8>, Vec<String>)> {
        if let Some(reason) = self.read_only_reason() {
            return Err(FormatError::Unsupported(format!(
                "{reason}: it opens read only"
            )));
        }
        let scramble = match &self.protection {
            Some(Protection::Scrambled(s)) => Some(*s),
            _ => None,
        };
        let mut out = scramble.map_or(*b"SAH", |s| s.magic).to_vec();
        out.extend(self.version.to_le_bytes());
        out.extend(dword(self.files().len())?.to_le_bytes());
        out.extend(self.reserved);
        write_folder(&mut out, &self.root, scramble)?;
        out.extend(&self.tail);
        match &self.protection {
            Some(Protection::Encrypted(e)) => e.seal(&out).map(|b| (b, Vec::new())),
            Some(Protection::Layered(l)) => l.seal_noting(&out).map(|s| (s.bytes, s.warnings)),
            _ => Ok((out, Vec::new())),
        }
    }
}

fn dword(n: usize) -> Result<u32> {
    u32::try_from(n)
        .map_err(|_| FormatError::invalid("data.sah: a count or name longer than a u32 holds"))
}

fn name(out: &mut Vec<u8>, stored: &[u8]) -> Result<()> {
    out.extend(dword(stored.len())?.to_le_bytes());
    out.extend(stored);
    Ok(())
}

fn write_folder(out: &mut Vec<u8>, folder: &Folder, scramble: Option<Scramble>) -> Result<()> {
    name(out, &folder.name)?;
    let files = dword(folder.files.len())?;
    out.extend(scramble.map_or(files, |s| s.stored(files)).to_le_bytes());
    for file in &folder.files {
        name(out, &file.name)?;
        out.extend(file.offset.to_le_bytes());
        out.extend(file.size.to_le_bytes());
        out.extend(file.kept.to_le_bytes());
    }
    out.extend(dword(folder.folders.len())?.to_le_bytes());
    for child in &folder.folders {
        write_folder(out, child, scramble)?;
    }
    Ok(())
}
