//! Skills and NPC skills between the episodes' forms, synthetic: 3 levels to 15 and back byte for
//! byte; 15 to 9 lists levels 10-15 and abilities 4-10; a non-zero old byte 6 or 7 is refused by name; old bytes 4-5 are
//! the 138's; NPC skill levels are numbered 100, 2, 3; the same format in another episode changes only the envelope.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::episode::{Change, Fate, change, targets};
use crate::sdata::episode_skill::NPC_FIRST;
use crate::sdata::fields::{int_of, tables_of};
use crate::sdata::file;
use crate::sdata::skill::{LEVELS, SkillFile, TAIL};
use crate::sdata::skill_old::{self, OLD_TAIL};
use crate::sdata::{Kind, envelope};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
}

/// Changes level `l` of skill `g`: its two stored texts and its record bytes.
pub(super) type Tweak<'a> = &'a dyn Fn(usize, usize, &mut [Vec<u8>; 2], &mut [u8]);

/// `count` skills of `levels` levels of `record` bytes: each level named, every byte set but the old record's 6-7 (no
/// known place in the 138) and the 138's places the old one lacks (6-8, 97-117), so the two forms hold the same values.
pub(super) fn skills(count: usize, levels: usize, record: usize, tweak: Tweak<'_>) -> Vec<u8> {
    let mut out = (count as u32).to_le_bytes().to_vec();
    for g in 0..count {
        for l in 0..levels {
            let old: Vec<u8> = (0..OLD_TAIL)
                .map(|i| match i {
                    6 | 7 => 0,
                    0 => l as u8 + 1,
                    _ => (i * 7 + g * 13 + l * 3 + 1) as u8,
                })
                .collect();
            let mut tail = if record == OLD_TAIL {
                old
            } else {
                let mut wide = vec![0; TAIL];
                for (at, to, n) in skill_old::MAP {
                    wide[to..to + n].copy_from_slice(&old[at..at + n]);
                }
                wide
            };
            let description = if l == 1 {
                b"\0".to_vec()
            } else {
                b"Hits.\0".to_vec()
            };
            let mut texts = [format!("Skill {g} {l}\0").into_bytes(), description];
            tweak(g, l, &mut texts, &mut tail);
            put_text(&mut out, &texts[0]);
            put_text(&mut out, &texts[1]);
            out.extend_from_slice(&tail);
        }
    }
    out
}

const SAME: Tweak<'static> = &|_, _, _, _| {};

fn to(kind: Kind, bytes: &[u8], target: &str) -> crate::error::Result<Change> {
    change(
        kind,
        &[(kind.file_name().to_owned(), bytes.to_vec())],
        target,
        Some(false),
        &[],
    )
}

#[test]
fn skills_and_npc_skills_offer_every_episode() {
    for kind in [Kind::Skill, Kind::NpcSkill] {
        let ids: Vec<&str> = targets(kind).iter().map(|t| t.id).collect();
        assert_eq!(ids, ["ep4", "ep5", "ep6", "ep8", "ep8-db"], "{kind:?}");
        assert!(
            targets(kind)
                .iter()
                .take(4)
                .all(|t| t.file == kind.file_name())
        );
    }
}

#[test]
fn three_levels_become_15_and_back_byte_for_byte() {
    for kind in [Kind::Skill, Kind::NpcSkill] {
        let ep4 = skills(2, 3, OLD_TAIL, SAME);
        let wide = to(kind, &ep4, "ep6").unwrap();
        assert!(wide.lost.is_empty(), "{:?}", wide.lost);
        assert!(
            wide.filled
                .iter()
                .any(|f| f.starts_with("levels 4-15: empty")),
            "{:?}",
            wide.filled
        );
        let file = SkillFile::parse(&wide.outputs[0].bytes).unwrap();
        assert_eq!(file.skills.len(), 2);
        // A level the old file lacks is the game's empty record: two texts of one NUL, every byte 0.
        let empty = &file.skills[1][3];
        assert_eq!(
            (&empty.name[..], &empty.description[..]),
            (&b"\0"[..], &b"\0"[..])
        );
        assert!(empty.tail.iter().all(|&b| b == 0));
        // Old bytes 4-5 are the 138's; old 8.. are at 9..
        let old = skill_old::read(&ep4).unwrap();
        assert_eq!(file.skills[1][2].tail[4..6], old.skills[1][2].tail[4..6]);
        assert_eq!(file.skills[1][2].tail[9..97], old.skills[1][2].tail[8..96]);
        let back = to(kind, &wide.outputs[0].bytes, "ep4").unwrap();
        assert!(back.lost.is_empty(), "{:?}", back.lost);
        assert!(back.outputs[0].bytes == ep4, "{kind:?}");
    }
}

