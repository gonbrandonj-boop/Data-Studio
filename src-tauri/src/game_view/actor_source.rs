//! Where the old-client page's game view takes its monsters and NPCs from. The map's number is the world
//! file's ([`super::file_source`]); its server map is the linked old server's `Map\<n>.svmap` (in either edition),
//! with its unsaved edits while it is open in the Server maps editor, else the client's own
//! `world\<n>.svmap`, labelled. Read only: no lock is taken and nothing is written;
//! what cannot be read is refused in words.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use studio_formats::tables::labels::{LabelSource, Target};
use studio_formats::tables::server_map::map_of;
use studio_formats::world::svmap::{self, ServerMap};

use super::GameFile;
use crate::error::{CommandError, CommandResult};
use crate::legacy::client_map::entry_named;
use crate::legacy::map_names::OwnNames;
use crate::legacy::route::bytes_now;
use crate::legacy::server;
use crate::legacy::setup::setup_of;
use crate::server_maps::hidden::{self, NpcRecords, Record, SHOWN};
use crate::server_maps::view::Corners;
use crate::state::AppState;

/// `from` for the linked server's file as it is on the disk.
pub const SAVED: &str = "saved file";
/// `from` for the linked server's file open in the Server maps editor with edits not saved yet.
pub const OPEN: &str = "open, with your unsaved edits";
/// `from` for the client's own copy.
pub const CLIENT_COPY: &str = "client copy";
/// The words beside the client's copy.
pub const CLIENT_WORDS: &str = "from the client's copy; the server's own may differ";
/// The most bytes read as a server map: the largest walls the reader takes (64 MiB, `svmap::MAX_WALL_BYTES`) and room
/// for its lists.
const MOST_SVMAP: u64 = 80 << 20;
/// The server reads `data/map/<map>.svmap` only when `Map.ini` names no file, and that name is not read yet.
pub const NOT_MAP_INI: &str = "the file Map.ini names is not read yet";

/// An area as the Server maps page's view gives it (`server_maps::view::Area`): its corners and its monsters as
/// `[look, count, mob id]`, the look always none (an old game's map draws no model).
#[derive(Debug, Serialize)]
pub struct SourceArea {
    #[serde(rename = "box")]
    corners: Corners,
    monsters: Vec<(Option<usize>, u32, i32)>,
}

/// An NPC as the view gives it (`server_maps::view::Person`): its first point (none without one) and its type and id
/// as stored.
#[derive(Debug, Serialize)]
pub struct SourceNpc {
    x: f32,
    y: f32,
    z: f32,
    /// As stored, in radians.
    angle: f32,
    kind: u32,
    id: u32,
    /// What the server's NPC table holds for the hide rule, when one is read and holds the row.
    #[serde(skip_serializing_if = "Option::is_none")]
    record: Option<Record>,
}

/// What `game_view_actor_source` answers.
#[derive(Debug, Serialize)]
pub struct ActorSource {
    pub size: u32,
    /// A bit for each cell, as `server_map_walls` gives them; not in the answer: [`actor_walls`] gives them once per map
    /// and source, in binary.
    #[serde(skip)]
    pub walls: Vec<u8>,
    /// The client's monster names by mob id, from the studio's own reader of its monster table, for the page to
    /// compare with the templates the view tool drew (plan review); a mob id it does not name has none.
    pub names: BTreeMap<i32, String>,
    pub areas: Vec<SourceArea>,
    pub npcs: Vec<SourceNpc>,
    /// [`SAVED`], [`OPEN`] or [`CLIENT_COPY`].
    pub from: &'static str,
    /// What the page says beside the picture.
    pub note: String,
    /// Why the NPCs a server hides are shown, when no server's NPC table is read.
    #[serde(rename = "hiddenShown", skip_serializing_if = "Option::is_none")]
    pub hidden_shown: Option<String>,
}

impl ActorSource {
    fn of(
        map: ServerMap,
        from: &'static str,
        note: String,
        table: Result<Arc<NpcRecords>, String>,
    ) -> Self {
        let (table, hidden_shown) = match table {
            Ok(table) => (Some(table), None),
            Err(why) => (None, Some(why)),
        };
        let areas = map.areas.iter().map(|a| SourceArea {
            corners: (&a.corners).into(),
            monsters: a.monsters.iter().map(|&(id, n)| (None, n, id)).collect(),
        });
        let npcs = map.npcs.iter().map(|n| {
            let [x, y, z, angle] = n.points.first().copied().unwrap_or([f32::NAN; 4]);
            SourceNpc {
                x,
                y,
                z,
                angle,
                kind: n.kind,
                id: n.id,
                record: table.as_ref().and_then(|t| t.get(n.kind, n.id)),
            }
        });
        Self {
            size: map.size,
            areas: areas.collect(),
            npcs: npcs.collect(),
            walls: map.walls,
            names: BTreeMap::new(),
            from,
            note,
            hidden_shown,
        }
    }
}

/// The monsters and NPCs of the map the world file `file` is: the linked old server's, else the client's own copy.
pub fn actor_source(state: &AppState, file: GameFile) -> CommandResult<ActorSource> {
    let mut source = source_of(state, file)?;
    let own = OwnNames::client(file.archive_id);
    let names = own.read(state);
    let ids = source
        .areas
        .iter()
        .flat_map(|a| a.monsters.iter().map(|m| m.2));
    source.names = ids
        .filter_map(|id| {
            Some((
                id,
                names.label(Target::Monster, u64::try_from(id).ok()?)?.name,
            ))
        })
        .filter(|(_, name)| !name.is_empty())
        .collect();
    Ok(source)
}

