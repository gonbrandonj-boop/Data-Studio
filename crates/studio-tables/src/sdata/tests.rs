//! SData ↔ conversions over synthetic tables, in the built-in layout (`tables/legacy_layout.rs`: the client's
//! schema text, ids in declaration order). `more_tables.rs` has the tables without a base of their own making.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::fields::{bytes_of, get, int_of, list_of, set, set_int, tables_of};
use super::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use super::monster::{MonsterFile, MonsterRecord};
use super::skill::{SkillFile, SkillRecord};
use super::*;
use crate::fb::{Value, Vector};
use crate::tables::legacy_layout;
use crate::tables::session::FieldEdit;
use crate::tables::text::CodePage;
use crate::tables::{Session, Step};

mod coverage;
mod item_texts_real;
mod language;
mod more_tables;
mod other_languages;
mod pages;
mod pages_detect;
mod pages_real;
mod server_numbers;
mod server_quests;
mod translations;

/// The file whose path ends in `suffix` (lower case, e.g. `\monster\monster.sdata`) in each of the four real
/// clients (`STUDIO_LEGACY_SAMPLES`), read only from its data.saf into memory. Fails when the samples are not set:
/// the tests that call it are ignored unless asked for (`--ignored`).
pub(super) fn real_files(suffix: &[u8]) -> Option<Vec<(&'static str, Vec<u8>)>> {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let mut out = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = samples.join(client);
        // A sample without its data file is said and left out: a test that needs that client's file then fails on
        // it, and one that looks at every client there is has not looked at this one.
        if !dir.join("data.saf").is_file() {
            eprintln!("SKIPPED {client}: its sample has no data.saf");
            continue;
        }
        let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
        let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            // The old clients' paths have no `data\` folder; `suffix` starts at a folder.
            if [b"\\", &path[..]]
                .concat()
                .to_ascii_lowercase()
                .ends_with(suffix)
            {
                out.push((client, saf.read(entry.offset, entry.size).unwrap()));
            }
        }
    }
    Some(out)
}

/// The built-in layout (`tables/legacy_layout.rs`): the client's own declarations of these tables.
fn layouts() -> LayoutStore {
    let store = legacy_layout::store().unwrap();
    store.insert(LAYOUT, legacy_layout::game_schema().unwrap());
    store
}
/// The same tables as the original game's files have them: no field for the server's numbers.
const LAYOUT: u32 = 0x0BAD_0001;

fn convert(
    inputs: &[(Kind, Vec<u8>)],
    bases: &[TableDocument],
    layout: Option<u32>,
) -> Result<Conversion> {
    to_doc(inputs, bases, layout, &layouts(), CodePage::default())
}

fn stored(text: &[u8]) -> Vec<u8> {
    if text.is_empty() {
        Vec::new()
    } else {
        [text, &[0]].concat()
    }
}

/// A 134-byte record of type `t` and id `id`: byte k is k * 3 + 1, but the Reqlevel (4..6) and record18 (18..20).
fn ep64(t: u8, id: u8, level: u16, record18: u16) -> Vec<u8> {
    let mut r: Vec<u8> = (0..EP64_RECORD).map(|k| (k * 3 + 1) as u8).collect();
    r[0] = t;
    r[1] = id;
    r[4..6].copy_from_slice(&level.to_le_bytes());
    r[18..20].copy_from_slice(&record18.to_le_bytes());
    r
}

/// An item as the clients' files store one: each text with its NUL, an empty one the NUL alone
/// (`tests/item_texts_real.rs`).
fn item(name: &[u8], description: &[u8], fixed: Vec<u8>) -> ItemRecord {
    let with_nul = |text: &[u8]| [text, &[0]].concat();
    ItemRecord {
        texts: [with_nul(name), with_nul(description)],
        fixed,
    }
}

/// Keys 1:1, 1:3 and 3:1; place 1:2 is empty and group 2 has no records.
fn items() -> ItemFile {
    ItemFile {
        record: EP64_RECORD,
        groups: vec![
            vec![
                item(b"Short Sword", b"A sword", ep64(1, 1, 5, 0x0203)),
                item(b"", b"", vec![0; EP64_RECORD]),
                item(b"Caf\xE9 Axe", b"", ep64(1, 3, 40, 0x0507)),
            ],
            vec![],
            vec![item(b"Bow", b"Long", ep64(3, 1, 12, 0x0001))],
        ],
    }
}

fn doc_of(conversion: &Conversion, name: &str) -> TableDocument {
    let out = conversion.outputs.iter().find(|o| o.name == name).unwrap();
    TableDocument::decode(&out.bytes, &layouts()).unwrap()
}

fn rows<'a>(doc: &'a TableDocument, list: &str) -> &'a [Table] {
    tables_of(&doc.schema, &doc.root, list).unwrap()
}

