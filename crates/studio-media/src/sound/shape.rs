//! A sound cut shorter and made louder or quieter, written in its own form ([`legacy_wave::write`]): the part kept
//! and the loudest sample asked for are a recipe ([`Shape`]) applied to the sound's samples, so the sound it is made
//! from is never changed and the same recipe gives the same bytes again.
//!
//! What the game reads of a WAV is `fmt ` and `data` ([`wave::inspect`], the client's `DecodePcmWave`: every other
//! chunk is skipped). So a sound editor's marks (`cue ` points, `smpl` loops) are kept byte for byte and said, not
//! moved: the game plays the same with them, and no rule for moving them is proven here.

use super::legacy_wave::{self, chunks, heard};
use super::wave;
use crate::error::{FormatError, Result};
use crate::texture::legacy_write::Written;

/// The quietest loudest sample a sound is levelled to, in dB below full scale.
pub const LOWEST_PEAK_DB: f64 = -60.0;
/// This many samples in a row at full scale, in one channel, read as a clipped stretch: one alone is only a peak.
const CLIPPED_RUN: usize = 3;
/// 16-bit full scale, which dB are counted from.
const FULL: f64 = 32768.0;

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("wave: {}", message.into()))
}

/// What to keep of a sound and how loud to make it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shape {
    /// The sound is kept from here, in milliseconds from its start.
    pub from_ms: u32,
    /// And up to here; none keeps it to its end.
    pub to_ms: Option<u32>,
    /// The loudest sample is brought to this many dB below full scale (0 down to [`LOWEST_PEAK_DB`]); none leaves the
    /// level as it is.
    pub peak_db: Option<f64>,
}

impl Shape {
    /// Whether this cuts something away.
    pub fn trims(&self) -> bool {
        self.from_ms > 0 || self.to_ms.is_some()
    }

    /// `trimmed`, `levelled` or both, for the words said of what was built.
    pub fn words(&self) -> &'static str {
        match (self.trims(), self.peak_db.is_some()) {
            (true, true) => "trimmed and levelled",
            (true, false) => "trimmed",
            _ => "levelled",
        }
    }

    fn check(&self) -> Result<()> {
        if !self.trims() && self.peak_db.is_none() {
            return Err(bad("nothing to trim or level was asked for"));
        }
        if self.to_ms.is_some_and(|to| to <= self.from_ms) {
            return Err(bad(
                "the end of the part kept is not after its start: nothing would be left",
            ));
        }
        match self.peak_db {
            Some(db) if !(LOWEST_PEAK_DB..=0.0).contains(&db) => Err(bad(format!(
                "the loudest sample is set from 0 dB (full scale) down to {LOWEST_PEAK_DB} dB, not {db}"
            ))),
            _ => Ok(()),
        }
    }
}

/// What a sound holds that matters when it is cut or levelled.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Levels {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits: u16,
    /// Whole frames (one sample of each channel).
    pub frames: usize,
    pub milliseconds: u64,
    /// The loudest sample, in dB below full scale; none when the sound is silent.
    pub peak_db: Option<f64>,
    /// Samples at full scale.
    pub full_scale: usize,
    /// Stretches of [`CLIPPED_RUN`] or more samples at full scale: the sound was too loud when it was made.
    pub clipped: usize,
    /// The jump from the last frame back to the first, as a part of full scale (0 to 2): heard as a click when the
    /// sound is played over and over.
    pub seam: f64,
    /// A sound editor's marks the file holds: `cue ` points and `smpl` loops. The game reads neither.
    pub cues: usize,
    pub loops: usize,
}

/// The top value of a sample as the file stores it: an 8-bit sample's is 127 of 128.
fn top_of(bits: u16) -> i16 {
    if bits == 8 { 127 << 8 } else { i16::MAX }
}

fn at_full_scale(sample: i16, top: i16) -> bool {
    sample >= top || sample == i16::MIN
}

fn peak_of(samples: &[i16]) -> u32 {
    samples
        .iter()
        .map(|s| i32::from(*s).unsigned_abs())
        .max()
        .unwrap_or(0)
}

fn db_of(peak: u32) -> Option<f64> {
    (peak > 0).then(|| 20.0 * (f64::from(peak) / FULL).log10())
}

/// (samples at full scale, stretches of them) over the channels of `samples`.
fn clipping(samples: &[i16], channels: usize, top: i16) -> (usize, usize) {
    let (mut full, mut runs) = (0, 0);
    for channel in 0..channels {
        let mut run = 0usize;
        for &sample in samples.iter().skip(channel).step_by(channels) {
            if at_full_scale(sample, top) {
                full += 1;
                run += 1;
                runs += usize::from(run == CLIPPED_RUN);
            } else {
                run = 0;
            }
        }
    }
    (full, runs)
}

