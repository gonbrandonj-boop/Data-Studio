//! An old server's monsters ([`crate::legacy::monster_ex`]) on the fake database ([`super::fake_db`]): the script,
//! the comparisons with the client's list and the database, and the file made from both. Every file is made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sdata::envelope;
use studio_formats::sdata::monster::{MonsterFile, MonsterRecord};
use studio_formats::sdata::monster_ex::script::Form;
use studio_formats::sdata::monster_ex::{ExRecord, LIST, MonsterExFile};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::fake_db::{Fixture, Table, drops, fixture_of, mobs, one};
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::{open_table, stage, undo, validate, with_doc, with_edit};
use crate::legacy::monster_ex::{
    Compared, Into, Pick, To, With, compared, lowered, make, script, take,
};
use crate::legacy::route::tests::entry;
use crate::state::AppState;

/// A client's `Monster.SData`: the empty monster 0, "Wolf", "Bear" and "Fox", at level 1, 2, 3 with model 11, 12, 13.
fn client_list(wide: bool) -> Vec<u8> {
    let record = |(i, name): (u8, &str)| {
        let mut tail = [0; 31];
        if i > 0 {
            (tail[0], tail[2]) = (10 + i, i);
        }
        MonsterRecord {
            name: [name.as_bytes(), b"\0"].concat(),
            tail,
        }
    };
    let monsters: Vec<_> = (0..).zip(["", "Wolf", "Bear", "Fox"]).map(record).collect();
    let colours = match wide {
        true => (0..4).map(|i| [1, i, 0, 50, 2]).collect(),
        false => Vec::new(),
    };
    envelope::seal(&MonsterFile { monsters, colours }.write()).unwrap()
}

fn monsters_of(tables: Vec<Table>, wide: bool) -> Fixture {
    fixture_of("Monster", "Monster.SData", client_list(wide), LIST, tables)
}

/// The server's file beside it: monsters 1 "Wolf" as the client has it but at level 5, 2 "Bear" the same, 4 only here.
fn server_file(dir: &Path) -> PathBuf {
    let record = |id: u32, name: &str, level: i64, model: i64| {
        let mut m = ExRecord::new(id, name.as_bytes());
        assert!(m.set("level", level) && m.set("image", model) && m.set("hp", 100));
        m
    };
    let mut wolf = record(1, "Wolf", 5, 11);
    assert!(wolf.set("grade1", 5) && wolf.set("rate1", 100));
    let monsters = vec![wolf, record(2, "Bear", 2, 12), record(4, "Owl's", 9, 14)];
    let file = MonsterExFile {
        monsters,
        colours: None,
    };
    let path = dir.join("MonsterEx.SData");
    std::fs::write(&path, file.write()).unwrap();
    path
}

fn set(state: &AppState, id: u64, row: usize, column: &str, value: &str) {
    let path = [
        Step::Field(LIST.into()),
        Step::Index(row),
        Step::Field(column.into()),
    ];
    with_edit(state, id, |doc| Ok(doc.session.set(&path, value)?)).unwrap();
}

fn lines(c: &Compared) -> Vec<(u32, &str, &str, &str)> {
    (c.differences.iter())
        .map(|d| (d.id, &*d.column, &*d.here, &*d.there))
        .collect()
}

/// What the window sends of monster `id`'s value `column`, as it shows it now beside the fake database.
fn pick(f: &Fixture, table: u64, row: usize, id: u32, column: &str) -> Pick {
    let with = With::Database {
        client_id: f.id,
        index: 0,
    };
    let shown = compared(&f.state, table, with).unwrap().differences;
    let found = shown.iter().find(|d| d.id == id && d.column == column);
    Pick {
        row,
        id,
        column: column.into(),
        here: found.map(|d| d.here.clone()).unwrap_or_default(),
        there: found.map(|d| d.there.clone()).unwrap_or_default(),
    }
}

