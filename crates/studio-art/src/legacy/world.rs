//! World files: an old client's `.wld`, `.zon`, `.wtr`, `.mani` and `.env`, read as the game
//! client reads them into the typed values of [`crate::world::scene`], so the map inspector's
//! layers draw them. A file the client refuses is refused with the client's words. Every count is held to its limit
//! and to the bytes left before anything is made for it. Nothing here writes.
//!
//! Two places of a `.wld`'s environment differ by
//! episode and no byte tells which: after the effect rows Episodes 4 to 6 pass 12 bytes and Episode 8 three
//! lists. After the portals
//! every episode's game reads a total, then groups of a count and that many 36-byte records ([`spawn_records`]).

use super::Cursor;
use super::smod::{count, float, reader, text};
use super::world_extras;
use super::zone;
use crate::error::{FormatError, Result};
use crate::world::codec::{Object, Vec3};
use crate::world::scene::{
    AmbientSound, EffectRow, ManiRow, MusicZone, NamedBox, NpcRow, PLACEMENT_LISTS, PlacementList,
    PlacementRow, Portal, SoundZone, TerrainLayer, World, WorldKind, WorldModel, WorldObject,
    validate_asset_name,
};

const EP8: &str = "Episode 8";
const EP4_6: &str = "Episodes 4 to 6";

/// The reader a file goes to by its extension, or `None` when it is none of the five.
pub fn kind_of(path: &str) -> Option<WorldKind> {
    let name = path.rsplit(['\\', '/']).next()?;
    Some(
        match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "wld" => WorldKind::World,
            "zon" => WorldKind::TacticsZones,
            "wtr" => WorldKind::WaterLayout,
            "mani" => WorldKind::ManiMotion,
            "env" => WorldKind::EnvironmentPhases,
            _ => return None,
        },
    )
}