fn rows_mut<'a>(doc: &'a mut TableDocument, list: &str) -> &'a mut Vec<Table> {
    let index = doc
        .schema
        .object(doc.root.object)
        .unwrap()
        .field_index(list)
        .unwrap();
    match doc.root.fields[index].as_mut() {
        Some(Value::Vector(Vector::Tables(rows))) => rows,
        _ => panic!("{list}"),
    }
}

fn noted(conversion: &Conversion, text: &str) -> bool {
    conversion.notes.iter().any(|n| n.contains(text))
}

#[test]
fn item_records_become_the_cooks_rows() {
    let sealed = envelope::seal(&items().write()).unwrap();
    let conversion = convert(&[(Kind::Item, sealed)], &[], Some(LAYOUT)).unwrap();
    let doc = doc_of(&conversion, "item table");
    let s = &*doc.schema;
    let list = rows(&doc, "items");
    let keys: Vec<u64> = list.iter().map(|r| int_of(s, r, "key").unwrap()).collect();
    assert_eq!(keys, [0x0101, 0x0103, 0x0301]);
    let sword = &list[0];
    assert_eq!(bytes_of(s, sword, "name").unwrap(), b"Short Sword");
    assert_eq!(bytes_of(s, sword, "name_text").unwrap(), b"Short Sword");
    assert_eq!(bytes_of(s, sword, "description").unwrap(), b"A sword");
    assert_eq!(int_of(s, sword, "required_level").unwrap(), 5);
    assert_eq!(int_of(s, sword, "record18").unwrap(), 0x0203);
    assert_eq!(int_of(s, sword, "stroke").unwrap(), 0x03);
    assert_eq!(int_of(s, sword, "model").unwrap(), 7);
    assert_eq!(
        int_of(s, sword, "record5c").unwrap(),
        u64::from(u32::from_le_bytes([253, 0, 3, 6]))
    );
    assert_eq!(list_of(s, sword, "jobs").unwrap(), [22, 25, 28, 31, 34, 37]);
    assert_eq!(
        list_of(s, sword, "restore").unwrap(),
        [0x9A97, 0xA09D, 0xA6A3]
    );
    assert_eq!(
        bytes_of(s, sword, "fixed_record").unwrap(),
        ep64(1, 1, 5, 0x0203)
    );
    // The fields item.SData does not hold are left absent.
    assert!(get(s, sword, "record_a8").unwrap().is_none());
    assert_eq!(
        bytes_of(s, &list[1], "name").unwrap(),
        "Café Axe".as_bytes()
    );
    assert_eq!(bytes_of(s, &list[1], "name_text").unwrap(), b"Caf\xE9 Axe");
    assert!(
        noted(&conversion, "item table: record_a8, cast_time: not held"),
        "{:?}",
        conversion.notes
    );
}

#[test]
fn a_base_table_keeps_what_item_sdata_does_not_hold() {
    let sealed = envelope::seal(&items().write()).unwrap();
    let mut base = doc_of(
        &convert(&[(Kind::Item, sealed.clone())], &[], Some(LAYOUT)).unwrap(),
        "item table",
    );
    let schema = base.schema.clone();
    let bow = &mut rows_mut(&mut base, "items")[2];
    set_int(&schema, bow, "record_a8", 77).unwrap();
    set_int(&schema, bow, "cast_time", 1500).unwrap();
    let conversion = convert(&[(Kind::Item, sealed)], &[base], None).unwrap();
    let doc = doc_of(&conversion, "item table");
    let list = rows(&doc, "items");
    assert_eq!(int_of(&doc.schema, &list[2], "record_a8").unwrap(), 77);
    assert_eq!(int_of(&doc.schema, &list[2], "cast_time").unwrap(), 1500);
    assert!(get(&doc.schema, &list[0], "record_a8").unwrap().is_none());
    assert!(!noted(&conversion, "not held"), "{:?}", conversion.notes);
}

#[test]
fn an_episode_5_item_table_keeps_what_the_client_reads() {
    let mut fixed = vec![0u8; EP54_RECORD];
    (fixed[0], fixed[1], fixed[2], fixed[3], fixed[32]) = (1, 1, 9, 4, 7);
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![vec![ItemRecord {
            texts: [stored(b"Old"), Vec::new()],
            fixed,
        }]],
    };
    assert_eq!(ItemFile::parse(&file.write()).unwrap(), file);
    let conversion = convert(&[(Kind::Item, file.write())], &[], Some(LAYOUT)).unwrap();
    let doc = doc_of(&conversion, "item table");
    let row = &rows(&doc, "items")[0];
    let s = &*doc.schema;
    let values: Vec<u64> = [
        "model",
        "icon",
        "attack_range",
        "record09",
        "required_level",
    ]
    .iter()
    .map(|f| int_of(s, row, f).unwrap())
    .collect();
    assert_eq!(values, [9, 4, 7, 1, 0]);
    assert!(bytes_of(s, row, "fixed_record").unwrap().is_empty());
    assert!(noted(&conversion, "Episode 5.4"), "{:?}", conversion.notes);
}

