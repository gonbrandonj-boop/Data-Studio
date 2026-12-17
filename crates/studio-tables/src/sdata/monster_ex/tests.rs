use super::script::Negatives;
use super::*;
use crate::sdata::monster::{MonsterFile, MonsterRecord, TAIL};
use crate::sdata::{Kind, episode, file};
use crate::tables::legacy_layout::{LAYOUT, store as layouts};
use crate::tables::{Session, Step};

/// A monster whose every column has another value.
fn record(id: u32, name: &str) -> ExRecord {
    let mut body: [u8; BODY] =
        std::array::from_fn(|i| (i as u8).wrapping_mul(7).wrapping_add(id as u8));
    body[PLACES_AT..PLACES_AT + 4].copy_from_slice(&9u32.to_le_bytes());
    ExRecord {
        id,
        name: [name.as_bytes(), &[0]].concat(),
        body,
    }
}

pub(crate) fn sample_file(wide: bool) -> MonsterExFile {
    let monsters = vec![
        record(1, "Test Wolf"),
        record(2, "Test 'Boss'"),
        record(7, ""),
    ];
    MonsterExFile {
        colours: wide.then(|| vec![NEW_COLOUR, [2, 44, 1, 60, 9], NEW_COLOUR]),
        monsters,
    }
}

fn opened(name: &str, bytes: &[u8]) -> (Session, file::SDataFormat) {
    let (store, page) = (layouts().unwrap(), CodePage::default());
    let (table, format) = file::open(name, bytes, LAYOUT, &store, page).unwrap();
    (Session::open(&table, &store, page).unwrap(), format)
}

fn saved(session: &Session, format: file::SDataFormat, was: &[u8]) -> Vec<u8> {
    let store = layouts().unwrap();
    let bytes = session.save_bytes(&store).unwrap();
    let doc = TableDocument::decode(&bytes, &store).unwrap();
    format.write(&doc, was, &store, &mut Vec::new()).unwrap()
}

fn cell(row: usize, column: &str) -> Vec<Step> {
    vec![
        Step::Field(LIST.into()),
        Step::Index(row),
        Step::Field(column.into()),
    ]
}

#[test]
fn both_forms_open_as_a_table_and_save_unchanged_byte_for_byte() {
    for wide in [false, true] {
        let bytes = sample_file(wide).write();
        assert_eq!(MonsterExFile::parse(&bytes).unwrap(), sample_file(wide));
        // By its name, as shStudio names it, and by what it holds under any other.
        for name in [
            "monsterEx.SData",
            "DBMonsterDataEx.sdata",
            "Monster - copy.SData",
            "x.sdata",
        ] {
            let (session, format) = opened(name, &bytes);
            assert_eq!(format.kind, Kind::MonsterEx, "{name}");
            assert!(!format.sealed);
            assert_eq!(saved(&session, format, &bytes), bytes, "{name} {wide}");
        }
    }
}

#[test]
fn the_columns_cover_the_body_once_and_a_negative_number_reads_as_one() {
    let mut held = [0u8; BODY];
    for (_, at, width) in numbers() {
        held[at..at + width].iter_mut().for_each(|b| *b += 1);
    }
    held[PLACES_AT..PLACES_AT + 4]
        .iter_mut()
        .for_each(|b| *b += 1);
    assert_eq!(held, [1; BODY]);
    let mut m = record(1, "x");
    m.body[6..8].copy_from_slice(&40162u16.to_le_bytes());
    m.body[15..19].copy_from_slice(&(-5i32).to_le_bytes());
    m.body[4..6].copy_from_slice(&40000u16.to_le_bytes());
    assert_eq!(
        ["exp", "hp", "level"].map(|c| m.value(c)),
        [Some(40162), Some(-5), Some(40000)]
    );
    assert_eq!(m.value("nothing"), None);
}

