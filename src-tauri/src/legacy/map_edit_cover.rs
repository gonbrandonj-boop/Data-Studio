//! A field's coverage painted, and its ground slots changed, from the 3D view. The coverage of a slot on a tile is the
//! client's own file `world\Field\<map>\<map>_<rowZ><colX>_A<slot>.dds` (`studio_formats::legacy::coverage`): a paint
//! stroke ([`Cover`]) is kept with the map's other edits and, saved, is written into the files it touches, in the
//! same change as the map. Only a file the client has is painted: the studio makes no coverage file, so a slot
//! without one on a tile is painted by the map's slot grid alone. The light textures (`_L.dds`) are read to draw the
//! ground as the game lights it, and never written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::legacy::coverage::{self as cov, Cover, MOST_TILES, SLOTS};
use studio_formats::legacy::world_write::layers::{clear_layer, set_layer};
use tauri::AppHandle;
use tauri::ipc::Response;

use super::{Op, bad};
use crate::commands::legacy_map_draw::level_within;
use crate::commands::legacy_models::find;
use crate::error::CommandResult;
use crate::legacy::changes::refuse;
use crate::legacy::route::bytes_now;
use crate::legacy::tables::Part;
use crate::state::AppState;

/// No side of a light texture is sent larger than this: the game's is 1024, a texel a game unit.
const LIGHT_SIDE: u32 = 512;

/// A ground slot given a texture and a tile size; with no texture, the slot's texture taken out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub slot: usize,
    #[serde(default)]
    pub texture: String,
    #[serde(default)]
    pub tile: f32,
}

/// One stroke of the coverage brush: the alpha it left on each slot it touched (the slot painted, and the slots above
/// it that it cleared so the paint shows), and the samples of the map's slot grid it had to name the slot at, so the
/// client draws the slot in the patches painted (`sub_5DB590` 0x5db5d0 of an Episode 6 `Game.exe` reads the grid's
/// even samples to choose a patch's slots).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Painted {
    pub covers: Vec<Cover>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<super::ground::Paint>,
}

/// The stroke `p` applied to the field: its coverage is written at the save ([`cover_parts`]); here its strokes are
/// checked and its samples of the slot grid are set.
pub(super) fn painted(episode8: bool, bytes: &mut Vec<u8>, p: &Painted) -> CommandResult<()> {
    p.covers.iter().try_for_each(|c| c.check().map_err(bad))?;
    match &p.grid {
        Some(grid) => super::ground::paint(episode8, bytes, grid),
        None => Ok(()),
    }
}

/// The slot edit `l` applied to the field.
pub(super) fn layer(episode8: bool, bytes: &mut Vec<u8>, l: &Layer) -> CommandResult<()> {
    match l.texture.is_empty() {
        true => clear_layer(episode8, bytes, l.slot),
        false => set_layer(episode8, bytes, l.slot, &l.texture, l.tile),
    }
    .map(|_| ())
    .map_err(bad)
}

/// The coverage and light files the client has for a field: per tile (row along z, then column along x) the entry of
/// each slot's coverage and of the light texture.
pub(crate) struct Files {
    pub(crate) folder: String,
    pub(crate) map: String,
    /// Tiles a side: 0 when the client has none of these files for the field.
    pub(crate) n: u32,
    pub(crate) cover: Vec<[Option<usize>; SLOTS]>,
    pub(crate) light: Vec<Option<usize>>,
}

impl Files {
    fn name(&self, row: u32, col: u32, slot: usize) -> String {
        format!(
            "{}\\{}",
            self.folder,
            cov::file_name(&self.map, row, col, slot)
        )
    }
}