#[test]
fn a_script_holds_what_changed_since_the_file_was_opened_also_after_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let state = crate::legacy::route::tests::state(&dir.path().join("profile"));
    let path = server_file(dir.path());
    let before = dir.path().join("before.SData");
    std::fs::copy(&path, &before).unwrap();
    let id = open_file(&state, &path).unwrap().table_id;
    let nothing = script(&state, id, Form::Changes, None, None).unwrap();
    assert!(nothing.counts.is_empty());
    let to = dir.path().join("monster.sql");
    let refused = script(&state, id, Form::Changes, None, Some(&to)).unwrap_err();
    assert!(refused.message.contains("Nothing changed"), "{refused:?}");

    set(&state, id, 0, "hp", "250");
    set(&state, id, 0, "rate1", "90");
    with_edit(&state, id, |doc| {
        doc.session.remove_rows(&[Step::Field(LIST.into())], &[2])?;
        Ok(())
    })
    .unwrap();
    save_file(&state, id).unwrap();
    let plan = script(&state, id, Form::Changes, None, None).unwrap();
    assert!(!to.exists(), "only looked at");
    assert_eq!(
        (plan.counts.added, plan.counts.changed, plan.counts.places),
        (0, 1, 1)
    );
    assert_eq!(plan.counts.removed, [(4, "Owl's".to_owned())]);
    script(&state, id, Form::Changes, None, Some(&to)).unwrap();
    let text = std::fs::read_to_string(&to).unwrap();
    for part in [
        "UPDATE [Mobs] SET [hp] = 250 WHERE [MobID] = 1",
        "[DropRate] = 90 WHERE [MobID] = 1 AND [ItemOrder] = 1",
        "DELETE FROM [Mobs] WHERE [MobID] = 4",
        "COMMIT TRANSACTION",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("TRUNCATE"));
    // Against the file now on the disk nothing differs, and against the copy the same does.
    let same = script(&state, id, Form::Changes, Some(&path), None).unwrap();
    assert!(same.counts.is_empty());
    let again = script(&state, id, Form::Changes, Some(&before), None).unwrap();
    assert_eq!(again.counts, plan.counts);
    let all = script(&state, id, Form::ShStudio, None, Some(&to)).unwrap();
    assert_eq!((all.counts.added, all.counts.places), (2, 18));
    assert!(
        std::fs::read_to_string(&to)
            .unwrap()
            .contains("TRUNCATE TABLE [Mobs]")
    );
}

#[test]
fn the_clients_list_is_compared_by_number_and_ticked_lines_go_either_way() {
    let _one = one();
    let f = monsters_of(vec![mobs(), drops()], true);
    let path = server_file(f.dir.path());
    let id = open_file(&f.state, &path).unwrap().table_id;
    let with = With::Table { table_id: f.table };
    let c = compared(&f.state, id, with).unwrap();
    let said: Vec<String> = (validate(&f.state, id).unwrap().into_iter())
        .map(|i| i.message)
        .collect();
    assert_eq!(
        said,
        [
            "4 Owl's is not in the client's Monster.SData",
            "3 Fox of the client's Monster.SData is not in this file",
        ]
    );
    // The server's file has no colour: it is not compared.
    assert_eq!(lines(&c), [(1, "level", "5", "1")]);
    assert_eq!(
        (c.both, c.total, c.only_here_count, c.only_there_count),
        (2, 1, 1, 1)
    );
    assert_eq!(c.only_here, [(2, "4 Owl's".to_owned())]);
    assert_eq!(c.only_there, ["3 Fox"]);

    let stale = take(&f.state, id, with, Into::Here, &[pick(&f, id, 0, 1, "hp")]).unwrap_err();
    assert_eq!(stale.code, "conflict");
    let level = [pick(&f, id, 0, 1, "level")];
    take(&f.state, id, with, Into::Here, &level).unwrap();
    assert_eq!(compared(&f.state, id, with).unwrap().total, 0);
    undo(&f.state, id).unwrap();
    assert_eq!(compared(&f.state, id, with).unwrap().total, 1);
    take(&f.state, id, with, Into::There, &level).unwrap();
    assert_eq!(f.cell(1, "level"), "5");
    assert!(!with_doc(&f.state, id, |d| Ok(d.session.dirty())).unwrap());
    undo(&f.state, f.table).unwrap();
    assert!(!f.dirty());
}

