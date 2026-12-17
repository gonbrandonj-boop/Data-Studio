//! RIFF wave payloads: the RIFF branch of the client's `DecodePcmWave`,
//! its `WaveFormat` and the MS-ADPCM decoder `DecodeAdpcmSamples`, ported check for check with the
//! client's messages.
//!
//! The game hands PCM (8, 16, 24 or 32-bit) and MS-ADPCM to XAudio2 as they are; the studio decodes
//! MS-ADPCM to 16-bit PCM only to convert or preview it.

use crate::error::{FormatError, Result};

mod words;
pub use words::format_words;

/// `WAVE_FORMAT_PCM`.
pub const FORMAT_PCM: u16 = 1;
/// `WAVE_FORMAT_ADPCM` (Microsoft ADPCM).
pub const FORMAT_ADPCM: u16 = 2;
/// The largest RIFF file and the largest sample extent the game takes.
pub const MAX_WAVE_BYTES: usize = 64 * 1024 * 1024;
/// The standard MS-ADPCM coefficient pairs, the only set the client accepts.
pub const ADPCM_COEFFICIENTS: [(i16, i16); 7] = [
    (256, 0),
    (512, -256),
    (0, 0),
    (192, 64),
    (240, 0),
    (460, -208),
    (392, -232),
];
/// The step adaptation table.
const ADPCM_ADAPTATION: [i32; 16] = [
    230, 230, 230, 230, 307, 409, 512, 614, 768, 614, 512, 409, 307, 230, 230, 230,
];
/// WAVEFORMATEX (18) + wSamplesPerBlock + wNumCoef + 7 coefficient pairs.
const ADPCM_FORMAT_BYTES: usize = 18 + 4 + 7 * 4;

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("wave: {}", message.into()))
}

/// `AdpcmBlockAlign`: the bytes of one block of `samples_per_block` frames.
pub fn adpcm_block_align(channels: usize, samples_per_block: usize) -> usize {
    channels.saturating_mul(7 + samples_per_block.saturating_sub(2) / 2)
}

/// One RIFF chunk as the reader walked it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChunkInfo {
    /// The four-character id, non-printable bytes as `?`.
    pub id: String,
    /// Offset of the chunk header in the file.
    pub offset: usize,
    /// The stored chunk size.
    pub size: u32,
}

/// A RIFF wave payload as the game reads it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveInfo {
    /// 1 (PCM) or 2 (MS-ADPCM).
    pub format_tag: u16,
    pub channels: u16,
    pub sample_rate: u32,
    /// 8, 16, 24 or 32 for PCM; 4 for MS-ADPCM.
    pub bits_per_sample: u16,
    /// The block alignment the client computes (`WaveFormat` recomputes it; the stored one is ignored for PCM).
    pub block_align: u16,
    /// Frames per MS-ADPCM block; 0 for PCM.
    pub samples_per_block: u16,
    /// MS-ADPCM coefficient pairs (always the standard set once accepted); empty for PCM.
    pub coefficients: Vec<(i16, i16)>,
    /// Offset and length of the `data` chunk's samples in the payload.
    pub data_offset: usize,
    pub data_len: usize,
    /// Frames the game plays: whole blocks x frames per block for MS-ADPCM (block padding included, the `fact` chunk
    /// is never read), bytes / block align for PCM.
    pub frame_count: u64,
    pub duration_seconds: f64,
    /// Every chunk the reader walked, in file order.
    pub chunks: Vec<ChunkInfo>,
}

impl WaveInfo {
    /// A short description such as `PCM 16-bit` or `MS-ADPCM`.
    pub fn encoding(&self) -> String {
        if self.format_tag == FORMAT_ADPCM {
            "MS-ADPCM".to_owned()
        } else {
            format!("PCM {}-bit", self.bits_per_sample)
        }
    }

    /// The `data` chunk's bytes within `payload` (the bytes this info was read from).
    pub fn samples<'a>(&self, payload: &'a [u8]) -> Result<&'a [u8]> {
        self.data_offset
            .checked_add(self.data_len)
            .and_then(|end| payload.get(self.data_offset..end))
            .ok_or_else(|| bad("the data chunk is not within these bytes"))
    }
}

fn fourcc(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                '?'
            }
        })
        .collect()
}

