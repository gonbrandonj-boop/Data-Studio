//! Episode 4's and 5's skill files (3 or 9 levels of 116 record bytes), synthetic, through the built-in layout.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::fb::{Value, Vector};
use crate::sdata::Kind;
use crate::sdata::envelope;
use crate::sdata::fields::{int_of, list_of, set, tables_of};
use crate::sdata::file::{self, SDataFormat};
use crate::sdata::skill::{LEVELS, SkillFile, SkillRecord};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::rules::{FieldKind, old_form, rules_for};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, Session, Step, TableDocument};

const OLD_TAIL: usize = 116;

fn layouts() -> LayoutStore {
    legacy_layout::store().unwrap()
}

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
}

/// The record bytes of skill `g`, level `l`: every byte set, the first the level.
fn old_tail(g: usize, l: usize) -> [u8; OLD_TAIL] {
    let mut tail: [u8; OLD_TAIL] = core::array::from_fn(|i| (i * 7 + g * 13 + l * 3 + 1) as u8);
    tail[0] = l as u8 + 1;
    tail
}

type Tweak<'a> = &'a dyn Fn(usize, usize, &mut Vec<u8>, &mut [u8; OLD_TAIL]);

/// An old skill file: `count` skills of `levels` levels, each two texts and 116 record bytes; `tweak` changes a level's
/// stored name and bytes.
fn old_skills(count: usize, levels: usize, tweak: Tweak<'_>) -> Vec<u8> {
    let mut out = (count as u32).to_le_bytes().to_vec();
    for g in 0..count {
        for l in 0..levels {
            let mut name = format!("Skill {g} {l}\0").into_bytes();
            let mut tail = old_tail(g, l);
            tweak(g, l, &mut name, &mut tail);
            put_text(&mut out, &name);
            put_text(&mut out, if l == 1 { b"" } else { b"Hits.\0" });
            out.extend_from_slice(&tail);
        }
    }
    out
}

const SAME: Tweak<'static> = &|_, _, _, _| {};

fn opened(name: &str, bytes: &[u8]) -> (TableDocument, SDataFormat) {
    let (table, format) = file::open(name, bytes, LAYOUT, &layouts(), CodePage::default()).unwrap();
    (TableDocument::decode(&table, &layouts()).unwrap(), format)
}

fn save(format: SDataFormat, doc: &TableDocument, bytes: &[u8]) -> crate::error::Result<Vec<u8>> {
    format.write(doc, bytes, &layouts(), &mut Vec::new())
}

/// The session of `table`, opened from a file the way the studio opens one: with its old form's rules, if any.
fn file_session(table: &[u8], format: SDataFormat) -> Session {
    let mut s = Session::open(table, &layouts(), CodePage::default()).unwrap();
    s.rules = format.old_rules(&s.doc).or(s.rules);
    s
}

/// Saves the way every studio writer does: the session's own bytes first ([`Session::save_bytes`]), then the file.
fn grid_save(s: &Session, format: SDataFormat, bytes: &[u8]) -> crate::error::Result<Vec<u8>> {
    let table = s.save_bytes(&layouts())?;
    save(format, &TableDocument::decode(&table, &layouts())?, bytes)
}

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn word(tail: &[u8], at: usize) -> u64 {
    u64::from(u16::from_le_bytes([tail[at], tail[at + 1]]))
}

