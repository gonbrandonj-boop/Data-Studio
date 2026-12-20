//! Where a headless start reads a client's files from: its archive (`data.sah`, `data.spk`) or a folder of its
//! extracted files. Read only: nothing here opens a file to write.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use studio_formats::archive::ClientArchive;

use super::map_cli::open;

/// Folders are walked this deep, as the map check walks them.
const MOST_DEPTH: usize = 64;
/// The most files of a folder that are listed: a walk of a whole disk ends here, in words.
const MOST_FILES: usize = 2_000_000;

enum From {
    Pack(Box<ClientArchive>),
    Folder(PathBuf),
}

/// A client's files, by their path in the client (its parts split by `\`).
pub(super) struct Source {
    from: From,
    /// Each file's path as the client names it, and where it is read from: an entry of the archive, or a file.
    names: Vec<String>,
    places: Vec<Place>,
    /// Each path in lower case, to its place in `names`.
    lower: HashMap<String, usize>,
    /// What of a folder was not listed, in words.
    pub skipped: Vec<String>,
}

enum Place {
    Entry(usize),
    File(PathBuf),
}

impl Source {
    /// The client at `path`: an archive's index, or a folder.
    pub fn open(path: &Path) -> Result<Self, String> {
        if path.is_dir() {
            return Self::folder(path);
        }
        let sah = crate::legacy::places::sah_of(path).map_err(|e| e.to_string())?;
        let pack = open(&sah)?;
        let (mut names, mut places) = (Vec::new(), Vec::new());
        for i in 0..pack.entries().len() {
            if !pack.is_shadowed(i) {
                names.push(pack.display_name(i).replace('/', "\\"));
                places.push(Place::Entry(i));
            }
        }
        Ok(Self::of(
            From::Pack(Box::new(pack)),
            names,
            places,
            Vec::new(),
        ))
    }

    /// The folder `root` as a client: every file below it. A folder's own files come in name order, before those of
    /// the folders in it; the folders themselves are walked last first. (A file found by its name alone,
    /// [`Self::find_named`], is the first in that order.)
    pub fn folder(root: &Path) -> Result<Self, String> {
        let (mut names, mut places, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
        let mut walk = vec![(root.to_path_buf(), String::new(), 0usize)];
        while let Some((dir, prefix, depth)) = walk.pop() {
            let read = std::fs::read_dir(&dir).and_then(Iterator::collect::<Result<Vec<_>, _>>);
            let mut entries = match read {
                Ok(entries) => entries,
                // The folder that was asked for must be readable; one below it is named and passed over.
                Err(e) if depth == 0 => {
                    return Err(format!("{} cannot be read: {e}", dir.display()));
                }
                Err(e) => {
                    skipped.push(format!("{prefix}: {e}"));
                    continue;
                }
            };
            entries.sort_by_key(std::fs::DirEntry::file_name);
            for entry in entries {
                let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() && depth >= MOST_DEPTH => {
                        skipped.push(format!("{name}: a folder this deep is not walked"));
                    }
                    Ok(kind) if kind.is_dir() => {
                        walk.push((entry.path(), format!("{name}\\"), depth + 1));
                    }
                    Ok(kind) if kind.is_file() => {
                        names.push(name);
                        places.push(Place::File(entry.path()));
                    }
                    // A link is not followed: a folder linked into itself would never end.
                    Ok(_) => skipped.push(format!(
                        "{name}: neither a file nor a folder (a link is not followed)"
                    )),
                    Err(e) => skipped.push(format!("{name}: {e}")),
                }
                if names.len() > MOST_FILES {
                    return Err(format!(
                        "{} holds more than {MOST_FILES} files: name a client's folder",
                        root.display()
                    ));
                }
            }
        }
        Ok(Self::of(
            From::Folder(root.to_path_buf()),
            names,
            places,
            skipped,
        ))
    }

    fn of(from: From, names: Vec<String>, places: Vec<Place>, skipped: Vec<String>) -> Self {
        let lower = (names.iter().enumerate())
            .map(|(i, n)| (n.to_lowercase(), i))
            .collect();
        Self {
            from,
            names,
            places,
            lower,
            skipped,
        }
    }

    /// Where it reads from, as the start named it.
    pub fn shown(&self) -> String {
        match &self.from {
            From::Pack(pack) => pack.path().display().to_string(),
            From::Folder(root) => root.display().to_string(),
        }
    }

    /// Whether the client is one of Episode 8, when its archive says: `None` for a folder.
    pub fn episode8(&self) -> Option<bool> {
        match &self.from {
            From::Pack(pack) => Some(pack.client().index().version == 1),
            From::Folder(_) => None,
        }
    }

    /// Every file's path in the client, in the order of its list.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The file `name`, whatever the case of its letters; an Episode 8 archive keeps its files below `data\`.
    pub fn find(&self, name: &str) -> Option<usize> {
        let name = name.replace('/', "\\").to_lowercase();
        (self.lower.get(&name))
            .or_else(|| self.lower.get(&format!("data\\{name}")))
            .copied()
    }

    /// The first file whose own name (the part after its last `\`) is `base`, whatever folder it lies in.
    pub fn find_named(&self, base: &str) -> Option<usize> {
        let base = base.to_lowercase();
        (self.names.iter()).position(|n| {
            n.rsplit('\\')
                .next()
                .is_some_and(|b| b.to_lowercase() == base)
        })
    }