#[test]
fn an_edit_changes_only_its_bytes_and_rows_are_added_copied_and_removed() {
    let was = sample_file(true);
    let bytes = was.write();
    let (mut session, format) = opened("monsterEx.SData", &bytes);
    session.set(&cell(1, "grade9"), "206").unwrap();
    session.set(&cell(1, "rate9"), "70000").unwrap();
    session.set(&cell(0, "exp"), "40162").unwrap();
    assert!(session.set(&cell(0, "exp"), "-5").is_err());
    session.set(&cell(0, "mobname"), "Wolf").unwrap();
    let mut want = was.clone();
    want.monsters[1].body[162..164].copy_from_slice(&206u16.to_le_bytes());
    want.monsters[1].body[164..168].copy_from_slice(&70000u32.to_le_bytes());
    want.monsters[0].body[6..8].copy_from_slice(&40162u16.to_le_bytes());
    want.monsters[0].name = b"Wolf\0".to_vec();
    assert_eq!(saved(&session, format, &bytes), want.write());
    assert_eq!(want.monsters[1].drops()[8], (206, 70000));

    let list = vec![Step::Field(LIST.into())];
    session.insert_row(&list, None, Some(1)).unwrap();
    session.insert_row(&list, None, None).unwrap();
    session.remove_rows(&list, &[0]).unwrap();
    let now = MonsterExFile::parse(&saved(&session, format, &bytes)).unwrap();
    assert_eq!(now.monsters.len(), 4);
    let copy = now
        .monsters
        .iter()
        .find(|m| m.body == want.monsters[1].body && m.id != 2);
    assert!(
        copy.is_some(),
        "the copy has the same values and a number of its own"
    );
    let ids: std::collections::HashSet<u32> = now.monsters.iter().map(|m| m.id).collect();
    assert_eq!(ids.len(), 4, "every row has a number of its own");
    while session.can_undo() {
        session.undo().unwrap();
    }
    assert_eq!(saved(&session, format, &bytes), bytes);
}

#[test]
fn an_odd_or_cut_file_is_refused_with_the_record_and_the_reason() {
    let bytes = sample_file(true).write();
    let why = |bytes: &[u8]| MonsterExFile::parse(bytes).unwrap_err().to_string();
    assert!(
        why(&bytes[..bytes.len() - 1]).contains("cut short"),
        "{}",
        why(&bytes[..bytes.len() - 1])
    );
    assert!(why(&[&bytes[..], &[0]].concat()).contains("1 bytes follow"));
    assert!(why(&[0xFF; 8]).contains("too short"));
    assert!(why(b"ab").contains("monsterEx.SData"));
    let mut places = bytes.clone();
    let at = 4 + 8 + 10 + PLACES_AT;
    places[at] = 8;
    assert!(why(&places).contains("8 drop places"), "{}", why(&places));
    // Its name says what it should be, so the reason is this table's.
    let store = layouts().unwrap();
    let e = file::open(
        "monsterEx.SData",
        &places,
        LAYOUT,
        &store,
        CodePage::default(),
    )
    .unwrap_err();
    assert!(e.to_string().contains("drop places"), "{e}");
}

#[test]
fn a_client_monster_list_is_not_taken_for_it() {
    let monsters = (0..4).map(|i| MonsterRecord {
        name: format!("m{i}\0").into_bytes(),
        tail: [i; TAIL],
    });
    for colours in [vec![], vec![NEW_COLOUR; 4]] {
        let client = MonsterFile {
            monsters: monsters.clone().collect(),
            colours,
        }
        .write();
        assert!(!MonsterExFile::is(&client));
        assert_eq!(file::kind_of("Monster.SData", &client), Some(Kind::Monster));
    }
    assert!(
        !MonsterExFile::is(&0u32.to_le_bytes()),
        "an empty list says nothing"
    );
    for (name, want) in [
        ("monsterEx.SData", true),
        ("MonsterEx - ep5.sdata", true),
        ("DBMonsterDataEx.sdata", true),
        ("Monster - mineEx.sdata", true),
        ("Monster.SData", false),
        ("DBMonsterData.SData", false),
        ("ItemEx.SData", false),
        ("MonsterIndex.SData", false),
        ("DBMonsterIndex.SData", false),
    ] {
        assert_eq!(is_named(name), want, "{name}");
    }
}

#[test]
fn a_change_of_form_lists_the_colours_a_shorter_record_cannot_hold() {
    let source = |wide| [("monsterEx.SData".to_owned(), sample_file(wide).write())];
    let made = episode::change(Kind::MonsterEx, &source(true), "ex", None, &[]).unwrap();
    assert_eq!(made.outputs[0].bytes, sample_file(false).write());
    assert_eq!(
        (made.lost.len(), &made.lost[0].rows[..]),
        (1, &["2".to_owned()][..])
    );
    let made = episode::change(Kind::MonsterEx, &source(false), "ex-colour", None, &[]).unwrap();
    let wide = MonsterExFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(wide.colours, Some(vec![NEW_COLOUR; 3]));
    assert!(made.lost.is_empty() && made.filled.len() == 1);
    let same = episode::change(Kind::MonsterEx, &source(true), "ex-colour", None, &[]).unwrap();
    assert!(same.same && same.outputs[0].bytes == source(true)[0].1);
}