/// Reads a RIFF wave with every check of `DecodePcmWave`'s RIFF branch then
/// `WaveFormat`:
///
/// - `RIFF` at 0 and 12 bytes to 64 MiB; the RIFF size and the form type are not read;
/// - chunks from offset 12, each fitting in the file; an odd size skips a pad byte only when one is left;
///   unknown chunks (`fact`, `LIST`, ...) are skipped;
/// - exactly one `fmt ` whose tag (0 when the chunk is under 16 bytes) is 1 or 2; channels, rate and
///   bits at +2, +4 and +14, bounded by the file rather than the chunk;
/// - MS-ADPCM: a 50-byte format, cbSize 32 or more, 7 coefficients equal to the standard set, at least 2 frames per
///   block and a block align of `channels x (7 + (spb - 2) / 2)`;
/// - exactly one non-empty `data`, and both chunks present;
/// - `WaveFormat`: 1 or 2 channels at 8000..192000 Hz; PCM of 8, 16, 24 or 32 bits; MS-ADPCM of 4 bits with 32..512
///   frames per block in steps of 32; samples non-empty, at most 64 MiB, whole frames or whole blocks.
pub fn inspect(bytes: &[u8]) -> Result<WaveInfo> {
    if bytes.len() < 12 || bytes.len() > MAX_WAVE_BYTES || &bytes[..4] != b"RIFF" {
        let detail = if bytes.len() < 12 {
            format!("{} bytes, fewer than a RIFF header's 12", bytes.len())
        } else if bytes.len() > MAX_WAVE_BYTES {
            format!("{} bytes; the game reads at most 64 MiB", bytes.len())
        } else {
            "no RIFF magic at the start".to_owned()
        };
        return Err(bad(format!(
            "Original audio asset is not a bounded RIFF file ({detail})"
        )));
    }
    let word = |offset: usize| -> Result<u16> {
        if offset > bytes.len() || bytes.len() - offset < 2 {
            return Err(bad("Truncated original PCM word"));
        }
        Ok(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
    };
    let integer = |offset: usize| -> Result<u32> {
        if offset > bytes.len() || bytes.len() - offset < 4 {
            return Err(bad("Truncated original PCM integer"));
        }
        Ok(u32::from_le_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]))
    };
    let (mut channels, mut sample_rate, mut bits, mut samples_per_block) = (0u16, 0u32, 0u16, 0u16);
    let mut format_tag = 0u16;
    let mut coefficients = Vec::new();
    let mut data: Option<(usize, usize)> = None;
    let mut format_seen = false;
    let mut chunks = Vec::new();
    let mut offset = 12usize;
    while offset < bytes.len() {
        if bytes.len() - offset < 8 {
            return Err(bad("Truncated original PCM chunk header"));
        }
        let count = integer(offset + 4)? as usize;
        let begin = offset + 8;
        if count > bytes.len() - begin {
            return Err(bad("Truncated original PCM chunk"));
        }
        let id = &bytes[offset..offset + 4];
        chunks.push(ChunkInfo {
            id: fourcc(id),
            offset,
            size: count as u32,
        });
        if id == b"fmt " {
            let tag = if count >= 16 { word(begin)? } else { 0 };
            if format_seen || (tag != FORMAT_PCM && tag != FORMAT_ADPCM) {
                return Err(bad(format!(
                    "Duplicate or unsupported original PCM format{}",
                    tag_detail(format_seen, tag)
                )));
            }
            format_tag = tag;
            channels = word(begin + 2)?;
            sample_rate = integer(begin + 4)?;
            bits = word(begin + 14)?;
            if tag == FORMAT_ADPCM {
                if count < ADPCM_FORMAT_BYTES
                    || usize::from(word(begin + 16)?) < ADPCM_FORMAT_BYTES - 18
                    || word(begin + 20)? != 7
                {
                    return Err(bad("Unsupported ADPCM wave format"));
                }
                for (i, &(c1, c2)) in ADPCM_COEFFICIENTS.iter().enumerate() {
                    let a = word(begin + 22 + i * 4)? as i16;
                    let b = word(begin + 24 + i * 4)? as i16;
                    if a != c1 || b != c2 {
                        return Err(bad("ADPCM wave has non-standard coefficients"));
                    }
                    coefficients.push((a, b));
                }
                samples_per_block = word(begin + 18)?;
                if samples_per_block < 2
                    || usize::from(word(begin + 12)?)
                        != adpcm_block_align(usize::from(channels), usize::from(samples_per_block))
                {
                    return Err(bad("ADPCM block size does not match its samples per block"));
                }
            }
            format_seen = true;
        } else if id == b"data" {
            if data.is_some() || count == 0 {
                return Err(bad("Duplicate or empty original PCM sample chunk"));
            }
            data = Some((begin, count));
        }
        offset = begin + count;
        if count & 1 != 0 && offset < bytes.len() {
            offset += 1;
        }
    }
    let Some((data_offset, data_len)) = data.filter(|_| format_seen) else {
        return Err(bad("Original PCM wave has no format or samples"));
    };
    let block_align = wave_format(channels, sample_rate, bits, samples_per_block, data_len)?;
    let frame_count = if samples_per_block != 0 {
        (data_len / usize::from(block_align)) as u64 * u64::from(samples_per_block)
    } else {
        (data_len / usize::from(block_align)) as u64
    };
    Ok(WaveInfo {
        format_tag,
        channels,
        sample_rate,
        bits_per_sample: bits,
        block_align,
        samples_per_block,
        coefficients,
        data_offset,
        data_len,
        frame_count,
        duration_seconds: frame_count as f64 / f64::from(sample_rate),
        chunks,
    })
}

