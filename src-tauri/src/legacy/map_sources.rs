//! Where an old client's map `n` opens from. The server's own map comes first: with a server `Data` folder linked to
//! the client, its `Map\<n>.svmap` is the map the server runs, so the map editor opens that one. Without one (or when
//! that folder has no map `n`), the client's own `.svmap` opens, as before. The client's `world\<n>.wld` is the map's
//! other half in the same editor.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::config::legacy_text::{decode_legacy_text, default_page};
use studio_formats::tables::labels::map_name_message;

use super::client_map::{entry_named, world_file};
use super::server;
use crate::error::CommandResult;
use crate::file_io::shown;
use crate::server_maps::{is_map, number_of};
use crate::state::AppState;

/// The files of map `n`: the linked server's map (a full path, to open as a table file), the client's `.svmap` and
/// its `world\<n>.wld` (entries); each `None` when there is none.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MapSources {
    pub(crate) server: Option<String>,
    pub(crate) client_svmap: Option<usize>,
    pub(crate) wld: Option<usize>,
}

/// The files of map `number` of the client open as `archive_id` ([`MapSources`]).
pub(crate) fn sources(state: &AppState, archive_id: u64, number: u32) -> CommandResult<MapSources> {
    let (client_svmap, wld) = {
        let archive = state.archive(archive_id)?;
        (
            client_map(&archive.pack, number),
            world_file(&archive.pack, number),
        )
    };
    Ok(MapSources {
        server: server_map(state, archive_id, number),
        client_svmap,
        wld,
    })
}

/// One map of the client and its linked server on the Maps page: its number, the name the client gives it, and its
/// files by the rule of [`sources`].
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MapRow {
    pub(crate) number: u32,
    pub(crate) name: Option<String>,
    #[serde(flatten)]
    pub(crate) sources: MapSources,
}

/// Every map of the client open as `archive_id` and of its linked server, by number: each number a client `.svmap`, a
/// `world\<n>.wld` or the server's `Map\<n>.svmap` has. Each row's files are the ones [`sources`] gives; the server's
/// map is read from the folder's listing only, not opened.
pub(crate) fn list(state: &AppState, archive_id: u64) -> CommandResult<Vec<MapRow>> {
    let (svmaps, wlds, names) = {
        let archive = state.archive(archive_id)?;
        let pack = &archive.pack;
        let mut svmaps = Vec::new();
        let mut wlds = HashMap::new();
        for i in (0..pack.entries().len()).filter(|&i| !pack.is_shadowed(i)) {
            let path = pack.display_name(i);
            let file = path.rsplit('\\').next().unwrap_or_default();
            if is_map(Path::new(file)) {
                svmaps.push((file.to_owned(), i));
            } else if let Some(n) = wld_number(&path) {
                wlds.entry(n).or_insert(i);
            }
        }
        let names = entry_named(pack, SYSMSG).and_then(|at| {
            let bytes = match state.staged_replacement(archive_id, at) {
                Some(copy) => staged_bytes(&copy)?,
                None => pack.read_entry(at).ok()?,
            };
            Some(messages(&bytes))
        });
        (svmaps, wlds, names.unwrap_or_default())
    };
    let server = server_files(state, archive_id).unwrap_or_default();
    let server_named: Vec<(String, usize)> = (server.iter().enumerate())
        .map(|(i, p)| (file_name(p), i))
        .collect();
    let numbers: BTreeSet<u32> = (svmaps.iter().map(|(n, _)| n.as_str()))
        .chain(server_named.iter().map(|(n, _)| n.as_str()))
        .filter_map(|n| number_of(Path::new(n)))
        .chain(wlds.keys().copied())
        .collect();
    Ok(numbers
        .into_iter()
        .map(|number| {
            // Present or not, from the folder's listing: opening the map goes through the server's guard (`sources`).
            let server = best(server_named.iter().cloned(), number)
                .and_then(|at| server.get(at))
                .map(|file| shown(file));
            MapRow {
                number,
                name: map_name_message(number.into()).and_then(|m| names.get(&m).cloned()),
                sources: MapSources {
                    server,
                    client_svmap: best(svmaps.iter().cloned(), number),
                    wld: wlds.get(&number).copied(),
                },
            }
        })
        .collect())
}

