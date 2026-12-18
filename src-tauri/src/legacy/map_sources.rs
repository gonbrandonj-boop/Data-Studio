//! Where an old client's map `n` opens from. The server's own map comes first: with a server `Data` folder linked to
//! the client, its `Map\<n>.svmap` is the map the server runs, so the map editor opens that one. Without one (or when
//! that folder has no map `n`), the client's own `.svmap` opens, as before. The client's `world\<n>.wld` is the map's
//! other half in the same editor.

use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::archive::ClientArchive;

use super::client_map::world_file;
use super::server;
use crate::error::CommandResult;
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
    let root = server::linked(state, id).ok()?;
    let maps = folder_named(&root, "Map")?;
    let files: Vec<PathBuf> = std::fs::read_dir(&maps)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    let names = files.iter().enumerate().map(|(i, p)| {
        (
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            i,
        )
    });
    let file = files.get(best(names, number)?)?;
    // Through the same guard as a double-click in the server's file list.
    server::table(state, id, &file.to_string_lossy()).ok()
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
