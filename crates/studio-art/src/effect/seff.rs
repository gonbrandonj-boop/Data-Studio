//! A `.Seff` weapon, event or weather emitter table, decoded into a [`SeffFile`] and summarised with the runtime
//! meanings the game gives each field.

use super::Warning;
use super::lookup::{EntryLookup, effect_texture_lookup};
use crate::file_name::encode_ansi;

/// `SeffSlotCount`.
pub const SEFF_SLOT_COUNT: u32 = 1000;
/// `SeffGroupCapacity`.
pub const SEFF_GROUP_CAPACITY: usize = 10;

/// `SeffEffect`: one emitter.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffEffect {
    pub particle_count: u32,
    pub velocity: f32,
    pub blend_mode: u32,
    pub emit_mode: u32,
    /// Milliseconds.
    pub lifetime: u32,
    pub alpha: f32,
    /// UTF-16 units, the whole stored vector (embedded NULs are kept).
    pub texture: Vec<u16>,
    pub color: [u8; 3],
    pub origin: [f32; 3],
    pub spread: f32,
    pub size: f32,
    pub local: u8,
    pub rotation_speed: f32,
    pub stretch: f32,
    pub lift: f32,
    pub trailing: u32,
}

/// A filled slot, with the slot it sits in.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffGroup {
    pub slot: u32,
    pub id: i32,
    pub emitters: Vec<SeffEffect>,
}

/// `SeffFile`, groups in file order.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffFile {
    pub format: u32,
    pub timestamp: [i16; 6],
    pub record_count: i32,
    pub groups: Vec<SeffGroup>,
}

// ---------------------------------------------------------------------------------------------------------------
// Summary
// ---------------------------------------------------------------------------------------------------------------

/// A Seff table summarised for the inspector.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffSummary {
    pub line: String,
    /// Versions the per-emitter tail of the legacy file: stretch is read when `format > 2`, lift when `> 3`,
    /// trailing when `> 5`. The file stores all three whatever the format.
    pub format: u32,
    /// Six "date words"; their order is not stated in the client.
    pub timestamp: [i16; 6],
    pub record_count: i32,
    /// Groups by slot.
    pub groups: Vec<SeffGroupSummary>,
    /// The distinct texture names, with the lookup the game makes for each.
    pub textures: Vec<SeffTextureRef>,
    pub warnings: Vec<Warning>,
    pub warning_count: usize,
}

/// A slot's group.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffGroupSummary {
    pub slot: u32,
    pub id: i32,
    /// When the table is `Effect\Weapon.Seff`: the weapon category and enchant level whose slot this is
    /// (slot = category * 6 + min(enchant, 10) - 10 for enchant
    /// >= 5, category < 16, slot >= 1). Which table a Seff is cannot be told from its contents.
    pub weapon_enchant: Option<WeaponEnchant>,
    pub emitters: Vec<SeffEmitterSummary>,
}

/// The weapon category and enchant level of a Weapon.Seff slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponEnchant {
    pub category: u8,
    /// 5..9, or 10 meaning 10 and above.
    pub enchant: u8,
    pub enchant_or_above: bool,
}

/// One emitter: the stored fields and their runtime meaning.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffEmitterSummary {
    pub index: usize,
    pub line: String,
    /// `cube`, `sphereOffset`, `boxXWide`, `boxYWide`, `boxZWide`, `single`, `circleX`, `circleY`, `circleZ`,
    /// `boxXZWide`, or `none` above 9.
    pub emit_mode: &'static str,
    /// The render-state set, `None` above 3 (nothing drawn).
    pub blend: Option<SeffBlend>,
    /// The stored UTF-16 name as text, for display (unpaired surrogates shown as U+FFFD). The lookup converts it to
    /// the code page first (see [`seff_texture_lookup`]).
    pub texture: String,
    pub texture_embedded_nul: bool,
    pub color_hex: String,
    pub emitter: SeffEffect,
    pub warnings: Vec<Warning>,
}

/// `SeffBlend`: 0075AF2C indices (SRCALPHA = 4, ONE = 1, INVSRCALPHA = 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffBlend {
    pub mode: u32,
    pub source: &'static str,
    pub destination: &'static str,
    /// Tinted by the emitter colour and alpha (texture factor).
    pub tinted: bool,
    /// Alpha test >= 0x50.
    pub alpha_test: bool,
}

/// A distinct Seff texture name.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeffTextureRef {
    pub name: String,
    /// The `Effect\DDS\<name>` lookup, or `None` when the name has no Windows-1252 form (see [`seff_texture_lookup`]:
    /// the client's best-fit conversion is not ported, so such a name is left unresolved as unknown).
    pub lookup: Option<EntryLookup>,
    /// (slot, emitter) pairs using it.
    pub users: Vec<[usize; 2]>,
}