fn text(form: script::Form, was: &MonsterExFile, now: &MonsterExFile) -> (String, script::Counts) {
    let (bytes, counts) = script::write(form, was, now, &Negatives::new(), "Test").unwrap();
    (String::from_utf8(bytes).unwrap(), counts)
}

#[test]
fn the_script_as_shstudio_writes_it_has_its_lines_and_nothing_else() {
    let mut file = sample_file(false);
    file.monsters.truncate(2);
    let (sql, _) = text(script::Form::ShStudio, &file, &file);
    let lines: Vec<&str> = sql.split("\r\n").collect();
    let head = [
        "USE [PS_GameDefs]",
        "GO",
        "TRUNCATE TABLE [Mobs]",
        "TRUNCATE TABLE [MobItems]",
        "GO",
    ];
    assert_eq!(lines[..5], head);
    assert!(lines[5].starts_with("INSERT INTO [Mobs] values (1,'Test Wolf',"));
    assert!(lines[6].starts_with("INSERT INTO [Mobs] values (2,'Test ''Boss''',"));
    let (grade, rate) = file.monsters[0].drops()[0];
    assert_eq!(lines[7], "");
    assert_eq!(
        lines[8],
        format!("INSERT INTO [MobItems] values (1, 1, {grade}, {rate})")
    );
    assert_eq!(
        (lines.len(), lines[lines.len() - 1]),
        (5 + 2 + 1 + 18 + 1, "")
    );
    // 69 values: the number, the name and the 67 of COLUMNS.
    assert_eq!(lines[5].matches(',').count(), 68);
}

/// shStudio reads these six from the database without a sign and writes them with one.
#[test]
fn six_two_byte_values_go_up_to_65535_and_only_shstudios_script_has_them_below_0() {
    let was = MonsterExFile {
        monsters: vec![ExRecord::new(1, b"Wolf")],
        colours: None,
    };
    for column in ["exp", "money1", "money2", "sp", "mp", "attack3"] {
        assert_eq!(range(column), Some(0..=65_535), "{column}");
        let mut now = was.clone();
        assert!(now.monsters[0].set(column, 40_162));
        assert_eq!(now.monsters[0].value(column), Some(40_162));
        // The server's column may be an `int`: not refused.
        assert!(script::too_large(&now, &Negatives::new()).is_empty());
        let (sql, _) = text(script::Form::Changes, &was, &now);
        assert!(
            sql.contains(&format!("SET [{column}] = 40162 WHERE")),
            "{sql}"
        );
        let (sql, _) = text(script::Form::Everything, &was, &now);
        assert!(sql.contains(",40162,") && !sql.contains("-25374"), "{sql}");
        let (sql, _) = text(script::Form::ShStudio, &was, &now);
        assert!(sql.contains(",-25374,") && !sql.contains("40162"), "{sql}");
        // Taken from the database below 0: it goes back so.
        let held = Negatives::from([((1, column.to_owned()), -25_374)]);
        for form in [script::Form::Changes, script::Form::Everything] {
            let (sql, _) = script::write(form, &was, &now, &held, "Test").unwrap();
            let sql = String::from_utf8(sql).unwrap();
            assert!(sql.contains("-25374") && !sql.contains("40162"), "{sql}");
        }
    }
    assert_eq!(range("hp"), Some(i64::from(i32::MIN)..=i64::from(i32::MAX)));
}

