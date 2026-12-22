//! The old server's numbers in a monster's and a skill's record, columns of the built-in layout: every byte of a record
//! is a value of the table, each goes back into exactly its own bytes, and a game's layout gets none of them.

use super::super::ep8_file::Ep8Format;
use super::super::monster;
use super::more_tables::ep8;
use super::*;
use crate::sdata::fields::Slot;
use crate::sdata::monster_ex::{ClientRow, Known, client_rows, first_number};

const OLD: u32 = legacy_layout::LAYOUT;

/// The record bytes: every one differs from the bytes beside it.
fn record<const N: usize>(seed: u8) -> [u8; N] {
    let mut bytes: [u8; N] =
        core::array::from_fn(|k| (k as u8).wrapping_mul(13).wrapping_add(seed));
    // A skill's effect is kept below 1000 (`skill.rs` `TYPE_DETAIL`).
    bytes[24] &= 1;
    bytes
}

fn monsters() -> MonsterFile {
    let one = |k: u8| MonsterRecord {
        name: format!("M{k}\0").into_bytes(),
        tail: record(k * 40 + 1),
    };
    MonsterFile {
        monsters: (0..3).map(one).collect(),
        colours: Vec::new(),
    }
}

fn place(slot: Slot) -> (usize, usize) {
    match slot {
        Slot::Int { at, width } => (at, width),
        Slot::List { .. } => unreachable!("the server's numbers are single"),
    }
}

#[test]
fn an_edited_server_number_changes_its_own_bytes_only() {
    let bytes = monsters().write();
    for &(name, slot) in monster::SERVER_SLOTS {
        let (table, format) = file::open(
            "Monster.SData",
            &bytes,
            OLD,
            &layouts(),
            CodePage::default(),
        )
        .unwrap();
        let mut doc = TableDocument::decode(&table, &layouts()).unwrap();
        let schema = doc.schema.clone();
        set_int(&schema, &mut rows_mut(&mut doc, "monsters")[1], name, 0xA7).unwrap();
        let mut notes = Vec::new();
        let made = format.write(&doc, &bytes, &layouts(), &mut notes).unwrap();
        let mut want = monsters();
        let (at, width) = place(slot);
        want.monsters[1].tail[at..at + width].fill(0);
        want.monsters[1].tail[at] = 0xA7;
        assert!(made == want.write(), "{name}");
        assert!(notes.is_empty(), "{notes:?}");
    }
}

#[test]
fn a_new_row_of_an_old_clients_table_is_not_said_to_lack_its_hp() {
    let bytes = monsters().write();
    let (table, format) = file::open(
        "Monster.SData",
        &bytes,
        OLD,
        &layouts(),
        CodePage::default(),
    )
    .unwrap();
    let mut session = Session::open(&table, &layouts(), CodePage::default()).unwrap();
    session
        .insert_row(&[Step::Field("monsters".into())], None, None)
        .unwrap();
    let mut notes = Vec::new();
    let made = format
        .write(&session.doc, &bytes, &layouts(), &mut notes)
        .unwrap();
    assert_eq!(
        MonsterFile::parse(&made).unwrap().monsters[3].tail[5..9],
        [0; 4]
    );
    assert!(notes.iter().all(|n| !n.contains("HP")), "{notes:?}");
}

#[test]
fn episode_8s_own_columns_are_edited_in_place() {
    let columns = ["id", "level", "hp", "ai", "attacktype1", "questitem", "exp"];
    let rows8: [&[i64]; 2] = [&[0, 1, 70_000, 2, 1300, 12, 5], &[1, 2, 80_000, 3, 7, 0, 6]];
    let data = ep8(&columns, &rows8);
    // The file's own columns are in this store only.
    let store = layouts();
    let (format, _) = Ep8Format::of_name("DBMonsterData.SData", CodePage::default()).unwrap();
    let open = || {
        let table = format.open(&data, None, OLD, &store).unwrap();
        TableDocument::decode(&table, &store).unwrap()
    };
    let mut doc = open();
    let of = |doc: &TableDocument, name| int_of(&doc.schema, &rows(doc, "monsters")[0], name);
    assert_eq!(of(&doc, "hp").unwrap(), 70_000);
    assert_eq!(of(&doc, "questitem").unwrap(), 12);
    // A skill's number over 255 is whole, where Monster.SData keeps its low byte.
    assert_eq!(of(&doc, "attacktype1").unwrap(), 1300);
    let mut notes = Vec::new();
    let same = format.write(&doc, &data, None, &store, &mut notes);
    assert!(same.unwrap().0 == data && notes.is_empty(), "{notes:?}");
    let schema = doc.schema.clone();
    set_int(
        &schema,
        &mut rows_mut(&mut doc, "monsters")[0],
        "hp",
        70_001,
    )
    .unwrap();
    let (made, _) = format.write(&doc, &data, None, &store, &mut notes).unwrap();
    let edited = ep8(&columns, &[&[0, 1, 70_001, 2, 1300, 12, 5], rows8[1]]);
    assert!(made == edited && notes.is_empty(), "{notes:?}");
}