/// `SeffBlendState`.
pub fn seff_blend(mode: u32) -> Option<SeffBlend> {
    let (source, destination, tinted, alpha_test) = match mode {
        0 => ("SRCALPHA", "ONE", true, false),
        1 => ("SRCALPHA", "INVSRCALPHA", true, false),
        2 => ("SRCALPHA", "INVSRCALPHA", false, true),
        3 => ("SRCALPHA", "ONE", false, true),
        _ => return None,
    };
    Some(SeffBlend {
        mode,
        source,
        destination,
        tinted,
        alpha_test,
    })
}

fn emit_mode_name(mode: u32) -> &'static str {
    match mode {
        0 => "cube",
        1 => "sphereOffset",
        2 => "boxXWide",
        3 => "boxYWide",
        4 => "boxZWide",
        5 => "single",
        6 => "circleX",
        7 => "circleY",
        8 => "circleZ",
        9 => "boxXZWide",
        _ => "none",
    }
}

/// The inverse of `WeaponEnchantEffectSlot`.
pub fn weapon_enchant(slot: u32) -> Option<WeaponEnchant> {
    // slot = 6c + e - 10 with e = min(enchant, 10) in 5..=10 and c < 16: c = ceil(slot / 6), e = slot + 10 - 6c.
    // The largest slot the formula gives is 6 * 15 + 10 - 10 = 90 (and the arithmetic below stays in range).
    if !(1..=90).contains(&slot) {
        return None;
    }
    let category = slot.div_ceil(6);
    let enchant = slot + 10 - 6 * category;
    (category < 16 && (5..=10).contains(&enchant)).then_some(WeaponEnchant {
        category: category as u8,
        enchant: enchant as u8,
        enchant_or_above: enchant == 10,
    })
}

fn emitter_summary(index: usize, e: &SeffEffect) -> SeffEmitterSummary {
    let mut w = Vec::new();
    let count = e.particle_count as i32;
    if count < 1 {
        w.push(Warning {
            code: "emitsNothing",
            message: format!(
                "particle count {} (as the client's signed count): nothing is emitted",
                e.particle_count
            ),
        });
    } else if count > 1000 && e.emit_mode != 5 {
        w.push(Warning {
            code: "emitLoopNeverEnds",
            message: format!(
                "particle count {count} gives the interval 1000/count = 0 ms: the emit loop never subtracts and does not end"
            ),
        });
    }
    if e.emit_mode > 9 {
        w.push(Warning {
            code: "emitModeUnknown",
            message: format!("emit mode {}: nothing is emitted", e.emit_mode),
        });
    }
    let blend = seff_blend(e.blend_mode);
    if blend.is_none() {
        w.push(Warning {
            code: "blendNotDrawn",
            message: format!(
                "blend mode {}: the original keeps the previous draw's states; nothing is drawn",
                e.blend_mode
            ),
        });
    }
    let texture = String::from_utf16_lossy(&e.texture);
    let texture_embedded_nul = e.texture.contains(&0);
    if e.texture.is_empty() {
        w.push(Warning {
            code: "noTexture",
            message: "empty texture name: the emitter draws nothing".to_owned(),
        });
    } else if texture_embedded_nul {
        w.push(Warning {
            code: "textureEmbeddedNul",
            message:
                "the texture name holds a NUL: the file keeps it, and no asset name may contain one"
                    .to_owned(),
        });
    }
    let color_hex = format!("#{:02X}{:02X}{:02X}", e.color[0], e.color[1], e.color[2]);
    let mut line = format!(
        "{} {}/s life {} ms half-size {} blend {} color {color_hex} alpha {} tex '{texture}' {} spread {}",
        emit_mode_name(e.emit_mode),
        e.particle_count,
        e.lifetime,
        e.size,
        blend.map_or_else(
            || format!("{} (not drawn)", e.blend_mode),
            |b| format!("{} {}/{}", b.mode, b.source, b.destination)
        ),
        e.alpha,
        if e.local != 0 { "local" } else { "world" },
        e.spread
    );
    if (6..=8).contains(&e.emit_mode) {
        line.push_str(&format!(" rot {} rad/s", e.rotation_speed));
    }
    if e.stretch != 0.0 {
        line.push_str(&format!(" stretch {}", e.stretch));
    }
    if e.lift != 0.0 {
        line.push_str(&format!(" lift {}", e.lift));
    }
    SeffEmitterSummary {
        index,
        line,
        emit_mode: emit_mode_name(e.emit_mode),
        blend,
        texture,
        texture_embedded_nul,
        color_hex,
        emitter: e.clone(),
        warnings: w,
    }
}

/// The `Effect\DDS\<name>` lookup of a Seff texture: the UTF-16 name converted to the code page
/// (the crate's Windows-1252 assumption, `resource_id.rs`).
///
/// `None` when the name is empty or has a character with no Windows-1252 byte (or an unpaired surrogate). For such a
/// character the client's `WideCharToMultiByte(CP_ACP, 0, ...)` substitutes a best-fit character or `?` (which no
/// entry name may hold); the best-fit table is not ported, so the answer is unknown rather than guessed. An embedded
/// NUL is kept (the conversion takes the whole name) and makes the lookup refused, as `ValidateAssetName` refuses it.
pub fn seff_texture_lookup(units: &[u16]) -> Option<EntryLookup> {
    if units.is_empty() {
        return None;
    }
    let text = String::from_utf16(units).ok()?;
    encode_ansi(&text).map(|bytes| effect_texture_lookup(&bytes))
}

