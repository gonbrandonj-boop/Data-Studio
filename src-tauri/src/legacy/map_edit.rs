//! An old client's `.wld` and `TacticsZone.zon` edited. The tab keeps its edits as a
//! list (Undo drops the last); each call reads the file again through the Client folder's byte reader
//! ([`super::route::bytes_now`]: its change list's copy when it has one), checks it is still the file the edits began
//! on, and applies them by [`world_write`], which keeps every byte it does not change and refuses what the client would
//! not read. Saved to the change list as one Replace that Undo takes back, or to a new file; never in place. Only
//! one save runs at a time; a refused save changes nothing.
//!
//! Either save runs the same steps ([`save_of`]): the edited map is read whole in memory; its edits are kept on the
//! disk while the save runs ([`left`]); it is written under a temporary name, flushed, opened again and read; what
//! was there goes to a `.bak`, and to an `.orig` the first time; a rename puts it in place, tried again when another
//! program holds the file; and it is opened and read once more where it is.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::{Kept, keep_backups, write_atomically, write_kept};
use studio_formats::crypto::sha256;
use studio_formats::legacy::world::{self, read_wld};
use studio_formats::legacy::world_write::{
    self as ww, Cell, Column, Form, Value, bmp_of, from_bmp, from_raw, heights, raw_of, set_heights,
};
use studio_formats::tables::text::{CodePage, parse_codepage, show_codepage};
use studio_formats::world::scene::WorldKind;
use tauri::AppHandle;

use super::changes::{ClientChanges, client_seen, refuse, work_of};
use super::map_held::{MOVED, still_held};
use super::route::bytes_now;
use super::tables::{Part, stage_files_checked, stage_files_swap};
use super::text::page_of;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The server map's NPC a client NPC is taken out with ([`Op::RemoveRow`]): its type, its id, and the x and z of its
/// first point when the two were taken out. The owner's rule: an NPC leaves the middle of the client's list only in a
/// save that changes the server map's rows with it, since every later NPC moves up a row. The writer holds the row to
/// the type and id named here; the page holds the save (`clientHalf.ts`): the client's map is not saved while the
/// server's map still holds this NPC. The place is for that check alone: the writer does not compare it with the
/// row's, since the only NPC of its kind on each map is one NPC wherever the two files put it (`halves.ts`), so which
/// of two rows of one type and id goes is the page's pairing to say.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerNpc {
    pub kind: u32,
    pub id: u32,
    pub x: f32,
    pub z: f32,
}

/// One edit, as the tab keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Op {
    /// Value `column` of row `row` of list `list`: a number as typed, a text in the client's code page (or `#41 42`);
    /// with `also`, more values of the same row set with it as one edit (a move or a turn in 3D).
    Set {
        list: String,
        row: usize,
        column: String,
        value: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        also: Vec<Also>,
        /// The SHA-256 of what its row held when it was first read (`map_held`): the row's whole bytes, those no
        /// column names too. Refused where the row holds other bytes now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
        /// What `column` and each of `also` held at that first reading, in that order, as the tab shows a value: the
        /// values the edit took the place of, kept with it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        was: Vec<String>,
    },
    /// Name `at` of name list `names`, changed in its slot.
    Rename {
        names: String,
        at: usize,
        name: String,
        /// The SHA-256 of the name it renamed, as [`Op::Set`]'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
        /// The name it renamed, as [`Op::Set`]'s `was`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    /// A place of file `name` in list `list`, where row `like` of the list is (else at 0, facing +z, up +y); `place`
    /// (position, forward, up) puts it there instead. For `effects`, `music` and `sounds` a row after the last
    /// (`world_write::add_row`): `name` is the sequence's number or the music's or sound's name.
    Add {
        list: String,
        name: String,
        like: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place: Option<[f32; 9]>,
        /// The SHA-256 of row `like`, as [`Op::Set`]'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
    },
    /// File `at` of list `list` taken out with its places.
    Delete {
        list: String,
        at: usize,
        /// The SHA-256 of its name, as [`Op::Set`]'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
    },
    /// A sound zone (`soundZones`) or a named box (`areas`) after the last, over the box `minimum` to `maximum`
    /// (`world_write::add_sound_zone`, `add_named_box`): `names` are the zone's 1 to 4 sounds, or the box's one name; a
    /// named box is of type `kind` (0, a hover label, when left out).
    AddBox {
        list: String,
        minimum: [f32; 3],
        maximum: [f32; 3],
        names: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<u32>,
    },
    /// A new row after the last of list `list` (portals or NPCs): row `like`'s values (an NPC without its patrol
    /// points), else a row of zeros (a portal for levels 0 to 999). No other row moves.
    AppendRow {
        list: String,
        like: Option<usize>,
        /// The SHA-256 of row `like`, as [`Op::Set`]'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
    },
    /// Row `row` of list `list` taken out: only the last portal, NPC or object (ladders pair with the server's by order);
    /// a placement, effect or sound zone anywhere, as nothing names one by its row; a named box anywhere, its label
    /// files re-pointed on save. An NPC goes from anywhere in its list when `with_server` names the server map's NPC
    /// that goes with it.
    RemoveRow {
        list: String,
        row: usize,
        /// The SHA-256 of row `row`, as [`Op::Set`]'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
        /// The server map's NPC taken out in the same step ([`ServerNpc`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        with_server: Option<ServerNpc>,
    },
    /// Rows `rows` of list `list`, which all name file `from`, name file `name` instead (`world_write::replace_file`):
    /// the Content Browser's replace. `name` is looked for in the map's own names and added after the last when the map
    /// does not hold it; for `effects` both are sequence numbers. Refused whole when a row names another file than
    /// `from` by then.
    Replace {
        list: String,
        rows: Vec<usize>,
        from: String,
        name: String,
    },
    /// The heights of the `.raw` or `.bmp` at `path`, whose SHA-256 the first reading fills: its bytes as they were
    /// then are kept by it ([`brought`]), so the file may change or go afterwards.
    Heights {
        path: PathBuf,
        sha256: Option<String>,
    },
    /// A brush stroke on a field's heights (`map_edit_ground.rs`).
    Ground(ground::Stroke),
    /// A paint stroke on a field's ground slots.
    Paint(ground::Paint),
    /// A road or river, laid over the hand work; the latest of each line wins.
    Line(ground::Line),
    /// A rule's places, laid over the hand work; the latest of each rule wins.
    Scatter(ground::Rule),
    /// A stroke of the coverage brush (`map_edit_cover.rs`): written into the client's coverage files when the map is
    /// saved; of the map file itself it changes only the samples of the slot grid it names.
    Cover(cover::Painted),
    /// A ground slot given a texture and a tile size, or its texture taken out.
    Layer(cover::Layer),
    /// The field given a water layout of its own (`map_edit_water.rs`): the map's name of its layout is changed here,
    /// and the layout's file, a copy with the settings the edits name (its tile size, colour, frame time and frames'
    /// names), is written when the map is saved.
    Water(water::Own),
}

