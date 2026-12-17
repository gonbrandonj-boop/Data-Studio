//! Episode 8's BinarySData monsters, `DBMonsterData` with its six `DBMonsterText` files, over synthetic files: DB -> 36
//! with its colour and what Monster.SData has no place for listed; 36 -> DB keeps each row's six names and the
//! columns no legacy file holds; a new monster gets its name in all six and 0 there; a 31 table keeps the rows'
//! colours and gives a new one 1, 0, 50, 0; DB -> 36 -> DB and 36 -> DB -> 36 byte for byte.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::episode::{Change, change};
use crate::sdata::monster::{MonsterFile, MonsterRecord, NEW_COLOUR, TAIL};
use crate::sdata::{Kind, envelope};

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];
const COLUMNS: [&str; 9] = [
    "id",
    "image",
    "level",
    "ai",
    "exp",
    "colortype",
    "colorhue",
    "colorsaturation",
    "colorlight",
];

/// An Episode 8 table: a 0x80-byte head, the column names, the rows of 8-byte cells.
fn table(columns: &[&str], rows: &[Vec<i64>]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend(rows.iter().flatten().flat_map(|c| c.to_le_bytes()));
    out
}

/// A text file keyed by id: each row's name.
fn texts(rows: &[(i64, String)]) -> Vec<u8> {
    let mut out = table(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (id, name) in rows {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    out
}

/// Monsters 0 (Wolf: image 7, level 3, exp 50, hue 288) and 2 (Orc: level 9, ai 300, the drawn colour); no 1. Named
/// `<name> <LANG>` in each language.
fn base_with(columns: &[&str]) -> Vec<(String, Vec<u8>)> {
    let wolf = [0, 7, 3, 0, 50, 1, 288, 50, 0];
    let orc = [2, 0, 9, 300, 0, 1, 0, 50, 0];
    let pick = |row: [i64; 9]| {
        let at = |c: &&str| COLUMNS.iter().position(|n| n == c).unwrap();
        columns.iter().map(|c| row[at(c)]).collect::<Vec<i64>>()
    };
    let data = table(columns, &[pick(wolf), pick(orc)]);
    let mut files = vec![("DBMonsterData.SData".to_owned(), data)];
    for lang in LANGUAGES {
        let rows = [(0, format!("Wolf {lang}")), (2, format!("Orc {lang}"))];
        files.push((format!("DBMonsterText_{lang}.SData"), texts(&rows)));
    }
    files
}

fn base() -> Vec<(String, Vec<u8>)> {
    base_with(&COLUMNS)
}

fn usa(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    vec![files[0].clone(), files[6].clone()]
}

fn lines(change: &Change) -> Vec<String> {
    change.lost.iter().map(|l| l.line()).collect()
}

fn monster_sdata(file: &MonsterFile) -> [(String, Vec<u8>); 1] {
    [("Monster.SData".to_owned(), file.write())]
}

fn tail(image: u8, level: u8) -> [u8; TAIL] {
    let mut tail = [0; TAIL];
    (tail[0], tail[2]) = (image, level);
    tail
}

#[test]
fn a_db_table_becomes_36_with_its_colour_and_lists_what_monster_sdata_has_no_place_for() {
    let made = change(Kind::Monster, &usa(&base()), "ep8", Some(false), &[]).unwrap();
    let file = MonsterFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.monsters.len(), 3);
    assert_eq!(file.monsters[0].name, b"Wolf USA\0");
    assert_eq!(file.monsters[0].tail, tail(7, 3));
    // Id 1 has no row: the game's empty record, and the colour drawn without one.
    assert_eq!(file.monsters[1].tail, [0; TAIL]);
    assert_eq!(file.monsters[2].tail[4], 300u16 as u8);
    assert_eq!(
        file.colours,
        [[1, 0x20, 0x01, 50, 0], NEW_COLOUR, NEW_COLOUR]
    );
    let lost = lines(&made);
    assert!(
        lost.iter()
            .any(|l| l.starts_with("ai (too large") && l.ends_with(": 1 monster (2)")),
        "{lost:?}"
    );
    assert!(
        lost.iter()
            .any(|l| l.contains("(exp)") && l.ends_with(": 1 monster (0)")),
        "{lost:?}"
    );
    assert!(
        lost.iter().any(|l| l.contains("DBMonsterText_BRZ")),
        "{lost:?}"
    );
    // Into a 31-byte form the hue is listed too.
    let made = change(Kind::Monster, &usa(&base()), "ep6", Some(false), &[]).unwrap();
    let lost = lines(&made);
    assert!(
        lost.iter()
            .any(|l| l.starts_with("colorhue") && l.ends_with(": 1 monster (0)")),
        "{lost:?}"
    );
}

#[test]
fn a_db_table_without_colour_columns_gives_the_drawn_colour() {
    let files = base_with(&COLUMNS[..5]);
    let made = change(Kind::Monster, &usa(&files), "ep8", Some(false), &[]).unwrap();
    let file = MonsterFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.colours, [NEW_COLOUR; 3]);
    assert!(
        made.filled.iter().any(|f| f.contains("1, 0, 50, 0")),
        "{:?}",
        made.filled
    );
}

