//! The new index a save writes: the edits applied to the tree in memory, each name checked, and the new files placed
//! after `data.saf`'s end. Nothing here touches the disk.

use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, fold, name_problem};

use super::edit::Edit;
use super::{Folder, Sah, SahFile, name_hash, name_text};

/// The longest path the game reads, and the most parts in one.
const MAX_PATH: usize = 240;
const MAX_PARTS: usize = 32;
/// The most bytes of one name: EP8's game reads a name, its end byte included, into 256 bytes.
const MAX_NAME: usize = 255;
/// The game reads at most this many files, and as many folders.
const MAX_ENTRIES: usize = 100_000;

/// The index after the edits, and the files whose bytes are appended: each one's place in [`Sah::files`] and the edit
/// that holds its bytes, in the order of their offsets.
pub(super) struct Planned {
    pub(super) index: Sah,
    pub(super) moved: Vec<(usize, usize)>,
    /// The length of `data.saf` after the save.
    pub(super) end: u64,
}

/// A folder while the edits are planned.
struct Node {
    name: Vec<u8>,
    files: Vec<Item>,
    folders: Vec<Node>,
    /// Made or renamed by an edit: its path and every path below it are new.
    changed: bool,
}

struct Item {
    file: SahFile,
    /// Its place in the index as opened; `None` for an added file.
    entry: Option<usize>,
    /// The edit whose bytes it takes.
    bytes: Option<usize>,
    /// Added or renamed: its name is new in its folder.
    changed: bool,
    /// Its name hash in the index as opened; `None` for an added file.
    was: Option<u32>,
}

impl Node {
    /// `folder`, its files numbered from `next` in the order of [`Sah::files`].
    fn of(folder: &Folder, next: &mut usize) -> Self {
        let files = folder
            .files
            .iter()
            .map(|file| {
                *next += 1;
                Item {
                    file: file.clone(),
                    entry: Some(*next - 1),
                    bytes: None,
                    changed: false,
                    was: Some(name_hash(name_text(&file.name))),
                }
            })
            .collect();
        let folders = folder.folders.iter().map(|f| Self::of(f, next)).collect();
        Self {
            name: folder.name.clone(),
            files,
            folders,
            changed: false,
        }
    }

    fn empty(name: &[u8]) -> Self {
        Self {
            name: stored(name),
            files: Vec::new(),
            folders: Vec::new(),
            changed: true,
        }
    }

    /// The folder holding entry `entry`, and the file's place in it.
    fn holding(&mut self, entry: usize) -> Option<(&mut Self, usize)> {
        if let Some(i) = self.files.iter().position(|f| f.entry == Some(entry)) {
            return Some((self, i));
        }
        self.folders.iter_mut().find_map(|f| f.holding(entry))
    }

    /// Whether a file or folder here, but the file or folder at `but`, has `name` as the game folds it.
    fn has(&self, name: &[u8], but: (Option<usize>, Option<usize>)) -> bool {
        let name = fold(name);
        let same = |stored: &[u8]| fold(name_text(stored)) == name;
        let files = self.files.iter().map(|f| f.file.name.as_slice());
        let folders = self.folders.iter().map(|f| f.name.as_slice());
        files.enumerate().any(|(i, n)| Some(i) != but.0 && same(n))
            || folders
                .enumerate()
                .any(|(i, n)| Some(i) != but.1 && same(n))
    }

    /// The place of the folder named `name` here; refused when two have it, as the client would read only one.
    fn child(&self, name: &[u8], path: &[u8]) -> Result<Option<usize>> {
        let folded = fold(name);
        let mut found = (self.folders.iter().enumerate())
            .filter(|(_, f)| fold(name_text(&f.name)) == folded)
            .map(|(i, _)| i);
        let first = found.next();
        if found.next().is_some() {
            return Err(FormatError::invalid(format!(
                "data.sah holds two folders named {} on the way to {}: it is not changed",
                decode_ansi(name),
                decode_ansi(path)
            )));
        }
        Ok(first)
    }
}

/// The alignment a re-laid data.saf keeps its files at: the largest power of two (16 to 64 KiB) every file but those at
/// 0 or empty starts at a multiple of, when at least three do; 1 (packed end to end) otherwise. A file a save appends
/// starts at a multiple of it, as its neighbours do.
pub(super) fn alignment(index: &Sah) -> u64 {
    const LEAST: u64 = 16;
    const MOST: u64 = 64 * 1024;
    let offsets: Vec<u64> = index
        .files()
        .iter()
        .map(|(_, f)| f.offset)
        .filter(|&o| o > 0)
        .collect();
    let all = offsets.iter().fold(0u64, |a, o| a | o);
    if offsets.len() < 3 {
        return 1;
    }
    let align = (1u64 << all.trailing_zeros()).min(MOST);
    if align >= LEAST { align } else { 1 }
}

