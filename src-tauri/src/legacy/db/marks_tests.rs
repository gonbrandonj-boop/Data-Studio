//! The marks of an old client's open table beside the old server's database ([`super::marks`]): what agrees, what
//! differs, what is not compared; read once and kept; gone with the connection; and what they cost at 20,000 items.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::Connection as Db;
use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
use studio_formats::server_link::Link as Paired;
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::fake_db::{Fixture, Table, fixture, fixture_of, one, pick};
use super::marks::{Marks, read, values};
use super::sqlite_tests::lite;
use super::tests::run;
use super::{engine, sync};
use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, view_labelled, with_doc, with_edit};
use crate::legacy::route::tests::{client_of, entry, state};

fn field(name: &str) -> Step {
    Step::Field(name.into())
}

/// `Monster.SData`: the empty monster 0, then "Wolf", "Bear" and "Boar": HP 100 each, AI 1, skill of attack 1 44, quest
/// item 7.
fn monsters() -> Vec<u8> {
    list_of(&["", "Wolf", "Bear", "Boar"])
}

/// An empty name is the empty monster 0.
fn list_of(names: &[&str]) -> Vec<u8> {
    let of: Vec<_> = names.iter().map(|n| (*n, 1, 100)).collect();
    list_with(&of)
}

/// The monsters by name, level and HP.
fn list_with(of: &[(&str, u8, u8)]) -> Vec<u8> {
    let monster = |(name, level, hp): &(&str, u8, u8)| {
        let mut tail = [0u8; TAIL];
        if !name.is_empty() {
            (tail[2], tail[4], tail[5], tail[22], tail[29]) = (*level, 1, *hp, 44, 7);
        }
        MonsterRecord {
            name: name.as_bytes().to_vec(),
            tail,
        }
    };
    let file = MonsterFile {
        monsters: of.iter().map(monster).collect(),
        colours: Vec::new(),
    };
    envelope::seal(&file.write()).unwrap()
}

/// The monsters beside a `Mobs` that has no Boar, and no column for the size or the steps.
fn mobs() -> Fixture {
    beside_mobs(monsters())
}

fn beside_mobs(list: Vec<u8>) -> Fixture {
    let table = Table::new(
        "Mobs",
        &[
            ("RowID", "int"),
            ("MobID", "smallint"),
            ("MobName", "varchar"),
            ("Level", "smallint"),
            ("HP", "int"),
            ("AI", "tinyint"),
            ("AttackType1", "smallint"),
            ("QuestItemID", "int"),
        ],
        &[
            &["1", "1", "Wolf", "1", "100", "1", "300", "7"], // 300 is 44 in one byte
            &["2", "2", "Bear", "1", "250", "1", "301", "8"],
            &["3", "9", "Other", "1", "1", "1", "0", "0"],
        ],
    );
    fixture_of("Monster", "Monster.SData", list, "monsters", vec![table])
}

/// What the grid's cell of `column` says: whether it agrees, and the database's value.
fn cell(f: &Fixture, row: usize, column: &str) -> (Option<bool>, Option<String>) {
    let view = view_labelled(&f.state, f.table, &[field(f.list)], row, 1, "", &[]).unwrap();
    let at = view.columns.iter().position(|c| c.key == column).unwrap();
    let cell = &view.rows[0].cells[at];
    (cell.agrees, cell.server.clone())
}

fn marks(differ: usize, missing: usize) -> Option<Marks> {
    Some(Marks {
        table: "Mobs".into(),
        database: super::tests::windows().database,
        differ,
        missing,
    })
}