#[test]
fn db_to_36_and_back_gives_the_seven_files_byte_for_byte() {
    let files = base();
    for target in ["ep8", "ep6"] {
        let made = change(Kind::Monster, &usa(&files), target, Some(false), &[]).unwrap();
        let back = change(
            Kind::Monster,
            &monster_sdata(&MonsterFile::parse(&made.outputs[0].bytes).unwrap()),
            "ep8-db",
            None,
            &files,
        )
        .unwrap();
        assert_eq!(back.outputs.len(), 7, "{target}");
        for (out, was) in back.outputs.iter().zip(&files) {
            assert_eq!(out.name, was.0, "{target}");
            assert!(out.bytes == was.1, "{target}: {}", out.name);
        }
        assert!(back.lost.is_empty(), "{target}: {:?}", lines(&back));
    }
}

#[test]
fn a_36_table_into_the_db_keeps_each_rows_six_names_and_gives_a_new_monster_its_name_in_all_six() {
    let file = MonsterFile {
        monsters: vec![
            MonsterRecord {
                name: b"Wolf USA\0".to_vec(),
                tail: tail(8, 3),
            },
            MonsterRecord {
                name: b"Imp\0".to_vec(),
                tail: tail(1, 1),
            },
            MonsterRecord {
                name: b"Ogre\0".to_vec(),
                tail: tail(0, 9),
            },
            MonsterRecord {
                name: b"Bat\0".to_vec(),
                tail: tail(2, 2),
            },
        ],
        colours: vec![
            [1, 0x20, 0x01, 50, 0],
            [1, 5, 0, 50, 0],
            NEW_COLOUR,
            NEW_COLOUR,
        ],
    };
    let files = base();
    let made = change(Kind::Monster, &monster_sdata(&file), "ep8-db", None, &files).unwrap();
    assert_eq!(made.outputs.len(), 7);
    let lost = lines(&made);
    // Orc's row keeps its own six names; "Ogre" is none of them.
    assert!(
        lost.iter()
            .any(|l| l.starts_with("name (not kept") && l.ends_with(": 1 monster (2)")),
        "{lost:?}"
    );
    assert!(
        made.filled
            .iter()
            .any(|f| f.contains("exp") && f.contains("1, 3")),
        "{:?}",
        made.filled
    );
    // Wolf's row keeps Episode 8's other columns though the table's model there is another one.
    assert!(
        made.filled
            .iter()
            .any(|f| f.starts_with("exp, money") && f.contains(" 1 monster (0):")),
        "{:?}",
        made.filled
    );
    for (l, lang) in LANGUAGES.iter().enumerate() {
        let source = [made.outputs[0].clone(), made.outputs[l + 1].clone()];
        let source: Vec<(String, Vec<u8>)> =
            source.into_iter().map(|o| (o.name, o.bytes)).collect();
        let back = change(Kind::Monster, &source, "ep8", Some(false), &[]).unwrap();
        let back = MonsterFile::parse(&back.outputs[0].bytes).unwrap();
        assert_eq!(back.monsters[0].name, format!("Wolf {lang}\0").as_bytes());
        assert_eq!(back.monsters[1].name, b"Imp\0");
        assert_eq!(back.monsters[2].name, format!("Orc {lang}\0").as_bytes());
        assert_eq!(back.monsters[3].name, b"Bat\0");
        for i in 0..4 {
            assert_eq!(back.monsters[i].tail, file.monsters[i].tail, "{lang} {i}");
        }
        assert_eq!(back.colours, file.colours, "{lang}");
    }
}