/// `at` up to the next multiple of `align` (a power of two); `None` past 64 bits.
pub(super) fn align_up(at: u64, align: u64) -> Option<u64> {
    at.checked_add(align - 1).map(|a| a & !(align - 1))
}

pub(super) fn plan(old: &Sah, edits: &[Edit], saf_len: u64) -> Result<Planned> {
    let mut root = Node::of(&old.root, &mut 0);
    let root_name = name_text(&old.root.name);
    for (i, edit) in edits.iter().enumerate() {
        change(&mut root, root_name, i, edit)?;
    }
    let mut finish = Finish {
        end: saf_len,
        align: alignment(old),
        files: 0,
        folders: 0,
        moved: Vec::new(),
    };
    let folder = finish.folder(root, root_name, false)?;
    if finish.files > MAX_ENTRIES || finish.folders > MAX_ENTRIES {
        return Err(FormatError::invalid(format!(
            "The new index would hold {} files in {} folders: the game reads at most {MAX_ENTRIES} of each. Nothing was \
             saved.",
            finish.files, finish.folders
        )));
    }
    let index = Sah {
        version: old.version,
        reserved: old.reserved,
        root: folder,
        tail: old.tail.clone(),
        keyed: old.keyed,
        protection: old.protection.clone(),
    };
    Ok(Planned {
        index,
        moved: finish.moved,
        end: finish.end,
    })
}

fn change(root: &mut Node, root_name: &[u8], i: usize, edit: &Edit) -> Result<()> {
    let there =
        |path: &[u8]| FormatError::invalid(format!("{} is there already", decode_ansi(path)));
    match edit {
        Edit::Add { path, bytes } => {
            let parts = parts(root_name, path)?;
            let Some((name, on_the_way)) = parts.split_last() else {
                return Err(FormatError::invalid("A file or folder needs a name"));
            };
            check_name(name)?;
            check_path(path)?;
            let size = size(path, bytes)?;
            let folder = make_folders(root, on_the_way, path)?;
            if folder.has(name, (None, None)) {
                return Err(there(path));
            }
            folder.files.push(Item {
                // The last dword is never read by the game; 0 as EP6 and EP8 write it.
                file: SahFile {
                    name: stored(name),
                    offset: 0,
                    size,
                    kept: 0,
                },
                entry: None,
                bytes: Some(i),
                changed: true,
                was: None,
            });
        }
        Edit::Replace { entry, bytes } => {
            let (folder, k) = holding(root, *entry)?;
            let item = &mut folder.files[k];
            item.file.size = size(name_text(&item.file.name), bytes)?;
            item.bytes = Some(i);
        }
        Edit::RenameFile { entry, name } => {
            check_name(name)?;
            let (folder, k) = holding(root, *entry)?;
            if folder.has(name, (Some(k), None)) {
                return Err(there(name));
            }
            folder.files[k].file.name = stored(name);
            folder.files[k].changed = true;
        }
        Edit::RenameFolder { path, name } => {
            check_name(name)?;
            let (parent, k) = existing(root, root_name, path)?;
            if parent.has(name, (None, Some(k))) {
                return Err(there(name));
            }
            parent.folders[k].name = stored(name);
            parent.folders[k].changed = true;
        }
        Edit::DeleteFile { entry } => {
            let (folder, k) = holding(root, *entry)?;
            folder.files.remove(k);
        }
        Edit::DeleteFolder { path } => {
            let (parent, k) = existing(root, root_name, path)?;
            parent.folders.remove(k);
        }
        Edit::CreateFolder { path } => {
            let parts = parts(root_name, path)?;
            let Some((name, on_the_way)) = parts.split_last() else {
                return Err(FormatError::invalid(
                    "The client's top folder is there already",
                ));
            };
            check_name(name)?;
            check_path(path)?;
            let parent = make_folders(root, on_the_way, path)?;
            if parent.has(name, (None, None)) {
                return Err(there(path));
            }
            parent.folders.push(Node::empty(name));
        }
    }
    Ok(())
}

fn holding(root: &mut Node, entry: usize) -> Result<(&mut Node, usize)> {
    root.holding(entry).ok_or_else(|| {
        FormatError::invalid(format!(
            "There is no entry {entry} in data.sah, or an earlier change deleted it"
        ))
    })
}

