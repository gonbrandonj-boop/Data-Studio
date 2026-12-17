//! The exact format of an old client's file, named by the reader that opens it, on crafted
//! bytes: one test a kind.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use studio_formats::registry::SupportLevel;
use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};

use super::changes_tests::seen;
use super::exact::{Exact, exact};
use super::import::replace;
use super::route::tests::{Folders, client_of, entry, state};
use super::text::TextAt;
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// A client in `dir` whose index lists `folders`, open; its id.
fn opened(dir: &Path, folders: &Folders<'_>) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("Client"), folders);
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

/// The exact format of each of `paths` in a client whose index lists `folders`.
fn named(folders: &Folders<'_>, paths: &[&str]) -> Vec<Option<Exact>> {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), folders);
    let at = |p: &&str| TextAt::Entry(entry(&state, id, p));
    paths
        .iter()
        .map(|p| exact(&state, id, &at(p)).unwrap())
        .collect()
}

fn names(named: &[Option<Exact>]) -> Vec<&str> {
    named
        .iter()
        .map(|e| e.as_ref().map_or("", |e| e.name.as_str()))
        .collect()
}

/// An item file of one item in `record`-byte records.
fn items(record: usize) -> Vec<u8> {
    let mut fixed = vec![0u8; record];
    (fixed[0], fixed[1]) = (1, 1);
    let item = ItemRecord {
        texts: [b"Sword\0".to_vec(), Vec::new()],
        fixed,
    };
    ItemFile {
        record,
        groups: vec![vec![item]],
    }
    .write()
}

/// A plain Episode 8 file: 128 bytes, the columns (a length and the UTF-16 name), the rows of `i64` cells.
fn ep8(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend(
        rows.iter()
            .flat_map(|r| r.iter())
            .flat_map(|c| c.to_le_bytes()),
    );
    out
}

/// An Episode 8 text file naming monster 0.
fn monster_names() -> Vec<u8> {
    let mut out = ep8(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes());
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(b"Wolf");
    out
}

/// Monster.SData of one monster in Episode 8's 36-byte records.
fn monsters36() -> Vec<u8> {
    let mut body = 1u32.to_le_bytes().to_vec();
    body.extend(2u32.to_le_bytes());
    body.extend(b"a\0");
    body.extend([1u8; 36]);
    body
}

#[test]
fn tables_are_named_by_the_reader_that_opens_them() {
    let ep8_files = vec![
        (
            "DBMonsterData.SData",
            ep8(
                &["id", "hp", "level", "only_ep8", "image"],
                &[&[0, 70_000, 3, 999, 1]],
            ),
        ),
        ("DBMonsterText_USA.SData", monster_names()),
        ("DBMonsterText_GER.SData", monster_names()),
    ];
    let folders = [
        (
            "Item",
            vec![("Item.SData", envelope::seal(&items(EP64_RECORD)).unwrap())],
        ),
        ("Old", vec![("Item.SData", items(EP54_RECORD))]),
        (
            "Monster",
            vec![("Monster.SData", envelope::seal(&monsters36()).unwrap())],
        ),
        ("Junk", vec![("Junk.SData", b"not a table".to_vec())]),
        ("Ep8", ep8_files),
    ];
    let paths = [
        r"Item\Item.SData",
        r"Old\Item.SData",
        r"Monster\Monster.SData",
        r"Junk\Junk.SData",
        r"Ep8\DBMonsterData.SData",
        r"Ep8\DBMonsterText_GER.SData",
    ];
    let named = named(&folders, &paths);
    assert_eq!(
        names(&named)[..3],
        [
            "Item.SData in Episode 6's form (134-byte items), encrypted",
            "Item.SData in Episode 4/5's form (81-byte items), plain",
            "Monster.SData in Episode 8's form (36-byte records with a colour), encrypted",
        ]
    );
    // Edited in its client, as its badge says.
    assert_eq!(
        named[0].as_ref().unwrap().support,
        Some(SupportLevel::Editable)
    );
    let junk = named[3].as_ref().unwrap();
    assert_eq!(junk.name, "Not recognised");
    let why = junk.why.as_deref().unwrap();
    assert!(
        why.starts_with("Junk.SData: a table is known by its file name"),
        "{junk:?}"
    );
    assert_eq!(junk.support, Some(SupportLevel::Recognized));
    // Episode 8's table with its texts beside it: edited in a client (saved with its texts as one change).
    let data = named[4].as_ref().unwrap();
    assert_eq!(
        data.name,
        "DBMonsterData.SData: Episode 8 BinarySData table, plain, with texts in 2 languages beside it · GER, USA"
    );
    assert_eq!(
        (data.support, data.why.as_deref()),
        (Some(SupportLevel::Editable), None)
    );
    assert_eq!(
        names(&named)[5],
        "DBMonsterText_GER.SData: the GER texts of DBMonsterData, plain"
    );
}

#[test]
fn a_table_over_the_cap_is_too_large_to_name_here() {
    let big = vec![0u8; super::exact::WHOLE as usize + 1];
    let named = named(
        &[("Item", vec![("Item.SData", big)])],
        &[r"Item\Item.SData"],
    );
    assert_eq!(names(&named), ["Too large to name here (more than 16 MiB)"]);
}

#[test]
fn item_and_monster_lists_are_named_by_their_signature() {
    let list = |signature: &[u8], counts: usize| {
        let mut out = signature.to_vec();
        (0..counts).for_each(|_| out.extend(0u32.to_le_bytes()));
        out
    };
    let folders = [
        (
            "Item",
            vec![("01.ITM", list(b"ITM", 3)), ("02.ITM", list(b"IT2", 3))],
        ),
        (
            "Monster",
            vec![
                ("Monster.MON", list(b"MO2", 1)),
                ("Npc.MON", list(b"MO4", 1)),
            ],
        ),
    ];
    let paths = [
        r"Item\01.ITM",
        r"Item\02.ITM",
        r"Monster\Monster.MON",
        r"Monster\Npc.MON",
    ];
    let named = named(&folders, &paths);
    assert_eq!(
        names(&named),
        [
            "ITM weapon list (version 1) · 0 rows",
            "IT2 weapon list (version 2, with the weapon's place on each of 32 bodies) · 0 rows",
            "MO2 model list (version 2) · 0 models",
            "MO4 model list (version 4, with a fifth effect file per model) · 0 models",
        ]
    );
    assert!(
        named
            .iter()
            .all(|e| e.as_ref().unwrap().support == Some(SupportLevel::Editable))
    );
}

/// A file being written, little-endian.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    fn f(&mut self, values: &[f32]) -> &mut Self {
        values
            .iter()
            .for_each(|v| self.0.extend_from_slice(&v.to_le_bytes()));
        self
    }
    fn u16s(&mut self, values: &[u16]) -> &mut Self {
        values
            .iter()
            .for_each(|v| self.0.extend_from_slice(&v.to_le_bytes()));
        self
    }
    fn raw(&mut self, values: &[u8]) -> &mut Self {
        self.0.extend_from_slice(values);
        self
    }
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
const CORNERS: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];

