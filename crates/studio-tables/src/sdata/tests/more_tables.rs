//! Cash, set item, kill status, dual layer clothes, guild house and NPC quest tables, and the second readings.

use super::super::ep8_file::Ep8Format;
use super::super::fields::{field, read_int, tables_mut};
use super::super::npc_quest::{Gate, NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use super::*;

/// Bytes that differ from their neighbours.
fn pattern<const N: usize>(seed: u8) -> [u8; N] {
    core::array::from_fn(|k| (k as u8).wrapping_mul(7).wrapping_add(seed))
}

pub(super) fn npc(seed: u8, group: usize) -> NpcRecord {
    let mut fixed = pattern::<20>(seed);
    if group != 1 {
        fixed[3] = 0;
    }
    let gate = |i: u8| Gate {
        fixed: pattern::<18>(seed + i),
        label: format!("Gate {i}\0").into_bytes(),
    };
    NpcRecord {
        fixed,
        texts: [format!("Npc{seed}\0x").into_bytes(), b"Caf\xE9\0".to_vec()],
        shop: if group == 1 {
            vec![[1, 2], [3, 4]]
        } else {
            vec![]
        },
        gates: if group == 2 {
            (0..3).map(gate).collect()
        } else {
            vec![]
        },
        links: [vec![1, 2], vec![]],
    }
}

pub(super) fn npc_quests() -> NpcQuestFile {
    let quest = |id: u16, maximum: u16| {
        let mut fixed = pattern::<87>(id as u8);
        fixed[2..4].copy_from_slice(&maximum.to_le_bytes());
        let result = |i: u8| QuestResult {
            fixed: pattern::<33>(i),
            response: b"Well done\0".to_vec(),
        };
        QuestRecord {
            id,
            texts: [format!("Quest {id}\0").into_bytes(), Vec::new()],
            fixed,
            results: (0..6).map(result).collect(),
            npc_texts: (0..4).map(|i| format!("Text {i}\0").into_bytes()).collect(),
        }
    };
    let mut file = NpcQuestFile {
        groups: vec![vec![]; 13],
        items: vec![Default::default(); 65536],
        quests: vec![quest(1, 60), quest(2, 80), quest(3, 45)],
    };
    file.groups[0] = vec![npc(10, 1), npc(20, 1)];
    file.groups[1] = vec![npc(30, 2)];
    file.groups[12] = vec![npc(40, 13)];
    file.items[0x1905] = [vec![3], vec![2, 3]];
    file
}

/// One monster whose HP, name and level are set.
fn wolf() -> MonsterFile {
    let mut tail = [0; 31];
    tail[2] = 5;
    tail[5] = 100;
    MonsterFile {
        monsters: vec![MonsterRecord {
            name: b"Wolf\0".to_vec(),
            tail,
        }],
        colours: Vec::new(),
    }
}

#[test]
fn what_a_table_cannot_keep_of_a_file_is_said() {
    let said = "Keep the file";
    let of = |kind, body: Vec<u8>| {
        convert(&[(kind, envelope::seal(&body).unwrap())], &[], Some(LAYOUT)).unwrap()
    };
    let mut file = wolf();
    let hp = of(Kind::Monster, file.write());
    assert!(noted(&hp, "no place for the HP"), "{:?}", hp.notes);
    file.monsters[0].tail[5] = 0;
    let whole = of(Kind::Monster, file.write());
    assert!(!noted(&whole, said), "{:?}", whole.notes);
    let server = of(Kind::Skill, skills(1, 0).write());
    assert!(noted(&server, "Skill.SData cannot"), "{:?}", server.notes);
    assert!(noted(&server, "damage, heal"), "{:?}", server.notes);
    assert!(!noted(&of(Kind::Item, items().write()), said));
}

#[test]
fn a_base_skill_is_found_by_its_id() {
    let input = [(Kind::Skill, envelope::seal(&skills(2, 0).write()).unwrap())];
    let mut base = doc_of(&convert(&input, &[], Some(LAYOUT)).unwrap(), "skil table");
    let schema = base.schema.clone();
    // The base lacks skill 1, so skill 2 stands first in its list.
    let mut second = rows(&base, "skills")[1].clone();
    let mut levels = tables_of(&schema, &second, "levels").unwrap().to_vec();
    set_int(&schema, &mut levels[0], "tactic_zone_bound", 1).unwrap();
    let levels = Value::Vector(Vector::Tables(levels));
    set(&schema, &mut second, "levels", levels).unwrap();
    let only = Value::Vector(Vector::Tables(vec![second]));
    set(&schema, &mut base.root, "skills", only).unwrap();
    let doc = doc_of(&convert(&input, &[base], None).unwrap(), "skil table");
    let bound = |g: usize| {
        let levels = tables_of(&schema, &rows(&doc, "skills")[g], "levels").unwrap();
        int_of(&schema, &levels[0], "tactic_zone_bound").unwrap()
    };
    assert_eq!([bound(0), bound(1)], [0, 1]);
}

/// An Episode 8 table of these columns and rows.
pub(super) fn ep8(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend(
        rows.iter()
            .flat_map(|r| r.iter())
            .flat_map(|c| c.to_le_bytes()),
    );
    out
}

/// An Episode 8 text table of one key.
pub(super) fn ep8_texts(columns: &[&str], rows: &[(i64, &[&[u8]])]) -> Vec<u8> {
    let mut out = ep8(columns, &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (key, texts) in rows {
        out.extend_from_slice(&key.to_le_bytes());
        for text in *texts {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

/// The Episode 8 files of three monsters, with a column and a text row no table holds.
fn ep8_monsters() -> [Vec<u8>; 2] {
    let mut header = envelope::SIGNATURE.to_vec();
    header.resize(64, 0xA5);
    let rows: [&[i64]; 3] = [
        &[0, 70_000, 3, 999, 1],
        &[1, 80_000, 4, 998, 2],
        &[2, 90_000, 5, 997, 3],
    ];
    let mut table = ep8(&["id", "hp", "level", "only_ep8", "image"], &rows);
    table.resize(table.len().next_multiple_of(16), 0);
    let data = [header, table].concat();
    let text = ep8_texts(
        &["id", "name", "other"],
        &[
            (0, &[b"A", b"a"]),
            (1, &[b"B", b"b"]),
            (2, &[b"C", b"c"]),
            (9, &[b"Z", b"z"]),
        ],
    );
    [data, text]
}

/// A made file with its body decrypted.
fn open_ep8(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for block in out[64..].as_chunks_mut::<16>().0 {
        super::super::seed::decrypt_block(&super::super::seed::LEGACY_SCHEDULE, block);
    }
    out
}

type Product = (i64, &'static str, i64, i64);

/// An Episode 8 item mall: goods id, code, price and `Multi_BuyCost2`, which no table document keeps.
pub(super) fn ep8_products(rows: &[Product]) -> Vec<u8> {
    let columns = [
        "ProductCode",
        "goods_id",
        "Multi_BuyCost1",
        "Multi_BuyCost2",
    ];
    let mut out = ep8(&columns, &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (id, code, price, second) in rows {
        out.push(code.len() as u8);
        out.extend_from_slice(code.as_bytes());
        out.extend([id, price, second].iter().flat_map(|c| c.to_le_bytes()));
    }
    out
}

fn ep8_doc(name: &str, data: &[u8], texts: Option<&[u8]>) -> (Ep8Format, TableDocument) {
    let (format, _) = Ep8Format::of_name(name, CodePage::default()).unwrap();
    let table = format.open(data, texts, LAYOUT, &layouts()).unwrap();
    let doc = TableDocument::decode(&table, &layouts()).unwrap();
    assert!(doc.encode().unwrap() == table, "{name}: encoded again");
    (format, doc)
}

#[test]
fn episode_8_files_open_and_an_edit_changes_one_cell() {
    let [held, text] = ep8_monsters();
    let mut data = held.clone();
    envelope::encrypt(&mut data[64..]);
    let (format, mut doc) = ep8_doc("DBMonsterData_.SData", &data, Some(&text));
    assert_eq!(rows(&doc, "monsters").len(), 3);
    let same = format
        .write(&doc, &data, Some(&text), &layouts(), &mut Vec::new())
        .unwrap();
    assert!(same == (data.clone(), Some(text.clone())));

    let schema = doc.schema.clone();
    set_int(&schema, &mut rows_mut(&mut doc, "monsters")[1], "level", 60).unwrap();
    let (made, texts) = format
        .write(&doc, &data, Some(&text), &layouts(), &mut Vec::new())
        .unwrap();
    assert!(texts.as_deref() == Some(&text[..]));
    let made = open_ep8(&made);
    let changed: Vec<usize> = (64..held.len()).filter(|&i| made[i] != held[i]).collect();
    let cells = 64 + ep8(&["id", "hp", "level", "only_ep8", "image"], &[]).len();
    assert_eq!(changed, [cells + (5 + 2) * 8]);
}

/// The studio never touches this file's own drops.
#[test]
fn an_edited_monster_keeps_its_episode_8_drops() {
    let columns = [
        "id",
        "level",
        "image",
        "item1",
        "itemdroprate1",
        "item7",
        "itemdroprate7",
    ];
    let data = ep8(
        &columns,
        &[
            &[1, 5, 0, 206, 30, 6, 5000],
            &[2, 6, 0, 8, 100, 9, 1_000_000],
        ],
    );
    let (format, mut doc) = ep8_doc("DBMonsterData.SData", &data, None);
    let schema = doc.schema.clone();
    let wolf = &mut rows_mut(&mut doc, "monsters")[1];
    set_int(&schema, wolf, "level", 60).unwrap();
    let (made, _) = format
        .write(&doc, &data, None, &layouts(), &mut Vec::new())
        .unwrap();
    let level = data.len() - 14 * 8 + 8;
    let changed: Vec<usize> = (0..data.len()).filter(|&i| made[i] != data[i]).collect();
    assert_eq!((made.len(), changed), (data.len(), vec![level]));
}

#[test]
fn an_episode_8_name_needs_its_text_file() {
    let [held, _] = ep8_monsters();
    let mut data = held;
    envelope::encrypt(&mut data[64..]);
    let (format, mut doc) = ep8_doc("dbmonsterdata.sdata", &data, None);
    let schema = doc.schema.clone();
    let wolf = &mut rows_mut(&mut doc, "monsters")[1];
    let name = Value::String(b"Wolf".to_vec());
    set(&schema, wolf, "display_name", name).unwrap();
    let refused = format
        .write(&doc, &data, None, &layouts(), &mut Vec::new())
        .unwrap_err();
    let refused = refused.to_string();
    assert!(
        refused.contains("without a text file cannot hold") && refused.contains("display_name"),
        "{refused}"
    );
}

#[test]
fn what_only_episode_8_has_is_in_the_table() {
    let items = ep8(
        &["itemtype", "itemtypeid", "level", "casttime"],
        &[&[1, 1, 5, 0], &[1, 2, 6, 1500]],
    );
    let (format, doc) = ep8_doc("DBItemData.SData", &items, None);
    let list = rows(&doc, "items");
    assert_eq!(int_of(&doc.schema, &list[1], "cast_time").unwrap(), 1500);
    assert!(
        format
            .write(&doc, &items, None, &layouts(), &mut Vec::new())
            .unwrap()
            .0
            == items
    );

    let skills = ep8(
        &["id", "skilllevel", "tacticzonebound"],
        &[&[1, 1, 0], &[1, 2, 1]],
    );
    let (format, doc) = ep8_doc("DBNpcSkillData.SData", &skills, None);
    let levels = tables_of(&doc.schema, &rows(&doc, "npc_skills")[0], "levels").unwrap();
    let bound = |l: usize| int_of(&doc.schema, &levels[l], "tactic_zone_bound").unwrap();
    assert_eq!((bound(0), bound(1)), (0, 1));
    assert!(
        format
            .write(&doc, &skills, None, &layouts(), &mut Vec::new())
            .unwrap()
            .0
            == skills
    );
}

#[test]
fn a_text_file_names_its_table() {
    let of = |name| Ep8Format::of_name(name, CodePage::default()).map(|(f, text)| (f.data, text));
    assert_eq!(of("DBItemText_GER.SData"), Some(("DBItemData", true)));
    assert_eq!(of("NpcQuestTrans_USA.SData"), Some(("NpcQuest", true)));
    assert_eq!(
        of("DBItemSellData (2).SData"),
        Some(("DBItemSellData", false))
    );
    assert_eq!(of("Item.SData"), None);
}

/// A full GuildHouse.SData whose every byte differs from its neighbours, with `tail` after it.
fn guild_file(tail: &[u8]) -> Vec<u8> {
    let mut file: Vec<u8> = (0..plain_tables::GUILD_FULL)
        .map(|k| (k as u8).wrapping_mul(7).wrapping_add(3))
        .collect();
    file.extend_from_slice(tail);
    file
}

#[test]
fn a_guild_house_reads_every_field_at_its_place_and_writes_the_same_bytes() {
    let schema = crate::tables::legacy_layout::schema().unwrap();
    for tail in [&b""[..], b"after"] {
        let file = guild_file(tail);
        let root = plain_tables::guild_to_doc(&file, &schema).unwrap();
        let rows = |list: &str| tables_of(&schema, &root, list).unwrap();
        assert_eq!(
            (
                rows("prices").len(),
                rows("services").len(),
                rows("npcs").len()
            ),
            (1, 36, 24)
        );
        let word = |at: usize, width: usize| read_int(&file, at, width);
        let prices = &rows("prices")[0];
        assert_eq!(int_of(&schema, prices, "unknown").unwrap(), word(0, 4));
        assert_eq!(int_of(&schema, prices, "house_price").unwrap(), word(4, 4));
        assert_eq!(
            int_of(&schema, prices, "service_price").unwrap(),
            word(8, 4)
        );
        // The second service level begins 15 bytes after the first, at 12 + 15.
        let second = &rows("services")[1];
        let fields = [
            ("price_rate", 27, 1),
            ("level", 28, 1),
            ("mix_percent", 29, 1),
            ("mix_decrease", 30, 1),
            ("min_rank", 31, 1),
            ("icon", 32, 2),
            ("text", 34, 2),
            ("upgrade_price", 36, 2),
            ("service_price", 38, 2),
            ("kind", 40, 1),
            ("group", 41, 1),
        ];
        for (name, at, width) in fields {
            assert_eq!(
                int_of(&schema, second, name).unwrap(),
                word(at, width),
                "{name}"
            );
        }
        // The ids follow the 36 levels: 12 + 36 * 15 = 552; the last one ends the 648.
        assert_eq!(
            int_of(&schema, &rows("npcs")[0], "npc").unwrap(),
            word(552, 4)
        );
        assert_eq!(
            int_of(&schema, &rows("npcs")[23], "npc").unwrap(),
            word(644, 4)
        );
        assert_eq!(bytes_of(&schema, &root, "rest").unwrap(), tail);
        assert_eq!(plain_tables::guild_from_doc(&schema, &root).unwrap(), file);
    }
}

#[test]
fn a_changed_guild_house_number_changes_its_bytes_alone() {
    let schema = crate::tables::legacy_layout::schema().unwrap();
    let file = guild_file(b"");
    let mut root = plain_tables::guild_to_doc(&file, &schema).unwrap();
    let services = tables_mut(&schema, &mut root, "services").unwrap();
    set_int(&schema, &mut services[35], "upgrade_price", 0xBEEF).unwrap();
    let written = plain_tables::guild_from_doc(&schema, &root).unwrap();
    // The last level begins at 12 + 35 * 15 = 537; its upgrade price is 9 bytes in.
    let mut want = file;
    want[546..548].copy_from_slice(&0xBEEFu16.to_le_bytes());
    assert_eq!(written, want);
}

/// The table document of a GuildHouse.SData, as the studio opens it.
fn guild_doc(file: &[u8]) -> TableDocument {
    let made = convert(&[(Kind::GuildHouse, file.to_vec())], &[], Some(LAYOUT)).unwrap();
    let name = made.outputs[0].name.clone();
    doc_of(&made, &name)
}

#[test]
fn a_shorter_guild_house_is_kept_whole_and_each_of_its_lists_opens_empty() {
    let schema = crate::tables::legacy_layout::schema().unwrap();
    for short in [&b""[..], b"x", &guild_file(b"")[..647]] {
        let root = plain_tables::guild_to_doc(short, &schema).unwrap();
        assert_eq!(plain_tables::guild_from_doc(&schema, &root).unwrap(), short);
        // As the studio opens it, written and read again: a tab for each list, each one opening with no row.
        let doc = guild_doc(short);
        assert_eq!(
            plain_tables::guild_from_doc(&doc.schema, &doc.root).unwrap(),
            short
        );
        let session = Session::of(doc, CodePage::default());
        let lists: Vec<&str> = session.lists().map(|r| r.field).collect();
        assert_eq!(lists, ["services", "npcs", "prices"]);
        for list in lists {
            let at = [Step::Field(list.to_owned())];
            let view = session.view(&at, 0, usize::MAX, "", None, None).unwrap();
            assert_eq!(view.rows.len(), 0, "{list}");
        }
    }
}

#[test]
fn a_guild_house_list_of_another_length_is_refused_and_its_rows_keep_their_count() {
    let schema = crate::tables::legacy_layout::schema().unwrap();
    let full = guild_file(b"");
    // A row fewer or more in any list would move every field after it.
    for (list, count) in [("prices", 1), ("services", 36), ("npcs", 24)] {
        for more in [false, true] {
            let mut root = plain_tables::guild_to_doc(&full, &schema).unwrap();
            let (at, _) = field(&schema, &root, list).unwrap();
            let Some(Value::Vector(Vector::Tables(rows))) = &mut root.fields[at] else {
                panic!("{list}")
            };
            match more {
                true => rows.push(rows[0].clone()),
                false => drop(rows.pop()),
            }
            let found = if more { count + 1 } else { count - 1 };
            let error = plain_tables::guild_from_doc(&schema, &root).unwrap_err();
            let want = format!("{list} holds {found} values, not {count}");
            assert!(error.to_string().contains(&want), "{error}");
        }
        // In the window no row of it is added, copied or taken out; its numbers change.
        let mut session = Session::of(guild_doc(&full), CodePage::default());
        let at = [Step::Field(list.to_owned())];
        assert!(session.insert_row(&at, None, None).is_err(), "{list}");
        assert!(session.insert_row(&at, None, Some(0)).is_err(), "{list}");
        assert!(session.remove_rows(&at, &[0]).is_err(), "{list}");
        let written = plain_tables::guild_from_doc(&session.doc.schema, &session.doc.root);
        assert_eq!(written.unwrap(), full, "{list}");
    }
}

#[test]
fn a_layout_that_keeps_the_guild_house_as_its_bytes_reads_and_writes_them_whole() {
    let schema =
        crate::tables::legacy_layout::schema_of("table GuildHouseTable { bytes: [ubyte]; }")
            .unwrap();
    for file in [guild_file(b""), guild_file(b"after"), b"short".to_vec()] {
        let root = plain_tables::guild_to_doc(&file, &schema).unwrap();
        assert_eq!(bytes_of(&schema, &root, "bytes").unwrap(), file);
        assert_eq!(plain_tables::guild_from_doc(&schema, &root).unwrap(), file);
    }
}