/// A world file as read: its value, in words how it was read, and what the reading noted.
#[derive(Debug, Clone)]
pub struct Opened {
    pub value: WorldModel,
    pub layout: String,
    /// The environment rule a `.wld` was read by: Episode 8's, or that of Episodes 4 to 6.
    pub episode8: bool,
    pub notes: Vec<String>,
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

/// Reads `bytes` by the reader `path`'s extension gives; a `.wld`'s environment by the rule of `episode8` first.
pub fn read(path: &str, bytes: &[u8], episode8: bool) -> Result<Opened> {
    let kind = kind_of(path).ok_or_else(|| {
        refuse("The studio reads only .wld, .zon, .wtr, .mani and .env files as world files")
    })?;
    let plain = |value, layout| Opened {
        value,
        layout,
        episode8,
        notes: Vec::new(),
    };
    Ok(match kind {
        WorldKind::World => return read_world(bytes, episode8),
        WorldKind::TacticsZones => {
            let (zones, version) = zone::read(bytes)?;
            let n = zones.zones.len();
            plain(
                WorldModel::TacticsZones(zones),
                format!("version {version}, {n} zones"),
            )
        }
        WorldKind::WaterLayout => {
            let water = world_extras::water(bytes)?;
            let n = water.textures.len();
            plain(WorldModel::WaterLayout(water), format!("{n} frames"))
        }
        WorldKind::ManiMotion => plain(
            WorldModel::ManiMotion(world_extras::mani(bytes)?),
            "one 108-byte motion record".into(),
        ),
        WorldKind::EnvironmentPhases => {
            let env = world_extras::env(bytes)?;
            let n = env.records.len();
            plain(
                WorldModel::EnvironmentPhases(env),
                format!("V2, {n} phases"),
            )
        }
    })
}

/// A `.wld` read by the environment rule of `episode8` first; when that refuses it and the other reads it, the other's
/// reading is shown and a note says so (the episode is used only where no byte tells).
fn read_world(bytes: &[u8], episode8: bool) -> Result<Opened> {
    let (world, rule, notes) = match read_wld(bytes, episode8) {
        Ok(world) => (world, episode8, Vec::new()),
        Err(first) => match read_wld(bytes, !episode8) {
            Ok(world) => {
                let note = if episode8 {
                    format!("{EP8} refuses this file ({first}); {EP4_6} read it, as shown")
                } else {
                    format!("{EP4_6} refuse this file ({first}); {EP8} reads it, as shown")
                };
                (world, !episode8, vec![note])
            }
            // A map an older studio broke still opens, read only, with words that say so.
            Err(_) => match read_by(bytes, false, true) {
                Ok(world) => (world, false, vec![BROKEN_SPAWNS.to_owned()]),
                Err(_) => return Err(first),
            },
        },
    };
    let shape = if world.field {
        format!("FLD field, extent {}", world.extent)
    } else {
        "DUN dungeon".to_string()
    };
    let words = if rule {
        format!("environment as {EP8} reads it")
    } else {
        format!("environment as {EP4_6} read it")
    };
    Ok(Opened {
        value: WorldModel::World(world),
        layout: format!("{shape}, {words}"),
        episode8: rule,
        notes,
    })
}

/// A `.wld` read by one environment rule only, nothing tried after it.
pub fn read_wld(bytes: &[u8], episode8: bool) -> Result<World> {
    read_by(bytes, episode8, false)
}

/// Why a map opens that no game loads ([`read_by`], `counts_as_values`).
pub const BROKEN_SPAWNS: &str = "The game cannot load this map: the counts in its spawn records do not fit the records. \
    The file can be damaged, or an older version of the studio changed \"Word 1\" of a spawn record in it. Undo such a \
    change in the change list, or bring the map in again from a backup.";

/// [`read_wld`]; with `counts_as_values`, each spawn record's group count is passed over as older studios read it.
fn read_by(bytes: &[u8], episode8: bool, counts_as_values: bool) -> Result<World> {
    // EP8 004A8A6C..004A8AB0: an "FL2" field, whose counts and names are scrambled, is read by Episode 8
    // as its plain FLD form. The studio does not unscramble it.
    if episode8 && bytes.starts_with(b"FL2\0") {
        return Err(refuse(
            "The studio does not read FL2, an Episode 8 field whose counts and names are scrambled",
        ));
    }
    let mut r = reader(bytes)?;
    let signature = r.u32()?;
    if signature != 0x004e_5544 && signature != 0x0044_4c46 {
        return Err(refuse("Scene requires an original DUN or FLD world"));
    }
    let mut world = empty_world(signature == 0x0044_4c46);
    if world.field {
        terrain(&mut r, &mut world)?;
    } else {
        world.layout = text(&mut r, 256)?;
    }
    for list in PLACEMENT_LISTS {
        let names = names(&mut r, list.folder)?;
        let n = count(&mut r, 100_000, 40)?;
        let rows = (0..n)
            .map(|_| {
                Ok(PlacementRow {
                    index: r.u32()?,
                    placement: placement(&mut r)?,
                })
            })
            .collect::<Result<_>>()?;
        world.placements.push(PlacementList { names, rows });
    }
    environment(&mut r, &mut world, episode8, counts_as_values)?;
    Ok(world)
}

fn empty_world(field: bool) -> World {
    World {
        field,
        extent: 0,
        heights: Vec::new(),
        materials: Vec::new(),
        layers: Vec::new(),
        water: Vec::new(),
        layout: Vec::new(),
        placements: Vec::new(),
        mani_assets: Vec::new(),
        mani_rows: Vec::new(),
        effect_file: Vec::new(),
        effects: Vec::new(),
        objects: Vec::new(),
        skipped_objects: Vec::new(),
        music_assets: Vec::new(),
        music_zones: Vec::new(),
        sound_assets: Vec::new(),
        sound_zones: Vec::new(),
        sounds: Vec::new(),
        portals: Vec::new(),
        named_boxes: Vec::new(),
        npcs: Vec::new(),
        sky_clouds: vec![Vec::new(); 3],
        colors: vec![Vec3::default(); 3],
        fog_start: 0.0,
        fog_end: 0.0,
    }
}

/// `Reader::Vector` as a placement vector.
fn vector(r: &mut Cursor<'_>) -> Result<Vec3> {
    let [x, y, z] = super::smod::vector(r)?;
    Ok(Vec3 { x, y, z })
}

/// A `WldObject`: position, forward, up.
fn placement(r: &mut Cursor<'_>) -> Result<Object> {
    Ok(Object {
        position: vector(r)?,
        forward: vector(r)?,
        up: vector(r)?,
    })
}

/// The `names` lambda, as the placement lists also read names.
fn names(r: &mut Cursor<'_>, list: &str) -> Result<Vec<Vec<u8>>> {
    let n = count(r, 10_000, 256)?;
    (0..n)
        .map(|k| text(r, 256).map_err(|e| where_in(e, list, k)))
        .collect()
}

/// After the client's words for a name it refuses, which name of which list it is, in plain words.
fn where_in(e: FormatError, list: &str, k: usize) -> FormatError {
    let words = e.to_string();
    match words.starts_with("Control character") {
        true => FormatError::invalid(format!(
            "{words}: name {} of the {list} list holds a control byte, and the client reads no such name",
            k + 1
        )),
        false => e,
    }
}

/// `ValidateAssetName` on a name that is not empty.
fn asset_name(name: &[u8]) -> Result<()> {
    if name.is_empty() {
        return Ok(());
    }
    validate_asset_name(name).map_err(refuse)
}

/// `DecodeFieldTerrain` after the signature.
fn terrain(r: &mut Cursor<'_>, world: &mut World) -> Result<()> {
    let extent = r.u32()?;
    if extent == 0 || extent > 2048 || extent % 2 != 0 {
        return Err(refuse(
            "Unsupported field terrain extent (even, 2..2048 required)",
        ));
    }
    let side = (extent / 2 + 1) as usize;
    let samples = side * side;
    // All u16 heights, then all u8 material indices.
    let block = r.take(samples * 3)?;
    let (heights, materials) = block.split_at(samples * 2);
    world.extent = extent;
    world.heights = heights
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&h| u16::from_le_bytes(h))
        .collect();
    world.materials = materials.to_vec();
    let layers = count(r, 255, 516)?;
    if layers == 0 {
        return Err(refuse("Selection terrain has no material layers"));
    }
    for _ in 0..layers {
        let texture = text(r, 256)?;
        asset_name(&texture)?;
        let tile_size = float(r)?;
        if !texture.is_empty() && tile_size <= 0.0 {
            return Err(refuse(
                "Field terrain material tiling does not match its active slot",
            ));
        }
        let associated_reference = text(r, 256)?;
        if texture.is_empty() && !associated_reference.is_empty() {
            return Err(refuse(
                "Empty field material slot has an associated reference",
            ));
        }
        asset_name(&associated_reference)?;
        world.layers.push(TerrainLayer {
            texture,
            tile_size,
            associated_reference,
        });
    }
    if world.layers.iter().all(|l| l.texture.is_empty()) {
        return Err(refuse("Field terrain has no active materials"));
    }
    world.water = text(r, 256)?;
    asset_name(&world.water)
}

