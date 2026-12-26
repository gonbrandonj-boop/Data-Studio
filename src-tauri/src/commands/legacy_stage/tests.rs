//! An old client's item and monster pages draw from a small client made here, with no project.
//! The rows of its own `.MON`, `.ITM`, `.MLT` and `.ALT`, posed by their clips, and a clip by itself.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::legacy::Reader;
use studio_formats::sah::{Folder, Sah, SahFile};
use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
use studio_formats::tables::Step;
use studio_formats::tables::looks::{Body, ItemLook};
use studio_formats::tables::session::FieldEdit;
use tauri::async_runtime::block_on;

use super::{clip_poses, collar, icon_png, open_clip, open_parts, pose_parts, pose_steps, target};
use crate::commands::models::Decoded;
use crate::commands::tables::open_table;
use crate::state::AppState;

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u(&mut self, v: u32) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn f(&mut self, v: &[f32]) -> &mut Self {
        for x in v {
            self.0.extend(x.to_le_bytes());
        }
        self
    }
    fn text(&mut self, t: &str) -> &mut Self {
        self.u(u32::try_from(t.len()).unwrap());
        self.0.extend(t.as_bytes());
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
pub(crate) fn character() -> Vec<u8> {
    character_of(1)
}

/// [`character`] with `bones` bones, each at rest; its vertices use the first.
pub(crate) fn character_of(bones: u32) -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(333i32.to_le_bytes());
    w.u(bones);
    for k in 0..16 * bones {
        w.f(&[if k % 5 == 0 { 1.0 } else { 0.0 }]);
    }
    w.u(3);
    for p in CORNERS {
        w.f(&p).f(&[1.0]).u(0).f(&[0.0, 0.0, -1.0, 0.5, 0.5]);
    }
    w.u(1).face();
    w.0
}

/// An item mesh without frames.
pub(crate) fn item_mesh() -> Vec<u8> {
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

/// `Item\01.ITM`: record 0 a mesh of no texture, record 1 the sword with its texture.
pub(crate) fn itm() -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"ITM");
    w.u(2).text("other.3DO").text("sword.3DO");
    w.u(1).text("sword.dds");
    w.u(2);
    for (mesh, texture, alpha) in [(0u32, u32::MAX, 0u32), (1, 0, 1)] {
        w.u(mesh).u(texture).u(0).u(0).u(0).u(alpha);
    }
    w.0
}

/// `Monster\Monster.MON` (MO2): record 0 walks, runs and idles with two parts; record 1 names a clip the client lacks;
/// record 2's part has more bones than its clips; record 3 idles with an `ANI_V8` file.
pub(crate) fn mon() -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"MO2");
    w.u(4);
    type Record<'a> = ([&'a str; 3], &'a [(&'a str, &'a str)]);
    let records: [Record<'_>; 4] = [
        (
            ["w.ANI", "r.ANI", "i.ANI"],
            &[("body.3DC", "mob.dds"), ("head.3DC", "mob.dds")],
        ),
        (["w.ANI", "r.ANI", "gone.ANI"], &[("body.3DC", "mob.dds")]),
        (
            ["w.ANI", "r.ANI", "i.ANI"],
            &[("body.3DC", "mob.dds"), ("big.3DC", "mob.dds")],
        ),
        (["w.ANI", "r.ANI", "v8.ANI"], &[("body.3DC", "mob.dds")]),
    ];
    for ([walk, run, idle], parts) in records {
        w.text("label");
        w.0.push(255);
        for clip in [walk, run, "", "", "", "", idle, "", ""] {
            w.text(clip);
        }
        for _ in 0..8 {
            w.text("");
        }
        w.u(u32::try_from(parts.len()).unwrap());
        for (mesh, texture) in parts {
            w.text(mesh).text(texture);
        }
        w.u(0).u(0);
    }
    w.0
}

/// An `.ANI` without a signature (key offset 2): one root bone at rest, frames 0 to 10, held at `x` along X.
pub(crate) fn clip(x: f32) -> Vec<u8> {
    let mut w = W::default();
    w.u(0).u(10);
    w.0.extend(1u16.to_le_bytes());
    w.u(u32::MAX);
    for k in 0..16 {
        w.f(&[if k % 5 == 0 { 1.0 } else { 0.0 }]);
    }
    w.u(0).u(2);
    w.u(0).f(&[x, 0.0, 0.0]).u(10).f(&[x, 0.0, 0.0]);
    w.0
}

/// `Character\Human\humf_upper.MLT` (ML2): row 0 the upper part, drawn white (no texture).
pub(crate) fn mlt() -> Vec<u8> {
    mlt_of(&["up.3DC", "up2.3DC"])
}

/// A body part list (ML2) whose one row names the first of `meshes`, drawn white.
fn mlt_of(meshes: &[&str]) -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"ML2");
    w.u(u32::try_from(meshes.len()).unwrap());
    for mesh in meshes {
        w.text(mesh);
    }
    w.u(0);
    w.u(1).u(0).u(u32::MAX).u(0);
    w.0
}

/// A body part list (ML2) with the mesh names, the texture names and the rows given: each row's mesh and texture, by
/// their place in the names (`u32::MAX`: none).
pub(crate) fn mlt_rows(meshes: &[&str], textures: &[&str], rows: &[(u32, u32)]) -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"ML2");
    for names in [meshes, textures] {
        w.u(u32::try_from(names.len()).unwrap());
        for name in names {
            w.text(name);
        }
    }
    w.u(u32::try_from(rows.len()).unwrap());
    for (mesh, texture) in rows {
        w.u(*mesh).u(*texture).u(0);
    }
    w.0
}