/// The files of the field whose map file the client shows as `title`.
pub(crate) fn files_of(state: &AppState, id: u64, title: &str) -> CommandResult<Files> {
    let (folder, map) =
        cov::folder_of(title).ok_or_else(|| refuse(format!("{title} is not a map file (.wld)")))?;
    let archive = state.archive(id)?;
    let at = |name: String| find(&archive.pack, format!("{folder}\\{name}").as_bytes());
    let tiles = || (0..MOST_TILES).flat_map(|r| (0..MOST_TILES).map(move |c| (r, c)));
    let found: Vec<([Option<usize>; SLOTS], Option<usize>)> = tiles()
        .map(|(row, col)| {
            let slots = std::array::from_fn(|slot| at(cov::file_name(&map, row, col, slot)));
            (slots, at(cov::light_name(&map, row, col)))
        })
        .collect();
    let has = |(slots, lit): &([Option<usize>; SLOTS], Option<usize>)| {
        lit.is_some() || slots.iter().any(Option::is_some)
    };
    let n = (tiles().zip(&found))
        .filter(|(_, tile)| has(tile))
        .map(|((row, col), _)| row.max(col) + 1)
        .max()
        .unwrap_or(0);
    let (cover, light) = (tiles().zip(found))
        .filter(|((row, col), _)| *row < n && *col < n)
        .map(|(_, tile)| tile)
        .unzip();
    Ok(Files {
        folder,
        map,
        n,
        cover,
        light,
    })
}

/// The strokes of `ops`, checked.
fn strokes(ops: &[Op]) -> CommandResult<Vec<&Cover>> {
    let all: Vec<&Cover> = (ops.iter())
        .filter_map(|op| match op {
            Op::Cover(p) => Some(&p.covers),
            _ => None,
        })
        .flatten()
        .collect();
    all.iter().try_for_each(|c| c.check().map_err(bad))?;
    Ok(all)
}

fn form_byte(form: cov::AlphaForm) -> u8 {
    match form {
        cov::AlphaForm::Explicit => 1,
        cov::AlphaForm::Interpolated => 2,
    }
}

/// [`legacy_map_coverage`] on the app state. The answer: the tiles a side (0: the client has no coverage for this
/// field) and the texels a tile side; per tile, row by row, the form of each slot's coverage (0 none, 1 four bits a
/// texel, 2 interpolated); then each coverage there is, in that order, as RGBA with the strokes of `ops` laid on its
/// alpha.
pub(crate) fn coverage(
    state: &AppState,
    id: u64,
    entry: usize,
    ops: &[Op],
) -> CommandResult<Vec<u8>> {
    let title = state.archive(id)?.pack.display_name(entry);
    let files = files_of(state, id, &title)?;
    let strokes = strokes(ops)?;
    let (mut side, mut forms, mut planes) = (0u32, Vec::new(), Vec::new());
    for (tile, slots) in files.cover.iter().enumerate() {
        let (row, col) = (tile as u32 / files.n, tile as u32 % files.n);
        for (slot, at) in slots.iter().enumerate() {
            let Some(at) = at else {
                forms.push(0);
                continue;
            };
            let name = files.name(row, col, slot);
            let (c, mut rgba) = cov::rgba(&bytes_now(state, id, *at)?)
                .map_err(|e| refuse(format!("{name} does not read as coverage: {e}")))?;
            if c.width != c.height || (side != 0 && c.width != side) {
                return Err(refuse(format!(
                    "{name} is {} by {} where the field's other coverage is {side} by {side}: the studio does not \
                     draw or paint coverage of mixed sizes.",
                    c.width, c.height
                )));
            }
            side = c.width;
            let mut plane: Vec<u8> = rgba.iter().skip(3).step_by(4).copied().collect();
            // Every stroke of this slot is laid, in the order made.
            let mut laid = false;
            for s in (strokes.iter()).filter(|s| usize::from(s.slot) == slot && s.side == side) {
                laid |= s.lay(&mut plane, (row, col));
            }
            if laid {
                for (texel, a) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&plane) {
                    texel[3] = *a;
                }
            }
            forms.push(form_byte(c.form));
            planes.push(rgba);
        }
    }
    let mut out = Vec::with_capacity(8 + forms.len() + planes.iter().map(Vec::len).sum::<usize>());
    out.extend_from_slice(&files.n.to_le_bytes());
    out.extend_from_slice(&side.to_le_bytes());
    out.extend_from_slice(&forms);
    planes.iter().for_each(|p| out.extend_from_slice(p));
    Ok(out)
}

