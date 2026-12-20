//! An old client's meshes and effects opened from a small client made here, without a
//! project.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::legacy::Reader;
use studio_formats::sah::{Folder, Sah, SahFile};

use super::{frames, open, open_effect, retexture, set_frame};
use crate::commands::models::Decoded;
use crate::state::AppState;

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u(&mut self, v: u32) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn i(&mut self, v: i32) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        for x in v {
            self.0.extend(x.to_le_bytes());
        }
        self
    }
    fn text(&mut self, t: &[u8]) -> &mut Self {
        self.i(i32::try_from(t.len()).unwrap());
        self.0.extend(t);
        self
    }
    fn face(&mut self) -> &mut Self {
        for i in [0u16, 1, 2] {
            self.0.extend(i.to_le_bytes());
        }
        self
    }
}

const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 2.0, 1.0]];

/// A 333 character mesh: one bone, three vertices, one triangle.
fn character() -> Vec<u8> {
    let mut w = W::default();
    w.i(333).u(1);
    for k in 0..16 {
        w.f(&[if k % 5 == 0 { 1.0 } else { 0.0 }]);
    }
    w.u(3);
    for p in CORNERS {
        w.f(&p).f(&[1.0]).u(0).f(&[0.0, 0.0, -1.0, 0.5, 0.5]);
    }
    w.u(1).face();
    w.0
}

/// A cloak cloth: no prefix, no bones.
fn cloth() -> Vec<u8> {
    let mut w = W::default();
    w.i(0).i(3);
    for p in CORNERS {
        w.f(&p).f(&[1.0]).u(0).f(&[0.0, 0.0, -1.0, 0.5, 0.5]);
    }
    w.i(1).face();
    w.0
}

/// An item mesh that names itself, without frames.
fn item() -> Vec<u8> {
    let mut w = W::default();
    w.u(4);
    w.0.extend(b"b1\0\0");
    w.u(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 0.0, -1.0, 0.5, 0.5]);
    }
    w.u(1).face();
    w.0
}

/// A VANI of one mesh and two frames: vertex k of frame f is at x = f + k.
fn vani() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.0; 4]).f(&[0.0; 6]).i(1).i(2).i(100);
    w.i(0).i(1).face().i(3);
    for f in 0..2 {
        for k in 0..3 {
            w.f(&[(f + k) as f32, 0.0, 1.0, 0.0, 0.0, -1.0])
                .u(0xFFFF_FFFF)
                .f(&[0.0, 0.0]);
        }
    }
    w.f(&[0.0; 6]).i(0);
    w.0
}

/// A VANI of one mesh of three vertices and 5,000 frames, all alike: more frames than a picture plays.
fn vani_of_many_frames() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.0; 4]).f(&[0.0; 6]).i(1).i(5000).i(33);
    w.i(0).i(1).face().i(3);
    for _ in 0..5000 * 3 {
        w.f(&[0.0, 0.0, 1.0, 0.0, 0.0, -1.0])
            .u(0xFFFF_FFFF)
            .f(&[0.0, 0.0]);
    }
    w.f(&[0.0; 6]).i(0);
    w.0
}

/// A VANI without a mesh that says it has as many frames as an `i32` holds: the reader checks the frames of a file
/// only against its meshes, so it reads.
fn vani_of_no_mesh() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.0; 4]).f(&[0.0; 6]).i(0).i(i32::MAX).i(100);
    w.f(&[0.0; 6]).i(0);
    w.0
}

/// An EF3 of one record, naming the mesh `ring.3DE` and the texture `fog.dds`.
fn eft() -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"EF3");
    w.i(1).text(b"ring.3DE\0").i(1).text(b"fog.dds\0");
    // One record: its name, 184 bytes of fields up to its two EF3 words, no keys, four words, one texture.
    w.i(1).text(b"s\0");
    w.0.extend([0; 184]);
    w.i(0).i(0).i(0).f(&[0.0; 4]).i(1).i(0);
    w.i(0);
    w.0
}

