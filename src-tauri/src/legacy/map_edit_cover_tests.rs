//! Coverage painted and ground slots changed through the map's edits, on a client made here: what the view gives,
//! what a save writes into the coverage files and what it leaves, and what is refused with nothing written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::coverage::{self as cov, Cover, KEEP};
use studio_formats::legacy::world::read_wld;
use studio_formats::sah::{Folder, Sah};

use super::super::{Op, edit_view, edited_bytes, save};
use super::{Layer, Painted, coverage, lights};
use crate::commands::legacy_open::open;
use crate::legacy::changes_tests::kept;
use crate::legacy::map_edit_tests::field;
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::{entry, file, state};
use crate::state::AppState;

const WLD: &str = r"world\0.wld";
const SIDE: u32 = 16;
/// Mid grey at both ends of a colour block.
const GREY: [u8; 8] = [0x10, 0x84, 0x10, 0x84, 0, 0, 0, 0];

/// A coverage picture of 16 by 16 with every level, alpha 0 all over.
fn picture(four: &[u8; 4]) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out[..4].copy_from_slice(b"DDS ");
    out[4..8].copy_from_slice(&124u32.to_le_bytes());
    out[12..16].copy_from_slice(&SIDE.to_le_bytes());
    out[16..20].copy_from_slice(&SIDE.to_le_bytes());
    out[28..32].copy_from_slice(&5u32.to_le_bytes());
    out[84..88].copy_from_slice(four);
    for blocks in [16, 4, 1, 1, 1] {
        for _ in 0..blocks {
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&GREY);
        }
    }
    out
}

/// An Episode 4 client with the field `world\0.wld`, the coverage of its slots 1 and 2 on its one tile, and a light
/// texture that is no picture.
fn opened(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let mut saf = Vec::new();
    let named = |name: &[u8], files, folders| Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    };
    let tile = vec![
        file(&mut saf, b"0_00_A0.dds", &picture(b"DXT3")),
        file(&mut saf, b"0_00_a1.DDS", &picture(b"DXT5")),
        file(&mut saf, b"0_00_L.dds", b"not a picture"),
    ];
    let map = file(&mut saf, b"0.wld", &field(false));
    let fields = named(b"Field", Vec::new(), vec![named(b"0", tile, Vec::new())]);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: named(
            b"",
            Vec::new(),
            vec![named(b"world", vec![map], vec![fields])],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let client = dir.join("EP4");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(client.join("data.saf"), saf).unwrap();
    let id = open(&state, &client.join("data.sah")).unwrap().id;
    (state, id)
}

/// A stroke of 153 over the 4 by 4 texels from (4, 8), but its last texel.
fn stroke(slot: u8) -> Op {
    let mut alpha = vec![153i16; 16];
    alpha[15] = KEEP;
    Op::Cover(Painted {
        covers: vec![Cover {
            slot,
            side: SIDE,
            x: 4,
            z: 8,
            w: 4,
            alpha,
        }],
        grid: None,
    })
}

fn alpha_now(state: &AppState, id: u64, path: &str) -> Vec<u8> {
    cov::alpha(&bytes_now(state, id, entry(state, id, path)).unwrap())
        .unwrap()
        .1
}