fn tail(seed: u8) -> [u8; 31] {
    core::array::from_fn(|k| (k as u8).wrapping_mul(7) ^ seed)
}

fn monsters() -> MonsterFile {
    MonsterFile {
        monsters: vec![
            MonsterRecord {
                name: b"Wolf\0".to_vec(),
                tail: tail(1),
            },
            MonsterRecord {
                name: b"Bad\x01Name\0".to_vec(),
                tail: tail(2),
            },
            MonsterRecord {
                name: Vec::new(),
                tail: tail(3),
            },
        ],
        colours: Vec::new(),
    }
}

fn skill_tail(seed: u8) -> [u8; 138] {
    let mut t: [u8; 138] = core::array::from_fn(|k| (k as u8).wrapping_mul(13).wrapping_add(seed));
    t[23..25].copy_from_slice(&1234u16.to_le_bytes());
    t
}

fn skills(count: usize, seed: u8) -> SkillFile {
    SkillFile {
        skills: (0..count)
            .map(|g| {
                (0..15)
                    .map(|l| SkillRecord {
                        name: format!("S{g}L{l}\0").into_bytes(),
                        description: if l == 0 {
                            b"desc\0".to_vec()
                        } else {
                            Vec::new()
                        },
                        tail: skill_tail(seed + (g * 15 + l) as u8),
                    })
                    .collect()
            })
            .collect(),
    }
}

#[test]
fn a_skill_table_without_npc_skills_says_so() {
    let player = envelope::seal(&skills(1, 0).write()).unwrap();
    let conversion = convert(&[(Kind::Skill, player)], &[], Some(LAYOUT)).unwrap();
    assert!(rows(&doc_of(&conversion, "skil table"), "npc_skills").is_empty());
    assert!(
        noted(&conversion, "npc_skills: no NpcSkill.SData given"),
        "{:?}",
        conversion.notes
    );
}

fn opened(name: &str, bytes: &[u8]) -> (TableDocument, file::SDataFormat) {
    let (table, format) = file::open(name, bytes, LAYOUT, &layouts(), CodePage::default()).unwrap();
    (TableDocument::decode(&table, &layouts()).unwrap(), format)
}

#[test]
fn a_file_opens_and_saves_back_byte_for_byte() {
    let bodies = [
        ("Item.SData", items().write()),
        ("monster.sdata", monsters().write()),
        ("Skill-old.SData", skills(3, 1).write()),
        ("NpcSkill (2).SData", skills(3, 5).write()),
        ("GuildHouse.SData", b"any bytes".to_vec()),
    ];
    for (name, body) in bodies {
        // Bytes after the last record are kept.
        let body = [body, b"tail".to_vec()].concat();
        for bytes in [body.clone(), envelope::seal(&body).unwrap()] {
            let (doc, format) = opened(name, &bytes);
            let guild = name == "GuildHouse.SData";
            assert_eq!(format.sealed, !guild && bytes != body, "{name}");
            assert!(
                format
                    .write(&doc, &bytes, &layouts(), &mut Vec::new())
                    .unwrap()
                    == bytes,
                "{name}"
            );
        }
    }
    let e = file::open("Items.SData", b"x", LAYOUT, &layouts(), CodePage::default());
    assert!(
        e.unwrap_err()
            .to_string()
            .contains("known by its file name")
    );
}

#[test]
fn an_edited_file_changes_only_the_edit() {
    let body = [items().write(), b"tail".to_vec()].concat();
    for bytes in [body.clone(), envelope::seal(&body).unwrap()] {
        let (table, format) = file::open(
            "Item.SData",
            &bytes,
            LAYOUT,
            &layouts(),
            CodePage::default(),
        )
        .unwrap();
        let mut s = Session::open(&table, &layouts(), CodePage::default()).unwrap();
        let cell = |name: &str| {
            let field = |f: &str| Step::Field(f.to_owned());
            [field("items"), Step::Index(0), field(name)]
        };
        let save = |s: &Session| format.write(&s.doc, &bytes, &layouts(), &mut Vec::new());
        s.set(&cell("required_level"), "70").unwrap();
        // One name in the file: either column changes both.
        s.set(&cell("name"), "Caf\u{e9}").unwrap();
        let now = save(&s).unwrap();
        assert_eq!(envelope::is_enveloped(&now), format.sealed);
        let mut expected = items();
        expected.groups[0][0].fixed[4..6].copy_from_slice(&[70, 0]);
        expected.groups[0][0].texts[0] = stored(b"Caf\xe9");
        let expected = [expected.write(), b"tail".to_vec()].concat();
        assert!(envelope::open(&now).unwrap() == expected);
        // A name the code page has no letters for is in `name` only, and no file has a place for that.
        s.set(&cell("name"), "\u{ac00}").unwrap();
        let why = save(&s).unwrap_err().to_string();
        assert!(why.contains("item 1:1 name"), "{why}");
        assert!(why.contains("one name"), "{why}");
    }
}