#[test]
fn a_monsters_values_agree_or_differ_and_the_rest_is_not_marked() {
    let _one = one();
    let f = mobs();
    assert_eq!(cell(&f, 1, "hp"), (None, None), "not read yet");

    assert_eq!(read(&f.state, f.table, Some(0), 0).unwrap(), marks(3, 1));
    assert_eq!(cell(&f, 1, "hp"), (Some(true), None));
    assert_eq!(cell(&f, 1, "display_name"), (Some(true), None));
    // The file keeps one byte of the number: it agrees, and the database's own is told.
    assert_eq!(cell(&f, 1, "attacktype1"), (Some(true), Some("300".into())));
    assert_eq!(cell(&f, 2, "hp"), (Some(false), Some("250".into())));
    assert_eq!(
        cell(&f, 2, "attacktype1"),
        (Some(false), Some("301".into()))
    );
    assert_eq!(cell(&f, 2, "questitem"), (Some(false), Some("8".into())));
    assert_eq!(cell(&f, 2, "ai"), (Some(true), None));
    assert_eq!(
        cell(&f, 2, "movement_speed"),
        (None, None),
        "no such column there"
    );
    assert_eq!(cell(&f, 3, "hp"), (None, None), "no such row there");
    assert_eq!(cell(&f, 0, "hp"), (None, None), "the blank first row");

    // The Database window counts the same.
    let compared = sync::compared(&f.state, f.table, 0).unwrap();
    assert_eq!((compared.total, compared.only_client_count), (3, 1));

    // A typed value is compared with what was read: nothing is asked of the database.
    let sent = f.db.lock().unwrap().sent.len();
    f.set(2, "hp", "250");
    f.set(1, "ai", "5");
    assert_eq!(cell(&f, 2, "hp"), (Some(true), None));
    assert_eq!(cell(&f, 1, "ai"), (Some(false), Some("1".into())));
    assert_eq!(read(&f.state, f.table, Some(0), 0).unwrap(), marks(3, 1));
    assert_eq!(f.db.lock().unwrap().sent.len(), sent, "only counted again");

    // What the form is told of one row.
    let held = values(&f.state, f.table, &[field(f.list)], Some(2)).unwrap();
    let hp = held[0].iter().find(|h| h.grid == "hp").unwrap();
    assert_eq!((hp.text.as_str(), hp.agrees, hp.part), ("250", true, None));
    assert!(held[0].iter().all(|h| h.grid != "movement_speed"));
    assert_eq!(
        values(&f.state, f.table, &[field(f.list)], Some(3)).unwrap(),
        [vec![]]
    );
}

#[test]
fn the_marks_are_read_again_after_a_save_and_go_with_the_connection() {
    let _one = one();
    let f = mobs();
    read(&f.state, f.table, Some(0), 0).unwrap();
    f.db.lock().unwrap().tables[0].rows[0][4] = Some("99".into());
    assert_eq!(cell(&f, 1, "hp"), (Some(true), None), "as it was read");
    assert_eq!(read(&f.state, f.table, Some(0), 1).unwrap(), marks(4, 1));
    assert_eq!(cell(&f, 1, "hp"), (Some(false), Some("99".into())));

    super::disconnect(&f.state, f.id).unwrap();
    assert_eq!(read(&f.state, f.table, None, 1).unwrap(), None);
    assert_eq!(cell(&f, 1, "hp"), (None, None));
    // A connection that is not open is said, and leaves no marks either.
    let why = read(&f.state, f.table, Some(0), 1).unwrap_err();
    assert_eq!(why.code, "offline");
    assert_eq!(cell(&f, 1, "hp"), (None, None));
}

/// A list without the empty monster 0, as shStudio makes: its first row is monster 1 for the marks, the form and the
/// Database window alike, and no value of another monster is taken or written.
#[test]
fn a_list_without_monster_0_is_beside_its_own_monsters() {
    let _one = one();
    let f = beside_mobs(list_of(&["Wolf", "Bear", "Boar"]));
    assert_eq!(read(&f.state, f.table, Some(0), 0).unwrap(), marks(3, 1));
    assert_eq!(cell(&f, 0, "display_name"), (Some(true), None));
    assert_eq!(cell(&f, 0, "hp"), (Some(true), None));
    assert_eq!(cell(&f, 1, "hp"), (Some(false), Some("250".into())));
    assert_eq!(cell(&f, 2, "hp"), (None, None), "no Boar there");
    let held = values(&f.state, f.table, &[field(f.list)], Some(1)).unwrap();
    let name = held[0].iter().find(|h| h.grid == "display_name").unwrap();
    assert_eq!((name.text.as_str(), name.agrees), ("Bear", true));

    let shown = sync::compared(&f.state, f.table, 0).unwrap();
    assert_eq!((shown.total, shown.only_client_count), (3, 1));
    let hp = shown.differences.iter().find(|d| d.column == "HP").unwrap();
    assert_eq!((hp.key.as_str(), hp.row), ("2", Some(1)));
    let plan = sync::plan(&f.state, f.table, 0, &[pick(&f, "2", "HP")], None).unwrap();
    assert!(plan.script.contains("100"), "{}", plan.script);
    sync::import(&f.state, f.table, 0, &[pick(&f, "2", "HP")]).unwrap();
    assert_eq!(
        (f.cell(0, "hp"), f.cell(1, "hp")),
        ("100".into(), "250".into())
    );

    // The names moved one row down: so does the count, at once.
    for (row, name) in ["None", "Wolf", "Bear"].iter().enumerate() {
        f.set(row, "display_name", name);
    }
    assert_eq!(cell(&f, 1, "display_name"), (Some(true), None));
    assert_eq!(cell(&f, 2, "hp"), (Some(false), Some("250".into())));
}