#[test]
fn skill_files_of_3_and_9_levels_open_and_save_back_byte_for_byte() {
    for levels in [3, 9] {
        for (name, list) in [
            ("Skill.SData", "skills"),
            ("NpcSkill-old.SData", "npc_skills"),
        ] {
            let body = old_skills(2, levels, SAME);
            for bytes in [body.clone(), envelope::seal(&body).unwrap()] {
                let (doc, format) = opened(name, &bytes);
                assert_eq!(format.sealed, bytes != body, "{name}");
                let s = &doc.schema;
                let groups = tables_of(s, &doc.root, list).unwrap();
                assert_eq!(groups.len(), 2, "{name}");
                for (g, group) in groups.iter().enumerate() {
                    assert_eq!(int_of(s, group, "id").unwrap(), g as u64 + 1);
                    let rows = tables_of(s, group, "levels").unwrap();
                    assert_eq!(rows.len(), levels, "{name}");
                    for (l, row) in rows.iter().enumerate() {
                        let tail = old_tail(g, l);
                        let int = |field: &str| int_of(s, row, field).unwrap();
                        assert_eq!(int("record_level"), l as u64 + 1);
                        assert_eq!(int("icon"), word(&tail, 1));
                        assert_eq!(int("required_character_level"), word(&tail, 8));
                        assert_eq!(int("sp_cost"), word(&tail, 40));
                        assert_eq!(int("type_detail"), word(&tail, 22) % 1000);
                        assert_eq!(int("fix_range"), u64::from(tail[111]));
                        assert_eq!(int("change_type"), word(&tail, 112));
                        assert_eq!(int("change_level"), word(&tail, 114));
                        // Bytes 4-5 are Episode 6's `unknown04`; 6-7 none of the fields: the file has 4 bytes
                        // where Episode 6's has 5.
                        assert_eq!(int("unknown04"), word(&tail, 4));
                        assert_eq!(int("unknown06") + int("unknown07"), 0);
                        let types = list_of(s, row, "ability_types").unwrap();
                        let values = list_of(s, row, "ability_values").unwrap();
                        assert_eq!(&types[..3], &[87, 90, 93].map(|at| u64::from(tail[at])));
                        assert_eq!(&values[..3], &[88, 91, 94].map(|at| word(&tail, at)));
                        assert!(types[3..].iter().chain(&values[3..]).all(|v| *v == 0));
                    }
                }
                assert!(
                    save(format, &doc, &bytes).unwrap() == bytes,
                    "{name} {levels}"
                );
            }
        }
    }
}

#[test]
fn an_edited_level_2_skill_changes_only_its_bytes() {
    let page = CodePage::default();
    for levels in [3, 9] {
        let body = old_skills(2, levels, SAME);
        let sealed = envelope::seal(&body).unwrap();
        let (table, format) = file::open("Skill.SData", &sealed, LAYOUT, &layouts(), page).unwrap();
        let mut s = file_session(&table, format);
        let level = |field: &str| {
            vec![
                f("skills"),
                Step::Index(1),
                f("levels"),
                Step::Index(1),
                f(field),
            ]
        };
        s.set(&level("sp_cost"), "4660").unwrap();
        s.set(&level("name"), "Strike").unwrap();
        let saved = grid_save(&s, format, &sealed).unwrap();
        let expected = old_skills(2, levels, &|g, l, name, tail| {
            if (g, l) == (1, 1) {
                *name = b"Strike\0".to_vec();
                tail[40..42].copy_from_slice(&0x1234u16.to_le_bytes());
            }
        });
        assert!(envelope::open(&saved).unwrap() == expected, "{levels}");
        // What only Episode 6's record has a place for is refused, and nothing is saved.
        for (field, at) in [
            ("unknown06", None),
            ("ability_types", Some(3)),
            ("ability_values", Some(9)),
        ] {
            let mut again = file_session(&table, format);
            let mut path = level(field);
            path.extend(at.map(Step::Index));
            again.set(&path, "1").unwrap();
            let why = grid_save(&again, format, &sealed).unwrap_err().to_string();
            assert!(why.contains("cannot hold"), "{field}: {why}");
        }
    }
}

#[test]
fn a_skill_keeps_the_level_count_of_its_file() {
    let body = old_skills(2, 3, SAME);
    let (mut doc, format) = opened("Skill.SData", &body);
    let s = doc.schema.clone();
    let mut groups = tables_of(&s, &doc.root, "skills").unwrap().to_vec();
    let mut rows = tables_of(&s, &groups[0], "levels").unwrap().to_vec();
    rows.pop();
    set(
        &s,
        &mut groups[0],
        "levels",
        Value::Vector(Vector::Tables(rows)),
    )
    .unwrap();
    set(
        &s,
        &mut doc.root,
        "skills",
        Value::Vector(Vector::Tables(groups)),
    )
    .unwrap();
    let why = save(format, &doc, &body).unwrap_err().to_string();
    assert!(why.contains("skill 1 has 2 levels, not 3"), "{why}");
}

#[test]
fn a_file_of_neither_form_is_refused_as_before() {
    let page = CodePage::default();
    let body = old_skills(2, 3, SAME);
    // One byte short, or one more: no level count reads the file to its last byte.
    for bytes in [&body[..body.len() - 1], &[&body[..], &[0]].concat()[..]] {
        let why = file::open("Skill.SData", bytes, LAYOUT, &layouts(), page).unwrap_err();
        assert!(why.to_string().contains("Skill.SData"), "{why}");
    }
}