/// [`legacy_map_lights`] on the app state. The answer: the tiles a side; per tile, row by row, the width and height of
/// its light texture as sent (0 by 0: the client has none, or it does not read) and its RGBA; then, as text, a line
/// for each that does not read.
pub(crate) fn lights(state: &AppState, id: u64, entry: usize) -> CommandResult<Vec<u8>> {
    let title = state.archive(id)?.pack.display_name(entry);
    let files = files_of(state, id, &title)?;
    let archive = state.archive(id)?;
    let mut out = files.n.to_le_bytes().to_vec();
    let mut unread = Vec::new();
    for (tile, at) in files.light.iter().enumerate() {
        let (row, col) = (tile as u32 / files.n, tile as u32 % files.n);
        let picture = at.and_then(|at| {
            level_within(state, &archive, id, at, LIGHT_SIDE)
                .map_err(|e| {
                    let name = cov::light_name(&files.map, row, col);
                    unread.push(format!("{}\\{name}: {}", files.folder, e.message));
                })
                .ok()
        });
        let (w, h, rgba) = picture.unwrap_or((0, 0, Vec::new()));
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&rgba);
    }
    out.extend_from_slice(unread.join("\n").as_bytes());
    Ok(out)
}

/// The coverage files the strokes of `ops` change, for the save of the field `title`: each file as it is now with
/// the strokes laid on it, by its name in the client. Refused, with nothing to write, when a stroke paints a slot
/// that has no coverage file on a tile it crosses, or was painted at another size than the file is.
pub(super) fn cover_parts(
    state: &AppState,
    id: u64,
    title: &str,
    ops: &[Op],
) -> CommandResult<Vec<(String, Part)>> {
    let strokes = strokes(ops)?;
    if strokes.is_empty() {
        return Ok(Vec::new());
    }
    let files = files_of(state, id, title)?;
    let mut touched: BTreeMap<(u32, u32, usize), Vec<&Cover>> = BTreeMap::new();
    for s in &strokes {
        for (row, col) in s.tiles() {
            let slot = usize::from(s.slot);
            touched.entry((row, col, slot)).or_default().push(s);
        }
    }
    let mut parts = Vec::new();
    for ((row, col, slot), strokes) in touched {
        let name = files.name(row, col, slot);
        let at = (row < files.n && col < files.n)
            .then(|| files.cover[(row * files.n + col) as usize][slot])
            .flatten()
            .ok_or_else(|| {
                refuse(format!(
                    "The client has no {name}: ground slot {} has no coverage on that tile, so its paint there \
                     cannot be written. Nothing was written, and the edits are still here.",
                    slot + 1
                ))
            })?;
        let bytes = bytes_now(state, id, at)?;
        let (c, mut plane) = cov::alpha(&bytes)
            .map_err(|e| refuse(format!("{name} does not read as coverage: {e}")))?;
        for s in strokes {
            if s.side != c.width || c.width != c.height {
                return Err(refuse(format!(
                    "{name} is {} by {}, and a stroke was painted at {} texels a tile: nothing was written.",
                    c.width, c.height, s.side
                )));
            }
            s.lay(&mut plane, (row, col));
        }
        let painted = cov::painted(&bytes, &plane).map_err(bad)?;
        if painted != bytes {
            parts.push((
                name,
                Part {
                    entry: at,
                    was: sha256(&bytes),
                    bytes: painted,
                },
            ));
        }
    }
    Ok(parts)
}

