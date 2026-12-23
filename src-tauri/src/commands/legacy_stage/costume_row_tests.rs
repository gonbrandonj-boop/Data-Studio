//! A costume table's own row on the stage: the six rows it names, drawn on a whole body from that table as the record
//! editor has it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::looks::{COSTUMES, EP8_COSTUMES};
use studio_formats::sdata::envelope;
use studio_formats::tables::Step;
use studio_formats::tables::looks::Body;
use studio_formats::tables::session::FieldEdit;

use super::target;
use super::tests::{Opened, character, list, mlt_rows};

const NONE: u32 = u32::MAX;
const HUMF_LOWER: &str = r"Character\Human\humf_lower.MLT";
const HUMF_HELMET: &str = r"Character\Human\humf_helmet.MLT";
const ELMR_LOWER: &str = r"Character\Elf\elmr_lower.MLT";

/// `Item\DualLayerClothes.SData` as Episode 6 keeps it: a count, then each record's index and six rows.
fn costumes(records: &[(u16, [u16; 6])]) -> Vec<u8> {
    let mut plain = (records.len() as u32).to_le_bytes().to_vec();
    for (index, parts) in records {
        plain.extend(index.to_le_bytes());
        plain.extend(parts.iter().flat_map(|p| p.to_le_bytes()));
    }
    envelope::seal(&plain).unwrap()
}

