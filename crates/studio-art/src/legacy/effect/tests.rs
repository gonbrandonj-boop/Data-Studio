//! Synthetic files for the effect readers: each field where the client reads it, and each refusal in
//! the client's words.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{Kind, eft, kind_of, read, seff, three_de};
use crate::effect::EffectSummary;

#[derive(Default, Clone)]
struct W(Vec<u8>);

impl W {
    fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend(b);
        self
    }
    fn u(&mut self, v: u32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn i(&mut self, v: i32) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn h(&mut self, v: u16) -> &mut Self {
        self.raw(&v.to_le_bytes())
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        for x in v {
            self.raw(&x.to_le_bytes());
        }
        self
    }
    /// A counted text, as `Text` reads it.
    fn text(&mut self, t: &[u8]) -> &mut Self {
        self.i(t.len() as i32).raw(t)
    }
}

/// The client's words for `e`.
fn words<T: std::fmt::Debug>(r: crate::error::Result<T>) -> String {
    r.unwrap_err().to_string()
}

/// One record, its EF3 words when `ef3` is given.
fn record(w: &mut W, ef3: Option<[u32; 2]>) {
    w.text(b"spark\0");
    w.i(1).i(0).i(1); // randomize velocity
    w.i(1).i(2).i(3).i(5).i(1).i(0).i(0); // continue, blends, motion, loop, mesh index, mesh animation
    w.f(&[0.1, 10.0, 2.0, 5.0, 1.0, 3.0, 0.5, 44.0]);
    for v in [1.0, 2.0, 3.0, 4.0, 5.0] {
        w.f(&[v, v, v]);
    }
    w.i(0)
        .i(1)
        .i(0)
        .f(&[0.0, 1.0, 0.0])
        .f(&[2.0])
        .i(0)
        .i(1)
        .f(&[0.25])
        .i(2);
    if let Some([a, b]) = ef3 {
        w.u(a).u(b);
    }
    w.i(1).f(&[1.0, 0.5, 0.25, 1.0, 0.0]); // a colour key
    w.i(1).f(&[3.0, 0.0]); // a velocity key
    w.i(1).f(&[1.0, 2.0, 0.0]); // a size key
    w.i(0).i(1).i(-10).i(10);
    w.i(1).i(0); // texture ids
}

/// An effect with one mesh, one texture, one record and one sequence.
pub(in crate::legacy) fn eft_file(signature: &[u8; 3], ef3: Option<[u32; 2]>) -> Vec<u8> {
    let mut w = W::default();
    w.raw(signature);
    w.i(1).text(b"ring.3DE\0");
    w.i(1).text(b"fog.dds\0");
    w.i(1);
    record(&mut w, ef3);
    w.i(1).text(b"cast\0").i(1).i(0).f(&[0.5]);
    w.0
}

#[test]
fn an_ef3_record_reads_its_two_words_after_the_rotation_axis() {
    let f = eft(&eft_file(b"EF3", Some([7, 1]))).unwrap();
    assert_eq!(f.signature, b"EF3");
    assert_eq!(
        (f.meshes.clone(), f.textures.clone()),
        (vec![b"ring.3DE".to_vec()], vec![b"fog.dds".to_vec()])
    );
    let r = &f.records[0];
    assert_eq!(r.ef3_render_fields, [7, 1]);
    assert_eq!(
        (r.name.as_slice(), r.rotation_axis, r.spin_speed),
        (&b"spark"[..], 2, 0.25)
    );
    assert_eq!(r.color_keys[0].rgba, [1.0, 0.5, 0.25, 1.0]);
    assert_eq!(
        (r.velocity_keys[0].value, r.size_keys[0].maximum),
        (3.0, 2.0)
    );
    assert_eq!(
        (
            r.minimum_angle_degrees,
            r.maximum_angle_degrees,
            r.texture_ids.clone()
        ),
        (-10, 10, vec![0])
    );
    assert_eq!((r.unknown44, r.maximum_velocity), (44.0, [5.0; 3]));
    assert_eq!(f.sequences[0].name, b"cast");
    assert_eq!(
        (
            f.sequences[0].entries[0].effect_id,
            f.sequences[0].entries[0].time
        ),
        (0, 0.5)
    );

    // EFT and EF2 records have no such words: the same record reads with both 0.
    for signature in [b"EFT", b"EF2"] {
        let plain = eft(&eft_file(signature, None)).unwrap();
        assert_eq!(plain.records[0].ef3_render_fields, [0, 0]);
        assert_eq!(plain.records[0].color_keys, r.color_keys);
    }
    // Read as an EFT, an EF3 file's words are taken for the key counts and the file no longer reads.
    let mut relabelled = eft_file(b"EF3", Some([7, 1]));
    relabelled[2] = b'T';
    assert!(eft(&relabelled).is_err());
}