#[test]
fn the_database_is_compared_and_only_read() {
    let _one = one();
    let f = monsters_of(vec![mobs(), drops()], false);
    let id = open_file(&f.state, &server_file(f.dir.path()))
        .unwrap()
        .table_id;
    let with = With::Database {
        client_id: f.id,
        index: 0,
    };
    let c = compared(&f.state, id, with).unwrap();
    assert_eq!(
        lines(&c),
        [
            (1, "level", "5", "1"),
            (1, "exp", "0", "5"),
            (1, "ai", "0", "1"),
            (1, "grade2", "0", "6"),
            (1, "rate2", "0", "50"),
            (2, "level", "2", "3"),
            (2, "exp", "0", "9"),
            (2, "ai", "0", "2"),
            (2, "hp", "100", "300"),
            (2, "grade1", "0", "5"),
            (2, "rate1", "0", "10"),
        ]
    );
    assert!(
        c.problems[0].contains("has no column money1"),
        "{:?}",
        c.problems
    );
    let picks = [
        pick(&f, id, 1, 2, "hp"),
        pick(&f, id, 0, 1, "grade2"),
        pick(&f, id, 0, 1, "rate2"),
    ];
    let refused = take(&f.state, id, with, Into::There, &picks).unwrap_err();
    assert!(refused.message.contains("only read"), "{refused:?}");
    take(&f.state, id, with, Into::Here, &picks).unwrap();
    assert_eq!(compared(&f.state, id, with).unwrap().total, 8);
    undo(&f.state, id).unwrap();
    assert!(!with_doc(&f.state, id, |d| Ok(d.session.dirty())).unwrap());
    assert!(f.writes().0.is_empty() && f.writes().1.is_empty());
}

#[test]
fn a_file_is_made_from_the_database_and_the_clients_models() {
    let _one = one();
    let f = monsters_of(vec![mobs(), drops()], true);
    let path = f.dir.path().join("made.SData");
    let made = make(&f.state, f.table, 0, &To::File { path: path.clone() }, None).unwrap();
    assert_eq!((made.monsters, made.exists), (2, false));
    assert!(
        made.notes.iter().any(|n| n.ends_with("left out: 1")),
        "{:?}",
        made.notes
    );
    let file = MonsterExFile::parse(&std::fs::read(&path).unwrap()).unwrap();
    let wolf = &file.monsters[0];
    assert_eq!((wolf.id, &wolf.name[..]), (1, &b"Wolf\0"[..]));
    let held = ["image", "level", "hp", "exp", "ai"].map(|c| wolf.value(c).unwrap());
    assert_eq!(held, [11, 1, 100, 5, 1]);
    assert_eq!(wolf.drops()[..3], [(5, 100), (6, 50), (0, 0)]);
    assert_eq!(file.colours.unwrap()[1], [1, 2, 0, 50, 2]);

    // Into the client, beside its list; asked before a file there is replaced.
    let into = |replace| make(&f.state, f.table, 0, &To::Client { replace }, None).unwrap();
    let first = into(false);
    assert_eq!(
        (first.exists, &*first.file),
        (false, r"Data\Monster\MonsterEx.SData")
    );
    assert_eq!(f.list().changes.len(), 1);
    let second = into(false);
    assert!(second.exists && second.changes.is_none());
    assert_eq!(f.list().changes.len(), 1);
    assert!(!into(true).exists);
    assert!(f.writes().0.is_empty() && f.writes().1.is_empty());
}

#[test]
fn a_clients_own_file_opens_is_checked_and_saved_into_its_change_list() {
    let _one = one();
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(server_file(dir.path())).unwrap();
    let f = fixture_of(
        "Monster",
        "DBMonsterDataEx.SData",
        bytes,
        LIST,
        vec![mobs(), drops()],
    );
    let at = entry(&f.state, f.id, r"Monster\DBMonsterDataEx.SData");
    let info = block_on(open_table(&f.state, f.id, at)).unwrap();
    assert!(info.editable && info.schema_id == "MONX", "{info:?}");
    assert!(validate(&f.state, f.table).unwrap().is_empty());
    f.set(1, "grade3", "77");
    let issues = validate(&f.state, f.table).unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    stage(&f.state, f.table).unwrap();
    assert_eq!(f.list().changes.len(), 1);
}

