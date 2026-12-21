//! Old clients' WAV sounds written back in their own form: a replacement keeps the sound's
//! encoding (PCM of 8 or 16 bits) and channel count, and every byte around its samples (the samples' clients hold
//! JUNK, bext, LIST, cue, PAD and other chunks, some before `fmt `, some data chunks odd and unpadded); only the samples,
//! the data and RIFF sizes and, when the rate changes, the rate and byte rate are new. IMA ADPCM, which 1 file of each
//! sample client holds (`sound\ch_mdown001.wav`), is decoded to listen to and turned into PCM ([`to_pcm`]), never written.
//!
//! The reader ([`wave::inspect`]) refuses IMA ADPCM, and 1 file of each client
//! (`sound\back\bg_mzone004.wav`), whose odd data chunk has no pad byte before its LIST chunk (that reader takes the
//! LIST one byte on, as a chunk cut short). So the old clients' files are read here leniently: `RIFF`/`WAVE`, then
//! chunks, the first `fmt `, `data` and `fact` taken; an odd chunk's pad byte is left out when a chunk id follows it at
//! once (`pad_follows`); a chunk cut short by the file's end is read as far as it goes.

use super::wave::{self, FORMAT_ADPCM, FORMAT_PCM, MAX_WAVE_BYTES};
use crate::error::{FormatError, Result};
use crate::texture::legacy_write::Written;

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("wave: {}", message.into()))
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// `WAVE_FORMAT_IMA_ADPCM`.
pub const FORMAT_IMA_ADPCM: u16 = 0x11;

/// IMA ADPCM's step sizes and step index changes (the IMA/DVI ADPCM standard's tables).
const IMA_STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const IMA_INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// What a WAV holds, read leniently.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wav {
    pub format_tag: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub block_align: u16,
    pub bits: u16,
    /// Where the `fmt ` chunk's body starts.
    pub fmt_at: usize,
    /// Where the `data` chunk's samples start, and how many bytes of them the file holds.
    pub data_at: usize,
    pub data_len: usize,
    /// The `fact` chunk's frame count, when there is one.
    pub frames: Option<u32>,
    /// The data chunk is odd and the file holds its pad byte.
    pub data_pad: bool,
}

/// Whether an odd chunk ending at `end` is followed by its pad byte, as RIFF asks. 1 file of each sample client leaves
/// it out (`bg_mzone004.wav`): when the 4 bytes at `end` read as a chunk id and the 4 one byte on do not, the next
/// chunk starts at `end`.
fn pad_follows(bytes: &[u8], end: usize) -> bool {
    let id = |at: usize| {
        (at.checked_add(4).and_then(|e| bytes.get(at..e)))
            .is_some_and(|b| b.iter().all(|&c| c.is_ascii_alphanumeric() || c == b' '))
    };
    end < bytes.len() && !(id(end) && !id(end + 1))
}

/// Reads a WAV leniently (see the module's words): one or two channels, a `fmt ` of 16 bytes or more, and a `data`.
/// Every chunk of a RIFF file, in file order, read leniently: its id, where its body starts, how many bytes of the
/// body the file holds, and whether its pad byte follows ([`pad_follows`]).
pub(super) fn chunks(bytes: &[u8]) -> Vec<([u8; 4], usize, usize, bool)> {
    let (mut at, mut out) = (12usize, Vec::new());
    while let Some(head) = at.checked_add(8).and_then(|end| bytes.get(at..end)) {
        let size = u32_at(head, 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(size);
        let pad = size & 1 == 1 && pad_follows(bytes, end);
        out.push((
            [head[0], head[1], head[2], head[3]],
            body,
            size.min(bytes.len() - body),
            pad,
        ));
        at = end.saturating_add(usize::from(pad));
    }
    out
}

pub fn read(bytes: &[u8]) -> Result<Wav> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("not a RIFF WAVE file"));
    }
    let (mut fmt, mut data, mut frames) = (None, None, None);
    for (id, body, len, pad) in chunks(bytes) {
        match &id {
            b"fmt " if fmt.is_none() => fmt = Some((body, len)),
            b"data" if data.is_none() => data = Some((body, len, pad)),
            b"fact" if frames.is_none() && len >= 4 => frames = Some(u32_at(bytes, body)),
            _ => {}
        }
    }
    let (fmt_at, fmt_len) = fmt.ok_or_else(|| bad("the file has no fmt chunk"))?;
    let (data_at, data_len, data_pad) = data.ok_or_else(|| bad("the file has no data chunk"))?;
    if fmt_len < 16 {
        return Err(bad("the fmt chunk is shorter than 16 bytes"));
    }
    let f = &bytes[fmt_at..];
    let channels = u16_at(f, 2);
    if !(1..=2).contains(&channels) {
        return Err(bad(format!(
            "a sound of {channels} channels is not read here"
        )));
    }
    Ok(Wav {
        format_tag: u16_at(f, 0),
        channels,
        sample_rate: u32_at(f, 4),
        block_align: u16_at(f, 12),
        bits: u16_at(f, 14),
        fmt_at,
        data_at,
        data_len,
        frames,
        data_pad,
    })
}

