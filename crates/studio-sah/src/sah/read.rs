//! Reading `data.sah`, and the bytes of `data.saf`.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;

use super::encryption::doc::Verification;
use super::encryption::saf::SafCrypt;
use super::saf_store::{RawSaf, Store as _};
use super::{Folder, Protection, Sah, SahFile, SahKey, Scramble, encryption, envelope, name_text};

/// The largest index the game reads.
pub const MAX_INDEX_BYTES: u64 = 32 * 1024 * 1024;
/// The longest name the plain reader takes and the keyed one.
const MAX_NAME: u32 = 0x400;
/// The characters of a damaged folder's name a refusal quotes: a name may hold up to 1,023 bytes.
const QUOTED: usize = 120;

/// `text` cut to its first [`QUOTED`] characters and "…" when it is longer.
fn shortened(text: &str) -> String {
    match text.char_indices().nth(QUOTED) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}
const MAX_KEYED_NAME: u32 = 0x100;
/// How deep folders nest below the root.
const MAX_DEPTH: usize = 32;
/// The smallest file record (an empty name) and folder (an empty name, no files, no folders).
const MIN_FILE: usize = 4 + 16;
const MIN_FOLDER: usize = 12;

/// The four keyed dwords, by the key index mode 2 gives each.
const DIRECTORY_NAME: usize = 0;
const FILE_COUNT: usize = 1;
const FILE_NAME: usize = 2;
const FOLDER_COUNT: usize = 3;
const COUNT_KEY: &[u8; 16] = b"-JaNdRgUkXp2s5v8";
const MODE_ONE_COUNT_KEY: u8 = b'U';
const NAME_KEY: &[u8] = b"t6w9z$C&F)J@NcRf";
const MODE_ONE_NAME_KEY: &[u8] = b"UZCS";
/// The bit rotations scrambled indexes are known to use on their file counts, in the order they are tried: 5 in one
/// server's client, none (a plain XOR) in two others'.
const SCRAMBLE_ROTATIONS: [u32; 2] = [5, 0];
/// How many root file counts a scrambled index's key is tried for, from the most records down. The bytes after the
/// root's real records read as a few more at most, so the true count is among the first; the bound keeps a crafted
/// index from making the search walk the tree once per record.
const SCRAMBLE_TRIES: u32 = 16;
/// Where the root folder starts: `SAH` (or the bytes in its place), the version, the count and 40 reserved bytes.
const TREE_START: usize = 51;

impl Sah {
    /// Reads and parses the index at `path`. One above [`MAX_INDEX_BYTES`] is refused before it is read.
    pub fn read(path: &Path) -> Result<Self> {
        let len = std::fs::metadata(path)
            .map_err(|e| FormatError::io(path, e))?
            .len();
        if len > MAX_INDEX_BYTES {
            return Err(FormatError::invalid(format!(
                "{} is {len} bytes: an index above 32 MiB is not read",
                path.display()
            )));
        }
        let bytes = std::fs::read(path).map_err(|e| FormatError::io(path, e))?;
        Self::parse(&bytes)
    }

