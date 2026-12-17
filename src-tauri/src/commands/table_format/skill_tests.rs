//! Episode 8's BinarySData skills opened from the disk (DBSkillData with its USA texts) saved as
//! Episode 6's Skill.SData, and that file saved over a folder of Episode 8's seven skill files as new files: an
//! unchanged table gives the seven back byte for byte; the target needs its folder and never goes into a client; Undo
//! removes all seven.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::envelope;
use studio_formats::sdata::skill::SkillFile;

use super::db_tests::{new_files, table};
use super::{FormatTo, change_format, format_targets, format_undo};
use crate::commands::table_files::open_file;

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];

/// A text file of skill 1's levels 1 and 2, named `Slash <level> <lang>`.
fn texts(lang: &str) -> Vec<u8> {
    let mut out = table(&["id", "skilllevel", "name", "text"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&2u32.to_le_bytes());
    for level in [1i64, 2] {
        out.extend_from_slice(&1i64.to_le_bytes());
        out.extend_from_slice(&level.to_le_bytes());
        for text in [format!("Slash {level} {lang}").as_bytes(), b"Hits."] {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

/// DBSkillData (skill 1's level 2 with a tactic zone bound) and its six text files in `dir`.
fn binary_sdata(dir: &Path) -> Vec<(String, Vec<u8>)> {
    std::fs::create_dir_all(dir).unwrap();
    let columns = ["id", "skilllevel", "image", "tacticzonebound"];
    let rows = [[1, 1, 300, 0], [1, 2, 301, 3]];
    let mut files = vec![("DBSkillData.SData".to_owned(), table(&columns, &rows))];
    for lang in LANGUAGES {
        files.push((format!("DBSkillText_{lang}.SData"), texts(lang)));
    }
    for (name, bytes) in &files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    files
}

#[test]
fn episode_8s_db_skills_become_skill_sdata_and_back_over_their_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = super::tests::state(dir.path());
    let folder = dir.path().join("BinarySData");
    let files = binary_sdata(&folder);
    let db = open_file(&state, &folder.join("DBSkillData.SData"))
        .unwrap()
        .table_id;
    let targets = format_targets(&state, db).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6"], "{ids:?}");

    let out = dir.path().join("as138");
    let made = change_format(&state, db, "ep6", &new_files(&out, None), false).unwrap();
    assert_eq!(made.lost[0], "tactic_zone_bound: 1 skill level (1:2)");
    assert_eq!(made.lost.len(), 6, "{:?}", made.lost);
    let skill = std::fs::read(out.join("Skill.SData")).unwrap();
    let file = SkillFile::parse(&envelope::open(&skill).unwrap()).unwrap();
    assert_eq!(
        (file.skills.len(), file.skills[0][1].name.as_slice()),
        (1, &b"Slash 2 USA\0"[..])
    );

    let wide = open_file(&state, &out.join("Skill.SData"))
        .unwrap()
        .table_id;
    let ids: Vec<&str> = format_targets(&state, wide)
        .unwrap()
        .targets
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(ids.contains(&"ep8-db") && ids.contains(&"ep4"), "{ids:?}");
    let no_base = change_format(
        &state,
        wide,
        "ep8-db",
        &new_files(&dir.path().join("x"), None),
        true,
    )
    .unwrap_err();
    assert!(
        no_base.message.contains("DBSkillData.SData"),
        "{}",
        no_base.message
    );
    assert!(change_format(&state, wide, "ep8-db", &FormatTo::Client, true).is_err());
    let again = dir.path().join("again");
    let made = change_format(
        &state,
        wide,
        "ep8-db",
        &new_files(&again, Some(&folder)),
        false,
    )
    .unwrap();
    assert!(made.lost.is_empty(), "{:?}", made.lost);
    assert_eq!(made.written.len(), 7);
    for ((name, bytes), written) in files.iter().zip(&made.written) {
        assert!(written.path.ends_with(name), "{}", written.path.display());
        assert!(
            std::fs::read(&written.path).unwrap() == *bytes,
            "{name}: byte for byte"
        );
    }
    assert_eq!(format_undo(&state, &made.written).unwrap().len(), 7);
    assert!(made.written.iter().all(|w| !w.path.exists()));

    // Into Episode 4's form: 3 levels, and the old file opens again as a table.
    let old = dir.path().join("as116");
    let made = change_format(&state, wide, "ep4", &new_files(&old, None), false).unwrap();
    assert!(
        made.filled.is_empty() && made.lost.is_empty(),
        "{:?} {:?}",
        made.filled,
        made.lost
    );
    assert!(open_file(&state, &old.join("Skill.SData")).is_ok());
}

/// Format menu for skills: Episode 8's BinarySData and Episode 6's form are ticked as they are;
/// Episode 6's and Episode 8's legacy file are one format, whose ids both change here; Episode 4's and
/// 5's forms, whose rules go with them, and every form of a table opened under them, go to Save a copy, refused here
/// before any list is shown.
#[test]
fn the_format_menu_changes_skills_here_only_between_episode_6_and_8() {
    use super::switch::{How, format_menu, switch_format};
    use studio_formats::sdata::Kind;
    use studio_formats::sdata::episode;
    use studio_formats::sdata::skill::{LEVELS, SkillRecord};

    let dir = tempfile::tempdir().unwrap();
    let state = super::tests::state(dir.path());
    let shown = |table: u64| -> Vec<(&'static str, bool, How)> {
        let menu = format_menu(&state, table).unwrap();
        menu.items
            .iter()
            .map(|i| (i.id, i.current, i.how))
            .collect()
    };
    let folder = dir.path().join("BinarySData");
    binary_sdata(&folder);
    let db = open_file(&state, &folder.join("DBSkillData.SData")).unwrap();
    let copy = How::Copy;
    assert_eq!(
        shown(db.table_id),
        [
            ("ep4", false, copy),
            ("ep5", false, copy),
            ("ep6", false, copy),
            ("ep8-db", true, copy)
        ]
    );

    let level = |l: usize| SkillRecord {
        name: format!("Slash {l}\0").into_bytes(),
        description: vec![0],
        tail: std::array::from_fn(|i| if i == 0 { l as u8 + 1 } else { 0 }),
    };
    let wide = SkillFile {
        skills: vec![(0..LEVELS).map(level).collect()],
    }
    .write();
    let at = dir.path().join("ep6");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("Skill.SData"), &wide).unwrap();
    let table = open_file(&state, &at.join("Skill.SData")).unwrap().table_id;
    let here = How::Here;
    assert_eq!(
        shown(table),
        [
            ("ep4", false, copy),
            ("ep5", false, copy),
            ("ep6", true, here),
            ("ep8-db", false, copy)
        ]
    );
    let why = switch_format(&state, table, "ep4", true, None).unwrap_err();
    assert!(why.message.contains("use Save a copy"), "{}", why.message);
    assert!(switch_format(&state, table, "ep8", true, None).is_ok());

    let source = [("Skill.SData".to_owned(), wide)];
    let ep5 = episode::change(Kind::Skill, &source, "ep5", Some(true), &[]).unwrap();
    let at = dir.path().join("ep5");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("Skill.SData"), &ep5.outputs[0].bytes).unwrap();
    let old = open_file(&state, &at.join("Skill.SData")).unwrap().table_id;
    assert_eq!(
        shown(old),
        [
            ("ep4", false, copy),
            ("ep5", true, copy),
            ("ep6", false, copy),
            ("ep8-db", false, copy)
        ]
    );
    let why = switch_format(&state, old, "ep6", true, None).unwrap_err();
    assert!(why.message.contains("use Save a copy"), "{}", why.message);
}