/// `BinarySData\DBDualLayerClothesData.SData` as Episode 8 keeps the same records: a table of whole numbers.
pub(super) fn db_costumes(records: &[(u16, [u16; 6])]) -> Vec<u8> {
    let columns = ["id", "top", "hand", "bottom", "shoe", "empty", "helmet"];
    let mut out = vec![0; 0x80];
    out.extend((columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((records.len() as u32).to_le_bytes());
    for (index, parts) in records {
        out.extend(i64::from(*index).to_le_bytes());
        out.extend(parts.iter().flat_map(|p| i64::from(*p).to_le_bytes()));
    }
    out
}

/// The small client with these costume tables. A Human man has a list for his legs (row 1: `lo.3DC`, row 2:
/// `lo_c.3DC`) and for his head (row 1: `hat.3DC`), an Elf man one for his legs; no body has any other list.
pub(super) fn closet(tables: Vec<(&'static str, Vec<u8>)>) -> Opened {
    let dds = || b"DDS ".to_vec();
    let mut more = vec![
        (
            HUMF_LOWER,
            mlt_rows(
                &["lo.3DC", "lo_c.3DC"],
                &["lo.dds"],
                &[(0, NONE), (0, 0), (1, 0)],
            ),
        ),
        (
            HUMF_HELMET,
            mlt_rows(&["hat.3DC"], &["hat.dds"], &[(NONE, NONE), (0, 0)]),
        ),
        (
            ELMR_LOWER,
            mlt_rows(&["ello.3DC"], &[], &[(0, NONE), (0, NONE), (0, NONE)]),
        ),
        (r"Character\Human\3DC\lo.3DC", character()),
        (r"Character\Human\3DC\lo_c.3DC", character()),
        (r"Character\Human\3DC\hat.3DC", character()),
        (r"Character\Human\DDS\lo.dds", dds()),
        (r"Character\Human\DDS\hat.dds", dds()),
        (r"Character\Elf\3DC\ello.3DC", character()),
    ];
    more.extend(tables);
    Opened::with(Some(3), more)
}

const RECORDS: [(u16, [u16; 6]); 2] = [(1, [1, 0, 1, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])];

/// The meshes drawn for the legs and the head, the parts these costumes dress: the small client's own lists draw
/// row 0 of the Human's upper body and his face besides.
fn meshes(t: &super::ClientTarget) -> Vec<&str> {
    let own = |mesh: &&str| {
        ["lo", "hat", "ello"]
            .iter()
            .any(|n| mesh.contains(&format!(r"\{n}")))
    };
    t.parts
        .iter()
        .map(|p| p.mesh.as_str())
        .filter(own)
        .collect()
}

#[test]
fn a_costume_tables_row_is_drawn_on_a_body_by_the_six_rows_it_names() {
    let o = closet(vec![(COSTUMES, costumes(&RECORDS))]);
    let table = o.table(COSTUMES);
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    assert_eq!((t.kind, t.worn), ("costume", true));
    assert_eq!(
        meshes(&t),
        [
            r"Character\Human\3DC\lo_c.3DC",
            r"Character\Human\3DC\hat.3DC"
        ]
    );
    // The record says nothing of who wears it: every character there is can be picked, the first one first.
    assert_eq!(t.bodies.len(), 24);
    assert_eq!(t.bodies[0], Body::default());
    assert!(
        t.notes.iter().all(|n| !n.contains("costume")),
        "{:?}",
        t.notes
    );
    // Another body draws its own lists' rows: the Elf's legs, and no head, for he has no list of it.
    let elf = Body {
        race: 1,
        job: 2,
        sex: 0,
    };
    assert!(t.bodies.contains(&elf));
    let t = target(&o.state, table, &list("records"), 1, &[], Some(elf)).unwrap();
    assert_eq!(meshes(&t), [r"Character\Elf\3DC\ello.3DC"]);
}

#[test]
fn a_row_typed_and_not_applied_is_drawn_as_typed() {
    let o = closet(vec![(COSTUMES, costumes(&RECORDS))]);
    let table = o.table(COSTUMES);
    let legs = FieldEdit {
        path: vec![Step::Field("parts".to_owned()), Step::Index(2)],
        text: "1".to_owned(),
    };
    let t = target(&o.state, table, &list("records"), 1, &[legs], None).unwrap();
    assert_eq!(
        meshes(&t),
        [
            r"Character\Human\3DC\lo.3DC",
            r"Character\Human\3DC\hat.3DC"
        ]
    );
    // Nothing was written: the row draws its own rows again.
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    assert_eq!(meshes(&t)[0], r"Character\Human\3DC\lo_c.3DC");
}

#[test]
fn a_part_row_past_the_end_of_a_bodys_list_is_said_for_that_body() {
    let o = closet(vec![(COSTUMES, costumes(&RECORDS))]);
    let table = o.table(COSTUMES);
    let legs = FieldEdit {
        path: vec![Step::Field("parts".to_owned()), Step::Index(2)],
        text: "7".to_owned(),
    };
    let t = target(&o.state, table, &list("records"), 1, &[legs], None).unwrap();
    // The head is still drawn; the legs are left out, as the game leaves them out.
    assert_eq!(meshes(&t), [r"Character\Human\3DC\hat.3DC"]);
    let said: Vec<_> = (t.notes.iter())
        .filter(|n| n.contains("draws nothing on this character"))
        .collect();
    assert_eq!(
        said,
        ["humf_lower.MLT has 3 rows: its row 7 draws nothing on this character."]
    );
    // A row the list has says nothing, whatever it draws.
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    assert!(
        t.notes.iter().all(|n| !n.contains("draws nothing")),
        "{:?}",
        t.notes
    );
}

#[test]
fn a_body_that_draws_nothing_of_a_costume_says_which_rows_its_lists_lack() {
    let nothing = [(3, [90, 90, 90, 90, 90, 90]), (3, [0, 0, 2, 0, 0, 1])];
    let o = closet(vec![(COSTUMES, costumes(&nothing))]);
    let table = o.table(COSTUMES);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    // The body bar stays, so another character can be picked.
    assert!(t.parts.is_empty());
    assert_eq!(t.bodies.len(), 24);
    let why = t.refused.unwrap();
    assert!(
        why.contains("humf_lower.MLT has 3 rows: its row 90 draws nothing"),
        "{why}"
    );
    assert!(
        why.contains("humf_helmet.MLT has 2 rows: its row 90 draws nothing"),
        "{why}"
    );
    // The later row with the same costume model is refused for the row the game takes, and says so.
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    let why = t.refused.unwrap();
    assert!(
        why.contains("Row 0 of this table has the same costume model"),
        "{why}"
    );
}

#[test]
fn a_later_row_with_a_costume_model_an_earlier_one_has_draws_the_earlier_one_and_says_so() {
    let twice = [(3, [0, 0, 1, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])];
    let o = closet(vec![(COSTUMES, costumes(&twice))]);
    let table = o.table(COSTUMES);
    let t = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    assert_eq!(meshes(&t), [r"Character\Human\3DC\lo.3DC"]);
    assert_eq!(
        t.notes
            .iter()
            .filter(|n| n.starts_with("Row 0 of this table has the same costume model"))
            .count(),
        1,
        "{:?}",
        t.notes
    );
    let first = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert!(
        first.notes.iter().all(|n| !n.starts_with("Row ")),
        "{:?}",
        first.notes
    );
}

#[test]
fn beside_episode_8s_costume_table_the_older_file_is_drawn_as_it_is_and_said_not_to_be_read() {
    let newer = [(3, [0, 0, 1, 0, 0, 0])];
    let o = closet(vec![
        (COSTUMES, costumes(&RECORDS)),
        (EP8_COSTUMES, db_costumes(&newer)),
    ]);
    // The older file's row draws what that file names, not what the game's table names for the model.
    let older = o.table(COSTUMES);
    let t = target(&o.state, older, &list("records"), 1, &[], None).unwrap();
    assert_eq!(meshes(&t)[0], r"Character\Human\3DC\lo_c.3DC");
    let said = |t: &super::ClientTarget| t.notes.iter().any(|n| n.contains("not this file"));
    assert!(said(&t), "{:?}", t.notes);
    // Episode 8's own table draws its own row, with nothing to say.
    let game = o.table(EP8_COSTUMES);
    let t = target(&o.state, game, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), [r"Character\Human\3DC\lo.3DC"]);
    assert!(!said(&t), "{:?}", t.notes);
}

#[test]
fn episode_8s_costume_table_takes_the_last_row_of_a_costume_model() {
    // Its loader lets a later row of an id replace an earlier one (the client of 2026, 0x140057560).
    let twice = [(3, [0, 0, 1, 0, 0, 0]), (3, [0, 0, 2, 0, 0, 1])];
    let o = closet(vec![(EP8_COSTUMES, db_costumes(&twice))]);
    let table = o.table(EP8_COSTUMES);
    let first = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(
        meshes(&first),
        [
            r"Character\Human\3DC\lo_c.3DC",
            r"Character\Human\3DC\hat.3DC"
        ]
    );
    let said = |t: &super::ClientTarget| {
        (t.notes.iter())
            .filter(|n| {
                n.starts_with("Row 1 of this table has the same costume model after this one")
            })
            .count()
    };
    assert_eq!(said(&first), 1, "{:?}", first.notes);
    // The last row is the one the game takes: it has nothing to say.
    let last = target(&o.state, table, &list("records"), 1, &[], None).unwrap();
    assert_eq!(meshes(&last), meshes(&first));
    assert!(
        last.notes.iter().all(|n| !n.starts_with("Row ")),
        "{:?}",
        last.notes
    );
}

#[test]
fn episode_8s_costume_table_does_not_give_the_face() {
    // Its game keeps the character's own face in a costume (the client of 2026, 0x140074700): the fifth column is
    // said, not drawn.
    let o = closet(vec![(
        EP8_COSTUMES,
        db_costumes(&[(3, [0, 0, 2, 0, 7, 1])]),
    )]);
    let table = o.table(EP8_COSTUMES);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    let said: Vec<_> = (t.notes.iter())
        .filter(|n| n.starts_with("Face is 7 in the row the game takes"))
        .collect();
    assert_eq!(said.len(), 1, "{:?}", t.notes);
    assert!(
        t.notes.iter().all(|n| !n.contains("its row 7")),
        "{:?}",
        t.notes
    );
    // The older file's fifth column is left as it was read before: nothing is said of it.
    let o = closet(vec![(COSTUMES, costumes(&[(3, [0, 0, 2, 0, 7, 1])]))]);
    let table = o.table(COSTUMES);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert!(
        t.notes.iter().all(|n| !n.starts_with("Face is")),
        "{:?}",
        t.notes
    );
}

#[test]
fn a_row_the_table_has_not_draws_nothing() {
    let o = closet(vec![(COSTUMES, costumes(&RECORDS))]);
    let table = o.table(COSTUMES);
    let e = target(&o.state, table, &list("records"), 9, &[], None).unwrap_err();
    assert!(e.message.contains("no row 9"), "{}", e.message);
}