/// The account of the server's numbers in a client's files: the lists that each say something of them (the old
/// record's places, Episode 8's record and its wider cells, the note of what a table without them lacks, the server
/// file's widths and the pairing with a database) say the same of every one. A value added to one list and not to
/// the others fails here.
#[test]
fn every_list_says_the_same_of_each_server_number() {
    use crate::sdata::ep8_tables::{
        MONSTER_UNKEPT, MONSTER_WIDE, SKILL_UNKEPT, monster_fields, skill_fields,
    };
    use crate::sdata::monster_ex::{COLUMNS, COPIES};
    use crate::sdata::{MONS, SKIL, skill};
    use crate::server_link::Link;

    // Episode 8's name of each, in the old record's order.
    let monster = [
        "ai",
        "hp",
        "attacktype1",
        "attacktype2",
        "attacktype3",
        "attackplus3",
        "questitem",
    ];
    let skill_names = [
        "damagetype",
        "damage1",
        "damage2",
        "damage3",
        "timedamagetype",
        "timedamage1",
        "timedamage2",
        "timedamage3",
        "adddamage1",
        "adddamage2",
        "adddamage3",
        "heal1",
        "heal2",
        "heal3",
        "timeheal1",
        "timeheal2",
        "timeheal3",
        "defencetype",
        "defencevalue",
        "limithp",
    ];
    for (slots, fields, unkept, names, id) in [
        (
            monster::SERVER_SLOTS,
            monster_fields(),
            MONSTER_UNKEPT,
            &monster[..],
            MONS,
        ),
        (
            skill::SERVER_SLOTS,
            skill_fields(),
            SKILL_UNKEPT,
            &skill_names[..],
            SKIL,
        ),
    ] {
        // Each is one field of Episode 8's record, the same bytes.
        let in_ep8: Vec<&str> = slots
            .iter()
            .map(|&(name, slot)| {
                let field = fields.iter().find(|f| (f.1, f.2) == place(slot));
                let field = field.unwrap_or_else(|| panic!("{name} is no field of the record"));
                field.0.as_str()
            })
            .collect();
        assert_eq!(in_ep8, names);
        // Those are the columns a table without them is told its new rows have 0 in.
        assert_eq!(in_ep8, unkept);
        // A database's side: each has a column of its own, and a value of one byte may be the low byte of a wider one.
        let link = Link::of_old_client(&id).unwrap();
        for &(name, slot) in slots {
            let column = link.columns.iter().find(|c| c.grid == name);
            let column = column.unwrap_or_else(|| panic!("{name} has no column of the server"));
            assert_eq!(link.low(column), place(slot).1 == 1, "{name}");
        }
    }
    // A monster's in the server's own file (monsterEx.SData): never narrower than the client's, and the client's is
    // said to be the low byte exactly where the server's is wider.
    for &(name, slot) in monster::SERVER_SLOTS {
        let &(server, _, low) = (COPIES.iter().find(|c| c.1 == name)).unwrap();
        let &(_, _, width, _) = COLUMNS.iter().find(|c| c.0 == server).unwrap();
        let ours = place(slot).1;
        assert!(width >= ours, "{name}");
        assert_eq!(
            low,
            width > ours,
            "{name}: {width} bytes there, {ours} here"
        );
    }
    assert_eq!(COPIES.len(), monster::SERVER_SLOTS.len());
    // Episode 8's list holds whole what the record holds in one byte.
    let one_byte = |s: &&(&str, Slot)| place(s.1).1 == 1;
    let narrow: Vec<&str> = (monster::SERVER_SLOTS.iter().filter(one_byte))
        .map(|s| s.0)
        .collect();
    assert_eq!(narrow, MONSTER_WIDE);
}

