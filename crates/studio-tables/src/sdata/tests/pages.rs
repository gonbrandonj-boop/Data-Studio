//! A file does not say which code page its texts were written in, so the studio may show them in the wrong one. These
//! tests hold what must be true whatever page that is: a file opened and saved is the same bytes, an edit of a number
//! leaves every text's bytes alone, and a text typed in a page is written in that page and no other text with it.

use super::more_tables::{ep8, ep8_texts, npc_quests};
use super::*;
use crate::sdata::cash::{CashFile, CashRecord};
use crate::sdata::ep8_file::Ep8Format;
use crate::sdata::set_item::{PARTS, SetItemFile, SetRecord};
use crate::tables::text::CODE_PAGES;

/// Texts as clients of other languages hold them, each in its own page, and bytes that are text in no page.
fn foreign() -> Vec<Vec<u8>> {
    let written: [(&str, &str); 8] = [
        ("GBK", "骑士之剑"),
        ("GBK", "生命恢复药水"),
        ("Big5", "騎士之劍"),
        ("EUC-KR", "기사의 검"),
        ("Shift_JIS", "体力回復ポーション"),
        ("windows-1251", "Меч рыцаря"),
        ("windows-874", "ดาบอัศวิน"),
        ("windows-1252", "Épée du Chêne"),
    ];
    let mut out: Vec<Vec<u8>> = written
        .iter()
        .map(|(label, text)| {
            let page = CodePage::from_label(label).unwrap();
            page.encode_exact(text).unwrap()
        })
        .collect();
    // A lead byte with nothing behind it, bytes no page has a letter for, and a control character.
    out.extend([
        b"Sword \xC6".to_vec(),
        b"\x81\xFF\x80\xA0".to_vec(),
        b"Bad\x01Name".to_vec(),
    ]);
    out
}

/// The `n`th foreign text, with its NUL.
fn text(n: usize) -> Vec<u8> {
    let all = foreign();
    [&all[n % all.len()][..], &[0]].concat()
}

fn pages() -> Vec<CodePage> {
    (CODE_PAGES.iter())
        .map(|(label, _)| CodePage::from_label(label).unwrap())
        .collect()
}

/// One file of each old table that holds text, every text a foreign one.
fn files() -> Vec<(&'static str, Vec<u8>)> {
    files_of(&foreign())
}

/// One file of each old table that holds text, its texts those of `all`, each in more than one place.
pub(super) fn files_of(all: &[Vec<u8>]) -> Vec<(&'static str, Vec<u8>)> {
    let count = all.len();
    let text = |n: usize| [&all[n % count][..], &[0]].concat();
    let items = ItemFile {
        record: EP64_RECORD,
        groups: vec![
            (0..count)
                .map(|n| {
                    let mut record = item(b"", b"", ep64(1, n as u8 + 1, 5, 0x0203));
                    record.texts = [text(n), text(n + 1)];
                    record
                })
                .collect(),
        ],
    };
    let old_items = ItemFile {
        record: EP54_RECORD,
        groups: vec![
            (0..count)
                .map(|n| {
                    let mut fixed: Vec<u8> = (0..EP54_RECORD).map(|k| (k * 5 + 3) as u8).collect();
                    (fixed[0], fixed[1]) = (1, n as u8 + 1);
                    ItemRecord {
                        texts: [text(n), text(n + 2)],
                        fixed,
                    }
                })
                .collect(),
        ],
    };
    let monsters = MonsterFile {
        monsters: (0..count)
            .map(|n| MonsterRecord {
                name: text(n),
                tail: tail(n as u8),
            })
            .collect(),
        colours: Vec::new(),
    };
    // The skills' fixture counts its rows in a byte.
    let mut skills = skills(count.min(12), 1);
    for (n, group) in skills.skills.iter_mut().enumerate() {
        for (level, skill) in group.iter_mut().enumerate() {
            skill.name = text(n + level);
            skill.description = text(n + level + 3);
        }
    }
    let mut quests = npc_quests();
    let mut n = 0;
    let mut next = || {
        n += 1;
        text(n)
    };
    for npc in quests.groups.iter_mut().flatten() {
        npc.texts = [next(), next()];
        for gate in &mut npc.gates {
            gate.label = next();
        }
    }
    for quest in &mut quests.quests {
        quest.texts = [next(), next()];
        for result in &mut quest.results {
            result.response = next();
        }
        for said in &mut quest.npc_texts {
            *said = next();
        }
    }
    let cash = CashFile {
        products: (0..count)
            .map(|n| CashRecord {
                head: core::array::from_fn(|k| (k as u8).wrapping_mul(3).wrapping_add(n as u8)),
                texts: [text(n), format!("Code_{n}\0").into_bytes(), text(n + 4)],
            })
            .collect(),
    };
    let sets = SetItemFile {
        sets: (0..count)
            .map(|n| SetRecord {
                id: n as u16 + 1,
                name: text(n),
                members: [[1, n as u16 + 1]; PARTS],
                bonuses: core::array::from_fn(|k| text(n + k)),
            })
            .collect(),
    };
    vec![
        ("Item.SData", items.write()),
        ("Item-old.SData", old_items.write()),
        ("Monster.SData", monsters.write()),
        ("Skill.SData", skills.write()),
        ("NpcSkill.SData", skills.write()),
        ("NpcQuest.SData", quests.write()),
        ("Cash.SData", cash.write().unwrap()),
        ("SetItem.SData", sets.write().unwrap()),
    ]
}