#[test]
fn the_two_names_of_an_item_follow_each_other() {
    let sealed = envelope::seal(&items().write()).unwrap();
    let page = CodePage::default();
    let (table, format) = file::open("Item.SData", &sealed, LAYOUT, &layouts(), page).unwrap();
    let mut s = Session::open(&table, &layouts(), page).unwrap();
    let field = |f: &str| Step::Field(f.to_owned());
    let list = [field("items")];
    let row = [field("items"), Step::Index(0)];
    let names = |s: &Session| {
        let v = s.view(&list, 0, 9, "", None, None).unwrap();
        ["name", "name_text"].map(|key| {
            let at = v.columns.iter().position(|c| c.key == key).unwrap();
            v.rows[0].cells[at].text.clone()
        })
    };
    let typed = |name: &str, text: &str| FieldEdit {
        path: vec![field(name)],
        text: text.to_owned(),
    };
    let was = names(&s);
    assert_eq!(was[0], was[1]);
    // The record editor and Batch edit, each one undo step.
    s.set_fields(&row, &[typed("name_text", "Axe")]).unwrap();
    assert_eq!(names(&s), ["Axe", "Axe"]);
    s.batch(&list, &[0], "name", "=Bow").unwrap();
    assert_eq!(names(&s), ["Bow", "Bow"]);
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(names(&s), was);
    s.redo().unwrap();
    assert_eq!(names(&s), ["Axe", "Axe"]);
    // Both typed are both kept, and from then on they go their own way.
    s.set_fields(&row, &[typed("name", "One"), typed("name_text", "Two")])
        .unwrap();
    assert_eq!(names(&s), ["One", "Two"]);
    s.set(&[&row[..], &[field("name")]].concat(), "Three")
        .unwrap();
    assert_eq!(names(&s), ["Three", "Two"]);
    let why = format
        .write(&s.doc, &sealed, &layouts(), &mut Vec::new())
        .unwrap_err();
    assert!(why.to_string().contains("one name"), "{why}");
}

#[test]
fn an_episode_5_4_item_file_stays_one() {
    let mut fixed = vec![0xAA; EP54_RECORD];
    (fixed[0], fixed[1]) = (1, 1);
    let mut file = ItemFile {
        record: EP54_RECORD,
        groups: vec![vec![item(b"Old", b"", fixed)]],
    };
    let bytes = file.write();
    let (mut doc, format) = opened("Item.SData", &bytes);
    assert!(format.ep54 && !format.sealed);
    assert!(
        format
            .write(&doc, &bytes, &layouts(), &mut Vec::new())
            .unwrap()
            == bytes
    );
    let s = doc.schema.clone();
    let mut put = |name: &str, value: u64| {
        let row = &mut rows_mut(&mut doc, "items")[0];
        set_int(&s, row, name, value).unwrap();
        // As the session does: the field's copy in the record follows it.
        let mut record = super::fields::bytes_of(&s, row, "fixed_record").unwrap();
        for (at, width) in crate::tables::item_record::copies(name, None) {
            record[at..at + width].copy_from_slice(&value.to_le_bytes()[..width]);
        }
        super::fields::set(&s, row, "fixed_record", super::item::bytes(&record)).unwrap();
        format.write(&doc, &bytes, &layouts(), &mut Vec::new())
    };
    file.groups[0][0].fixed[2] = 9;
    assert!(put("model", 9).unwrap() == file.write());
    // Every named field has its place; what the file has no place for is refused.
    file.groups[0][0].fixed[4..6].copy_from_slice(&5u16.to_le_bytes());
    assert!(put("required_level", 5).unwrap() == file.write());
    let why = put("record5c", 5).unwrap_err().to_string();
    assert!(why.contains("item 1:1: record5c is 5"), "{why}");
    put("record5c", 0).unwrap();
    assert!(put("attack_range", 256).is_err());
    put("attack_range", 0xAA).unwrap();
    // An item moved to another id takes its record with it; its old place is emptied.
    let moved = ItemFile::parse(&put("key", 0x0102).unwrap()).unwrap();
    assert_eq!(moved.groups[0][0].fixed, vec![0; EP54_RECORD]);
    assert_eq!(moved.groups[0][1].fixed[4], 5);
    assert_eq!(moved.groups[0][1].fixed[39..47], [0xAA; 8]);
}
