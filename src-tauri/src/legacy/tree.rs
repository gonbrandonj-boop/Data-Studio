//! An opened client as its tree shows it: one `Data` root for every episode, each folder with its folder and file
//! counts, each file with its offset and size in `data.saf`, and the files the game does not read by their name marked.

use std::collections::HashMap;

use serde::Serialize;
use studio_formats::archive::folder_repair::CutOff;
use studio_formats::file_name::{basename, decode_ansi};
use studio_formats::legacy::profile::{Difference, Profile};
use studio_formats::registry::FormatCategory;
use studio_formats::sah::{Folder, Sah, name_hash, name_text};

use crate::commands::archive::entry_row;
use crate::error::{CommandError, CommandResult};
use crate::state::OpenArchive;

/// The mark of an earlier copy of a path the index holds again.
pub(crate) const SHADOWED: &str = "Not read by the game: data.sah holds this path again further on, and the game reads that later copy";

/// A client's format profile as shown: its name, and its rule for each format the profiles read differently.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    pub id: Profile,
    pub name: &'static str,
    pub differences: Vec<Difference>,
}

impl ProfileView {
    fn of(profile: Profile) -> Self {
        Self {
            id: profile,
            name: profile.name(),
            differences: profile.differences().to_vec(),
        }
    }
}

/// What the client tree's header shows of an opened client.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientFacts {
    /// Its place's id ([`super::places::id_of`]).
    pub place: String,
    /// Its folder's name, which names its tabs.
    pub name: String,
    /// The `u32` after `SAH`: 0 in EP4 to EP6, 1 in EP8.
    pub version: u32,
    /// The format profile its files are read and written by; `None` for a version no known client has.
    pub profile: Option<ProfileView>,
    /// The game's EP8 mode its names were keyed with, when they were.
    pub keyed: Option<u32>,
    pub files: usize,
    pub folders: usize,
    /// The bytes of `data.saf`; of an extracted folder, of its files.
    pub saf_bytes: u64,
    /// The SHA-256 of `data.sah` as read when it opened: what every view of it shows. Of an extracted folder, of its
    /// listing (paths, sizes, times), which its views are pinned to the same way.
    pub index_sha256: String,
    /// An extracted folder shown as its client: no data.sah, data.saf or offsets.
    pub folder: bool,
    /// What the header says of an extracted folder inside a client's folder.
    pub note: Option<String>,
    /// The files an extracted folder's view leaves out (a name the game cannot ask for, a link, a key), and the first
    /// of their names.
    pub left_out: usize,
    pub left_out_names: Vec<String>,
    /// The saves into an extracted folder that a studio ended while they wrote, found and put right as it opened: said
    /// once, by the open that found them.
    pub cut_off: Vec<CutOff>,
    /// What an extracted folder's first open says once of the listing Make patch counts its changes from.
    pub base_taken: Option<String>,
}

/// One folder of the tree. The root comes first, and every folder before its own folders.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode {
    /// Its parent's place in the list; the root has none.
    pub parent: Option<usize>,
    /// The name shown: `Data` for the root of every episode (EP8's root, named `data`, is that root).
    pub name: String,
    /// The name's bytes in hex when one is not plain ASCII or is a `?`.
    pub name_bytes: Option<String>,
    pub folders: usize,
    pub files: usize,
    /// Its files are the entries `first..first + files`.
    pub first: usize,
}

/// One file of a folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientRow {
    pub index: usize,
    /// The file name, without its folder.
    pub name: String,
    /// The name's bytes in hex when one is not plain ASCII or is a `?`.
    pub name_bytes: Option<String>,
    pub size: u64,
    /// Where its bytes start in `data.saf`.
    pub offset: u64,
    pub extension: String,
    pub format_id: &'static str,
    pub category: FormatCategory,
    /// Why the game does not read this file by its name, when it does not.
    pub mark: Option<String>,
}