/// The four real clients: each client's monsters and skills hold HP and damage where these columns read them, and
/// come back byte for byte from the table alone.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_four_clients_hold_hp_and_damage_there() {
    let Some(files) = real_files(br"\monster\monster.sdata") else {
        return;
    };
    for (client, bytes) in files {
        let (table, format) = file::open(
            "Monster.SData",
            &bytes,
            OLD,
            &layouts(),
            CodePage::default(),
        )
        .unwrap();
        let doc = TableDocument::decode(&table, &layouts()).unwrap();
        let list = rows(&doc, "monsters");
        let of = |name: &str| -> Vec<u64> {
            let one = |r| int_of(&doc.schema, r, name).unwrap();
            list.iter().map(one).collect()
        };
        let (hp, level) = (of("hp"), of("level"));
        let named = list
            .iter()
            .filter(|r| !bytes_of(&doc.schema, r, "display_name").unwrap().is_empty())
            .count();
        let mean = |from: u64, to: u64| {
            let some: Vec<u64> = (hp.iter().zip(&level))
                .filter(|(h, l)| (from..to).contains(*l) && **h > 0)
                .map(|(h, _)| *h)
                .collect();
            some.iter().sum::<u64>() / some.len().max(1) as u64
        };
        println!(
            "{client}: {} monsters, {named} named, {} with HP, mean HP of level 1-9 {}, 30-39 {}, 50-59 {}; AI {:?}; attack 1 set {}; quest item set {}",
            list.len(),
            hp.iter().filter(|h| **h > 0).count(),
            mean(1, 10),
            mean(30, 40),
            mean(50, 60),
            of("ai")
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            of("attacktype1").iter().filter(|v| **v > 0).count(),
            of("questitem").iter().filter(|v| **v > 0).count(),
        );
        assert!(mean(1, 10) < mean(30, 40), "{client}: HP grows with level");
        let same = format.write(&doc, &bytes, &layouts(), &mut Vec::new());
        assert!(same.unwrap() == bytes, "{client}");
    }
}

/// The same cases as legacyDbMarks.test.ts's.
#[test]
fn one_rule_says_whether_a_value_agrees() {
    for (low, client, database, same) in [
        (false, "100", "100", true),
        (false, "44", "300", false),
        (false, "0", "", false),
        (false, "", "", true),
        (true, "44", "300", true),
        (true, "44", "44", true),
        (true, "45", "300", false),
        (true, "0", "256", true),
        (true, "0", "", false),
        (true, "255", "-1", false),
        (true, "0", "x", false),
        (true, "255", "4294967295", true),
        (true, "0", "4294967296", false),
    ] {
        let said = crate::server_link::agrees(low, client, database);
        assert_eq!(said, same, "{low} {client} {database}");
    }
}

/// The form compares the text a cell shows, the grid the value the pairing reads: in the four real clients both are the
/// same text for every monster and item, so the two never say otherwise.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_cells_text_is_the_value_the_pairing_compares() {
    for (path, list, name) in [
        (&br"\monster\monster.sdata"[..], "monsters", "Monster.SData"),
        (&br"\item\item.sdata"[..], "items", "Item.SData"),
    ] {
        for (client, bytes) in real_files(path).into_iter().flatten() {
            let page = CodePage::default();
            let (table, _) = file::open(name, &bytes, OLD, &layouts(), page).unwrap();
            let session = Session::open(&table, &layouts(), page).unwrap();
            let link = crate::server_link::Link::of_old_client(&session.doc.schema_id);
            let link = link.unwrap();
            let at = [Step::Field(list.into())];
            let view = session.view(&at, 0, usize::MAX, "", None, None).unwrap();
            let single = |k: usize| {
                let grid = link.columns[k].grid;
                link.columns.iter().filter(|c| c.grid == grid).count() == 1
            };
            let pairs: Vec<(usize, usize)> = (0..link.columns.len())
                .filter(|&k| single(k) && link.columns[k].grid != "fixed_record")
                .filter_map(|k| {
                    let grid = link.columns[k].grid;
                    Some((k, view.columns.iter().position(|c| c.key == grid)?))
                })
                .collect();
            let mut compared = 0;
            let client_rows = link.client(&session.doc, page).unwrap();
            for key in client_rows.keys() {
                let (place, values) = client_rows.get(key).unwrap();
                let cells = &view.rows[place.unwrap()].cells;
                for &(k, c) in &pairs {
                    let text = match cells[c].text.as_str() {
                        "true" => "1",
                        "false" => "0",
                        other => (other.strip_prefix("true ("))
                            .and_then(|t| t.strip_suffix(')'))
                            .unwrap_or(other),
                    };
                    assert_eq!(text, values[k], "{client} {key} {}", link.columns[k].grid);
                    compared += 1;
                }
            }
            println!(
                "{client} {name}: {compared} values of {} columns",
                pairs.len()
            );
            assert!(compared > 0);
        }
    }
}