/// A `smallint` below 0 taken over from the database is 65535 in the file, and goes back as the number it was; a number
/// of 0 or more taken over later goes back as that.
#[test]
fn a_value_below_0_taken_from_the_database_goes_back_as_it_was() {
    let _one = one();
    let mut low = mobs();
    let exp = low.at("Exp");
    low.rows[0][3] = Some("-1".to_owned());
    low.rows[0][exp] = Some("-1".to_owned());
    let f = monsters_of(vec![low, drops()], false);
    let path = server_file(f.dir.path());
    let id = open_file(&f.state, &path).unwrap().table_id;
    let with = With::Database {
        client_id: f.id,
        index: 0,
    };
    let picks = [pick(&f, id, 0, 1, "level"), pick(&f, id, 0, 1, "exp")];
    take(&f.state, id, with, Into::Here, &picks).unwrap();
    let to = f.dir.path().join("monster.sql");
    let written = |form| {
        script(&f.state, id, form, None, Some(&to)).unwrap();
        std::fs::read_to_string(&to).unwrap()
    };
    let sql = written(Form::Changes);
    assert!(
        sql.contains("SET [level] = -1, [exp] = -1 WHERE [MobID] = 1"),
        "{sql}"
    );
    assert!(written(Form::Everything).contains("(1,'Wolf',-1,-1,"));
    // Another number of the same bytes, taken over later, is that number.
    set(&f.state, id, 0, "exp", "5");
    f.db.lock().unwrap().tables[0].rows[0][exp] = Some("65535".to_owned());
    take(&f.state, id, with, Into::Here, &[pick(&f, id, 0, 1, "exp")]).unwrap();
    assert!(written(Form::Everything).contains("(1,'Wolf',-1,65535,"));
    // The same bytes nobody took from a database are not known to be below 0.
    save_file(&f.state, id).unwrap();
    let copy = f.dir.path().join("copy.SData");
    std::fs::copy(&path, &copy).unwrap();
    let typed = open_file(&f.state, &copy).unwrap().table_id;
    set(&f.state, typed, 1, "level", "65535");
    let e = script(&f.state, typed, Form::Changes, None, None).unwrap_err();
    assert!(e.message.contains("monster 2 Bear, level: 65535"), "{e:?}");
}

/// shStudio keeps the client's old list as `DBMonsterData.SData`, a name Episode 8 has for another form.
#[test]
fn an_old_monster_list_named_as_episode_8s_opens_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let state = crate::legacy::route::tests::state(&dir.path().join("profile"));
    let path = dir.path().join("DBMonsterData.SData");
    std::fs::write(&path, client_list(true)).unwrap();
    let info = open_file(&state, &path).unwrap();
    assert!(info.editable && info.schema_id == "MONS", "{info:?}");
    set(&state, info.table_id, 1, "level", "7");
    save_file(&state, info.table_id).unwrap();
    let plain = envelope::open(&std::fs::read(&path).unwrap()).unwrap();
    let file = MonsterFile::parse(&plain).unwrap();
    assert_eq!((file.monsters[1].tail[2], file.colours.len()), (7, 4));
}

/// [`mobs`] with `Money1` and `Money2` as the `int` a changed server has: Wolf has 90000 and 40162, Bear 65535 and
/// -40000; and Bear's rate at place 1 is above four bytes, its grade below 0.
fn rich() -> Vec<Table> {
    let (mut mobs, mut drops) = (mobs(), drops());
    mobs.columns.extend([("Money1", "int"), ("Money2", "int")]);
    for (row, money) in (mobs.rows.iter_mut()).zip([["90000", "40162"], ["65535", "-40000"]]) {
        row.extend(money.map(|v| Some(v.to_owned())));
    }
    let (grade, rate) = (drops.at("Grade"), drops.at("DropRate"));
    let bear = drops.rows.last_mut().unwrap();
    bear[grade] = Some("-1".to_owned());
    bear[rate] = Some("5000000000".to_owned());
    vec![mobs, drops]
}

