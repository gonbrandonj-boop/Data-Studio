use super::*;
use crate::sdata::ep8_file::Ep8Format;
use crate::sdata::ep8_monsters::Ep8Monsters;
use crate::sdata::ep8_monsters::tests::{table, texts};
use crate::sdata::file as sdata_file;
use crate::tables::labels::{Label, LabelSource, Target};
use crate::tables::legacy_layout::LAYOUT;
use crate::tables::session::RecordTarget;
use crate::tables::session::Span;
use crate::tables::text::CodePage;
use crate::tables::{Session, Step};

struct NoNames;

impl LabelSource for NoNames {
    fn label(&self, _: Target, _: u64) -> Option<Label> {
        None
    }
}

const COLUMNS: [&str; 17] = [
    "id",
    "image",
    "level",
    "exp",
    "ai",
    "hp",
    "attacktype1",
    "attackani1",
    "item1",
    "itemdroprate1",
    "defense",
    "state1",
    "skill1",
    "questitem",
    "colorhue",
    "attack3",
    "armor",
];

fn files() -> (Vec<u8>, Vec<u8>) {
    let rows = [
        vec![
            1, 7, 10, 750_000, 288, 900, 485, 2, 30, 1_000_000, 70_000, 1, 641, 9, 310, -536, 8,
        ],
        vec![
            3,
            8,
            11,
            5,
            1,
            901,
            12,
            2,
            0,
            0,
            4,
            0,
            0,
            0,
            0,
            5,
            6_000_000_000,
        ],
    ];
    (table(&COLUMNS, &rows), texts(&[(1, b"Wolf"), (3, b"Bear")]))
}

fn format() -> Ep8Format {
    Ep8Format::of_name("DBMonsterData.SData", CodePage::default())
        .unwrap()
        .0
}

pub(super) fn open(data: &[u8], texts: &[u8]) -> Session {
    let store = legacy_layout::store().unwrap();
    let table = format().open(data, Some(texts), LAYOUT, &store).unwrap();
    Session::open(&table, &store, CodePage::default()).unwrap()
}

/// Saved as an old client's change list does: through a store that never saw the file's columns.
pub(super) fn save(
    s: &Session,
    data: &[u8],
    texts: &[u8],
) -> Result<(Vec<u8>, Vec<u8>, Vec<String>)> {
    let store = legacy_layout::store()?;
    let doc = TableDocument::decode(&s.save_bytes(&store)?, &store)?;
    let mut notes = Vec::new();
    let (data, made) = format().write(&doc, data, Some(texts), &store, &mut notes)?;
    Ok((data, made.unwrap_or_else(|| texts.to_vec()), notes))
}

fn list() -> Vec<Step> {
    vec![Step::Field("monsters".to_owned())]
}

fn at(row: usize, field: &str) -> Vec<Step> {
    [
        list(),
        vec![Step::Index(row), Step::Field(field.to_owned())],
    ]
    .concat()
}

pub(super) fn cell(s: &Session, row: usize, field: &str) -> String {
    let view = s.view(&list(), row, 1, "", None, None).unwrap();
    let column = view.columns.iter().position(|c| c.key == field).unwrap();
    view.rows[0].cells[column].text.clone()
}

fn cells(data: &[u8], id: i64) -> Vec<i64> {
    let file = Ep8Monsters::read(data, None).unwrap();
    file.values(id).unwrap().map(|(_, v)| v).collect()
}

#[test]
fn every_column_of_the_file_is_a_value_of_its_monster() {
    let (data, text) = files();
    let s = open(&data, &text);
    for (field, value) in [
        ("exp", "750000"),
        ("ai", "288"),
        ("hp", "900"),
        ("attacktype1", "485"),
        ("attack_kinds", "2"),
        ("grade1", "30"),
        ("rate1", "1000000"),
        ("defense", "70000"),
        ("resiststate1", "1"),
        ("resistskill1", "641"),
        ("questitem", "9"),
        ("colorhue", "310"),
        ("attack3", "-536"),
        ("armor", "8"),
    ] {
        assert_eq!(cell(&s, 1, field), value, "{field}");
    }
    // An id the file does not have, and a number past four bytes.
    assert_eq!(cell(&s, 2, "exp"), "0");
    assert_eq!(cell(&s, 3, "armor"), "6000000000");
    let view = s.view(&list(), 0, 1, "", None, None).unwrap();
    let keys: Vec<&str> = view.columns.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys.iter().filter(|k| **k == "questitem").count(), 1);
    assert!(
        !keys.contains(&"questitemid") && !keys.contains(&"image"),
        "{keys:?}"
    );
    let editable = |key: &str| view.columns.iter().find(|c| c.key == key).unwrap().editable;
    assert!(editable("exp") && editable("armor") && editable("colorhue"));
}