/// The refusal's words when nothing says which monster a row is.
const UNMATCHED: &str = "numbers could not be matched with the database";

/// A translated list whose first row may be monster 0 or 1: no mark, no value for the form, nothing compared, used or
/// saved; all of it again once the names say which monster a row is.
#[test]
fn monsters_that_cannot_be_matched_are_neither_marked_nor_written() {
    let _one = one();
    let f = beside_mobs(list_of(&["Wilk", "Niedzwiedz", "Dzik"]));
    let nothing = || {
        let why = read(&f.state, f.table, Some(0), 0).unwrap_err().message;
        assert!(why.contains(UNMATCHED), "{why}");
        assert_eq!(
            (cell(&f, 0, "hp"), cell(&f, 1, "hp")),
            ((None, None), (None, None))
        );
        assert!(
            values(&f.state, f.table, &[field(f.list)], Some(1))
                .unwrap()
                .is_empty()
        );
        let picks = [pick(&f, "1", "HP")];
        for why in [
            sync::compared(&f.state, f.table, 0).map(drop),
            sync::import(&f.state, f.table, 0, &picks).map(drop),
            sync::plan(&f.state, f.table, 0, &picks, None).map(drop),
        ] {
            let why = why.unwrap_err().message;
            assert!(why.contains(UNMATCHED), "{why}");
        }
    };
    nothing();
    // One equal name may be chance.
    f.set(0, "display_name", "Wolf");
    nothing();
    f.set(1, "display_name", "Bear");
    assert_eq!(
        cell(&f, 1, "hp"),
        (Some(false), Some("250".into())),
        "at once"
    );
    assert_eq!(read(&f.state, f.table, Some(0), 0).unwrap(), marks(3, 1));
    f.set(1, "display_name", "Niedzwiedz");
    nothing();
    assert!(f.writes().0.is_empty());
}

/// A translated list with its empty monster 0 is counted from 0, whatever its names and values.
#[test]
fn a_translated_list_with_its_monster_0_works_as_before() {
    let _one = one();
    let f = beside_mobs(list_of(&["", "Wilk", "Niedzwiedz", "Dzik"]));
    assert_eq!(read(&f.state, f.table, Some(0), 0).unwrap(), marks(5, 1));
    assert_eq!(cell(&f, 1, "hp"), (Some(true), None));
    assert!(
        sync::compared(&f.state, f.table, 0)
            .unwrap()
            .problems
            .is_empty()
    );
    sync::import(&f.state, f.table, 0, &[pick(&f, "2", "HP")]).unwrap();
    assert_eq!(f.cell(2, "hp"), "250");
}

/// A translated list without monster 0 is matched by level and HP, and the Database window says so.
#[test]
fn a_translated_list_without_monster_0_is_matched_by_its_values() {
    let _one = one();
    let names: Vec<String> = (1..=12).map(|n| format!("Potwor {n}")).collect();
    let of: Vec<_> = (names.iter().zip(1..))
        .map(|(n, i)| (n.as_str(), i, 10 * i))
        .collect();
    let f = beside_mobs(list_with(&of));
    f.db.lock().unwrap().tables[0].rows = (1..=12)
        .map(|i| {
            let row = [i, i, 0, i, 10 * i, 1, 300, 7].map(|n: i32| Some(n.to_string()));
            let mut row = row.to_vec();
            row[2] = Some(format!("Monster {i}"));
            row
        })
        .collect();
    assert_eq!(
        read(&f.state, f.table, Some(0), 0).unwrap(),
        marks(12, 0),
        "the names"
    );
    let shown = sync::compared(&f.state, f.table, 0).unwrap();
    assert!(
        shown.problems[0].contains("starts with monster 1"),
        "{:?}",
        shown.problems
    );
    assert_eq!(
        (shown.differences[0].key.as_str(), shown.differences[0].row),
        ("1", Some(0))
    );
}

/// An empty text of the database is a value, and is brought in; only a NULL is none.
#[test]
fn an_empty_text_is_used_and_a_null_is_not() {
    let _one = one();
    let f = mobs();
    f.db.lock().unwrap().tables[0].rows[1][2] = Some(String::new());
    sync::import(&f.state, f.table, 0, &[pick(&f, "2", "MobName")]).unwrap();
    assert_eq!(f.cell(2, "display_name"), "");
    f.db.lock().unwrap().tables[0].rows[0][2] = None;
    let why = sync::import(&f.state, f.table, 0, &[pick(&f, "1", "MobName")]).unwrap_err();
    assert!(why.message.contains("no value there"), "{}", why.message);
}

