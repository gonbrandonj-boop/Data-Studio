//! Which monsters each map holds, for a scale of one map's monsters: every map of a client and of its linked server
//! ([`map_sources::list`]), its file as it was last saved, and each monster's number with how many of it the map's
//! areas hold. The server's own map is read when a server folder is linked and lists it, else the client's `.svmap`,
//! as a map opens ([`super::map_sources::sources`]). Read only: no table is opened and nothing is written.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use studio_formats::world::svmap;

use super::map_sources::list;
use super::route::bytes_now;
use super::server;
use super::setup::setup_of;
use crate::error::CommandResult;
use crate::state::AppState;

/// One map's monsters.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MapMonsters {
    pub(crate) number: u32,
    /// The name the client gives the map.
    pub(crate) name: Option<String>,
    /// The file read, in words.
    pub(crate) from: String,
    /// Each monster's number and how many of it the map's areas hold together, by number.
    pub(crate) monsters: Vec<(i32, u64)>,
    /// Why the file could not be read: its monsters are not known then, which is not the same as none.
    pub(crate) problem: Option<String>,
}

/// The file's last name.
fn name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The monsters of the map `bytes`, each number once with its count over every area.
fn counted(bytes: &[u8]) -> Result<Vec<(i32, u64)>, String> {
    let map = svmap::read(bytes).map_err(|e| e.to_string())?;
    let mut by_id: BTreeMap<i32, u64> = BTreeMap::new();
    for &(id, count) in map.areas.iter().flat_map(|a| &a.monsters) {
        let held = by_id.entry(id).or_default();
        *held = held.saturating_add(u64::from(count));
    }
    Ok(by_id.into_iter().collect())
}

/// The monsters of every map of the client `archive_id` that has a server map: the linked server's, else the client's
/// own. A map with only its ground (`world\<n>.wld`) holds no monsters to read and is left out. A map the server's
/// folder lists is read from there through the folder's guard, or said to be unread: the client's copy never stands in
/// for the map the server runs. Refused when a server folder is linked and cannot be reached: its maps would be
/// missed.
pub(crate) fn monsters(state: &AppState, archive_id: u64) -> CommandResult<Vec<MapMonsters>> {
    if setup_of(state, archive_id)?.server.is_some() {
        server::linked(state, archive_id)?;
    }
    let mut out = Vec::new();
    for row in list(state, archive_id)? {
        let (from, bytes) = match (&row.sources.server, row.sources.client_svmap) {
            (Some(listed), _) => (
                format!("the server's Map\\{}", name_of(listed)),
                // As a double-click in the server's file list goes.
                server::table(state, archive_id, listed)
                    .and_then(|path| crate::file_io::read(Path::new(&path))),
            ),
            (None, Some(entry)) => {
                let path = state.archive(archive_id)?.pack.display_name(entry);
                (
                    format!("the client's {path}"),
                    bytes_now(state, archive_id, entry),
                )
            }
            (None, None) => continue,
        };
        let read = bytes.map_err(|e| e.message).and_then(|b| counted(&b));
        let (monsters, problem) = match read {
            Ok(monsters) => (monsters, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        out.push(MapMonsters {
            number: row.number,
            name: row.name,
            from,
            monsters,
            problem,
        });
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use studio_formats::world::svmap::{MonsterArea, ServerMap};

    use super::super::route::tests::{client_of, state};
    use super::super::server_tests::old_server;
    use super::super::setup::choose_server;
    use super::*;
    use crate::commands::legacy_open::open;

    /// A map whose areas hold `areas`.
    fn map(areas: &[&[(i32, u32)]]) -> Vec<u8> {
        svmap::write(&ServerMap {
            size: 8,
            walls: vec![0; 8],
            objects: Vec::new(),
            ladders: Vec::new(),
            areas: (areas.iter())
                .map(|monsters| MonsterArea {
                    corners: [1.0, 0.0, 1.0, 5.0, 0.0, 4.0],
                    monsters: monsters.to_vec(),
                })
                .collect(),
            npcs: Vec::new(),
            portals: Vec::new(),
            respawns: Vec::new(),
            named: Vec::new(),
        })
    }

    #[test]
    fn each_maps_monsters_are_counted_over_its_areas_and_an_unread_map_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let world = vec![
            // Monster 7 in two areas, monster 3 in one.
            ("0.svmap", map(&[&[(7, 2), (3, 1)], &[(7, 5)]])),
            ("1.svmap", map(&[])),
            ("2.svmap", b"not a map".to_vec()),
            // A ground alone: no monsters to read.
            ("9.wld", b"WLD".to_vec()),
        ];
        let sah = client_of(&dir.path().join("C"), &[("world", world)]);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        let all = monsters(&state, id).unwrap();
        let numbers: Vec<u32> = all.iter().map(|m| m.number).collect();
        assert_eq!(numbers, [0, 1, 2]);
        assert_eq!(all[0].monsters, [(3, 1), (7, 7)]);
        assert_eq!(all[0].from, r"the client's world\0.svmap");
        assert_eq!(
            (all[0].problem.as_deref(), all[1].monsters.len()),
            (None, 0)
        );
        assert_eq!(all[1].problem, None);
        // Not read is said, and is not "no monsters".
        assert!(
            all[2].monsters.is_empty() && all[2].problem.is_some(),
            "{:?}",
            all[2]
        );
    }

    #[test]
    fn a_linked_servers_map_is_the_one_read() {
        let dir = tempfile::tempdir().unwrap();
        let world = vec![
            ("0.svmap", map(&[&[(40, 1)]])),
            ("1.svmap", map(&[&[(41, 1)]])),
        ];
        let sah = client_of(&dir.path().join("C"), &[("world", world)]);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        // The server's folder holds Map\0.svmap only, with monsters 1 and 2.
        choose_server(&state, id, &old_server(&dir.path().join("Server"))).unwrap();
        let all = monsters(&state, id).unwrap();
        assert_eq!(all[0].monsters, [(1, 3), (2, 1)]);
        assert_eq!(all[0].from, r"the server's Map\0.svmap");
        assert_eq!(all[1].monsters, [(41, 1)]);
        assert_eq!(all[1].from, r"the client's world\1.svmap");
    }

    #[test]
    fn a_servers_map_that_does_not_read_is_said_and_the_clients_never_stands_in() {
        let dir = tempfile::tempdir().unwrap();
        let world = vec![("0.svmap", map(&[&[(40, 1)]]))];
        let sah = client_of(&dir.path().join("C"), &[("world", world)]);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        let data = old_server(&dir.path().join("Server"));
        std::fs::write(data.join("Map").join("0.svmap"), b"not a map").unwrap();
        choose_server(&state, id, &data).unwrap();
        let all = monsters(&state, id).unwrap();
        assert_eq!(all[0].from, r"the server's Map\0.svmap");
        assert!(
            all[0].monsters.is_empty() && all[0].problem.is_some(),
            "{:?}",
            all[0]
        );
        // The linked folder gone: nothing is told from the client's maps alone.
        std::fs::remove_dir_all(dir.path().join("Server")).unwrap();
        assert!(monsters(&state, id).is_err());
    }
}