/// `Character\Human\humf_action.alt` (AL3): action 0 idles, action 1 is empty, action 2 walks with a clip the client
/// lacks.
pub(crate) fn alt() -> Vec<u8> {
    let mut w = W::default();
    w.0.extend(b"AL3");
    w.u(3);
    for clip in ["idle.ANI", "", "walk.ANI"] {
        w.text(clip);
        if !clip.is_empty() {
            w.u(0).u(0).u(0).u(0).u(0).u(0);
        }
    }
    w.0
}

/// `Item\Item.SData` (Episode 6.4, enveloped): type 1, the sword (model 1, icon 6), then a sword of model 7; then type 17,
/// an upper armour of model 0 for Humans and Elves (family 2), worn by Fighters and Archers (jobs 0 and 3). With
/// `costume`, type 150 too: a costume of that model, worn by the same bodies.
pub(crate) fn items(costume: Option<u8>) -> Vec<u8> {
    let record = |kind: u8, id: u8, model: u8| {
        let mut fixed = vec![0u8; EP64_RECORD];
        (fixed[0], fixed[1], fixed[2], fixed[3], fixed[4]) = (kind, id, model, 6, 5);
        if kind == 17 || kind == 150 {
            (fixed[6], fixed[7], fixed[10]) = (2, 1, 1);
        }
        ItemRecord {
            texts: [b"Langschwert\0".to_vec(), Vec::new()],
            fixed,
        }
    };
    // A record's type is its group's place (`ItemFile::keyed`).
    let mut groups: Vec<_> = (0..costume.map_or(17, |_| 150))
        .map(|_| Vec::new())
        .collect();
    groups[0] = vec![record(1, 1, 1), record(1, 2, 7)];
    groups[16] = vec![record(17, 1, 0)];
    if let Some(model) = costume {
        groups[149] = vec![record(150, 1, model)];
    }
    let file = ItemFile {
        record: EP64_RECORD,
        groups,
    };
    envelope::seal(&file.write()).unwrap()
}