    /// Parses an index: plain first, else through the game's EP8 keying when that walks to the header's file count.
    /// A mode above 2 is refused: the game keys only its names, so both readings reach the count and the bytes cannot
    /// tell which names are right; no client is known to write one.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::parse_with_keys(bytes, &[])
    }

    /// [`Sah::parse`], an index a server encrypted with AES ([`encryption`]) opened with the first of `keys` under which
    /// it reads. A plain or scrambled index needs no key. Without a key that opens it, an encrypted one is refused.
    pub fn parse_with_keys(bytes: &[u8], keys: &[SahKey]) -> Result<Self> {
        Self::parse_with_keys_within(bytes, keys, None)
    }

    /// [`Sah::parse_with_keys`], an encrypted index taken only when every file it names lies within `saf_len` bytes
    /// (its data.saf's length, which an encrypted data.saf's plain bytes never exceed).
    pub fn parse_with_keys_within(
        bytes: &[u8],
        keys: &[SahKey],
        saf_len: Option<u64>,
    ) -> Result<Self> {
        Self::parse_with_keys_cancellable(bytes, keys, saf_len, &Default::default())
    }

    /// [`Sah::parse_with_keys_within`], its search of common layouts (quick: bounded in time) stopped when `cancel` is
    /// set; it then refuses the index with how far the search went.
    pub fn parse_with_keys_cancellable(
        bytes: &[u8],
        keys: &[SahKey],
        saf_len: Option<u64>,
        cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self> {
        // `cancel` stops the recipes' opens too (their key steps and KDFs), not only the search.
        let _cancel = encryption::cancel_scope(cancel);
        let signature = envelope::envelope_of(bytes);
        let read = |plain: &[u8]| read_within(plain, saf_len);
        if signature.is_none() {
            match Self::parse_plain(bytes) {
                Ok(index) => return Ok(index),
                // A plain `SAH` header that does not read as an index: a format may leave its header plain over
                // encrypted bytes, so the stated recipes are tried (no search); the plain error only when none applies.
                Err(e) if bytes.get(..3) == Some(b"SAH") => {
                    return match Self::parse_by_recipe(bytes, keys, saf_len) {
                        Ok(index) => Ok(index),
                        Err(Some(why)) => Err(FormatError::Key(format!(
                            "data.sah did not open with its recipe: {why} (read as a plain index: {e})"
                        ))),
                        Err(None) => Err(e),
                    };
                }
                Err(_) => {}
            }
        }
        let recipe_failed = match Self::parse_by_recipe(bytes, keys, saf_len) {
            Ok(index) => return Ok(index),
            Err(why) => why,
        };
        if let Some((mut index, encryption)) = encryption::open(bytes, keys, read, plausible) {
            index.protection = Some(Protection::Encrypted(Box::new(encryption)));
            return Ok(index);
        }
        // The structured search over the declared common space: a recipe it finds is opened as a stated one is.
        let noise = |plain: &[u8]| index_noise(plain, saf_len);
        let searched = match encryption::detect::open_searched(bytes, keys, &noise, cancel) {
            Ok(key) => match Self::parse_by_recipe(bytes, &[key], saf_len) {
                Ok(index) => return Ok(index),
                Err(why) => why,
            },
            Err(why) => why,
        };
        // A recipe the owner gave says why better than the AES search does.
        if let Some(why) = recipe_failed {
            return Err(FormatError::Key(format!(
                "data.sah did not open with its recipe: {why}"
            )));
        }
        Err(match (not_opened(signature, keys.len()), searched) {
            (FormatError::Key(m), Some(why)) => FormatError::Key(format!("{m} {why}")),
            (e, _) => e,
        })
    }

    /// [`Sah::parse_with_keys_cancellable`] for the index of a data.saf of `saf_len` bytes. One that reads as a plain
    /// index with files past them may have its records' numbers masked: a stated recipe that puts every file within
    /// them, none over part of another, opens it, read only until its tag or [`Sah::confirm_places`] shows it is right
    /// (data.saf may be cut short instead). With none it is given as read, for [`Sah::check_within`] to say which file
    /// does not fit.
    pub fn parse_for_saf(
        bytes: &[u8],
        keys: &[SahKey],
        saf_len: u64,
        cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<Self> {
        let index = Self::parse_with_keys_cancellable(bytes, keys, None, cancel)?;
        if index.protection.is_some() || index.check_within(saf_len).is_ok() {
            return Ok(index);
        }
        let _cancel = encryption::cancel_scope(cancel);
        let by_recipe = keys.iter().find_map(|key| {
            Self::parse_by_recipe(bytes, std::slice::from_ref(key), Some(saf_len))
                .ok()
                .filter(Self::files_apart)
        });
        let Some(mut index) = by_recipe else {
            return Ok(index);
        };
        if let Some(Protection::Layered(l)) = &mut index.protection {
            l.unplaced = !matches!(
                l.verification,
                Verification::VerifiedTag | Verification::VerifiedChunks
            );
        }
        Ok(index)
    }

    /// `bytes` opened by the first of `keys`' recipes under which they read as an index ([`read_within`]); else why
    /// the first did not, when one was tried.
    pub(super) fn parse_by_recipe(
        bytes: &[u8],
        keys: &[SahKey],
        saf_len: Option<u64>,
    ) -> std::result::Result<Self, Option<String>> {
        let (mut index, layered) =
            encryption::open_layered(bytes, keys, |plain| read_within(plain, saf_len))?;
        index.protection = Some(Protection::Layered(Box::new(layered)));
        Ok(index)
    }

    pub(crate) fn parse_plain(bytes: &[u8]) -> Result<Self> {
        if bytes.get(..3) != Some(b"SAH") {
            return Self::parse_scrambled(bytes).ok_or_else(|| {
                FormatError::invalid(
                    "data.sah does not start with SAH, and it is not a scrambled index either: it is not an old client's index",
                )
            });
        }
        let mut r = ByteReader::new(bytes, "data.sah");
        r.take(3)?;
        let version = r.u32()?;
        let count = r.u32()?;
        let reserved = r.array::<40>()?;
        if version > 2 {
            return Err(FormatError::Unsupported(format!(
                "data.sah is in mode {version}; only modes 0, 1 and 2 are known, so it is not opened"
            )));
        }
        let start = r.position();
        let (walk, keyed) = match Walk::run(bytes, start, 0, None) {
            Ok(walk) if walk.files == u64::from(count) => (walk, None),
            plain if version > 0 => match (plain, Walk::run(bytes, start, version, None)) {
                (_, Ok(walk)) if walk.files == u64::from(count) => (walk, Some(version)),
                (Ok(walk), _) => return Err(short(count, &walk, None)),
                (Err(_), Ok(walk)) => return Err(short(count, &walk, Some(version))),
                (Err(e), Err(_)) => return Err(e),
            },
            Ok(walk) => return Err(short(count, &walk, None)),
            Err(e) => return Err(e),
        };
        Ok(Self {
            version,
            reserved,
            root: walk.root,
            tail: bytes[walk.end..].to_vec(),
            keyed,
            protection: None,
        })
    }

    /// A scrambled index: the layout of version 0 with other bytes in place of `SAH` and every folder's file count
    /// stored as `rotl(count, rotation) ^ key`, for a rotation of [`SCRAMBLE_ROTATIONS`]. The key is the one under which
    /// the tree walks to the header's file count (which is stored plain). The root's real count is at most the records that follow it, so a key is tried for
    /// each count from that many down, [`SCRAMBLE_TRIES`] counts at most.
    fn parse_scrambled(bytes: &[u8]) -> Option<Self> {
        let mut r = ByteReader::new(bytes, "data.sah");
        r.take(3).ok()?;
        let version = r.u32().ok()?;
        let count = r.u32().ok()?;
        let reserved = r.array::<40>().ok()?;
        // An empty one is no index: a zero-filled header (an encrypted file's) would read as one.
        if version != 0 || count == 0 {
            return None;
        }
        let (stored, records) = root_records(bytes)?;
        let counts = (records.saturating_sub(SCRAMBLE_TRIES - 1)..=records).rev();
        let tries = SCRAMBLE_ROTATIONS
            .iter()
            .flat_map(|&rotation| counts.clone().map(move |n| (rotation, n)));
        tries.into_iter().find_map(|(rotation, n)| {
            let scramble = Scramble {
                key: stored ^ n.rotate_left(rotation),
                rotation,
                magic: [bytes[0], bytes[1], bytes[2]],
            };
            let walk = Walk::run(bytes, TREE_START, 0, Some(scramble)).ok()?;
            (walk.files == u64::from(count)).then(|| Self {
                version,
                reserved,
                root: walk.root,
                tail: bytes[walk.end..].to_vec(),
                keyed: None,
                protection: Some(Protection::Scrambled(scramble)),
            })
        })
    }
}

/// How much `index` reads as an index does, to choose among recipes under which it reads alike in all that is checked
/// (CBC's other chunk IVs garble a block a chunk, in names or numbers the walk takes): its bytes that are zero or text
/// (names, the small numbers' high bytes), which random bytes seldom are, reserved bytes that are alike, and files that
/// follow one another in data.saf.
fn plausible(index: &Sah) -> usize {
    fn plain(b: &u8) -> bool {
        *b == 0 || (0x20..0x7F).contains(b)
    }
    fn count(folder: &Folder) -> usize {
        let file = |f: &SahFile| {
            f.name.iter().filter(|b| plain(b)).count()
                + f.offset.to_le_bytes().iter().filter(|b| plain(b)).count()
                + f.size.to_le_bytes().iter().filter(|b| plain(b)).count()
                + f.kept.to_le_bytes().iter().filter(|b| plain(b)).count()
        };
        folder.name.iter().filter(|b| plain(b)).count()
            + folder.files.iter().map(file).sum::<usize>()
            + folder.folders.iter().map(count).sum::<usize>()
    }
    // The reserved bytes are alike in an index (zeros, or one value), and a CBC IV wrong past the bytes the first block
    // checks changes one or two of them: how many hold the commonest value.
    let mut seen = [0usize; 256];
    index.reserved.iter().for_each(|&b| seen[b as usize] += 1);
    let alike = seen.iter().max().copied().unwrap_or(0);
    // Files lie one after another in data.saf, in the index's order: a bit flipped in an offset or a size breaks that.
    let files = index.files();
    let adjacent = files
        .windows(2)
        .filter(|w| w[0].1.offset.saturating_add(u64::from(w[0].1.size)) == w[1].1.offset)
        .count();
    // Not the tail: a reading that runs on into a trailer has more of it, a third of noise reading as text.
    count(&index.root) + alike + adjacent
}

/// `plain` read as a plain index, its files within `saf_len` bytes when given.
fn read_within(plain: &[u8], saf_len: Option<u64>) -> Option<Sah> {
    Sah::parse_plain(plain)
        .ok()
        .filter(|i| i.protection.is_none())
        .filter(|i| saf_len.is_none_or(|n| i.check_within(n).is_ok()))
}

/// How many bytes of noise follow the index `plain` holds (past its free list; all of its tail, and one more, when it
/// has none), when it reads as [`Sah::parse_with_keys_within`] takes one: a data end past the true one leaves noise.
pub(crate) fn index_noise(plain: &[u8], saf_len: Option<u64>) -> Option<usize> {
    let index = read_within(plain, saf_len)?;
    Some(match super::tail::FreeList::prefix(&index.tail) {
        Some((_, list)) => index.tail.len() - list,
        None => index.tail.len() + 1,
    })
}

/// Where the index at the start of `plain` ends: its tree and the free list after it (what follows is not read).
pub(crate) fn index_end(plain: &[u8]) -> Option<usize> {
    let index = Sah::parse_plain(plain).ok()?;
    let (_, list) = super::tail::FreeList::prefix(&index.tail)?;
    Some(plain.len() - index.tail.len() + list)
}

/// The root folder's stored file count, and how many file records follow it that read as files (the true count, or
/// one more when the folder count after them reads as a record too).
fn root_records(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut r = ByteReader::new(bytes, "data.sah");
    r.take(TREE_START).ok()?;
    let len = r.u32().ok()?;
    r.take(len as usize).ok()?;
    let stored = r.u32().ok()?;
    let mut records = 0u32;
    while r
        .u32()
        .ok()
        .filter(|&len| len <= MAX_NAME)
        .is_some_and(|len| r.take(len as usize).is_ok())
        && r.take(16).is_ok()
    {
        records += 1;
    }
    Some((stored, records))
}

/// The game never compares the header's count; the plan refuses a tree that differs.
fn short(count: u32, walk: &Walk, keyed: Option<u32>) -> FormatError {
    let how = keyed.map_or(String::new(), |mode| {
        format!(", read through the game's EP8 keying (mode {mode}),")
    });
    FormatError::invalid(format!(
        "data.sah says it holds {count} files, but its tree{how} holds {}",
        walk.files
    ))
}

/// One walk of the tree, with or without the game's EP8 keying.
struct Walk {
    root: Folder,
    files: u64,
    end: usize,
}

struct Walker<'a> {
    r: ByteReader<'a>,
    mode: u32,
    /// How a scrambled index stores its file counts ([`Sah::parse_scrambled`]): only they are scrambled.
    scramble: Option<Scramble>,
    files: u64,
    /// The smallest bytes the files and folders declared but not read yet still need. Every count is checked against
    /// the bytes left with all of them, so nested counts cannot promise more than the index holds.
    owed: usize,
}

