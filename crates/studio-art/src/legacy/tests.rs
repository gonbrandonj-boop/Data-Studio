//! The raw mesh readers on synthetic files built to the layouts the client's readers read (each cited in its module).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::model::ModelKind;

/// A file being written, little-endian.
#[derive(Default)]
pub(super) struct W(pub Vec<u8>);

impl W {
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f(&mut self, values: &[f32]) -> &mut Self {
        for v in values {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
        self
    }
    pub fn u16s(&mut self, values: &[u16]) -> &mut Self {
        for v in values {
            self.0.extend_from_slice(&v.to_le_bytes());
        }
        self
    }
    pub fn raw(&mut self, values: &[u8]) -> &mut Self {
        self.0.extend_from_slice(values);
        self
    }
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];

/// A one-triangle character mesh: `first` is the leading word, `three` the 48-byte vertex (else 40).
fn character_file(first: i32, prefix: usize, three: bool) -> Vec<u8> {
    let mut w = W::default();
    w.i32(first).raw(&vec![0xAB; prefix]);
    w.u32(2).f(&IDENTITY).f(&IDENTITY);
    w.u32(3);
    for (i, p) in CORNERS.iter().enumerate() {
        w.f(p);
        if three {
            w.f(&[0.5, 0.25, 0.25]);
        } else {
            w.f(&[0.75]);
        }
        // Bone bytes 1, 0, then a third index naming bone 9: ignored only where its weight is zero (the 40-byte form).
        w.u32(0x0009_0001 | (i as u32) << 24);
        w.f(&[0.0, 0.0, -1.0, i as f32, 1.0]);
    }
    w.u32(1).u16s(&[0, 1, 2]);
    w.0
}

fn refused(result: Result<Opened>) -> String {
    match result {
        Ok(_) => panic!("read where the client refuses"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_333_mesh_reads_one_weight_and_the_second_is_what_is_left() {
    let bytes = character_file(333, 0, false);
    let read = read(Reader::Character, &bytes, false, 0).unwrap();
    let m = &read.model;
    assert_eq!(m.kind, ModelKind::CharacterMesh);
    assert_eq!(m.skeleton.as_ref().unwrap().joints.len(), 2);
    assert_eq!(m.meshes[0].positions, CORNERS.concat());
    let skin = m.meshes[0].skin.as_ref().unwrap();
    assert_eq!(&skin.weights[..4], &[0.75, 0.25, 0.0, 0.0]);
    // The third slot's weight is 0, so its bone byte (9, past the two bones) is never read and becomes 0.
    assert_eq!(&skin.joints[..4], &[1, 0, 0, 0]);
    assert_eq!(m.meshes[0].indices, vec![0, 1, 2]);
    assert_eq!(m.bounds_max, [1.0, 2.0, 0.0]);
    assert!(read.layout.contains("333"), "{}", read.layout);
}

#[test]
fn a_444_mesh_reads_three_weights_and_their_bones() {
    let mut bytes = character_file(444, 0, true);
    let err = refused(read(Reader::Character, &bytes, false, 0));
    assert_eq!(err, "Invalid character vertex bone index");
    // Bone byte 9 has a weight now, so it must name a bone: point it at bone 1.
    for v in 0..3 {
        let at = 4 + 4 + 2 * 64 + 4 + v * 48 + 24;
        bytes[at + 2] = 1;
    }
    let read = read(Reader::Character, &bytes, false, 0).unwrap();
    let skin = read.model.meshes[0].skin.as_ref().unwrap();
    assert_eq!(&skin.weights[..4], &[0.5, 0.25, 0.25, 0.0]);
    assert_eq!(&skin.joints[..4], &[1, 0, 1, 0]);
    assert!(read.layout.contains("444"), "{}", read.layout);
}

#[test]
fn a_leading_word_below_333_is_a_prefix_skipped_before_a_333_mesh() {
    let bytes = character_file(16, 16, false);
    let read = read(Reader::Character, &bytes, false, 0).unwrap();
    assert_eq!(read.model.meshes[0].positions, CORNERS.concat());
    assert!(
        read.layout.contains("after a 16-byte header"),
        "{}",
        read.layout
    );
}

#[test]
fn an_unknown_layout_and_a_broken_mesh_are_refused_with_the_clients_words() {
    let unknown = character_file(500, 0, false);
    assert_eq!(
        refused(read(Reader::Character, &unknown, false, 0)),
        "Unsupported 3DC vertex layout"
    );
    assert_eq!(
        refused(read(Reader::Character, &(-1i32).to_le_bytes(), false, 0)),
        "Invalid 3DC prefix length"
    );
    // A count is held to what is left before anything it counts is read.
    let mut short = character_file(333, 0, false);
    short.truncate(short.len() - 1);
    assert_eq!(
        refused(read(Reader::Character, &short, false, 0)),
        "Invalid character asset count/extent at byte 260: count=1, limit=200000, width=6, remaining=5"
    );
    let mut cut = character_file(16, 16, false);
    cut.truncate(10);
    assert_eq!(
        refused(read(Reader::Character, &cut, false, 0)),
        "Truncated character asset"
    );
    // 300 bones: past the client's 256.
    let mut many = W::default();
    many.i32(333).u32(300).raw(&[0; 64 * 300]);
    assert_eq!(
        refused(read(Reader::Character, &many.0, false, 0)),
        "Invalid character asset count/extent at byte 4: count=300, limit=256, width=64, remaining=19200"
    );
}

#[test]
fn a_cloak_cloth_has_no_skeleton_and_reads_its_own_words() {
    let mut w = W::default();
    w.i32(0).u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.5]).u32(0).f(&[0.0, 1.0, 0.0, 0.0, 0.0]);
    }
    w.u32(1).u16s(&[0, 2, 1]);
    let read = read(Reader::Cloth, &w.0, false, 0).unwrap();
    assert_eq!(read.model.kind, ModelKind::ClothMesh);
    assert!(read.model.meshes[0].unlit && read.model.skeleton.is_none());
    assert_eq!(read.model.meshes[0].indices, vec![0, 2, 1]);
    // An index past the vertices: the client does not check it; the studio cannot draw it.
    let mut bad = w.0.clone();
    let at = bad.len() - 2;
    bad[at] = 7;
    assert!(refused(super::read(Reader::Cloth, &bad, false, 0)).contains("names vertex 7 of 3"));
}

#[test]
fn an_item_mesh_reads_its_name_and_its_frames() {
    let mut w = W::default();
    w.u32(4).raw(b"bow\0").u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0, 0.5, 0.5]);
    }
    w.u32(1).u16s(&[0, 1, 2]);
    let plain = read(Reader::Item, &w.0, false, 0).unwrap();
    assert_eq!(plain.model.kind, ModelKind::AttachmentMesh);
    assert!(plain.model.vertex_animation.is_none());
    w.i32(30).u32(1).i32(0);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 1.0, 0.0]);
    }
    let framed = read(Reader::Item, &w.0, false, 0).unwrap();
    let frames = framed.model.vertex_animation.unwrap();
    assert_eq!((frames.span, frames.frames.len()), (30, 1));
    let mut path = W::default();
    path.u32(5).raw(b"a\\b\0\0");
    assert_eq!(
        refused(read(Reader::Item, &path.0, false, 0)),
        "Character reference must be a safe basename"
    );
}