#[test]
fn three_levels_become_9_and_back() {
    let ep4 = skills(2, 3, OLD_TAIL, SAME);
    let ep5 = to(Kind::Skill, &ep4, "ep5").unwrap();
    assert!(
        ep5.filled
            .iter()
            .any(|f| f.starts_with("levels 4-9: empty")),
        "{:?}",
        ep5.filled
    );
    assert_eq!(skill_old::read(&ep5.outputs[0].bytes).unwrap().levels, 9);
    assert!(
        to(Kind::Skill, &ep5.outputs[0].bytes, "ep4")
            .unwrap()
            .outputs[0]
            .bytes
            == ep4
    );
}

#[test]
fn fifteen_to_nine_lists_levels_10_to_15_and_abilities_4_to_10_and_writes_nothing_else() {
    let ep6 = skills(2, LEVELS, TAIL, &|g, l, texts, tail| {
        match (g, l) {
            // Skill 1's tenth level holds a value; the others after 9 are the game's empty record.
            (0, 9) => {}
            (_, 9..) => {
                *texts = [vec![0], vec![0]];
                tail.fill(0);
            }
            (1, 0) => tail[97] = 4,
            (0, 1) => tail[6] = 1,
            _ => {}
        }
    });
    let made = to(Kind::Skill, &ep6, "ep5").unwrap();
    let line = |what: &str| {
        let lost = made.lost.iter().find(|l| l.what.starts_with(what));
        lost.unwrap_or_else(|| panic!("{what}: {:?}", made.lost))
    };
    assert_eq!(line("levels 10-15").rows, ["1:10"]);
    assert_eq!(line("ability_types").rows, ["2:1"]);
    assert_eq!(line("unknown06").rows, ["1:2"]);
    assert_eq!(line("unknown06").line(), "unknown06: 1 skill level (1:2)");
    let file = skill_old::read(&made.outputs[0].bytes).unwrap();
    assert_eq!((file.levels, file.skills.len()), (9, 2));
    // Every field of a level's record, with the list's own counts: 30 levels, of which the list names the losers.
    for f in &made.fields {
        let listed = made.lost.iter().find(|l| l.what == f.what);
        assert_eq!(f.changed, listed.map_or(0, |l| l.count), "{}", f.what);
        assert_eq!((f.rows, f.unit), (30, "skill level"), "{}", f.what);
    }
    let fared = |what: &str| {
        let field = made.fields.iter().find(|f| f.what == what);
        field.map(|f| (f.fate, f.changed))
    };
    assert_eq!(fared("unknown06"), Some((Fate::Dropped, 1)));
    assert_eq!(
        fared("unknown07"),
        Some((Fate::Dropped, 0)),
        "no level has one"
    );
    assert_eq!(fared("ability_types"), Some((Fate::Cut, 1)), "3 of the 10");
    assert_eq!(fared("heal1 (bytes 118-119)"), Some((Fate::Moved, 0)));
}

#[test]
fn a_non_zero_old_byte_6_or_7_is_refused_by_name() {
    let ep4 = skills(2, 3, OLD_TAIL, &|g, l, _, tail| {
        if (g, l) == (1, 2) {
            tail[7] = 9;
        }
    });
    let why = to(Kind::Skill, &ep4, "ep6").unwrap_err().to_string();
    assert!(why.contains("2:3") && why.contains("bytes 6-7"), "{why}");
    // Episode 5's form is the same record: nothing to place.
    assert!(to(Kind::Skill, &ep4, "ep5").is_ok());
}

