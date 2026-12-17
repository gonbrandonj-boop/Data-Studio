//! A wave's format in words, for the Inspector, read as [`super::inspect`] walks the chunks.

use super::{FORMAT_ADPCM, FORMAT_PCM, tag_name};

/// The first `fmt ` chunk's encoding, bits, rate and channels in words, found as [`super::inspect`] walks the chunks,
/// whatever the encoding (the Inspector names an old client's IMA ADPCM sound too); `None` when `bytes` hold no RIFF
/// header or no whole format chunk.
pub fn format_words(bytes: &[u8]) -> Option<String> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if !bytes.starts_with(b"RIFF") {
        return None;
    }
    let mut offset = 12usize;
    while bytes.len().saturating_sub(offset) >= 8 {
        let (begin, count) = (offset + 8, u32_at(offset + 4)? as usize);
        if &bytes[offset..offset + 4] == b"fmt " && count >= 16 {
            let (tag, channels, bits) = (u16_at(begin)?, u16_at(begin + 2)?, u16_at(begin + 14)?);
            let encoding = match tag {
                FORMAT_PCM => format!("PCM {bits}-bit"),
                FORMAT_ADPCM => format!("MS-ADPCM {bits}-bit"),
                0x11 => format!("IMA ADPCM {bits}-bit"),
                _ => format!("format tag {tag} ({})", tag_name(tag)),
            };
            let channels = match channels {
                1 => "mono".to_owned(),
                2 => "stereo".to_owned(),
                n => format!("{n} channels"),
            };
            // The game plays only PCM and MS-ADPCM (`inspect`), as the sound viewer does.
            let played = match tag {
                FORMAT_PCM | FORMAT_ADPCM => "",
                _ => " · the game does not play it",
            };
            return Some(format!(
                "WAV {encoding} · {} Hz · {channels}{played}",
                u32_at(begin + 4)?
            ));
        }
        offset = begin.checked_add(count)?;
        if count & 1 != 0 && offset < bytes.len() {
            offset += 1;
        }
    }
    None
}