impl Op {
    /// What it keeps of the row or name it writes (`map_held`); `None` for heights.
    pub(crate) fn held_mut(&mut self) -> Option<&mut Option<String>> {
        match self {
            Op::Set { held, .. }
            | Op::Rename { held, .. }
            | Op::Add { held, .. }
            | Op::Delete { held, .. }
            | Op::AppendRow { held, .. }
            | Op::RemoveRow { held, .. } => Some(held),
            Op::AddBox { .. }
            | Op::Replace { .. }
            | Op::Heights { .. }
            | Op::Ground(_)
            | Op::Paint(_)
            | Op::Line(_)
            | Op::Scatter(_)
            | Op::Cover(_)
            | Op::Layer(_)
            | Op::Water(_) => None,
        }
    }
}

/// An edit the tab keeps that was not applied to the file as it is now, with the words that say why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refused {
    pub op: Op,
    pub why: String,
}

/// One more value of an [`Op::Set`]'s row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Also {
    pub column: String,
    pub value: String,
}

/// A list as the tab shows it: its columns, its row count, and the rows of the list asked for.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListView {
    pub key: &'static str,
    pub label: &'static str,
    pub columns: &'static [Column],
    pub count: usize,
    pub names: Option<&'static str>,
    pub files: bool,
}

/// A name list: its folder in the client, and each name in the client's code page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamesView {
    pub key: &'static str,
    pub label: &'static str,
    pub folder: Option<&'static str>,
    pub names: Vec<String>,
}

/// The file with the tab's edits applied.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditView {
    pub title: String,
    /// The client's index as this view read it (the save checks it).
    pub seen: String,
    /// The SHA-256 of the file the edits began on.
    pub base: String,
    /// The edits, each heights file's SHA-256 filled in.
    pub ops: Vec<Op>,
    /// Whether the edits change the file, or a file saved beside it (a coverage texture, the map's own water
    /// layout).
    pub changed: bool,
    pub notes: Vec<String>,
    /// The tab's edits not applied because their row no longer holds what it held when they were made; the tab
    /// keeps them listed. Only a reading of the file as it is now (no base) has any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<Refused>,
    pub code_page: String,
    pub lists: Vec<ListView>,
    pub names: Vec<NamesView>,
    /// A field's side of heights; `None` for a dungeon or the zones.
    pub side: Option<usize>,
    /// The rows of the list asked for, each value as shown.
    pub rows: Vec<Vec<String>>,
    /// The identity of each of `rows` across the tab's edits (`map_ids`): a row the file held when the edits began by
    /// its place in that file (`12`), a row an edit added by that edit (`+3.0`), a row a rule laid (`~7`). Empty when
    /// no list was asked for, or its rows are no longer followed.
    pub ids: Vec<String>,
    /// What the file the edits began on holds for each of `rows`, each value as shown; `None` for a row that is not
    /// in it. As long as `ids`.
    pub as_read: Vec<Option<Vec<String>>>,
}

/// What a save did, in words, with the change list after it when it staged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapSaved {
    pub message: String,
    pub changes: Option<ClientChanges>,
    /// The save's number among those Undo can step back over ([`steps`]); none when it staged nothing, or was not kept
    /// (the message says why).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u64>,
}

/// The file `entry` of client `id` with `ops` applied.
struct Edited {
    title: String,
    seen: String,
    form: Form,
    page: CodePage,
    was: [u8; 32],
    /// The file the edits began on.
    read: Vec<u8>,
    bytes: Vec<u8>,
    /// Each row's identity after the edits.
    ids: ids::Ids,
    notes: Vec<String>,
    refused: Vec<Refused>,
}

/// The largest heights file read: a field's side is at most 1025 (an even extent up to
/// 2048), so its `.raw` is about 2 MB and an 8-bit `.bmp` about 1 MB; 16 MB leaves room for a picture of more bits.
const MOST: u64 = 16 << 20;

#[path = "map_edit_cover.rs"]
pub(crate) mod cover;
#[path = "map_edit_ground.rs"]
pub(crate) mod ground;
#[path = "map_edit_labels.rs"]
mod labels;
#[path = "map_edit_left.rs"]
pub(crate) mod left;
pub(crate) use labels::rows_past_problems;
#[path = "map_ids.rs"]
pub(crate) mod ids;
#[cfg(test)]
#[path = "map_ids_tests.rs"]
mod ids_tests;
#[cfg(test)]
#[path = "map_edit_labels_tests.rs"]
mod labels_tests;
#[path = "map_proof.rs"]
pub(crate) mod proof;
#[cfg(test)]
#[path = "map_proof_tests.rs"]
mod proof_tests;
#[path = "map_edit_rows.rs"]
mod rows;
#[cfg(test)]
#[path = "map_edit_rows_tests.rs"]
mod rows_tests;
#[path = "map_edit_steps.rs"]
pub(crate) mod steps;
#[cfg(test)]
#[path = "map_edit_steps_tests.rs"]
mod steps_tests;
#[path = "map_edit_water.rs"]
pub(crate) mod water;

pub(super) fn bad(e: studio_formats::error::FormatError) -> CommandError {
    refuse(e.to_string())
}

/// Each heights file as it was read when brought in, by its SHA-256, so the calls after never read it again.
static BROUGHT: Mutex<Vec<(String, Arc<Vec<u8>>)>> = Mutex::new(Vec::new());
/// The most [`BROUGHT`] holds; the oldest goes first. shortcut: one gone is read again from its file, and a file changed
/// since takes out its one edit with words ([`edit`]); raise it if many large fields are brought in in one session.
const HOLD: usize = 64 << 20;

/// The bytes of the heights file `path` as they were brought in: kept ones by `sha`, else read now (`sha` filled when
/// `None`, checked when not).
fn brought(path: &Path, sha: &mut Option<String>) -> CommandResult<Arc<Vec<u8>>> {
    let mut held = BROUGHT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(kept) = sha
        .as_deref()
        .and_then(|s| held.iter().find(|(k, _)| k.eq_ignore_ascii_case(s)))
    {
        return Ok(kept.1.clone());
    }
    drop(held);
    super::import::refuse_key(path)?;
    let size = std::fs::metadata(path)
        .map_err(|e| refuse(format!("{} cannot be read: {e}", path.display())))?
        .len();
    if size > MOST {
        return Err(refuse(format!(
            "{} is larger than any field's heights",
            path.display()
        )));
    }
    let bytes = Arc::new(
        std::fs::read(path)
            .map_err(|e| refuse(format!("{} cannot be read: {e}", path.display())))?,
    );
    let read = hex::encode(sha256(&bytes));
    match sha {
        Some(was) if !was.eq_ignore_ascii_case(&read) => {
            return Err(CommandError::new(
                "conflict",
                format!(
                    "{} changed since its heights were brought in, and the studio no longer holds them as they were: \
                     bring it in again.",
                    path.display()
                ),
            ));
        }
        _ => *sha = Some(read.clone()),
    }
    held = BROUGHT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.retain(|(k, _)| *k != read);
    held.push((read, bytes.clone()));
    while held.iter().map(|(_, b)| b.len()).sum::<usize>() > HOLD && held.len() > 1 {
        held.remove(0);
    }
    Ok(bytes)
}

/// Forgets the heights kept by `sha`, as [`HOLD`] would.
#[cfg(test)]
pub(super) fn forget(sha: &str) {
    let mut held = BROUGHT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.retain(|(k, _)| k != sha);
}