/// A 3DE of one triangle and two frames, at keys 0 and 10.
fn three_de() -> Vec<u8> {
    let mut w = W::default();
    w.text(b"fog.dds\0").i(3);
    for p in CORNERS {
        w.f(&p).i(0).f(&[0.5, 0.5]);
    }
    w.i(1).face().i(10).i(2);
    for key in [0, 10] {
        w.i(key);
        for p in CORNERS {
            w.f(&p).f(&[0.0, 1.0]);
        }
    }
    w.0
}

/// A building as a `.wld` places it: an SMOD of one mesh drawn with `wall.tga` (which the client takes as
/// `Entity\Texture\wall.dds`), vertices with normals, colours and UVs, and one collision mesh.
pub(crate) fn smod() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.5, 0.5, 0.0, 1.0]).f(&[0.0; 3]).f(&[1.0, 2.0, 1.0]);
    w.u(1).text(b"wall.tga\0").u(3);
    for p in CORNERS {
        w.f(&p).f(&[0.0, 0.0, -1.0]).u(0xFF80_8080).f(&[0.25, 0.75]);
    }
    w.u(1).face();
    w.f(&[0.0; 3]).f(&[1.0; 3]);
    w.u(1).u(3).f(&CORNERS.concat()).u(1).face();
    w.0
}

/// A dungeon of one node, one object drawn with `wall.tga` and lightmap 0 of 1.
fn dungeon() -> Vec<u8> {
    let mut w = W::default();
    w.f(&[0.0; 3]).f(&[1.0; 3]).u(1);
    let mut name = [0u8; 256];
    name[..8].copy_from_slice(b"wall.tga");
    w.0.extend(name);
    w.i(1).i(1).f(&[0.0; 15]).u(1).u(0).u(1).i(0).u(3);
    for p in CORNERS {
        w.f(&p)
            .f(&[0.0, 1.0, 0.0])
            .u(0xFFFF_FFFF)
            .f(&[0.5, 0.5, 0.125, 0.875]);
    }
    w.u(1).face().u(0);
    w.0.extend([0; 32]);
    w.0
}

/// A format 7 `.Seff` of one group of one emitter drawn with `fog.dds`.
fn seff() -> Vec<u8> {
    let mut w = W::default();
    w.u(7);
    w.0.extend([0; 12]);
    w.i(1).i(0).i(1);
    w.u(10).f(&[1.0]).u(0).u(0).u(1000).f(&[1.0]).u(7);
    for c in "fog.dds".encode_utf16() {
        w.0.extend(c.to_le_bytes());
    }
    w.0.extend([255, 255, 255]);
    w.f(&[0.0; 5]);
    w.0.push(0);
    w.f(&[0.0; 3]).u(0);
    w.0
}

fn folder(name: &[u8], files: Vec<SahFile>, folders: Vec<Folder>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    }
}