/// A one-triangle character mesh (as `studio_formats::legacy`'s tests build it): `first` the leading word, then a
/// prefix, 40-byte vertices or the 48-byte ones of a 444 mesh, whose bones all name bone 1.
fn character(first: i32, prefix: usize, three: bool) -> Vec<u8> {
    let mut w = W::default();
    w.i32(first).raw(&vec![0xAB; prefix]);
    w.u32(2).f(&IDENTITY).f(&IDENTITY).u32(3);
    for (i, p) in CORNERS.iter().enumerate() {
        w.f(p);
        if three {
            w.f(&[0.5, 0.25, 0.25]).u32(0x0001_0001 | (i as u32) << 24);
        } else {
            w.f(&[0.75]).u32(0x0009_0001 | (i as u32) << 24);
        }
        w.f(&[0.0, 0.0, -1.0, i as f32, 1.0]);
    }
    w.u32(1).u16s(&[0, 1, 2]);
    w.0
}

#[test]
fn meshes_are_named_by_their_readers_layout() {
    let mut cloth = W::default();
    cloth.i32(0).u32(3);
    for p in CORNERS {
        cloth.f(&p).f(&[0.5]).u32(0).f(&[0.0, 1.0, 0.0, 0.0, 0.0]);
    }
    cloth.u32(1).u16s(&[0, 2, 1]);
    let mut item = W::default();
    item.u32(4).raw(b"bow\0").u32(3);
    for p in CORNERS {
        item.f(&p).f(&[0.0, 1.0, 0.0, 0.5, 0.5]);
    }
    item.u32(1).u16s(&[0, 1, 2]);
    let mut smod = W::default();
    smod.f(&[0.5, 0.5, 0.0, 1.0])
        .f(&[0.0; 3])
        .f(&[1.0, 2.0, 0.0]);
    smod.u32(1).u32(6).raw(b"a.tga\0").u32(3);
    for p in CORNERS {
        smod.f(&p)
            .f(&[0.0, 0.0, -1.0])
            .u32(0xFF80_8080)
            .f(&[0.0, 0.0]);
    }
    smod.u32(1).u16s(&[0, 1, 2]).f(&[0.0; 3]).f(&[1.0; 3]);
    smod.u32(1)
        .u32(3)
        .f(&CORNERS.concat())
        .u32(1)
        .u16s(&[0, 1, 2]);
    let mut vani = W::default();
    vani.f(&[0.0; 4]).f(&[0.0; 6]).i32(1).i32(2).i32(100);
    vani.i32(5).raw(b"b.dds").i32(1).u16s(&[0, 1, 2]).i32(3);
    for frame in 0..2 {
        for p in CORNERS {
            vani.f(&[p[0] + frame as f32, p[1], p[2]])
                .f(&[0.0; 3])
                .u32(0)
                .f(&[0.0, 0.0]);
        }
    }
    vani.f(&[0.0; 6]).i32(0);
    let mut dg = W::default();
    let mut texture = [0u8; 256];
    texture[..5].copy_from_slice(b"w.tga");
    dg.f(&[0.0; 3]).f(&[1.0; 3]).u32(1).raw(&texture).i32(1);
    dg.i32(1)
        .f(&[0.0; 3])
        .f(&[0.0; 12])
        .u32(1)
        .u32(0)
        .u32(1)
        .i32(0)
        .u32(3);
    for p in CORNERS {
        dg.f(&p).f(&[0.0; 3]).u32(0).f(&[0.0; 4]);
    }
    dg.u32(1).u16s(&[0, 1, 2]).u32(0).raw(&[0; 32]);
    let folders = [
        (
            "Character",
            vec![
                ("a.3DC", character(333, 0, false)),
                ("b.3DC", character(444, 0, true)),
                ("c.3DC", character(16, 16, false)),
            ],
        ),
        (r"cloak\Character\Human\3DC", vec![("cape.3DC", cloth.0)]),
        ("Item", vec![("bow.3DO", item.0)]),
        ("Building", vec![("h.SMOD", smod.0)]),
        (
            "World",
            vec![("m.VANI", vani.0), ("bad.VANI", vec![0; 8]), ("d.DG", dg.0)],
        ),
    ];
    let paths = [
        r"Character\a.3DC",
        r"Character\b.3DC",
        r"Character\c.3DC",
        r"cloak\Character\Human\3DC\cape.3DC",
        r"Item\bow.3DO",
        r"Building\h.SMOD",
        r"World\m.VANI",
        r"World\bad.VANI",
        r"World\d.DG",
    ];
    let named = named(&folders, &paths);
    let names = names(&named);
    assert_eq!(
        names[..6],
        [
            ".3DC character mesh, layout 333 (one weight, 40-byte vertices)",
            ".3DC character mesh, layout 444 (three weights, 48-byte vertices)",
            ".3DC character mesh, layout 333 (one weight, 40-byte vertices) after a 16-byte header",
            ".3DC cloak cloth, layout 333 (one weight, 40-byte vertices, no skeleton)",
            ".3DO item mesh (32-byte vertices: position, normal, UV)",
            ".SMOD static model (collision as Episodes 4 to 6 read it: a count of meshes)",
        ]
    );
    assert_eq!(
        names[6],
        ".VANI vertex-frame model · 2 frames of 100 ms, 36-byte vertices"
    );
    assert_eq!(
        names[8],
        ".DG dungeon · 1 octree nodes, 1 textures, 1 lightmaps, 44-byte vertices"
    );
    let bad = named[7].as_ref().unwrap();
    assert_eq!(
        (bad.name.as_str(), bad.support),
        ("Not recognised", Some(SupportLevel::Recognized))
    );
    assert!(
        bad.why
            .as_deref()
            .unwrap()
            .starts_with("the game does not read it as a .VANI"),
        "{bad:?}"
    );
}

