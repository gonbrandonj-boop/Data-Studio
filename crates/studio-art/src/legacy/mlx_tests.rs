//! `.MLX` set lists built to the layout the files hold, read, changed and written again, and a set drawn on its body.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::sdata::fields::put_text;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::{TableDocument, raw_file};

/// A counted name: its length, its bytes and a NUL.
fn counted(out: &mut Vec<u8>, text: &[u8]) {
    out.extend(((text.len() + 1) as u32).to_le_bytes());
    out.extend(text);
    out.push(0);
}

/// An `.MLX` of `sets`, each four (texture, mesh); MLX2 gives each part the number `n`.
fn mlx(second: bool, sets: &[[(&str, &str); 4]], n: u32) -> Vec<u8> {
    let mut out = if second { b"MLX2".to_vec() } else { Vec::new() };
    out.extend((sets.len() as u32).to_le_bytes());
    for (id, set) in sets.iter().enumerate() {
        out.extend((id as u32).to_le_bytes());
        counted(&mut out, b"");
        for (texture, mesh) in set {
            counted(&mut out, texture.as_bytes());
            counted(&mut out, mesh.as_bytes());
            if second {
                out.extend(n.to_le_bytes());
            }
        }
    }
    out
}

const ONE: [(&str, &str); 4] = [
    ("u1.dds", "u1.3DC"),
    ("l1.dds", "l1.3DC"),
    ("f1.dds", "f1.3DC"),
    ("h1.dds", "h1.3DC"),
];
const TWO: [(&str, &str); 4] = [
    ("u2.dds", "u2.3DC"),
    ("l2.dds", "l2.3DC"),
    ("", "f2.3DC"),
    ("h2.dds", "h2.3DC"),
];

#[test]
fn an_mlx2_and_an_mlx1_file_read_and_write_byte_for_byte() {
    for second in [true, false] {
        let file = mlx(second, &[ONE, TWO], 1);
        let list = SetList::read(&file).unwrap().unwrap();
        assert_eq!(list.write(), file);
        let sets = list.sets();
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[1].parts[2].mesh, "f2.3DC");
        assert_eq!(sets[1].parts[2].texture, "");
        assert_eq!(sets[0].parts[0].number, second.then_some(1));
        assert!(list.form().ends_with("· 2 sets"));
        assert_eq!(list.naming(false, "F2.3dc"), [(1, 2)]);
        assert_eq!(list.naming(true, "u1.dds"), [(0, 0)]);
    }
    // A name holding bytes after its NUL shows its text and keeps every byte.
    let mut odd = mlx(true, &[ONE], 0);
    let at = 4 + 4 + 4 + 5;
    odd.splice(
        at..at + 11,
        [7, 0, 0, 0, b'u', 0, b'j', b'u', b'n', b'k', 0]
            .iter()
            .copied(),
    );
    let list = SetList::read(&odd).unwrap().unwrap();
    assert_eq!(list.sets()[0].parts[0].texture, "u");
    assert_eq!(list.write(), odd);
}

#[test]
fn an_empty_mlx_holds_no_set_and_a_broken_one_is_refused() {
    assert!(SetList::read(&[]).unwrap().is_none());
    let file = mlx(true, &[ONE], 0);
    assert!(SetList::read(&file[..file.len() - 2]).is_err());
    let mut longer = file.clone();
    longer.push(7);
    assert!(
        SetList::read(&longer)
            .unwrap_err()
            .to_string()
            .contains("1 bytes follow the last set")
    );
    let mut many = file;
    many[4..8].copy_from_slice(&1000u32.to_le_bytes());
    assert!(
        SetList::read(&many)
            .unwrap_err()
            .to_string()
            .contains("do not fit")
    );
}

#[test]
fn a_changed_part_and_a_new_set_keep_every_other_byte() {
    let file = mlx(true, &[ONE, TWO], 0);
    let list = SetList::read(&file).unwrap().unwrap();
    let mut sets = list.sets();
    sets[1].parts[1].mesh = "l9.3DC".into();
    sets[1].parts[1].number = Some(1);
    let mut added = sets[0].clone();
    added.id = 2;
    sets.push(added);
    let changed = list.with(&sets).unwrap().write();
    let mut expected = mlx(true, &[ONE, TWO, ONE], 0);
    let at = expected.windows(6).position(|w| w == b"l2.3DC").unwrap();
    expected[at..at + 6].copy_from_slice(b"l9.3DC");
    expected[at + 7..at + 11].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(changed, expected);
    // The same sets give the same file.
    assert_eq!(list.with(&list.sets()).unwrap().write(), file);
}