/// An Episode 4 client in `dir` with a character mesh, a cloak cloth, a drop item with its texture, a VANI, an EF3 with
/// its mesh and texture, a Seff and a text.
fn client(dir: &Path) -> PathBuf {
    let mut saf = Vec::new();
    let mut file = |name: &[u8], bytes: &[u8]| {
        let offset = saf.len() as u64;
        saf.extend(bytes);
        SahFile {
            name: [name, b"\0"].concat(),
            offset,
            size: u32::try_from(bytes.len()).unwrap(),
            kept: 0,
        }
    };
    let human = folder(
        b"Human",
        vec![file(b"humf_upper.3DC", &character())],
        vec![],
    );
    let cloak = folder(
        b"cloak",
        vec![],
        vec![folder(
            b"Character",
            vec![],
            vec![folder(
                b"Human",
                vec![],
                vec![folder(b"3DC", vec![file(b"Mantle.3DC", &cloth())], vec![])],
            )],
        )],
    );
    let items = folder(
        b"Item",
        vec![],
        vec![
            folder(b"3DO", vec![file(b"b1.3DO", &item())], vec![]),
            folder(b"DDS", vec![file(b"B1.dds", b"DDS ")], vec![]),
        ],
    );
    let tree = folder(
        b"Tree",
        vec![
            file(b"Leaf.VANI", &vani()),
            file(b"None.VANI", &vani_of_no_mesh()),
            file(b"Many.VANI", &vani_of_many_frames()),
        ],
        vec![],
    );
    let building = folder(b"Building", vec![file(b"house.SMOD", &smod())], vec![]);
    let walls = folder(b"Texture", vec![file(b"wall.dds", b"DDS ")], vec![]);
    let cave = folder(
        b"Dungeon",
        vec![file(b"cave.DG", &dungeon())],
        vec![folder(b"cave", vec![file(b"cave_L0.dds", b"DDS ")], vec![])],
    );
    let monster = folder(
        b"Monster",
        vec![file(b"spark.EFT", &eft())],
        vec![folder(b"3DE", vec![file(b"ring.3DE", &three_de())], vec![])],
    );
    let effect = folder(
        b"Effect",
        vec![file(b"Weapon.Seff", &seff())],
        vec![
            monster,
            folder(b"DDS", vec![file(b"fog.dds", b"DDS ")], vec![]),
        ],
    );
    let root = folder(
        b"",
        vec![file(b"readme.txt", b"hello")],
        vec![
            folder(b"Character", vec![], vec![human]),
            cloak,
            items,
            folder(b"Entity", vec![], vec![tree, building, walls]),
            folder(b"World", vec![], vec![cave]),
            effect,
        ],
    );
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root,
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

/// The state with the client open, its id, and the entry named `name` by its id.
fn opened(dir: &Path) -> (AppState, u64, impl Fn(&AppState, &str) -> usize) {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    let sah = client(&dir.join("EP4"));
    let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
    let entry = move |state: &AppState, name: &str| {
        let archive = state.archive(id).unwrap();
        (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(name))
            .unwrap()
    };
    (state, id, entry)
}

#[test]
fn a_clients_meshes_open_by_their_path_and_a_dropped_item_finds_its_texture() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, entry) = opened(dir.path());

    let mesh = open(
        &state,
        id,
        entry(&state, "Character\\Human\\humf_upper.3DC"),
        None,
    )
    .unwrap();
    assert_eq!(
        (mesh.reader, mesh.by_path),
        (Reader::Character, Some(Reader::Character))
    );
    assert_eq!(mesh.info.schema_id, "3DC");
    assert!(mesh.info.layout.contains("333"), "{}", mesh.info.layout);
    assert_eq!((mesh.info.joints, mesh.info.meshes[0].triangles), (1, 1));
    assert!(
        mesh.info
            .notes
            .iter()
            .any(|n| n.contains("names no texture"))
    );

    let cloth = open(
        &state,
        id,
        entry(&state, "cloak\\Character\\Human\\3DC\\Mantle.3DC"),
        None,
    )
    .unwrap();
    assert_eq!(cloth.reader, Reader::Cloth);
    assert!(cloth.info.meshes[0].unlit);

    let drop = open(&state, id, entry(&state, "Item\\3DO\\b1.3DO"), None).unwrap();
    assert_eq!(drop.info.schema_id, "3DO");
    let texture = &drop.info.textures[0];
    assert_eq!(texture.name, "Item\\DDS\\b1.DDS");
    assert_eq!(texture.entry_name.as_deref(), Some("Item\\DDS\\B1.dds"));
    assert_eq!(drop.info.meshes[0].texture, Some(0));
    assert_eq!(state.models().len(), 3, "each opened is a model document");
}