/// An SMOD with one render mesh and, after its second box, `collision` as given.
fn smod_file(collision: &[u8]) -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.5, 0.5, 0.0, 1.0]).f(&[0.0; 3]).f(&[1.0, 2.0, 0.0]);
    w.u32(1).u32(6).raw(b"a.tga\0").u32(3);
    for p in CORNERS {
        w.f(&p)
            .f(&[0.0, 0.0, -1.0])
            .u32(0xFF80_8080)
            .f(&[f32::NAN, 0.0]);
    }
    w.u32(1).u16s(&[0, 1, 2]);
    w.f(&[0.0; 3]).f(&[1.0; 3]).raw(collision);
    w.0
}

fn one_collision_mesh(lead: u32) -> Vec<u8> {
    let mut w = W::default();
    w.u32(lead)
        .u32(3)
        .f(&CORNERS.concat())
        .u32(1)
        .u16s(&[0, 1, 2]);
    w.0
}

#[test]
fn an_smod_is_read_by_its_episodes_collision_rule_first() {
    // One mesh after a count of 1 reads the same by both rules.
    let one = smod_file(&one_collision_mesh(1));
    let read4 = read(Reader::Static, &one, false, 0).unwrap();
    assert_eq!(read4.model.kind, ModelKind::StaticModel);
    assert_eq!(read4.model.meshes[0].uvs[0], 0.0, "a NaN UV reads as 0");
    assert_eq!(
        read4.model.textures[0].path.as_deref(),
        Some(r"Entity\Texture\a.dds")
    );
    assert!(read4.layout.contains("Episodes 4 to 6"), "{}", read4.layout);
    let read8 = read(Reader::Static, &one, true, 0).unwrap();
    assert!(read8.layout.contains("Episode 8"), "{}", read8.layout);
    // A flag of 5 and one mesh: only Episode 8 reads it; asked as Episode 4-6 first, the other rule reads it and says so.
    let flagged = smod_file(&one_collision_mesh(5));
    let other = read(Reader::Static, &flagged, false, 0).unwrap();
    assert!(other.layout.contains("Episode 8"), "{}", other.layout);
    assert!(
        other
            .model
            .notes
            .iter()
            .any(|n| n.contains("Episodes 4 to 6 refuse"))
    );
    // Bytes after the collision: Episodes 4-6 refuse them, Episode 8 never reads them.
    let mut tail = one_collision_mesh(1);
    tail.push(0);
    let tailed = smod_file(&tail);
    assert!(read(Reader::Static, &tailed, true, 0).is_ok());
    let mut broken = smod_file(&[]);
    broken.truncate(broken.len() - 1);
    assert_eq!(
        refused(read(Reader::Static, &broken, false, 0)),
        format!("Truncated login asset at {}", broken.len() - 3)
    );
}