pub(super) fn open_in(name: &str, bytes: &[u8], page: CodePage) -> (Session, file::SDataFormat) {
    let store = layouts();
    let (table, format) = file::open(name, bytes, LAYOUT, &store, page)
        .unwrap_or_else(|e| panic!("{name} in {}: {e}", page.label()));
    (Session::open(&table, &store, page).unwrap(), format)
}

pub(super) fn saved(s: &Session, format: &file::SDataFormat, bytes: &[u8]) -> Vec<u8> {
    format
        .write(&s.doc, bytes, &layouts(), &mut Vec::new())
        .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn a_file_of_any_language_saves_as_it_was_in_every_code_page() {
    for (name, bytes) in files() {
        for page in pages() {
            let (s, format) = open_in(name, &bytes, page);
            assert!(
                saved(&s, &format, &bytes) == bytes,
                "{name} opened in {} did not save as it was",
                page.label()
            );
        }
    }
}

/// The Episode 8 pair: the data file and its text file, whose texts have no NUL.
fn ep8_pair() -> (Vec<u8>, Vec<u8>) {
    ep8_pair_of(&foreign())
}

/// An Episode 8 pair whose monsters are named by `all`.
pub(super) fn ep8_pair_of(all: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let rows: Vec<Vec<i64>> = (0..all.len() as i64)
        .map(|n| vec![n, 70_000 + n, 3, 1])
        .collect();
    let rows: Vec<&[i64]> = rows.iter().map(Vec::as_slice).collect();
    let mut header = envelope::SIGNATURE.to_vec();
    header.resize(64, 0xA5);
    let mut table = ep8(&["id", "hp", "level", "image"], &rows);
    table.resize(table.len().next_multiple_of(16), 0);
    let mut data = [header, table].concat();
    envelope::encrypt(&mut data[64..]);
    let texts: Vec<(i64, [&[u8]; 1])> = (all.iter().enumerate())
        .map(|(n, t)| (n as i64, [&t[..]]))
        .collect();
    let texts: Vec<(i64, &[&[u8]])> = texts.iter().map(|(n, t)| (*n, &t[..])).collect();
    (data, ep8_texts(&["id", "name"], &texts))
}

#[test]
fn an_episode_8_pair_of_any_language_saves_as_it_was_in_every_code_page() {
    let (data, texts) = ep8_pair();
    for page in pages() {
        let (format, _) = Ep8Format::of_name("DBMonsterData.SData", page).unwrap();
        let store = layouts();
        let table = format.open(&data, Some(&texts), LAYOUT, &store).unwrap();
        let s = Session::open(&table, &store, page).unwrap();
        let made = format
            .write(&s.doc, &data, Some(&texts), &store, &mut Vec::new())
            .unwrap();
        assert!(
            made == (data.clone(), Some(texts.clone())),
            "opened in {}",
            page.label()
        );
    }
}

fn field(name: &str) -> Step {
    Step::Field(name.to_owned())
}

/// Where the two files differ, when they are of one length.
fn differing(a: &[u8], b: &[u8]) -> Option<Vec<usize>> {
    (a.len() == b.len()).then(|| (0..a.len()).filter(|&i| a[i] != b[i]).collect())
}

#[test]
fn a_number_edited_in_any_code_page_leaves_every_text_as_it_was() {
    let cells: [(&str, [Step; 3], usize); 3] = [
        (
            "Item.SData",
            [field("items"), Step::Index(2), field("required_level")],
            2,
        ),
        (
            "Item-old.SData",
            [field("items"), Step::Index(2), field("required_level")],
            2,
        ),
        (
            "Cash.SData",
            [field("products"), Step::Index(2), field("price")],
            4,
        ),
    ];
    let all = files();
    for (name, cell, width) in cells {
        let (_, bytes) = all.iter().find(|(n, _)| *n == name).unwrap();
        for page in pages() {
            let (mut s, format) = open_in(name, bytes, page);
            s.set(&cell, "77").unwrap();
            let now = saved(&s, &format, bytes);
            let changed = differing(&now, bytes)
                .unwrap_or_else(|| panic!("{name} in {}: another length", page.label()));
            assert!(
                !changed.is_empty() && changed.len() <= width,
                "{name} in {}: {} bytes changed",
                page.label(),
                changed.len()
            );
        }
    }
}

#[test]
fn a_text_typed_in_a_code_page_is_written_in_it_and_no_other_text_with_it() {
    let all = files();
    let typed: [(&str, &str); 4] = [
        ("GBK", "光明联盟"),
        ("EUC-KR", "빛의 연합"),
        ("windows-1251", "Щит стража"),
        ("windows-1252", "Bouclier doré"),
    ];
    for name in ["Item.SData", "Item-old.SData", "Monster.SData"] {
        let (_, bytes) = all.iter().find(|(n, _)| *n == name).unwrap();
        let (list, column) = if name == "Monster.SData" {
            ("monsters", "display_name")
        } else {
            ("items", "name")
        };
        for (label, words) in typed {
            let page = CodePage::from_label(label).unwrap();
            let (mut s, format) = open_in(name, bytes, page);
            s.set(&[field(list), Step::Index(2), field(column)], words)
                .unwrap();
            let now = saved(&s, &format, bytes);
            let written = page.encode_exact(words).unwrap();
            let (was, is) = (text(2), [&written[..], &[0]].concat());
            // The one text is replaced where it stood; everything before and after is the same bytes.
            let at = (0..bytes.len())
                .find(|&i| bytes[i..].starts_with(&was) && now[i..].starts_with(&is))
                .unwrap_or_else(|| {
                    panic!("{name} in {label}: the typed name is not where the old one was")
                });
            // The dword before a text is its length, which changes with it.
            let head = at - 4;
            assert!(
                now[..head] == bytes[..head],
                "{name} in {label}: before the name"
            );
            assert_eq!(
                now[head..at],
                (is.len() as u32).to_le_bytes(),
                "{name} in {label}: its length"
            );
            let rest = |file: &[u8], len: usize| file[at + len..].to_vec();
            assert!(
                rest(&now, is.len()) == rest(bytes, was.len()),
                "{name} in {label}: after the name"
            );
        }
    }
}

#[test]
fn a_letter_the_code_page_cannot_hold_is_refused_and_nothing_is_written() {
    let all = files();
    let (_, bytes) = all.iter().find(|(n, _)| *n == "Monster.SData").unwrap();
    let page = CodePage::from_label("windows-1252").unwrap();
    let (mut s, format) = open_in("Monster.SData", bytes, page);
    let cell = [field("monsters"), Step::Index(2), field("display_name")];
    // The cell holds any letter, so the typing is taken; the file is refused when it is made, and no `?` is written
    // in the letter's place.
    s.set(&cell, "骑士").unwrap();
    let made = format.write(&s.doc, bytes, &layouts(), &mut Vec::new());
    let why = made
        .expect_err("a name Windows-1252 cannot hold was written")
        .to_string();
    assert!(why.contains("nothing was saved"), "{why}");
}
