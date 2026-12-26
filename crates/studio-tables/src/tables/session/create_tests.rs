//! "Create new Item / Skill / Monster" (create.rs): the kind first, the key or id the client allows, the values of a row
//! of that kind, a name; one undo step; the file takes the new row and keeps the rest byte for byte. Built in memory
//! through the legacy layout, as the public edition opens item.SData, Skill.SData and Monster.SData.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use crate::sdata::monster::{MonsterFile, MonsterRecord, TAIL as MONSTER_TAIL};
use crate::sdata::skill::{LEVELS, SkillFile, SkillRecord, TAIL};
use crate::sdata::{envelope, file};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::session::tests::path;
use crate::tables::text::CodePage;
use crate::tables::{GridView, LayoutStore, Session, Step};

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

pub(super) fn open(name: &str, bytes: &[u8]) -> (Session, file::SDataFormat, LayoutStore) {
    let store = store().unwrap();
    let (table, format) = file::open(name, bytes, LAYOUT, &store, CodePage::default()).unwrap();
    let session = Session::open(&table, &store, CodePage::default()).unwrap();
    (session, format, store)
}

fn all(s: &Session, list: &[Step]) -> GridView {
    s.view(list, 0, 1000, "", None, None).unwrap()
}

fn cell(v: &GridView, row: usize, key: &str) -> String {
    let at = v
        .columns
        .iter()
        .position(|c| c.key == key)
        .unwrap_or_else(|| panic!("no column {key}"));
    v.rows[row].cells[at].text.clone()
}

fn save(s: &Session, format: &file::SDataFormat, bytes: &[u8], store: &LayoutStore) -> Vec<u8> {
    format.write(&s.doc, bytes, store, &mut Vec::new()).unwrap()
}

/// Saved, opened again and saved again: the same bytes.
fn round_trips(name: &str, saved: &[u8]) {
    let (again, format, store) = open(name, saved);
    assert_eq!(save(&again, &format, saved, &store), saved, "{name}");
}

// --- Items -------------------------------------------------------------------------------------------------------

pub(super) fn record(t: u8, id: u8, level: u16) -> Vec<u8> {
    let mut r: Vec<u8> = (0..EP64_RECORD).map(|k| (k * 3 + 1) as u8).collect();
    r[0] = t;
    r[1] = id;
    r[4..6].copy_from_slice(&level.to_le_bytes());
    r
}

pub(super) fn item(name: &str, fixed: Vec<u8>) -> ItemRecord {
    ItemRecord {
        texts: [format!("{name}\0").into_bytes(), b"\0".to_vec()],
        fixed,
    }
}

/// Type 1 holds ids 1 and 3 (place 2 is empty), type 2 none, type 3 id 1.
pub(super) fn item_file() -> Vec<u8> {
    let file = ItemFile {
        record: EP64_RECORD,
        groups: vec![
            vec![
                item("Short Sword", record(1, 1, 5)),
                ItemRecord {
                    texts: [Vec::new(), Vec::new()],
                    fixed: vec![0; EP64_RECORD],
                },
                item("Axe", record(1, 3, 40)),
            ],
            vec![],
            vec![item("Bow", record(3, 1, 12))],
        ],
    };
    envelope::seal(&file.write()).unwrap()
}