/// The `cue ` points and `smpl` loops `bytes` hold, each count bounded by what its chunk has room for.
fn marks(bytes: &[u8]) -> (usize, usize) {
    const POINT: usize = 24;
    const SMPL_HEAD: usize = 36;
    let count = |at: usize| {
        (bytes.get(at..at + 4)).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let (mut cues, mut loops) = (0, 0);
    for (id, body, len, _) in chunks(bytes) {
        match &id {
            b"cue " if len >= 4 => cues += count(body).min((len - 4) / POINT),
            b"smpl" if len >= SMPL_HEAD => loops += count(body + 28).min((len - SMPL_HEAD) / POINT),
            _ => {}
        }
    }
    (cues, loops)
}

/// What `bytes`, a WAV, hold ([`Levels`]): read as it is heard, so an ADPCM sound's samples are its decoded ones.
pub fn levels(bytes: &[u8]) -> Result<Levels> {
    let (channels, sample_rate, bits, samples) = heard(bytes)?;
    let ch = usize::from(channels.max(1));
    let frames = samples.len() / ch;
    let samples = &samples[..frames * ch];
    let (full_scale, clipped) = clipping(samples, ch, top_of(bits));
    let seam = (0..ch)
        .filter(|_| frames > 0)
        .map(|c| (i32::from(samples[c]) - i32::from(samples[(frames - 1) * ch + c])).unsigned_abs())
        .max()
        .map_or(0.0, |jump| f64::from(jump) / FULL);
    let (cues, loops) = marks(bytes);
    Ok(Levels {
        channels,
        sample_rate,
        bits,
        frames,
        milliseconds: (frames as u64 * 1000)
            .checked_div(u64::from(sample_rate))
            .unwrap_or(0),
        peak_db: db_of(peak_of(samples)),
        full_scale,
        clipped,
        seam,
        cues,
        loops,
    })
}

/// `samples` scaled so their loudest is `db` below full scale, each rounded to a value the file stores (an 8-bit
/// sound's samples are 256 apart). Nothing is added at full scale that was not the loudest sample itself.
fn level(samples: &mut [i16], db: f64, bits: u16) -> Result<f64> {
    let peak = peak_of(samples);
    if peak == 0 {
        return Err(bad(
            "the part kept is silent: there is nothing to make louder",
        ));
    }
    let top = f64::from(top_of(bits));
    let gain = (FULL * 10f64.powf(db / 20.0)).min(top) / f64::from(peak);
    let step = if bits == 8 { 256.0 } else { 1.0 };
    for sample in samples.iter_mut() {
        let scaled = (f64::from(*sample) * gain / step).round() * step;
        *sample = scaled.clamp(-top, top) as i16;
    }
    Ok(20.0 * gain.log10())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The WAV `original` (PCM of 8 or 16 bits) with `shape` applied: the part kept, then its level, written as the sound
/// is ([`legacy_wave::write`]: its encoding, channels, rate and every chunk around its samples). A sound the game's
/// reader takes ([`wave::inspect`]) is refused when what was built would not be taken.
pub fn apply(original: &[u8], shape: &Shape) -> Result<Written> {
    shape.check()?;
    let own = legacy_wave::read(original)?;
    let all = legacy_wave::samples(original, &own)?;
    let ch = usize::from(own.channels);
    let frames = all.len() / ch;
    let frame_at = |ms: u32| {
        usize::try_from(u64::from(ms) * u64::from(own.sample_rate) / 1000).unwrap_or(usize::MAX)
    };
    let from = frame_at(shape.from_ms);
    let to = shape.to_ms.map_or(frames, |ms| frame_at(ms).min(frames));
    if from >= to {
        return Err(bad(format!(
            "nothing would be left: the sound is {} ms long, and the part kept starts at {} ms",
            frames as u64 * 1000 / u64::from(own.sample_rate.max(1)),
            shape.from_ms
        )));
    }
    let mut kept = all[from * ch..to * ch].to_vec();
    let mut notes = Vec::new();
    if to - from < frames {
        notes.push(format!(
            "Kept {} of {} samples for each channel.",
            to - from,
            frames
        ));
        let (cues, loops) = marks(original);
        if cues + loops > 0 {
            notes.push(format!(
                "The sound holds {} and {}, a sound editor's marks. The game does not read them; they are kept as they \
                 are, so a sound editor shows them where they were before the cut.",
                plural(cues, "cue point", "cue points"),
                plural(loops, "loop", "loops")
            ));
        }
    }
    if let Some(db) = shape.peak_db {
        let moved = level(&mut kept, db, own.bits)?;
        let now = if db == 0.0 {
            "at full scale".to_owned()
        } else {
            format!("{:.1} dB below full scale", -db)
        };
        notes.push(format!(
            "Made {:.1} dB {}: its loudest sample is now {now}.",
            moved.abs(),
            if moved < 0.0 { "quieter" } else { "louder" }
        ));
        let (_, clipped) = clipping(&all[from * ch..to * ch], ch, top_of(own.bits));
        if clipped > 0 {
            notes.push(format!(
                "The sound holds {} at full scale: it was too loud when it was made, and a new level does not mend \
                 that.",
                plural(clipped, "stretch", "stretches")
            ));
        }
    }
    let bytes = legacy_wave::write(original, &kept, own.sample_rate)?;
    if wave::inspect(original).is_ok()
        && let Err(e) = wave::inspect(&bytes)
    {
        return Err(bad(format!(
            "the game would not play what this makes ({e}): nothing was built"
        )));
    }
    Ok(Written { bytes, notes })
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