#[test]
fn a_set_taken_out_renumbered_or_named_badly_is_refused_in_words() {
    let list = SetList::read(&mlx(true, &[ONE, TWO], 0)).unwrap().unwrap();
    let sets = list.sets();
    assert!(
        list.with(&sets[..1])
            .unwrap_err()
            .to_string()
            .contains("never taken out")
    );
    let mut renumbered = sets.clone();
    renumbered[1].id = 5;
    assert!(
        list.with(&renumbered)
            .unwrap_err()
            .to_string()
            .contains("keeps its number")
    );
    let mut slashed = sets.clone();
    slashed[0].parts[3].mesh = r"..\x.3DC".into();
    let e = list.with(&slashed).unwrap_err().to_string();
    assert!(
        e.contains("Set 0's hand mesh") && e.contains("cannot hold \\, /, :"),
        "{e}"
    );
    // A set's name is no file name, and the words do not call it one (t29 m-4).
    let mut named = sets.clone();
    named[0].name = "a/b".into();
    let e = list.with(&named).unwrap_err().to_string();
    assert!(
        e.contains("Set 0's name")
            && e.contains("cannot hold \\, /, :")
            && !e.contains("file name"),
        "{e}"
    );
    let mut numbered = SetList::read(&mlx(false, &[ONE], 0))
        .unwrap()
        .unwrap()
        .sets();
    numbered[0].parts[0].number = Some(1);
    let one = SetList::read(&mlx(false, &[ONE], 0)).unwrap().unwrap();
    assert!(
        one.with(&numbered)
            .unwrap_err()
            .to_string()
            .contains("no place for one")
    );
}

#[test]
fn an_mlx_file_is_the_profile_of_the_bodies_that_share_its_name() {
    let of = |path: &str| {
        bodies_of(path)
            .iter()
            .map(|b| (b.race, b.job, b.sex))
            .collect::<Vec<_>>()
    };
    assert_eq!(of(r"Character\Human\humf.MLX"), [(0, 0, 0), (0, 1, 0)]);
    assert_eq!(of(r"data\Character\Human\HUMM.mlx"), [(0, 5, 0)]);
    assert_eq!(of(r"Character\Vile\viwr.MLX"), [(2, 2, 1)]);
    assert_eq!(of(r"Character\Vile\viwm.MLX"), [(2, 4, 1), (2, 5, 1)]);
    assert!(of(r"Character\Human\other.MLX").is_empty());
}

fn names(out: &mut Vec<u8>, list: &[&str]) {
    out.extend((list.len() as u32).to_le_bytes());
    for name in list {
        put_text(out, name.as_bytes());
    }
}

/// An `.MLT` body part list with one row naming `mesh` and `texture`, read as the client reads it.
fn mlt(mesh: &str, texture: &str) -> Arc<TableDocument> {
    let mut out = b"ML2".to_vec();
    names(&mut out, &[mesh]);
    names(&mut out, &[texture]);
    out.extend(1u32.to_le_bytes());
    out.extend([0u8; 8]);
    out.extend(0u32.to_le_bytes());
    let store = legacy_layout::store().unwrap();
    let opened = raw_file::open(*b"MLT_", &out, LAYOUT, &store).unwrap();
    Arc::new(TableDocument::decode(&opened, &store).unwrap())
}

#[test]
fn a_set_is_drawn_on_its_body_in_place_of_its_four_parts() {
    let mut files: HashMap<String, Arc<TableDocument>> = HashMap::new();
    for part in ["upper", "hand", "lower", "foot", "face", "hair"] {
        files.insert(
            format!(r"Character\Human\humf_{part}.MLT"),
            mlt(&format!("{part}0.3DC"), "skin.dds"),
        );
    }
    let list = SetList::read(&mlx(true, &[ONE, TWO], 1)).unwrap().unwrap();
    let body = Body {
        race: 0,
        job: 1,
        sex: 0,
    };
    let mut read = Vec::new();
    let drawn = on_body(&list, 1, &body, &mut |path: &str| {
        read.push(path.to_owned());
        Ok(files.get(path).cloned())
    })
    .unwrap();
    let meshes: Vec<&str> = drawn.parts.iter().map(|p| p.mesh.as_str()).collect();
    assert_eq!(
        meshes,
        [
            r"Character\Human\3DC\face0.3DC",
            r"Character\Human\3DC\hair0.3DC",
            r"Character\Human\3DC\u2.3DC",
            r"Character\Human\3DC\l2.3DC",
            r"Character\Human\3DC\f2.3DC",
            r"Character\Human\3DC\h2.3DC",
        ]
    );
    // A part without a texture is drawn white; MLX2's number is the alpha byte; every part may be missing.
    assert_eq!(drawn.parts[4].texture, None);
    assert_eq!(
        drawn.parts[2].texture.as_deref(),
        Some(r"Character\Human\DDS\u2.dds")
    );
    assert_eq!(drawn.parts[2].alpha, 1);
    assert_eq!(drawn.optional, [0, 1, 2, 3, 4, 5]);
    assert!(drawn.worn);
    // No action list: said so, as for any body.
    assert!(drawn.notes[0].contains(r"humf_action.alt is not in this client"));
    assert_eq!(read.last().unwrap(), r"Character\Human\humf_action.alt");
    assert!(
        on_body(&list, 2, &body, &mut |_| Ok(None))
            .unwrap_err()
            .contains("no set 2")
    );
}