/// Episode 8's words for its rules.
fn ep8_refuse(words: String) -> FormatError {
    refuse(format!("Episode 8 world data: {words}"))
}

/// Episode 8's `Cursor::Dword`.
fn ep8_dword(r: &mut Cursor<'_>) -> Result<u32> {
    if r.left() < 4 {
        return Err(ep8_refuse(format!("truncated at {}", r.at)));
    }
    r.u32()
}

/// Episode 8's `Cursor::Count` without scrambling, then the `Copy` of what it counts,
/// which the count has already held to the bytes left.
fn ep8_records(r: &mut Cursor<'_>, maximum: u32, width: usize) -> Result<usize> {
    let at = r.at;
    let value = ep8_dword(r)?;
    if value > maximum || u64::from(value) * width as u64 > r.left() as u64 {
        return Err(ep8_refuse(format!("invalid count at {at}")));
    }
    Ok(value as usize)
}

/// `SkipDynamicObjects`: model names (10,000 at most, 256 bytes each), then
/// 76-byte records, then 152-byte pairs.
fn ep8_dynamic_objects(r: &mut Cursor<'_>) -> Result<()> {
    for (maximum, width) in [(10_000, 256), (100_000, 76), (100_000, 152)] {
        let n = ep8_records(r, maximum, width)?;
        r.take(n * width)?;
    }
    Ok(())
}