/// The summary of a decoded Seff table.
pub fn summarize(file: &SeffFile) -> SeffSummary {
    let mut sorted: Vec<&SeffGroup> = file.groups.iter().collect();
    sorted.sort_by_key(|g| g.slot);
    let groups: Vec<SeffGroupSummary> = sorted
        .iter()
        .map(|g| SeffGroupSummary {
            slot: g.slot,
            id: g.id,
            weapon_enchant: weapon_enchant(g.slot),
            emitters: g
                .emitters
                .iter()
                .enumerate()
                .map(|(i, e)| emitter_summary(i, e))
                .collect(),
        })
        .collect();
    // Distinct by the stored units (two names that only display alike stay apart).
    let mut textures: Vec<SeffTextureRef> = Vec::new();
    let mut keys: Vec<&[u16]> = Vec::new();
    for g in &sorted {
        for (i, e) in g.emitters.iter().enumerate() {
            if e.texture.is_empty() {
                continue;
            }
            let user = [g.slot as usize, i];
            match keys.iter().position(|k| *k == e.texture.as_slice()) {
                Some(at) => textures[at].users.push(user),
                None => {
                    keys.push(&e.texture);
                    textures.push(SeffTextureRef {
                        lookup: seff_texture_lookup(&e.texture),
                        name: String::from_utf16_lossy(&e.texture),
                        users: vec![user],
                    });
                }
            }
        }
    }
    let mut warnings = Vec::new();
    if usize::try_from(file.record_count).ok() != Some(file.groups.len()) {
        warnings.push(Warning {
            code: "recordCountMismatch",
            message: format!(
                "record count {} but {} groups are stored (not checked by the table reader)",
                file.record_count,
                file.groups.len()
            ),
        });
    }
    let emitters: usize = groups.iter().map(|g| g.emitters.len()).sum();
    let warning_count = warnings.len()
        + groups
            .iter()
            .flat_map(|g| &g.emitters)
            .map(|e| e.warnings.len())
            .sum::<usize>();
    SeffSummary {
        line: format!(
            "Seff format {}: {} groups, {emitters} emitters, {} textures",
            file.format,
            file.groups.len(),
            textures.len()
        ),
        format: file.format,
        timestamp: file.timestamp,
        record_count: file.record_count,
        groups,
        textures,
        warnings,
        warning_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weapon_slots_invert_the_clients_formula() {
        for category in 0u8..16 {
            for enchant in 5u8..=12 {
                let slot = i32::from(category) * 6 + i32::from(enchant.min(10)) - 10;
                let Ok(slot) = u32::try_from(slot) else {
                    continue;
                };
                if slot < 1 {
                    assert_eq!(weapon_enchant(slot), None);
                    continue;
                }
                let w = weapon_enchant(slot);
                assert_eq!(
                    w.map(|w| (w.category, w.enchant)),
                    Some((category, enchant.min(10)))
                );
            }
        }
        assert_eq!(weapon_enchant(0), None);
        assert_eq!(
            weapon_enchant(90).map(|w| (w.category, w.enchant)),
            Some((15, 10))
        );
        assert_eq!(weapon_enchant(91), None);
        // No overflow on any u32 (the function is public).
        for slot in [u32::MAX, u32::MAX - 5, u32::MAX - 10, 1 << 31] {
            assert_eq!(weapon_enchant(slot), None);
        }
    }

    #[test]
    fn blend_sets_and_runtime_warnings() {
        assert_eq!(
            seff_blend(2).map(|b| (b.destination, b.alpha_test)),
            Some(("INVSRCALPHA", true))
        );
        assert_eq!(seff_blend(4), None);
        let e = SeffEffect {
            particle_count: 1001,
            velocity: 1.0,
            blend_mode: 7,
            emit_mode: 12,
            lifetime: 100,
            alpha: 1.0,
            texture: vec![b'a' as u16, 0],
            color: [255, 0, 16],
            origin: [0.0; 3],
            spread: 1.0,
            size: 1.0,
            local: 0,
            rotation_speed: 0.0,
            stretch: 0.0,
            lift: 0.0,
            trailing: 0,
        };
        let s = emitter_summary(0, &e);
        let codes: Vec<_> = s.warnings.iter().map(|w| w.code).collect();
        assert_eq!(
            codes,
            [
                "emitLoopNeverEnds",
                "emitModeUnknown",
                "blendNotDrawn",
                "textureEmbeddedNul"
            ]
        );
        assert_eq!(s.color_hex, "#FF0010");
        let lookup = seff_texture_lookup(&[
            b'f' as u16,
            b'.' as u16,
            b'd' as u16,
            b'd' as u16,
            b's' as u16,
        ]);
        assert_eq!(
            lookup.map(|l| l.path),
            Some("Effect\\DDS\\f.dds".to_owned())
        );
        assert!(
            seff_texture_lookup(&[0x65E5]).is_none(),
            "no Windows-1252 form"
        );
    }
}