/// A staged copy's bytes, at most [`crate::file_io::read`]'s 64 MiB; `None` when larger or unread.
pub(super) fn staged_bytes(copy: &Path) -> Option<Vec<u8>> {
    crate::file_io::read(copy).ok()
}

/// The client's message table, which holds the names of its maps ([`map_name_message`]).
const SYSMSG: &str = "sysmsg-uni.txt";

/// The messages of a `sysmsg-uni.txt` by id: each line's leading number, then its text, out of its quotes.
fn messages(bytes: &[u8]) -> HashMap<u64, String> {
    let text = decode_legacy_text(bytes, default_page()).text;
    text.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let end = line.find(|c: char| !c.is_ascii_digit())?;
            let id = line[..end].parse().ok()?;
            let words = line[end..].trim();
            let words = words
                .strip_prefix('"')
                .and_then(|w| w.strip_suffix('"'))
                .unwrap_or(words);
            (!words.is_empty()).then(|| (id, words.to_owned()))
        })
        .collect()
}

/// The map number of `world\<n>.wld` (any case, with Episode 8's leading `data\` or without) as [`world_file`] finds it:
/// "world\01.wld" is not the file of map 1.
fn wld_number(path: &str) -> Option<u32> {
    let lower = path.to_ascii_lowercase();
    let rest = lower.strip_prefix("data\\").unwrap_or(&lower);
    let digits = rest.strip_prefix("world\\")?.strip_suffix(".wld")?;
    let n: u32 = digits.parse().ok()?;
    (n.to_string() == digits).then_some(n)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `<number>.svmap` itself before any other name that starts with the number ("0 copy.svmap").
fn best(names: impl Iterator<Item = (String, usize)>, number: u32) -> Option<usize> {
    let exact = format!("{number}.svmap");
    let mut found: Vec<(bool, String, usize)> = names
        .filter(|(name, _)| is_map(Path::new(name)) && number_of(Path::new(name)) == Some(number))
        .map(|(name, at)| {
            (
                !name.eq_ignore_ascii_case(&exact),
                name.to_ascii_lowercase(),
                at,
            )
        })
        .collect();
    found.sort();
    found.first().map(|(_, _, at)| *at)
}

/// The client's own `.svmap` of map `number`, in any folder and any case; not an earlier copy the game does not read.
fn client_map(pack: &ClientArchive, number: u32) -> Option<usize> {
    let names = (0..pack.entries().len())
        .filter(|&i| !pack.is_shadowed(i))
        .map(|i| {
            (
                pack.display_name(i)
                    .rsplit('\\')
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
                i,
            )
        });
    best(names, number)
}

/// The linked server's `Map\<number>.svmap` (any case), as the server's file list opens it. `None` when no folder is
/// linked, it is gone or refused, or it has no such map: the client's own map opens then.
fn server_map(state: &AppState, id: u64, number: u32) -> Option<String> {
    let files = server_files(state, id)?;
    let names = files.iter().enumerate().map(|(i, p)| (file_name(p), i));
    let file = files.get(best(names, number)?)?;
    // Through the same guard as a double-click in the server's file list.
    server::table(state, id, &file.to_string_lossy()).ok()
}

/// The files of the linked server's `Map` folder; `None` when no folder is linked, it is gone or refused, or has none.
fn server_files(state: &AppState, id: u64) -> Option<Vec<PathBuf>> {
    let root = server::linked(state, id).ok()?;
    let maps = folder_named(&root, "Map")?;
    let files = std::fs::read_dir(&maps)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    Some(files)
}

/// The folder `name` (any case) right in `root`.
fn folder_named(root: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.is_dir()
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
        })
}