/// The walls of the map [`actor_source`] reads for `file`: a bit for each cell. They never change with unsaved edits.
pub fn actor_walls(state: &AppState, file: GameFile) -> CommandResult<Vec<u8>> {
    Ok(source_of(state, file)?.walls)
}

/// The map of `file`: the linked old server's, else the client's own copy.
fn source_of(state: &AppState, file: GameFile) -> CommandResult<ActorSource> {
    let (_, map) = super::file_source(state, file)?;
    match setup_of(state, file.archive_id)?.server {
        Some(_) => linked(state, file.archive_id, map),
        None => client_copy(state, file.archive_id, map),
    }
}

/// The linked old server's `Map\<map>.svmap` as saved. Never the client's copy instead: the server reads its own.
fn linked(state: &AppState, id: u64, map: u16) -> CommandResult<ActorSource> {
    let name = format!(r"Map\{map}.svmap");
    let root = server::linked(state, id)?;
    let path = root.join("Map").join(format!("{map}.svmap"));
    // The path guard first (the file is in the linked folder and is no key material); only what it
    // finds missing is said to be.
    let (_, path, _) = server::file_of(state, id, &path.to_string_lossy()).map_err(|e| match e.code {
        "not_found" => refuse(format!(
            "The old server linked to this client has no {name} in its Data folder ({NOT_MAP_INI}), so the game \
             view draws no monsters or NPCs for map {map}."
        )),
        _ => e,
    })?;
    let table = server_table(state, id, &root);
    if let Some(open) = unsaved(state, &path, &name)? {
        let note = format!(
            "Monsters and NPCs from the linked old server's {name}, open in the Server maps editor with your unsaved \
             edits: {NOT_MAP_INI}, so the server may read another file."
        );
        return Ok(ActorSource::of(open, OPEN, note, table));
    }
    // Never more than a map can hold.
    let size = path.metadata().map_or(0, |m| m.len());
    if size > MOST_SVMAP {
        return Err(refuse(format!(
            "{name} holds {size} bytes, more than a server map can, so the game view draws no monsters or NPCs."
        )));
    }
    let bytes = std::fs::read(&path).map_err(|e| refuse(format!("{name} cannot be read: {e}")))?;
    let note = format!(
        "Monsters and NPCs from the linked old server's {name}, as saved: {NOT_MAP_INI}, so the server may read \
         another file."
    );
    Ok(ActorSource::of(read(&bytes, &name)?, SAVED, note, table))
}

/// The linked old server's NPC table, `NpcQuest.SData` at the top of its Data folder `root`, behind the same
/// path guard; why not, in words.
fn server_table(state: &AppState, id: u64, root: &Path) -> Result<Arc<NpcRecords>, String> {
    let path = root.join(hidden::FILE);
    let (_, path, _) = server::file_of(state, id, &path.to_string_lossy()).map_err(|e| {
        format!(
            "The linked old server's {} cannot be read ({}), {SHOWN}.",
            hidden::FILE,
            e.message
        )
    })?;
    hidden::read(&path)
}

/// The map the file `path` holds while it is open in the Server maps editor with edits not saved yet, read
/// as its 3D page reads it (`server_maps::view`); none when it is not open or holds no unsaved edit.
fn unsaved(state: &AppState, path: &Path, name: &str) -> CommandResult<Option<ServerMap>> {
    let tables = state.tables();
    let open = tables.values().filter(|d| d.session.dirty()).find_map(|d| {
        let file = d.file.as_ref().filter(|f| f.data.path == path)?;
        Some(map_of(&d.session.doc, file.map_base(&d.session)))
    });
    let words = |e| {
        refuse(format!(
            "{name}, open with unsaved edits, cannot be read as a server map ({e})."
        ))
    };
    open.transpose().map_err(words)
}

/// The client's own `world\<map>.svmap`, as its other viewers read it (the change list's copy, else the entry).
fn client_copy(state: &AppState, id: u64, map: u16) -> CommandResult<ActorSource> {
    let name = format!(r"world\{map}.svmap");
    let Some(entry) = entry_named(&state.archive(id)?.pack, &name) else {
        return Err(refuse(format!(
            "No old server is linked to this client and it holds no {name}, so the game view draws no monsters or \
             NPCs for map {map}. Link the old server's Data folder under the Server root to see its own."
        )));
    };
    let note = format!("Monsters and NPCs {CLIENT_WORDS} ({name}).");
    let map = read(&bytes_now(state, id, entry)?, &name)?;
    let shown = format!("From the client's copy: no server is linked, {SHOWN}.");
    Ok(ActorSource::of(map, CLIENT_COPY, note, Err(shown)))
}

fn read(bytes: &[u8], name: &str) -> CommandResult<ServerMap> {
    svmap::read(bytes).map_err(|e| {
        refuse(format!(
            "{name} cannot be read as a server map ({e}), so the game view draws no monsters or NPCs."
        ))
    })
}

fn refuse(words: String) -> CommandError {
    CommandError::new("invalid_input", words)
}