#[test]
fn npc_skill_levels_show_as_100_2_3_and_are_listed_as_1_2_3() {
    let ep4 = skills(1, 3, OLD_TAIL, SAME);
    let wide = to(Kind::NpcSkill, &ep4, "ep6").unwrap();
    let layouts = legacy_layout::store().unwrap();
    let (table, _) = file::open(
        "NpcSkill.SData",
        &wide.outputs[0].bytes,
        LAYOUT,
        &layouts,
        CodePage::default(),
    )
    .unwrap();
    let doc = TableDocument::decode(&table, &layouts).unwrap();
    let s = &doc.schema;
    let group = &tables_of(s, &doc.root, "npc_skills").unwrap()[0];
    let levels: Vec<u64> = tables_of(s, group, "levels")
        .unwrap()
        .iter()
        .map(|row| int_of(s, row, "level").unwrap())
        .collect();
    assert_eq!(levels[..4], [100, 2, 3, 4]);
    // The lists name a level as the files number it, and say once how the game shows the first.
    let ep6 = skills(1, LEVELS, TAIL, &|_, l, _, tail| {
        if l == 0 {
            tail[100] = 1;
        }
    });
    let made = to(Kind::NpcSkill, &ep6, "ep4").unwrap();
    let ability = made
        .lost
        .iter()
        .find(|l| l.what == "ability_types")
        .unwrap();
    assert_eq!(ability.rows, ["1:1"]);
    let lines: Vec<String> = made.lost.iter().map(|l| l.line()).collect();
    assert_eq!(
        lines.last().map(String::as_str),
        Some(NPC_FIRST),
        "{lines:?}"
    );
    assert_eq!(
        lines.iter().filter(|l| l.contains("100")).count(),
        1,
        "{lines:?}"
    );
    // A player skill's list has no such line.
    let made = to(Kind::Skill, &ep6, "ep4").unwrap();
    assert!(made.lost.iter().all(|l| l.what != NPC_FIRST));
}

#[test]
fn the_same_format_in_another_episode_changes_only_the_envelope() {
    let ep6 = skills(2, LEVELS, TAIL, SAME);
    let source = [("Skill.SData".to_owned(), ep6.clone())];
    let made = change(Kind::Skill, &source, "ep8", None, &[]).unwrap();
    assert!(made.same && made.lost.is_empty() && made.filled.is_empty());
    assert!(envelope::is_enveloped(&made.outputs[0].bytes));
    assert!(envelope::open(&made.outputs[0].bytes).unwrap() == ep6);
    // Episode 4's client keeps its skills plain.
    let ep4 = skills(1, 3, OLD_TAIL, SAME);
    let sealed = envelope::seal(&ep4).unwrap();
    let source = [("Skill.SData".to_owned(), sealed)];
    let made = change(Kind::Skill, &source, "ep4", None, &[]).unwrap();
    assert!(made.same && made.outputs[0].bytes == ep4);
}

#[test]
fn bytes_after_the_last_skill_are_listed_for_an_old_file() {
    let mut ep6 = skills(1, LEVELS, TAIL, SAME);
    ep6.extend_from_slice(b"tail");
    let made = to(Kind::Skill, &ep6, "ep4").unwrap();
    assert!(
        made.lost
            .iter()
            .any(|l| l.what.starts_with("4 bytes after the last skill")),
        "{:?}",
        made.lost
    );
    let kept = to(Kind::Skill, &ep6, "ep8").unwrap();
    assert!(
        envelope::open(&kept.outputs[0].bytes)
            .unwrap()
            .ends_with(b"tail")
    );
}

/// The frame: a skill file's form is its levels and bytes a level; Episode 4's and 5's have rows of one length,
/// so their levels tell them apart (the client warning compares both).
#[test]
fn a_skill_files_form_is_its_levels_and_bytes_a_level() {
    use crate::sdata::episode::{form, levels_of, old_rules, row_of};
    let of = |bytes: Vec<u8>, kind: Kind| {
        let f = form(kind, &[(kind.file_name().to_owned(), bytes)]).unwrap();
        (f.row, f.levels, f.targets)
    };
    let wide = envelope::seal(&skills(1, LEVELS, TAIL, SAME)).unwrap();
    assert_eq!(
        of(wide, Kind::Skill),
        (Some(TAIL), Some(LEVELS), vec!["ep6", "ep8"])
    );
    let ep4 = skills(1, 3, OLD_TAIL, SAME);
    assert_eq!(
        of(ep4, Kind::NpcSkill),
        (Some(OLD_TAIL), Some(3), vec!["ep4"])
    );
    let ep5 = envelope::seal(&skills(1, 9, OLD_TAIL, SAME)).unwrap();
    assert_eq!(of(ep5, Kind::Skill), (Some(OLD_TAIL), Some(9), vec!["ep5"]));
    let levels = ["ep4", "ep5", "ep6", "ep8", "ep8-db"].map(|t| levels_of(Kind::Skill, t));
    assert_eq!(levels, [Some(3), Some(9), Some(LEVELS), Some(LEVELS), None]);
    assert_eq!(row_of(Kind::NpcSkill, "ep5"), Some(OLD_TAIL));
    assert_eq!(levels_of(Kind::Item, "ep4"), None);
    // Episode 4's and 5's files open under their own rules: never changed into in place.
    let old = ["ep4", "ep5", "ep6", "ep8", "ep8-db"].map(|t| old_rules(Kind::NpcSkill, t));
    assert_eq!(old, [true, true, false, false, false]);
    assert!(!old_rules(Kind::Item, "ep4"));
}
