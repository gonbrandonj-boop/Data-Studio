//! Episode 4's and 5's quest file (a quest's 165 bytes and 7 texts), synthetic, through the built-in layout.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::fb::{Value, Vector};
use crate::sdata::envelope;
use crate::sdata::fields::{bytes_of, get, int_of, set, structs_of, tables_of};
use crate::sdata::file::{self, SDataFormat};
use crate::sdata::npc_quest::{Gate, Links, NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, Session, Step, TableDocument};

const FIXED: usize = 165;
const QUEST: usize = 87;
const RESULT: usize = 26;

fn layouts() -> LayoutStore {
    legacy_layout::store().unwrap()
}

fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
}

/// The NPCs and item links, as Episode 6's file has them too: a merchant, a gatekeeper and an item that starts quest 1.
fn head() -> Vec<u8> {
    let npc = |group: u8| NpcRecord {
        fixed: core::array::from_fn(|i| match i {
            0 => group,
            3 if group != 1 => 0,
            _ => i as u8 + 2,
        }),
        texts: [b"Ann\0".to_vec(), b"Hello.\0".to_vec()],
        shop: if group == 1 {
            vec![[1, 2], [3, 4]]
        } else {
            Vec::new()
        },
        gates: if group == 2 {
            (0..3)
                .map(|g| Gate {
                    fixed: [g + 5; 18],
                    label: b"Town\0".to_vec(),
                })
                .collect()
        } else {
            Vec::new()
        },
        links: [vec![1], vec![2]],
    };
    let mut groups = vec![Vec::new(); 13];
    groups[0].push(npc(1));
    groups[1].push(npc(2));
    groups[4].push(npc(5));
    let mut items = vec![Links::default(); 256 * 256];
    items[0x0101] = [vec![1], Vec::new()];
    let file = NpcQuestFile {
        groups,
        items,
        quests: Vec::new(),
    };
    let mut head = file.write();
    head.truncate(head.len() - 4);
    head
}

/// Quest `q`'s 165 bytes: every byte set, its stored maximum level 60.
fn old_fixed(q: usize) -> [u8; FIXED] {
    let mut fixed: [u8; FIXED] = core::array::from_fn(|i| (i * 5 + q * 11 + 1) as u8);
    fixed[2..4].copy_from_slice(&60u16.to_le_bytes());
    fixed
}

type Tweak<'a> = &'a dyn Fn(usize, &mut [u8; FIXED], &mut [Vec<u8>; 7]);

/// An old quest file of `count` quests, `tweak` changing a quest's bytes and its 7 texts (3 responses, 4 NPC texts).
fn old_quests(count: usize, tweak: Tweak<'_>) -> Vec<u8> {
    let mut out = head();
    out.extend_from_slice(&(count as u32).to_le_bytes());
    for q in 0..count {
        out.extend_from_slice(&(q as u16 + 1).to_le_bytes());
        put_text(&mut out, format!("Quest {q}\0").as_bytes());
        put_text(&mut out, b"Go.\0");
        let mut fixed = old_fixed(q);
        let mut texts: [Vec<u8>; 7] =
            core::array::from_fn(|k| format!("Text {q} {k}\0").into_bytes());
        tweak(q, &mut fixed, &mut texts);
        out.extend_from_slice(&fixed);
        for text in &texts {
            put_text(&mut out, text);
        }
    }
    out
}

const SAME: Tweak<'static> = &|_, _, _| {};