impl Walk {
    fn run(bytes: &[u8], start: usize, mode: u32, scramble: Option<Scramble>) -> Result<Self> {
        let mut r = ByteReader::new(bytes, "data.sah");
        r.take(start)?;
        let mut w = Walker {
            r,
            mode,
            scramble,
            files: 0,
            owed: 0,
        };
        let root = w.folder(0)?;
        Ok(Self {
            root,
            files: w.files,
            end: w.r.position(),
        })
    }
}

impl Walker<'_> {
    /// A dword, unkeyed as `DecodeCount` does.
    fn count(&mut self, field: usize) -> Result<u32> {
        let stored = self.r.u32()?;
        if let (Some(s), FILE_COUNT) = (self.scramble, field) {
            return Ok((stored ^ s.key).rotate_right(s.rotation));
        }
        Ok(match self.mode {
            1 => stored ^ u32::from(MODE_ONE_COUNT_KEY),
            2 => stored ^ u32::from(COUNT_KEY[field]),
            _ => stored,
        })
    }

    /// A name's stored bytes, unkeyed as `DecodeName` does.
    fn name(&mut self, field: usize) -> Result<Vec<u8>> {
        let at = self.r.position();
        let len = self.count(field)?;
        let max = if self.mode > 0 {
            MAX_KEYED_NAME
        } else {
            MAX_NAME
        };
        if len > max {
            return Err(FormatError::invalid(format!(
                "data.sah: a name of {len} bytes at offset {at}; the game reads at most {max}"
            )));
        }
        let mut name = self.r.take(len as usize)?.to_vec();
        let key = match self.mode {
            0 => &[][..],
            1 => MODE_ONE_NAME_KEY,
            _ => NAME_KEY,
        };
        if !key.is_empty() {
            for i in (0..name.len()).step_by(2) {
                name[i] ^= key[i % key.len()];
            }
        }
        Ok(name)
    }

    /// Takes on `count` items of at least `min` bytes each, refused when they and all those declared before them do
    /// not fit in the bytes left.
    fn promise(&mut self, count: u32, min: usize, what: &str, which: &str) -> Result<()> {
        let owed = (count as usize)
            .checked_mul(min)
            .and_then(|n| n.checked_add(self.owed))
            .filter(|&owed| owed <= self.r.remaining());
        self.owed = owed.ok_or_else(|| {
            FormatError::invalid(format!(
                "data.sah: {which} says it holds {count} {what}, more than the index has room for"
            ))
        })?;
        Ok(())
    }

    /// A folder whose `MIN_FOLDER` bytes its parent promised. Nothing is reserved from a count: the vectors grow
    /// with what is read.
    fn folder(&mut self, depth: usize) -> Result<Folder> {
        let at = self.r.position();
        if depth > MAX_DEPTH {
            return Err(FormatError::invalid(format!(
                "data.sah: folders nested deeper than {MAX_DEPTH} at offset {at}"
            )));
        }
        let name = self.name(DIRECTORY_NAME)?;
        let which = match depth {
            0 => "the root folder".to_owned(),
            _ => format!(
                "the folder {:?} at offset {at}",
                shortened(&decode_ansi(name_text(&name)))
            ),
        };
        let count = self.count(FILE_COUNT)?;
        self.promise(count, MIN_FILE, "files", &which)?;
        let mut files = Vec::new();
        for _ in 0..count {
            self.owed -= MIN_FILE;
            files.push(SahFile {
                name: self.name(FILE_NAME)?,
                offset: self.r.u64()?,
                size: self.r.u32()?,
                kept: self.r.u32()?,
            });
        }
        self.files += u64::from(count);
        let children = self.count(FOLDER_COUNT)?;
        self.promise(children, MIN_FOLDER, "folders", &which)?;
        let mut folders = Vec::new();
        for _ in 0..children {
            self.owed -= MIN_FOLDER;
            folders.push(self.folder(depth + 1)?);
        }
        Ok(Folder {
            name,
            files,
            folders,
        })
    }
}