/// "Use this value" takes the two values the window showed, or nothing: either side may have changed meanwhile.
#[test]
fn a_value_that_changed_since_it_was_shown_is_not_used() {
    let _one = one();
    let f = mobs();
    let refused = |picked: &[sync::Pick]| {
        for why in [
            sync::import(&f.state, f.table, 0, picked).map(drop),
            sync::plan(&f.state, f.table, 0, picked, None).map(drop),
        ] {
            let why = why.unwrap_err().message;
            assert!(why.contains("changed meanwhile. Compare again"), "{why}");
        }
    };
    let shown = [pick(&f, "2", "HP")];
    f.set(2, "hp", "90");
    refused(&shown);
    let shown = [pick(&f, "2", "HP")];
    f.db.lock().unwrap().tables[0].rows[1][4] = Some("77".into());
    refused(&shown);
    assert_eq!(f.cell(2, "hp"), "90");
    sync::import(&f.state, f.table, 0, &[pick(&f, "2", "HP")]).unwrap();
    assert_eq!(f.cell(2, "hp"), "77");
}

/// A NULL agrees with nothing, and is not offered; -1 is no number one byte was cut from.
#[test]
fn a_null_and_a_number_below_0_do_not_agree_with_a_byte() {
    let _one = one();
    let f = mobs();
    for (hp, attack, client) in [(Some("100"), None, "0"), (None, Some("-1"), "255")] {
        {
            let row = &mut f.db.lock().unwrap().tables[0].rows[0];
            (row[4], row[6]) = (hp.map(Into::into), attack.map(str::to_owned));
        }
        f.set(1, "attacktype1", client);
        read(&f.state, f.table, Some(0), client.len() as u64).unwrap();
        assert_eq!(cell(&f, 1, "attacktype1").0, Some(false), "{attack:?}");
    }
    let shown = sync::compared(&f.state, f.table, 0).unwrap().differences;
    let hp = (shown.iter()).find(|d| d.key == "1" && d.column == "HP");
    let why = hp.unwrap().no_import.as_deref().unwrap();
    assert!(why.contains("no value there"), "{why}");
    assert!(sync::import(&f.state, f.table, 0, &[pick(&f, "1", "HP")]).is_err());
}

/// HP goes both ways through the Database window; a number the file keeps one byte of goes neither way.
#[test]
fn a_monsters_hp_is_used_and_saved_but_a_cut_number_is_not() {
    let _one = one();
    let f = mobs();
    let shown = sync::compared(&f.state, f.table, 0).unwrap().differences;
    let attack = shown.iter().find(|d| d.column == "AttackType1").unwrap();
    assert!(attack.no_import.as_deref().unwrap().contains("low byte"));
    assert!(attack.no_write.as_deref().unwrap().contains("low byte"));
    let plan = |column: &str| sync::plan(&f.state, f.table, 0, &[pick(&f, "2", column)], None);
    assert!(plan("AttackType1").is_err());
    let hp = plan("HP").unwrap();
    assert!(
        hp.statements[0].contains("SET [HP] = @P1"),
        "{:?}",
        hp.statements
    );

    sync::import(&f.state, f.table, 0, &[pick(&f, "2", "HP")]).unwrap();
    assert_eq!(f.cell(2, "hp"), "250");
    assert!(sync::import(&f.state, f.table, 0, &[pick(&f, "2", "AttackType1")]).is_err());
}

/// Every table that pairs: an item's values that agree, its classes as one value, and an edit of one.
#[test]
fn an_items_values_are_marked_too() {
    let _one = one();
    let f = fixture();
    read(&f.state, f.table, Some(0), 0).unwrap();
    assert_eq!(cell(&f, 0, "required_level"), (Some(true), None));
    assert_eq!(
        cell(&f, 1, "required_level"),
        (Some(false), Some("30".into()))
    );
    assert_eq!(cell(&f, 1, "name"), (Some(false), Some("Axe2".into())));
    assert_eq!(cell(&f, 0, "jobs"), (Some(true), None));
    assert_eq!(
        cell(&f, 1, "jobs"),
        (Some(false), Some("1 0 0 0 0 0".into()))
    );
    assert_eq!(cell(&f, 0, "icon"), (None, None), "no such column there");
}

const ITEMS: usize = 20_000;