/// The spawn records: a total of 36-byte records, then groups of a count and that many records until the total is
/// read; a group that is not positive reads nothing. One layout in every episode: EP4 0x51BC0C-0x51BCE3, EP5
/// 0x53909C-0x53916D, EP6 0x56AED0-0x56AF1E, Episode 8 ps0032.
fn spawn_records(r: &mut Cursor<'_>, episode8: bool) -> Result<()> {
    let total = match episode8 {
        true => ep8_records(r, 100_000, 36)?,
        false => count(r, 100_000, 36)?,
    };
    let mut read = 0usize;
    while read < total {
        let group = match episode8 {
            true => ep8_dword(r)?,
            false => r.u32()?,
        };
        if group as i32 <= 0 {
            continue;
        }
        if u64::from(group) * 36 > r.left() as u64 {
            let words = format!("invalid spawn group at {}", r.at - 4);
            return Err(match episode8 {
                true => ep8_refuse(words),
                false => refuse(format!("World data: {words}")),
            });
        }
        r.take(group as usize * 36)?;
        read += group as usize;
    }
    Ok(())
}

/// `skipRecords`.
fn skip_records(r: &mut Cursor<'_>, width: usize) -> Result<()> {
    let n = count(r, 100_000, width)?;
    r.take(n * width).map(|_| ())
}

/// `DecodeWorldEnvironment` from the MANI names.
fn environment(
    r: &mut Cursor<'_>,
    w: &mut World,
    episode8: bool,
    counts_as_values: bool,
) -> Result<()> {
    // 004240E0: MANI names, then building, animation and placement.
    w.mani_assets = names(r, "moving buildings (MANI)")?;
    for _ in 0..count(r, 100_000, 44)? {
        let (building, animation) = (r.i32()?, r.i32()?);
        let placement = placement(r)?;
        w.mani_rows.push(ManiRow {
            building,
            animation,
            placement,
        });
    }
    w.effect_file = text(r, 256)?;
    for _ in 0..count(r, 100_000, 40)? {
        let Object {
            position,
            forward,
            up,
        } = placement(r)?;
        w.effects.push(EffectRow {
            position,
            forward,
            up,
            sequence: r.i32()?,
        });
    }
    // The one place the episodes differ.
    if episode8 {
        ep8_dynamic_objects(r)?;
    } else {
        r.take(12)?;
    }
    objects(r, w)?;
    sounds(r, w)?;
    // 28-byte records passed over, then the portals.
    skip_records(r, 28)?;
    for _ in 0..count(r, 100_000, 556)? {
        let (minimum, maximum, radius) = (vector(r)?, vector(r)?, float(r)?);
        r.take(512)?;
        let destination_map = r.take(1)?[0];
        let faction = r.u16()?;
        r.take(1)?;
        w.portals.push(Portal {
            minimum,
            maximum,
            radius,
            destination_map,
            faction,
            destination: vector(r)?,
        });
    }
    match counts_as_values {
        true => skip_records(r, 40)?,
        false => spawn_records(r, episode8)?,
    }
    named_boxes(r, w)?;
    npcs(r, w)?;
    // A field's sky names come before the colours and fog, a dungeon's only when bytes follow them.
    if w.field {
        w.sky_clouds = sky_names(r)?;
    }
    w.colors = (0..3).map(|_| vector(r)).collect::<Result<_>>()?;
    w.fog_start = float(r)?;
    w.fog_end = float(r)?;
    if !w.field && r.left() > 0 {
        w.sky_clouds = sky_names(r)?;
    }
    if r.left() != 0 {
        return Err(refuse("Unsupported trailing world environment data"));
    }
    Ok(())
}

