//! The walls of an open server map: painted cell by cell (each stroke one call and one undo step of the table, kept
//! with the table until its Save writes it through the `.svmap` writer), the players' walls of a linked server, and where one can see and walk
//! ([`studio_formats::world::walk`]).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use serde::Serialize;
use studio_formats::world::svmap::{self, ServerMap};
use studio_formats::world::walk::{self, Cell, Grid, Ground, MAX_SIDE};

use super::number_of;
use crate::commands::table_files::FileFormat;
use crate::commands::tables::{TableState, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The most bytes read as a server map: the largest walls the reader takes and room for its lists.
const MOST_SVMAP: u64 = 80 << 20;
/// The most pockets listed.
const MOST_POCKETS: usize = 500;

fn refuse(words: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", words)
}

/// The open map `id`'s walls as they are now: its side and bitmap.
fn walls_now(state: &AppState, id: u64) -> CommandResult<(u32, Vec<u8>)> {
    with_doc(state, id, |doc| {
        let file = doc
            .file
            .as_ref()
            .filter(|f| matches!(f.format, FileFormat::ServerMap));
        let file = file.ok_or_else(|| refuse("this table is not a server map"))?;
        let map = svmap::read(file.map_base(&doc.session))?;
        Ok((map.size, map.walls))
    })
}

/// Sets the cells `wall` and clears the cells `open` of the open map `id`: one stroke of the brush. The table is then
/// unsaved; its Save writes the walls with its rows. Refused for a map that is read only, and while a save runs.
pub fn paint(state: &AppState, id: u64, wall: &[u32], open: &[u32]) -> CommandResult<TableState> {
    // A save keeps a copy of the file's record while it writes: a stroke meanwhile would be lost.
    let _one = state
        .file_save
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    with_doc(state, id, |doc| {
        if let Some(why) = &doc.older {
            return Err(refuse(why.clone()));
        }
        if !doc.session.editable() {
            return Err(refuse(
                "this map is read only, so its walls cannot be painted",
            ));
        }
        let file = doc
            .file
            .as_ref()
            .filter(|f| matches!(f.format, FileFormat::ServerMap));
        let file = file.ok_or_else(|| refuse("this table is not a server map"))?;
        let mut map = svmap::read(file.map_base(&doc.session))?;
        let changed = walk::paint(&mut map.walls, map.size, wall, true)?
            + walk::paint(&mut map.walls, map.size, open, false)?;
        if changed > 0 {
            let bytes = svmap::write(&map);
            // The writer is checked against the reader before the walls are kept; as bytes, since a NaN is not equal
            // to itself.
            if svmap::write(&svmap::read(&bytes)?) != bytes {
                return Err(refuse(
                    "the painted walls do not read back as they were written; nothing changed",
                ));
            }
            // One undo step of the table, so that Undo, Redo and Revert take the stroke with its rows.
            doc.session.rebase(Arc::from(bytes))?;
        }
        Ok(state_of(&doc.session))
    })
}

/// The child of `dir` named `name` in any case.
fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries.flatten().map(|e| e.path()).find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

/// A server map file, refused above [`MOST_SVMAP`] before more is read.
fn read_map(path: &Path) -> CommandResult<ServerMap> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", path.display()));
    let file = std::fs::File::open(path).map_err(io)?;
    let mut bytes = Vec::new();
    file.take(MOST_SVMAP + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > MOST_SVMAP {
        return Err(refuse(format!(
            "{} is larger than a server map can be",
            path.display()
        )));
    }
    Ok(svmap::read(&bytes)?)
}

/// The path and number of the open map `id`, and its linked server's Data folder.
fn place(state: &AppState, id: u64) -> CommandResult<(Option<u32>, Option<PathBuf>)> {
    let path = with_doc(state, id, |doc| {
        Ok(doc.file.as_ref().map(|f| f.data.path.clone()))
    })?;
    let Some(path) = path else {
        return Ok((None, None));
    };
    Ok((
        number_of(&path),
        crate::legacy::server::data_of(state, &path),
    ))
}

/// The number of the open map `id`, by its file's name.
pub fn number(state: &AppState, id: u64) -> CommandResult<Option<u32>> {
    Ok(place(state, id)?.0)
}

/// The players' walls of the open map `id`: `PlayerWalls\<n>.svmap` of the linked server it lies in, the bitmap only.
/// `None` without one; refused when its size differs, as the server refuses it.
pub fn player_walls(state: &AppState, id: u64) -> CommandResult<Option<Vec<u8>>> {
    let (Some(number), Some(data)) = place(state, id)? else {
        return Ok(None);
    };
    let Some(file) =
        child(&data, "PlayerWalls").and_then(|d| child(&d, &format!("{number}.svmap")))
    else {
        return Ok(None);
    };
    let (size, walls) = walls_now(state, id)?;
    let players = read_map(&file)?;
    if players.size != size || players.walls.len() != walls.len() {
        return Err(refuse(format!(
            "{} is {} wide and the map {size}: the server refuses it",
            file.display(),
            players.size
        )));
    }
    Ok(Some(players.walls))
}

/// The walls of map `number` of the server whose Data folder holds the open map `id`, for where its portals land.
pub fn other_walls(
    state: &AppState,
    id: u64,
) -> CommandResult<impl FnMut(u32) -> Option<studio_world::Walls>> {
    let maps = place(state, id)?.1.and_then(|data| child(&data, "Map"));
    Ok(move |number: u32| {
        let file = child(maps.as_ref()?, &format!("{number}.svmap"))?;
        read_map(&file).ok().map(|m| (m.size, m.walls))
    })
}

/// Whether one at `from` sees, chases or walks to `to`, on the walls as they are now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reach {
    /// The server's line of sight.
    pub sees: bool,
    /// The last open cell along the line.
    pub last: Cell,
    /// A monster there comes after one here: it sees it, or finds a way in its box.
    pub chases: bool,
    /// The fewest steps over the whole map, both ends included; none when nothing joins them.
    pub path: Option<Vec<Cell>>,
}