/// A DDS header: `fourcc` (else RGB of `bits`), the size, the mip count and `caps2`, then `data` bytes.
fn dds(
    fourcc: Option<&[u8; 4]>,
    bits: u32,
    (width, height): (u32, u32),
    mips: u32,
    caps2: u32,
) -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"DDS ")
        .u32(124)
        .u32(0x1007)
        .u32(height)
        .u32(width)
        .u32(0)
        .u32(0)
        .u32(mips);
    w.raw(&[0; 44])
        .u32(32)
        .u32(if fourcc.is_some() { 4 } else { 0x41 });
    w.raw(fourcc.unwrap_or(&[0; 4])).u32(bits);
    w.u32(0xFF_0000).u32(0xFF00).u32(0xFF).u32(0xFF00_0000);
    w.u32(0x1000).u32(caps2).raw(&[0; 12]).raw(&[0; 64]);
    w.0
}

/// A TGA header of `kind` (2 or 10) and `bits`, 4 x 2 pixels, then some bytes.
fn tga(kind: u8, bits: u8) -> Vec<u8> {
    let mut out = vec![0, 0, kind, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 2, 0, bits, 0];
    out.extend([0; 32]);
    out
}

#[test]
fn pictures_are_named_by_the_header_the_game_reads() {
    let mut bmp = W::default();
    bmp.raw(b"BM")
        .u32(0)
        .u32(0)
        .u32(54)
        .u32(40)
        .i32(3)
        .i32(-2)
        .raw(&[1, 0, 24, 0])
        .u32(0)
        .raw(&[0; 40]);
    let folders = [(
        "Pictures",
        vec![
            ("a.dds", dds(Some(b"DXT1"), 0, (256, 128), 8, 0)),
            ("b.dds", dds(None, 32, (64, 64), 0, 0)),
            ("c.dds", dds(Some(b"DXT5"), 0, (32, 32), 1, 0xFE00)),
            ("d.tga", tga(2, 32)),
            ("e.tga", tga(10, 24)),
            ("f.bmp", bmp.0),
            ("g.dds", tga(2, 24)),
        ],
    )];
    let paths = [
        "a.dds", "b.dds", "c.dds", "d.tga", "e.tga", "f.bmp", "g.dds",
    ]
    .map(|n| format!(r"Pictures\{n}"));
    let named = named(&folders, &paths.each_ref().map(String::as_str));
    assert_eq!(
        names(&named),
        [
            "DDS DXT1 · 256 x 128 · 8 mip levels",
            "DDS RGB 32-bit · 64 x 64 · 1 mip level",
            "DDS DXT5 cube map (the game does not load it) · 32 x 32 · 1 mip level",
            "TGA type 2 (uncompressed) · 32-bit · 4 x 2",
            "TGA type 10 (run-length) · 24-bit · 4 x 2",
            "BMP 24-bit · 3 x 2",
            "TGA type 2 (uncompressed) · 24-bit · 4 x 2",
        ]
    );
}