/// 20,000 items in the client's file, and in a SQLite file with every column that pairs.
fn many(dir: &Path) -> (Vec<u8>, std::path::PathBuf) {
    let item = |i: usize| {
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) =
            ((1 + i / 250) as u8, (1 + i % 250) as u8, 10, 1, 1);
        ItemRecord {
            texts: [format!("Item {i}\0").into_bytes(), Vec::new()],
            fixed,
        }
    };
    let groups = (0..ITEMS / 250)
        .map(|g| (0..250).map(|k| item(g * 250 + k)).collect())
        .collect();
    let file = ItemFile {
        record: EP54_RECORD,
        groups,
    };
    let path = dir.join("many.db");
    let mut db = Db::open(&path).unwrap();
    let mut names: Vec<String> = Vec::new();
    for c in Paired::of_old_client(b"ITEM").unwrap().columns {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&c.server)) {
            names.push(c.server);
        }
    }
    let columns = (names.iter().map(|n| format!(", \"{n}\" INT"))).collect::<String>();
    db.execute_batch(&format!(
        "CREATE TABLE Items (ItemID INTEGER PRIMARY KEY{columns});
         CREATE TABLE Mobs (MobID INT); CREATE TABLE MobItems (MobID INT);
         CREATE TABLE ProductList (ProductCode TEXT);"
    ))
    .unwrap();
    let tx = db.transaction().unwrap();
    for i in 0..ITEMS {
        let id = (1 + i / 250) * 1000 + 1 + i % 250;
        let value = |n: &String| match n.as_str() {
            "ItemName" => format!("'Item {i}'"),
            "Reqlevel" => (if i % 100 == 0 { "11" } else { "10" }).to_owned(),
            _ => "0".to_owned(),
        };
        let row = names.iter().map(value).collect::<Vec<_>>().join(", ");
        tx.execute_batch(&format!("INSERT INTO Items VALUES ({id}, {row})"))
            .unwrap();
    }
    tx.commit().unwrap();
    (envelope::seal(&file.write()).unwrap(), path)
}

/// What the marks cost; run with `--nocapture` for the numbers.
#[test]
fn twenty_thousand_items_are_compared_in_the_background() {
    let _one = one();
    let dir = tempfile::tempdir().unwrap();
    let (bytes, path) = many(dir.path());
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", bytes)])],
    );
    let id = open(&state, &sah).unwrap().id;
    (run(&state, id, lite(&path), None, engine, vec![]).0).unwrap();

    let start = Instant::now();
    let table = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Item\Item.SData"),
    ))
    .unwrap()
    .table_id;
    let opened = start.elapsed();
    // Scrolled through, 100 rows at a time.
    let scroll = || {
        let start = Instant::now();
        let mut agree = 0;
        for at in (0..ITEMS).step_by(100) {
            let view = view_labelled(&state, table, &[field("items")], at, 100, "", &[]).unwrap();
            let cells = view.rows.iter().flat_map(|r| &r.cells);
            agree += cells.filter(|c| c.agrees == Some(true)).count();
        }
        (start.elapsed() / (ITEMS / 100) as u32, agree)
    };
    let (plain, none) = scroll();
    let start = Instant::now();
    let found = read(&state, table, Some(0), 0).unwrap().unwrap();
    let first = start.elapsed();
    let (marked, agree) = scroll();
    let start = Instant::now();
    read(&state, table, Some(0), 0).unwrap();
    let again = start.elapsed();
    // While it counts: how long anything else waits for a table, and an edit made meanwhile is in what it says.
    let edit = [field("items"), Step::Index(1), field("required_level")];
    let (counted, longest) = std::thread::scope(|all| {
        let counting = all.spawn(|| read(&state, table, Some(0), 0).unwrap().unwrap());
        let (began, mut longest, mut edited) = (Instant::now(), Duration::ZERO, false);
        while !counting.is_finished() {
            let start = Instant::now();
            drop(state.tables());
            longest = longest.max(start.elapsed());
            if !edited && began.elapsed() > again / 3 {
                with_edit(&state, table, |doc| Ok(doc.session.set(&edit, "77")?)).unwrap();
                edited = true;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        assert!(edited);
        (counting.join().unwrap(), longest)
    });
    assert_eq!(counted.differ, found.differ + 1, "the edit counts");
    with_edit(&state, table, |doc| Ok(doc.session.undo().map(drop)?)).unwrap();
    println!(
        "{ITEMS} items: opened in {opened:?}; a page of 100 rows {plain:?} without marks, {marked:?} with; read and \
         compared in the background in {first:?}; counted again after an edit in {again:?}; the tables were held for {longest:?} at most"
    );
    let dirty = with_doc(&state, table, |doc| Ok(doc.session.dirty())).unwrap();
    assert!(!dirty);
    assert_eq!(none, 0);
    assert!(agree > ITEMS);
    assert!(found.differ >= ITEMS / 100, "{found:?}");
    assert_eq!(found.missing, 0);
    super::disconnect(&state, id).unwrap();
}
