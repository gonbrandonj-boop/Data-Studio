//! The client's own clip tests, on the same bytes, and a
//! mutation run.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{HEAD, bones, read};
use crate::model::anim::sample_frame;

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(bytes);
}

/// `Matrix(animation, x)`: the identity with `x` as its translation's first element (`_41`).
fn matrix(out: &mut Vec<u8>, x: f32) {
    for k in 0..16 {
        let v = match k {
            0 | 5 | 10 | 15 => 1.0f32,
            12 => x,
            _ => 0.0,
        };
        put(out, &v.to_le_bytes());
    }
}

/// The client test's clip: frames 0 to 20, a root keyed at frames 0 and 20 (x 0 and
/// 10), a child whose bind is the translation x = 2.
pub(in crate::legacy) fn clip() -> Vec<u8> {
    let mut a = Vec::new();
    put(&mut a, &0u32.to_le_bytes());
    put(&mut a, &20u32.to_le_bytes());
    put(&mut a, &2u16.to_le_bytes());
    put(&mut a, &(-1i32).to_le_bytes());
    matrix(&mut a, 0.0);
    put(&mut a, &0u32.to_le_bytes());
    put(&mut a, &2u32.to_le_bytes());
    put(&mut a, &0u32.to_le_bytes());
    for f in [0.0f32, 0.0, 0.0] {
        put(&mut a, &f.to_le_bytes());
    }
    put(&mut a, &20u32.to_le_bytes());
    for f in [10.0f32, 0.0, 0.0] {
        put(&mut a, &f.to_le_bytes());
    }
    put(&mut a, &0i32.to_le_bytes());
    matrix(&mut a, 2.0);
    put(&mut a, &0u32.to_le_bytes());
    put(&mut a, &0u32.to_le_bytes());
    a
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.0001
}

fn x(a: &crate::model::Animation, frame: f32, bone: usize) -> f32 {
    sample_frame(a, frame).joints[bone].global[12]
}

#[test]
fn a_clip_without_a_signature_scans_its_keys_two_frames_back() {
    let a = read(&clip()).unwrap();
    // 005856F8: no "ANI_V2", key offset 2.
    assert_eq!(a.key_offset, 2);
    assert_eq!((a.first_frame, a.last_frame, a.tracks.len()), (0, 20, 2));
    assert_eq!((a.tracks[0].parent, a.tracks[1].parent), (None, Some(0)));
    assert!(near(a.duration_seconds, 20.0 / 30.0));
    // interpolation and hierarchy.
    assert!(near(x(&a, 12.0, 0), 6.0) && near(x(&a, 12.0, 1), 8.0));
    // Frame 0 samples the first key; frames outside the clip are clamped.
    assert!(near(x(&a, 0.0, 0), 0.0));
    assert_eq!(x(&a, -1.0, 0), x(&a, 0.0, 0));
    assert_eq!(x(&a, 21.0, 0), x(&a, 20.0, 0));
}

#[test]
fn an_ani_v2_clip_scans_its_keys_one_frame_back() {
    // "ANI_V2", then the same layout with start frame 3 and one trailing byte.
    let mut v2 = clip();
    v2[..4].copy_from_slice(&3u32.to_le_bytes());
    v2.splice(0..0, *b"ANI_V2");
    v2.push(0);
    let a = read(&v2).unwrap();
    assert_eq!((a.first_frame, a.last_frame, a.tracks.len()), (3, 20, 2));
    assert_eq!(a.key_offset, 1);
    assert!(near(x(&a, 11.0, 1), 7.5));
}

#[test]
fn an_ani_v8_file_is_flagged_in_words_and_never_read_as_a_clip() {
    // The original game.exe does not recognise "ANI_V8".
    let mut v8 = clip();
    v8.splice(0..0, *b"ANI_V8");
    let e = read(&v8).unwrap_err().to_string();
    assert!(e.contains("ANI_V8"), "{e}");
    assert!(e.contains("does not recognise"), "{e}");
}