/// A RIFF wave whose format chunk holds `tag`, `channels`, `rate` and `bits`.
fn wave(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let mut w = W::default();
    w.raw(b"RIFF").u32(0).raw(b"WAVE").raw(b"fmt ").u32(16);
    w.raw(&tag.to_le_bytes())
        .raw(&channels.to_le_bytes())
        .u32(rate)
        .u32(rate * 2);
    w.raw(&4u16.to_le_bytes()).raw(&bits.to_le_bytes());
    w.raw(b"data").u32(4).u32(0);
    w.0
}

#[test]
fn sounds_are_named_by_their_format_chunk() {
    let folders = [(
        "Sound",
        vec![
            ("a.wav", wave(1, 1, 22050, 16)),
            ("b.wav", wave(0x11, 2, 44100, 4)),
        ],
    )];
    let named = named(&folders, &[r"Sound\a.wav", r"Sound\b.wav"]);
    assert_eq!(
        names(&named),
        [
            "WAV PCM 16-bit · 22050 Hz · mono",
            "WAV IMA ADPCM 4-bit · 44100 Hz · stereo · the game does not play it"
        ]
    );
}

#[test]
fn texts_are_named_in_the_encoding_the_editor_reads_them_in() {
    let folders = [(
        "Text",
        vec![
            ("a.txt", b"\xEF\xBB\xBFhi\r\n".to_vec()),
            (
                "b.xml",
                b"<?xml version=\"1.0\" encoding=\"euc-kr\"?>\n<a>\xc7\xd1</a>".to_vec(),
            ),
            ("c.ini", b"[a]\r\nname=\xc7\xd1\r\n".to_vec()),
            ("d.cfg", "price=\u{20ac}\n".as_bytes().to_vec()),
            ("e.txt", b"\xff\n".to_vec()),
        ],
    )];
    let paths = ["a.txt", "b.xml", "c.ini", "d.cfg", "e.txt"].map(|n| format!(r"Text\{n}"));
    let named = named(&folders, &paths.each_ref().map(String::as_str));
    assert_eq!(
        names(&named)[..4],
        [
            "Text in UTF-8 with a byte order mark",
            "XML in Korean (949), named in its XML declaration",
            "Text in Korean (949), the client's code page",
            "Text in UTF-8 (not the client's code page)",
        ]
    );
    let read_only = named[4].as_ref().unwrap();
    assert_eq!(read_only.support, Some(SupportLevel::ReadOnly));
    assert!(
        read_only
            .why
            .as_deref()
            .unwrap()
            .starts_with("Line 1 has bytes"),
        "{read_only:?}"
    );
}