#[test]
fn an_eft_the_client_refuses_is_refused_in_its_words() {
    assert_eq!(words(eft(b"EFX\0\0\0\0")), "Unknown EFT signature");
    assert_eq!(words(eft(b"EF")), "Truncated EFT field");
    let mut trailing = eft_file(b"EFT", None);
    trailing.push(0);
    assert_eq!(words(eft(&trailing)), "Trailing EFT bytes");
    // Cut short, the last count no longer fits the bytes left.
    let mut cut = eft_file(b"EFT", None);
    cut.pop();
    assert_eq!(words(eft(&cut)), "Invalid EFT count");
    // A negative count, and counts the bytes left cannot hold, before anything is allocated for them.
    for count in [-1, 1_000_000, i32::MAX] {
        let mut w = W::default();
        w.raw(b"EF3").i(count);
        assert_eq!(words(eft(&w.0)), "Invalid EFT count", "{count}");
        let mut w = W::default();
        w.raw(b"EF3").i(0).i(0).i(count);
        assert_eq!(words(eft(&w.0)), "Invalid EFT count", "{count} records");
    }
    // A record count is held to 204 bytes a record, as the client holds it.
    let mut w = W::default();
    w.raw(b"EFT").i(0).i(0).i(1).raw(&[0; 203]);
    assert_eq!(words(eft(&w.0)), "Invalid EFT count");
}

/// A 3DE of three vertices and one triangle; `frames` keys, frame `k` with every vertex at x = k.
fn three_de_file(frames: &[i32]) -> Vec<u8> {
    let mut w = W::default();
    w.text(b"fire.dds\0").i(3);
    for (k, p) in [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 2.0, 1.0]]
        .iter()
        .enumerate()
    {
        w.f(p).i(k as i32 * 7).f(&[0.5, 0.25]);
    }
    w.i(1).h(0).h(1).h(2);
    w.i(frames.last().copied().unwrap_or(0))
        .i(frames.len() as i32);
    for (n, key) in frames.iter().enumerate() {
        w.i(*key);
        for _ in 0..3 {
            w.f(&[n as f32, 0.0, 0.0, 0.0, 1.0]);
        }
    }
    w.0
}

