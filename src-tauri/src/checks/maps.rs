//! The maps that name a record, and the records a map names: what "What uses this" shows of a client's maps, beside
//! the references by number ([`super::graph`]). It reads only, and nothing here changes a map.
//!
//! Two kinds of file place a record. A client's own `world\*.wld` places NPCs (ps0032 reads type and id of each
//! NPC row; [`studio_formats::legacy::world::read_wld`]). A server's `.svmap` places monsters and NPCs and names the
//! maps its portals lead to, by the rules of [`studio_formats::tables::server_map`]: those inside the client, and
//! those of the server Data folder linked to it. With no folder linked, a server's maps are not known, which is
//! said: no list is called whole without them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use serde::Serialize;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::{world, world_write};
use studio_formats::tables::labels::Target;
use studio_formats::tables::links::{edges, is_own_file};
use studio_formats::tables::{Step, rules_for, server_map};

use super::graph::{Graph, Node, Seen, State};
use super::links::Unread;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};
use crate::{legacy, server_maps};

/// How many lines one answer carries; its counts are of all of them.
const MOST: usize = 300;

/// What a map file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MapKind {
    /// A client's own map, `world\<n>.wld`.
    World,
    /// A server's map, `<n>.svmap`.
    Server,
}

/// A map file that was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapFile {
    /// Its name in the client, or in the server folder.
    pub title: String,
    pub kind: MapKind,
    /// In the client: its archive and entry, and what opens it. `None`: a file of the linked server folder.
    pub archive_id: Option<u64>,
    pub entry: Option<usize>,
    pub format_id: Option<&'static str>,
}

/// Whether a server's maps were read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSide {
    /// A server Data folder is linked to the client and its maps were listed.
    pub linked: bool,
    /// Why not, in the studio's words.
    pub why: Option<String>,
    /// How many `.svmap` files were read: of the client and of the folder.
    pub maps: usize,
}

/// One file of the server folder, as it stood when it was read.
type OnDisk = (PathBuf, u64, Option<SystemTime>);

/// Every reference a client's maps hold.
pub(crate) struct MapRefs {
    disk: Vec<OnDisk>,
    files: Vec<MapFile>,
    /// The file, the record it names, and where in the file.
    refs: Vec<(u32, Node, Box<str>)>,
    by_node: HashMap<Node, Vec<u32>>,
    by_file: HashMap<u32, Vec<u32>>,
    unread: Vec<Unread>,
    /// The folders of the server's `Data` folder that could not be read then, as they were said.
    folders: Vec<String>,
    server: ServerSide,
    worlds: usize,
}

/// The map files of the client: entry, name, and whether it is a world file.
fn in_client(archive: &OpenArchive) -> Vec<(usize, &str, &'static str, bool)> {
    let maps = archive.rows.iter().filter_map(|row| {
        let world = match row.extension.as_str() {
            "wld" => true,
            "svmap" => false,
            _ => return None,
        };
        (!archive.pack.is_shadowed(row.index)).then_some((
            row.index,
            row.name.as_str(),
            row.format_id,
            world,
        ))
    });
    maps.collect()
}

/// The server maps of the folder linked to the client `id`, whether there is one, and the folders inside it that
/// could not be read, each with why: a map in one of those is not looked at, so the answer is not whole.
fn on_disk(state: &AppState, id: u64) -> (Vec<PathBuf>, ServerSide, Vec<String>) {
    match legacy::server::files(state, id) {
        Ok(files) => {
            let dir = PathBuf::from(&files.folder);
            let maps = files
                .files
                .iter()
                .map(|f| studio_formats::disk::below(&dir, &f.path));
            let maps = maps.filter(|p| server_maps::is_map(p)).collect();
            let side = ServerSide {
                linked: true,
                ..ServerSide::default()
            };
            (maps, side, files.unread)
        }
        Err(e) => {
            let side = ServerSide {
                why: Some(e.message),
                ..ServerSide::default()
            };
            (Vec::new(), side, Vec::new())
        }
    }
}

/// A folder of the linked server's `Data` folder that could not be read, as what was not looked at.
fn folder_unread(said: String) -> Unread {
    Unread {
        title: said,
        why: "a folder of the server's Data folder that could not be read: its maps were not looked at".to_owned(),
    }
}

fn stood(path: &Path) -> OnDisk {
    let meta = std::fs::metadata(path).ok();
    let len = meta.as_ref().map_or(0, std::fs::Metadata::len);
    (path.to_owned(), len, meta.and_then(|m| m.modified().ok()))
}

/// The NPCs a world file places: each with its place among the file's NPC rows.
fn world_refs(bytes: &[u8], episode8: Option<bool>) -> studio_formats::Result<Vec<(Node, String)>> {
    let rule = world_write::rule_for(bytes, episode8)?;
    let npcs = world::read_wld(bytes, rule)?.npcs;
    let key = |kind: u64, id: u64| (kind & 0xFF) << 16 | id & 0xFFFF;
    let placed = npcs.iter().enumerate().map(|(i, n)| {
        let node = (Target::Npc, key(n.kind.into(), n.id.into()));
        (node, format!("NPC place {i}"))
    });
    Ok(placed.collect())
}

