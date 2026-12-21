//! A sound cut and levelled: the part kept, the level, what is refused, and every chunk around the samples kept.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::sound::wave::FORMAT_PCM;
use crate::sound::wave::tests::{pcm_fmt, riff};

/// A 16-bit WAV at 1000 Hz (so a frame is a millisecond) of `samples`, with a `cue ` chunk of 1 point before the data.
fn wav16(channels: u16, samples: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut cue = 1u32.to_le_bytes().to_vec();
    cue.extend_from_slice(&[7; 24]);
    let mut out = riff(
        &pcm_fmt(FORMAT_PCM, channels, 8000, 16),
        &[(b"cue ", &cue)],
        &data,
    );
    out.extend_from_slice(b"LIST\x06\0\0\0INFOab");
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    out
}

fn heard_of(bytes: &[u8]) -> Vec<i16> {
    let wav = legacy_wave::read(bytes).unwrap();
    legacy_wave::samples(bytes, &wav).unwrap()
}

fn keep(from_ms: u32, to_ms: Option<u32>, peak_db: Option<f64>) -> Shape {
    Shape {
        from_ms,
        to_ms,
        peak_db,
    }
}

/// 8000 Hz: 8 frames are a millisecond.
fn ramp(frames: i16) -> Vec<i16> {
    (0..frames).map(|n| n * 10).collect()
}

#[test]
fn a_trim_keeps_the_frames_asked_for_and_every_other_chunk() {
    let original = wav16(1, &ramp(80));
    let cut = apply(&original, &keep(2, Some(5), None)).unwrap();
    assert_eq!(heard_of(&cut.bytes), ramp(80)[16..40]);
    // Every byte before the samples but the data size, and every byte after them, is the sound's own.
    let own = legacy_wave::read(&original).unwrap();
    let new = legacy_wave::read(&cut.bytes).unwrap();
    assert_eq!(new.data_at, own.data_at);
    assert_eq!(cut.bytes[8..own.data_at - 4], original[8..own.data_at - 4]);
    assert_eq!(
        cut.bytes[new.data_at + new.data_len..],
        original[own.data_at + own.data_len..]
    );
    assert_eq!(
        u32::from_le_bytes(cut.bytes[4..8].try_into().unwrap()) as usize,
        cut.bytes.len() - 8
    );
    assert!(wave::inspect(&cut.bytes).is_ok());
    assert_eq!(cut.notes[0], "Kept 24 of 80 samples for each channel.");
    assert!(
        cut.notes[1].starts_with("The sound holds 1 cue point and 0 loops"),
        "{:?}",
        cut.notes
    );
}

#[test]
fn a_stereo_trim_cuts_whole_frames() {
    let samples: Vec<i16> = (0..80).flat_map(|n| [n, -n]).collect();
    let cut = apply(&wav16(2, &samples), &keep(1, None, None)).unwrap();
    assert_eq!(heard_of(&cut.bytes), samples[16..]);
}

#[test]
fn levelling_brings_the_loudest_sample_to_the_level_asked_for() {
    let original = wav16(1, &[100, -8192, 4096, 0]);
    let louder = apply(&original, &keep(0, None, Some(0.0))).unwrap();
    assert_eq!(heard_of(&louder.bytes), [400, -32767, 16384, 0]);
    assert_eq!(levels(&louder.bytes).unwrap().clipped, 0);
    assert!(
        louder.notes[0] == "Made 12.0 dB louder: its loudest sample is now at full scale.",
        "{:?}",
        louder.notes
    );
    let quieter = apply(&original, &keep(0, None, Some(-18.0618))).unwrap();
    assert_eq!(heard_of(&quieter.bytes), [50, -4096, 2048, 0]);
    assert!(
        quieter.notes[0]
            == "Made 6.0 dB quieter: its loudest sample is now 18.1 dB below full scale.",
        "{:?}",
        quieter.notes
    );
    // The same recipe on the same sound gives the same bytes: a save builds it again and compares.
    assert_eq!(
        apply(&original, &keep(0, None, Some(0.0))).unwrap().bytes,
        louder.bytes
    );
}

#[test]
fn an_8_bit_sound_is_levelled_to_values_it_stores() {
    let original = riff(&pcm_fmt(FORMAT_PCM, 1, 8000, 8), &[], &[128, 160, 96, 128]);
    let louder = apply(&original, &keep(0, None, Some(0.0))).unwrap();
    let wav = legacy_wave::read(&louder.bytes).unwrap();
    assert_eq!((wav.bits, wav.channels, wav.sample_rate), (8, 1, 8000));
    assert_eq!(
        louder.bytes[wav.data_at..wav.data_at + 4],
        [128, 255, 1, 128]
    );
}