fn opened(bytes: &[u8]) -> (TableDocument, SDataFormat) {
    let (table, format) = file::open(
        "NpcQuest.SData",
        bytes,
        LAYOUT,
        &layouts(),
        CodePage::default(),
    )
    .unwrap();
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

fn int(raw: &[u8], at: usize, width: usize) -> u64 {
    raw[at..at + width]
        .iter()
        .rev()
        .fold(0, |v, &b| v << 8 | u64::from(b))
}

#[test]
fn an_old_quest_file_opens_and_saves_back_byte_for_byte() {
    let body = old_quests(2, SAME);
    for bytes in [body.clone(), envelope::seal(&body).unwrap()] {
        let (doc, format) = opened(&bytes);
        assert_eq!(format.sealed, bytes != body);
        let s = &doc.schema;
        assert_eq!(tables_of(s, &doc.root, "npcs").unwrap().len(), 3);
        let quests = tables_of(s, &doc.root, "quests").unwrap();
        assert_eq!(quests.len(), 2);
        for (q, quest) in quests.iter().enumerate() {
            let fixed = old_fixed(q);
            assert_eq!(int_of(s, quest, "id").unwrap(), q as u64 + 1);
            // Shown as stored: the old clients' reading of a 60 or 70 is not known.
            assert_eq!(int_of(s, quest, "maximum_level").unwrap(), 60);
            let results = tables_of(s, quest, "results").unwrap();
            assert_eq!(results.len(), 3);
            for (r, result) in results.iter().enumerate() {
                let raw = &fixed[QUEST + r * RESULT..][..RESULT];
                let value = |field: &str| int_of(s, result, field).unwrap();
                assert_eq!(value("need_mob_id"), int(raw, 0, 2));
                assert_eq!(value("need_time"), int(raw, 5, 4));
                assert_eq!(value("need_og"), int(raw, 13, 1));
                assert_eq!(value("experience"), int(raw, 14, 4));
                assert_eq!(value("gold"), int(raw, 18, 4));
                assert_eq!(value("next_quest_id"), int(raw, 24, 2));
                let rewards =
                    structs_of(s, result, "reward_items", ["type", "type_id", "count"]).unwrap();
                // One reward of a type and an id: the file has no count.
                assert_eq!(
                    rewards,
                    [[int(raw, 22, 1), int(raw, 23, 1), 0], [0; 3], [0; 3]]
                );
                let response = bytes_of(s, result, "response").unwrap();
                assert_eq!(response, format!("Text {q} {r}").into_bytes());
            }
            let Some(Value::Vector(Vector::Strings { items, .. })) =
                get(s, quest, "npc_texts").unwrap()
            else {
                panic!("no NPC texts")
            };
            let expected: Vec<Vec<u8>> = (3..7)
                .map(|k| format!("Text {q} {k}").into_bytes())
                .collect();
            assert_eq!(items, &expected);
        }
        assert!(save(format, &doc, &bytes).unwrap() == bytes);
    }
}

#[test]
fn an_edited_third_result_changes_only_its_bytes() {
    let page = CodePage::default();
    let sealed = envelope::seal(&old_quests(2, SAME)).unwrap();
    let (table, format) =
        file::open("NpcQuest-old.SData", &sealed, LAYOUT, &layouts(), page).unwrap();
    let own = Session::open(&table, &layouts(), page).unwrap();
    let why = own.save_bytes(&layouts()).unwrap_err().to_string();
    assert!(
        why.contains("results has 3 values; the client needs exactly 6"),
        "{why}"
    );
    let mut s = file_session(&table, format);
    assert!(s.validate().iter().all(|i| i.severity != "error"));
    let third = |field: &str| {
        vec![
            f("quests"),
            Step::Index(1),
            f("results"),
            Step::Index(2),
            f(field),
        ]
    };
    s.set(&third("experience"), "305419896").unwrap();
    s.set(&third("response"), "Done").unwrap();
    s.set(&[f("quests"), Step::Index(0), f("minimum_level")], "7")
        .unwrap();
    let saved = grid_save(&s, format, &sealed).unwrap();
    let expected = old_quests(2, &|q, fixed, texts| {
        if q == 1 {
            fixed[QUEST + 2 * RESULT + 14..][..4].copy_from_slice(&0x1234_5678u32.to_le_bytes());
            texts[2] = b"Done\0".to_vec();
        } else {
            fixed[0..2].copy_from_slice(&7u16.to_le_bytes());
        }
    });
    assert!(envelope::open(&saved).unwrap() == expected);
    // What only Episode 6's result has a place for is refused, and nothing is saved.
    for (path, text) in [
        (vec![f("reward_items"), Step::Index(0), f("count")], "1"),
        (vec![f("reward_items"), Step::Index(1), f("type")], "1"),
    ] {
        let mut again = file_session(&table, format);
        let cell = [&third("x")[..4], &path].concat();
        again.set(&cell, text).unwrap();
        let why = grid_save(&again, format, &sealed).unwrap_err().to_string();
        assert!(why.contains("cannot hold"), "{path:?}: {why}");
    }
}

#[test]
fn a_quest_keeps_three_results() {
    let body = old_quests(1, SAME);
    let (mut doc, format) = opened(&body);
    let s = doc.schema.clone();
    let mut quests = tables_of(&s, &doc.root, "quests").unwrap().to_vec();
    let mut results = tables_of(&s, &quests[0], "results").unwrap().to_vec();
    results.push(results[0].clone());
    set(
        &s,
        &mut quests[0],
        "results",
        Value::Vector(Vector::Tables(results)),
    )
    .unwrap();
    set(
        &s,
        &mut doc.root,
        "quests",
        Value::Vector(Vector::Tables(quests)),
    )
    .unwrap();
    let why = save(format, &doc, &body).unwrap_err().to_string();
    assert!(why.contains("results holds 4 values, not 3"), "{why}");
}

#[test]
fn a_quest_file_of_neither_form_is_refused_as_before() {
    let page = CodePage::default();
    let body = old_quests(2, SAME);
    for bytes in [&body[..body.len() - 1], &[&body[..], b"tail"].concat()[..]] {
        let why = file::open("NpcQuest.SData", bytes, LAYOUT, &layouts(), page).unwrap_err();
        assert!(why.to_string().contains("npcq table"), "{why}");
    }
    // A file with no quest is the same in both forms, and opens as it did.
    let (doc, _) = opened(&old_quests(0, SAME));
    assert!(
        tables_of(&doc.schema, &doc.root, "quests")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_old_quests_maximum_level_is_taken_as_stored() {
    let page = CodePage::default();
    let stored = |levels: [u16; 2]| {
        old_quests(2, &move |q, fixed, _| {
            fixed[2..4].copy_from_slice(&levels[q].to_le_bytes());
        })
    };
    let body = stored([60, 0]);
    let (table, format) = file::open("NpcQuest.SData", &body, LAYOUT, &layouts(), page).unwrap();
    for (typed, expected) in [(["70", "60"], [70, 60]), (["80", "70"], [80, 70])] {
        let mut s = file_session(&table, format);
        for (q, text) in typed.into_iter().enumerate() {
            s.set(&[f("quests"), Step::Index(q), f("maximum_level")], text)
                .unwrap();
        }
        assert!(
            grid_save(&s, format, &body).unwrap() == stored(expected),
            "{typed:?}"
        );
    }
}

#[test]
fn episode_6_quests_still_read_a_stored_60_as_80() {
    let page = CodePage::default();
    let ep6 = |minimum: u16| {
        let mut fixed = [0; QUEST];
        fixed[0..2].copy_from_slice(&minimum.to_le_bytes());
        fixed[2..4].copy_from_slice(&60u16.to_le_bytes());
        let quest = QuestRecord {
            id: 1,
            texts: [b"Quest\0".to_vec(), b"Go.\0".to_vec()],
            fixed,
            results: vec![
                QuestResult {
                    fixed: [0; 33],
                    response: b"Done\0".to_vec(),
                };
                6
            ],
            npc_texts: vec![b"Hi\0".to_vec(); 4],
        };
        let empty = [head(), 0u32.to_le_bytes().to_vec()].concat();
        NpcQuestFile {
            quests: vec![quest],
            ..NpcQuestFile::parse(&empty).unwrap()
        }
        .write()
    };
    let body = ep6(1);
    let (table, format) = file::open("NpcQuest.SData", &body, LAYOUT, &layouts(), page).unwrap();
    let mut s = file_session(&table, format);
    assert!(format.old_rules(&s.doc).is_none());
    let quest = [f("quests"), Step::Index(0)];
    let doc = &s.doc;
    let rows = tables_of(&doc.schema, &doc.root, "quests").unwrap();
    assert_eq!(int_of(&doc.schema, &rows[0], "maximum_level").unwrap(), 80);
    s.set(&[&quest[..], &[f("minimum_level")]].concat(), "5")
        .unwrap();
    assert!(grid_save(&s, format, &body).unwrap() == ep6(5));
    // Episode 6's client reads a stored 70 as 80 too, so 70 cannot be kept.
    s.set(&[&quest[..], &[f("maximum_level")]].concat(), "70")
        .unwrap();
    let why = grid_save(&s, format, &body).unwrap_err().to_string();
    assert!(why.contains("cannot hold"), "{why}");
}