#[test]
fn episode_6_skill4_and_skill5_open_as_skill_files() {
    let record = |l: usize| SkillRecord {
        name: format!("Level {l}\0").into_bytes(),
        description: Vec::new(),
        tail: core::array::from_fn(|i| (i + l) as u8),
    };
    let body = SkillFile {
        skills: vec![(0..LEVELS).map(record).collect()],
    }
    .write();
    let sealed = envelope::seal(&body).unwrap();
    for name in ["Skill4.SData", "skill5.sdata"] {
        let (doc, format) = opened(name, &sealed);
        assert_eq!(format.kind, Kind::Skill);
        assert!(format.old_rules(&doc).is_none(), "{name}");
        assert_eq!(
            tables_of(&doc.schema, &doc.root, "skills").unwrap().len(),
            1
        );
        assert!(save(format, &doc, &sealed).unwrap() == sealed, "{name}");
    }
    let why = file::open(
        "Skill6.SData",
        &sealed,
        LAYOUT,
        &layouts(),
        CodePage::default(),
    );
    assert!(
        why.unwrap_err()
            .to_string()
            .contains("known by its file name")
    );
}

#[test]
fn only_the_files_own_session_takes_3_or_9_levels() {
    let page = CodePage::default();
    let levels_of =
        |rules: &crate::tables::rules::RootRules| rules.field("SkillGroup", "levels").unwrap().kind;
    assert_eq!(levels_of(rules_for(b"SKIL").unwrap()), FieldKind::Fixed(15));
    assert!(old_form(b"SKIL", 15).is_none() && old_form(b"NPCQ", 3).is_some());
    for levels in [3, 9] {
        let body = old_skills(2, levels, SAME);
        let (table, format) =
            file::open("NpcSkill.SData", &body, LAYOUT, &layouts(), page).unwrap();
        // Any other session (a copy in the studio's own format, a stage's) keeps the studio's rules and is refused
        // as before.
        let own = Session::open(&table, &layouts(), page).unwrap();
        let why = own.save_bytes(&layouts()).unwrap_err().to_string();
        let expected = format!("levels has {levels} values; the client needs exactly 15");
        assert!(why.contains(&expected), "{why}");
        // The file's own: no problem in the grid, the old client's words, and it saves back as it was.
        let s = file_session(&table, format);
        let rules = s.rules.unwrap();
        assert_eq!(levels_of(rules), FieldKind::Fixed(levels));
        assert!(rules.notes[0].contains("old client"));
        assert!(s.validate().iter().all(|i| i.severity != "error"));
        assert!(grid_save(&s, format, &body).unwrap() == body, "{levels}");
    }
}

#[test]
fn the_form_is_the_files_as_opened_whatever_its_rows_become() {
    // An edit can leave any rows; the rules follow the file as it was opened, either way.
    let record = |l: usize| SkillRecord {
        name: format!("Level {l}\0").into_bytes(),
        description: Vec::new(),
        tail: core::array::from_fn(|i| (i + l) as u8),
    };
    let own_body = SkillFile {
        skills: vec![(0..LEVELS).map(record).collect()],
    }
    .write();
    let (own_rows, own) = opened("Skill.SData", &own_body);
    let (old_rows, old) = opened("Skill.SData", &old_skills(2, 3, SAME));
    let levels_of = |format: SDataFormat, doc: &TableDocument| {
        let rules = format.old_rules(doc)?;
        Some(rules.field("SkillGroup", "levels").unwrap().kind)
    };
    assert_eq!(levels_of(old, &old_rows), Some(FieldKind::Fixed(3)));
    // Every row removed, or a first row of 15 levels: still the old file's 3.
    let mut emptied = old_rows.clone();
    let schema = emptied.schema.clone();
    let none = Value::Vector(Vector::Tables(Vec::new()));
    set(&schema, &mut emptied.root, "skills", none).unwrap();
    assert_eq!(levels_of(old, &emptied), Some(FieldKind::Fixed(3)));
    assert_eq!(levels_of(old, &own_rows), Some(FieldKind::Fixed(3)));
    // A file in the studio's own form whose first row holds 3 levels keeps the studio's rules.
    assert_eq!(levels_of(own, &old_rows), None);
    assert_eq!(levels_of(own, &own_rows), None);
}