#[test]
fn a_file_nothing_changed_in_comes_back_byte_for_byte() {
    let (data, text) = files();
    let (made, texts, notes) = save(&open(&data, &text), &data, &text).unwrap();
    assert!(made == data && texts == text);
    assert_eq!(notes, Vec::<String>::new());
}

#[test]
fn each_edited_value_goes_into_its_own_cell_and_no_other() {
    let (data, text) = files();
    let mut s = open(&data, &text);
    let edits = [
        ("exp", "800000", 3),
        ("ai", "300", 4),
        ("attacktype1", "741", 6),
        ("grade1", "31", 8),
        ("rate1", "5", 9),
        ("defense", "70001", 10),
        ("resistskill1", "640", 12),
        ("questitem", "10", 13),
        ("colorhue", "311", 14),
        ("attack3", "-7", 15),
        ("armor", "77", 16),
    ];
    let mut want = cells(&data, 1);
    for (field, value, column) in edits {
        s.set(&at(1, field), value).unwrap();
        want[column] = value.parse().unwrap();
    }
    let (made, texts, notes) = save(&s, &data, &text).unwrap();
    assert_eq!(cells(&made, 1), want);
    assert_eq!(cells(&made, 3), cells(&data, 3));
    assert!(texts == text);
    assert_eq!(notes, Vec::<String>::new());
    let again = open(&made, &texts);
    for (field, value, _) in edits {
        assert_eq!(cell(&again, 1, field), value, "{field}");
    }
    while s.undo().unwrap() {}
    assert!(save(&s, &data, &text).unwrap().0 == data);
}

/// 485 and 229 have one low byte: the record alone cannot tell them apart.
#[test]
fn an_attack_skill_of_the_same_low_byte_is_another_one() {
    let (data, text) = files();
    let mut s = open(&data, &text);
    s.set(&at(1, "attacktype1"), "229").unwrap();
    let made = save(&s, &data, &text).unwrap().0;
    assert_eq!(cells(&made, 1)[6], 229);
}

#[test]
fn of_an_id_listed_twice_the_last_row_is_edited() {
    let rows = [vec![1, 10, 5], vec![1, 11, 6]];
    let data = table(&["id", "level", "exp"], &rows);
    let text = texts(&[(1, b"Wolf")]);
    let mut s = open(&data, &text);
    assert_eq!(cell(&s, 1, "exp"), "6");
    s.set(&at(1, "exp"), "7").unwrap();
    let made = save(&s, &data, &text).unwrap().0;
    assert!(made == table(&["id", "level", "exp"], &[vec![1, 10, 5], vec![1, 11, 7]]));
}

#[test]
fn a_value_the_column_cannot_hold_is_refused_in_words() {
    let (data, text) = files();
    let mut s = open(&data, &text);
    for (field, value) in [
        ("state", ""),
        ("resiststate1", "256"),
        ("attacktype1", "65536"),
        ("exp", "3000000000"),
        ("exp", "a lot"),
    ] {
        assert!(s.set(&at(1, field), value).is_err(), "{field} {value}");
    }
    let e = s
        .set(&at(1, "resiststate1"), "256")
        .unwrap_err()
        .to_string();
    assert!(e.contains("256 is outside") && e.contains("0..255"), "{e}");
    assert!(!s.dirty());
    // What the official files hold goes in, past the server's two bytes.
    for (field, value) in [
        ("exp", "750000"),
        ("ai", "288"),
        ("resistskill1", "641"),
        ("attack3", "-536"),
    ] {
        s.set(&at(3, field), value).unwrap();
    }
}