fn sky_names(r: &mut Cursor<'_>) -> Result<Vec<Vec<u8>>> {
    (0..3).map(|_| text(r, 256)).collect()
}

/// 00568E00: object models and their placements; a row whose index is outside the list is passed over (00568F43).
fn objects(r: &mut Cursor<'_>, w: &mut World) -> Result<()> {
    let models = names(r, "object")?;
    for row in 0..count(r, 100_000, 40)? {
        let model = r.i32()?;
        let placement = placement(r)?;
        match usize::try_from(model).ok().and_then(|m| models.get(m)) {
            Some(model) => w.objects.push(WorldObject {
                model: model.clone(),
                placement,
            }),
            // The row stays in the file; its place in it is kept so an edit of a shown object finds its own row.
            None => w
                .skipped_objects
                .push(u32::try_from(row).unwrap_or(u32::MAX)),
        }
    }
    Ok(())
}

/// Music zones, sound zones and ambient sounds.
fn sounds(r: &mut Cursor<'_>, w: &mut World) -> Result<()> {
    w.music_assets = names(r, "music")?;
    for _ in 0..count(r, 100_000, 36)? {
        let zone = MusicZone {
            minimum: vector(r)?,
            maximum: vector(r)?,
            angle: float(r)?,
            asset: r.u32()?,
            original_value: r.i32()?,
        };
        // Maps 71, 72, 117 and 118 use 0xFFFFFFFF for a zone without music.
        if zone.asset as usize >= w.music_assets.len() && zone.asset != u32::MAX {
            return Err(refuse("World music reference is outside its asset list"));
        }
        w.music_zones.push(zone);
    }
    w.sound_assets = names(r, "sound")?;
    for _ in 0..count(r, 100_000, 28)? {
        let (minimum, maximum) = (vector(r)?, vector(r)?);
        let sounds = (0..count(r, 100_000, 4)?)
            .map(|_| r.i32())
            .collect::<Result<_>>()?;
        w.sound_zones.push(SoundZone {
            minimum,
            maximum,
            sounds,
        });
    }
    for _ in 0..count(r, 100_000, 20)? {
        let sound = AmbientSound {
            asset: r.u32()?,
            center: vector(r)?,
            radius: float(r)?,
        };
        if sound.asset as usize >= w.sound_assets.len() {
            return Err(refuse(
                "World ambient sound reference is outside its asset list",
            ));
        }
        w.sounds.push(sound);
    }
    Ok(())
}

/// Named boxes: the name is the bytes up to the first NUL, unchecked (0057C280).
fn named_boxes(r: &mut Cursor<'_>, w: &mut World) -> Result<()> {
    for _ in 0..count(r, 100_000, 548)? {
        let (minimum, maximum, angle) = (vector(r)?, vector(r)?, float(r)?);
        // Byte by byte to the first NUL, then the rest of the 256: a short file fails where it ends.
        let mut name = Vec::new();
        for byte in 0..256 {
            let value = r.take(1)?[0];
            if value == 0 {
                r.take(255 - byte)?;
                break;
            }
            name.push(value);
        }
        r.take(256)?;
        let kind = r.u32()?;
        r.take(4)?;
        w.named_boxes.push(NamedBox {
            minimum,
            maximum,
            angle,
            name,
            kind,
        });
    }
    Ok(())
}

/// NPCs: the header counts the NPCs and their patrol points together.
fn npcs(r: &mut Cursor<'_>, w: &mut World) -> Result<()> {
    let mut remaining = count(r, 100_000, 1)?;
    while remaining > 0 {
        let (kind, id, position) = (r.u32()?, r.u32()?, vector(r)?);
        r.take(4)?;
        w.npcs.push(NpcRow { kind, id, position });
        let patrol = count(r, 100_000, 12)?;
        if patrol >= remaining {
            return Err(refuse(
                "World NPC patrol count exceeds its aggregate header",
            ));
        }
        r.take(patrol * 12)?;
        remaining -= patrol + 1;
    }
    Ok(())
}

#[cfg(test)]
mod art_real_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