/// The parts of `path` below the root.
fn parts<'a>(root: &[u8], path: &'a [u8]) -> Result<Vec<&'a [u8]>> {
    let rest = if root.is_empty() {
        Some(path)
    } else {
        match path.split_at_checked(root.len()) {
            Some((head, rest)) if fold(head) == fold(root) => match rest {
                [] => Some(rest),
                [b'\\', rest @ ..] => Some(rest),
                _ => None,
            },
            _ => None,
        }
    };
    let rest = rest.ok_or_else(|| {
        FormatError::invalid(format!(
            "{} is not in the client's {} folder",
            decode_ansi(path),
            decode_ansi(root)
        ))
    })?;
    Ok(match rest {
        [] => Vec::new(),
        _ => rest.split(|&b| b == b'\\').collect(),
    })
}

/// The folder `on_the_way` leads to, with those on the way that are not there made.
fn make_folders<'a>(
    mut node: &'a mut Node,
    on_the_way: &[&[u8]],
    path: &[u8],
) -> Result<&'a mut Node> {
    for part in on_the_way {
        let k = match node.child(part, path)? {
            Some(k) => k,
            None => {
                if node.has(part, (None, None)) {
                    return Err(FormatError::invalid(format!(
                        "{}: {} is a file in data.sah, not a folder",
                        decode_ansi(path),
                        decode_ansi(part)
                    )));
                }
                node.folders.push(Node::empty(part));
                node.folders.len() - 1
            }
        };
        node = &mut node.folders[k];
    }
    Ok(node)
}

/// The folder holding the folder `path`, and its place there.
fn existing<'a>(
    root: &'a mut Node,
    root_name: &[u8],
    path: &[u8],
) -> Result<(&'a mut Node, usize)> {
    let parts = parts(root_name, path)?;
    let Some((last, on_the_way)) = parts.split_last() else {
        return Err(FormatError::invalid(
            "The client's top folder is not renamed or deleted",
        ));
    };
    let missing = || {
        FormatError::invalid(format!(
            "There is no folder {} in data.sah",
            decode_ansi(path)
        ))
    };
    let mut node = root;
    for part in on_the_way {
        let k = node.child(part, path)?.ok_or_else(missing)?;
        node = &mut node.folders[k];
    }
    let k = node.child(last, path)?.ok_or_else(missing)?;
    Ok((node, k))
}

/// The tree being written: each new file placed from `end` on in the order of [`Sah::files`], files and folders counted.
struct Finish {
    end: u64,
    /// Each moved file starts at a multiple of it ([`alignment`]).
    align: u64,
    files: usize,
    folders: usize,
    moved: Vec<(usize, usize)>,
}

impl Finish {
    /// The tree of `node`, whose path is `path` (the root's name for the root). Each path an edit made new is checked by
    /// the game's rule; below a renamed folder only a path's length can be new.
    fn folder(&mut self, node: Node, path: &[u8], changed: bool) -> Result<Folder> {
        self.folders += 1;
        let prefix = if path.is_empty() {
            Vec::new()
        } else {
            [path, b"\\"].concat()
        };
        let full = |name: &[u8]| [prefix.as_slice(), name_text(name)].concat();
        check_files(&node.files, changed, &full)?;
        let mut files = Vec::with_capacity(node.files.len());
        for mut item in node.files {
            if let Some(edit) = item.bytes {
                item.file.offset = align_up(self.end, self.align).ok_or_else(|| {
                    FormatError::invalid("The new files do not fit in data.saf's 64-bit offsets")
                })?;
                self.end = (item.file.offset)
                    .checked_add(u64::from(item.file.size))
                    .ok_or_else(|| {
                        FormatError::invalid(
                            "The new files do not fit in data.saf's 64-bit offsets",
                        )
                    })?;
                self.moved.push((self.files, edit));
            }
            self.files += 1;
            files.push(item.file);
        }
        let mut folders = Vec::with_capacity(node.folders.len());
        for child in node.folders {
            let path = full(&child.name);
            if child.changed {
                check_path(&path)?;
            } else if changed {
                check_length(&path)?;
            }
            let below = changed || child.changed;
            folders.push(self.folder(child, &path, below)?);
        }
        Ok(Folder {
            name: node.name,
            files,
            folders,
        })
    }
}