#[test]
fn numbers_the_file_has_no_room_for_are_all_listed_and_go_in_only_when_agreed() {
    let _one = one();
    let f = monsters_of(rich(), false);
    let path = f.dir.path().join("made.SData");
    let file = To::File { path: path.clone() };
    let asked = make(&f.state, f.table, 0, &file, None).unwrap();
    let listed: Vec<_> = (asked.unfit.iter())
        .map(|u| (u.id, &*u.name, &*u.column, &*u.server, u.file))
        .collect();
    // 40162 and 65535 are two bytes: they go in as they are.
    assert_eq!(
        listed,
        [
            (1, "Wolf", "money1", "90000", 65535),
            (2, "Bear", "money2", "-40000", 0),
            (2, "Bear", "grade1", "-1", 0),
            (2, "Bear", "rate1", "5000000000", 4294967295),
        ]
    );
    assert!(asked.monsters == 0 && !path.exists());

    // What the window sends back is what it got, as JSON.
    let json = serde_json::to_string(&asked.unfit).unwrap();
    let agreed: Vec<crate::legacy::monster_ex::Unfit> = serde_json::from_str(&json).unwrap();
    let stale = make(&f.state, f.table, 0, &file, Some(&agreed[1..])).unwrap_err();
    assert_eq!(stale.code, "conflict");
    assert!(!path.exists());

    let made = make(&f.state, f.table, 0, &file, Some(&agreed)).unwrap();
    assert!(made.monsters == 2 && made.unfit.is_empty());
    let note = "monster 1 Wolf, money1: 90000 (this file holds up to 65535)";
    assert!(
        made.notes.iter().any(|n| n.contains(note)),
        "{:?}",
        made.notes
    );
    let m = MonsterExFile::parse(&std::fs::read(&path).unwrap())
        .unwrap()
        .monsters;
    let money = |m: &ExRecord| ["money1", "money2"].map(|c| m.value(c).unwrap());
    assert_eq!((money(&m[0]), money(&m[1])), ([65535, 40162], [65535, 0]));
    assert_eq!(m[1].drops()[0], (0, u32::MAX));

    // Into the client the question about the file there comes first, and the list is asked for after it.
    let into = |replace, agreed| make(&f.state, f.table, 0, &To::Client { replace }, agreed);
    assert_eq!(into(false, None).unwrap().unfit, agreed);
    assert!(f.list().changes.is_empty());
    assert!(into(false, Some(&agreed)).unwrap().changes.is_some());
    assert!(into(false, Some(&agreed)).unwrap().exists);
    assert_eq!(into(true, None).unwrap().unfit, agreed);
    assert_eq!(into(true, Some(&agreed)).unwrap().monsters, 2);
}

#[test]
fn a_number_without_room_is_compared_not_taken_and_named_before_a_script_of_everything() {
    let _one = one();
    let f = monsters_of(rich(), false);
    let path = f.dir.path().join("made.SData");
    let file = To::File { path: path.clone() };
    let agreed = make(&f.state, f.table, 0, &file, None).unwrap().unfit;
    make(&f.state, f.table, 0, &file, Some(&agreed)).unwrap();
    let id = open_file(&f.state, &path).unwrap().table_id;
    let shown = script(&f.state, id, Form::ShStudio, None, None).unwrap();
    let turned = "monster 1 Wolf, money2: 40162 becomes -25374";
    assert!(shown.notes[0].contains(turned), "{:?}", shown.notes);
    set(&f.state, id, 0, "money2", "5");
    let with = With::Database {
        client_id: f.id,
        index: 0,
    };
    let c = compared(&f.state, id, with).unwrap();
    let no_room: Vec<_> = (c.differences.iter())
        .map(|d| (d.id, &*d.column, &*d.here, &*d.there, d.no_room))
        .collect();
    assert_eq!(
        no_room,
        [
            (1, "money1", "65535", "90000", true),
            (1, "money2", "5", "40162", false),
            (2, "money2", "0", "-40000", true),
            (2, "grade1", "0", "-1", false),
            (2, "rate1", "4294967295", "5000000000", true),
        ]
    );
    for (row, number, column, value) in [
        (0, 1, "money1", "90000 (this file holds up to 65535)"),
        (1, 2, "money2", "-40000 (this file holds down to 0)"),
    ] {
        let picks = [pick(&f, id, row, number, column)];
        let e = take(&f.state, id, with, Into::Here, &picks).unwrap_err();
        assert!(e.message.contains(value), "{e:?}");
        assert!(e.message.ends_with("Nothing was changed"), "{e:?}");
    }
    take(
        &f.state,
        id,
        with,
        Into::Here,
        &[pick(&f, id, 0, 1, "money2")],
    )
    .unwrap();
    assert_eq!(compared(&f.state, id, with).unwrap().total, 4);

    let said = |form, database| lowered(&f.state, id, form, database).unwrap();
    assert!(said(Form::Changes, Some(with)).is_empty());
    for form in [Form::Everything, Form::ShStudio] {
        let notes = said(form, Some(with));
        assert!(notes[0].contains("money1: 90000"), "{notes:?}");
        let alone = said(form, None);
        assert_eq!(alone.len(), 1);
        for part in [
            "monster 1 Wolf, money1: 65535",
            "monster 2 Bear, money1: 65535",
            "rate1: 4294967295",
        ] {
            assert!(alone[0].contains(part), "{part}: {alone:?}");
        }
        assert!(!alone[0].contains("money2"), "{alone:?}");
    }
    // A connection that is gone: said, and the largest numbers are named.
    let gone = With::Database {
        client_id: f.id,
        index: 9,
    };
    assert_eq!(said(Form::Everything, Some(gone)).len(), 2);
    assert!(f.writes().0.is_empty() && f.writes().1.is_empty());
}
