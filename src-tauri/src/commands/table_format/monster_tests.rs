//! A monster table opened from the disk saved in another episode's format: its five formats, the
//! colour a 31-byte form cannot hold listed by the dry run with nothing written, the new file with the table's unsaved
//! edit and the table's own file unchanged, and Episode 8's BinarySData asking for its folder by DBMonsterData's name.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::envelope;
use studio_formats::sdata::monster::MonsterFile;
use studio_formats::tables::Step;

use super::db_tests::table;
use super::switch::{How, format_menu};
use super::tests::state;
use super::{FormatTo, change_format, format_targets};
use crate::commands::table_files::open_file;
use crate::commands::tables::with_edit;

/// Two monsters in Episode 8's 36-byte records; the second one's hue is 7.
fn monsters() -> Vec<u8> {
    let mut out = 2u32.to_le_bytes().to_vec();
    for (id, name) in [&b"Wolf\0"[..], b"Orc\0"].into_iter().enumerate() {
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name);
        let mut tail = [0u8; 31];
        (tail[0], tail[2]) = (id as u8 + 1, 10);
        out.extend_from_slice(&tail);
        out.extend_from_slice(&[1, if id == 1 { 7 } else { 0 }, 0, 50, 0]);
    }
    out
}

#[test]
fn a_monster_table_lists_its_colour_first_and_its_new_file_keeps_the_edits() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep8");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Monster.SData");
    std::fs::write(&path, monsters()).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep8", "ep8-db"]);
    let level = [
        Step::Field("monsters".to_owned()),
        Step::Index(0),
        Step::Field("level".to_owned()),
    ];
    with_edit(&state, table, |doc| Ok(doc.session.set(&level, "70")?)).unwrap();

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out.clone()),
        base: None,
    };
    let dry = change_format(&state, table, "ep6", &to, true).unwrap();
    assert_eq!(dry.lost.len(), 1, "{:?}", dry.lost);
    assert!(dry.lost[0].starts_with("colorhue"), "{:?}", dry.lost);
    assert!(dry.lost[0].ends_with(": 1 monster (1)"), "{:?}", dry.lost);
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        0,
        "a dry run writes nothing"
    );

    let made = change_format(&state, table, "ep6", &to, false).unwrap();
    assert_eq!(made.written.len(), 1);
    let written = std::fs::read(&made.written[0].path).unwrap();
    let file = MonsterFile::parse(&envelope::open(&written).unwrap()).unwrap();
    assert!(file.colours.is_empty());
    assert_eq!(
        file.monsters[0].tail[2], 70,
        "the unsaved edit went into the new file"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        monsters(),
        "the table's file is unchanged"
    );

    let why = change_format(&state, table, "ep8-db", &to, true).unwrap_err();
    assert!(
        why.message.contains("DBMonsterData.SData"),
        "{}",
        why.message
    );
}

/// An Episode 8 text file of monsters 0 and 2, named `<name> <lang>`.
fn names(lang: &str) -> Vec<u8> {
    let mut out = table(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&2u32.to_le_bytes());
    for (id, name) in [(0i64, format!("Wolf {lang}")), (2, format!("Orc {lang}"))] {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
    }
    out
}

/// DBMonsterData opened from the disk with its text file is offered the four legacy forms
/// (by Save a copy: its files are several), its own ticked; a 31-byte one lists its hue and the other five languages.
#[test]
fn episode_8s_db_monsters_from_the_disk_are_offered_the_legacy_forms() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("BinarySData");
    std::fs::create_dir_all(&folder).unwrap();
    let data = table(
        &["id", "image", "level", "colorhue"],
        &[[0, 7, 3, 288], [2, 0, 9, 0]],
    );
    std::fs::write(folder.join("DBMonsterData.SData"), data).unwrap();
    for lang in ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"] {
        let name = format!("DBMonsterText_{lang}.SData");
        std::fs::write(folder.join(name), names(lang)).unwrap();
    }
    let db = open_file(&state, &folder.join("DBMonsterData.SData"))
        .unwrap()
        .table_id;
    let targets = format_targets(&state, db).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep8"]);
    let menu = format_menu(&state, db).unwrap();
    assert!(
        menu.items.iter().all(|i| i.how == How::Copy),
        "{:?}",
        menu.items
    );
    let ticked: Vec<&str> = menu
        .items
        .iter()
        .filter(|i| i.current)
        .map(|i| i.id)
        .collect();
    assert_eq!(ticked, ["ep8-db"]);

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out.clone()),
        base: None,
    };
    let dry = change_format(&state, db, "ep6", &to, true).unwrap();
    assert!(
        dry.lost
            .iter()
            .any(|l| l.starts_with("colorhue") && l.ends_with(": 1 monster (0)")),
        "{:?}",
        dry.lost
    );
    let others = dry
        .lost
        .iter()
        .find(|l| l.starts_with("names in DBMonsterText_BRZ.SData"));
    assert!(
        others.is_some_and(|l| l.contains("holds one language")),
        "{:?}",
        dry.lost
    );
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        0,
        "a dry run writes nothing"
    );
}