/// Where a Save as to `target` puts the coverage files `parts` of the map `title`: beside the copy, named after it
/// as the client names them after the map. Refused when a file that is there does not read as coverage.
pub(super) fn beside(
    target: &Path,
    title: &str,
    parts: Vec<(String, Part)>,
) -> CommandResult<Vec<(PathBuf, Vec<u8>)>> {
    let file = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or(p).to_owned();
    let map_len = file(title).len().saturating_sub(".wld".len());
    let copy = (target.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out = Vec::new();
    for (name, part) in parts {
        let own = file(&name);
        let Some(rest) = own.get(map_len..) else {
            return Err(refuse(format!("{name} is not a coverage file of {title}")));
        };
        let path = target.with_file_name(format!("{copy}{rest}"));
        match std::fs::read(&path) {
            Ok(there) if cov::read(&there).is_err() => {
                return Err(refuse(format!(
                    "{} is there and is not a coverage texture: the map's painted coverage would replace it. \
                     Nothing was written; save the map under another name.",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(refuse(format!(
                    "{} cannot be read ({e}): nothing was written.",
                    path.display()
                )));
            }
        }
        out.push((path, part.bytes));
    }
    Ok(out)
}

/// The coverage of field `entry` of the open client `archive_id` with the tab's edits `ops` ([`coverage`]).
#[tauri::command]
pub async fn legacy_map_coverage(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    ops: Vec<Op>,
) -> CommandResult<Response> {
    let bytes =
        crate::state::on_state(&app, move |state| coverage(state, archive_id, entry, &ops)).await?;
    Ok(Response::new(bytes))
}

/// The light textures of field `entry` of the open client `archive_id` ([`lights`]).
#[tauri::command]
pub async fn legacy_map_lights(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Response> {
    let bytes = crate::state::on_state(&app, move |state| lights(state, archive_id, entry)).await?;
    Ok(Response::new(bytes))
}

/// The most pixels a side a baked ground picture has.
const MOST_BAKED: u32 = 4096;

/// The baked ground `rgba` (`side` by `side`, row by row) as a PNG at `path`, written whole or not at all.
pub(super) fn save_baked(path: &Path, side: u32, rgba: &[u8]) -> CommandResult<usize> {
    if side == 0 || side > MOST_BAKED || rgba.len() != side as usize * side as usize * 4 {
        return Err(refuse(format!(
            "A baked ground of {side} by {side} with {} bytes is not a picture: nothing was written",
            rgba.len()
        )));
    }
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err(refuse(
            "The baked ground is saved as a .png file: nothing was written",
        ));
    }
    if !path.is_absolute() {
        return Err(refuse(
            "The baked ground is saved where the save dialog says, by its whole path: nothing was written",
        ));
    }
    crate::legacy::import::refuse_key(path)?;
    let png = studio_formats::texture::codec::encode_png(side, side, rgba).map_err(bad)?;
    crate::commands::working::write_atomic(path, &png)?;
    Ok(png.len())
}

/// The ground as the studio baked it (the request's body: `side` by `side` RGBA) saved as a PNG at the path the save
/// dialog chose. The headers carry `side` and the path as the hex of its UTF-8, as a header holds plain characters.
#[tauri::command]
pub async fn legacy_map_bake_save(request: tauri::ipc::Request<'_>) -> CommandResult<usize> {
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    let side = header("side").and_then(|v| v.parse::<u32>().ok());
    let path = (header("path").and_then(|v| hex::decode(v).ok()))
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let (Some(side), Some(path), tauri::ipc::InvokeBody::Raw(rgba)) = (side, path, request.body())
    else {
        return Err(refuse(
            "The baked ground did not arrive whole: nothing was written",
        ));
    };
    let (path, rgba) = (PathBuf::from(path), rgba.clone());
    crate::commands::project::blocking(move || save_baked(&path, side, &rgba)).await
}

#[cfg(test)]
#[path = "map_edit_cover_tests.rs"]
mod tests;