fn grid_of(size: u32, walls: &[u8]) -> CommandResult<Grid<'_>> {
    if size > MAX_SIDE {
        return Err(refuse(format!(
            "a map {size} wide is too wide to walk (at most {MAX_SIDE})"
        )));
    }
    Ok(Grid::new(size, walls)?)
}

pub fn reach(state: &AppState, id: u64, from: Cell, to: Cell) -> CommandResult<Reach> {
    let (size, walls) = walls_now(state, id)?;
    let grid = grid_of(size, &walls)?;
    let sight = walk::sight(&grid, from, to);
    Ok(Reach {
        sees: sight.clear,
        last: sight.last,
        chases: walk::chases(&grid, from, to),
        path: walk::walk(&grid, from, to),
    })
}

/// The open ground of a map: its pieces, and the ones the main ground does not join.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pockets {
    pub pieces: usize,
    /// The cells of the main ground.
    pub main: u32,
    /// The largest first, at most [`MOST_POCKETS`].
    pub pockets: Vec<PocketView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PocketView {
    pub cells: u32,
    pub low: Cell,
    pub high: Cell,
    pub at: Cell,
}

pub fn pockets(state: &AppState, id: u64) -> CommandResult<Pockets> {
    let (size, walls) = walls_now(state, id)?;
    let ground = Ground::of(&grid_of(size, &walls)?);
    let main = ground
        .main()
        .and_then(|m| ground.get(m))
        .map_or(0, |p| p.cells);
    let pockets = ground.pockets(MOST_POCKETS).into_iter();
    let pockets = pockets.map(|p| PocketView {
        cells: p.cells,
        low: p.low,
        high: p.high,
        at: p.at,
    });
    Ok(Pockets {
        pieces: ground.count(),
        main,
        pockets: pockets.collect(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