/// The heights the file `path` holds for a field of side `side` whose heights are `now`, as it was brought in (`sha`).
fn heights_of(
    path: &Path,
    sha: &mut Option<String>,
    side: usize,
    now: &[u16],
) -> CommandResult<Vec<u16>> {
    let bytes = brought(path, sha)?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "raw" => from_raw(side, &bytes).map_err(bad),
        "bmp" => from_bmp(side, now, &bytes).map_err(bad),
        _ => Err(refuse("Heights come in as a .raw or a .bmp")),
    }
}

/// `op` applied to `bytes`; its words when it says what it did.
fn apply(
    form: Form,
    page: CodePage,
    bytes: &mut Vec<u8>,
    op: &mut Op,
) -> CommandResult<Option<String>> {
    let world = |form| match form {
        Form::World { episode8 } => Ok(episode8),
        Form::Zones | Form::Env => Err(refuse("Only a .wld has names, files and heights")),
    };
    match op {
        Op::Set {
            list,
            row,
            column,
            value,
            also,
            ..
        } => {
            let map = ww::map(form, bytes).map_err(bad)?;
            let columns = map.list(list).map_err(bad)?.columns;
            let named = std::iter::once((column.as_str(), value.as_str()))
                .chain(also.iter().map(|a| (a.column.as_str(), a.value.as_str())));
            // A text in the client's code page; a number as typed.
            let mut cells = Vec::new();
            for (column, value) in named {
                let kind = columns.iter().find(|c| c.key == column).map(|c| c.kind);
                let text = match kind {
                    Some(ww::Kind::Text | ww::Kind::Tail) => {
                        Some(parse_codepage(value, page).map_err(bad)?)
                    }
                    _ => None,
                };
                cells.push((column, value, text));
            }
            let values: Vec<(&str, Value)> = (cells.iter())
                .map(|(c, v, t)| (*c, t.as_deref().map_or(Value::Number(v), Value::Text)))
                .collect();
            ww::set_cells(form, bytes, list, *row, &values).map_err(bad)?;
        }
        Op::Rename {
            names, at, name, ..
        } => {
            let name = parse_codepage(name, page).map_err(bad)?;
            ww::rename(world(form)?, bytes, names, *at, &name).map_err(bad)?;
        }
        Op::Add {
            list,
            name,
            like,
            place: at,
            ..
        } => {
            let episode8 = world(form)?;
            let mut place = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
            // An effect, music zone or sound after the last (the library's), copying row `like`'s other values.
            if ww::ADDED_LISTS.contains(&list.as_str()) {
                let name = parse_codepage(name, page).map_err(bad)?;
                ww::add_row(episode8, bytes, list, &name, at.unwrap_or(place), *like)
                    .map_err(bad)?;
                return Ok(None);
            }
            if let Some(at) = at {
                if at.iter().any(|v| !v.is_finite()) {
                    return Err(refuse("A place is given as numbers only"));
                }
                place = *at;
            } else if let Some(like) = like {
                let map = ww::map(form, bytes).map_err(bad)?;
                let rows = map.list(list).map_err(bad)?;
                let at = *rows
                    .rows
                    .get(*like)
                    .ok_or_else(|| refuse(format!("{} has no row {}", rows.label, *like + 1)))?;
                for (k, c) in rows.columns.iter().skip(1).take(9).enumerate() {
                    place[k] = f32::from_le_bytes(
                        bytes[at + c.at..at + c.at + 4]
                            .try_into()
                            .unwrap_or_default(),
                    );
                }
            }
            let name = parse_codepage(name, page).map_err(bad)?;
            ww::add_place(episode8, bytes, list, &name, place).map_err(bad)?;
        }
        Op::Delete { list, at, .. } => {
            return Ok(Some(
                ww::delete_file(world(form)?, bytes, list, *at).map_err(bad)?,
            ));
        }
        Op::AddBox {
            list,
            minimum,
            maximum,
            names,
            kind,
        } => rows::add_box(
            world(form)?,
            bytes,
            list,
            *minimum,
            *maximum,
            names,
            *kind,
            page,
        )?,
        Op::Replace {
            list,
            rows,
            from,
            name,
        } => {
            let episode8 = world(form)?;
            let (from, name) = (
                parse_codepage(from, page).map_err(bad)?,
                parse_codepage(name, page).map_err(bad)?,
            );
            ww::replace_file(episode8, bytes, list, rows, &from, &name).map_err(bad)?;
        }
        Op::AppendRow { list, like, .. } => rows::append(world(form)?, bytes, list, *like)?,
        Op::RemoveRow {
            list,
            row,
            with_server,
            ..
        } => rows::remove(world(form)?, bytes, list, *row, with_server.as_ref())?,
        Op::Heights { path, sha256 } => {
            let episode8 = world(form)?;
            let (side, now) = heights(episode8, bytes).map_err(bad)?;
            let new = heights_of(path, sha256, side, &now)?;
            set_heights(episode8, bytes, &new).map_err(bad)?;
        }
        Op::Ground(s) => ground::stroke(world(form)?, bytes, s)?,
        Op::Paint(p) => ground::paint(world(form)?, bytes, p)?,
        // Laid over everything else once all edits are applied ([`ground::layers`]).
        Op::Line(_) | Op::Scatter(_) => world(form).map(|_| ())?,
        // Its coverage is written into the coverage files at the save ([`cover::cover_parts`]).
        Op::Cover(p) => cover::painted(world(form)?, bytes, p)?,
        Op::Layer(l) => cover::layer(world(form)?, bytes, l)?,
        // Its layout's file is made at the save ([`water::water_part`]).
        Op::Water(o) => water::own(world(form)?, bytes, o)?,
    }
    Ok(None)
}

/// The client's episode as the Client folder's readers take it, from the open client's index
/// Episode 8's rule for its version 1, Episodes 4 to 6's for version 0
/// (`episode_of` names none of the three, and the three share one rule); `None`, not known, for any other.
fn episode8_of(index: &studio_formats::sah::Sah) -> Option<bool> {
    match (super::save::episode_of(index), index.version) {
        (Some(8), _) => Some(true),
        (Some(4..=6), _) | (None, 0) => Some(false),
        _ => None,
    }
}

/// Refused, in a conflict's words (the tab keeps its edits), when the file the tab names `name` is not
/// the file `title` at its place in the list now: the folder was listed again (Refresh) and its places moved.
fn refuse_other(name: Option<&str>, title: &str) -> CommandResult<()> {
    match name {
        Some(name) if name != title => Err(CommandError::new(
            "conflict",
            format!(
                "This tab's file {name} is not at its place in the folder's list any more: {title} is there now. \
                 Nothing was changed, and the edits are kept. Refresh the folder on its page, so the tab finds its \
                 file again."
            ),
        )),
        _ => Ok(()),
    }
}

