//! Episode 8's `DBSkillData` and `DBNpcSkillData` with their six text files and skills,
//! over synthetic files: DB -> 15 levels lists the tactic zone bound and fills a level the rows lack as the game does;
//! DB -> 15 -> DB gives the files back; 15 -> DB keeps each row's six texts and tactic zone bound, gives a new row its
//! text in all six, and lists the base's levels the table does not have; NPC skills have no tactic zone bound.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::Kind;
use crate::sdata::episode::change;
use crate::sdata::episode_db::LANGUAGES;
use crate::sdata::episode_skill::NPC_FIRST;
use crate::sdata::skill::SkillFile;
use crate::sdata::skill_old::OLD_TAIL;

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

/// A text file of the two skill keys: each row's name and description.
fn texts(rows: &[((i64, i64), String)]) -> Vec<u8> {
    let mut out = table(&["id", "skilllevel", "name", "text"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for ((id, level), name) in rows {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&level.to_le_bytes());
        for text in [name.as_bytes(), b"Hits."] {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

const COLUMNS: [&str; 6] = [
    "id",
    "skilllevel",
    "image",
    "toggletype",
    "abilitytype4",
    "tacticzonebound",
];
const KEYS: [(i64, i64); 4] = [(1, 1), (1, 2), (2, 1), (1, 4)];

/// Skill 1's levels 1, 2 and 4 and skill 2's level 1 (`bound` the tactic zone bound of 1:2), named `<name> <LANG>` in
/// each language; the NPC skills' files have no tactic zone bound.
fn base(npc: bool) -> Vec<(String, Vec<u8>)> {
    let (data, text) = if npc {
        ("DBNpcSkillData", "DBNpcSkillText")
    } else {
        ("DBSkillData", "DBSkillText")
    };
    let rows = [
        vec![1, 1, 300, 0, 0, 0],
        vec![1, 2, 301, 2, 9, 3],
        vec![2, 1, 302, 0, 0, 0],
        vec![1, 4, 303, 0, 0, 0],
    ];
    let columns = &COLUMNS[..COLUMNS.len() - usize::from(npc)];
    let rows: Vec<Vec<i64>> = rows.iter().map(|r| r[..columns.len()].to_vec()).collect();
    let mut files = vec![(format!("{data}.SData"), table(columns, &rows))];
    for lang in LANGUAGES {
        let rows: Vec<((i64, i64), String)> = KEYS
            .iter()
            .map(|&(id, level)| ((id, level), format!("Skill {id}:{level} {lang}")))
            .collect();
        files.push((format!("{text}_{lang}.SData"), texts(&rows)));
    }
    files
}

fn usa(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    vec![files[0].clone(), files[6].clone()]
}

fn wide(npc: bool) -> Vec<u8> {
    let kind = if npc { Kind::NpcSkill } else { Kind::Skill };
    let made = change(kind, &usa(&base(npc)), "ep6", Some(false), &[]).unwrap();
    made.outputs[0].bytes.clone()
}

#[test]
fn a_db_skill_table_becomes_15_levels_and_lists_its_tactic_zone_bound() {
    // Its form: Episode 8's BinarySData, no row of one length.
    let form = crate::sdata::episode::form(Kind::Skill, &usa(&base(false))).unwrap();
    assert_eq!(
        (form.row, form.levels, form.targets),
        (None, None, vec!["ep8-db"])
    );
    let made = change(Kind::Skill, &usa(&base(false)), "ep6", Some(false), &[]).unwrap();
    let bound = made
        .lost
        .iter()
        .find(|l| l.what == "tactic_zone_bound")
        .unwrap();
    assert_eq!(bound.line(), "tactic_zone_bound: 1 skill level (1:2)");
    let languages = made
        .lost
        .iter()
        .filter(|l| l.what.starts_with("texts in DBSkillText_"));
    assert_eq!(languages.count(), 5, "{:?}", made.lost);
    assert_eq!(made.outputs[0].name, "Skill.SData");
    let file = SkillFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.skills.len(), 2);
    let level = &file.skills[0][1];
    assert_eq!(
        (
            level.tail[0],
            level.tail[1],
            level.tail[2],
            level.tail[6],
            level.tail[97]
        ),
        (2, 45, 1, 2, 9)
    );
    assert_eq!(level.name, b"Skill 1:2 USA\0");
    // A level the rows lack is the game's empty record.
    let empty = &file.skills[0][2];
    assert_eq!(
        (&empty.name[..], &empty.description[..]),
        (&b"\0"[..], &b"\0"[..])
    );
    assert!(empty.tail.iter().all(|&b| b == 0));
}

#[test]
fn db_to_15_levels_and_back_gives_the_db_files_byte_for_byte() {
    for npc in [false, true] {
        let kind = if npc { Kind::NpcSkill } else { Kind::Skill };
        let source = [(kind.file_name().to_owned(), wide(npc))];
        let back = change(kind, &source, "ep8-db", None, &base(npc)).unwrap();
        assert!(back.lost.is_empty(), "{:?}", back.lost);
        let files: Vec<(String, Vec<u8>)> = back
            .outputs
            .into_iter()
            .map(|o| (o.name, o.bytes))
            .collect();
        assert!(files == base(npc), "{kind:?}");
    }
}

#[test]
fn a_15_level_table_into_the_db_keeps_each_rows_six_texts_and_bound_and_gives_a_new_row_its_text_in_all_six()
 {
    let mut file = SkillFile::parse(&wide(false)).unwrap();
    file.skills[0][0].name = b"Renamed\0".to_vec();
    file.skills[0][1].tail[2] = 2;
    file.skills[1][2].name = b"New\0".to_vec();
    file.skills[1][2].description = b"Hits.\0".to_vec();
    file.skills[1][2].tail[0] = 3;
    let source = [("Skill.SData".to_owned(), file.write())];
    let made = change(Kind::Skill, &source, "ep8-db", None, &base(false)).unwrap();
    let name = made
        .lost
        .iter()
        .find(|l| l.what.starts_with("name"))
        .unwrap();
    assert_eq!(name.rows, ["1:1"], "{:?}", made.lost);
    let filled = made
        .filled
        .iter()
        .find(|f| f.starts_with("tactic_zone_bound"));
    assert!(
        filled.is_some_and(|f| f.contains("2:3")),
        "{:?}",
        made.filled
    );
    assert_eq!(made.outputs.len(), 7);
    for (i, lang) in LANGUAGES.iter().enumerate() {
        let mut rows: Vec<((i64, i64), String)> = KEYS
            .iter()
            .map(|&(id, level)| ((id, level), format!("Skill {id}:{level} {lang}")))
            .collect();
        // The writer puts a new row after the row of the record before it (2:1).
        rows.insert(3, ((2, 3), "New".to_owned()));
        assert!(
            made.outputs[i + 1].bytes == texts(&rows),
            "{lang}: own texts kept, the new row's in all six"
        );
    }
    // Back as 15 levels: the image edit, and 1:2 keeps its tactic zone bound.
    let back = [made.outputs[0].clone(), made.outputs[6].clone()].map(|o| (o.name, o.bytes));
    let again = change(Kind::Skill, &back, "ep6", Some(false), &[]).unwrap();
    let bound = again
        .lost
        .iter()
        .find(|l| l.what == "tactic_zone_bound")
        .unwrap();
    assert_eq!(bound.rows, ["1:2"]);
    let file = SkillFile::parse(&again.outputs[0].bytes).unwrap();
    assert_eq!(file.skills[0][1].tail[1..3], [45, 2]);
    assert_eq!(file.skills[1][2].name, b"New\0");
}

#[test]
fn three_levels_into_the_db_remove_and_list_the_bases_later_levels() {
    let ep4 = super::tests::skills(2, 3, OLD_TAIL, &|_, _, _, _| {});
    let source = [("Skill.SData".to_owned(), ep4)];
    let made = change(Kind::Skill, &source, "ep8-db", None, &base(false)).unwrap();
    let removed = made
        .lost
        .iter()
        .find(|l| l.what.contains("removed"))
        .unwrap();
    assert_eq!(
        removed.line(),
        "skill levels of Episode 8's files the table does not have (removed from them): 1 skill level (1:4)"
    );
    // The base has no column for most of the record: each such field is listed with the levels that have a value there.
    let ani = made
        .lost
        .iter()
        .find(|l| l.what == "animation_selector")
        .unwrap();
    assert_eq!(ani.rows, ["1:1", "1:2", "1:3", "2:1", "2:2", "2:3"]);
    assert!(
        made.lost.iter().all(|l| l.what != "icon"),
        "{:?}",
        made.lost
    );
}

#[test]
fn npc_skills_have_no_tactic_zone_bound_and_their_first_level_is_1_in_the_db() {
    let mut file = SkillFile::parse(&wide(true)).unwrap();
    file.skills[1][1] = file.skills[1][0].clone();
    file.skills[1][1].tail[0] = 7;
    let source = [("NpcSkill.SData".to_owned(), file.write())];
    let made = change(Kind::NpcSkill, &source, "ep8-db", None, &base(true)).unwrap();
    assert!(
        made.filled.iter().all(|f| !f.contains("tactic_zone_bound")),
        "{:?}",
        made.filled
    );
    // The key is the level's place: byte 0 of 2:2 (7) is not kept, and the lines name levels by that key.
    let level = made.lost.iter().find(|l| l.what == "record_level").unwrap();
    assert_eq!(level.rows, ["2:2"]);
    let names: Vec<&str> = made.outputs.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names[0], "DBNpcSkillData.SData");
}

/// In one list, the lines of Episode 8's rows and of the old file's record name an NPC skill's first
/// level alike, as the files number it (1), and one line says the game shows it as 100.
#[test]
fn an_npc_db_table_into_episode_4_names_every_first_level_1_and_says_once_it_shows_as_100() {
    let columns = ["id", "skilllevel", "toggletype", "abilitytype4"];
    let data = table(&columns, &[vec![1, 1, 300, 0], vec![2, 1, 0, 5]]);
    let rows = [((1, 1), "Bite".to_owned()), ((2, 1), "Claw".to_owned())];
    let source = [
        ("DBNpcSkillData.SData".to_owned(), data),
        ("DBNpcSkillText_USA.SData".to_owned(), texts(&rows)),
    ];
    let made = change(Kind::NpcSkill, &source, "ep4", Some(false), &[]).unwrap();
    let rows_of = |what: &str| {
        let line = made.lost.iter().find(|l| l.what.starts_with(what));
        line.unwrap_or_else(|| panic!("{what}: {:?}", made.lost))
            .rows
            .clone()
    };
    // Episode 8's line (a cell too large for its byte) and the old file's lines.
    assert_eq!(rows_of("toggletype (too large"), ["1:1"]);
    assert_eq!(rows_of("unknown06"), ["1:1"]);
    assert_eq!(rows_of("ability_types"), ["2:1"]);
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    assert_eq!(
        lines.iter().filter(|l| l.contains("100")).count(),
        1,
        "{lines:?}"
    );
    assert_eq!(lines.last().map(String::as_str), Some(NPC_FIRST));
}

/// A text file with a key listed twice keeps the last row; each key whose earlier row has other texts
/// is listed with the file (its language) before anything is written. A key listed twice with the same texts loses
/// nothing.
#[test]
fn a_text_key_listed_twice_with_other_texts_is_listed_by_key_and_file() {
    let mut files = base(false);
    let rows = [
        ((1, 1), "Skill 1:1 ITA".to_owned()),
        ((1, 2), "Old name".to_owned()),
        ((1, 2), "Skill 1:2 ITA".to_owned()),
        ((2, 1), "Skill 2:1 ITA".to_owned()),
        ((2, 1), "Skill 2:1 ITA".to_owned()),
        ((1, 4), "Skill 1:4 ITA".to_owned()),
    ];
    files[4].1 = texts(&rows);
    let source = [files[0].clone(), files[4].clone()];
    let made = change(Kind::Skill, &source, "ep6", Some(false), &[]).unwrap();
    let twice = made
        .lost
        .iter()
        .find(|l| l.what.starts_with("earlier texts"));
    let twice = twice.unwrap_or_else(|| panic!("{:?}", made.lost));
    assert_eq!(
        twice.line(),
        "earlier texts of a skill level listed twice in DBSkillText_ITA.SData (the last one is kept): 1 skill level (1:2)"
    );
    let file = SkillFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.skills[0][1].name, b"Skill 1:2 ITA\0");
}

/// As many skills as the largest id; an id without rows is 15 empty levels.
#[test]
fn a_db_table_with_an_id_gap_becomes_as_many_skills_as_its_largest_id() {
    let columns = ["id", "skilllevel", "image"];
    let data = table(&columns, &[vec![1, 1, 300], vec![3, 2, 302]]);
    let rows = [((1, 1), "One".to_owned()), ((3, 2), "Three".to_owned())];
    let source = [
        ("DBSkillData.SData".to_owned(), data),
        ("DBSkillText_USA.SData".to_owned(), texts(&rows)),
    ];
    let made = change(Kind::Skill, &source, "ep6", Some(false), &[]).unwrap();
    let file = SkillFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.skills.len(), 3);
    let empty = |l: &crate::sdata::skill::SkillRecord| {
        l.name == [0] && l.description == [0] && l.tail.iter().all(|&b| b == 0)
    };
    assert!(file.skills[1].iter().all(empty), "skill 2 has no rows");
    assert_eq!(
        (file.skills[2][1].tail[0], &file.skills[2][1].name[..]),
        (2, &b"Three\0"[..])
    );
    assert!(empty(&file.skills[2][0]));
}

#[test]
fn episode_8_binarysdata_skills_need_their_base() {
    let source = [("Skill.SData".to_owned(), wide(false))];
    let why = change(Kind::Skill, &source, "ep8-db", None, &[])
        .unwrap_err()
        .to_string();
    assert!(why.contains("DBSkillData.SData"), "{why}");
}