/// Interleaved 16-bit samples: PCM of 16 bits as stored, of 8 bits (unsigned) moved to signed, IMA ADPCM decoded.
pub fn samples(bytes: &[u8], wav: &Wav) -> Result<Vec<i16>> {
    let data = &bytes[wav.data_at..wav.data_at + wav.data_len];
    match (wav.format_tag, wav.bits) {
        (FORMAT_PCM, 8) => Ok(data.iter().map(|&b| (i16::from(b) - 128) << 8).collect()),
        (FORMAT_PCM, 16) => Ok(data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes([s[0], s[1]]))
            .collect()),
        (FORMAT_IMA_ADPCM, 4) => decode_ima(wav, data),
        (tag, bits) => Err(bad(format!(
            "a sound of format {tag}, {bits} bits, is not read here (8 and 16-bit PCM and IMA ADPCM are)"
        ))),
    }
}

/// IMA ADPCM in Microsoft's block layout (`IMAADPCMWAVEFORMAT`): each block of `block_align` bytes starts with 4 bytes
/// for each channel (its first sample, its step index and a reserved byte), then 4 bytes for each channel in turn, 8
/// samples low nibble first. A block cut short by the data's end decodes as far as it goes; with a `fact` chunk the
/// samples stop at its frame count.
fn decode_ima(wav: &Wav, data: &[u8]) -> Result<Vec<i16>> {
    let (ch, align) = (usize::from(wav.channels), usize::from(wav.block_align));
    if align < 4 * ch {
        return Err(bad(format!(
            "an IMA ADPCM block of {align} bytes is too small"
        )));
    }
    let mut out = Vec::new();
    for block in data.chunks(align).filter(|b| b.len() >= 4 * ch) {
        let mut state: Vec<(i32, usize)> = (0..ch)
            .map(|c| {
                let first = i16::from_le_bytes([block[4 * c], block[4 * c + 1]]);
                (i32::from(first), usize::from(block[4 * c + 2]).min(88))
            })
            .collect();
        let mut heard: Vec<Vec<i16>> = state.iter().map(|&(first, _)| vec![first as i16]).collect();
        for group in block[4 * ch..].chunks_exact(4 * ch) {
            for (c, (sample, index)) in state.iter_mut().enumerate() {
                for nibble in group[4 * c..4 * c + 4]
                    .iter()
                    .flat_map(|&b| [b & 0xF, b >> 4])
                {
                    let step = IMA_STEPS[*index];
                    let mut diff = step >> 3;
                    for (bit, part) in [(1, step >> 2), (2, step >> 1), (4, step)] {
                        if nibble & bit != 0 {
                            diff += part;
                        }
                    }
                    *sample = if nibble & 8 != 0 {
                        *sample - diff
                    } else {
                        *sample + diff
                    }
                    .clamp(-32768, 32767);
                    *index =
                        (*index as i32 + IMA_INDEX[usize::from(nibble & 7)]).clamp(0, 88) as usize;
                    heard[c].push(*sample as i16);
                }
            }
        }
        for n in 0..heard[0].len() {
            out.extend(heard.iter().map(|channel| channel[n]));
        }
    }
    if let Some(frames) = wav.frames {
        out.truncate(frames as usize * ch);
    }
    Ok(out)
}