    /// The bytes of file `at` of [`Self::names`]; refused in words when it is larger than `most` bytes.
    pub fn read(&self, at: usize, most: u64) -> Result<Vec<u8>, String> {
        let name = &self.names[at];
        let cannot = |e: &dyn std::fmt::Display| format!("{name} cannot be read: {e}");
        let bytes = match (&self.from, &self.places[at]) {
            (From::Pack(pack), Place::Entry(i)) => pack
                .read_entry_prefix(*i, most as usize + 1)
                .map_err(|e| cannot(&e))?,
            (_, Place::File(path)) => {
                let file = std::fs::File::open(path).map_err(|e| cannot(&e))?;
                let mut bytes = Vec::new();
                file.take(most + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| cannot(&e))?;
                bytes
            }
            (From::Folder(_), Place::Entry(_)) => return Err(cannot(&"not a file of the folder")),
        };
        match bytes.len() as u64 > most {
            true => Err(format!("{name} is larger than {most} bytes")),
            false => Ok(bytes),
        }
    }
}

/// The files of one kind a start checks: the one file it names, or those of the client or folder it names.
pub(super) enum Files {
    One(PathBuf),
    Of(Source, Vec<usize>),
}

impl Files {
    /// The files at `path` whose names end in `ext` (with its dot, in lower case): `path` itself when it is one.
    pub fn at(path: &Path, ext: &str) -> Result<Self, String> {
        let is = |name: &str| name.len() > ext.len() && name.to_ascii_lowercase().ends_with(ext);
        if !path.is_dir() && is(&path.to_string_lossy()) {
            // A file that is not there is a place that cannot be read, not a file that failed its trials.
            return match std::fs::metadata(path) {
                Ok(_) => Ok(Self::One(path.to_path_buf())),
                Err(e) => Err(format!("{} cannot be read: {e}", path.display())),
            };
        }
        let source = Source::open(path)?;
        let list = (0..source.names.len())
            .filter(|&i| is(&source.names[i]))
            .collect();
        Ok(Self::Of(source, list))
    }

    pub fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Of(_, list) => list.len(),
        }
    }

    /// Whether the files are of an Episode 8 client, when an archive says: `None` for a file or a folder.
    pub fn episode8(&self) -> Option<bool> {
        match self {
            Self::One(_) => None,
            Self::Of(source, _) => source.episode8(),
        }
    }

    /// File `k`'s name, and its bytes or why they are not read (one larger than `most` bytes is refused).
    pub fn read(&self, k: usize, most: u64) -> (String, Result<Vec<u8>, String>) {
        match self {
            Self::One(path) => {
                let read = || -> std::io::Result<Vec<u8>> {
                    let mut bytes = Vec::new();
                    std::fs::File::open(path)?
                        .take(most + 1)
                        .read_to_end(&mut bytes)?;
                    Ok(bytes)
                };
                let bytes = match read() {
                    Ok(b) if b.len() as u64 > most => Err(format!("larger than {most} bytes")),
                    Ok(b) => Ok(b),
                    Err(e) => Err(format!("cannot be read: {e}")),
                };
                (path.to_string_lossy().into_owned(), bytes)
            }
            Self::Of(source, list) => (source.names[list[k]].clone(), source.read(list[k], most)),
        }
    }

    /// What was read from, and what of it could not be listed, for a report's note.
    pub fn note(&self) -> String {
        let Self::Of(source, _) = self else {
            return String::new();
        };
        let mut note = format!(" Read from {}.", source.shown());
        if !source.skipped.is_empty() {
            let n = source.skipped.len();
            let first: Vec<&str> = source.skipped.iter().take(5).map(String::as_str).collect();
            note.push_str(&format!(
                " {n} of its folders or files were not listed: {}{}.",
                first.join("; "),
                if n > first.len() { "; ..." } else { "" }
            ));
        }
        note
    }
}

/// The folder a loose map `file` is a client's file in: the one above its `world` folder, else the folder it lies
/// in. With the map's path in that client. A path from the folder the program was started in (`world\1.wld`, `1.wld`)
/// is taken from there: its folders are not nameless.
pub(super) fn client_of(file: &Path) -> Option<(PathBuf, String)> {
    let file = &std::path::absolute(file).ok()?;
    let name = file.file_name()?.to_string_lossy().into_owned();
    let dir = file.parent()?;
    let in_world = dir
        .file_name()
        .is_some_and(|d| d.to_string_lossy().eq_ignore_ascii_case("world"));
    match (in_world, dir.parent()) {
        (true, Some(root)) => Some((root.to_path_buf(), format!("world\\{name}"))),
        _ => Some((dir.to_path_buf(), name)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_files_are_found_by_their_client_path_whatever_the_case() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("World").join("Field")).unwrap();
        std::fs::write(dir.path().join("World").join("1.WLD"), b"map").unwrap();
        std::fs::write(dir.path().join("World").join("Field").join("a.dds"), b"dds").unwrap();
        let s = Source::folder(dir.path()).unwrap();
        assert_eq!(s.names().len(), 2);
        assert_eq!(s.episode8(), None);
        let at = s.find("world/1.wld").unwrap();
        assert_eq!(s.read(at, 16).unwrap(), b"map");
        assert_eq!(s.find_named("A.DDS"), s.find(r"world\field\a.dds"));
        assert!(s.find("world\\2.wld").is_none() && s.skipped.is_empty());
        // A file larger than asked for is refused, never cut.
        let why = s.read(at, 2).unwrap_err();
        assert!(why.contains("larger than 2 bytes"), "{why}");
        // A loose map is a file of the folder above its `world` folder.
        let (root, name) = client_of(&dir.path().join("World").join("1.WLD")).unwrap();
        assert_eq!(
            (root.as_path(), name.as_str()),
            (dir.path(), r"world\1.WLD")
        );
        let (root, name) = client_of(&dir.path().join("x.wld")).unwrap();
        assert_eq!((root.as_path(), name.as_str()), (dir.path(), "x.wld"));
        assert!(Source::open(&dir.path().join("none")).is_err());
    }
}