#[test]
fn a_new_monster_gets_a_row_with_its_values_and_a_removed_one_loses_it() {
    let (data, text) = files();
    let mut s = open(&data, &text);
    let new = s.insert_row(&list(), None, Some(1)).unwrap();
    assert_eq!((new, cell(&s, 4, "exp").as_str()), (4, "750000"));
    s.set(&at(4, "exp"), "9").unwrap();
    // One with nothing but a drop is a row too.
    let bare = s.insert_row(&list(), None, None).unwrap();
    s.set(&at(bare, "grade1"), "12").unwrap();
    let (made, texts, notes) = save(&s, &data, &text).unwrap();
    let mut want = cells(&data, 1);
    (want[0], want[3]) = (4, 9);
    assert_eq!(cells(&made, 4), want);
    let file = Ep8Monsters::read(&made, None).unwrap();
    assert_eq!(file.ids().collect::<Vec<_>>(), [1, 3, 4, 5]);
    assert_eq!(cells(&made, 5)[8], 12);
    assert_eq!(notes, Vec::<String>::new());

    let mut s = open(&made, &texts);
    s.remove_rows(&list(), &[4, 5]).unwrap();
    let again = save(&s, &made, &texts).unwrap().0;
    assert!(again == data);
}

fn older(rows: usize) -> (Vec<u8>, Session) {
    let mut body = (rows as u32).to_le_bytes().to_vec();
    for i in 0..rows as u8 {
        body.extend([5, 0, 0, 0, b'O', b'l', b'd', b'0' + i, 0]);
        let mut tail = [0; 31];
        (tail[2], tail[22]) = (i, 229);
        body.extend(tail);
    }
    let store = legacy_layout::store().unwrap();
    let opened = sdata_file::open("Monster.SData", &body, LAYOUT, &store, CodePage::default());
    let s = Session::open(&opened.unwrap().0, &store, CodePage::default()).unwrap();
    (body, s)
}

#[test]
fn its_monsters_are_compared_with_another_files_by_what_both_have() {
    let (data, text) = files();
    let s = open(&data, &text);
    let (_, old) = older(4);
    let own = |s: &Session| s.view(&list(), 0, 1, "", None, None).unwrap().own_columns;
    assert_eq!((own(&s), own(&old)), (true, false));
    for (a, b) in [(&s, &old), (&old, &s)] {
        let other = a.beside(b.doc.clone()).unwrap();
        assert!(a.still_beside(&other));
        let found = a.differences(&other, 0);
        let told = a.compare_with(&other, &found, 0, 500, &NoNames);
        let fields: Vec<&str> = (told.changes.iter())
            .filter(|c| c.row == Some(1))
            .map(|c| c.field.as_str())
            .collect();
        assert!(
            fields.contains(&"level") && fields.contains(&"hp"),
            "{fields:?}"
        );
        // 485 is 229 in the older file.
        assert!(
            !fields.contains(&"exp") && !fields.contains(&"attacktype1"),
            "{fields:?}"
        );
    }
    // Another client's list with other columns.
    let names = ["id", "level", "exp", "kill"];
    let there = open(
        &table(&names, &[vec![1, 10, 6, 5]]),
        &texts(&[(1, b"Wolf")]),
    );
    let other = s.beside(there.doc.clone()).unwrap();
    let mut mine = open(&data, &text);
    mine.use_from(
        &other,
        None,
        mine.revision(),
        crate::tables::session::ChangeKind::Cell,
        &at(1, "exp"),
    )
    .unwrap();
    assert_eq!(cell(&mine, 1, "exp"), "6");
}

