//! A transformation table's own row on the stage: its six rows on the body of whoever is transformed, none where it
//! has 0, as the client of 2026 draws a transformation (0x140074CC0, 0x1400750E0).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;
use studio_formats::tables::looks::Body;
use studio_formats::tables::session::FieldEdit;

use super::costume_row_tests::closet;
use super::target;
use super::tests::{character, list, mlt_rows};

const TRANSFORMS: &str = r"BinarySData\DBTransformModelData.SData";

/// `BinarySData\DBTransformModelData.SData`: a table of whole numbers under the game's own column names.
fn transforms(records: &[(u32, [u16; 6])]) -> Vec<u8> {
    let columns = ["id", "top", "hand", "bottom", "shoe", "empty", "helmet"];
    let mut out = vec![0; 0x80];
    out.extend((columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((records.len() as u32).to_le_bytes());
    for (id, parts) in records {
        out.extend(i64::from(*id).to_le_bytes());
        out.extend(parts.iter().flat_map(|p| i64::from(*p).to_le_bytes()));
    }
    out
}

/// Every mesh drawn, by its file name.
fn meshes(t: &super::ClientTarget) -> Vec<&str> {
    (t.parts.iter())
        .map(|p| p.mesh.rsplit('\\').next().unwrap_or_default())
        .collect()
}

const ELF: Body = Body {
    race: 1,
    job: 2,
    sex: 0,
};

#[test]
fn a_transformation_row_is_drawn_by_its_own_six_rows_and_nothing_else() {
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 2, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!((t.kind, t.worn), ("costume", true));
    // The legs' row 2 and the head's row 1 of the Human man's lists; no bare upper body, no face and no hair, which a
    // character that is not transformed has.
    assert_eq!(meshes(&t), ["lo_c.3DC", "hat.3DC"]);
    // The row says nothing of who is transformed: every character there is can be picked.
    assert_eq!(t.bodies.len(), 24);
    assert_eq!(t.bodies[0], Body::default());
    // What the picture cannot show is said: the game leaves the upper part and the feet as they were.
    let kept: Vec<_> = (t.notes.iter())
        .filter(|n| n.starts_with("Upper and Feet are 0: the game changes nothing there"))
        .collect();
    assert_eq!(kept.len(), 1, "{:?}", t.notes);
    assert!(
        t.notes.iter().all(|n| !n.contains("helmet.MLT")),
        "{:?}",
        t.notes
    );
}

#[test]
fn a_part_of_0_is_no_part_though_row_0_of_the_list_has_a_mesh() {
    // Row 0 of the Human man's legs is a mesh (lo.3DC): a costume's 0 draws it, a transformation's does not.
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 0, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["hat.3DC"]);
}

#[test]
fn a_transformation_without_a_head_draws_no_hair() {
    // The Human man has hair here (row 0 of his hair list): a character that is not transformed shows it under no
    // helmet, a transformed one has no part where its row has 0.
    let hair = mlt_rows(&["hair.3DC"], &[], &[(0, u32::MAX)]);
    let o = closet(vec![
        (TRANSFORMS, transforms(&[(1, [0, 0, 2, 0, 0, 0])])),
        (r"Character\Human\humf_hair.MLT", hair),
        (r"Character\Human\3DC\hair.3DC", character()),
    ]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["lo_c.3DC"]);
}

#[test]
fn another_body_draws_its_own_lists_rows_and_is_told_where_its_head_comes_from() {
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 2, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], Some(ELF)).unwrap();
    // The Elf has a list for his legs and none for his head.
    assert_eq!(meshes(&t), ["ello.3DC"]);
    let head: Vec<_> = (t.notes.iter())
        .filter(|n| n.starts_with("Head is taken from elmr_helmet.MLT here."))
        .collect();
    assert_eq!(head.len(), 1, "{:?}", t.notes);
    assert!(head[0].contains("elmr_hair.MLT"), "{}", head[0]);
}

#[test]
fn a_row_typed_and_not_applied_is_drawn_as_typed() {
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 2, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let legs = FieldEdit {
        path: vec![Step::Field("parts".to_owned()), Step::Index(2)],
        text: "1".to_owned(),
    };
    let t = target(&o.state, table, &list("records"), 0, &[legs], None).unwrap();
    assert_eq!(meshes(&t), ["lo.3DC", "hat.3DC"]);
    // Nothing was written: the row draws its own rows again.
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["lo_c.3DC", "hat.3DC"]);
}

#[test]
fn a_row_past_the_end_of_a_bodys_list_is_said_and_a_0_is_not() {
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 9, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["hat.3DC"]);
    let said: Vec<_> = (t.notes.iter())
        .filter(|n| n.contains("draws nothing on this character"))
        .collect();
    assert_eq!(
        said,
        ["humf_lower.MLT has 3 rows: its row 9 draws nothing on this character."]
    );
}

#[test]
fn a_row_that_draws_nothing_on_a_body_is_refused_with_what_the_game_does() {
    let o = closet(vec![(
        TRANSFORMS,
        transforms(&[(1, [0; 6]), (2, [0, 0, 9, 0, 0, 9])]),
    )]);
    let table = o.table(TRANSFORMS);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert!(t.parts.is_empty());
    // The body bar stays, so another character can be picked.
    assert_eq!(t.bodies.len(), 24);
    let why = t.refused.unwrap();
    assert!(why.contains("Upper and Feet are 0"), "{why}");
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    let why = t.refused.unwrap();
    assert!(
        why.contains("humf_lower.MLT has 3 rows: its row 9 draws nothing"),
        "{why}"
    );
    assert!(
        why.contains("humf_helmet.MLT has 2 rows: its row 9 draws nothing"),
        "{why}"
    );
}

#[test]
fn a_row_the_table_has_not_draws_nothing() {
    let o = closet(vec![(TRANSFORMS, transforms(&[(1, [0, 0, 2, 0, 0, 1])]))]);
    let table = o.table(TRANSFORMS);
    let e = target(&o.state, table, &list("records"), 9, &[], None).unwrap_err();
    assert!(
        e.message.contains("the transformation table has no row 9"),
        "{}",
        e.message
    );
}