/// A format tag's encoding, named.
fn tag_name(tag: u16) -> &'static str {
    match tag {
        0 => "a fmt chunk shorter than 16 bytes",
        FORMAT_PCM => "PCM",
        FORMAT_ADPCM => "MS-ADPCM",
        3 => "IEEE float",
        6 => "A-law",
        7 => "mu-law",
        0x11 => "IMA ADPCM",
        0x55 => "MP3",
        0xFFFE => "WAVE_FORMAT_EXTENSIBLE",
        _ => "another encoding",
    }
}

/// The tag the client refused, named.
fn tag_detail(duplicate: bool, tag: u16) -> String {
    if duplicate {
        return ": a second fmt chunk".to_owned();
    }
    let name = tag_name(tag);
    format!(": format tag {tag} ({name}); the game plays only PCM (1) and MS-ADPCM (2)")
}

/// `WaveFormat`: the block alignment the voice gets, or the client's refusal.
fn wave_format(
    channels: u16,
    rate: u32,
    bits: u16,
    samples_per_block: u16,
    samples: usize,
) -> Result<u16> {
    if (channels != 1 && channels != 2) || !(8000..=192_000).contains(&rate) {
        return Err(bad(format!(
            "Unsupported original PCM wave format ({channels} channels at {rate} Hz; the game plays 1 or 2 channels at \
             8000..192000 Hz)"
        )));
    }
    let block_align = if samples_per_block != 0 {
        if bits != 4
            || !(32..=512).contains(&samples_per_block)
            || !samples_per_block.is_multiple_of(32)
        {
            return Err(bad(format!(
                "Unsupported ADPCM wave format ({bits} bits, {samples_per_block} frames per block; the game plays 4 bits \
                 with 32..512 frames per block in steps of 32)"
            )));
        }
        adpcm_block_align(usize::from(channels), usize::from(samples_per_block)) as u16
    } else {
        if !matches!(bits, 8 | 16 | 24 | 32) {
            return Err(bad(format!(
                "Unsupported original PCM wave format ({bits}-bit PCM; the game plays 8, 16, 24 or 32)"
            )));
        }
        channels * bits / 8
    };
    if samples == 0 || samples > MAX_WAVE_BYTES || !samples.is_multiple_of(usize::from(block_align))
    {
        return Err(bad(
            "Original PCM sample extent is empty, oversized or not frame aligned",
        ));
    }
    Ok(block_align)
}

#[derive(Clone, Copy)]
struct AdpcmChannel {
    predictor: usize,
    delta: i32,
    sample1: i32,
    sample2: i32,
}

/// `AdpcmPrediction`: an arithmetic shift, as Windows' codec rounds.
fn adpcm_prediction(c: &AdpcmChannel) -> i32 {
    let (c1, c2) = ADPCM_COEFFICIENTS[c.predictor];
    (c.sample1 * i32::from(c1) + c.sample2 * i32::from(c2)) >> 8
}