#[test]
fn a_reader_chosen_by_hand_reads_as_the_client_would_or_is_refused_in_its_words() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, entry) = opened(dir.path());
    let mantle = entry(&state, "cloak\\Character\\Human\\3DC\\Mantle.3DC");
    let as_character = open(&state, id, mantle, Some(Reader::Character)).unwrap_err();
    assert!(
        as_character
            .message
            .starts_with("Invalid character asset count/extent at byte 4: count=3"),
        "{}",
        as_character.message
    );
    let text = open(&state, id, entry(&state, "readme.txt"), None).unwrap_err();
    assert!(
        text.message.contains("is not a mesh the client reads"),
        "{}",
        text.message
    );
    let upper = entry(&state, "Character\\Human\\humf_upper.3DC");
    let as_cloth = open(&state, id, upper, Some(Reader::Cloth)).unwrap_err();
    assert!(
        as_cloth
            .message
            .starts_with("The client does not load this cloak cloth"),
        "{}",
        as_cloth.message
    );
    assert!(state.models().is_empty(), "nothing refused is kept");
}

#[test]
fn a_vani_shows_another_frame_and_another_texture_keeps_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, entry) = opened(dir.path());
    let leaf = open(&state, id, entry(&state, "Entity\\Tree\\Leaf.VANI"), None).unwrap();
    assert_eq!(leaf.info.morph.map(|m| m.frame_count), Some(2));
    let model_id = leaf.info.model_id;

    let info = retexture(&state, model_id, "item\\dds\\b1.dds", None).unwrap();
    assert_eq!(
        info.textures[0].entry_name.as_deref(),
        Some("Item\\DDS\\B1.dds")
    );
    assert_eq!(info.meshes[0].texture, Some(0));
    let missing = retexture(&state, model_id, "Item\\DDS\\none.dds", None).unwrap_err();
    assert!(
        missing.message.starts_with("No file Item\\DDS\\none.dds"),
        "{}",
        missing.message
    );

    set_frame(&state, model_id, 1).unwrap();
    let docs = state.models();
    let Decoded::Model(m) = &docs[&model_id].decoded else {
        panic!("a model")
    };
    // Frame 1, vertex 0 is at x = 1; mirrored to right-handed, z = -1.
    assert_eq!(&m.meshes[0].positions[..3], &[1.0, 0.0, -1.0]);
    assert_eq!((m.meshes[0].texture, m.textures.len()), (Some(0), 1));
    drop(docs);
    assert!(
        set_frame(&state, model_id, 2)
            .unwrap_err()
            .message
            .contains("past its 2 frames")
    );
}

#[test]
fn a_vani_gives_all_its_frames_at_once_as_each_frame_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, entry) = opened(dir.path());
    let leaf = open(&state, id, entry(&state, "Entity\\Tree\\Leaf.VANI"), None).unwrap();
    let model_id = leaf.info.model_id;
    let all = frames(&state, model_id).unwrap();
    let word = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
    let float = |at: usize| f32::from_le_bytes(all[at..at + 4].try_into().unwrap());
    // Two frames of 100 ms, one mesh of three vertices.
    assert_eq!([word(0), word(4), word(8), word(12)], [2, 100, 1, 3]);
    // A frame is 9 positions then 9 normals.
    assert_eq!(all.len(), 16 + 2 * 18 * 4);
    for frame in 0..2u32 {
        set_frame(&state, model_id, frame).unwrap();
        let docs = state.models();
        let Decoded::Model(m) = &docs[&model_id].decoded else {
            panic!("a model")
        };
        let from = 16 + frame as usize * 72;
        let got: Vec<f32> = (0..18).map(|k| float(from + k * 4)).collect();
        let want: Vec<f32> = [&m.meshes[0].positions[..], &m.meshes[0].normals[..]].concat();
        assert_eq!(got, want, "frame {frame}");
    }
    // Vertex 0 of frame 1 is at x = 1, mirrored to z = -1; its normal (0, 0, -1) to (0, 0, 1).
    assert_eq!([float(16 + 72), float(16 + 80)], [1.0, -1.0]);
    assert_eq!(float(16 + 72 + 36 + 8), 1.0);

    // A model without frames is refused.
    let still = open(
        &state,
        id,
        entry(&state, "Entity\\Building\\house.SMOD"),
        None,
    )
    .unwrap();
    assert!(
        frames(&state, still.info.model_id)
            .unwrap_err()
            .message
            .contains("no frames")
    );

    // A file without a mesh that says it has 2,147,483,647 frames is refused at once, not read that many times with
    // the models held.
    let none = open(&state, id, entry(&state, "Entity\\Tree\\None.VANI"), None).unwrap();
    assert_eq!(
        none.info.morph.map(|m| m.frame_count),
        Some(i32::MAX as u32)
    );
    let began = std::time::Instant::now();
    let refused = frames(&state, none.info.model_id).unwrap_err();
    assert!(refused.message.contains("no frames"), "{}", refused.message);
    assert!(began.elapsed() < std::time::Duration::from_secs(5));

    // A file of 5,000 frames is refused by its count, after the one read that told it: it stays on its first frame.
    let many = open(&state, id, entry(&state, "Entity\\Tree\\Many.VANI"), None).unwrap();
    assert_eq!(many.info.morph.map(|m| m.frame_count), Some(5000));
    let refused = frames(&state, many.info.model_id).unwrap_err();
    assert_eq!(refused.code, "too_large");
    assert!(
        refused.message.contains("5000 frames"),
        "{}",
        refused.message
    );
}

