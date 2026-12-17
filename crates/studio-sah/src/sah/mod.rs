//! An old client's archive: `data.sah`, the index, and `data.saf`, the bytes it points into. Read as the game reads
//! them and written back byte for byte.
//!
//! The index: `SAH`, a `u32` version (EP8's "mode"), the file count, 40 reserved bytes, then the root folder. A folder
//! is its name, a `u32` file count, the files, a `u32` folder count, the folders. A name is a `u32` length and that many
//! bytes, its NUL included. A file is its name, a `u64` offset in `data.saf`, a `u32` size and a `u32` the game never
//! reads (a Unix time in EP4's and EP5's originals, 0 in EP6's and EP8's). Everything after the tree is the tail.

pub mod build;
mod edit;
mod edit_plan;
pub mod encryption;
pub mod envelope;
mod masked;
mod read;
mod saf_journal;
pub mod saf_store;
pub mod tail;
pub mod testing;
mod write;

use std::collections::HashMap;

use studio_base::file_name::{basename, fold};

#[cfg(test)]
mod edit_guard_tests;
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod saf_crypt_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use edit::progress_scope;
pub use edit::{Edit, SaveProgress, SaveStage, Saved, apply, apply_cancellable, apply_with_keys};
pub use encryption::SahKey;
pub use read::{MAX_INDEX_BYTES, Saf};
pub use tail::FreeList;

/// A parsed `data.sah`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sah {
    /// The `u32` after `SAH`: 0 in EP4 to EP6, 1 in EP8.
    pub version: u32,
    /// The 40 bytes after the file count, as read.
    pub reserved: [u8; 40],
    /// The root folder: an empty name, or `data` in EP8.
    pub root: Folder,
    /// The bytes after the tree, as read: a free list in all four samples ([`Sah::free_list`]).
    pub tail: Vec<u8>,
    /// The game's EP8 mode the tree was read through, when its counts and names are XOR-keyed. Such an index is
    /// read only.
    pub keyed: Option<u32>,
    /// How a server protected the index, when it did: scrambled counts or an encrypted file. It is written back the
    /// same way ([`Sah::to_bytes`]), so the server's client still reads it.
    pub protection: Option<Protection>,
}

/// How a server's client protects its `data.sah`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Protection {
    /// Other bytes in place of `SAH`, and every folder's file count stored as `rotl(count, rotation) ^ key` ([`read`]).
    /// Both are found from the index itself.
    Scrambled(Scramble),
    /// The whole index encrypted with AES ([`encryption`]), opened with a key the user gave.
    Encrypted(Box<encryption::Encryption>),
    /// Opened with a recipe file ([`encryption::doc`]): AES and other layers, written back through them.
    Layered(Box<encryption::Layered>),
}

impl Protection {
    /// Whether saving writes the same nonce or IV each time (its format's, or one made from the key), in any cipher layer
    /// however deep: saved so all the same, as the client reads only that one, but it weakens the encryption.
    pub fn reuses_nonce(&self) -> bool {
        match self {
            Self::Encrypted(e) => e.reuses_nonce(),
            Self::Layered(l) => l.reuses_nonce(),
            Self::Scrambled(_) => false,
        }
    }
}

/// A scrambled index's file counts: stored as `rotl(count, rotation) ^ key`, and the bytes in place of `SAH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scramble {
    pub key: u32,
    pub rotation: u32,
    pub magic: [u8; 3],
}

impl Scramble {
    /// A folder's file count as the index stores it.
    pub fn stored(&self, count: u32) -> u32 {
        count.rotate_left(self.rotation) ^ self.key
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// The stored name bytes, NUL included.
    pub name: Vec<u8>,
    pub files: Vec<SahFile>,
    pub folders: Vec<Folder>,
}

/// A file record of the tree or of a free list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SahFile {
    /// The stored name bytes, NUL included.
    pub name: Vec<u8>,
    pub offset: u64,
    pub size: u32,
    /// The last `u32`, kept as read.
    pub kept: u32,
}

/// A name as the game takes it: the bytes before the first NUL.
pub fn name_text(stored: &[u8]) -> &[u8] {
    stored.split(|&b| b == 0).next().unwrap_or_default()
}