/// Refuses an added or renamed file of `files` whose path the game would skip, or whose name hash another file there
/// has: the game finds a folder's files by that hash and keeps the later one for both.
fn check_files(files: &[Item], below_changed: bool, full: &dyn Fn(&[u8]) -> Vec<u8>) -> Result<()> {
    let hashes: Vec<u32> = if files.iter().any(|f| f.changed) {
        files
            .iter()
            .map(|f| name_hash(name_text(&f.file.name)))
            .collect()
    } else {
        Vec::new()
    };
    for (k, item) in files.iter().enumerate() {
        let path = full(&item.file.name);
        if !item.changed {
            if below_changed {
                check_length(&path)?;
            }
            continue;
        }
        check_path(&path)?;
        if item.was == Some(hashes[k]) {
            // The same hash (a rename of case only): the game reads the folder as it did.
            continue;
        }
        let twin = hashes
            .iter()
            .enumerate()
            .position(|(i, &h)| i != k && h == hashes[k]);
        if let Some(i) = twin {
            return Err(FormatError::invalid(format!(
                "{} and {} would be one file to the game: it finds a folder's files by a hash of their names, and \
                 these two names have the same one. Choose another name.",
                decode_ansi(&path),
                decode_ansi(&full(&files[i].file.name))
            )));
        }
    }
    Ok(())
}

fn stored(name: &[u8]) -> Vec<u8> {
    [name, b"\0"].concat()
}

/// Refuses one name as an edit gives it: empty, holding `\` or a control byte (the game reads a name only up to its
/// NUL), or over 255 bytes. The path it makes goes through the game's rule as well.
fn check_name(name: &[u8]) -> Result<()> {
    let shown = shown(name);
    let why = if name.is_empty() {
        "A file or folder needs a name".to_owned()
    } else if name.contains(&b'\\') {
        format!("{shown}: a name cannot hold \\")
    } else if let Some(&b) = name.iter().find(|&&b| b < 0x20) {
        format!("{shown}: a name cannot hold the control byte {b:#04x}")
    } else if name.len() > MAX_NAME {
        format!(
            "{shown} is {} bytes long: a name may have at most {MAX_NAME} bytes",
            name.len()
        )
    } else {
        return Ok(());
    };
    Err(FormatError::invalid(why))
}

/// Refuses a path the game would skip; the words say why.
fn check_path(path: &[u8]) -> Result<()> {
    if name_problem(path).is_none() {
        return Ok(());
    }
    check_length(path)?;
    let shown = shown(path);
    let parts = || path.split(|&b| b == b'\\');
    let odd = |&&b: &&u8| b < 0x20 || b == 0x7F || b"/:*?\"<>|".contains(&b);
    let why = if let Some(&b) = path.iter().find(odd) {
        let what = match b {
            0..0x20 => format!("the control byte {b:#04x}"),
            0x7F => "the byte 0x7f".to_owned(),
            _ => char::from(b).to_string(),
        };
        format!("{shown}: a name cannot hold {what}")
    } else if parts().any(<[u8]>::is_empty) {
        "A file or folder needs a name".to_owned()
    } else if parts().any(|p| matches!(p.last(), Some(b'.' | b' '))) {
        // Windows drops them, so the file could not be extracted under its own name.
        format!("{shown}: a name cannot end with a dot or a space")
    } else if parts().count() > MAX_PARTS {
        format!("{shown}: the game reads folders at most {MAX_PARTS} deep")
    } else {
        format!(
            "{shown}: CON, PRN, AUX, NUL, COM1 to COM9 and LPT1 to LPT9 are names Windows keeps for devices"
        )
    };
    Err(FormatError::invalid(why))
}

/// A name in words, each control byte written out as `\x..` (raw, a NUL shows as nothing and a tab as
/// a gap or a box).
fn shown(name: &[u8]) -> String {
    decode_ansi(name)
        .chars()
        .map(|c| match c.is_control() {
            true => format!("\\x{:02x}", u32::from(c)),
            false => c.to_string(),
        })
        .collect()
}

fn check_length(path: &[u8]) -> Result<()> {
    if path.len() <= MAX_PATH {
        return Ok(());
    }
    Err(FormatError::invalid(format!(
        "{} is {} bytes long: the game reads paths of at most {MAX_PATH} bytes",
        shown(path),
        path.len()
    )))
}

fn size(name: &[u8], bytes: &[u8]) -> Result<u32> {
    u32::try_from(bytes.len()).map_err(|_| {
        FormatError::invalid(format!(
            "{} is {} bytes: data.sah holds sizes up to 4,294,967,295 bytes",
            decode_ansi(name),
            bytes.len()
        ))
    })
}