/// A standard 16-bit PCM WAV of the sound to listen to (whole frames).
pub fn listen(bytes: &[u8]) -> Result<Vec<u8>> {
    let wav = read(bytes)?;
    let mut heard = samples(bytes, &wav)?;
    heard.truncate(heard.len() - heard.len() % usize::from(wav.channels));
    wave::pcm16_wav(wav.channels, wav.sample_rate, &heard)
}

/// `samples` (interleaved, the file's channel count) written into `original` in its own encoding (PCM of 8 or 16
/// bits) at `rate`. The same samples at the same rate give the file back as it is. Other samples change the data
/// chunk's size and pad (an odd chunk is followed by one, as RIFF asks: the file's own pad byte when it had one), the
/// RIFF size (moved by as much as the file, whatever it held) and, for a new rate, the fmt chunk's rate and byte rate;
/// every other byte stays, each chunk after the data whole, where the file held it.
pub fn write(original: &[u8], samples: &[i16], rate: u32) -> Result<Vec<u8>> {
    let own = read(original)?;
    let body: Vec<u8> = match (own.format_tag, own.bits) {
        (FORMAT_PCM, 8) => samples.iter().map(|&s| ((s >> 8) + 128) as u8).collect(),
        (FORMAT_PCM, 16) => samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
        (tag, bits) => {
            return Err(bad(format!(
                "a sound of format {tag}, {bits} bits, is not written here (8 and 16-bit PCM are)"
            )));
        }
    };
    let old_end = own.data_at + own.data_len;
    if body == original[own.data_at..old_end] && rate == own.sample_rate {
        return Ok(original.to_vec());
    }
    let old_pad = own.data_pad;
    let too_long = || bad("the sound is too long for a WAV file");
    let mut out = original[..own.data_at].to_vec();
    put_u32(
        &mut out,
        own.data_at - 4,
        u32::try_from(body.len()).map_err(|_| too_long())?,
    );
    out.extend_from_slice(&body);
    if body.len() % 2 == 1 {
        out.push(if old_pad { original[old_end] } else { 0 });
    }
    out.extend_from_slice(&original[old_end + usize::from(old_pad)..]);
    let delta = out.len() as i64 - original.len() as i64;
    let old_riff = u32_at(original, 4);
    let riff = i64::from(old_riff) + delta;
    let riff = u32::try_from(riff).map_err(|_| match riff < 0 {
        true => bad(format!(
            "its RIFF size field ({old_riff}) is smaller than the chunks it holds, so the file is not written here"
        )),
        false => too_long(),
    })?;
    put_u32(&mut out, 4, riff);
    if rate != own.sample_rate {
        let at = if own.fmt_at < own.data_at {
            own.fmt_at
        } else {
            (own.fmt_at as i64 + delta) as usize
        };
        let align = match own.block_align {
            0 => own.channels * own.bits / 8,
            align => align,
        };
        put_u32(&mut out, at + 4, rate);
        put_u32(&mut out, at + 8, rate.saturating_mul(u32::from(align)));
    }
    Ok(out)
}

/// A WAV's channels, rate, bits and 16-bit samples: as [`wave::inspect`] reads it (PCM of 8 to 32 bits, MS-ADPCM), or
/// as this module does (IMA ADPCM too).
pub(super) fn heard(bytes: &[u8]) -> Result<(u16, u32, u16, Vec<i16>)> {
    if let Ok(info) = wave::inspect(bytes) {
        let samples = wave::pcm16_samples(&info, bytes)?;
        return Ok((
            info.channels,
            info.sample_rate,
            info.bits_per_sample,
            samples,
        ));
    }
    let wav = read(bytes)?;
    let samples = samples(bytes, &wav)?;
    Ok((wav.channels, wav.sample_rate, wav.bits, samples))
}