/// An open `data.saf` (or its numbered parts), read at 64-bit offsets; through its recipes when it has them
/// ([`Saf::attach`]): an offset and a size are then of its plain bytes, and an entry's bytes are opened.
#[derive(Debug)]
pub struct Saf {
    raw: RawSaf,
    path: PathBuf,
    crypt: Option<std::sync::Arc<SafCrypt>>,
    /// Stops its reads through a recipe once set ([`Saf::set_cancel`]).
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Saf {
    /// `path`, or its parts (`data.saf.001` on) when there is no such file.
    pub fn open(path: &Path) -> Result<Self> {
        // A save stopped while putting a new data.saf and data.sah in place: finished first.
        super::saf_store::finish_reseal(path).map_err(|e| FormatError::io(path, e))?;
        let raw = match File::open(path) {
            Ok(file) => RawSaf::one(file, path),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                match RawSaf::split(path, |p| File::open(p)) {
                    Ok(Some(raw)) => Ok(raw),
                    Ok(None) => Err(e),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        };
        Ok(Self::from_raw(
            raw.map_err(|e| FormatError::io(path, e))?,
            path,
        ))
    }

    /// The parts or file `raw` holds, named `path`.
    pub fn from_raw(raw: RawSaf, path: &Path) -> Self {
        Self {
            raw,
            path: path.to_path_buf(),
            crypt: None,
            cancel: None,
        }
    }

    /// [`Saf::attach_with_index`], without the index's stored bytes.
    #[cfg(test)]
    pub fn attach(&mut self, index: &Sah, keys: &[SahKey]) -> Result<()> {
        self.crypt = SafCrypt::attach(index, keys, &self.raw)
            .map_err(FormatError::Key)?
            .map(std::sync::Arc::new);
        Ok(())
    }

    /// [`Saf::attach`], its recipes given `stored`, the data.sah `index` was read from as stored (a salt or blob a
    /// recipe reads from it).
    pub fn attach_with_index(&mut self, index: &Sah, stored: &[u8], keys: &[SahKey]) -> Result<()> {
        self.crypt = SafCrypt::attach_with_index(index, stored, keys, &self.raw)
            .map_err(FormatError::Key)?
            .map(std::sync::Arc::new);
        Ok(())
    }

    /// From now on its reads through a recipe stop, refused, once `flag` is set.
    pub fn set_cancel(&mut self, flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
        self.cancel = Some(flag);
    }

    /// Its recipes, when it was opened with them.
    pub fn crypt(&self) -> Option<&SafCrypt> {
        self.crypt.as_deref()
    }

    /// The bytes on the disk.
    pub fn raw(&self) -> &RawSaf {
        &self.raw
    }

    /// Whether it holds no bytes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Its plain bytes: an entry's offset counts in them.
    pub fn len(&self) -> u64 {
        match &self.crypt {
            Some(c) => c.len(&self.raw),
            None => self.raw.len(),
        }
    }

    /// Why the plain size of the entry stored at `offset` (`size` its index size) is not confirmed
    /// ([`encryption::PLAIN_SIZE_UNCONFIRMED`]): its label, shown beside it; it reads as its recipe yields, and no save
    /// rewrites or moves it. Opened to find out when it was not yet read. `None` without a per-entry recipe.
    pub fn unconfirmed(&self, offset: u64, size: u32) -> Result<Option<String>> {
        let Some(c) = self.crypt.as_ref().filter(|c| c.per_entry()) else {
            return Ok(None);
        };
        if c.unconfirmed(offset, u64::from(size)).is_none()
            && let Err(e) = self.read(offset, size)
        {
            // Not opening labels it, unless it is no entry at all.
            return c.unconfirmed(offset, u64::from(size)).map(Some).ok_or(e);
        }
        Ok(c.unconfirmed(offset, u64::from(size)))
    }

    /// `size` bytes from `offset`, refused when they are not all inside the file. Through a per-entry recipe `size`
    /// is the index's stored size: the entry's plain bytes, all of them (as many as its recipe yields) when
    /// `size` is its size, else its first `size`.
    pub fn read(&self, offset: u64, size: u32) -> Result<Vec<u8>> {
        let len = self.len();
        let inside = offset
            .checked_add(u64::from(size))
            .is_some_and(|end| end <= len);
        if !inside {
            return Err(FormatError::invalid(format!(
                "{size} bytes at offset {offset} lie past the end of data.saf ({len} bytes)"
            )));
        }
        if let Some(c) = &self.crypt {
            let _cancel = self.cancel.as_ref().map(encryption::cancel_scope);
            return c.read(&self.raw, offset, u64::from(size)).map_err(|why| {
                FormatError::Key(format!(
                    "data.saf could not be read through its recipe: {why}"
                ))
            });
        }
        let mut out = vec![0u8; size as usize];
        self.raw
            .read_at(offset, &mut out)
            .map_err(|e| FormatError::io(&self.path, e))?;
        Ok(out)
    }
}

/// Why an index that is not plain or scrambled was not opened: with the header of [`envelope`] it is encrypted; else
/// it may be, with a key the studio was not given.
fn not_opened(signature: Option<[u8; 4]>, keys: usize) -> FormatError {
    const ADD: &str = "add that server's key file under Keys (in the sidebar) and open it again";
    const STATE: &str = "If the key is right, its server's layout may be one the studio does not find by itself (a \
         PBKDF2 or HKDF key derivation, an unusual header): state it with the key under Keys, or add its server's recipe \
         file there";
    match (signature, keys) {
        (Some(s), 0) => FormatError::Key(format!(
            "data.sah is encrypted (AES-GCM, signature {}): it opens only with its server's key. To open it, {ADD}.",
            envelope::signature_text(&s)
        )),
        (Some(s), n) => FormatError::Key(format!(
            "data.sah is encrypted (AES-GCM, signature {}), and none of the {n} data.sah keys opens it: {ADD}.",
            envelope::signature_text(&s)
        )),
        (None, 0) => FormatError::invalid(format!(
            "data.sah does not start with SAH, and it is not a scrambled index either: it is not an old client's index \
             as it is. If its server encrypted it with AES, {ADD}."
        )),
        (None, n) => FormatError::Key(format!(
            "data.sah is not a plain or scrambled index, and none of the {n} data.sah keys opens it as AES. If its \
             server encrypted it, {ADD}. {STATE}."
        )),
    }
}