#[test]
fn a_3de_reads_its_frames_or_draws_its_vertices() {
    let f = three_de(&three_de_file(&[0, 10])).unwrap();
    assert_eq!(
        (f.texture.as_slice(), f.vertices.len(), f.faces.clone()),
        (&b"fire.dds"[..], 3, vec![[0, 1, 2]])
    );
    assert_eq!(
        (f.vertices[2].unused, f.vertices[1].position),
        (14, [1.0, 0.0, 1.0])
    );
    assert_eq!(
        (f.max_keyframe, f.frames.len(), f.frames[1].keyframe),
        (10, 2, 10)
    );
    assert_eq!(
        (f.frames[1].vertices[2].position, f.frames[1].vertices[2].v),
        ([1.0, 0.0, 0.0], 1.0)
    );

    // No frame, or a frame count outside 0..150: one keyframe-0 frame of the file vertices, max key 0; bytes after the
    // frame count are not read.
    let none = three_de(&three_de_file(&[])).unwrap();
    assert_eq!((none.frames.len(), none.frames[0].keyframe), (1, 0));
    assert_eq!(
        (
            none.frames[0].vertices[1].position,
            none.frames[0].vertices[1].u
        ),
        ([1.0, 0.0, 1.0], 0.5)
    );
    for count in [151, -1] {
        let mut bytes = three_de_file(&[0, 10]);
        let at = bytes.len() - 2 * (4 + 3 * 20) - 4;
        bytes[at..at + 4].copy_from_slice(&i32::to_le_bytes(count));
        let held = three_de(&bytes).unwrap();
        assert_eq!(
            (
                held.max_keyframe,
                held.frames.len(),
                held.frames[0].vertices[0].position
            ),
            (0, 1, [0.0, 0.0, 1.0])
        );
    }
    // A file that ends after its triangles, or inside its max key, keeps what it read: 0 for the rest.
    let whole = three_de_file(&[]);
    let faces_end = whole.len() - 8;
    assert_eq!(three_de(&whole[..faces_end]).unwrap().frames.len(), 1);
    let mut short = whole[..faces_end].to_vec();
    short.extend([0x34, 0x12]);
    let held = three_de(&short).unwrap();
    assert_eq!((held.max_keyframe, held.frames.len()), (0x1234, 1));
    // A frame the file ends inside keeps what is left over zeros: here v = 1.0 without its high byte.
    let mut cut = three_de_file(&[0, 10]);
    cut.pop();
    let held = three_de(&cut).unwrap();
    assert_eq!(held.frames[1].vertices[2].v, f32::from_bits(0x0080_0000));
    assert_eq!(held.frames[1].vertices[2].u, 0.0);
    // A frame after the file's last byte is all zeros, its key too; 150 such frames still read.
    let whole = three_de_file(&[0, 10]);
    let zero = three_de(&whole[..whole.len() - 64]).unwrap();
    assert_eq!(
        (zero.frames[1].keyframe, zero.frames[1].vertices[2]),
        (0, Default::default())
    );
    let mut many = three_de_file(&[]);
    let at = many.len() - 4;
    many[at..].copy_from_slice(&150i32.to_le_bytes());
    assert_eq!(three_de(&many).unwrap().frames.len(), 150);
    // Past the budget, only a file that does not hold its frames is refused: a crafted count cannot make 150 frames of
    // every vertex out of nothing.
    let mut w = W::default();
    w.i(0).i(70_000);
    for _ in 0..70_000 {
        w.f(&[0.0; 6]);
    }
    w.i(0).i(0).i(150);
    let refused = words(three_de(&w.0));
    assert!(
        refused
            .starts_with("The 3DE counts 150 frames of 70000 vertices, 150 of them past its end"),
        "{refused}"
    );
    w.0.truncate(w.0.len() - 4);
    w.i(2).raw(&vec![0; 2 * (4 + 20 * 70_000)]);
    assert_eq!(
        three_de(&w.0).unwrap().frames.len(),
        2,
        "frames the file holds are read at any size"
    );
}