/// The game's 32-bit name hash, which keys a folder's files: `A`..`Z` folded to lower case,
/// every other byte taken as signed. Of two files in one folder with the same hash the game keeps the later.
pub fn name_hash(name: &[u8]) -> u32 {
    name.iter().fold(0x1505u32, |hash, &ch| {
        let value = if ch.is_ascii_uppercase() {
            i32::from(ch) + 32
        } else {
            i32::from(ch.cast_signed())
        };
        hash.wrapping_mul(33).wrapping_add(value.cast_unsigned())
    })
}

/// The files in different folders that Episode 8's game takes for one, as `(not found, read instead)`, by their places in
/// `paths` (full names without the root's, in the order of the tree). It keeps every file of the archive in one map by
/// [`name_hash`] of its whole path joined with `/`, never compares the names, and the later file takes the number
/// (ps0032 0x6C5FC0, 0x6C60A0, 0x6C1F40). Episodes 4, 5 and 6 look folder by folder, so this is not theirs. Two copies
/// of one path and two names of one folder that hash alike are [`name_hash`]'s own case, left out here.
pub fn path_twins(paths: &[&[u8]]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<u32, usize> = HashMap::with_capacity(paths.len());
    let mut twins = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let joined: Vec<u8> = (path.iter())
            .map(|&b| if b == b'\\' { b'/' } else { b })
            .collect();
        let Some(earlier) = seen.insert(name_hash(&joined), i) else {
            continue;
        };
        let other = paths[earlier];
        let (a, b) = (basename(other), basename(path));
        let one_folder =
            fold(&other[..other.len() - a.len()]) == fold(&path[..path.len() - b.len()]);
        if !one_folder || (fold(a) != fold(b) && name_hash(a) != name_hash(b)) {
            twins.push((earlier, i));
        }
    }
    twins
}

impl Sah {
    /// [`path_twins`] of this index, when it is Episode 8's.
    pub fn twins(&self) -> Vec<(usize, usize)> {
        if self.version != 1 {
            return Vec::new();
        }
        let files = self.files();
        let paths: Vec<&[u8]> = files
            .iter()
            .map(|(name, _)| self.below_root(name))
            .collect();
        path_twins(&paths)
    }