#[test]
fn a_larger_number_of_another_file_is_shown_whole_and_taken_only_where_it_fits() {
    use crate::tables::session::ChangeKind;
    let names = ["id", "level", "state1"];
    let list_of = |rows: &[[i64; 3]]| {
        let rows: Vec<Vec<i64>> = rows.iter().map(|r| r.to_vec()).collect();
        let named: Vec<(i64, &[u8])> = rows.iter().map(|r| (r[0], &b"Wolf"[..])).collect();
        open(&table(&names, &rows), &texts(&named))
    };
    // The column holds a byte in one file and 300 in the other.
    let mut small = list_of(&[[1, 10, 1], [2, 10, 7]]);
    let mut large = list_of(&[[1, 10, 300], [2, 10, 7], [3, 10, 300]]);
    let lines = |a: &Session, b: &Session| -> Vec<(ChangeKind, String, String, String)> {
        let other = a.beside(b.doc.clone()).unwrap();
        let found = a.differences(&other, 0);
        let told = a.compare_with(&other, &found, 0, 500, &NoNames);
        (told.changes.into_iter())
            .map(|c| (c.kind, c.field, c.was, c.now))
            .collect()
    };
    let line = |kind, field: &str, was: &str, now: &str| {
        (kind, field.to_owned(), was.to_owned(), now.to_owned())
    };
    let cell_line = |was, now| line(ChangeKind::Cell, "resiststate1", was, now);
    assert_eq!(
        lines(&small, &large),
        [cell_line("300", "1"), line(ChangeKind::Removed, "", "", "")]
    );
    assert_eq!(
        lines(&large, &small),
        [cell_line("1", "300"), line(ChangeKind::Added, "", "", "")]
    );

    let before = small.doc.clone();
    let theirs = small.beside(large.doc.clone()).unwrap();
    for (kind, path) in [
        (ChangeKind::Cell, at(1, "resiststate1")),
        (ChangeKind::Removed, [list(), vec![Step::Index(3)]].concat()),
    ] {
        let why = small.use_from(&theirs, None, small.revision(), kind, &path);
        let why = why.unwrap_err().to_string();
        assert!(
            why.contains("300 is outside") && why.contains("0..255"),
            "{why}"
        );
    }
    assert_eq!(small.doc.root, before.root);

    // The other way it fits, as a number of the wider column.
    let theirs = large.beside(small.doc.clone()).unwrap();
    let (seen, path) = (large.revision(), at(1, "resiststate1"));
    large
        .use_from(&theirs, None, seen, ChangeKind::Cell, &path)
        .unwrap();
    assert_eq!(cell(&large, 1, "resiststate1"), "1");
    large.set(&path, "300").unwrap();

    // A paste and an import are refused in the same words.
    let one = [Span { top: 1, rows: 1 }];
    let copied = large.copy_records(&list(), "", &[], None, &one).unwrap();
    let over = RecordTarget::Over {
        spans: one.to_vec(),
    };
    for target in [over, RecordTarget::New { at: None }] {
        let why = small.paste_records(&list(), "", &[], None, &copied, &target);
        assert!(why.unwrap_err().to_string().contains("300 is outside"));
    }
}

#[test]
fn its_records_are_pasted_into_an_older_list_and_back() {
    let (data, text) = files();
    let s = open(&data, &text);
    let one = [Span { top: 1, rows: 1 }];
    let copied = s.copy_records(&list(), "", &[], None, &one).unwrap();
    let (_, mut old) = older(2);
    let over = RecordTarget::Over {
        spans: one.to_vec(),
    };
    let tsv = crate::tables::session::TableFormat::Tsv;
    let plan = old.import_plan(&list(), &copied, tsv, None, None).unwrap();
    let note = |name: &str| {
        let column = plan.columns.iter().find(|c| c.source == name).unwrap();
        column.note.clone()
    };
    assert_eq!(
        (note("ai"), note("attacktype2")),
        (Some("only the low byte fits".to_owned()), None)
    );
    old.paste_records(&list(), "", &[], None, &copied, &over)
        .unwrap();
    let note = old.note.take().unwrap();
    assert!(note.contains("left out"), "{note}");
    // 485 and 288 were cut to their low byte; attack skills 2 and 3 were not.
    assert!(
        note.contains("only the low byte of ai, attacktype1"),
        "{note}"
    );
    assert!(!note.contains("attacktype2"), "{note}");
    assert_eq!(
        (cell(&old, 1, "hp"), cell(&old, 1, "attacktype1")),
        ("900".to_owned(), "229".to_owned())
    );
    let mut same = open(&data, &text);
    let new = RecordTarget::New { at: None };
    same.paste_records(&list(), "", &[], None, &copied, &new)
        .unwrap();
    assert_eq!(
        (same.note.take(), cell(&same, 4, "exp")),
        (None, "750000".to_owned())
    );
    let copied = old.copy_records(&list(), "", &[], None, &one).unwrap();
    same.paste_records(&list(), "", &[], None, &copied, &over)
        .unwrap();
    assert_eq!(
        (cell(&same, 1, "exp"), cell(&same, 1, "attacktype1")),
        ("750000".to_owned(), "229".to_owned())
    );
}

/// Another program's layout is never given fields.
#[test]
fn a_games_layout_stays_as_it_is() {
    let (data, text) = files();
    let store = LayoutStore::default();
    store.insert(5, legacy_layout::schema().unwrap());
    format().open(&data, Some(&text), 5, &store).unwrap();
    assert!(*store.get(5).unwrap() == legacy_layout::schema().unwrap());
}