#[test]
fn the_whole_script_is_one_transaction_that_stops_every_later_batch() {
    let mut file = sample_file(false);
    file.monsters = (1..=300).map(|id| record(id, "m")).collect();
    let (sql, counts) = text(script::Form::Everything, &file, &file);
    assert_eq!((counts.added, counts.places), (300, 2700));
    assert!(sql.contains("EMPTIES Mobs and MobItems"));
    let begin = sql
        .find("SET ANSI_WARNINGS ON\r\nSET XACT_ABORT ON\r\nBEGIN TRANSACTION\r\nGO\r\n")
        .unwrap();
    assert!(begin < sql.find("TRUNCATE").unwrap());
    let after: Vec<&str> = sql[begin..].split("\r\nGO\r\n").skip(1).collect();
    // 3,001 statements in 4 batches: each says at its end that it ran, and without that everything is taken back.
    assert_eq!(after.len(), 1 + 4 * 3 + 4);
    let guard = "IF @@TRANCOUNT = 0 SET NOEXEC ON";
    assert_eq!(after[0], guard);
    for n in 1..=4 {
        let [batch, test, then] = [0, 1, 2].map(|k| after[n * 3 - 2 + k]);
        assert!(batch.ends_with(&format!("\r\nUPDATE #StudioRan SET [batch] = {n}")));
        let ran = format!("NOT EXISTS (SELECT 1 FROM #StudioRan WHERE [batch] = {n})");
        assert_eq!(
            test,
            format!("IF @@TRANCOUNT > 0 AND {ran} ROLLBACK TRANSACTION")
        );
        assert_eq!(then, guard);
    }
    assert!(after[13].starts_with("COMMIT TRANSACTION\r\nUPDATE #StudioRan SET [batch] = 5\r\n"));
    assert_eq!(after[14], "SET NOEXEC OFF");
    assert!(after[15].contains("[batch] = 5) RAISERROR('NOTHING WAS CHANGED"));
}

/// A `USE` that fails leaves the window in another database: nothing runs there.
#[test]
fn no_table_is_touched_unless_the_database_is_the_named_one() {
    let file = sample_file(false);
    let mut now = file.clone();
    assert!(now.monsters[0].set("hp", 5));
    for form in [script::Form::Everything, script::Form::Changes] {
        let (sql, _) = text(form, &file, &now);
        let batches: Vec<&str> = sql.split("\r\nGO\r\n").collect();
        assert_eq!(batches[1], "USE [PS_GameDefs]");
        let look = "IF DB_ID() <> ISNULL(DB_ID(N'PS_GameDefs'), -1) SET NOEXEC ON";
        assert_eq!(batches[2], look);
        assert!(!batches[0].contains("[Mob"), "{}", batches[0]);
    }
}

#[test]
fn a_script_of_changes_holds_only_what_differs_by_key() {
    let was = sample_file(true);
    let (none, counts) = text(script::Form::Changes, &was, &was);
    assert!(counts.is_empty() && !none.contains("[MobID]"));

    let mut now = was.clone();
    now.monsters[0].body[4..6].copy_from_slice(&12u16.to_le_bytes());
    now.monsters[0].name = b"O'Wolf\0".to_vec();
    now.monsters[0].body[114 + 6..114 + 12].copy_from_slice(&[5, 0, 100, 0, 0, 0]);
    // The model number is the client's: no statement.
    now.monsters[1].body[0] ^= 1;
    now.monsters[2] = ExRecord::new(9, b"New");
    let (sql, counts) = text(script::Form::Changes, &was, &now);
    assert_eq!((counts.added, counts.changed, counts.places), (1, 1, 1));
    assert_eq!(counts.removed, [(7, String::new())]);
    for line in [
        "UPDATE [Mobs] SET [MobName] = 'O''Wolf', [level] = 12 WHERE [MobID] = 1\r\n",
        "SET [Grade] = 5, [DropRate] = 100 WHERE [MobID] = 1 AND [ItemOrder] = 2\r\n",
        "DELETE FROM [MobItems] WHERE [MobID] = 7\r\nDELETE FROM [Mobs] WHERE [MobID] = 7\r\n",
        "IF NOT EXISTS (SELECT 1 FROM [Mobs] WHERE [MobID] = 9)",
        "-- 1 monster added (9 drop places each), 1 changed, 1 removed with their drops; 1 drop place changed.",
    ] {
        assert!(sql.contains(line), "{line}\n{sql}");
    }
    assert!(!sql.contains("[MobID] = 2") && !sql.contains("TRUNCATE"));

    now.monsters[2] = record(1, "Twice");
    let refused = |form| script::write(form, &was, &now, &Negatives::new(), "Test").unwrap_err();
    let e = refused(script::Form::Changes);
    assert!(
        e.to_string().contains("monster 1 is twice in this table"),
        "{e}"
    );
    now.monsters[2] = record(9, "a\r\nGO\r\nb");
    let e = script::write(
        script::Form::Everything,
        &was,
        &now,
        &Negatives::new(),
        "Test",
    )
    .unwrap_err();
    assert!(e.to_string().contains("line break"), "{e}");
}