#[test]
fn a_31_table_into_the_db_keeps_each_rows_colour_and_gives_a_new_monster_1_0_50_0() {
    let file = MonsterFile {
        monsters: vec![
            MonsterRecord {
                name: b"Wolf USA\0".to_vec(),
                tail: tail(7, 3),
            },
            MonsterRecord {
                name: b"Imp\0".to_vec(),
                tail: tail(1, 1),
            },
        ],
        colours: Vec::new(),
    };
    let made = change(
        Kind::Monster,
        &monster_sdata(&file),
        "ep8-db",
        None,
        &base(),
    )
    .unwrap();
    let lost = lines(&made);
    assert_eq!(
        lost,
        [
            "monsters of Episode 8's files the table does not have (removed from them): 1 monster (2)"
        ]
    );
    assert!(
        made.filled
            .iter()
            .any(|f| f.contains("1, 0, 50, 0") && f.contains("(1)")),
        "{:?}",
        made.filled
    );
    let source: Vec<(String, Vec<u8>)> = [&made.outputs[0], &made.outputs[6]]
        .into_iter()
        .map(|o| (o.name.clone(), o.bytes.clone()))
        .collect();
    let back = change(Kind::Monster, &source, "ep8", Some(false), &[]).unwrap();
    let back = MonsterFile::parse(&back.outputs[0].bytes).unwrap();
    assert_eq!(back.colours, [[1, 0x20, 0x01, 50, 0], NEW_COLOUR]);
}

#[test]
fn a_36_table_goes_into_the_db_and_back_byte_for_byte() {
    let source = change(Kind::Monster, &usa(&base()), "ep8", Some(true), &[]).unwrap();
    let source = [("Monster.SData".to_owned(), source.outputs[0].bytes.clone())];
    let made = change(Kind::Monster, &source, "ep8-db", None, &base()).unwrap();
    let pair: Vec<(String, Vec<u8>)> = [&made.outputs[0], &made.outputs[6]]
        .into_iter()
        .map(|o| (o.name.clone(), o.bytes.clone()))
        .collect();
    let back = change(Kind::Monster, &pair, "ep8", Some(true), &[]).unwrap();
    assert!(
        envelope::open(&back.outputs[0].bytes).unwrap() == envelope::open(&source[0].1).unwrap()
    );
}

#[test]
fn episode_8s_binarysdata_needs_its_base_and_is_no_source_of_itself() {
    let file = [(
        "Monster.SData".to_owned(),
        MonsterFile {
            monsters: Vec::new(),
            colours: Vec::new(),
        }
        .write(),
    )];
    let e = change(Kind::Monster, &file, "ep8-db", None, &[]).unwrap_err();
    assert!(e.to_string().contains("DBMonsterData.SData"), "{e}");
    let e = change(Kind::Monster, &usa(&base()), "ep8-db", None, &base()).unwrap_err();
    assert!(e.to_string().contains("already"), "{e}");
}

/// Files without an `ai` column or a colour: the values they have no place for are listed, by field
/// and monster.
#[test]
fn files_without_some_columns_list_the_values_they_have_no_place_for() {
    let mut imp = tail(1, 1);
    imp[4] = 1;
    let file = MonsterFile {
        monsters: vec![
            MonsterRecord {
                name: b"Wolf USA\0".to_vec(),
                tail: tail(7, 3),
            },
            MonsterRecord {
                name: b"Imp\0".to_vec(),
                tail: imp,
            },
            MonsterRecord {
                name: b"Orc USA\0".to_vec(),
                tail: tail(0, 9),
            },
        ],
        colours: vec![[1, 0x20, 0x01, 50, 0], NEW_COLOUR, NEW_COLOUR],
    };
    let files = base_with(&["id", "image", "level", "exp"]);
    let made = change(Kind::Monster, &monster_sdata(&file), "ep8-db", None, &files).unwrap();
    let lost = lines(&made);
    let no_place = "(Episode 8's files have no place for it)";
    assert_eq!(
        lost,
        [
            format!("ai {no_place}: 1 monster (1)"),
            format!("colorhue {no_place}: 1 monster (0)"),
        ]
    );
}

/// A monster a text file lists twice with another name: the table holds the last, the earlier one is
/// listed.
#[test]
fn a_name_listed_twice_in_the_text_file_is_listed() {
    let mut source = usa(&base());
    let rows = [
        (0, "Old Wolf".to_owned()),
        (0, "Wolf USA".to_owned()),
        (2, "Orc USA".to_owned()),
    ];
    source[1].1 = texts(&rows);
    let made = change(Kind::Monster, &source, "ep8", Some(false), &[]).unwrap();
    let file = MonsterFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.monsters[0].name, b"Wolf USA\0");
    let words = "earlier names of a monster listed twice in DBMonsterText_USA.SData (the last one is kept): 1 monster (0)";
    assert!(
        lines(&made).iter().any(|l| l == words),
        "{:?}",
        lines(&made)
    );
}