/// `AdpcmStep`: one signed nibble applied to the state, in the client's `int` arithmetic.
///
/// The step delta grows by up to 768/256 per step and is never bounded, so a block whose delta keeps growing
/// overflows the client's `int` (undefined behaviour in C++). The studio does not guess what that build does: it
/// refuses the block (`None`).
fn adpcm_step(c: &mut AdpcmChannel, nibble: u8) -> Option<i32> {
    let signed = if nibble >= 8 {
        i32::from(nibble) - 16
    } else {
        i32::from(nibble)
    };
    let value = adpcm_prediction(c)
        .checked_add(signed.checked_mul(c.delta)?)?
        .clamp(-32768, 32767);
    c.delta = (ADPCM_ADAPTATION[usize::from(nibble)].checked_mul(c.delta)? / 256).max(16);
    c.sample2 = c.sample1;
    c.sample1 = value;
    Some(value)
}

/// Why the studio's MS-ADPCM decoder does not decode a wave the game's reader takes. The game
/// itself never runs that decoder: it hands MS-ADPCM to XAudio2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "fault", rename_all = "camelCase")]
pub enum AdpcmFault {
    /// Block `block` (from 0) names a predictor above 6: the decoder throws "ADPCM block names an unknown predictor",
    /// and the wave is kept as it is.
    UnknownPredictor { block: usize },
    /// In block `block` the step size overflows the decoder's `int` arithmetic: the wave
    /// is not decoded.
    StepOverflow { block: usize },
}

impl AdpcmFault {
    fn message(self) -> String {
        match self {
            Self::UnknownPredictor { block } => {
                format!("ADPCM block names an unknown predictor (block {block})")
            }
            Self::StepOverflow { block } => format!(
                "ADPCM step size overflows the client decoder's int arithmetic (block {block}; undefined there, not \
                 guessed)"
            ),
        }
    }
}

/// The decoder loop of `DecodeAdpcmSamples` after its format checks; the first fault in block order stops it, as the
/// client's throw (or its undefined arithmetic) would.
fn decode_adpcm_blocks(
    info: &WaveInfo,
    payload: &[u8],
) -> Result<std::result::Result<Vec<i16>, AdpcmFault>> {
    wave_format(
        info.channels,
        info.sample_rate,
        info.bits_per_sample,
        info.samples_per_block,
        info.data_len,
    )?;
    if info.samples_per_block == 0 {
        return Err(bad("Not an ADPCM wave"));
    }
    let channels = usize::from(info.channels);
    let spb = usize::from(info.samples_per_block);
    let align = adpcm_block_align(channels, spb);
    let samples = info.samples(payload)?;
    let mut out = Vec::with_capacity(samples.len() / align * spb * channels);
    for (index, block) in samples.chunks_exact(align).enumerate() {
        let get16 = |at: usize| i32::from(i16::from_le_bytes([block[at], block[at + 1]]));
        let mut state = [AdpcmChannel {
            predictor: 0,
            delta: 16,
            sample1: 0,
            sample2: 0,
        }; 2];
        for (c, s) in state.iter_mut().enumerate().take(channels) {
            if block[c] > 6 {
                return Ok(Err(AdpcmFault::UnknownPredictor { block: index }));
            }
            *s = AdpcmChannel {
                predictor: usize::from(block[c]),
                delta: get16(channels + 2 * c),
                sample1: get16(3 * channels + 2 * c),
                sample2: get16(5 * channels + 2 * c),
            };
        }
        for s in state.iter().take(channels) {
            out.push(s.sample2 as i16);
        }
        for s in state.iter().take(channels) {
            out.push(s.sample1 as i16);
        }
        for nibble in 0..(spb - 2) * channels {
            let byte = block[7 * channels + nibble / 2];
            let code = if nibble % 2 != 0 {
                byte & 15
            } else {
                byte >> 4
            };
            let Some(value) = adpcm_step(&mut state[nibble % channels], code) else {
                return Ok(Err(AdpcmFault::StepOverflow { block: index }));
            };
            out.push(value as i16);
        }
    }
    Ok(Ok(out))
}

/// `DecodeAdpcmSamples`: an MS-ADPCM wave's whole blocks, padding included, as interleaved
/// 16-bit PCM. Each block header is grouped by field across channels: predictor bytes at `c`, deltas at `ch + 2c`,
/// first samples at `3ch + 2c`, second samples at `5ch + 2c`; a predictor above 6 is refused. The output
/// starts with every channel's second sample, then every first sample, then the nibbles high nibble first, the nibble
/// index modulo the channel count picking the channel. A step that overflows the client's `int` arithmetic
/// is refused too ([`AdpcmFault::StepOverflow`]).
pub fn decode_adpcm(info: &WaveInfo, payload: &[u8]) -> Result<Vec<i16>> {
    decode_adpcm_blocks(info, payload)?.map_err(|fault| bad(fault.message()))
}