#[test]
fn files_beside_data_sah_are_named_and_the_index_by_its_version() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &[("Item", vec![("a.txt", b"a".to_vec())])]);
    let client = dir.path().join("Client");
    std::fs::write(client.join("notice.txt"), b"\xc7\xd1\r\n").unwrap();
    std::fs::write(client.join("game.exe"), b"MZ").unwrap();
    let named: Vec<_> = ["data.sah", "data.saf", "notice.txt", "game.exe"]
        .iter()
        .map(|n| exact(&state, id, &TextAt::Root((*n).to_owned())).unwrap())
        .collect();
    assert_eq!(
        names(&named),
        [
            "Index version 0: the layout of Episodes 4 to 6",
            "Archive data: the files data.sah lists",
            "Text in Korean (949), the client's code page",
            "",
        ]
    );
    assert!(named[3].is_none());
    // A name that is no plain file beside data.sah is refused, as the text editor refuses it.
    assert!(exact(&state, id, &TextAt::Root(r"..\x.txt".to_owned())).is_err());
}

/// An entry with a copy staged in the change list is named as the editors open it, the staged copy,
/// with data.saf's form beside it (the wire fields the Inspector reads).
#[test]
fn a_staged_replacement_is_named_with_data_safs_form_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let folders = [("Item", vec![("Item.SData", items(EP54_RECORD))])];
    let (state, id) = opened(dir.path(), &folders);
    let at = entry(&state, id, r"Item\Item.SData");
    let file = dir.path().join("in").join("Item.SData");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, items(EP64_RECORD)).unwrap();
    replace(&state, id, &seen(&state, id), at, &file).unwrap();
    let named = exact(&state, id, &TextAt::Entry(at)).unwrap().unwrap();
    let wire = serde_json::to_value(&named).unwrap();
    assert_eq!(
        wire["name"],
        "Staged replacement: Item.SData in Episode 6's form (134-byte items), plain"
    );
    assert_eq!(
        wire["saf"],
        "Item.SData in Episode 4/5's form (81-byte items), plain"
    );
    assert_eq!(wire["support"], "editable");
}

/// shStudio's 132-byte Episode 6 items are named in their own form, by the test that opens them
/// and an old client's `.Seff` by its format number.
#[test]
fn shstudio_items_and_seff_effects_are_named_by_their_readers() {
    let mut seff = 4u32.to_le_bytes().to_vec();
    seff.extend([0; 12]);
    seff.extend(0i32.to_le_bytes());
    let folders = [
        ("Item", vec![("Item.SData", items(132))]),
        ("Effect", vec![("a.Seff", seff), ("b.Seff", vec![0; 3])]),
    ];
    let named = named(
        &folders,
        &[r"Item\Item.SData", r"Effect\a.Seff", r"Effect\b.Seff"],
    );
    assert_eq!(
        names(&named)[..2],
        [
            "Item.SData in Episode 6's form (132-byte items), plain",
            ".Seff effect · format 4: each emitter with the stretch and the lift",
        ]
    );
    assert_eq!(
        named[0].as_ref().unwrap().support,
        Some(SupportLevel::Editable)
    );
    let bad = named[2].as_ref().unwrap();
    assert_eq!(bad.name, "Not recognised");
    assert!(
        bad.why
            .as_deref()
            .unwrap()
            .starts_with("the game does not read it as a .Seff effect"),
        "{bad:?}"
    );
}