#[test]
fn a_clients_effects_open_in_the_effect_inspector_with_their_meshes_and_textures_found() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, entry) = opened(dir.path());

    let spark = open_effect(&state, id, entry(&state, "Effect\\Monster\\spark.EFT")).unwrap();
    assert_eq!(
        (spark.schema_id.as_str(), spark.view.as_str()),
        ("EF3", "effect")
    );
    assert!(spark.layout.contains("two more words"), "{}", spark.layout);
    assert_eq!(
        spark.textures[0].entry_name.as_deref(),
        Some("Effect\\DDS\\fog.dds")
    );
    assert_eq!(
        spark.mesh_refs[0].entry_name.as_deref(),
        Some("Effect\\Monster\\3DE\\ring.3DE")
    );

    let ring = open_effect(&state, id, entry(&state, "Effect\\Monster\\3DE\\ring.3DE")).unwrap();
    assert_eq!(ring.schema_id, "3DE");
    assert_eq!(ring.effect_frames, Some(vec![0, 10]));
    assert_eq!(ring.meshes[0].triangles, 1);
    let docs = state.models();
    assert!(
        matches!(
            &docs[&ring.model_id].decoded,
            Decoded::Effect {
                mesh: Some(_),
                file: Some(_),
                ..
            }
        ),
        "model_frame plays its frames from the file kept"
    );
    drop(docs);

    let weapon = open_effect(&state, id, entry(&state, "Effect\\Weapon.Seff")).unwrap();
    assert_eq!(weapon.schema_id, "Seff");
    assert!(weapon.layout.starts_with("format 7"), "{}", weapon.layout);
    assert_eq!(
        weapon.textures[0].entry_name.as_deref(),
        Some("Effect\\DDS\\fog.dds")
    );

    let text = open_effect(&state, id, entry(&state, "readme.txt")).unwrap_err();
    assert!(
        text.message.contains("is not an effect the client reads"),
        "{}",
        text.message
    );
    let mesh = open_effect(&state, id, entry(&state, "Entity\\Tree\\Leaf.VANI")).unwrap_err();
    assert!(
        mesh.message.contains("is not an effect"),
        "{}",
        mesh.message
    );
    assert_eq!(
        state.models().len(),
        3,
        "each effect opened is a document; nothing refused is kept"
    );

    // The effect player closes the mesh it opened: the tab that shows the same file has a document of its own.
    let again = open_effect(&state, id, entry(&state, "Effect\\Monster\\3DE\\ring.3DE")).unwrap();
    assert_ne!(again.model_id, ring.model_id);
}