/// `BinarySData\DBWeaponSkinData.SData` as Episode 8 keeps it (raw): skin 263 on weapon type 1 draws record 1 for the
/// Alliance of Light and the weapon's own for the Union of Fury.
pub(crate) fn weapon_skins() -> Vec<u8> {
    let mut out = vec![0u8; 128];
    let columns = ["skin", "type", "weapon", "weapon1"];
    out.extend((columns.len() as u32).to_le_bytes());
    for c in columns {
        out.push(c.len() as u8);
        out.extend(c.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend(1u32.to_le_bytes());
    out.extend([263i64, 1, 1, 0].iter().flat_map(|v| v.to_le_bytes()));
    out
}

/// `Monster\Monster.SData`: monster 0 draws record 0, monster 1 record 1.
pub(crate) fn monsters() -> Vec<u8> {
    let monster = |model: u16| {
        let mut tail = [0u8; TAIL];
        tail[..2].copy_from_slice(&model.to_le_bytes());
        tail[2] = 1;
        MonsterRecord {
            name: b"Wolf".to_vec(),
            tail,
        }
    };
    let file = MonsterFile {
        monsters: vec![monster(0), monster(1)],
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

/// An uncompressed 32-bit TGA, top-left origin: no magic, as the client's icon atlases.
pub(crate) fn tga(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b.extend_from_slice(&[32, 0x28]);
    b.resize(18 + 4 * usize::from(w) * usize::from(h), 0x80);
    b
}

struct Tree<'a>(&'a str, Vec<(&'a str, Vec<u8>)>, Vec<Tree<'a>>);

impl<'a> Tree<'a> {
    /// The file at `path` of the tree more, its folders made where there are none.
    fn put(&mut self, path: &'a str, bytes: Vec<u8>) {
        match path.split_once('\\') {
            None => self.1.push((path, bytes)),
            Some((folder, rest)) => {
                let at = match self.2.iter().position(|t| t.0.eq_ignore_ascii_case(folder)) {
                    Some(at) => at,
                    None => {
                        self.2.push(Tree(folder, Vec::new(), Vec::new()));
                        self.2.len() - 1
                    }
                };
                self.2[at].put(rest, bytes);
            }
        }
    }
}

fn folder(saf: &mut Vec<u8>, Tree(name, files, folders): Tree<'_>) -> Folder {
    let files = files
        .into_iter()
        .map(|(n, bytes)| {
            let offset = saf.len() as u64;
            saf.extend(&bytes);
            SahFile {
                name: [n.as_bytes(), b"\0"].concat(),
                offset,
                size: u32::try_from(bytes.len()).unwrap(),
                kept: 0,
            }
        })
        .collect();
    Folder {
        name: [name.as_bytes(), b"\0"].concat(),
        files,
        folders: folders.into_iter().map(|f| folder(saf, f)).collect(),
    }
}

/// An Episode 4 client in `dir`: the item and monster tables, every file they name but `gone.ANI`, the first weapon
/// icon atlas, and a body's upper part list and action list with every file they name but `walk.ANI`.
fn client(dir: &Path) -> PathBuf {
    client_with(dir, None, Vec::new())
}

/// [`client`] with a costume item of model `costume` in its item table and the files `more`, each at its path.
fn client_with(dir: &Path, costume: Option<u8>, more: Vec<(&str, Vec<u8>)>) -> PathBuf {
    let leaf = |name, files| Tree(name, files, Vec::new());
    let mut tree = Tree(
        "",
        Vec::new(),
        vec![
            Tree(
                "Item",
                vec![("Item.SData", items(costume)), ("01.ITM", itm())],
                vec![
                    leaf("3DO", vec![("sword.3DO", item_mesh())]),
                    leaf("DDS", vec![("sword.dds", b"DDS ".to_vec())]),
                ],
            ),
            Tree(
                "Monster",
                vec![("Monster.SData", monsters()), ("Monster.MON", mon())],
                vec![
                    leaf(
                        "3DC",
                        vec![
                            ("body.3DC", character()),
                            ("head.3DC", character()),
                            ("big.3DC", character_of(2)),
                        ],
                    ),
                    leaf("DDS", vec![("mob.dds", b"DDS ".to_vec())]),
                    leaf(
                        "ANI",
                        vec![
                            ("w.ANI", clip(0.0)),
                            ("r.ANI", clip(0.0)),
                            ("i.ANI", clip(5.0)),
                            ("v8.ANI", b"ANI_V8\0\0\0\0".to_vec()),
                        ],
                    ),
                ],
            ),
            Tree(
                "Character",
                Vec::new(),
                vec![
                    // A face and hair list too (the hair's mesh is not in the client), no hand, lower, foot or
                    // helmet list; an Elf Archer's upper list alone.
                    Tree(
                        "Human",
                        vec![
                            ("humf_upper.MLT", mlt()),
                            ("humf_face.MLT", mlt_of(&["face.3DC"])),
                            ("humf_hair.MLT", mlt_of(&["hair.3DC"])),
                            ("humf_action.alt", alt()),
                        ],
                        vec![
                            leaf(
                                "3DC",
                                vec![
                                    ("up.3DC", character()),
                                    ("up2.3DC", character()),
                                    ("face.3DC", character()),
                                ],
                            ),
                            leaf("ANI", vec![("idle.ANI", clip(5.0))]),
                        ],
                    ),
                    Tree(
                        "Elf",
                        vec![("elmr_upper.MLT", mlt_of(&["el.3DC"]))],
                        vec![leaf("3DC", vec![("el.3DC", character())])],
                    ),
                ],
            ),
            leaf(
                "BinarySData",
                vec![("DBWeaponSkinData.SData", weapon_skins())],
            ),
            Tree(
                "interface",
                Vec::new(),
                vec![
                    leaf("icon", vec![("01.dds", tga(4, 2))]),
                    leaf(
                        "NpcFace",
                        vec![
                            ("38.tga", tga(3, 2)),
                            ("7.TGA", tga(2, 2)),
                            ("7 .tga", tga(2, 2)),
                            ("9.dds", tga(2, 2)),
                            ("frame.tga", tga(2, 2)),
                        ],
                    ),
                ],
            ),
        ],
    );
    for (path, bytes) in more {
        tree.put(path, bytes);
    }
    let mut saf = Vec::new();
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(&mut saf, tree),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

/// The client's folder, with sizes and times.
fn listing(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let meta = e.as_ref().unwrap().metadata().unwrap();
            (e.unwrap().path(), meta.len(), meta.modified().ok())
        })
        .collect();
    out.sort();
    out
}

pub(crate) struct Opened {
    pub(crate) state: AppState,
    pub(crate) id: u64,
    _dir: tempfile::TempDir,
}

impl Opened {
    pub(crate) fn new() -> Self {
        Self::with(None, Vec::new())
    }

    /// The small client with a costume item (type 150) of model `costume` and the files `more`, each at its path.
    pub(crate) fn with(costume: Option<u8>, more: Vec<(&str, Vec<u8>)>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(dir.path().join("profile"));
        let sah = client_with(&dir.path().join("EP4"), costume, more);
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        Self {
            state,
            id,
            _dir: dir,
        }
    }

    /// The table `path` of the client, opened as the table editor opens it.
    pub(crate) fn table(&self, path: &str) -> u64 {
        let archive = self.state.archive(self.id).unwrap();
        let entry = (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(path))
            .unwrap();
        block_on(open_table(&self.state, self.id, entry))
            .unwrap()
            .table_id
    }
}

pub(crate) fn list(name: &str) -> Vec<Step> {
    vec![Step::Field(name.to_owned())]
}

#[test]
fn an_old_clients_weapon_row_draws_its_3do_from_the_client_with_no_project() {
    let o = Opened::new();
    let before = listing(&o._dir.path().join("EP4"));
    let table = o.table(r"Item\Item.SData");
    assert!(o.state.project().is_err());
    let t = target(&o.state, table, &list("items"), 0, &[], None).unwrap();
    assert_eq!((t.archive_id, t.kind, t.alpha), (o.id, "held", Some(1)));
    assert!(t.title.ends_with(r"Item\3DO\sword.3DO"), "{}", t.title);
    assert_eq!(t.parts.len(), 1);
    assert_eq!(t.parts[0].reader, Reader::Item);
    assert_eq!(t.parts[0].texture.as_deref(), Some(r"Item\DDS\sword.dds"));

    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    assert_eq!(info.meshes.len(), 1);
    assert_eq!(info.textures.len(), 1);
    assert!(
        info.textures[0]
            .entry_name
            .as_deref()
            .is_some_and(|n| n.ends_with(r"Item\DDS\sword.dds")),
        "{:?}",
        info.textures[0].entry_name
    );
    assert_eq!(listing(&o._dir.path().join("EP4")), before);
}

#[test]
fn a_draft_value_is_drawn_and_a_model_the_client_lacks_says_why_in_words() {
    let o = Opened::new();
    let table = o.table(r"Item\Item.SData");
    // The second sword's model 7 is past Item\01.ITM.
    let e = target(&o.state, table, &list("items"), 1, &[], None).unwrap_err();
    assert!(e.message.starts_with("Not drawn: "), "{}", e.message);
    assert!(e.message.contains("model 7"), "{}", e.message);
    // Typed back to model 1, the draft draws the sword before it is written.
    let model = [Step::Field("model".to_owned())];
    let draft = [FieldEdit {
        path: model.to_vec(),
        text: "1".to_owned(),
    }];
    let t = target(&o.state, table, &list("items"), 1, &draft, None).unwrap();
    assert!(t.title.ends_with(r"Item\3DO\sword.3DO"), "{}", t.title);
}

#[test]
fn an_old_clients_monster_row_draws_every_part_of_its_record_and_needs_every_clip() {
    let o = Opened::new();
    let table = o.table(r"Monster\Monster.SData");
    let t = target(&o.state, table, &list("monsters"), 0, &[], None).unwrap();
    assert_eq!((t.kind, t.alpha), ("monster", None));
    let meshes: Vec<_> = t
        .parts
        .iter()
        .map(|p| (p.mesh.as_str(), p.reader))
        .collect();
    assert_eq!(
        meshes,
        [
            (r"Monster\3DC\body.3DC", Reader::Character),
            (r"Monster\3DC\head.3DC", Reader::Character)
        ]
    );
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    assert_eq!(info.meshes.len(), 2);
    // One texture for both parts.
    assert_eq!(info.textures.len(), 1);

    let e = target(&o.state, table, &list("monsters"), 1, &[], None).unwrap_err();
    assert!(e.message.contains(r"Monster\ANI\gone.ANI"), "{}", e.message);
}

#[test]
fn parts_the_page_sends_back_are_checked_against_the_client() {
    let o = Opened::new();
    let table = o.table(r"Item\Item.SData");
    let mut parts = target(&o.state, table, &list("items"), 0, &[], None)
        .unwrap()
        .parts;
    parts[0].reader = Reader::Character;
    let e = open_parts(&o.state, o.id, &parts).unwrap_err();
    assert!(
        e.message.contains("no mesh an old client reads"),
        "{}",
        e.message
    );
    parts[0].reader = Reader::Item;
    parts[0].mesh = r"Item\3DO\gone.3DO".to_owned();
    let e = open_parts(&o.state, o.id, &parts).unwrap_err();
    assert!(e.message.contains("not in this client"), "{}", e.message);
    // The client draws at most 10 parts.
    let eleven = vec![
        target(&o.state, table, &list("items"), 0, &[], None)
            .unwrap()
            .parts[0]
            .clone();
        11
    ];
    let e = open_parts(&o.state, o.id, &eleven).unwrap_err();
    assert!(e.message.contains("more than the 10"), "{}", e.message);
}

#[test]
fn an_item_icon_is_read_from_the_clients_own_atlas() {
    let o = Opened::new();
    let png = icon_png(&o.state, o.id, "01.dds", None).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let be = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    assert_eq!((be(16), be(20)), (4, 2));
    // The fallback is read when the file is not there.
    assert!(icon_png(&o.state, o.id, "02.dds", Some("01.dds")).is_ok());
    let e = icon_png(&o.state, o.id, "02.dds", None).unwrap_err();
    assert_eq!(e.code, "not_found");
    assert!(
        e.message
            .contains(r"interface\icon\02.dds is not in this client"),
        "{}",
        e.message
    );
    for path in [
        r"..\..\Item\Item.SData",
        "..",
        "",
        "a/01.dds",
        r"a\01.dds",
        "c:01.dds",
    ] {
        for (file, fallback) in [(path, None), ("01.dds", Some(path))] {
            let e = icon_png(&o.state, o.id, file, fallback).unwrap_err();
            assert_eq!(e.code, "invalid_input", "{path}");
        }
    }
}

/// Mesh `mesh`'s positions in the model document `id`.
pub(crate) fn positions(state: &AppState, id: u64, mesh: usize) -> Vec<f32> {
    match &state.models()[&id].decoded {
        Decoded::Model(m) => m.meshes[mesh].positions.clone(),
        _ => panic!("not a model"),
    }
}

#[test]
fn an_old_clients_own_mon_row_draws_its_record_and_its_clips_pose_it() {
    let o = Opened::new();
    let table = o.table(r"Monster\Monster.MON");
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!((t.kind, t.alpha, t.worn), ("monster", None, false));
    assert_eq!(t.parts.len(), 2);
    assert_eq!(
        t.clips,
        [
            r"Monster\ANI\i.ANI",
            r"Monster\ANI\w.ANI",
            r"Monster\ANI\r.ANI"
        ]
    );
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    let stored = positions(&o.state, info.model_id, 0);
    // The idle clip holds the bone 5 along X: every vertex moves so.
    let length = pose_parts(
        &o.state,
        info.model_id,
        o.id,
        &t.parts,
        &t.clips[0],
        0.0,
        t.worn,
    )
    .unwrap();
    assert!((length - 10.0 / 30.0).abs() < 1e-6, "{length}");
    let posed = positions(&o.state, info.model_id, 0);
    for (a, b) in stored.chunks(3).zip(posed.chunks(3)) {
        assert!(
            (b[0] - a[0] - 5.0).abs() < 1e-5 && b[1] == a[1] && b[2] == a[2],
            "{a:?} {b:?}"
        );
    }
    // All the idle clip's poses at once: its 10 frames, one pose a frame, each as the pose asked alone.
    let all = clip_poses(&o.state, o.id, &t.parts, &t.clips[0], 48).unwrap();
    let word = |at: usize| u32::from_le_bytes(all[at..at + 4].try_into().unwrap());
    let meshes = word(12) as usize;
    assert_eq!([word(0), word(4), word(8)], [10, 10, 1]);
    assert_eq!(meshes, 2, "one mesh a part");
    let vertices: Vec<usize> = (0..meshes).map(|k| word(16 + k * 4) as usize).collect();
    let head = 16 + meshes * 4;
    let pose_bytes: usize = vertices.iter().map(|v| v * 24).sum();
    assert_eq!(all.len(), head + 10 * pose_bytes);
    for frame in [0usize, 7] {
        pose_parts(
            &o.state,
            info.model_id,
            o.id,
            &t.parts,
            &t.clips[0],
            frame as f32 / 30.0,
            t.worn,
        )
        .unwrap();
        let alone = positions(&o.state, info.model_id, 0);
        let from = head + frame * pose_bytes;
        let got: Vec<f32> = all[from..from + vertices[0] * 12]
            .chunks(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!(got, alone, "frame {frame}");
    }
    // Fewer poses than frames: every third frame of the ten, four of them.
    let few = clip_poses(&o.state, o.id, &t.parts, &t.clips[0], 4).unwrap();
    let word = |at: usize| u32::from_le_bytes(few[at..at + 4].try_into().unwrap());
    assert_eq!([word(0), word(4), word(8)], [4, 10, 3]);
    assert_eq!(few.len(), head + 4 * pose_bytes);
    assert_eq!(
        pose_steps(0, 48),
        (1, 1),
        "a clip of one frame has the one pose"
    );
    assert_eq!(pose_steps(96, 48), (48, 2));
    assert_eq!(pose_steps(97, 48), (33, 3));
    // The walk clip holds it at rest again.
    pose_parts(
        &o.state,
        info.model_id,
        o.id,
        &t.parts,
        &t.clips[1],
        0.2,
        t.worn,
    )
    .unwrap();
    assert_eq!(positions(&o.state, info.model_id, 0), stored);
    // Record 1 names a clip the client lacks: the game draws nothing.
    let e = target(&o.state, table, &list("records"), 1, &[], None).unwrap_err();
    assert!(e.message.contains(r"Monster\ANI\gone.ANI"), "{}", e.message);
}

#[test]
fn an_old_clients_own_itm_row_is_held_and_unmoved() {
    let o = Opened::new();
    let table = o.table(r"Item\01.ITM");
    let t = target(&o.state, table, &list("entries"), 1, &[], None).unwrap();
    assert_eq!((t.kind, t.alpha, t.worn), ("held", Some(1), false));
    assert!(t.title.ends_with(r"Item\3DO\sword.3DO"), "{}", t.title);
    assert!(t.clips.is_empty());
    assert_eq!(t.parts[0].texture.as_deref(), Some(r"Item\DDS\sword.dds"));
}

#[test]
fn an_old_clients_own_mlt_row_is_worn_and_moved_by_its_bodys_actions() {
    let o = Opened::new();
    let table = o.table(r"Character\Human\humf_upper.MLT");
    let t = target(&o.state, table, &list("entries"), 0, &[], None).unwrap();
    // On the whole body (each part keeps its alpha byte); the list's own body, so none is offered.
    assert_eq!((t.kind, t.alpha, t.worn), ("armour", None, true));
    assert!(t.look.is_none() && t.bodies.is_empty());
    assert_eq!(t.parts[0].mesh, r"Character\Human\3DC\up.3DC");
    assert_eq!(t.clips, [r"Character\Human\ANI\idle.ANI"]);
    // The walk clip is not in this client: the part still draws, and the note says the game would draw no body.
    assert!(
        t.notes
            .iter()
            .any(|n| n.contains(r"Character\Human\ANI\walk.ANI")
                && n.contains("the game draws no body")),
        "{:?}",
        t.notes
    );
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    let stored = positions(&o.state, info.model_id, 0);
    pose_parts(
        &o.state,
        info.model_id,
        o.id,
        &t.parts,
        &t.clips[0],
        0.0,
        t.worn,
    )
    .unwrap();
    let posed = positions(&o.state, info.model_id, 0);
    assert!(
        (posed[0] - stored[0] - 5.0).abs() < 1e-5,
        "{stored:?} {posed:?}"
    );
}

#[test]
fn an_old_clients_alt_row_is_its_clip_which_opens_with_its_key_offset() {
    let o = Opened::new();
    let before = listing(&o._dir.path().join("EP4"));
    let table = o.table(r"Character\Human\humf_action.alt");
    let t = target(&o.state, table, &list("actions"), 0, &[], None).unwrap();
    assert_eq!(t.kind, "clip");
    assert!(t.parts.is_empty());
    assert!(
        t.title.ends_with(r"Character\Human\ANI\idle.ANI"),
        "{}",
        t.title
    );
    let info = open_clip(&o.state, o.id, t.entry).unwrap();
    assert_eq!(
        (info.view.as_str(), info.schema_id.as_str()),
        ("animation", "ANI")
    );
    assert_eq!(info.layout, "no signature (key offset 2)");
    assert_eq!(info.joints, 1);
    // An empty action, and an action whose clip the client lacks, say why.
    let e = target(&o.state, table, &list("actions"), 1, &[], None).unwrap_err();
    assert!(
        e.message.contains("does not have this action"),
        "{}",
        e.message
    );
    let e = target(&o.state, table, &list("actions"), 2, &[], None).unwrap_err();
    assert_eq!(
        e.message,
        r"Not drawn: Character\Human\ANI\walk.ANI is not in this client."
    );
    assert_eq!(listing(&o._dir.path().join("EP4")), before);
}

/// Episode 8 plays the clips of an `.ALT` from `ANI6` when the CONFIG.INI beside data.sah says ANIMATIONS=1 (ps0032
/// 0x50910f, 0x40891d); without it, or in an older client, from `ANI`. A file missing there is not looked for elsewhere.
#[test]
fn an_episode_8_clients_config_ini_says_which_folder_its_bodies_clips_come_from() {
    let opened = |version: u32, config: Option<&str>| {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(dir.path().join("profile"));
        let sah = client(&dir.path().join("client"));
        let mut index = Sah::read(&sah).unwrap();
        index.version = version;
        let folders = &mut index.root.folders[2].folders[0].folders;
        let mut six = folders[1].clone();
        assert_eq!(six.name, b"ANI\0");
        six.name = b"ANI6\0".to_vec();
        folders.push(six);
        std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
        if let Some(text) = config {
            std::fs::write(sah.with_file_name("CONFIG.INI"), text).unwrap();
        }
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        Opened {
            state,
            id,
            _dir: dir,
        }
    };
    let on = Some("[VIDEO]\r\nANIMATIONS=0\r\n[Advanced]\r\nanimations = 1 \r\n");
    for (version, config, folder) in [
        (1, on, "ANI6"),
        (1, Some("[ADVANCED]\r\nANIMATIONS=2\r\n"), "ANI"),
        (1, Some("[VIDEO]\r\nANIMATIONS=1\r\n"), "ANI"),
        (1, None, "ANI"),
        (0, on, "ANI"),
    ] {
        let o = opened(version, config);
        let (idle, walk) = (
            format!(r"Character\Human\{folder}\idle.ANI"),
            format!(r"Character\Human\{folder}\walk.ANI"),
        );
        let table = o.table(r"Character\Human\humf_upper.MLT");
        let worn = target(&o.state, table, &list("entries"), 0, &[], None).unwrap();
        assert_eq!(worn.clips, [&*idle], "{version} {config:?}");
        assert!(worn.notes.iter().any(|n| n.contains(&walk)));
        let table = o.table(r"Character\Human\humf_action.alt");
        let clip = target(&o.state, table, &list("actions"), 0, &[], None).unwrap();
        assert!(clip.title.ends_with(&idle), "{}", clip.title);
        let gone = target(&o.state, table, &list("actions"), 2, &[], None).unwrap_err();
        assert!(gone.message.contains(&walk), "{}", gone.message);
        // The stage and the clip's own page say which folder the game takes, in an Episode 8 client.
        let says =
            format!(r"the game plays the clips of a character from Character\Human\{folder}.");
        let told = |notes: &[String]| notes.iter().any(|n| n.contains(&says));
        let played = open_clip(&o.state, o.id, clip.entry).unwrap().notes;
        assert_eq!(told(&worn.notes), version == 1, "{:?}", worn.notes);
        assert_eq!(told(&played), version == 1, "{played:?}");
        // A monster's clips are always in ANI.
        let table = o.table(r"Monster\Monster.MON");
        let monster = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
        assert!(monster.clips.iter().all(|c| c.starts_with(r"Monster\ANI\")));
    }
}

/// On the real Episode 8 client (`STUDIO_LEGACY_SAMPLES`), whose CONFIG.INI has ANIMATIONS=1: the first clips of a
/// body of each race are taken from `ANI6` and open there; the Tyro's, which has no `ANI6`, from `ANI`. Read only.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_episode_8_client_plays_its_bodies_clips_from_ani6() {
    let Some(samples) = crate::legacy::real_tests::samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: no real client is looked at");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(dir.path().join("profile"));
    let sah = samples.join("EP8").join("data.sah");
    let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
    let o = Opened {
        state,
        id,
        _dir: dir,
    };
    let pack = &o.state.archive(id).unwrap().pack;
    let lists: Vec<String> = (0..pack.entries().len())
        .map(|at| pack.display_name(at))
        .filter(|name| name.to_ascii_lowercase().ends_with("_action.alt"))
        .collect();
    for (body, folder) in [
        ("humf", "ANI6"),
        ("elmm", "ANI6"),
        ("demf", "ANI6"),
        ("vimm", "ANI6"),
        ("tyro", "ANI"),
    ] {
        let of = format!(r"\{body}_action.alt");
        let path = lists.iter().find(|p| p.to_ascii_lowercase().ends_with(&of));
        let table = o.table(path.unwrap());
        let from = format!(r"\{folder}\").to_ascii_lowercase();
        let mut opened = 0;
        for row in 0..5 {
            match target(&o.state, table, &list("actions"), row, &[], None) {
                Ok(clip) => {
                    eprintln!("{} row {row}: {}", path.unwrap(), clip.title);
                    assert!(clip.title.to_ascii_lowercase().contains(&from));
                    open_clip(&o.state, o.id, clip.entry).unwrap();
                    opened += 1;
                }
                Err(e) => eprintln!("{} row {row}: {}", path.unwrap(), e.message),
            }
        }
        assert!(opened > 0, "{body}");
    }
}

#[test]
fn a_clip_that_is_not_one_and_parts_of_another_model_are_refused() {
    let o = Opened::new();
    let archive = o.state.archive(o.id).unwrap();
    let entry = |path: &str| {
        (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(path))
            .unwrap()
    };
    // Episode 6's two ANI_V8 files: flagged, never read as a clip.
    let e = open_clip(&o.state, o.id, entry(r"Monster\ANI\v8.ANI")).unwrap_err();
    assert!(e.message.contains("ANI_V8"), "{}", e.message);
    let e = open_clip(&o.state, o.id, entry(r"Item\3DO\sword.3DO")).unwrap_err();
    assert_eq!(e.code, "invalid_input");
    let mon = o.table(r"Monster\Monster.MON");
    let t = target(&o.state, mon, &list("records"), 0, &[], None).unwrap();
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    let pose = |parts: &[studio_formats::legacy::looks::Part], clip: &str, id: u64| {
        pose_parts(&o.state, id, o.id, parts, clip, 0.0, false)
            .unwrap_err()
            .message
    };
    let sword = target(
        &o.state,
        o.table(r"Item\01.ITM"),
        &list("entries"),
        1,
        &[],
        None,
    )
    .unwrap();
    assert!(pose(&sword.parts, &t.clips[0], info.model_id).contains("not the ones"));
    assert!(pose(&t.parts, r"Item\3DO\sword.3DO", info.model_id).contains(r"Item\3DO\sword.3DO"));
    assert!(pose(&t.parts, r"Monster\ANI\gone.ANI", info.model_id).contains("not in this client"));
    let clip = open_clip(&o.state, o.id, entry(r"Monster\ANI\i.ANI")).unwrap();
    assert!(pose(&t.parts, &t.clips[0], clip.model_id).contains("not the parts"));
    // The stored model is left as it was.
    assert_eq!(o.state.models().len(), 2);
}

#[test]
fn a_record_whose_clip_has_fewer_bones_than_a_part_is_refused_when_its_row_opens() {
    let o = Opened::new();
    let before = listing(&o._dir.path().join("EP4"));
    let table = o.table(r"Monster\Monster.MON");
    // big.3DC has 2 bones and each clip moves 1: the client's words, the files named.
    let e = target(&o.state, table, &list("records"), 2, &[], None).unwrap_err();
    assert_eq!(
        e.message,
        concat!(
            r"Not drawn: Monster\ANI\i.ANI moves 1 of the 2 bones of Monster\3DC\big.3DC: ",
            "Entity animation has fewer bones than its mesh."
        )
    );
    // A clip refused by its header refuses its record, as the client's load does.
    let e = target(&o.state, table, &list("records"), 3, &[], None).unwrap_err();
    assert!(
        e.message
            .starts_with(r"Not drawn: Entity animation Monster\ANI\v8.ANI: ANI_V8"),
        "{}",
        e.message
    );
    // Its bones fit: drawn.
    assert!(target(&o.state, table, &list("records"), 0, &[], None).is_ok());
    assert_eq!(listing(&o._dir.path().join("EP4")), before);
}

// ---- an old client's armour on a whole character ---------------------------------------------------------------

#[test]
fn an_old_clients_armour_row_is_drawn_on_a_whole_character_posed_by_its_idle_clip() {
    let o = Opened::new();
    let before = listing(&o._dir.path().join("EP4"));
    let table = o.table(r"Item\Item.SData");
    let t = target(&o.state, table, &list("items"), 2, &[], None).unwrap();
    assert_eq!((t.kind, t.alpha, t.worn), ("armour", None, true));
    // Row 0 of every other part and face 0, with the hair; this client has no
    // hand, lower, foot or helmet list, and not the hair's mesh: each left out, as the client leaves it out.
    let meshes: Vec<_> = t.parts.iter().map(|p| p.mesh.as_str()).collect();
    assert_eq!(
        meshes,
        [
            r"Character\Human\3DC\up.3DC",
            r"Character\Human\3DC\face.3DC"
        ]
    );
    assert!(
        t.notes
            .iter()
            .any(|n| n.contains(r"Character\Human\3DC\hair.3DC is not in this client")),
        "{:?}",
        t.notes
    );
    // Shown first on the first class that may wear it; offered on each body that may (`Body::may_wear`).
    let body = |race, job, sex| Body { race, job, sex };
    let (look, first) = t.look.unwrap();
    assert_eq!(look, ItemLook::Armour { part: 0, model: 0 });
    assert_eq!(first, body(0, 0, 0));
    assert_eq!(
        t.bodies,
        [body(0, 0, 0), body(0, 0, 1), body(1, 3, 0), body(1, 3, 1)]
    );
    // Posed by the body's idle clip, every part.
    assert_eq!(t.clips[0], r"Character\Human\ANI\idle.ANI");
    let info = open_parts(&o.state, o.id, &t.parts).unwrap();
    assert_eq!(info.meshes.len(), 2);
    let stored = positions(&o.state, info.model_id, 1);
    pose_parts(
        &o.state,
        info.model_id,
        o.id,
        &t.parts,
        &t.clips[0],
        0.0,
        t.worn,
    )
    .unwrap();
    let posed = positions(&o.state, info.model_id, 1);
    assert!(
        (posed[0] - stored[0] - 5.0).abs() < 1e-5,
        "{stored:?} {posed:?}"
    );
    // The body the page picks: an Elf Archer's list.
    let elf = target(&o.state, table, &list("items"), 2, &[], Some(body(1, 3, 0))).unwrap();
    assert_eq!(elf.parts[0].mesh, r"Character\Elf\3DC\el.3DC");
    assert_eq!(elf.look.unwrap().1, body(1, 3, 0));
    assert!(
        elf.notes.iter().all(|n| !n.contains("cannot wear")),
        "{:?}",
        elf.notes
    );
    // Any body is offered; one the game lets not wear the item is drawn as
    // picked (a Human Warrior's list here), and its words say so, with the bodies that may wear it kept.
    let warrior = target(&o.state, table, &list("items"), 2, &[], Some(body(0, 1, 0))).unwrap();
    assert_eq!(warrior.look.unwrap().1, body(0, 1, 0));
    assert!(
        warrior
            .notes
            .iter()
            .any(|n| n.contains("cannot wear this item")),
        "{:?}",
        warrior.notes
    );
    assert_eq!(warrior.bodies.len(), 4);
    // A body this client has no list for: refused in words, the body picked kept.
    let vail = target(&o.state, table, &list("items"), 2, &[], Some(body(2, 4, 1))).unwrap();
    assert_eq!(vail.look.unwrap().1, body(2, 4, 1));
    let refused = vail.refused.unwrap_or_default();
    assert!(refused.contains("cannot wear this item"), "{refused}");
    assert_eq!(listing(&o._dir.path().join("EP4")), before);
}

#[test]
fn the_rows_own_part_missing_is_refused_with_its_bodies_kept_and_a_draft_of_a_part_list_is_drawn() {
    let o = Opened::new();
    let items = o.table(r"Item\Item.SData");
    let model = [Step::Field("model".to_owned())];
    let draft = |field: &[Step], text: &str| {
        [FieldEdit {
            path: field.to_vec(),
            text: text.to_owned(),
        }]
    };
    // The body refuses it, in words, and the item keeps its look and the bodies that may wear it, so
    // the page's body bar stays and another can be picked.
    let t = target(
        &o.state,
        items,
        &list("items"),
        2,
        &draft(&model, "5"),
        None,
    )
    .unwrap();
    assert_eq!(
        t.refused.as_deref(),
        Some(
            "Not drawn: humf_upper.MLT has no mesh for model 5: the game draws nothing there on this character."
        )
    );
    assert!(t.parts.is_empty() && t.clips.is_empty());
    let body = |race, job, sex| Body { race, job, sex };
    assert_eq!(
        t.look,
        Some((ItemLook::Armour { part: 0, model: 5 }, body(0, 0, 0)))
    );
    assert_eq!(t.bodies.len(), 4);
    // A body picked that draws it: drawn, nothing refused.
    let t = target(&o.state, items, &list("items"), 2, &[], Some(body(1, 3, 0))).unwrap();
    assert_eq!((t.refused, t.parts.len()), (None, 1));
    // The page opens what the target names; a refused one opens nothing (the page shows its words instead).
    let gone = target(
        &o.state,
        items,
        &list("items"),
        2,
        &draft(&model, "5"),
        None,
    )
    .unwrap();
    assert!(open_parts(&o.state, o.id, &gone.parts).is_err());
    // A row of the upper list itself, its mesh typed as the second: the draft is drawn.
    let upper = o.table(r"Character\Human\humf_upper.MLT");
    let mesh = [Step::Field("mesh".to_owned())];
    let t = target(
        &o.state,
        upper,
        &list("entries"),
        0,
        &draft(&mesh, "1"),
        None,
    )
    .unwrap();
    assert_eq!(t.parts[0].mesh, r"Character\Human\3DC\up2.3DC");
}

#[test]
fn a_cloaks_skinned_collar_is_drawn_unlit() {
    // A human collar's normals lie along its surface, so a light of ours turns it black; the collar is
    // drawn unlit. The cloth and every body part are lit.
    assert!(collar(r"cloak\Character\Human\3DC\Static\s0.3DC"));
    assert!(collar(r"Cloak\character\Elf\3dc\static\GLB.3DC"));
    assert!(!collar(r"cloak\Character\Human\3DC\c1.3DC"));
    assert!(!collar(r"Character\Human\3DC\Static\up.3DC"));
}