fn known(name: &[u8], at: usize, told: [i64; 4]) -> Known<'_> {
    Known {
        id: at as u32,
        name,
        told: told.map(Some),
    }
}

/// Monsters by name, level and HP, as a client lists them.
fn listed(of: &[(&str, i64, i64)]) -> Vec<ClientRow> {
    let row = |(name, level, hp): &(&str, i64, i64)| ClientRow {
        name: (*name).to_owned(),
        values: Vec::new(),
        told: [*level, *hp, 0, 0].map(Some),
    };
    of.iter().map(row).collect()
}

#[test]
fn a_list_is_matched_only_where_it_is_proven() {
    let there = [
        known(b"Wolf", 1, [1, 10, 0, 0]),
        known(b"Bear", 2, [2, 20, 0, 0]),
    ];
    let first = |of: &[(&str, i64, i64)]| first_number(&there, &listed(of));
    assert_eq!(
        first(&[("", 0, 0), ("Wolf", 1, 10), ("Bear", 2, 20)]),
        Some(0)
    );
    assert_eq!(
        first(&[("", 0, 0), ("Wilk", 1, 10), ("Miś", 2, 20)]),
        Some(0),
        "translated"
    );
    assert_eq!(
        first(&[("", 0, 0), ("Bear", 1, 10)]),
        Some(0),
        "one name by chance"
    );
    assert_eq!(
        first(&[("None", 1, 1), ("Wolf", 9, 9), ("Bear", 9, 9)]),
        Some(0)
    );
    assert_eq!(first(&[("Wolf", 9, 9), ("Bear", 9, 9)]), Some(1));
    assert_eq!(
        first(&[("Wolf", 1, 10), ("Miś", 2, 20)]),
        None,
        "one equal name"
    );
    assert_eq!(first(&[("Wilk", 1, 10), ("Miś", 2, 20)]), None);
    assert_eq!(first(&[]), None);
    assert_eq!(first_number(&[], &listed(&[("Wolf", 1, 10)])), None);

    // Twelve monsters no name of which is the same: the values alone, and names that say otherwise.
    let there: Vec<_> = (1..=12)
        .map(|i| known(b"M", i, [i as i64, 10 * i as i64, 0, 0]))
        .collect();
    let list: Vec<_> = (1..=12).map(|i| ("P", i, 10 * i)).collect();
    assert_eq!(first_number(&there, &listed(&list)), Some(1));
    let shifted = [&[("P", 5, 5)], &list[..]].concat();
    assert_eq!(first_number(&there, &listed(&shifted)), Some(0));
    let mut crossed = listed(&list);
    (crossed[3].name, crossed[7].name) = ("A".into(), "B".into());
    let mut there = there;
    (there[2].name, there[6].name) = (b"A", b"B");
    assert_eq!(
        first_number(&there, &crossed),
        None,
        "names and values disagree"
    );
}

/// The four real clients beside every one's own numbers, as the server has them: each is counted from 0 as it is and
/// with every name translated, from 1 without its monster 0, also translated, and never from the wrong one.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_lists_are_matched_with_their_own_monsters() {
    let lists: Vec<_> = (real_files(br"\monster\monster.sdata").into_iter().flatten())
        .map(|(client, bytes)| {
            let page = CodePage::default();
            let (table, _) = file::open("Monster.SData", &bytes, OLD, &layouts(), page).unwrap();
            let session = Session::open(&table, &layouts(), page).unwrap();
            (client, client_rows(&session.doc).unwrap())
        })
        .collect();
    let copy = |rows: &[ClientRow], translated: bool| -> Vec<ClientRow> {
        let row = |r: &ClientRow| ClientRow {
            name: match translated && !r.name.is_empty() {
                true => format!("{} (tr)", r.name),
                false => r.name.clone(),
            },
            values: Vec::new(),
            told: r.told,
        };
        rows.iter().map(row).collect()
    };
    for (server, rows) in &lists {
        let there: Vec<Known> = (rows.iter().enumerate().skip(1))
            .map(|(at, r)| Known {
                id: at as u32,
                name: r.name.as_bytes(),
                told: r.told,
            })
            .collect();
        for (client, rows) in &lists {
            for translated in [false, true] {
                let list = copy(rows, translated);
                let found = [
                    first_number(&there, &list),
                    first_number(&there, &list[1..]),
                ];
                println!("{client} beside {server}, translated {translated}: {found:?}");
                assert_eq!(found[0], Some(0), "{client} beside {server}");
                assert_ne!(found[1], Some(0), "{client} beside {server}");
                if client == server || !translated {
                    assert_eq!(found[1], Some(1), "{client} beside {server}");
                }
            }
        }
    }
}