#[test]
fn the_view_gives_each_slots_coverage_with_the_strokes_laid_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let plain = coverage(&state, id, at, &[]).unwrap();
    let texels = (SIDE * SIDE * 4) as usize;
    assert_eq!(
        plain[..8],
        [1, 0, 0, 0, 16, 0, 0, 0],
        "one tile a side, 16 texels"
    );
    assert_eq!(
        plain[8..16],
        [1, 2, 0, 0, 0, 0, 0, 0],
        "slot 1 four bits a texel, slot 2 interpolated"
    );
    assert_eq!(plain.len(), 16 + 2 * texels);
    assert_eq!(plain[16..20], [132, 130, 132, 0], "mid grey, alpha 0");
    // A stroke on slot 2 is laid on its plane and on no other.
    let painted = coverage(&state, id, at, &[stroke(1)]).unwrap();
    assert_eq!(painted[..16 + texels], plain[..16 + texels]);
    let second = &painted[16 + texels..];
    let a = |x: usize, z: usize| second[(z * 16 + x) * 4 + 3];
    assert_eq!(
        (a(4, 8), a(7, 10), a(7, 11), a(3, 8), a(8, 8)),
        (153, 153, 0, 0, 0)
    );
    // The light texture that does not read is said, and the ground is drawn without it.
    let lit = lights(&state, id, at).unwrap();
    assert_eq!(lit[..12], [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let words = String::from_utf8_lossy(&lit[12..]).into_owned();
    assert!(words.starts_with(r"world\Field\0\0_00_L.dds: "), "{words}");
}

#[test]
fn a_save_writes_the_strokes_into_the_coverage_file_and_leaves_the_map_and_the_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let before = bytes_now(&state, id, entry(&state, id, r"world\Field\0\0_00_a1.DDS")).unwrap();
    let saved = save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![stroke(1)],
        None,
    )
    .unwrap();
    assert!(
        saved.message.contains(r"world\Field\0\0_00_A1.dds"),
        "{}",
        saved.message
    );
    assert!(
        saved
            .message
            .contains("only the alpha of the blocks painted"),
        "{}",
        saved.message
    );
    assert!(
        saved.message.contains("The map file itself is as it was"),
        "{}",
        saved.message
    );
    // One change: the one coverage file replaced. The map and the other files are as they were.
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    let now = bytes_now(&state, id, entry(&state, id, r"world\Field\0\0_00_a1.DDS")).unwrap();
    assert_eq!(now.len(), before.len());
    let a = alpha_now(&state, id, r"world\Field\0\0_00_a1.DDS");
    assert_eq!(
        (a[8 * 16 + 4], a[10 * 16 + 7], a[11 * 16 + 7], a[0]),
        (153, 153, 0, 0)
    );
    let colours =
        |b: &[u8]| -> Vec<u8> { b[128..].chunks(16).flat_map(|c| c[8..].to_vec()).collect() };
    assert_eq!(colours(&now), colours(&before));
    assert!(
        alpha_now(&state, id, r"world\Field\0\0_00_A0.dds")
            .iter()
            .all(|&x| x == 0)
    );
    assert_eq!(bytes_now(&state, id, at).unwrap(), field(false));
    // Saved again with nothing new: nothing to save.
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let again = save(&state, id, at, &view.seen, &view.base, Vec::new(), None).unwrap();
    assert!(
        again.message.contains("nothing to save"),
        "{}",
        again.message
    );
    assert_eq!(kept(&state, id).changes.len(), 1);
}