/// The header facts of `archive`, when it is an old client.
pub(crate) fn facts(archive: &OpenArchive) -> Option<ClientFacts> {
    let client = archive.pack.client();
    let index = client.index();
    Some(ClientFacts {
        place: super::places::id_of(&archive.canonical),
        name: match client.is_folder() {
            true => super::places::folder_name(archive.pack.path()),
            false => super::places::client_name(archive.pack.path()),
        },
        version: index.version,
        profile: Profile::by_index(index.version).map(ProfileView::of),
        keyed: index.keyed,
        files: archive.pack.entries().len(),
        folders: index.folder_count(),
        saf_bytes: client.saf_len(),
        index_sha256: hex::encode(client.index_sha256()),
        folder: client.is_folder(),
        note: client
            .is_folder()
            .then(|| super::extract::inside_client(archive.pack.path()))
            .flatten(),
        left_out: client.left_out().0,
        left_out_names: client.left_out().1.to_vec(),
        cut_off: Vec::new(),
        base_taken: None,
    })
}

/// `name`'s bytes as `31 30 BF`, when one is not printable ASCII or is a `?` (which a byte above 127 became in the
/// copies an old tool rewrote): then the name shown is not all there is to see.
fn odd_bytes(name: &[u8]) -> Option<String> {
    name.iter()
        .any(|&b| !(0x20..0x7f).contains(&b) || b == b'?')
        .then(|| {
            name.iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
}

/// The folders of `index`, the root first. Its files are numbered as [`Sah::files`] lists them: a folder's own, then
/// its folders' in order.
pub(crate) fn nodes(index: &Sah) -> Vec<FolderNode> {
    fn walk(folder: &Folder, parent: Option<usize>, next: &mut usize, out: &mut Vec<FolderNode>) {
        let at = out.len();
        let stored = name_text(&folder.name);
        out.push(FolderNode {
            parent,
            name: if parent.is_none() {
                "Data".into()
            } else {
                decode_ansi(stored)
            },
            name_bytes: parent.and_then(|_| odd_bytes(stored)),
            folders: folder.folders.len(),
            files: folder.files.len(),
            first: *next,
        });
        *next += folder.files.len();
        for child in &folder.folders {
            walk(child, Some(at), next, out);
        }
    }
    let mut out = Vec::new();
    walk(&index.root, None, &mut 0, &mut out);
    out
}

/// The files of folder `folder` (its place in [`nodes`]) of the client `archive`, in the index's order. Of files whose
/// names the game keys alike, the later wins: each earlier one is marked.
// shortcut: marks are per folder node; the game keys by the folded folder path (a repeated folder drops the earlier
// folder's files) and never lets an unusable later name take a key; no sample has
// either, upgrade with Check client.
pub(crate) fn rows(archive: &OpenArchive, folder: usize) -> CommandResult<Vec<ClientRow>> {
    let pack = &archive.pack;
    let client = pack.client();
    let node = nodes(client.index())
        .into_iter()
        .nth(folder)
        .ok_or_else(|| CommandError::not_found(format!("folder {folder}")))?;
    let range = node.first..node.first + node.files;
    let names: Vec<&[u8]> = range
        .clone()
        .map(|i| basename(pack.entry_name_bytes(i).unwrap_or_default()))
        .collect();
    let hashes: Vec<u32> = names.iter().map(|n| name_hash(n)).collect();
    let last: HashMap<u32, usize> = hashes.iter().enumerate().map(|(k, &h)| (h, k)).collect();
    range
        .enumerate()
        .map(|(k, i)| {
            let entry = pack
                .entries()
                .get(i)
                .ok_or_else(|| CommandError::not_found(format!("entry {i}")))?;
            let offset = entry.offset;
            let later = last[&hashes[k]];
            let mark = if pack.is_shadowed(i) {
                Some(SHADOWED.to_owned())
            } else {
                (later != k)
                    .then(|| format!("the game reads {} for this name", decode_ansi(names[later])))
            };
            let row = entry_row(pack, i);
            Ok(ClientRow {
                index: i,
                name: decode_ansi(names[k]),
                name_bytes: odd_bytes(names[k]),
                size: entry.size,
                offset,
                extension: row.extension,
                format_id: row.format_id,
                category: row.category,
                mark,
            })
        })
        .collect()
}