/// Whether `bytes` are a WAV of Microsoft's or IMA ADPCM, which [`to_pcm`] turns into PCM.
pub fn is_adpcm(bytes: &[u8]) -> bool {
    read(bytes).is_ok_and(|w| matches!(w.format_tag, FORMAT_ADPCM | FORMAT_IMA_ADPCM))
}

/// The ADPCM WAV `original` as 16-bit PCM: the samples it is heard with, at its rate and in its channels, every chunk
/// but `fmt ` and `data` kept.
pub fn to_pcm(original: &[u8]) -> Result<Written> {
    if !is_adpcm(original) {
        return Err(bad("this sound is not ADPCM"));
    }
    let own = read(original)?;
    let too_long = || bad("as PCM this sound is over 64 MiB, the most the game reads");
    // ADPCM at least doubles: refused before it is decoded.
    if own.data_len > MAX_WAVE_BYTES / 2 {
        return Err(too_long());
    }
    let (channels, rate, _, samples) = heard(original)?;
    if samples.is_empty() {
        return Err(bad("the sound holds no samples"));
    }
    // The same file with a PCM `fmt `, which `write` then gives its samples and sizes.
    let fmt_len = u32_at(original, own.fmt_at - 4) as usize;
    let fmt_end = own.fmt_at.saturating_add(fmt_len).min(original.len());
    let mut pcm = original[..own.fmt_at].to_vec();
    put_u32(&mut pcm, own.fmt_at - 4, 16);
    pcm.extend_from_slice(&wave::pcm16_wav(channels, rate, &[])?[20..36]);
    let pad = usize::from(fmt_len % 2 == 1 && pad_follows(original, fmt_end));
    pcm.extend_from_slice(&original[fmt_end + pad..]);
    let shorter = (original.len() - pcm.len()) as u32;
    let riff = u32_at(original, 4).saturating_sub(shorter);
    put_u32(&mut pcm, 4, riff);
    let bytes = write(&pcm, &samples, rate)?;
    if bytes.len() > MAX_WAVE_BYTES {
        return Err(too_long());
    }
    Ok(Written {
        bytes,
        notes: vec![
            "Turned from ADPCM into 16-bit PCM: it sounds the same, and the file is larger."
                .to_owned(),
        ],
    })
}

/// `Ok` when `original` is written back here, else why not (IMA ADPCM, another encoding, not a WAV): one sample is put
/// in its form, which meets every check a replacement meets.
pub fn writable(original: &[u8]) -> Result<()> {
    replace(original, &wave::pcm16_wav(1, 22050, &[0])?).map(drop)
}

