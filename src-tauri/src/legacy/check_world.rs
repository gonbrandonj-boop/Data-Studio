//! What a map, a zone file or an environment file names or holds that the game cannot load or has no room for (the
//! comparison with the official Episode 8 game, ps0032), in plain words: for Check client, and for a map's Edit view
//! when a model is renamed.

use std::collections::HashSet;

use studio_formats::archive::assets::{AssetIndex, Category};
use studio_formats::file_name::{decode_ansi, encode_ansi};
use studio_formats::legacy::world::{self, BROKEN_SPAWNS, read_wld};
use studio_formats::legacy::world_write::{self as ww, Form, ZONE_TEXT};
use studio_formats::world::scene::{WorldKind, WorldModel};

use super::check::Flag;
use crate::commands::legacy_map_draw::details_missing;
use crate::commands::legacy_models::ids_of;
use crate::state::OpenArchive;

/// A sound zone's record has room for this many sounds (ps0032 0x666640: a 44-byte record).
const ZONE_SOUNDS: usize = 4;
/// An environment file's sky text is read into this many bytes of the stack (ps0032 0x6604A5).
const SKY_TEXT: usize = 260;
/// Missing files said by name; the rest are counted.
const SAID: usize = 5;

/// The file `name` of the client's folder `folder`, as its path there.
pub(super) fn model_path(folder: &str, name: &[u8]) -> String {
    format!("{folder}\\{}", decode_ansi(name).replace('/', "\\"))
}

/// What the game cannot load or hold in the file `path` of the client, `bytes`; `None` when nothing, or when the file
/// does not read at all (its reader says why). `ids`: those of all the client's files, as a map asks for many.
pub(super) fn problem(
    archive: &OpenArchive,
    path: &str,
    bytes: &[u8],
    (episode8, ids): (bool, &HashSet<u64>),
) -> Option<(Flag, String)> {
    let words = match world::kind_by(path, bytes)? {
        WorldKind::World => map(archive, bytes, episode8, ids),
        WorldKind::TacticsZones => zones(bytes),
        WorldKind::EnvironmentPhases => sky(path, bytes, episode8),
        _ => None,
    }?;
    Some((Flag::World, words))
}

/// The detail textures the terrain of the map `bytes` names that the client's terrain detail folder does not have, in
/// words; `None` when it lacks none, or when `bytes` do not read as a map (its reader says why). `assets`: the
/// client's files by category, as a file of the same name in another folder is not a terrain texture.
pub(super) fn terrain(
    archive: &OpenArchive,
    bytes: &[u8],
    episode8: bool,
    assets: &AssetIndex,
) -> Option<(Flag, String)> {
    // The client's own rule first, as the studio opens the map.
    let read = [episode8, !episode8]
        .into_iter()
        .find_map(|rule| read_wld(bytes, rule).ok())?;
    let has = |dds: &[u8]| assets.resolve(Category::TerrainDetail, dds).is_some();
    let missing = details_missing(archive, assets, &read.layers, has);
    if missing.is_empty() {
        return None;
    }
    let said: Vec<String> = (missing.iter().take(SAID))
        .map(|m| {
            let slots: Vec<String> = m.slots.iter().map(usize::to_string).collect();
            let slot = if slots.len() == 1 { "slot" } else { "slots" };
            let elsewhere = match m.elsewhere.as_slice() {
                [] => String::new(),
                [only] => format!("; a file of that name is at {only}"),
                [first, more @ ..] => {
                    format!(
                        "; files of that name are at {first} and {} more",
                        more.len()
                    )
                }
            };
            format!("{} ({slot} {}{elsewhere})", m.path, slots.join(", "))
        })
        .collect();
    let more = match missing.len().saturating_sub(SAID) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some((
        Flag::Terrain,
        format!(
            "Its terrain names {}{more}, which the client does not have. A terrain texture is read from {} only: one \
             of the same name in another folder is not it. The studio draws those slots without a texture; what the \
             game does with a terrain texture it does not find is not known. Add the files to that folder, or give \
             the slots a texture the client has.",
            said.join(", "),
            Category::TerrainDetail.folder()
        ),
    ))
}

fn map(_archive: &OpenArchive, bytes: &[u8], episode8: bool, ids: &HashSet<u64>) -> Option<String> {
    // The client's own rule first, as the studio opens the map.
    let Some((rule, read)) = [episode8, !episode8]
        .into_iter()
        .find_map(|rule| Some((rule, read_wld(bytes, rule).ok()?)))
    else {
        let opened = world::read("x.wld", bytes, episode8).ok()?;
        return (opened.notes.iter())
            .any(|n| n == BROKEN_SPAWNS)
            .then(|| BROKEN_SPAWNS.to_owned());
    };
    let has =
        |path: &str| encode_ansi(path).is_some_and(|p| ids_of(&p).iter().any(|i| ids.contains(i)));
    let mut seen = HashSet::new();
    let missing: Vec<String> = (ww::model_files(bytes, rule).ok()?.into_iter())
        .map(|(folder, name)| match name.is_empty() {
            true => format!("{folder}\\(an empty name)"),
            false => model_path(folder, &name),
        })
        .filter(|path| seen.insert(path.to_ascii_lowercase()) && !has(path))
        .collect();
    if !missing.is_empty() {
        let more = match missing.len().saturating_sub(SAID) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        return Some(format!(
            "The game does not load this map, because the client does not have {}{more}. Add the missing files, or \
             correct the names in the map's Edit view.",
            missing[..missing.len().min(SAID)].join(", ")
        ));
    }
    // Proven for Episode 8's game only.
    let full = episode8.then(|| {
        read.sound_zones
            .iter()
            .position(|z| z.sounds.len() > ZONE_SOUNDS)
    })??;
    Some(format!(
        "Sound zone {full} names {} sounds. The game has room for {ZONE_SOUNDS} in a zone, and can crash on this map.",
        read.sound_zones[full].sounds.len()
    ))
}

fn zones(bytes: &[u8]) -> Option<String> {
    let map = ww::map(Form::Zones, bytes).ok()?;
    let list = map.lists.first()?;
    let text = list.columns.last()?;
    let (zone, size) =
        (list.rows.iter().enumerate()).find_map(|(i, &row)| match ww::cell(bytes, row, text) {
            ww::Cell::Text(t) if t.len() > ZONE_TEXT => Some((i, t.len())),
            _ => None,
        })?;
    Some(format!(
        "The text of zone {zone} is {size} bytes. The game has room for {ZONE_TEXT}, and can crash. Make it shorter in \
         the file's Edit view."
    ))
}

fn sky(path: &str, bytes: &[u8], episode8: bool) -> Option<String> {
    let WorldModel::EnvironmentPhases(env) = world::read(path, bytes, episode8).ok()?.value else {
        return None;
    };
    let long = |r: &studio_formats::world::scene::EnvironmentPhase| {
        r.sky_names.iter().map(Vec::len).find(|&n| n > SKY_TEXT)
    };
    let (phase, size) = (env.records.iter().enumerate()).find_map(|(i, r)| Some((i, long(r)?)))?;
    Some(format!(
        "A sky name of phase {phase} is {size} bytes. The game has room for {SKY_TEXT}, and can crash on this map."
    ))
}
