//! A folder of an old client's extracted files read as that client, so it opens in the same
//! view, with the same commands, as a `data.sah` does ([`super::client`]). Its index is made from the folder's
//! listing: a tree with an unnamed root, each folder's files and folders in the order their names fold, its empty
//! folders too, of the version its place keeps (no byte of a folder tells EP8's: 1 for Episode 8, else 0). A
//! file's offset is no place in a `data.saf`: it stands for the file's path, so a change list made against the folder
//! keeps finding its files when another program changes other files. Its bytes are read from the disk, still the size
//! listed ([`ClientArchive::read_file`]).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::crypto::sha256;
use crate::error::{FormatError, Result};
use crate::file_name::{basename, fold, folder_of, id_of};
use crate::sah::{Folder, Sah, SahFile};

use super::client::{OpenedClient, Source};
use super::folder::FolderListing;
use super::pack::{ClientArchive, Entry};

/// Every stand-in offset is below this, so adding a file's size never overflows.
const OFFSETS: u64 = 1 << 62;

/// The offset that stands for the file whose path below the folder is `name` (its exact bytes).
fn path_offset(name: &[u8]) -> u64 {
    let digest = sha256(name);
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    u64::from_le_bytes(first) & (OFFSETS - 1)
}

/// A folder while the tree is made: its files and folders by their folded name, then their name.
#[derive(Default)]
struct Node {
    files: BTreeMap<(Vec<u8>, Vec<u8>), SahFile>,
    folders: BTreeMap<(Vec<u8>, Vec<u8>), Node>,
}

impl Node {
    /// The folder at `path` (parts split by `\`), made with every folder on the way when it is not there.
    fn at(&mut self, path: &[u8]) -> &mut Self {
        let mut node = self;
        for part in path.split(|&b| b == b'\\').filter(|p| !p.is_empty()) {
            node = node.folders.entry((fold(part), part.to_vec())).or_default();
        }
        node
    }

    fn folder(self, name: &[u8]) -> Folder {
        Folder {
            name: [name, b"\0"].concat(),
            files: self.files.into_values().collect(),
            folders: (self.folders.into_iter())
                .map(|((_, name), node)| node.folder(&name))
                .collect(),
        }
    }
}

/// The folder part of `name`, empty at the top.
fn parent(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|&b| b == b'\\')
        .map_or(&[][..], |at| &name[..at])
}

/// The index of the folder `listing` lists: every file at its stand-in offset ([`path_offset`]).
fn index_of(listing: &FolderListing, version: u32) -> Result<Sah> {
    let mut root = Node::default();
    for folder in &listing.folders {
        root.at(folder);
    }
    for file in &listing.files {
        let size = u32::try_from(file.size)
            .map_err(|_| FormatError::invalid("an extracted file above 4 GiB"))?;
        let own = basename(&file.name);
        let record = SahFile {
            name: [own, b"\0"].concat(),
            offset: path_offset(&file.name),
            size,
            kept: 0,
        };
        let files = &mut root.at(parent(&file.name)).files;
        files.insert((fold(own), own.to_vec()), record);
    }
    Ok(Sah {
        version,
        reserved: [0; 40],
        root: root.folder(b""),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    })
}

/// What the folder's view is pinned to: every path, size and time listed, and every folder. Another program's change
/// gives another pin, as another `data.sah` does.
fn pin_of(index: &Sah, listed: &[(u64, Option<SystemTime>)], folders: &[Vec<u8>]) -> [u8; 32] {
    let mut bytes = index.version.to_le_bytes().to_vec();
    for ((name, _), (size, time)) in index.files().iter().zip(listed) {
        bytes.extend_from_slice(name);
        bytes.push(0);
        bytes.extend_from_slice(&size.to_le_bytes());
        let nanos = time
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        bytes.extend_from_slice(&nanos.to_le_bytes());
    }
    for folder in folders {
        bytes.push(1);
        bytes.extend_from_slice(folder);
    }
    sha256(&bytes)
}

impl ClientArchive {
    /// The folder `root`, listed as `listing`, as the old client its files were extracted from: entries named and
    /// numbered as a `data.sah` names and numbers them. `version` is
    /// the index version of the client the files are of (1: Episode 8's), which every reader and Check goes by.
    pub fn from_extracted(root: &Path, listing: &FolderListing, version: u32) -> Result<Self> {
        let index = index_of(listing, version)?;
        let by_name: HashMap<&[u8], (u64, Option<SystemTime>)> = (listing.files.iter())
            .map(|f| (f.name.as_slice(), (f.size, f.modified)))
            .collect();
        let files = index.files();
        let listed: Vec<(u64, Option<SystemTime>)> = files
            .iter()
            .map(|(name, file)| {
                by_name
                    .get(name.as_slice())
                    .copied()
                    .unwrap_or((u64::from(file.size), None))
            })
            .collect();
        let entries = files
            .iter()
            .map(|(name, file)| Entry {
                id: id_of(name),
                size: u64::from(file.size),
                folder: folder_of(name).to_vec(),
                name: name.clone(),
                offset: file.offset,
            })
            .collect();
        let index_sha256 = pin_of(&index, &listed, &listing.folders);
        let bytes = listed.iter().map(|(size, _)| size).sum();
        drop(files);
        Ok(Self {
            path: root.to_path_buf(),
            client: OpenedClient {
                source: Source::Folder {
                    listed,
                    bytes,
                    left_out: (listing.left_out, listing.left_out_names.clone()),
                },
                index,
                index_sha256,
            },
            entries,
            folders: Default::default(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::archive::folder::list_folder;

    /// `Item\Item.SData`, `Item\a.txt`, `readme.txt` and the empty `World\Empty`, in a new temporary folder.
    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Item")).unwrap();
        std::fs::create_dir_all(dir.path().join("World").join("Empty")).unwrap();
        std::fs::write(dir.path().join("Item").join("Item.SData"), b"ITEMS").unwrap();
        std::fs::write(dir.path().join("Item").join("a.txt"), b"A").unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"hello").unwrap();
        dir
    }

    fn opened(dir: &Path) -> ClientArchive {
        ClientArchive::from_extracted(dir, &list_folder(dir).unwrap(), 0).unwrap()
    }

    /// A file's offset stands for its path: another file changed outside changes the pin, never the other offsets. A
    /// file changed outside is not read as the one listed.
    #[test]
    fn offsets_stand_for_paths_and_a_changed_file_is_not_read() {
        let dir = folder();
        let before = opened(dir.path());
        std::fs::write(dir.path().join("readme.txt"), b"hello, longer").unwrap();
        let after = opened(dir.path());
        let offsets = |p: &ClientArchive| -> Vec<u64> {
            p.client()
                .index()
                .files()
                .iter()
                .map(|(_, f)| f.offset)
                .collect()
        };
        assert_eq!(offsets(&before), offsets(&after));
        assert_eq!(offsets(&before)[2], path_offset(br"Item\Item.SData"));
        assert_ne!(
            before.client().index_sha256(),
            after.client().index_sha256()
        );
        // Episode 8's files read as its index version, and another version is another view.
        let ep8 = ClientArchive::from_extracted(dir.path(), &list_folder(dir.path()).unwrap(), 1)
            .unwrap();
        assert_eq!(ep8.client().index().version, 1);
        assert_ne!(ep8.client().index_sha256(), after.client().index_sha256());
        let why = before.read_entry(0).unwrap_err().to_string();
        assert!(why.contains("press Refresh"), "{why}");
        assert_eq!(after.read_entry(0).unwrap(), b"hello, longer");
    }
}