/// The clients' own item files store no text of no bytes: an empty one is its NUL alone (real files of Episodes 4,
/// 5 and 6, `sdata/tests/item_texts_real.rs`), and the reader counts on it, as the client's does. So whatever is
/// removed or emptied, the saved file is one the studio reads again: the only item of the highest type taken out,
/// every item taken out, and a description typed empty.
#[test]
fn an_item_table_saves_as_a_file_that_reads_again_whatever_is_removed_or_emptied() {
    let bytes = item_file();
    let list = path(&["items"]);
    let stored = |saved: &[u8]| ItemFile::parse(&envelope::open(saved).unwrap()).unwrap();
    for gone in [&[2][..], &[0], &[1], &[0, 1, 2]] {
        let (mut s, format, store) = open("Item.SData", &bytes);
        s.remove_rows(&list, gone).unwrap();
        let saved = save(&s, &format, &bytes, &store);
        let (again, ..) = open("Item.SData", &saved);
        assert_eq!(all(&again, &list).rows.len(), 3 - gone.len(), "{gone:?}");
        round_trips("Item.SData", &saved);
        // The slot of each item taken out: both texts the NUL alone. (Rows 0, 1 and 2 are 1:1, 1:3 and 3:1.)
        let file = stored(&saved);
        for &row in gone {
            let (group, place) = [(0, 0), (0, 2), (2, 0)][row];
            let texts = &file.groups[group][place].texts;
            assert_eq!(texts, &[vec![0], vec![0]], "{gone:?}");
        }
    }
    // A name and a description typed empty are each their NUL alone.
    let (mut s, format, store) = open("Item.SData", &bytes);
    s.set(&path(&["items", "2", "name"]), "").unwrap();
    s.set(&path(&["items", "2", "description"]), "").unwrap();
    let saved = save(&s, &format, &bytes, &store);
    assert_eq!(stored(&saved).groups[2][0].texts, [vec![0], vec![0]]);
    round_trips("Item.SData", &saved);
    // An item made in a slot that held no record, whose texts the file has with no bytes: its empty description
    // is written as a new item's, not as the slot's.
    let (mut s, format, store) = open("Item.SData", &bytes);
    assert!(stored(&bytes).groups[0][1].texts[1].is_empty());
    let key = Some(1 << 8 | 2);
    s.create_row(&[f("items")], Some(1 << 8), key, None, "Dagger")
        .unwrap();
    let saved = save(&s, &format, &bytes, &store);
    assert_eq!(stored(&saved).groups[0][1].texts[1], [0]);
    round_trips("Item.SData", &saved);
}