#[test]
fn parents_frames_binds_and_quaternions_are_read_as_the_client_reads_them() {
    let base = clip();
    // Any parent at or below -1 (here -256) is a root.
    let mut low = base.clone();
    low[10] = 0;
    assert_eq!(read(&low).unwrap().tracks[0].parent, None);
    // Key frames are signed: a first key of -1.
    let mut signed = base.clone();
    signed[86..90].copy_from_slice(&(-1i32).to_le_bytes());
    let a = read(&signed).unwrap();
    assert!(near(x(&a, 1.0, 0), 20.0 / 21.0) && near(x(&a, 12.0, 0), 130.0 / 21.0));
    // A singular parent bind inverts to identity, so the child's local bind is its own bind.
    let mut singular = base.clone();
    singular[14..78].fill(0);
    let a = read(&singular).unwrap();
    assert_eq!(a.tracks[1].local_bind[12], a.tracks[1].bind[12]);
    assert_eq!(a.tracks[1].local_bind[0], 1.0);
    // A parent bind of x = 1 makes a child bind of x = 3 a local x = 2 (005857FB..00585822).
    let mut moved = base.clone();
    moved[14 + 48..14 + 52].copy_from_slice(&1.0f32.to_le_bytes());
    moved[122 + 48..122 + 52].copy_from_slice(&3.0f32.to_le_bytes());
    let a = read(&moved).unwrap();
    assert!(
        near(a.tracks[1].local_bind[12], 2.0),
        "{:?}",
        a.tracks[1].local_bind
    );
    // A NaN bind element is kept and evaluation does not fail.
    let mut nan = base.clone();
    nan[122..126].copy_from_slice(&0x7fc0_0000u32.to_le_bytes());
    let a = read(&nan).unwrap();
    assert!(a.tracks[1].bind[0].is_nan());
    assert_eq!(sample_frame(&a, 5.0).joints.len(), 2);
    // A zero rotation is the identity; another is normalised.
    let mut rotated = Vec::new();
    put(&mut rotated, &0u32.to_le_bytes());
    put(&mut rotated, &10u32.to_le_bytes());
    put(&mut rotated, &1u16.to_le_bytes());
    put(&mut rotated, &(-1i32).to_le_bytes());
    matrix(&mut rotated, 0.0);
    put(&mut rotated, &2u32.to_le_bytes());
    for (frame, q) in [(0i32, [0.0f32; 4]), (5, [0.0, 0.0, 0.0, 2.0])] {
        put(&mut rotated, &frame.to_le_bytes());
        for v in q {
            put(&mut rotated, &v.to_le_bytes());
        }
    }
    put(&mut rotated, &0u32.to_le_bytes());
    let a = read(&rotated).unwrap();
    let keys: Vec<_> = a.tracks[0].rotations.iter().map(|k| k.rotation).collect();
    assert_eq!(keys, [[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]]);
}

#[test]
fn a_clip_the_client_refuses_is_refused_in_its_words() {
    let base = clip();
    let words = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    // No bones.
    let mut none = base.clone();
    none[8] = 0;
    assert_eq!(words(&none), "Invalid ANI skeleton size");
    let mut many = base.clone();
    many[8..10].copy_from_slice(&257u16.to_le_bytes());
    assert_eq!(words(&many), "Invalid ANI skeleton size");
    let mut long = base.clone();
    long[4..8].copy_from_slice(&1_000_001u32.to_le_bytes());
    assert_eq!(words(&long), "Excessive ANI frame range");
    let mut parent = base.clone();
    parent[118..122].copy_from_slice(&1i32.to_le_bytes());
    assert_eq!(words(&parent), "ANI bone parent is not an earlier bone");
    let mut order = base.clone();
    order[102..106].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(words(&order), "ANI key frames must increase");
    let mut count = base.clone();
    count[82..86].copy_from_slice(&9u32.to_le_bytes());
    assert_eq!(
        words(&count),
        "Invalid character asset count/extent at byte 82: count=9, limit=1000000, width=16, remaining=108"
    );
    // Every shorter file is refused: the last bone's counts are needed.
    for n in 0..base.len() {
        let e = words(&base[..n]);
        assert!(
            e == "Truncated character asset"
                || e.starts_with("Invalid character asset count/extent"),
            "{n}: {e}"
        );
    }
    // Bytes past the last bone are ignored (005859E4).
    let mut more = base.clone();
    more.extend([7u8; 5]);
    assert_eq!(read(&more).unwrap(), read(&base).unwrap());
}