#[test]
fn a_stroke_on_a_slot_with_no_coverage_file_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let no = save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![stroke(1), stroke(3)],
        None,
    )
    .unwrap_err();
    assert_eq!(
        no.message,
        r"The client has no world\Field\0\0_00_A3.dds: ground slot 4 has no coverage on that tile, so its paint there cannot be written. Nothing was written, and the edits are still here."
    );
    assert!(kept(&state, id).changes.is_empty());
    assert!(
        alpha_now(&state, id, r"world\Field\0\0_00_a1.DDS")
            .iter()
            .all(|&x| x == 0)
    );
    // A stroke painted at another size than the file is, and one that is no stroke.
    let sized = |side: u32, slot: u8| {
        let Op::Cover(mut p) = stroke(1) else {
            unreachable!()
        };
        (p.covers[0].side, p.covers[0].slot) = (side, slot);
        vec![Op::Cover(p)]
    };
    let no = save(&state, id, at, &view.seen, &view.base, sized(256, 1), None).unwrap_err();
    assert!(
        no.message
            .contains("a stroke was painted at 256 texels a tile"),
        "{}",
        no.message
    );
    let no = save(&state, id, at, &view.seen, &view.base, sized(16, 9), None).unwrap_err();
    assert!(
        no.message.contains("slot 9 has no coverage"),
        "{}",
        no.message
    );
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn a_save_as_puts_the_painted_coverage_beside_the_copy_named_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let target = out.join("mine.wld");
    // A file in the coverage's place that is no coverage: refused, nothing written.
    std::fs::write(out.join("mine_00_A1.dds"), b"mine").unwrap();
    let no = save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![stroke(1)],
        Some(&target),
    )
    .unwrap_err();
    assert!(
        no.message
            .contains("is there and is not a coverage texture"),
        "{}",
        no.message
    );
    assert!(!target.exists());
    std::fs::remove_file(out.join("mine_00_A1.dds")).unwrap();
    let saved = save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        vec![stroke(1)],
        Some(&target),
    )
    .unwrap();
    assert!(
        saved
            .message
            .contains("with the coverage textures its paint changed beside it"),
        "{}",
        saved.message
    );
    assert_eq!(std::fs::read(&target).unwrap(), field(false));
    let beside = std::fs::read(out.join("mine_00_A1.dds")).unwrap();
    assert_eq!(cov::alpha(&beside).unwrap().1[8 * 16 + 4], 153);
    // The client itself has no change.
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn a_ground_slot_is_added_replaced_and_taken_out_as_edits_of_the_map() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let layer = |slot: usize, texture: &str, tile: f32| {
        Op::Layer(Layer {
            slot,
            texture: texture.to_owned(),
            tile,
        })
    };
    let names = |ops: Vec<Op>| -> Vec<String> {
        let bytes = edited_bytes(&state, id, at, None, ops).unwrap();
        (read_wld(&bytes, false).unwrap().layers.iter())
            .map(|l| format!("{} {}", String::from_utf8_lossy(&l.texture), l.tile_size))
            .collect()
    };
    assert_eq!(names(Vec::new()), ["grass.tga 4"]);
    assert_eq!(
        names(vec![layer(1, "sand.dds", 8.0)]),
        ["grass.tga 4", "sand.dds 8"]
    );
    assert_eq!(names(vec![layer(0, "moss.dds", 16.0)]), ["moss.dds 16"]);
    assert_eq!(
        names(vec![
            layer(1, "sand.dds", 8.0),
            layer(2, "rock.dds", 8.0),
            layer(1, "", 0.0)
        ]),
        ["grass.tga 4", " 0", "rock.dds 8"]
    );
    // Taken out while the ground names it: refused, with how many samples.
    let no = edited_bytes(
        &state,
        id,
        at,
        None,
        vec![layer(1, "sand.dds", 8.0), layer(0, "", 0.0)],
    )
    .unwrap_err();
    assert!(
        no.message.contains("4 samples of the ground name slot 1"),
        "{}",
        no.message
    );
    // The edits as the tab sends them.
    let sent: Vec<Op> = serde_json::from_str(
        r#"[{"op":"cover","covers":[{"slot":1,"side":16,"x":0,"z":0,"w":1,"alpha":[153]}],"grid":{"x":1,"z":1,"w":1,"slots":[0]}},{"op":"layer","slot":1,"texture":"sand.dds","tile":8},{"op":"layer","slot":1}]"#,
    )
    .unwrap();
    assert!(
        matches!(&sent[0], Op::Cover(p) if p.covers[0].alpha == [153] && p.grid.as_ref().is_some_and(|g| g.slots == [0]))
    );
    // The samples a stroke names are set in the map; its coverage is not the map's.
    let named = |slots: Vec<u8>| {
        let Op::Cover(mut p) = stroke(0) else {
            unreachable!()
        };
        p.grid = Some(crate::legacy::map_edit::ground::Paint {
            x: 0,
            z: 0,
            w: 2,
            slots,
        });
        vec![layer(1, "sand.dds", 8.0), Op::Cover(p)]
    };
    let bytes = edited_bytes(&state, id, at, None, named(vec![1, 255, 255, 1])).unwrap();
    assert_eq!(read_wld(&bytes, false).unwrap().materials, [1, 0, 0, 1]);
    // A sample named to a slot with no texture is refused, as a paint of the grid is.
    assert!(edited_bytes(&state, id, at, None, named(vec![5, 255, 255, 255])).is_err());
    assert!(matches!(&sent[1], Op::Layer(l) if l.texture == "sand.dds" && l.tile == 8.0));
    assert!(matches!(&sent[2], Op::Layer(l) if l.texture.is_empty()));
}

#[test]
fn a_baked_ground_is_saved_as_a_png_or_not_at_all() {
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().join("baked.png");
    let rgba: Vec<u8> = (0..2 * 2 * 4).map(|k| k as u8).collect();
    let wrote = super::save_baked(&at, 2, &rgba).unwrap();
    let png = std::fs::read(&at).unwrap();
    assert_eq!(png.len(), wrote);
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(
        png,
        studio_formats::texture::codec::encode_png(2, 2, &rgba).unwrap()
    );
    // A size that is not the bytes', another kind of file, a folder that is not there: nothing is written.
    assert!(super::save_baked(&dir.path().join("b.png"), 3, &rgba).is_err());
    assert!(super::save_baked(&dir.path().join("b.dds"), 2, &rgba).is_err());
    assert!(super::save_baked(std::path::Path::new("b.png"), 2, &rgba).is_err());
    assert!(super::save_baked(&dir.path().join("none").join("b.png"), 2, &rgba).is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