#[test]
fn what_would_leave_nothing_or_change_nothing_is_refused() {
    let original = wav16(1, &ramp(80));
    let refusal = |shape: Shape| apply(&original, &shape).unwrap_err().to_string();
    assert!(refusal(keep(0, None, None)).contains("nothing to trim or level"));
    assert!(refusal(keep(5, Some(5), None)).contains("nothing would be left"));
    assert!(refusal(keep(10, None, None)).contains("the sound is 10 ms long"));
    assert!(refusal(keep(0, None, Some(1.0))).contains("from 0 dB"));
    assert!(refusal(keep(0, None, Some(f64::NAN))).contains("from 0 dB"));
    let silent = wav16(1, &[0; 16]);
    assert!(
        apply(&silent, &keep(0, None, Some(-1.0)))
            .unwrap_err()
            .to_string()
            .contains("silent")
    );
    // A part past the sound's end is kept to its end.
    assert_eq!(
        heard_of(&apply(&original, &keep(9, Some(99), None)).unwrap().bytes),
        ramp(80)[72..]
    );
}

#[test]
fn levels_tell_the_peak_the_clipped_stretches_the_seam_and_the_marks() {
    let top = i16::MAX;
    let l = levels(&wav16(1, &[0, top, top, top, top, 0, i16::MIN, top, 16384])).unwrap();
    assert_eq!(
        (l.frames, l.channels, l.sample_rate, l.bits),
        (9, 1, 8000, 16)
    );
    assert_eq!((l.full_scale, l.clipped), (6, 1));
    assert_eq!((l.cues, l.loops), (1, 0));
    assert_eq!(l.peak_db, Some(0.0));
    assert!((l.seam - 0.5).abs() < 1e-9, "{}", l.seam);
    assert_eq!(l.milliseconds, 1);
    let quiet = levels(&wav16(2, &[0, 0, 0, 0])).unwrap();
    assert_eq!((quiet.frames, quiet.peak_db, quiet.clipped), (2, None, 0));
    // A stretch is counted in each channel alone: left at full scale every other sample is no stretch.
    let l = levels(&wav16(2, &[top, top, 0, top, top, top])).unwrap();
    assert_eq!((l.full_scale, l.clipped), (5, 1));
}

/// Real: every PCM WAV of the samples, cut at both ends and levelled, keeps its encoding, channels, rate and every
/// chunk but its samples, holds the frames asked for at the level asked for, and is taken by the game's reader
/// whenever the sound itself is. What marks the files hold is printed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_wav_cut_and_levelled_stays_a_sound_the_game_reads() {
    let (mut done, mut marked, mut silent, mut not, mut wrong) = (0, 0, 0, 0, Vec::new());
    let ran = crate::texture::legacy_write_tests::each_sample(&[".wav"], |name, bytes| {
        let Ok(own) = legacy_wave::read(bytes) else {
            return not += 1;
        };
        if own.format_tag != FORMAT_PCM || !matches!(own.bits, 8 | 16) {
            return not += 1;
        }
        let before = levels(bytes).unwrap();
        marked += usize::from(before.cues + before.loops > 0);
        if before.milliseconds < 40 {
            return not += 1;
        }
        let shape = keep(10, Some(before.milliseconds as u32 - 10), Some(-3.0));
        let built = match apply(bytes, &shape) {
            Ok(built) => built.bytes,
            Err(e) if e.to_string().contains("silent") => return silent += 1,
            Err(e) => return wrong.push(format!("{name}: {e}")),
        };
        let new = legacy_wave::read(&built).unwrap();
        let after = levels(&built).unwrap();
        let rate = u64::from(own.sample_rate);
        let frames = (before.milliseconds - 10) * rate / 1000 - 10 * rate / 1000;
        let same_form = (
            new.format_tag,
            new.channels,
            new.sample_rate,
            new.bits,
            new.block_align,
        ) == (
            own.format_tag,
            own.channels,
            own.sample_rate,
            own.bits,
            own.block_align,
        );
        let same_chunks = built[8..own.data_at - 4] == bytes[8..own.data_at - 4]
            && chunks(&built).iter().zip(chunks(bytes)).all(|(a, b)| {
                a.0 == b.0 && (&a.0 == b"data" || built[a.1..a.1 + a.2] == bytes[b.1..b.1 + b.2])
            })
            && chunks(&built).len() == chunks(bytes).len();
        // An 8-bit sound's samples are 256 apart, so its peak lands within one step of the level asked for.
        let near = if own.bits == 8 { 0.3 } else { 0.01 };
        let level_ok = after.peak_db.is_some_and(|db| (db + 3.0).abs() < near);
        let read_ok = wave::inspect(bytes).is_err() || wave::inspect(&built).is_ok();
        if !(same_form && same_chunks && level_ok && read_ok && after.frames as u64 == frames) {
            wrong.push(format!(
                "{name}: form {same_form} chunks {same_chunks} level {:?} read {read_ok} frames {} of {frames}",
                after.peak_db, after.frames
            ));
        }
        done += 1;
    });
    if !ran {
        return;
    }
    println!(
        "WAV cut and levelled: {done}; with cue points or loops: {marked}; silent: {silent}; not PCM or too short: {not}"
    );
    assert!(
        wrong.is_empty(),
        "{} wrong: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(12)]
    );
    assert!(done > 100, "{done}");
}
