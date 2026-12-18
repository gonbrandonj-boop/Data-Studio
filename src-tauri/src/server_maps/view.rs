//! An open server map for its 3D page: every row's numbers and one line of text, with the names the grid shows.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use studio_formats::tables::labels::{NO_CLIENT_NAME_LABEL, NO_ROW_LABEL};
use studio_formats::tables::server_map::map_of;
use studio_formats::tables::{Identity, Issue, Step};
use studio_formats::world::svmap;

use super::hidden::{self, NpcRecords, Record, SHOWN};
use super::number_of;
use crate::commands::tables::{validate, view_labelled, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// Two corners of an area as they are stored. A number that is none goes over as null.
#[derive(Debug, Serialize)]
pub struct Corners {
    x0: f32,
    z0: f32,
    x1: f32,
    z1: f32,
    y0: f32,
    y1: f32,
}

impl From<&[f32; 6]> for Corners {
    fn from(&[x0, y0, z0, x1, y1, z1]: &[f32; 6]) -> Self {
        Self {
            x0,
            z0,
            x1,
            z1,
            y0,
            y1,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Area {
    pub text: String,
    #[serde(rename = "box")]
    pub corners: Corners,
    /// Its monsters.
    pub count: u64,
    /// How many of each, and its mob id as stored.
    monsters: Vec<(u32, i32)>,
}

#[derive(Debug, Serialize)]
pub struct Named {
    pub text: String,
    #[serde(rename = "box")]
    pub corners: Corners,
}

#[derive(Debug, Serialize)]
pub struct Respawn {
    pub text: String,
    pub boxes: Vec<Corners>,
}

#[derive(Debug, Serialize)]
pub struct Mark {
    pub text: String,
    x: f32,
    y: f32,
    z: f32,
}

impl Mark {
    fn new(text: String, [x, y, z]: [f32; 3]) -> Self {
        Self { text, x, y, z }
    }
}

/// An NPC at its first point.
#[derive(Debug, Serialize)]
pub struct Person {
    #[serde(flatten)]
    at: Mark,
    /// As stored, in radians.
    angle: f32,
    guard: bool,
    /// The points a guard walks to and back.
    path: Vec<[f32; 3]>,
    /// Its type and id as stored.
    kind: u32,
    id: u32,
    /// What the server's NPC table holds for the hide rule, when one is read and holds the row.
    #[serde(skip_serializing_if = "Option::is_none")]
    record: Option<Record>,
}

/// The type of the guards, the NPCs that walk.
const GUARD: u32 = 8;

#[derive(Debug, Serialize)]
pub struct ServerMapView {
    pub size: u32,
    pub number: Option<u32>,
    /// The lists whose rows can be moved, added and removed.
    pub editable: Vec<String>,
    pub areas: Vec<Area>,
    pub npcs: Vec<Person>,
    pub portals: Vec<Mark>,
    pub respawns: Vec<Respawn>,
    pub ladders: Vec<Mark>,
    pub named: Vec<Named>,
    pub issues: Vec<Issue>,
    /// Why the NPCs a server hides are shown, when no server's NPC table is read.
    #[serde(rename = "hiddenShown", skip_serializing_if = "Option::is_none")]
    pub hidden_shown: Option<String>,
    /// As its grid says it ([`GridView::names_late`](studio_formats::tables::GridView::names_late)).
    #[serde(rename = "namesLate", skip_serializing_if = "std::ops::Not::not")]
    pub names_late: bool,
    #[serde(rename = "namesFailed", skip_serializing_if = "Option::is_none")]
    pub names_failed: Option<String>,
}

/// The NPC table of the server that reads the map at `path`: a linked server's (its Data folder); why none, in words. The
/// table is kept while its file is unchanged ([`hidden::read`]).
fn npc_table(state: &AppState, path: &Path) -> Result<Arc<NpcRecords>, String> {
    match crate::legacy::server::data_of(state, path) {
        Some(data) => hidden::read(&data.join(hidden::FILE)),
        None => Err(format!(
            "This map lies in no linked server's Data folder, {SHOWN}."
        )),
    }
}

fn not_a_map() -> CommandError {
    CommandError::new("invalid_input", "this table is not a server map")
}

/// The walls of the open map `id`, a bit for each cell.
pub fn walls(state: &AppState, id: u64) -> CommandResult<Vec<u8>> {
    with_doc(state, id, |doc| {
        let file = doc.file.as_ref().ok_or_else(not_a_map)?;
        Ok(svmap::read(file.map_base(&doc.session))?.walls)
    })
}

pub fn view(state: &AppState, id: u64) -> CommandResult<ServerMapView> {
    let (now, number, editable, path) = with_doc(state, id, |doc| {
        let file = doc.file.as_ref().ok_or_else(not_a_map)?;
        let open = doc.session.editable() && doc.older.is_none();
        let lists = |free: fn(&Identity) -> bool| -> Vec<String> {
            let lists = doc.session.lists().filter(|l| open && free(&l.identity));
            lists.map(|l| l.field.to_owned()).collect()
        };
        let editable = lists(|i| !matches!(i, Identity::ShownOnly { .. } | Identity::Locked));
        Ok((
            map_of(&doc.session.doc, file.map_base(&doc.session))?,
            number_of(&file.data.path),
            editable,
            file.data.path.clone(),
        ))
    })?;
    let (table, hidden_shown) = match npc_table(state, &path) {
        Ok(table) => (Some(table), None),
        Err(why) => (None, Some(why)),
    };
    // The label of each row's `column`, as the grid shows it.
    let names_late = std::cell::Cell::new(false);
    let names_failed = std::cell::OnceCell::new();
    let labels = |list: &str, column: &str| -> CommandResult<Vec<Option<String>>> {
        let list = [Step::Field(list.to_owned())];
        let grid = view_labelled(state, id, &list, 0, usize::MAX, "", &[])?;
        names_late.set(names_late.get() | grid.names_late);
        if let Some(why) = grid.names_failed {
            names_failed.get_or_init(|| why);
        }
        let at = grid.columns.iter().position(|c| c.key == column);
        let rows = grid.rows.into_iter();
        Ok(rows
            .map(|mut row| row.cells.get_mut(at?)?.label.take())
            .collect())
    };
    // Only a name: without one the row's own numbers say more.
    let label = |labels: &[Option<String>], row: usize| {
        let label = labels.get(row).cloned().flatten();
        label.filter(|l| l != NO_ROW_LABEL && l != NO_CLIENT_NAME_LABEL)
    };

    let monsters = labels("monster_areas", "monsters")?;
    let areas = now.areas.iter().enumerate().map(|(row, a)| Area {
        text: label(&monsters, row).unwrap_or_else(|| "no monsters".to_owned()),
        corners: (&a.corners).into(),
        count: a.monsters.iter().map(|&(_, count)| u64::from(count)).sum(),
        monsters: (a.monsters.iter())
            .map(|&(id, count)| (count, id))
            .collect(),
    });
    let areas = areas.collect();
    let names = labels("npcs", "id")?;
    let npcs = now.npcs.iter().enumerate().map(|(row, n)| {
        let number = format!("type {}, id {}", n.kind, n.id);
        let name = label(&names, row).unwrap_or(number);
        let [x, y, z, angle] = n.points.first().copied().unwrap_or([f32::NAN; 4]);
        let guard = n.kind == GUARD;
        let path = n.points.iter().filter(|_| guard && n.points.len() > 1);
        Person {
            at: Mark::new(name, [x, y, z]),
            angle,
            guard,
            path: path.map(|&[x, y, z, _]| [x, y, z]).collect(),
            kind: n.kind,
            id: n.id,
            record: table.as_ref().and_then(|t| t.get(n.kind, n.id)),
        }
    });
    let npcs = npcs.collect();
    let names = labels("portals", "map")?;
    let portals = now.portals.iter().enumerate().map(|(row, p)| {
        let to = match label(&names, row) {
            Some(name) => format!("{name} (map {})", p.map),
            None => format!("map {}", p.map),
        };
        let levels = match (p.min_level, svmap::read_max_level(p.max_level)) {
            (0, 0) => "any level".to_owned(),
            (low, high) => format!("level {low} to {high}"),
        };
        Mark::new(format!("to {to}, {levels}"), p.at)
    });
    let respawns = now.respawns.iter().map(|r| {
        // The faction rule of a respawn (`SuitsCountry`).
        let who = match r.faction {
            0 | 3 => "Light and Fury",
            1 => "Light",
            2 => "Fury",
            _ => "nobody",
        };
        Respawn {
            text: format!("for {who}"),
            boxes: r.boxes.iter().map(Corners::from).collect(),
        }
    });
    let ladders = now.ladders.iter();
    let named = now.named.iter().map(|n| Named {
        text: format!("name {}", n.name),
        corners: (&n.corners).into(),
    });
    Ok(ServerMapView {
        size: now.size,
        number,
        editable,
        areas,
        npcs,
        portals: portals.collect(),
        respawns: respawns.collect(),
        ladders: ladders.map(|&at| Mark::new(String::new(), at)).collect(),
        named: named.collect(),
        issues: validate(state, id)?,
        hidden_shown,
        names_late: names_late.get(),
        names_failed: names_failed.get().cloned(),
    })
}