/// The server may lack a monster, or have one already: the last line counts them, across every `GO`.
#[test]
fn the_last_line_of_a_script_of_changes_says_what_was_left_as_it_is() {
    let was = sample_file(false);
    let mut now = was.clone();
    assert!(now.monsters[0].set("hp", 5) && now.monsters[1].set("rate4", 7));
    now.monsters.push(ExRecord::new(9, b"New"));
    let (sql, _) = text(script::Form::Changes, &was, &now);
    let made = sql.find("CREATE TABLE #StudioLeft").unwrap();
    assert!(made < sql.find("BEGIN TRANSACTION").unwrap());
    for (id, why) in [
        (1, "is not in the database: it was not changed"),
        (
            2,
            "is not in the database: its drop place 4 was not changed",
        ),
        (9, "is in the database already: it was not added"),
    ] {
        let line =
            format!("PRINT 'Monster {id} {why}'\r\nINSERT INTO #StudioLeft VALUES ({id})\r\nEND");
        assert!(sql.contains(&line), "{line}\n{sql}");
    }
    // A drop place of a monster the server lacks is not added either.
    let place = "IF NOT EXISTS (SELECT 1 FROM [Mobs] WHERE [MobID] = 2)\r\nBEGIN\r\nPRINT";
    assert!(sql.contains(place), "{sql}");
    let end = &sql[sql.find("COMMIT TRANSACTION").unwrap()..];
    assert!(end.contains("SELECT @left = COUNT(DISTINCT [id]) FROM #StudioLeft"));
    assert!(end.contains("IF @left = 0 PRINT 'Done: every change was made.'\r\nELSE PRINT"));
    let (all, _) = text(script::Form::Everything, &was, &now);
    assert!(!all.contains("#StudioLeft") && all.contains("Done: every change was made."));
}

#[test]
fn a_value_the_servers_column_cannot_hold_is_refused_before_there_is_a_script() {
    let mut was = sample_file(false);
    was.monsters = vec![ExRecord::new(1, b"Wolf"), ExRecord::new(2, b"Bear")];
    assert!(was.monsters[1].set("level", 50_000));
    let mut now = was.clone();
    let write = |now: &MonsterExFile, held: &Negatives| {
        script::write(script::Form::Changes, &was, now, held, "Test")
            .map(|(sql, _)| String::from_utf8(sql).unwrap())
            .map_err(|e| e.to_string())
    };
    // Monster 2's level is the server's own already: it is in no statement.
    assert!(now.monsters[1].set("hp", 9) && now.monsters[1].set("questitemid", 40_000));
    assert!(write(&now, &Negatives::new()).is_ok());
    assert!(now.monsters[0].set("level", 40_000) && now.monsters[0].set("grade3", 65_535));
    now.monsters.push(ExRecord::new(40_001, b"Far"));
    let e = write(&now, &Negatives::new()).unwrap_err();
    for part in [
        "monster 1 Wolf, level: 40000",
        "monster 1 Wolf, grade3: 65535",
        "monster 40001 Far, mobid: 40001",
    ] {
        assert!(e.contains(part), "{part}: {e}");
    }
    now.monsters.pop();
    // Taken from the database as -1 and still that value: it goes back as -1. Another value typed over it does not.
    let key = |column: &str| (1, column.to_owned());
    let mut held = Negatives::from([(key("grade3"), -1), (key("level"), -2)]);
    let e = write(&now, &held).unwrap_err();
    assert!(e.contains("level: 40000") && !e.contains("grade3"), "{e}");
    held.insert(key("level"), 40_000 - 65_536);
    let sql = write(&now, &held).unwrap();
    assert!(sql.contains("[level] = -25536 WHERE [MobID] = 1"), "{sql}");
    assert!(sql.contains("SET [Grade] = -1, [DropRate] = 0"), "{sql}");
    let all = script::too_large(&now, &Negatives::new());
    assert_eq!(all.len(), 3, "{all:?}");
}