/// A fixed-seed generator, so a failure repeats.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// 1,200 mutated clips (flipped bytes, cut files, large counts, inserted bytes, both signatures): each read or refused
/// without a panic, quickly, and each one read samples.
#[test]
fn mutated_clips_never_panic_or_hang() {
    let mut v2 = clip();
    v2.splice(0..0, *b"ANI_V2");
    let seeds = [clip(), v2];
    let mut rng = Lcg(24);
    let (mut read_ok, mut refused) = (0, 0);
    let started = std::time::Instant::now();
    for i in 0..1200 {
        let mut b = seeds[i % 2].clone();
        match rng.below(5) {
            0 => {
                for _ in 0..1 + rng.below(4) {
                    let at = rng.below(b.len());
                    b[at] ^= 1 << rng.below(8);
                }
            }
            1 => b.truncate(rng.below(b.len())),
            2 => {
                let at = rng.below(b.len().saturating_sub(4));
                let v = [u32::MAX, 0x7fff_ffff, 1_000_000, 65_536, 257, 0][rng.below(6)];
                b[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            3 => {
                let at = rng.below(b.len());
                let n = 1 + rng.below(40);
                let byte = rng.next() as u8;
                b.splice(at..at, std::iter::repeat_n(byte, n));
            }
            _ => b[..6].copy_from_slice(b"ANI_V8"),
        }
        let one = std::time::Instant::now();
        match read(&b) {
            Ok(a) => {
                read_ok += 1;
                for frame in [-5.0, 0.0, 7.5, 1e9, f32::NAN] {
                    sample_frame(&a, frame);
                }
            }
            Err(_) => refused += 1,
        }
        assert!(one.elapsed().as_secs() < 2, "mutation {i} took too long");
    }
    println!(
        "1200 mutated clips: {read_ok} read, {refused} refused, {:?}",
        started.elapsed()
    );
    assert_eq!(read_ok + refused, 1200);
    assert!(read_ok > 0 && refused > 0);
}

#[test]
fn a_clips_bone_count_is_read_from_its_header_alone_and_refused_as_the_whole_file_is() {
    let plain = clip();
    let mut v2 = plain.clone();
    v2.splice(0..0, *b"ANI_V2");
    for file in [&plain, &v2] {
        assert_eq!(bones(&file[..HEAD], file.len()).unwrap(), 2);
    }
    // The header's own refusals, in the words `read` gives for the whole file.
    let words = |bytes: &[u8], size: usize| {
        bones(&bytes[..HEAD.min(bytes.len())], size)
            .unwrap_err()
            .to_string()
    };
    let whole = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    let mut none = plain.clone();
    none[8] = 0;
    let mut long = plain.clone();
    long[4..8].copy_from_slice(&1_000_001u32.to_le_bytes());
    let mut v8 = plain.clone();
    v8.splice(0..0, *b"ANI_V8");
    for bad in [&none, &long, &v8] {
        assert_eq!(words(bad, bad.len()), whole(bad));
    }
    // The size is the whole file's: past 32 MiB, or too short for its bones.
    assert_eq!(
        words(&plain, 32 * 1024 * 1024 + 1),
        "Character asset exceeds 32 MiB"
    );
    assert_eq!(words(&plain, 10 + 2 * 76 - 1), "Truncated character asset");
    assert_eq!(words(&plain[..9], 9), "Truncated character asset");
}