/// Interleaved 16-bit samples of a wave payload the game accepts: MS-ADPCM decoded with the client's decoder
/// ([`decode_adpcm`]); 16-bit PCM as stored; 8-bit (unsigned), 24-bit and 32-bit PCM reduced to their top 16 bits.
/// The reduction is the studio's own preview conversion: the game plays those depths unconverted (XAudio2, via
/// `WaveFormat`), so there is no game rule for it.
pub fn pcm16_samples(info: &WaveInfo, payload: &[u8]) -> Result<Vec<i16>> {
    if info.samples_per_block != 0 {
        return decode_adpcm(info, payload);
    }
    let samples = info.samples(payload)?;
    Ok(match info.bits_per_sample {
        8 => samples.iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
        16 => samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes([s[0], s[1]]))
            .collect(),
        24 => samples
            .as_chunks::<3>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes([s[1], s[2]]))
            .collect(),
        32 => samples
            .as_chunks::<4>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes([s[2], s[3]]))
            .collect(),
        other => {
            return Err(bad(format!(
                "Unsupported original PCM wave format ({other}-bit PCM)"
            )));
        }
    })
}

/// A canonical 44-byte-header 16-bit PCM WAV (`RIFF`/`WAVE`, `fmt ` of 16 bytes, `data`) of interleaved samples.
pub fn pcm16_wav(channels: u16, sample_rate: u32, samples: &[i16]) -> Result<Vec<u8>> {
    let data_len = samples.len().saturating_mul(2);
    if data_len > (u32::MAX as usize) - 36 {
        return Err(bad("too many samples for one WAV file"));
    }
    let block_align = channels
        .checked_mul(2)
        .ok_or_else(|| bad("too many channels for one WAV file"))?;
    let byte_rate = sample_rate
        .checked_mul(u32::from(block_align))
        .ok_or_else(|| bad("the byte rate does not fit a WAV header"))?;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&FORMAT_PCM.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

/// A wave payload the game accepts as a standard 16-bit PCM WAV a browser can play, at the payload's own rate and
/// channel count, with exactly [`WaveInfo::frame_count`] frames (see [`pcm16_samples`] for how each encoding is
/// converted).
pub fn wave_to_pcm16_wav(payload: &[u8]) -> Result<Vec<u8>> {
    let info = inspect(payload)?;
    let samples = pcm16_samples(&info, payload)?;
    pcm16_wav(info.channels, info.sample_rate, &samples)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;

    /// A RIFF wave with a `fmt ` chunk of `fmt` and a `data` chunk, plus `extra` chunks before the data.
    pub(crate) fn riff(fmt: &[u8], extra: &[(&[u8; 4], &[u8])], data: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        let mut chunk = |id: &[u8; 4], body: &[u8]| {
            out.extend_from_slice(id);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(body);
            if body.len() % 2 == 1 {
                out.push(0);
            }
        };
        chunk(b"fmt ", fmt);
        for (id, body) in extra {
            chunk(id, body);
        }
        chunk(b"data", data);
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        out
    }

    pub(crate) fn pcm_fmt(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let align = channels * bits / 8;
        let mut f = Vec::new();
        f.extend_from_slice(&tag.to_le_bytes());
        f.extend_from_slice(&channels.to_le_bytes());
        f.extend_from_slice(&rate.to_le_bytes());
        f.extend_from_slice(&(rate * u32::from(align)).to_le_bytes());
        f.extend_from_slice(&align.to_le_bytes());
        f.extend_from_slice(&bits.to_le_bytes());
        f
    }

    pub(crate) fn adpcm_fmt(channels: u16, rate: u32, spb: u16) -> Vec<u8> {
        let align = adpcm_block_align(usize::from(channels), usize::from(spb)) as u16;
        let mut f = Vec::new();
        f.extend_from_slice(&FORMAT_ADPCM.to_le_bytes());
        f.extend_from_slice(&channels.to_le_bytes());
        f.extend_from_slice(&rate.to_le_bytes());
        f.extend_from_slice(&(rate * u32::from(align) / u32::from(spb)).to_le_bytes());
        f.extend_from_slice(&align.to_le_bytes());
        f.extend_from_slice(&4u16.to_le_bytes());
        f.extend_from_slice(&32u16.to_le_bytes());
        f.extend_from_slice(&spb.to_le_bytes());
        f.extend_from_slice(&7u16.to_le_bytes());
        for (a, b) in ADPCM_COEFFICIENTS {
            f.extend_from_slice(&a.to_le_bytes());
            f.extend_from_slice(&b.to_le_bytes());
        }
        f
    }

    #[test]
    fn pcm_waves_read_as_the_client_reads_them() {
        let w = riff(
            &pcm_fmt(1, 2, 22050, 16),
            &[(b"fact", &[1, 2, 3])],
            &[0; 400],
        );
        let info = inspect(&w).unwrap();
        assert_eq!(
            (
                info.channels,
                info.sample_rate,
                info.bits_per_sample,
                info.block_align
            ),
            (2, 22050, 16, 4)
        );
        assert_eq!(info.frame_count, 100);
        assert_eq!(
            info.chunks
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            ["fmt ", "fact", "data"]
        );
        // The RIFF size and form type are never read.
        let mut odd = w.clone();
        odd[4..12].copy_from_slice(b"\0\0\0\0XXXX");
        assert!(inspect(&odd).is_ok());
        // A missing final pad byte is tolerated.
        let short = riff(&pcm_fmt(1, 1, 8000, 8), &[], &[128; 3]);
        assert!(inspect(&short[..short.len() - 1]).is_ok());
        for bits in [8, 24, 32] {
            let w = riff(
                &pcm_fmt(1, 1, 44100, bits),
                &[],
                &vec![0; usize::from(bits) / 8 * 10],
            );
            assert_eq!(inspect(&w).unwrap().frame_count, 10);
        }
    }

    #[test]
    fn refusals_follow_the_client() {
        let msg = |b: &[u8]| inspect(b).unwrap_err().to_string();
        assert!(msg(&riff(&pcm_fmt(3, 2, 44100, 32), &[], &[0; 8])).contains("IEEE float"));
        assert!(msg(&riff(&pcm_fmt(0xFFFE, 2, 44100, 16), &[], &[0; 8])).contains("EXTENSIBLE"));
        assert!(
            msg(&riff(&pcm_fmt(1, 2, 44100, 16)[..14], &[], &[0; 8])).contains("shorter than 16")
        );
        assert!(msg(&riff(&pcm_fmt(1, 3, 44100, 16), &[], &[0; 12])).contains("3 channels"));
        assert!(msg(&riff(&pcm_fmt(1, 1, 7999, 16), &[], &[0; 12])).contains("7999 Hz"));
        assert!(msg(&riff(&pcm_fmt(1, 1, 44100, 12), &[], &[0; 12])).contains("12-bit"));
        assert!(msg(&riff(&pcm_fmt(1, 2, 44100, 16), &[], &[0; 6])).contains("not frame aligned"));
        assert!(
            msg(&riff(
                &pcm_fmt(1, 2, 44100, 16),
                &[(b"fmt ", &pcm_fmt(1, 2, 44100, 16))],
                &[0; 8]
            ))
            .contains("second fmt")
        );
        assert!(
            msg(&riff(
                &pcm_fmt(1, 2, 44100, 16),
                &[(b"data", &[0; 4])],
                &[0; 8]
            ))
            .contains("Duplicate or empty")
        );
        assert!(msg(&riff(&pcm_fmt(1, 2, 44100, 16), &[], &[])).contains("Duplicate or empty"));
        assert!(msg(b"RIFF\0\0\0\0WAVE").contains("no format or samples"));
        assert!(msg(b"RIFX\0\0\0\0WAVE").contains("not a bounded RIFF"));
        let w = riff(&pcm_fmt(1, 2, 44100, 16), &[], &[0; 8]);
        assert!(msg(&w[..w.len() - 2]).contains("Truncated original PCM chunk"));
        let mut header = w[..w.len() - 8 - 4].to_vec();
        header.extend_from_slice(b"dat");
        assert!(msg(&header).contains("Truncated original PCM chunk header"));
    }

    /// An MS-ADPCM block built by hand: predictor 0 (coefficients 256, 0), delta 16, both samples 0 and every nibble
    /// +1, so each step adds the current delta and the delta adapts by 230/256 up to the floor of 16.
    #[test]
    fn adpcm_decodes_with_the_clients_rules() {
        let spb = 32u16;
        let align = adpcm_block_align(1, 32);
        let mut block = vec![0u8; align];
        block[0] = 0;
        block[1..3].copy_from_slice(&16i16.to_le_bytes());
        for b in &mut block[7..] {
            *b = 0x11;
        }
        let w = riff(
            &adpcm_fmt(1, 22050, spb),
            &[(b"fact", &32u32.to_le_bytes())],
            &[block.clone(), block].concat(),
        );
        let info = inspect(&w).unwrap();
        assert_eq!(info.frame_count, 64);
        assert_eq!(info.block_align as usize, align);
        let pcm = decode_adpcm(&info, &w).unwrap();
        assert_eq!(pcm.len(), 64);
        assert_eq!(
            &pcm[..4],
            &[0, 0, 16, 32],
            "prediction s1*256>>8 plus 1 x delta 16, delta held at 16"
        );
        assert_eq!(pcm[31], 16 * 30);
        let wav = wave_to_pcm16_wav(&w).unwrap();
        let again = inspect(&wav).unwrap();
        assert_eq!(
            (again.frame_count, again.bits_per_sample, again.channels),
            (64, 16, 1)
        );
        // A predictor of 7 is refused by the decoder (not by the game's reader).
        let mut bad_block = w.clone();
        bad_block[info.data_offset] = 7;
        let info2 = inspect(&bad_block).unwrap();
        assert!(
            decode_adpcm(&info2, &bad_block)
                .unwrap_err()
                .to_string()
                .contains("unknown predictor")
        );
    }

    #[test]
    fn adpcm_format_rules_follow_the_client() {
        let data = vec![0u8; adpcm_block_align(2, 64)];
        let good = adpcm_fmt(2, 22050, 64);
        assert!(inspect(&riff(&good, &[], &data)).is_ok());
        let msg = |f: &[u8], d: &[u8]| inspect(&riff(f, &[], d)).unwrap_err().to_string();
        let mut coef = good.clone();
        coef[22 + 4 * 3] ^= 1;
        assert!(msg(&coef, &data).contains("non-standard coefficients"));
        let mut align = good.clone();
        align[12] ^= 1;
        assert!(msg(&align, &data).contains("block size does not match"));
        let mut ncoef = good.clone();
        ncoef[20] = 6;
        assert!(msg(&ncoef, &data).contains("Unsupported ADPCM wave format"));
        assert!(msg(&good[..48], &data).contains("Unsupported ADPCM wave format"));
        let odd_spb = adpcm_fmt(2, 22050, 40);
        assert!(msg(&odd_spb, &vec![0u8; adpcm_block_align(2, 40)]).contains("steps of 32"));
        assert!(
            msg(&good, &data[..data.len() - 1]).contains("not frame aligned"),
            "a partial last block"
        );
        // Block align checked before the channel count: 0 channels and align 0 pass the fmt, then WaveFormat refuses.
        let mut zero = adpcm_fmt(0, 22050, 64);
        zero[12..14].copy_from_slice(&0u16.to_le_bytes());
        assert!(msg(&zero, &data).contains("0 channels"));
    }

    #[test]
    fn pcm_depths_convert_to_16_bit() {
        let w8 = riff(&pcm_fmt(1, 1, 8000, 8), &[], &[0, 128, 255, 64]);
        let wav = wave_to_pcm16_wav(&w8).unwrap();
        let info = inspect(&wav).unwrap();
        assert_eq!(
            pcm16_samples(&info, &wav).unwrap(),
            vec![-32768, 0, 32512, -16384]
        );
        let w24 = riff(
            &pcm_fmt(1, 2, 48000, 24),
            &[],
            &[0x11, 0x22, 0x33, 0xFF, 0xFF, 0xFF],
        );
        let wav = wave_to_pcm16_wav(&w24).unwrap();
        let info = inspect(&wav).unwrap();
        assert_eq!(pcm16_samples(&info, &wav).unwrap(), vec![0x3322, -1]);
        let w32 = riff(&pcm_fmt(1, 1, 48000, 32), &[], &[0, 0, 0x34, 0x12]);
        assert_eq!(&wave_to_pcm16_wav(&w32).unwrap()[44..], &[0x34, 0x12]);
    }
}