#[test]
fn the_checks_name_the_cell_and_block_nothing() {
    let mut file = sample_file(false);
    for m in &mut file.monsters {
        m.body[..PLACES_AT].fill(0);
        m.body[PLACES_AT + 4..].fill(0);
    }
    let (mut session, format) = opened("monsterEx.SData", &file.write());
    assert!(session.validate().is_empty());
    let name = "n".repeat(41);
    for (row, column, value) in [
        (0, "mobname", name.as_str()),
        (0, "grade2", "206"),
        (1, "rate3", "30"),
        (1, "level", "40000"),
        (1, "questitemid", "40000"),
        (2, "mobid", "40000"),
    ] {
        session.set(&cell(row, column), value).unwrap();
    }
    let found = session.validate().into_iter().map(|i| (i.path, i.severity));
    let found: Vec<(Vec<Step>, &str)> = found.collect();
    let want = [
        (0, "mobname"),
        (0, "rate2"),
        (1, "level"),
        (1, "grade3"),
        (2, "mobid"),
    ];
    assert_eq!(
        found,
        want.map(|(row, column)| (cell(row, column), "warning"))
    );
    session.set(&cell(1, "mobid"), "1").unwrap();
    let twice = session.validate();
    let told = twice
        .iter()
        .find(|i| i.message.contains("monster 1 is in rows 0 and 1"));
    assert_eq!(told.unwrap().path, cell(1, "mobid")[..2]);
    assert_eq!(told.unwrap().severity, "warning");
    saved(&session, format, &file.write());
}

/// Filter, sort, Find, batch edit, a template, CSV out and in again, and Undo: the grid's own tools on this table.
#[test]
fn the_tables_tools_work_on_the_servers_monsters() {
    use crate::tables::session::TableFormat;
    let bytes = sample_file(true).write();
    let (mut session, format) = opened("monsterEx.SData", &bytes);
    let list = vec![Step::Field(LIST.into())];
    let rows = |s: &Session, filter: &str, sort: &[(&str, bool)]| -> Vec<usize> {
        let view = s.view_sorted(&list, 0, 10, filter, sort, None).unwrap();
        view.rows.iter().map(|r| r.index).collect()
    };
    assert_eq!(rows(&session, "mobid=2", &[]), [1]);
    assert_eq!(rows(&session, "boss", &[]), [1]);
    assert_eq!(rows(&session, "", &[("mobid", true)]), [2, 1, 0]);
    let head = session.view_sorted(&list, 0, 1, "", &[], None).unwrap();
    let all: Vec<usize> = (0..head.columns.len()).collect();
    let name = head.columns.iter().position(|c| c.key == "mobname");
    let found = session.find_cell(&list, "Boss", &[], None, &all, None, false);
    assert_eq!(found.unwrap().map(|(_, c)| c), name);

    assert_eq!(session.batch(&list, &[0, 1, 2], "hp", "=500").unwrap(), 3);
    assert_eq!(session.batch(&list, &[0, 2], "rate1", "=7").unwrap(), 2);
    let now = MonsterExFile::parse(&saved(&session, format, &bytes)).unwrap();
    assert!(now.monsters.iter().all(|m| m.value("hp") == Some(500)));
    assert_eq!(now.monsters[2].drops()[0].1, 7);

    let csv = session
        .export_rows(&list, "", &[], None, &[], None, TableFormat::Csv)
        .unwrap()
        .0;
    assert!(csv.contains("Test 'Boss'") && csv.lines().next().unwrap().contains("grade9"));
    let edited = csv.replace("Test 'Boss'", "Test King");
    let plan = session
        .import_plan(&list, &edited, TableFormat::Csv, None, None)
        .unwrap();
    let changed = session
        .import_previewed(&list, &edited, TableFormat::Csv, None, None, &plan.token)
        .unwrap();
    assert_eq!(changed, 1);

    let kept = session.template(&list, 1, false).unwrap();
    let plan = session.new_row_plan(&list, None).unwrap();
    assert_eq!((plan.id, plan.at, plan.samples[2].key), (8, 3, 7));
    let at = session
        .create_kept(&list, None, None, &kept, false, "From a template")
        .unwrap();
    session
        .create_row(&list, None, None, Some(0), "A copy")
        .unwrap();
    let now = MonsterExFile::parse(&saved(&session, format, &bytes)).unwrap();
    let ids: Vec<u32> = now.monsters.iter().map(|m| m.id).collect();
    assert_eq!((at, ids), (3, vec![1, 2, 7, 8, 9]));
    assert_eq!(now.monsters[3].name, b"From a template\0");
    assert_eq!(now.monsters[3].body, now.monsters[1].body);
    assert_eq!(now.monsters[4].body, now.monsters[0].body);
    for _ in 0..5 {
        session.undo().unwrap();
    }
    assert!(!session.can_undo());
    assert_eq!(saved(&session, format, &bytes), bytes);
}