/// Reads file `entry` of client `id` again and applies `ops`; refused when it is not the file `base` names any more. An
/// edit refused stops there, in its words: the tab keeps the edits before it. With `keep`, the tab's own call, a heights
/// edit whose file the studio no longer holds as it was brought in is taken out of `ops` with words, and the others
/// stay; a save refuses it instead, so nothing is saved without it. Every edit tied to a row or name is
/// checked on every reading ([`still_held`]): it applies only where that row or name still holds what it held at the
/// edit's first reading, which must come with a base. On the file the edits began on that always holds; on a file
/// read without a base ("Apply them to the file as it is now") an edit that does not is not applied: with `keep` it
/// moves to [`Edited::refused`] with its words, and the others go on; else it stops there.
fn edit(
    state: &AppState,
    id: u64,
    place: (usize, Option<&str>),
    base: Option<&str>,
    ops: &mut Vec<Op>,
    keep: bool,
) -> CommandResult<Edited> {
    edit_with(state, id, place, base, ops, (keep, false))
}

/// [`edit`]; with `prove`, a save's call, each edit is proven as it is applied (`proof`): against the file as it was
/// just before it, nothing changed but what the edit owns, and every value it set holds what was typed. One that is
/// not proven stops the save there, with nothing written. On any call, an edit that puts rows in or takes them out is
/// refused in a file whose bytes cannot all be accounted for ([`proof::gate`]).
fn edit_with(
    state: &AppState,
    id: u64,
    (entry, name): (usize, Option<&str>),
    base: Option<&str>,
    ops: &mut Vec<Op>,
    (keep, prove): (bool, bool),
) -> CommandResult<Edited> {
    let archive = state.archive(id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    refuse_other(name, &title)?;
    let client = archive.pack.client();
    let seen = hex::encode(client.index_sha256());
    let page = page_of(state, &archive);
    let episode8 = episode8_of(client.index());
    drop(archive);
    let bytes = bytes_now(state, id, entry)?;
    let was = sha256(&bytes);
    if base.is_some_and(|b| !b.eq_ignore_ascii_case(&hex::encode(was))) {
        return Err(CommandError::new(
            "conflict",
            format!(
                "{title} changed since its edits began (by a save of this tab, another tab, or in the change list). \
                 Nothing was changed, and the edits are kept: \"Apply them to the file as it is now\" applies each \
                 one whose row still holds what it held, and lists the others with what was typed."
            ),
        ));
    }
    // A map kept under another name is one by its signature, as it is read.
    let form = match world::kind_by(&title, &bytes) {
        Some(WorldKind::World) => Form::World {
            // One the studio reads only by passing over what the game would not is shown, never edited.
            episode8: ww::rule_for(&bytes, episode8).map_err(|e| {
                match world::read_only(&bytes, episode8.unwrap_or(false)) {
                    Some(why) => refuse(format!(
                        "{title} is shown, not edited, and nothing was changed. {why}"
                    )),
                    None => bad(e),
                }
            })?,
        },
        Some(WorldKind::TacticsZones) => Form::Zones,
        Some(WorldKind::EnvironmentPhases) => Form::Env,
        _ => {
            return Err(refuse(format!(
                "{title} is not edited here: only a .wld, a .env and TacticsZone.zon are"
            )));
        }
    };
    if ops.iter().any(proof::structural) {
        proof::gate(form, &title, &bytes)?;
    }
    let mut rows = ids::Ids::read(form, &bytes);
    let mut edited = bytes.clone();
    let mut notes = Vec::new();
    let mut refused = Vec::new();
    // An edit is numbered among those the tab keeps, as the screen counts them (an edit moved to
    // `refused` before it is not counted).
    let mut n = 0;
    while n < ops.len() {
        let number = n + 1;
        let before = prove.then(|| edited.clone());
        // Only an edit that moves bytes adds a row or takes one out.
        let moves = proof::structural(&ops[n]);
        let taken = match moves {
            true => ids::Ids::taking(form, &edited, &ops[n]),
            false => Vec::new(),
        };
        let done = still_held(form, page, &edited, &mut ops[n], base.is_some())
            .and_then(|()| apply(form, page, &mut edited, &mut ops[n]))
            .and_then(|words| {
                if let Some(before) = &before {
                    let owned = proof::owned(form, page, before, &ops[n]);
                    let what = format!("Edit {number}");
                    proof::proven(form, (before, &edited), &owned, &what)?;
                }
                Ok(words)
            });
        match done {
            Ok(words) => {
                if moves {
                    rows.after(form, &edited, taken, Some(number));
                }
                notes.extend(words);
                n += 1;
            }
            // Not applied, and not dropped either: it stays listed with why, as an edit whose row moved does, so
            // a later save is never taken to hold heights it does not.
            Err(e) if keep && e.code == "conflict" && matches!(ops[n], Op::Heights { .. }) => {
                refused.push(Refused {
                    why: format!(
                        "The heights brought in were not applied: {} The other edits are kept. It stays listed, \
                         and nothing was written for it: bring the heights in again.",
                        e.message
                    ),
                    op: ops.remove(n),
                });
            }
            Err(e) if keep && e.code == MOVED => refused.push(Refused {
                why: format!(
                    "{} It stays listed, and nothing was written for it.",
                    e.message
                ),
                op: ops.remove(n),
            }),
            // Its own words name the edit.
            Err(e) if e.code == proof::UNPROVEN => return Err(e),
            Err(e) => {
                return Err(CommandError {
                    message: format!("Edit {number} was refused: {}", e.message),
                    ..e
                });
            }
        }
    }
    let before = prove.then(|| edited.clone());
    ground::layers(form, page, &mut edited, ops)?;
    rows.after(form, &edited, Vec::new(), None);
    if let Some(before) = &before {
        let what = "The lines and rules of this map";
        let laid = proof::laid(form, page, before, ops);
        proof::proven(form, (before, &edited), &laid, what)?;
    }
    let mut done = Edited {
        title,
        seen,
        form,
        page,
        was,
        read: bytes,
        bytes: edited,
        ids: rows,
        notes,
        refused,
    };
    if keep {
        done.notes.extend(missing_models(state, id, &done, ops));
    }
    Ok(done)
}

/// A warning for each model `ops` named that the client does not have: the game then gives up the whole map (ps0032
/// 0x68733A, EP4 0x44383C, EP5 0x451E7B, EP6 0x450FC7). Nothing is said when the client's files cannot be listed.
fn missing_models(state: &AppState, id: u64, e: &Edited, ops: &[Op]) -> Vec<String> {
    let paths = || -> Option<Vec<String>> {
        let map = ww::map(e.form, &e.bytes).ok()?;
        let mut paths: Vec<String> = Vec::new();
        for op in ops {
            let (Op::Rename { names, name, .. }
            | Op::Add {
                list: names, name, ..
            }
            | Op::Replace {
                list: names, name, ..
            }) = op
            else {
                continue;
            };
            // An effect added names a sequence, not a file.
            let Ok(list) = map.name_list(names) else {
                continue;
            };
            let name = parse_codepage(name, e.page).ok()?;
            let Some(folder) = list.folder else { continue };
            let path = super::check_world::model_path(folder, &name);
            // A name a later edit changed again, or took out, is not in the map.
            let kept = (list.slots.iter()).any(|&at| ww::slot_text(&e.bytes, at) == name);
            if kept && !paths.contains(&path) {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            return None;
        }
        super::faces::missing(state, &*state.archive(id).ok()?, paths).ok()
    };
    (paths().unwrap_or_default().into_iter())
        .map(|path| {
            format!(
                "{path} is not in this client. The game does not load a map when one of its models is missing: correct \
                 the name, or add the file to the client."
            )
        })
        .collect()
}

/// The view of `e`, with the rows of list `list` when asked.
fn view_of(e: &Edited, ops: Vec<Op>, list: Option<&str>) -> CommandResult<EditView> {
    let map = ww::map(e.form, &e.bytes).map_err(bad)?;
    let text = |b: &[u8]| show_codepage(b, e.page);
    let shown = |bytes: &[u8], l: &ww::List, at: usize| -> Vec<String> {
        (l.columns.iter())
            .map(|c| match ww::cell(bytes, at, c) {
                Cell::Number(n) => n,
                Cell::Text(t) => text(&t),
            })
            .collect()
    };
    let (rows, ids, as_read) = match list {
        Some(key) => {
            let l = map.list(key).map_err(bad)?;
            let rows = l.rows.iter().map(|&at| shown(&e.bytes, l, at)).collect();
            // Each row's identity, and by it what the file the edits began on holds for the row.
            let known = e.ids.of(key).unwrap_or(&[]);
            let read = ww::map(e.form, &e.read).ok();
            let was = read.as_ref().and_then(|m| m.list(key).ok());
            let as_read = (known.iter())
                .map(|id| match (id, was) {
                    (ids::Id::Read(row), Some(l)) => {
                        l.rows.get(*row).map(|&at| shown(&e.read, l, at))
                    }
                    _ => None,
                })
                .collect();
            (rows, known.iter().map(|id| id.text()).collect(), as_read)
        }
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    let lists = (map.lists.iter())
        .map(|l| ListView {
            key: l.key,
            label: l.label,
            columns: l.columns,
            count: l.rows.len(),
            names: l.names,
            files: l.files,
        })
        .collect();
    let names = (map.names.iter())
        .map(|n| NamesView {
            key: n.key,
            label: n.label,
            folder: n.folder,
            names: n
                .slots
                .iter()
                .map(|&at| text(ww::slot_text(&e.bytes, at)))
                .collect(),
        })
        .collect();
    // A stroke of paint and a setting of the map's own water are saved in files beside the map, which may itself stay
    // as it was.
    let beside = (ops.iter()).any(|op| matches!(op, Op::Cover(_) | Op::Water(_)));
    Ok(EditView {
        title: e.title.clone(),
        seen: e.seen.clone(),
        base: hex::encode(e.was),
        ops,
        changed: beside || sha256(&e.bytes) != e.was,
        notes: e.notes.clone(),
        refused: e.refused.clone(),
        code_page: e.page.label().to_owned(),
        lists,
        names,
        side: map.heights.map(|h| h.side),
        rows,
        ids,
        as_read,
    })
}

/// [`edit_view_of`] with no name to check: the tests' reading.
#[cfg(test)]
pub(crate) fn edit_view(
    state: &AppState,
    id: u64,
    entry: usize,
    base: Option<&str>,
    ops: Vec<Op>,
    list: Option<&str>,
) -> CommandResult<EditView> {
    edit_view_of(state, id, (entry, None), base, ops, list)
}

/// [`legacy_map_edit`] on the app state: the file at `place.0`, refused when it is not the file `place.1` names.
pub(crate) fn edit_view_of(
    state: &AppState,
    id: u64,
    place: (usize, Option<&str>),
    base: Option<&str>,
    mut ops: Vec<Op>,
    list: Option<&str>,
) -> CommandResult<EditView> {
    let e = edit(state, id, place, base, &mut ops, true)?;
    view_of(&e, ops, list)
}

/// The bytes [`save`] would stage for `ops` over file `entry` as the studio reads it now (the change list's
/// copy, else the client's), refused as a save refuses them; written nowhere: the game view draws them.
pub(crate) fn edited_bytes(
    state: &AppState,
    id: u64,
    entry: usize,
    base: Option<&str>,
    mut ops: Vec<Op>,
) -> CommandResult<Vec<u8>> {
    Ok(edit(state, id, (entry, None), base, &mut ops, false)?.bytes)
}

/// `ops` applied in turn to `bytes`, a map of `form`, as a save applies a tab's edits ([`edit_with`]): each applied by
/// the editor's own writer and proven to have changed nothing but what it owns, then the lines and rules laid and
/// proven. No client is open and nothing is written: the headless trials (`cli`) run the editor's edits on a copy of
/// a map through this, and take an edit back as the tab's Undo does, by applying the list without it.
pub(crate) fn applied(form: Form, bytes: &[u8], ops: &[Op]) -> CommandResult<Vec<u8>> {
    let page = studio_formats::config::legacy_text::default_page();
    let mut ops = ops.to_vec();
    let mut edited = bytes.to_vec();
    if ops.iter().any(proof::structural) {
        proof::gate(form, "The map", bytes)?;
    }
    for (n, op) in ops.iter_mut().enumerate() {
        let before = edited.clone();
        let what = format!("Edit {}", n + 1);
        apply(form, page, &mut edited, op).map_err(|e| CommandError {
            message: format!("{what} was refused: {}", e.message),
            ..e
        })?;
        let owned = proof::owned(form, page, &before, op);
        proof::proven(form, (&before, &edited), &owned, &what)?;
    }
    let before = edited.clone();
    ground::layers(form, page, &mut edited, &ops)?;
    let laid = proof::laid(form, page, &before, &ops);
    proof::proven(
        form,
        (&before, &edited),
        &laid,
        "The lines and rules of this map",
    )?;
    Ok(edited)
}

/// The clients (by their index's path) a map save runs for: one at a time each.
static SAVING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// A save running for one client; the next waits for its end ([`Saving::start`] refuses it meanwhile).
pub(super) struct Saving(PathBuf);

impl Saving {
    pub(super) fn start(client: &Path) -> CommandResult<Self> {
        let mut running = SAVING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if running.iter().any(|p| p == client) {
            return Err(refuse("Another save is running: try again when it ends"));
        }
        running.push(client.to_path_buf());
        Ok(Self(client.to_path_buf()))
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        let mut running = SAVING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        running.retain(|p| *p != self.0);
    }
}

/// What a saved file must pass when it is opened again: the studio's reader of `form` takes it, and for a world file
/// the client's own reader does too.
pub(crate) fn reads(form: Form, bytes: &[u8]) -> studio_formats::error::Result<()> {
    ww::map(form, bytes)?;
    if let Form::World { episode8 } = form {
        read_wld(bytes, episode8)?;
    }
    Ok(())
}

/// Stages `part`, a version of a client's map kept elsewhere (the map's history, `commands::world_store`), over the
/// change list's copy `now`, as a save of the map into the list would: the version is read whole first, and one that
/// does not read as the map it is changes nothing; what the list held is kept as the map's `.bak` and the client's
/// own file as its `.orig` the first time ([`left::backup_of`]); the staged copy is read again before the list names
/// it and once more through the list. With the list, the words a save says of the two backups. Nothing staged (the
/// list changed meanwhile, or the copy failed a check), the backups made for it are taken back.
pub(crate) fn stage_kept(
    state: &AppState,
    id: u64,
    part: Part,
    now: &[u8],
) -> CommandResult<(Option<ClientChanges>, String)> {
    let archive = state.archive(id)?;
    let title = archive.pack.display_name(part.entry);
    let not_a_map = |e: studio_formats::error::FormatError| {
        refuse(format!(
            "The kept version of {title} does not read as the map it is ({e}). Nothing was changed."
        ))
    };
    let episode8 =
        ww::rule_for(&part.bytes, episode8_of(archive.pack.client().index())).map_err(not_a_map)?;
    let form = Form::World { episode8 };
    reads(form, &part.bytes).map_err(not_a_map)?;
    let work = work_of(state, &archive)?;
    let own = archive.pack.read_entry(part.entry)?;
    drop(archive);
    let backups = keep_backups(&left::backup_of(&work, &title), &own, now)?;
    let words = format!(
        " What the change list held of {title} before is kept as {}; the first the map ever held is kept as {} ({}).",
        backups.bak.display(),
        backups.orig.display(),
        match backups.made {
            true => "made now",
            false => "made by an earlier save, and left as it is",
        }
    );
    let reads_back = |_: usize, back: &[u8]| reads(form, back);
    match stage_files_checked(state, id, vec![part], Some(&reads_back)) {
        Ok(Some(changes)) => Ok((Some(changes), words)),
        none => {
            let back = backups.take_back().map_or_else(String::new, |left| {
                format!(" A backup made for it could not be taken back ({left}).")
            });
            match none {
                Err(mut why) => {
                    why.message += &back;
                    Err(why)
                }
                _ => Ok((None, back)),
            }
        }
    }
}

/// [`legacy_map_save`] on the app state: to the client's change list when `target` is `None`, else to the new file
/// `target`.
#[cfg(test)]
pub(crate) fn save(
    state: &AppState,
    id: u64,
    entry: usize,
    seen: &str,
    base: &str,
    ops: Vec<Op>,
    target: Option<&Path>,
) -> CommandResult<MapSaved> {
    let name = state.archive(id)?.pack.display_name(entry);
    save_of(state, id, (entry, &name), seen, base, ops, target)
}

/// Why a Save as of the map `title` to `target` did not happen (`why`; `as_it_was`: the file that failed is as it
/// was). The files the save had put before that one (`put`) are taken back first, so every file is as it was; when
/// one is not, the save's edits stay kept on the disk too (`left`).
fn not_saved(
    (title, target): (&str, &Path),
    (why, as_it_was): (String, bool),
    put: Vec<(&Path, Kept)>,
    left: &mut left::Running,
) -> CommandError {
    let mut wrong = Vec::new();
    for (path, kept) in put.into_iter().rev() {
        if let Some(why) = kept.take_back(path) {
            wrong.push(format!(" {} could not be put back: {why}.", path.display()));
        }
    }
    let end = match as_it_was && wrong.is_empty() {
        true => "A file that was there is as it was, and the edits are still here.".to_owned(),
        false => {
            left.keep();
            format!(
                "Not every file is as it was.{} The edits are still here, and stay kept on the disk until a save \
                 of them ends: save again.",
                wrong.concat()
            )
        }
    };
    CommandError::new(
        "io",
        format!(
            "{title} was not saved to {}: {why}. {end}",
            target.display()
        ),
    )
}

/// What a save kept of the map it replaced, in words (empty when nothing was there to keep).
fn kept_words(orig: &Path, made: bool, bak: &Path) -> String {
    format!(
        " What it held before this save is kept as {}; the first it ever held is kept as {} ({}).",
        bak.display(),
        orig.display(),
        match made {
            true => "made now",
            false => "made by an earlier save, and left as it is",
        }
    )
}

/// [`legacy_map_save`] on the app state: the file at `place.0`, refused when it is not the file `place.1` names.
pub(crate) fn save_of(
    state: &AppState,
    id: u64,
    (entry, name): (usize, &str),
    seen: &str,
    base: &str,
    mut ops: Vec<Op>,
    target: Option<&Path>,
) -> CommandResult<MapSaved> {
    let _one = Saving::start(&state.archive(id)?.canonical)?;
    let e = edit_with(
        state,
        id,
        (entry, Some(name)),
        Some(base),
        &mut ops,
        (false, true),
    )?;
    let message = |m: String| MapSaved {
        message: m,
        changes: None,
        step: None,
    };
    // The coverage files the paint strokes change: read, painted and checked before anything is written.
    let painted = cover::cover_parts(state, id, &e.title, &ops)?;
    // The water layout of the map's own: read, copied with what the edits set and checked before anything is written.
    let watered = water::water_part(state, id, (entry, &e.title), &e.bytes, &ops)?;
    // Water settings made for a layout the map no longer names are not written, and every answer says so.
    let water_left = water::settings_left_out(&ops, &e.bytes)?
        .map_or_else(String::new, |words| format!(" {words}"));
    if target.is_none() && painted.is_empty() && watered.is_none() && sha256(&e.bytes) == e.was {
        return Ok(message(format!(
            "{} is as it was: nothing to save.{water_left}",
            e.title
        )));
    }
    // The edited map whole, before anything is written.
    reads(e.form, &e.bytes).map_err(|why| {
        refuse(format!(
            "{} with these edits does not read as the file it is ({why}). Nothing was written, and the edits are \
             still here.",
            e.title
        ))
    })?;
    let work = work_of(state, &*state.archive(id)?)?;
    match target {
        Some(target) => {
            super::import::refuse_key(target).map_err(|_| {
                refuse("A place holding key material was chosen: nothing was written.")
            })?;
            crate::project::refuse_export_into(state, target, "The file")?;
            // The label files a named box taken out moves go beside the copy, named after it.
            let before = bytes_now(state, id, entry)?;
            let labels = labels::label_parts(state, id, (e.form, &e.title), &before, &ops)?;
            let mut files = labels::beside(target, &e.title, labels)?;
            // The coverage the strokes painted goes beside the copy too, named after it.
            let label_files = files.len();
            files.extend(cover::beside(target, &e.title, painted)?);
            // And the map's own water layout, under its own name: the copy names it.
            let cover_files = files.len();
            if let Some(part) = &watered {
                files.push(water::beside(target, part)?);
            }
            for (path, _) in &files {
                super::import::refuse_key(path).map_err(|_| {
                    refuse("A place holding key material was chosen: nothing was written.")
                })?;
                crate::project::refuse_export_into(state, path, "The file")?;
            }
            let mut left =
                left::Running::start(&work, (&e.title, base), &ops, Some(target), &e.bytes)?;
            // The label and coverage files first, each written as the map is (read again, its `.orig` and `.bak`
            // kept): one that is not saved takes back those before it, and the map after them is never touched.
            let mut put: Vec<(&Path, Kept)> = Vec::new();
            for (k, (path, bytes)) in files.iter().enumerate() {
                // The layout is read again as one, before it takes its place and in it.
                let check = |back: &[u8]| match k < cover_files {
                    true => Ok(()),
                    false => water::reads(back),
                };
                match write_kept(path, bytes, check) {
                    Ok(kept) => put.push((path, kept)),
                    Err(no) => {
                        let what = match k {
                            k if k < label_files => "label file",
                            k if k < cover_files => "coverage texture",
                            _ => "water layout",
                        };
                        let why =
                            format!("its {what} {} was not written ({})", path.display(), no.why);
                        let why = (why, no.as_it_was);
                        return Err(not_saved((&e.title, target), why, put, &mut left));
                    }
                }
            }
            // Checked before it takes the place of a file that may be there, and again in that place: a refused one
            // changes nothing.
            let kept = match write_kept(target, &e.bytes, |back| reads(e.form, back)) {
                Ok(kept) => kept,
                Err(no) => {
                    let why = (no.why.to_string(), no.as_it_was);
                    return Err(not_saved((&e.title, target), why, put, &mut left));
                }
            };
            let unkept = format!("{}{water_left}", left.end());
            let shown = |files: &[(PathBuf, Vec<u8>)]| {
                (files.iter().map(|(p, _)| p.display().to_string()))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let (also, covered) = (
                shown(&files[..label_files]),
                shown(&files[label_files..cover_files]),
            );
            let mut with = if also.is_empty() {
                String::new()
            } else {
                format!(", with its label files re-pointed to the named boxes' new rows: {also}")
            };
            if !covered.is_empty() {
                with +=
                    &format!(", with the coverage textures its paint changed beside it: {covered}");
            }
            if let (Some(part), Some((path, _))) = (&watered, files.get(cover_files)) {
                with += &format!(
                    ", with {} beside it as {} (read again as a water layout; the game reads it from {}, and the \
                     client's own layouts were not touched)",
                    part.words,
                    path.display(),
                    water::FOLDER
                );
            }
            let opened = match kept.same {
                true => "The file held exactly these bytes already, so it was not written again.",
                false => {
                    "Before it took its place the new file was opened again: it holds the saved bytes, and reads \
                     as the file it is. In its place it was opened once more, and passed again."
                }
            };
            let backups = match (&kept.orig, &kept.bak) {
                (Some((orig, made)), Some(bak)) => kept_words(orig, *made, bak),
                _ => String::new(),
            };
            let tries = match kept.tries {
                0 | 1 => String::new(),
                n => {
                    format!(" Another program held the file: it took {n} tries to put it in place.")
                }
            };
            Ok(message(format!(
                "{} is saved as {}{with}. {opened}{backups}{tries}{unkept}",
                e.title,
                target.display()
            )))
        }
        None => {
            // Held to the end: Refresh cannot list the folder again before the part is staged, and
            // the file at `entry` in this listing is the one the tab names.
            let listed = client_seen(state, id, seen)?;
            refuse_other(Some(name), &listed.pack.display_name(entry))?;
            // The label files a named box taken out moves, in the same change.
            let before = bytes_now(state, id, entry)?;
            let labels = labels::label_parts(state, id, (e.form, &e.title), &before, &ops)?;
            let also = (labels.iter().map(|(n, _)| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            let mut left = left::Running::start(&work, (&e.title, base), &ops, None, &e.bytes)?;
            // The list replaces no file, so what the map held is kept in the client's work folder: the client's own
            // file the first time, and the map as it was read before this save.
            let own = listed.pack.read_entry(entry)?;
            let backups = keep_backups(&left::backup_of(&work, &e.title), &own, &before)?;
            let form = e.form;
            let after = sha256(&e.bytes);
            let map_changed = after != e.was;
            let mut parts = vec![Part {
                entry,
                was: e.was,
                bytes: e.bytes,
            }];
            parts.extend(labels.into_iter().map(|(_, p)| p));
            let covered: Vec<usize> = painted.iter().map(|(_, p)| p.entry).collect();
            let covered_names = (painted.iter().map(|(n, _)| n.as_str()))
                .collect::<Vec<_>>()
                .join(", ");
            parts.extend(painted.into_iter().map(|(_, p)| p));
            // The map's own water layout in the same change: a new file of the client, or its own written again.
            let water_words = watered.as_ref().map(|w| w.words.clone());
            let (mut added, mut water_at) = (Vec::new(), None);
            match watered.map(|w| w.write) {
                Some(water::Write::New(part)) => added.push(part),
                Some(water::Write::Again(part)) => {
                    water_at = Some(part.entry);
                    parts.push(part);
                }
                None => {}
            }
            let reads_back = |at: usize, back: &[u8]| match at == entry {
                true => reads(form, back),
                // A coverage texture read again must still be one, and a water layout a water layout.
                false if covered.contains(&at) => {
                    studio_formats::legacy::coverage::read(back).map(|_| ())
                }
                false if water_at == Some(at) => water::reads(back),
                false => Ok(()),
            };
            // Staged, each copy is read again before the list names it and once more through the list; one that
            // does not pass leaves the list as it was.
            let staged = stage_files_swap(state, id, parts, added, Some(&reads_back));
            let (changes, swap) = match staged {
                Ok(Some(staged)) => staged,
                // Nothing was staged: the backups made for this save go again. They stay, with the save's edits on
                // the disk, when the list does not give the map as it was (it could not be written back).
                none => {
                    let as_it_was = bytes_now(state, id, entry).is_ok_and(|now| now == before);
                    let back = match as_it_was {
                        true => backups.take_back().map_or_else(String::new, |left| {
                            format!(
                                " A backup made for this save could not be taken back ({left})."
                            )
                        }),
                        false => {
                            left.keep();
                            format!(
                                " The change list does not give the map as it was: what it held before this save \
                                 is kept as {}, and the edits stay kept on the disk too.",
                                backups.bak.display()
                            )
                        }
                    };
                    return match none {
                        Err(mut why) => {
                            why.message += " The edits are still here.";
                            why.message += &back;
                            Err(why)
                        }
                        _ => Ok(message(format!(
                            "{} is as it was: nothing to save.{back}",
                            e.title
                        ))),
                    };
                }
            };
            drop(listed);
            // What the save did to the list is kept, so the tab's Undo can step back over it; not kept, the save's
            // words end with why.
            let kept = steps::keep(state, id, entry, (base, after), swap);
            let (step, no_step) = match kept {
                Ok(step) => (Some(step), String::new()),
                Err(why) => (None, why),
            };
            let unkept = format!("{}{water_left}{no_step}", left.end());
            let mut with = if also.is_empty() {
                String::new()
            } else {
                format!(" with its label files {also}, re-pointed to the named boxes' new rows,")
            };
            let painted_words =
                format!("{covered_names}: only the alpha of the blocks painted, on each level");
            if !map_changed {
                // The map's own water layout alone, written again in its place: the map names it already, so the
                // map file was staged as nothing, and is not said to be saved.
                if let (true, Some(words)) = (covered_names.is_empty(), &water_words) {
                    return Ok(MapSaved {
                        message: format!(
                            "Of {}, {words} is saved in the change list: save the client to write it into \
                             data.saf. The map file itself is as it was. The layout's staged copy was opened again \
                             before the list named it, and once more through the list: it holds the saved bytes, \
                             and reads as a water layout.{unkept}",
                            e.title
                        ),
                        changes: Some(changes),
                        step,
                    });
                }
                let watered = water_words.as_ref().map_or_else(String::new, |words| {
                    format!(" So is {words}, read again through the list as a water layout.")
                });
                // The paint alone: the map file was staged as nothing, and is not said to be saved.
                return Ok(MapSaved {
                    message: format!(
                        "The coverage textures the paint on {} changed ({painted_words}) are saved in the change \
                         list: save the client to write them into data.saf. The map file itself is as it was. Each \
                         staged copy was opened again before the list named it, and once more through the list: it \
                         holds the saved bytes, and reads as a coverage texture.{watered}{unkept}",
                        e.title
                    ),
                    changes: Some(changes),
                    step,
                });
            }
            if !covered_names.is_empty() {
                with +=
                    &format!(" with the coverage textures its paint changed ({painted_words}),");
            }
            if let Some(words) = &water_words {
                with += &format!(
                    " with {words}, read again through the list as a water layout and staged with the map as one \
                     change,"
                );
            }
            Ok(MapSaved {
                message: format!(
                    "{}{with} is saved in the change list: save the client to write it into data.saf. Its staged \
                     copy was opened again before the list named it, and once more through the list: it holds the \
                     saved bytes, and reads as the file it is.{}{unkept}",
                    e.title,
                    kept_words(&backups.orig, backups.made, &backups.bak)
                ),
                changes: Some(changes),
                step,
            })
        }
    }
}

/// [`legacy_map_heights_out`] on the app state: the field's heights with the edits, written to `target` as `.raw` or
/// `.bmp` by its extension.
pub(crate) fn heights_out(
    state: &AppState,
    id: u64,
    place: (usize, Option<&str>),
    base: &str,
    mut ops: Vec<Op>,
    target: &Path,
) -> CommandResult<String> {
    let e = edit(state, id, place, Some(base), &mut ops, false)?;
    let Form::World { episode8 } = e.form else {
        return Err(refuse("Only a field has heights"));
    };
    let (side, h) = heights(episode8, &e.bytes).map_err(bad)?;
    let ext = target
        .extension()
        .map(|x| x.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let bytes = match ext.as_str() {
        "raw" => raw_of(&h),
        "bmp" => bmp_of(side, &h).map_err(bad)?,
        _ => return Err(refuse("Heights go out as a .raw or a .bmp")),
    };
    super::import::refuse_key(target)
        .map_err(|_| refuse("A place holding key material was chosen: nothing was written."))?;
    crate::project::refuse_export_into(state, target, "The file")?;
    write_atomically(target, &bytes)?;
    Ok(format!(
        "The heights of {} ({side} by {side}) are saved as {}.",
        e.title,
        target.display()
    ))
}

/// The world file `entry` of the open client `archive_id` with the tab's edits `ops`, and the rows of list `list`.
#[tauri::command]
pub async fn legacy_map_edit(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: Option<String>,
    base: Option<String>,
    ops: Vec<Op>,
    list: Option<String>,
) -> CommandResult<EditView> {
    crate::state::on_state(&app, move |state| {
        edit_view_of(
            state,
            archive_id,
            (entry, name.as_deref()),
            base.as_deref(),
            ops,
            list.as_deref(),
        )
    })
    .await
}

/// Refused when a file is at `target` already: a copy made into a folder the user chose (no file dialog asked about
/// the name) never takes the place of a file.
pub(crate) fn refuse_taken(target: &Path) -> CommandResult<()> {
    match target.try_exists() {
        Ok(false) => Ok(()),
        Ok(true) => Err(refuse(format!(
            "{} is there already: nothing was written. Choose another folder.",
            target.display()
        ))),
        Err(e) => Err(refuse(format!(
            "{} could not be looked for ({e}): nothing was written.",
            target.display()
        ))),
    }
}

/// [`legacy_map_target_free`] on the app state: `target`, and every label file a save of the edits `ops` would write
/// beside it, checked with [`refuse_taken`].
pub(crate) fn target_free(
    state: &AppState,
    id: u64,
    (entry, name): (usize, &str),
    base: &str,
    mut ops: Vec<Op>,
    target: &Path,
) -> CommandResult<()> {
    // Every refusal the save itself would make before it writes (`save_of`), so that none of them comes after the
    // other file of the copy is written.
    let allowed = |path: &Path| {
        super::import::refuse_key(path)
            .map_err(|_| refuse("A place holding key material was chosen: nothing was written."))?;
        crate::project::refuse_export_into(state, path, "The file")?;
        refuse_taken(path)
    };
    allowed(target)?;
    let e = edit(state, id, (entry, Some(name)), Some(base), &mut ops, false)?;
    reads(e.form, &e.bytes).map_err(|why| {
        refuse(format!(
            "{} with these edits does not read as the file it is ({why}). Nothing was written, and the edits are \
             still here.",
            e.title
        ))
    })?;
    let before = bytes_now(state, id, entry)?;
    let labels = labels::label_parts(state, id, (e.form, &e.title), &before, &ops)?;
    let files = labels::beside(target, &e.title, labels)?;
    files.iter().try_for_each(|(path, _)| allowed(path))
}

/// Asked before a map is saved as new files into a folder the user chose: refused when the world file `target`, or a
/// label file its save would write beside it, is there already, so nothing is written.
#[tauri::command]
pub async fn legacy_map_target_free(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: String,
    base: String,
    ops: Vec<Op>,
    target: PathBuf,
) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| {
        target_free(state, archive_id, (entry, &name), &base, ops, &target)
    })
    .await
}

/// Saves the world file `entry` with the edits `ops`: to the client's change list, or as the new file `target`.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // a Tauri command's arguments are the page's call
pub async fn legacy_map_save(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: String,
    seen: String,
    base: String,
    ops: Vec<Op>,
    target: Option<PathBuf>,
) -> CommandResult<MapSaved> {
    crate::state::on_state(&app, move |state| {
        save_of(
            state,
            archive_id,
            (entry, &name),
            &seen,
            &base,
            ops,
            target.as_deref(),
        )
    })
    .await
}

/// Steps back over save `step` of the map `entry`: its client's change list holds again what it held before that save
/// ([`steps::back`]), and the tab takes that save's edits as its own again.
#[tauri::command]
pub async fn legacy_map_step_back(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: Option<String>,
    step: u64,
) -> CommandResult<steps::MapBack> {
    crate::state::on_state(&app, move |state| {
        steps::back(state, archive_id, (entry, name.as_deref()), step)
    })
    .await
}

/// What the history holds of saves Undo can step back over; `steps`: a tab's own, to count those still kept.
#[tauri::command]
pub async fn legacy_map_history_held(
    app: AppHandle,
    steps: Vec<u64>,
) -> CommandResult<steps::Held> {
    crate::state::on_state(&app, move |state| Ok(steps::held(state, &steps))).await
}

/// Writes the heights of field `entry`, with the edits `ops`, to `target` (`.raw` or `.bmp`).
#[tauri::command]
pub async fn legacy_map_heights_out(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: String,
    base: String,
    ops: Vec<Op>,
    target: PathBuf,
) -> CommandResult<String> {
    crate::state::on_state(&app, move |state| {
        heights_out(state, archive_id, (entry, Some(&name)), &base, ops, &target)
    })
    .await
}

#[cfg(test)]
#[path = "map_edit_env_tests.rs"]
mod env_tests;
#[cfg(test)]
#[path = "map_edit_save_tests.rs"]
mod save_tests;