#[test]
fn an_item_plan_lists_the_types_the_next_free_id_and_the_items_of_the_type() {
    let (s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let plan = s.new_row_plan(&items, Some(1 << 8)).unwrap();
    // Key = type << 8 | id, the id 1 to 255; the next after the type's highest.
    assert_eq!(plan.id, 1 << 8 | 4);
    assert_eq!(plan.free, 253, "ids 2 and 4..=255 of type 1 are free");
    let names: Vec<_> = plan.samples.iter().map(|x| x.name.as_deref()).collect();
    assert_eq!(names, [Some("Short Sword"), Some("Axe")]);
    let kinds: Vec<_> = plan.kinds.iter().map(|k| (k.kind, k.count)).collect();
    assert_eq!(kinds, [(1, 2), (3, 1)]);
    // The session cannot tell Episode 5's widened items (item_ep5.rs); the command clears it for them (tables.rs).
    assert!(plan.newer);
    // A type with no items yet: id 1, nothing to copy.
    let empty = s.new_row_plan(&items, Some(2 << 8)).unwrap();
    assert_eq!((empty.id, empty.samples.len()), (2 << 8 | 1, 0));
}

#[test]
fn a_new_item_copies_the_chosen_item_takes_its_name_and_saves() {
    let bytes = item_file();
    let (mut s, format, store) = open("Item.SData", &bytes);
    let items = [f("items")];
    let plan = s.new_row_plan(&items, Some(1 << 8)).unwrap();
    let sword = plan.samples[0].row;
    let at = s
        .create_row(&items, Some(1 << 8), None, Some(sword), "Long Sword")
        .unwrap();
    let v = all(&s, &items);
    assert_eq!(cell(&v, at, "key"), (1 << 8 | 4).to_string());
    assert_eq!(cell(&v, at, "name_text"), "Long Sword");
    assert_eq!(cell(&v, at, "record08"), "1");
    assert_eq!(cell(&v, at, "record09"), "4");
    // One undo step takes it all back.
    let count = v.count;
    assert!(s.undo().unwrap());
    assert_eq!(all(&s, &items).count, count - 1);
    assert!(s.redo().unwrap());
    let saved = save(&s, &format, &bytes, &store);
    let back = ItemFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    let new = &back.groups[0][3];
    assert_eq!(new.texts[0], b"Long Sword\0");
    // The sword's values, with the new key's type and id where the record repeats them (item_record::ids).
    let mut expected = record(1, 1, 5);
    for (at, byte) in crate::tables::item_record::ids(1, 4) {
        expected[at] = byte;
    }
    assert_eq!(new.fixed, expected);
    // The other items stay as they were.
    let before = ItemFile::parse(&envelope::open(&bytes).unwrap()).unwrap();
    assert_eq!(back.groups[0][..3], before.groups[0][..]);
    assert_eq!(back.groups[2], before.groups[2]);
    round_trips("Item.SData", &saved);
}

#[test]
fn a_new_item_may_take_a_free_id_of_its_type_and_no_other() {
    let bytes = item_file();
    let (mut s, format, store) = open("Item.SData", &bytes);
    let items = [f("items")];
    let at = s
        .create_row(&items, Some(1 << 8), Some(1 << 8 | 2), Some(0), "Dagger")
        .unwrap();
    let v = all(&s, &items);
    assert_eq!(cell(&v, at, "key"), (1 << 8 | 2).to_string());
    assert_eq!(cell(&v, at, "record09"), "2");
    let count = v.count;
    // Taken, out of 1..=255, of another type, or a copy of another type's item: refused, nothing added.
    for (key, copy) in [
        (Some(1 << 8 | 3), Some(0)),
        (Some(1 << 8), Some(0)),
        (Some(2 << 8 | 1), Some(0)),
        (None, Some(cell_row(&v, "Bow"))),
    ] {
        assert!(
            s.create_row(&items, Some(1 << 8), key, copy, "X").is_err(),
            "{key:?} {copy:?}"
        );
    }
    assert_eq!(all(&s, &items).count, count);
    let saved = save(&s, &format, &bytes, &store);
    let back = ItemFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    assert_eq!(back.groups[0][1].texts[0], b"Dagger\0");
    assert_eq!(&back.groups[0][1].fixed[..2], &[1, 2]);
    round_trips("Item.SData", &saved);
}

#[test]
fn a_new_item_of_a_type_with_no_items_starts_empty_with_its_key() {
    let bytes = item_file();
    let (mut s, format, store) = open("Item.SData", &bytes);
    let items = [f("items")];
    let at = s
        .create_row(&items, Some(2 << 8), None, None, "Shield")
        .unwrap();
    let v = all(&s, &items);
    assert_eq!(cell(&v, at, "key"), (2 << 8 | 1).to_string());
    assert_eq!(cell(&v, at, "name_text"), "Shield");
    let saved = save(&s, &format, &bytes, &store);
    let back = ItemFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    assert_eq!(&back.groups[1][0].fixed[..2], &[2, 1]);
    round_trips("Item.SData", &saved);
}

fn cell_row(v: &GridView, name: &str) -> usize {
    (0..v.rows.len())
        .find(|&r| cell(v, r, "name_text") == name)
        .unwrap()
}

// --- Skills ------------------------------------------------------------------------------------------------------

/// Skill 1 "Strength Training Lv1".."Lv15" (icon 1), skill 2 "Chakra Lv1".. (icon 128).
pub(super) fn skill_file() -> Vec<u8> {
    let skill = |name: &str, icon: u8| {
        (0..LEVELS)
            .map(|k| {
                let mut tail = [0; TAIL];
                tail[0] = 1;
                tail[1] = icon;
                SkillRecord {
                    name: format!("{name} Lv{}\0", k + 1).into_bytes(),
                    description: b"Up\0".to_vec(),
                    tail,
                }
            })
            .collect()
    };
    let file = SkillFile {
        skills: vec![skill("Strength Training", 1), skill("Chakra", 128)],
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn a_new_skill_goes_at_the_end_with_the_next_id_and_the_copied_skills_levels() {
    let bytes = skill_file();
    let (mut s, format, store) = open("Skill.SData", &bytes);
    let skills = [f("skills")];
    let plan = s.new_row_plan(&skills, None).unwrap();
    // The id is the place + 1, so a new skill is the last.
    assert_eq!((plan.id, plan.at), (3, 2));
    assert_eq!(plan.samples[1].name.as_deref(), Some("Chakra"));
    let at = s
        .create_row(&skills, None, None, Some(1), "Iron Will")
        .unwrap();
    assert_eq!(at, 2);
    // A key or a place of another row is refused: the id is the place.
    assert!(s.create_row(&skills, None, Some(2), Some(1), "X").is_err());
    let saved = save(&s, &format, &bytes, &store);
    let back = SkillFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    assert_eq!(back.skills.len(), 3);
    let new = &back.skills[2];
    assert_eq!(new.len(), LEVELS);
    for (k, level) in new.iter().enumerate() {
        assert_eq!(level.name, format!("Iron Will Lv{}\0", k + 1).into_bytes());
        assert_eq!(level.tail[1], 128, "Chakra's icon");
    }
    let v = all(&s, &skills);
    assert_eq!(cell(&v, 2, "id"), "3");
    round_trips("Skill.SData", &saved);
}

// --- Monsters ----------------------------------------------------------------------------------------------------

pub(super) fn monster_file() -> Vec<u8> {
    let monster = |name: &str, level: u8| {
        let mut tail = [0; MONSTER_TAIL];
        tail[2] = level;
        tail[9] = 7;
        MonsterRecord {
            name: format!("{name}\0").into_bytes(),
            tail,
        }
    };
    let file = MonsterFile {
        monsters: vec![monster("Wolf", 3), monster("Bear", 9)],
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn a_new_monster_goes_at_the_end_its_id_its_place_and_copies_the_chosen_one() {
    let bytes = monster_file();
    let (mut s, format, store) = open("Monster.SData", &bytes);
    let monsters = [f("monsters")];
    let plan = s.new_row_plan(&monsters, None).unwrap();
    // The id is the 0-based place.
    assert_eq!((plan.id, plan.at), (2, 2));
    assert_eq!(plan.samples.len(), 2);
    let at = s
        .create_row(&monsters, None, None, Some(1), "Bear King")
        .unwrap();
    assert_eq!(at, 2);
    let v = all(&s, &monsters);
    assert_eq!(cell(&v, at, "display_name"), "Bear King");
    let saved = save(&s, &format, &bytes, &store);
    let back = MonsterFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    assert_eq!(back.monsters.len(), 3);
    assert_eq!(back.monsters[2].name, b"Bear King\0");
    assert_eq!(back.monsters[2].tail, back.monsters[1].tail);
    round_trips("Monster.SData", &saved);
}

#[test]
fn a_name_is_needed_and_a_copy_out_of_range_is_refused() {
    let (mut s, _, _) = open("Monster.SData", &monster_file());
    let monsters = [f("monsters")];
    assert!(s.create_row(&monsters, None, None, Some(0), "  ").is_err());
    assert!(s.create_row(&monsters, None, None, Some(9), "X").is_err());
    assert_eq!(all(&s, &monsters).count, 2);
}

#[test]
fn a_plan_is_only_for_items_skills_and_monsters_and_changes_nothing() {
    let bytes = monster_file();
    let (s, format, store) = open("Monster.SData", &bytes);
    let _ = s.new_row_plan(&[f("monsters")], None).unwrap();
    assert_eq!(save(&s, &format, &bytes, &store), bytes);
    assert!(s.new_row_plan(&[f("nothing")], None).is_err());
}