/// The WAV `replacement` written as `original` holds sounds ([`write`]): in its encoding, its channels (stereo mixed to
/// mono, mono on both channels) and at the replacement's own rate. A replacement is read as [`wave::inspect`] reads
/// a WAV (PCM of 8 to 32 bits, MS-ADPCM) or as this module does (IMA ADPCM too). An IMA ADPCM sound is not replaced:
/// nothing here writes IMA ADPCM.
pub fn replace(original: &[u8], replacement: &[u8]) -> Result<Written> {
    let own = read(original)?;
    if own.format_tag != FORMAT_PCM || !matches!(own.bits, 8 | 16) {
        return Err(bad(if own.format_tag == FORMAT_IMA_ADPCM {
            "this sound is IMA ADPCM: the studio plays it but writes no IMA ADPCM, so it is not replaced here".to_owned()
        } else {
            format!(
                "this sound's encoding (format {}, {} bits) is not written here: 8 and 16-bit PCM are",
                own.format_tag, own.bits
            )
        }));
    }
    let (channels, rate, bits, mut new) = heard(replacement)?;
    if new.is_empty() {
        return Err(bad("the replacement holds no samples"));
    }
    let mut notes = Vec::new();
    match (channels, own.channels) {
        (2, 1) => {
            new = new
                .as_chunks::<2>()
                .0
                .iter()
                .map(|f| ((i32::from(f[0]) + i32::from(f[1])) / 2) as i16)
                .collect();
            notes.push(
                "The stereo sound is mixed to mono, as the sound it replaces is mono.".to_owned(),
            );
        }
        (1, 2) => {
            new = new.iter().flat_map(|&s| [s, s]).collect();
            notes.push(
                "The mono sound plays on both channels, as the sound it replaces is stereo."
                    .to_owned(),
            );
        }
        _ => {}
    }
    if own.bits == 8 && bits != 8 {
        notes.push("Written as 8-bit samples, as the sound it replaces holds them.".to_owned());
    }
    if rate != own.sample_rate {
        notes.push(format!(
            "The sound now plays at {rate} Hz; the one it replaces played at {} Hz.",
            own.sample_rate
        ));
    }
    Ok(Written {
        bytes: write(original, &new, rate)?,
        notes,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::sound::wave::pcm16_wav;
    use crate::sound::wave::tests::{adpcm_fmt, pcm_fmt, riff};

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    /// An 8-bit mono WAV of 5 samples (odd, so padded) with a JUNK chunk before `fmt ` and a LIST after `data`.
    fn shaped() -> Vec<u8> {
        let inner = riff(
            &pcm_fmt(FORMAT_PCM, 1, 11025, 8),
            &[],
            &[128, 129, 130, 131, 132],
        );
        let mut out = b"RIFF\0\0\0\0WAVEJUNK\x04\0\0\0junk".to_vec();
        out.extend_from_slice(&inner[12..]);
        out.extend_from_slice(b"LIST\x06\0\0\0INFOab");
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        out
    }

    /// The chunks from `at` on by the RIFF rule (an odd chunk is followed by a pad byte), as (id, body); each must be
    /// held whole, and the last end at the file's end.
    fn chunks_from(bytes: &[u8], mut at: usize) -> Vec<([u8; 4], Vec<u8>)> {
        let mut out = Vec::new();
        while at + 8 <= bytes.len() {
            let size = u32_at(bytes, at + 4) as usize;
            let body = bytes
                .get(at + 8..at + 8 + size)
                .expect("a chunk held whole");
            out.push((bytes[at..at + 4].try_into().unwrap(), body.to_vec()));
            at += 8 + size + (size & 1);
        }
        assert_eq!(at, bytes.len(), "the chunks end at the file's end");
        out
    }

    /// Every chunk of a RIFF file ([`chunks_from`]), its RIFF size true.
    fn strict_chunks(bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        assert_eq!(u32_at(bytes, 4) as usize, bytes.len() - 8, "RIFF size");
        chunks_from(bytes, 12)
    }

    /// An 8-bit mono WAV whose data chunk is odd (5 bytes) and has no pad byte, a LIST right after it, as each sample
    /// client's `sound\back\bg_mzone004.wav` holds them.
    fn unpadded() -> Vec<u8> {
        let mut out = riff(
            &pcm_fmt(FORMAT_PCM, 1, 11025, 8),
            &[],
            &[128, 129, 130, 131, 132],
        );
        out.truncate(out.len() - 1);
        out.extend_from_slice(b"LIST\x06\0\0\0INFOab");
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        out
    }

    /// The LIST after an odd data chunk with no pad byte is read where the file holds it; a replacement of an even
    /// or an odd length keeps it whole, the data padded as RIFF asks; written back as it is, the file is the same.
    #[test]
    fn an_unpadded_odd_data_chunk_keeps_the_chunk_after_it_whole() {
        let original = unpadded();
        let wav = read(&original).unwrap();
        assert_eq!(wav.data_len, 5);
        let same = samples(&original, &wav).unwrap();
        assert_eq!(write(&original, &same, 11025).unwrap(), original);
        for n in [4, 3, 6, 7] {
            let written = write(&original, &vec![0; n], 11025).unwrap();
            let chunks = strict_chunks(&written);
            let ids: Vec<&[u8; 4]> = chunks.iter().map(|(id, _)| id).collect();
            assert_eq!(ids, [b"fmt ", b"data", b"LIST"], "{n} samples");
            assert_eq!(chunks[1].1.len(), n);
            assert_eq!(chunks[2].1, b"INFOab", "{n} samples");
        }
    }

    /// A RIFF size field smaller than the change is refused for what it is, not as a sound too long.
    #[test]
    fn a_riff_size_too_small_is_refused_in_true_words() {
        let mut original = shaped();
        original[4..8].copy_from_slice(&0u32.to_le_bytes());
        let refused = write(&original, &[0], 11025).unwrap_err().to_string();
        assert!(
            refused.contains("RIFF size") && !refused.contains("too long"),
            "{refused}"
        );
    }

    /// Mono IMA ADPCM, one block of 512 bytes: a first sample of 0 at step index 0, then nibbles 7 and 15.
    fn ima() -> Vec<u8> {
        let mut fmt = pcm_fmt(FORMAT_IMA_ADPCM, 1, 22050, 4);
        fmt[12..14].copy_from_slice(&512u16.to_le_bytes());
        fmt.extend_from_slice(&[2, 0, 0xF9, 0x03]);
        let mut block = vec![0u8; 512];
        block[4] = 0xF7;
        riff(&fmt, &[(b"fact", &1017u32.to_le_bytes())], &block)
    }

    /// The samples of a file written back as they are give the same bytes, every chunk around them kept.
    #[test]
    fn a_wav_written_back_keeps_its_chunks() {
        let original = shaped();
        let wav = read(&original).unwrap();
        assert_eq!(
            (wav.format_tag, wav.channels, wav.bits, wav.data_len),
            (FORMAT_PCM, 1, 8, 5)
        );
        let samples = samples(&original, &wav).unwrap();
        assert_eq!(samples, [0, 256, 512, 768, 1024]);
        assert_eq!(write(&original, &samples, 11025).unwrap(), original);
    }

    /// New samples change the data chunk, its size, its pad and the RIFF size only, and a new rate the fmt chunk's rate
    /// and byte rate; JUNK and LIST stay.
    #[test]
    fn new_samples_change_only_the_data_and_sizes() {
        let original = shaped();
        let written = write(&original, &[0, 256], 22050).unwrap();
        let wav = read(&written).unwrap();
        assert_eq!((wav.sample_rate, wav.data_len), (22050, 2));
        assert_eq!(u32_at(&written, wav.fmt_at + 8), 22050, "byte rate");
        assert_eq!(&written[wav.data_at..wav.data_at + 2], [128, 129]);
        assert!(written.starts_with(b"RIFF") && written[12..24] == original[12..24]);
        assert!(written.ends_with(b"LIST\x06\0\0\0INFOab"));
        assert_eq!(u32_at(&written, 4) as usize, written.len() - 8);
        assert_eq!(
            written.len(),
            original.len() - 4,
            "three samples and the pad byte fewer"
        );
    }

    /// A stereo 16-bit replacement of a mono 8-bit sound is mixed to mono and written as 8-bit at its own rate, and
    /// says so.
    #[test]
    fn a_replacement_takes_the_sounds_encoding_and_channels() {
        let original = shaped();
        let stereo = pcm16_wav(2, 44100, &[1000, 3000, -2000, -4000]).unwrap();
        let replaced = replace(&original, &stereo).unwrap();
        let wav = read(&replaced.bytes).unwrap();
        assert_eq!((wav.channels, wav.bits, wav.sample_rate), (1, 8, 44100));
        assert_eq!(samples(&replaced.bytes, &wav).unwrap(), [1792, -3072]);
        let notes = replaced.notes.join(" ");
        assert!(
            notes.contains("44100 Hz") && notes.contains("mono") && notes.contains("8-bit"),
            "{notes}"
        );
    }

    /// IMA ADPCM decodes to listen (the hand-worked first samples: 0, then +11 at step 7 and -30 at step 16), stopping
    /// at the fact chunk's frame count; a replacement of it is refused, as nothing writes IMA ADPCM here.
    #[test]
    fn ima_adpcm_decodes_to_listen_and_is_not_replaced() {
        let original = ima();
        let wav = read(&original).unwrap();
        let decoded = samples(&original, &wav).unwrap();
        assert_eq!(decoded.len(), 1017);
        assert_eq!(&decoded[..3], [0, 11, -19]);
        let heard = listen(&original).unwrap();
        assert_eq!(read(&heard).unwrap().bits, 16);
        let refused = replace(&original, &pcm16_wav(1, 22050, &[0, 1]).unwrap()).unwrap_err();
        assert!(refused.to_string().contains("IMA ADPCM"), "{refused}");
    }

    /// Each ADPCM sound becomes a 16-bit PCM one with the samples it is heard with, its other chunks kept.
    #[test]
    fn adpcm_becomes_pcm_and_keeps_its_other_chunks() {
        let mut ima = ima();
        ima.extend_from_slice(b"LIST\x06\0\0\0INFOab");
        let size = (ima.len() - 8) as u32;
        ima[4..8].copy_from_slice(&size.to_le_bytes());
        assert!(is_adpcm(&ima));
        let pcm = to_pcm(&ima).unwrap().bytes;
        assert!(!is_adpcm(&pcm));
        let wav = read(&pcm).unwrap();
        assert_eq!(
            (
                wav.format_tag,
                wav.bits,
                wav.channels,
                wav.sample_rate,
                wav.block_align
            ),
            (FORMAT_PCM, 16, 1, 22050, 2)
        );
        let own = read(&ima).unwrap();
        assert_eq!(samples(&pcm, &wav).unwrap(), samples(&ima, &own).unwrap());
        let ids: Vec<_> = strict_chunks(&pcm).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [*b"fmt ", *b"fact", *b"data", *b"LIST"]);
        wave::inspect(&pcm).unwrap();
        writable(&pcm).unwrap();

        let mut block = vec![0u8; wave::adpcm_block_align(2, 64)];
        block[14..].fill(0x10);
        let ms = riff(&adpcm_fmt(2, 22050, 64), &[], &block.repeat(2));
        let pcm = to_pcm(&ms).unwrap().bytes;
        let (was, now) = (wave::inspect(&ms).unwrap(), wave::inspect(&pcm).unwrap());
        assert_eq!((now.format_tag, now.bits_per_sample), (FORMAT_PCM, 16));
        assert_eq!(now.frame_count, was.frame_count);
        assert_eq!(
            wave::pcm16_samples(&now, &pcm).unwrap(),
            wave::decode_adpcm(&was, &ms).unwrap()
        );
        let refused = to_pcm(&pcm).unwrap_err().to_string();
        assert!(refused.contains("not ADPCM"), "{refused}");
    }

    /// One stereo IMA block (9 frames: each side's first sample, then 4 bytes of each in turn), hand-worked; the `fact`
    /// chunk counts 5 frames, so the rest is not heard.
    #[test]
    fn a_stereo_ima_block_becomes_pcm_up_to_its_fact_count() {
        let mut fmt = pcm_fmt(FORMAT_IMA_ADPCM, 2, 22050, 4);
        fmt[12..14].copy_from_slice(&16u16.to_le_bytes());
        fmt.extend_from_slice(&[2, 0, 9, 0]);
        let block = [0, 0, 0, 0, 100, 0, 0, 0, 0xF7, 0, 0, 0, 0x84, 0, 0, 0];
        let original = riff(&fmt, &[(b"fact", &5u32.to_le_bytes())], &block);
        let pcm = to_pcm(&original).unwrap().bytes;
        let wav = read(&pcm).unwrap();
        assert_eq!((wav.channels, wav.block_align, wav.data_len), (2, 4, 20));
        assert_eq!(
            samples(&pcm, &wav).unwrap(),
            [0, 100, 11, 107, -19, 106, -15, 107, -12, 107]
        );
    }

    #[test]
    fn a_damaged_adpcm_is_refused_in_words() {
        let whole = ima();
        for end in 0..whole.len() {
            let _ = to_pcm(&whole[..end]);
        }
        let mut small = whole.clone();
        small[32..34].copy_from_slice(&2u16.to_le_bytes());
        let refused = to_pcm(&small).unwrap_err().to_string();
        assert!(refused.contains("too small"), "{refused}");
        // 17 MiB of nibbles is 68 MiB of samples, more than the game reads.
        let mut fmt = pcm_fmt(FORMAT_IMA_ADPCM, 1, 22050, 4);
        fmt[12..14].copy_from_slice(&512u16.to_le_bytes());
        let long = riff(&fmt, &[], &vec![0; 17 << 20]);
        let refused = to_pcm(&long).unwrap_err().to_string();
        assert!(refused.contains("64 MiB"), "{refused}");
    }

    /// A data chunk the file's end cuts short is read as far as it goes, and written back the same.
    #[test]
    fn a_cut_short_data_chunk_is_read_as_far_as_it_goes() {
        let mut original = shaped();
        original.truncate(original.len() - 14 - 2);
        let wav = read(&original).unwrap();
        assert_eq!(wav.data_len, 4);
        let samples = samples(&original, &wav).unwrap();
        assert_eq!(write(&original, &samples, 11025).unwrap(), original);
    }

    /// Real: each sample client's `bg_mzone004.wav` (an odd data chunk with no pad byte, then LIST) replaced by an
    /// even and an odd number of samples keeps every chunk after its data whole.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn bg_mzone004_keeps_its_list_whole_when_replaced() {
        let mut seen = 0;
        let ran =
            crate::texture::legacy_write_tests::each_sample(&["bg_mzone004.wav"], |name, bytes| {
                let wav = read(bytes).unwrap();
                assert_eq!(wav.data_len % 2, 1, "{name}");
                let after = chunks_from(bytes, wav.data_at + wav.data_len);
                assert_eq!(&after[0].0, b"LIST", "{name}");
                for n in [1000, 1001] {
                    let written = write(bytes, &vec![0; n], wav.sample_rate).unwrap();
                    let chunks = strict_chunks(&written);
                    let data = chunks.iter().position(|(id, _)| id == b"data").unwrap();
                    assert_eq!(chunks[data].1.len(), n, "{name}");
                    assert_eq!(chunks[data + 1..], after[..], "{name}, {n} samples");
                }
                seen += 1;
            });
        assert!(!ran || seen == 4, "{seen}");
    }

    /// Real: every WAV of the samples written back through a replacement by itself (its samples as a 16-bit WAV) gives
    /// the same bytes, or (listed) the same samples; IMA ADPCM decodes to the fact chunk's frame count, sounds
    /// the same as PCM the game reads, and is listed as not written.
    #[test]
    #[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
    fn every_wav_written_back_gives_the_same_bytes_or_samples() {
        let (mut same, mut heard, mut not, mut wrong) = (0, Vec::new(), Vec::new(), Vec::new());
        let ran = crate::texture::legacy_write_tests::each_sample(&[".wav"], |name, bytes| {
            let wav = match read(bytes) {
                Ok(wav) => wav,
                Err(e) => return not.push(format!("{name}: {e}")),
            };
            if wav.format_tag == FORMAT_IMA_ADPCM {
                let n = samples(bytes, &wav).unwrap().len();
                if wav.frames.map(|f| f as usize * usize::from(wav.channels)) != Some(n) {
                    wrong.push(format!("{name}: {n} IMA ADPCM samples"));
                }
                let pcm = to_pcm(bytes).unwrap().bytes;
                if listen(&pcm).unwrap() != listen(bytes).unwrap() || wave::inspect(&pcm).is_err() {
                    wrong.push(format!("{name}: as PCM"));
                }
                return not.push(format!("{name}: IMA ADPCM, {n} samples heard"));
            }
            let own = listen(bytes).unwrap();
            let written = match replace(bytes, &own) {
                Ok(w) => w.bytes,
                Err(e) => return not.push(format!("{name}: {e}")),
            };
            if written == bytes {
                same += 1;
            } else if listen(&written).unwrap() == own {
                heard.push(name.to_owned());
            } else {
                wrong.push(name.to_owned());
            }
        });
        if !ran {
            return;
        }
        println!(
            "WAV: {same} the same bytes, {} the same samples: {heard:?}",
            heard.len()
        );
        println!("not written here ({}): {not:?}", not.len());
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(same > 100, "{same}");
    }
}