    /// The full name `path` without the root's.
    pub fn below_root<'a>(&self, path: &'a [u8]) -> &'a [u8] {
        match name_text(&self.root.name).len() {
            0 => path,
            root => path.get(root + 1..).unwrap_or_default(),
        }
    }

    /// Every file with its full name (folders joined by `\`, the root's name first when it has one, as the game builds
    /// it), in the order of the tree.
    pub fn files(&self) -> Vec<(Vec<u8>, &SahFile)> {
        let mut out = Vec::new();
        let root = name_text(&self.root.name);
        let prefix = if root.is_empty() {
            Vec::new()
        } else {
            [root, b"\\"].concat()
        };
        collect(&self.root, &prefix, &mut out);
        out
    }

    /// The folders of the tree, the root included.
    pub fn folder_count(&self) -> usize {
        fn count(folder: &Folder) -> usize {
            1 + folder.folders.iter().map(count).sum::<usize>()
        }
        count(&self.root)
    }

    /// Why the index cannot be written back, when it cannot: it was read through the game's EP8 keying, or an as likely
    /// recipe reads it otherwise.
    pub fn read_only_reason(&self) -> Option<String> {
        if let Some(Protection::Encrypted(e)) = &self.protection
            && e.unsure() > 0
        {
            return Some(format!(
                "data.sah opens as well under another recipe that reads {} of its bytes otherwise (its CBC chunks \
                 numbered another way), so which is right is not known: state its recipe with its key under Keys to \
                 save it",
                e.unsure()
            ));
        }
        if let Some(Protection::Encrypted(e)) = &self.protection
            && let Some(why) = e.recipe.write_reason()
        {
            return Some(format!("data.sah's layout cannot write it back: {why}"));
        }
        if let Some(Protection::Layered(l)) = &self.protection
            && let Some(why) = l.read_only_reason()
        {
            return Some(format!("data.sah's recipe cannot write it back: {why}"));
        }
        self.keyed
            .map(|mode| format!("data.sah is in the game's keyed form (EP8 mode {mode})"))
    }

    /// Whether saving writes the same nonce or IV each time (its format's, or one made from the key): saved so all the
    /// same, as the client reads only that one, but the app says it weakens the encryption.
    pub fn reuses_nonce(&self) -> bool {
        self.protection
            .as_ref()
            .is_some_and(Protection::reuses_nonce)
    }

    /// How a server protected the index, in words, when it did.
    pub fn protection_words(&self) -> Option<String> {
        self.protection.as_ref().map(|p| match p {
            Protection::Scrambled(s) => format!(
                "data.sah is in a scrambled form (count key {:08x}, rotation {})",
                s.key, s.rotation
            ),
            Protection::Encrypted(e) => format!(
                "data.sah is encrypted ({}; {})",
                e.words(),
                e.verification().words()
            ),
            Protection::Layered(l) => format!("data.sah is opened with a recipe ({})", l.words()),
        })
    }

    /// The key an encrypted index was opened with, to read it again with: none for any other index.
    pub fn keys(&self) -> Vec<SahKey> {
        match &self.protection {
            Some(Protection::Encrypted(e)) => vec![e.key.clone()],
            Some(Protection::Layered(l)) => vec![l.key.clone()],
            _ => Vec::new(),
        }
    }

    /// `bytes`, this index's own written bytes, read again with its key.
    pub fn reparse(&self, bytes: &[u8]) -> crate::error::Result<Self> {
        // Under the recipe it was written with, not searched for anew: a search that was slow to find it may not again.
        let e = match &self.protection {
            Some(Protection::Encrypted(e)) => e,
            // Never read as a plain index, which what a recipe wrote may look like ([`Self::parse_for_saf`]).
            Some(Protection::Layered(_)) => {
                return Self::parse_by_recipe(bytes, &self.keys(), None).map_err(|why| {
                    crate::FormatError::Key(format!(
                        "data.sah did not open with its recipe: {}",
                        why.unwrap_or_default()
                    ))
                });
            }
            _ => return Self::parse_with_keys(bytes, &self.keys()),
        };
        let pinned = e.key.clone().with_layout(e.recipe.clone())?;
        let mut back = Self::parse_with_keys(bytes, &[pinned])?;
        if let Some(Protection::Encrypted(b)) = &mut back.protection {
            b.key = e.key.clone();
        }
        Ok(back)
    }

    /// The tail read as a free list, when it has that shape.
    pub fn free_list(&self) -> Option<FreeList> {
        FreeList::parse(&self.tail)
    }

    /// The index `edits` make of this one, every new name checked as a save into a client checks it,
    /// with no `data.saf` behind it: each file an edit gives bytes to is paired with that edit (its place in
    /// [`Sah::files`], then the edit's). Every other file keeps its record, its offset too.
    pub fn planned(&self, edits: &[Edit]) -> crate::Result<(Sah, Vec<(usize, usize)>)> {
        let planned = edit_plan::plan(self, edits, 0)?;
        Ok((planned.index, planned.moved))
    }

    /// Refuses a file that does not lie inside a `data.saf` of `saf_len` bytes, naming it.
    pub fn check_within(&self, saf_len: u64) -> crate::Result<()> {
        for (name, file) in self.files() {
            let end = file.offset.checked_add(u64::from(file.size));
            if end.is_none_or(|end| end > saf_len) {
                return Err(crate::FormatError::invalid(format!(
                    "{} lies past the end of data.saf (offset {}, {} bytes; data.saf has {saf_len})",
                    crate::file_name::decode_ansi(&name),
                    file.offset,
                    file.size
                )));
            }
        }
        Ok(())
    }
}

fn collect<'a>(folder: &'a Folder, prefix: &[u8], out: &mut Vec<(Vec<u8>, &'a SahFile)>) {
    for file in &folder.files {
        out.push(([prefix, name_text(&file.name)].concat(), file));
    }
    for child in &folder.folders {
        let inner = [prefix, name_text(&child.name), b"\\"].concat();
        collect(child, &inner, out);
    }
}