#[test]
fn an_smods_collision_meshes_are_given_as_stored() {
    // One mesh, by either rule, and by the other rule when the first refuses the file.
    for (lead, episode8) in [(1, false), (1, true), (5, false), (5, true)] {
        let meshes = super::collision(&smod_file(&one_collision_mesh(lead)), episode8).unwrap();
        assert_eq!(meshes.len(), 1, "lead {lead}, Episode 8 {episode8}");
        assert_eq!(meshes[0].positions, CORNERS.concat());
        assert_eq!(meshes[0].indices, [0, 1, 2]);
    }
    // Two meshes after a count of 2 (Episodes 4 to 6); none after a count or a flag of 0.
    let mut two = W::default();
    two.u32(2);
    for _ in 0..2 {
        two.u32(3).f(&CORNERS.concat()).u32(1).u16s(&[2, 1, 0]);
    }
    let meshes = super::collision(&smod_file(&two.0), false).unwrap();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[1].indices, [2, 1, 0]);
    let mut none = W::default();
    none.u32(0);
    assert!(
        super::collision(&smod_file(&none.0), false)
            .unwrap()
            .is_empty()
    );
    assert!(
        super::collision(&smod_file(&none.0), true)
            .unwrap()
            .is_empty()
    );
    // A triangle that names a position its mesh does not hold is left out, and its mesh with it.
    let mut past = W::default();
    past.u32(1)
        .u32(3)
        .f(&CORNERS.concat())
        .u32(1)
        .u16s(&[0, 1, 3]);
    assert!(
        super::collision(&smod_file(&past.0), false)
            .unwrap()
            .is_empty()
    );
    // A file that does not read is refused, as the model is.
    let mut broken = smod_file(&[]);
    broken.truncate(broken.len() - 1);
    assert!(super::collision(&broken, false).is_err());
}

#[test]
fn a_vani_shows_the_frame_asked_for() {
    let mut w = W::default();
    w.f(&[0.0; 4]).f(&[0.0; 6]).i32(1).i32(2).i32(100);
    w.i32(5).raw(b"b.dds").i32(1).u16s(&[0, 1, 2]).i32(3);
    for frame in 0..2 {
        for p in CORNERS {
            w.f(&[p[0] + frame as f32, p[1], p[2]])
                .f(&[0.0; 3])
                .u32(0)
                .f(&[0.0, 0.0]);
        }
    }
    w.f(&[0.0; 6]).i32(0);
    let first = read(Reader::Morph, &w.0, false, 0).unwrap();
    let second = read(Reader::Morph, &w.0, false, 1).unwrap();
    assert_eq!(first.model.kind, ModelKind::MorphModel);
    assert_eq!(second.model.meshes[0].positions[0], 1.0);
    assert_eq!(second.model.morph.unwrap().frame_count, 2);
    assert!(read(Reader::Morph, &w.0, false, 2).is_err());
}

/// Review m-2: counts whose 64-bit product wraps are refused in every build, as the client's wrapped uint64_t check
/// lets the frame budget refuse them; no overflow panic.
#[test]
fn a_vani_whose_counts_overflow_is_refused_without_a_panic() {
    let mut w = W::default();
    w.f(&[0.0; 4]).f(&[0.0; 6]).i32(1).i32(i32::MAX).i32(100);
    w.i32(5).raw(b"b.dds").i32(1).u16s(&[0, 1, 2]).i32(i32::MAX);
    assert!(read(Reader::Morph, &w.0, false, 0).is_err());
}