#[test]
fn a_3de_the_client_refuses_is_refused_in_its_words() {
    let mut bad_face = three_de_file(&[0]);
    let at = 4 + 9 + 4 + 3 * 24 + 4 + 4;
    bad_face[at..at + 2].copy_from_slice(&3u16.to_le_bytes());
    assert_eq!(
        words(three_de(&bad_face)),
        "3DE face index outside the vertex list"
    );
    let mut nan = three_de_file(&[0]);
    let last = nan.len() - 4;
    nan[last..].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(words(three_de(&nan)), "Non-finite 3DE frame value");
    // Only drawn values are checked: a NaN in a file vertex is fine once frames replace them.
    let mut hidden = three_de_file(&[0]);
    let at = 4 + 9 + 4;
    hidden[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(three_de(&hidden).is_ok());
    assert_eq!(
        words(three_de(&hidden[..hidden.len() - 64 - 8])),
        "Non-finite 3DE frame value"
    );
    let mut w = W::default();
    w.i(0).i(i32::MAX);
    assert_eq!(words(three_de(&w.0)), "Invalid 3DE count");
    assert_eq!(words(three_de(&[5, 0, 0, 0, b'a'])), "Invalid 3DE count");
    assert_eq!(
        words(three_de(&three_de_file(&[0])[..30])),
        "Invalid 3DE count"
    );
    assert_eq!(
        words(three_de(&three_de_file(&[0])[..15])),
        "Truncated 3DE field"
    );
}

/// One emitter whose texture name is `name` (UTF-16 units, as stored).
fn emitter(w: &mut W, format: u32, name: &[u16]) {
    w.u(30).f(&[1.5]).u(2).u(6).u(800).f(&[0.75]);
    w.u(name.len() as u32);
    for unit in name {
        w.h(*unit);
    }
    w.raw(&[255, 128, 0])
        .f(&[0.0, 1.0, 2.0])
        .f(&[0.5, 0.25])
        .raw(&[1])
        .f(&[3.0]);
    if format > 2 {
        w.f(&[0.125]);
    }
    if format > 3 {
        w.f(&[4.0]);
    }
    if format > 5 {
        w.u(0xABCD);
    }
}

/// Two groups (slots 0 and 2) and, between them, a record that is not slot 1's and so gives only its id.
pub(in crate::legacy) fn seff_file(format: u32) -> Vec<u8> {
    let name: Vec<u16> = "fx\0zz".encode_utf16().collect();
    let mut w = W::default();
    w.u(format);
    for t in [2010u16, 5, 4, 12, 30, 0] {
        w.h(t);
    }
    w.i(2);
    w.i(0).i(1);
    emitter(&mut w, format, &name);
    w.i(9);
    w.i(2).i(1);
    emitter(&mut w, format, &name);
    w.0
}

#[test]
fn a_format_3_seff_reads_the_stretch_but_not_the_lift_or_the_last_word() {
    let f = seff(&seff_file(3)).unwrap();
    assert_eq!(
        (f.format, f.timestamp, f.record_count),
        (3, [2010, 5, 4, 12, 30, 0], 2)
    );
    let slots: Vec<(u32, i32)> = f.groups.iter().map(|g| (g.slot, g.id)).collect();
    assert_eq!(slots, [(0, 0), (2, 2)]);
    let e = &f.groups[1].emitters[0];
    assert_eq!(
        (
            e.particle_count,
            e.velocity,
            e.blend_mode,
            e.emit_mode,
            e.lifetime,
            e.alpha
        ),
        (30, 1.5, 2, 6, 800, 0.75)
    );
    assert_eq!(
        e.texture,
        "fx".encode_utf16().collect::<Vec<_>>(),
        "the name ends at its first NUL"
    );
    assert_eq!(
        (
            e.color,
            e.origin,
            e.spread,
            e.size,
            e.local,
            e.rotation_speed
        ),
        ([255, 128, 0], [0.0, 1.0, 2.0], 0.5, 0.25, 1, 3.0)
    );
    assert_eq!((e.stretch, e.lift, e.trailing), (0.125, 0.0, 0));

    let lift = |format| {
        let e = &seff(&seff_file(format)).unwrap().groups[0].emitters[0];
        (e.stretch, e.lift, e.trailing)
    };
    assert_eq!(lift(2), (0.0, 0.0, 0));
    assert_eq!(lift(5), (0.125, 4.0, 0));
    assert_eq!(lift(7), (0.125, 4.0, 0xABCD));
    // A format-3 file read as format 7: the lift and the last word take the next ids, and slot 1 then reads the second
    // group's count as its id and its particle count as its effect count.
    let mut seven = seff_file(3);
    seven[0] = 7;
    assert_eq!(
        words(seff(&seven)),
        "A .Seff group has more than 10 effects"
    );
}

#[test]
fn a_seff_the_client_refuses_is_refused_in_its_words() {
    let mut eleven = W::default();
    eleven.u(7).raw(&[0; 12]).i(1).i(0).i(11);
    assert_eq!(
        words(seff(&eleven.0)),
        "A .Seff group has more than 10 effects"
    );
    let mut long = W::default();
    long.u(7).raw(&[0; 12]).i(1).i(0).i(1);
    emitter(&mut long, 7, &[b'a' as u16; 128]);
    assert_eq!(
        words(seff(&long.0)),
        "A .Seff texture name overruns its 128-character buffer"
    );
    assert_eq!(words(seff(&seff_file(7)[..40])), "Truncated .Seff file");
    // Fewer records than the count: the reader runs out of bytes. More: the rest of the file is not read.
    let mut more = seff_file(7);
    more[16..20].copy_from_slice(&3i32.to_le_bytes());
    assert_eq!(words(seff(&more)), "Truncated .Seff file");
    let mut fewer = seff_file(7);
    fewer[16..20].copy_from_slice(&1i32.to_le_bytes());
    assert_eq!(seff(&fewer).unwrap().groups.len(), 1);
    // A negative effect count reads no effect; the group is still filled.
    let mut none = W::default();
    none.u(7).raw(&[0; 12]).i(1).i(0).i(-5);
    assert_eq!(seff(&none.0).unwrap().groups[0].emitters.len(), 0);
}

#[test]
fn a_file_goes_to_its_reader_by_its_extension_and_an_eft_finds_its_meshes_beside_it() {
    assert_eq!(kind_of(r"Effect\Monster\Fire.EFT"), Some(Kind::Eft));
    assert_eq!(kind_of(r"Effect\3DE\ring.3de"), Some(Kind::ThreeDe));
    assert_eq!(kind_of("Weapon.Seff"), Some(Kind::Seff));
    assert_eq!(kind_of(r"Effect\x.dat"), None);
    assert_eq!(kind_of("eft"), None);

    let e = read(
        r"data\Effect\Monster\Fire.EFT",
        &eft_file(b"EF3", Some([1, 0])),
    )
    .unwrap();
    assert_eq!(e.schema, "EF3");
    assert!(e.layout.contains("two"), "{}", e.layout);
    let EffectSummary::Effect(s) = &e.summary else {
        panic!("an EFT")
    };
    assert_eq!(s.mesh_folder, r"Effect\Monster\3DE\");
    assert_eq!(s.meshes[0].lookup.path, r"Effect\Monster\3DE\ring.3DE");
    assert_eq!(s.textures[0].lookup.path, r"Effect\DDS\fog.dds");
    assert!(e.mesh.is_none() && e.file.is_none());

    let m = read(r"Effect\3DE\ring.3DE", &three_de_file(&[0, 10])).unwrap();
    assert_eq!(
        (m.schema.as_str(), m.mesh.as_ref().map(|m| m.frames.len())),
        ("3DE", Some(2))
    );
    assert!(m.file.is_some() && matches!(m.summary, EffectSummary::ThreeDe(_)));

    let s = read(r"Effect\Weapon.Seff", &seff_file(3)).unwrap();
    assert_eq!(s.schema, "Seff");
    assert!(s.layout.starts_with("format 3"), "{}", s.layout);
    assert!(read("readme.txt", b"hello").is_err());
}

/// A small xorshift, so the crafted files are the same on every run.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn crafted_files_are_read_or_refused_without_a_panic() {
    let seeds = [
        eft_file(b"EF3", Some([1, 2])),
        eft_file(b"EFT", None),
        three_de_file(&[0, 5, 10]),
        seff_file(7),
        seff_file(3),
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for round in 0..20_000 {
        let mut bytes = seeds[round % seeds.len()].clone();
        for _ in 0..1 + next(&mut state) % 4 {
            let at = (next(&mut state) as usize) % bytes.len();
            match next(&mut state) % 4 {
                0 => bytes[at] ^= next(&mut state) as u8,
                1 => bytes.truncate(at),
                2 if at + 4 <= bytes.len() => {
                    let word = [0x7FFF_FFFFu32, 0xFFFF_FFFF, 0x8000_0000, 151, 10_000]
                        [(next(&mut state) % 5) as usize];
                    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
                }
                _ => bytes.insert(at, next(&mut state) as u8),
            }
            if bytes.is_empty() {
                break;
            }
        }
        for path in ["x.EFT", "x.3DE", "x.Seff"] {
            let _ = read(path, &bytes);
        }
    }
}