/// The records a server's map names, by its rules: each with the field that names it.
fn server_refs(bytes: &[u8]) -> studio_formats::Result<Vec<(Node, String)>> {
    let doc = server_map::open(bytes)?;
    let Some(rules) = rules_for(&doc.schema_id) else {
        return Ok(Vec::new());
    };
    let found = edges(&doc, rules, &|| false)?.unwrap_or_default();
    let words = |path: &[Step]| {
        let step = |s: &Step| match s {
            Step::Field(f) => f.clone(),
            Step::Index(i) => i.to_string(),
        };
        path.iter().map(step).collect::<Vec<_>>().join(" ")
    };
    let named = found.into_iter().filter(|e| !is_own_file(e.target));
    Ok(named.map(|e| ((e.target, e.key), words(&e.path))).collect())
}

/// Whether what was read of the server folder is what is there now.
pub(crate) fn same_disk(refs: &MapRefs, state: &AppState, id: u64) -> bool {
    let (now, side, unread) = on_disk(state, id);
    side.linked == refs.server.linked
        && same_folders(&refs.folders, &unread)
        && now.iter().map(|p| stood(p)).eq(refs.disk.iter().cloned())
}

/// Whether the folders that could not be read are the ones that could not be read before: one that reads now is a
/// change, also where it holds no map.
fn same_folders(was: &[String], now: &[String]) -> bool {
    let sorted = |folders: &[String]| {
        let mut folders = folders.to_vec();
        folders.sort_unstable();
        folders
    };
    sorted(was) == sorted(now)
}

/// Reads the maps of the client `id`; `None` once it was stopped. `episode8`: the client's rule for its world
/// files, `None` when its episode is not known.
pub(crate) fn read(
    state: &AppState,
    id: u64,
    episode8: Option<bool>,
    cancel: &AtomicBool,
) -> CommandResult<Option<MapRefs>> {
    let archive = crate::commands::legacy_stage::client(state, id)?;
    let (disk, server, folders) = on_disk(state, id);
    let mut out = MapRefs {
        disk: disk.iter().map(|p| stood(p)).collect(),
        files: Vec::new(),
        refs: Vec::new(),
        by_node: HashMap::new(),
        by_file: HashMap::new(),
        unread: folders.iter().cloned().map(folder_unread).collect(),
        folders,
        server,
        worlds: 0,
    };
    let take =
        |out: &mut MapRefs, file: MapFile, read: Result<Vec<(Node, String)>, String>| match read {
            Ok(found) => {
                match file.kind {
                    MapKind::World => out.worlds += 1,
                    MapKind::Server => out.server.maps += 1,
                }
                let at = out.files.len() as u32;
                out.files.push(file);
                for (node, what) in found {
                    out.refs.push((at, node, what.into()));
                }
            }
            Err(why) => out.unread.push(Unread {
                title: file.title,
                why,
            }),
        };
    for (entry, name, format_id, is_world) in in_client(&archive) {
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let file = MapFile {
            title: name.to_owned(),
            kind: if is_world {
                MapKind::World
            } else {
                MapKind::Server
            },
            archive_id: Some(id),
            entry: Some(entry),
            format_id: Some(format_id),
        };
        let read = legacy::route::bytes_now(state, id, entry)
            .map_err(|e| e.message)
            .and_then(|bytes| {
                let found = match is_world {
                    true => world_refs(&bytes, episode8),
                    false => server_refs(&bytes),
                };
                found.map_err(|e| e.to_string())
            });
        take(&mut out, file, read);
    }
    for path in &disk {
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let file = MapFile {
            title: path.display().to_string(),
            kind: MapKind::Server,
            archive_id: None,
            entry: None,
            format_id: None,
        };
        let read = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| server_refs(&bytes).map_err(|e| e.to_string()));
        take(&mut out, file, read);
    }
    // The change list's own maps: one it adds is in no file of the client yet and was not read; one it deletes
    // is still read from the client's file. Neither is passed over: each is said, and the answer is then not
    // called whole.
    let listed = |e| CommandError::new("io", format!("the change list could not be read: {e}"));
    let work = legacy::changes::work_of(state, &archive).map_err(|e| listed(e.message))?;
    let staged = legacy::changes::looked_at(&archive, &work)?.changes;
    let after = legacy::changes::after_save(archive.pack.client().index(), &staged);
    let own: Vec<(usize, &str)> = in_client(&archive).iter().map(|m| (m.0, m.1)).collect();
    let added = after.added.iter().map(|(path, _)| decode_ansi(path));
    let deleted = |entry: usize| matches!(after.moved.get(&entry), Some(None));
    out.unread.extend(listed_maps(&own, added, &deleted));
    for (i, (file, node, _)) in out.refs.iter().enumerate() {
        out.by_node.entry(*node).or_default().push(i as u32);
        out.by_file.entry(*file).or_default().push(i as u32);
    }
    Ok(Some(out))
}