#[test]
fn a_dungeon_reads_its_octree_and_refuses_a_bad_texture_index() {
    let mut w = W::default();
    w.f(&[0.0; 3]).f(&[1.0; 3]).u32(1);
    let mut name = [0u8; 256];
    name[..5].copy_from_slice(b"w.tga");
    w.raw(&name).i32(1);
    w.i32(1)
        .f(&[0.0; 3])
        .f(&[0.0; 12])
        .u32(1)
        .u32(0)
        .u32(1)
        .i32(0)
        .u32(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0; 3]).u32(0).f(&[0.0; 4]);
    }
    w.u32(1).u16s(&[0, 1, 2]).u32(0).raw(&[0; 32]);
    let read = read(Reader::Dungeon, &w.0, false, 0).unwrap();
    assert_eq!(read.model.kind, ModelKind::Dungeon);
    assert_eq!(read.model.meshes[0].lightmap, Some(0));
    let mut bad = w.0.clone();
    // The object's texture index (after the box, the name, the lightmap count, the root flag, the node's 5 points and
    // the object count).
    let at = 24 + 4 + 256 + 4 + 4 + 60 + 4;
    bad[at] = 1;
    assert_eq!(
        refused(super::read(Reader::Dungeon, &bad, false, 0)),
        "Invalid DG texture index"
    );
}

#[test]
fn the_reader_follows_the_path_as_the_client_does() {
    assert_eq!(
        reader_of(r"Character\Human\3DC\a.3DC"),
        Some(Reader::Character)
    );
    assert_eq!(
        reader_of(r"cloak\Character\Human\3DC\Humf_Mentle_L.3DC"),
        Some(Reader::Cloth)
    );
    assert_eq!(
        reader_of(r"data\cloak\Character\Elf\3DC\Static\x.3dc"),
        Some(Reader::Character)
    );
    assert_eq!(reader_of(r"Item\3DO\01161.3DO"), Some(Reader::Item));
    assert_eq!(reader_of(r"Entity\VAni\w.vani"), Some(Reader::Morph));
    assert_eq!(reader_of(r"World\Dungeon\d.DG"), Some(Reader::Dungeon));
    assert_eq!(reader_of("x.dds"), None);
}

#[test]
fn copy_as_text_lists_every_vertex_and_triangle() {
    let read = read(Reader::Character, &character_file(333, 0, false), false, 0).unwrap();
    let text = dump(&read.model, &read.layout);
    assert!(text.starts_with("CharacterMesh: "));
    assert!(
        text.contains("v 2 0 2 0 n 0 0 -1 uv 2 1 j 1 0 0 w 0.75 0.25 0"),
        "{text}"
    );
    assert!(text.contains("t 0 0 1 2"));
}

#[test]
fn a_meshs_bone_count_is_read_from_its_header_alone_and_refused_as_the_whole_file_is() {
    let head = |f: &[u8]| f[..mesh::HEAD.min(f.len())].to_vec();
    // The longest header: a 332-byte prefix before a 333 mesh.
    for file in [
        character_file(333, 0, false),
        character_file(444, 0, true),
        character_file(16, 16, false),
        character_file(332, 332, false),
    ] {
        assert_eq!(mesh::bones(&head(&file), file.len()).unwrap(), 2);
    }
    let words = |f: &[u8], size: usize| mesh::bones(&head(f), size).unwrap_err().to_string();
    let whole = |f: &[u8]| refused(read(Reader::Character, f, false, 0));
    let mut none = W::default();
    none.i32(333).u32(0).raw(&[0; 64]);
    let mut many = W::default();
    many.i32(333).u32(300).raw(&[0; 64 * 300]);
    let mut cut = character_file(16, 16, false);
    cut.truncate(10);
    let file = character_file(333, 0, false);
    // Too short for its two bones: the count is held to the whole file's size, not to the bytes read.
    let short = &file[..4 + 4 + 2 * 64 - 1];
    for bad in [
        &character_file(500, 0, false)[..],
        &(-1i32).to_le_bytes(),
        &none.0,
        &many.0,
        &cut,
        short,
    ] {
        assert_eq!(words(bad, bad.len()), whole(bad));
    }
    assert_eq!(words(&file, short.len()), whole(short));
    assert_eq!(
        words(&file, 32 * 1024 * 1024 + 1),
        "Character asset exceeds 32 MiB"
    );
}