/// The maps the change list adds or deletes, as what the reading did not look at as it will be once saved. `own`: the
/// client's maps by their entries; `added`: the paths the list adds; `deleted`: whether it deletes an entry. Each
/// `why` follows "was not read:" in the window.
fn listed_maps(
    own: &[(usize, &str)],
    added: impl Iterator<Item = String>,
    deleted: &dyn Fn(usize) -> bool,
) -> Vec<Unread> {
    let is_map = |name: &str| {
        let name = name.to_ascii_lowercase();
        name.ends_with(".wld") || name.ends_with(".svmap")
    };
    let added = added.filter(|name| is_map(name)).map(|title| Unread {
        title,
        why: "the change list adds this map and it is not saved yet".to_owned(),
    });
    let gone = own.iter().filter(|(entry, _)| deleted(*entry));
    let gone = gone.map(|(_, name)| Unread {
        title: (*name).to_owned(),
        why: "as the change list leaves it: that list deletes this map, and what it places is listed here \
              until the list is saved"
            .to_owned(),
    });
    added.chain(gone).collect()
}

/// A map that names a record: the file, how often, and the first places in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapLine {
    /// In the answer's `maps`.
    pub map: usize,
    pub times: usize,
    pub places: Vec<String>,
}

/// The maps that name a record.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordMaps {
    pub maps: Vec<MapFile>,
    pub lines: Vec<MapLine>,
    /// How many maps name it; `lines` holds the first of them.
    pub found: usize,
    /// How many world files of the client were read, and what is known of a server's maps.
    pub worlds: usize,
    pub server: ServerSide,
    pub unread: Vec<Unread>,
}

/// A record a map names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedLine {
    pub to: Seen,
    pub state: State,
    pub times: usize,
    pub places: Vec<String>,
}

/// The records a map file names.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapNames {
    /// Whether the file is a map that was read; `false` for any other file, and for a map that could not be read.
    pub map: bool,
    pub lines: Vec<NamedLine>,
    pub found: usize,
    pub unread: Vec<Unread>,
}

/// The first places of a list, for a line.
const PLACES: usize = 4;

impl MapRefs {
    /// The maps that name `node`, a line for each.
    pub(crate) fn of(&self, node: Node) -> RecordMaps {
        let refs = self.by_node.get(&node).map_or(&[][..], Vec::as_slice);
        let mut lines: Vec<MapLine> = Vec::new();
        let mut maps: Vec<MapFile> = Vec::new();
        let mut at: HashMap<u32, usize> = HashMap::new();
        for (file, _, what) in refs.iter().map(|&r| &self.refs[r as usize]) {
            let line = *at.entry(*file).or_insert_with(|| {
                maps.push(self.files[*file as usize].clone());
                lines.push(MapLine {
                    map: maps.len() - 1,
                    times: 0,
                    places: Vec::new(),
                });
                lines.len() - 1
            });
            lines[line].times += 1;
            if lines[line].places.len() < PLACES {
                lines[line].places.push(what.to_string());
            }
        }
        let found = lines.len();
        lines.truncate(MOST);
        maps.truncate(MOST);
        RecordMaps {
            maps,
            lines,
            found,
            worlds: self.worlds,
            server: self.server.clone(),
            unread: self.unread.clone(),
        }
    }

    /// The records the client's file `entry` names, when it is a map.
    pub(crate) fn names(&self, graph: &Graph, entry: usize) -> MapNames {
        let file = self.files.iter().position(|f| f.entry == Some(entry));
        let Some(file) = file else {
            return MapNames {
                unread: self.unread.clone(),
                ..MapNames::default()
            };
        };
        let refs = self
            .by_file
            .get(&(file as u32))
            .map_or(&[][..], Vec::as_slice);
        let mut lines: Vec<NamedLine> = Vec::new();
        let mut at: HashMap<Node, usize> = HashMap::new();
        for (_, node, what) in refs.iter().map(|&r| &self.refs[r as usize]) {
            let line = *at.entry(*node).or_insert_with(|| {
                lines.push(NamedLine {
                    to: graph.seen(*node),
                    state: graph.stands(*node),
                    times: 0,
                    places: Vec::new(),
                });
                lines.len() - 1
            });
            lines[line].times += 1;
            if lines[line].places.len() < PLACES {
                lines[line].places.push(what.to_string());
            }
        }
        // What leads nowhere first.
        lines.sort_by_key(|l| l.state != State::Missing);
        let found = lines.len();
        lines.truncate(MOST);
        MapNames {
            map: true,
            lines,
            found,
            unread: Vec::new(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "maps_tests.rs"]
mod tests;
