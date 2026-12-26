//! A table beside another file of it: rows found by key, and a line taken as one undo step.

use super::super::super::create_tests::{item_file, open};
use super::super::super::tests::{document, many_items, path, session};
use super::*;
use crate::tables::labels::{Label, Target};
use crate::tables::text::CodePage;

struct NoNames;

impl LabelSource for NoNames {
    fn label(&self, _: Target, _: u64) -> Option<Label> {
        None
    }
}

fn told(s: &Session, other: &Session) -> Vec<String> {
    let list = s.compare_with(other, &s.differences(other, 0), 0, 500, &NoNames);
    let one = |c: &Change| match c.kind {
        ChangeKind::Cell => format!(
            "{} {}: {} > {}",
            c.id.as_deref().unwrap(),
            c.field,
            c.was,
            c.now
        ),
        kind => format!("{kind:?} {}", c.id.as_deref().unwrap()),
    };
    assert_eq!(list.total, list.changes.len());
    list.changes.iter().map(one).collect()
}

/// An item file and another whose rows are in another order: `Axe` is stronger, `Bow` is gone, `Club` is new.
fn pair() -> (Session, Session) {
    let (s, ..) = open("Item.SData", &item_file());
    let (mut other, ..) = open("Item.SData", &item_file());
    let items = path(&["items"]);
    let index = |s: &Session, key: &str| {
        (0..9)
            .find(|&i| s.row_key(&items, i).as_deref() == Some(key))
            .unwrap()
    };
    let axe = index(&other, "259").to_string();
    other
        .set(&path(&["items", &axe, "name_text"]), "Great Axe")
        .unwrap();
    let like = index(&other, "257");
    let new = other.insert_row(&items, None, Some(like)).unwrap();
    other
        .set(&path(&["items", &new.to_string(), "name_text"]), "Club")
        .unwrap();
    let bow = index(&other, "769");
    other.remove_rows(&items, &[bow]).unwrap();
    let mut doc = other.doc;
    let field = doc.schema.objects[doc.root_object]
        .field_index("items")
        .unwrap();
    let Some(Value::Vector(Vector::Tables(rows))) = &mut doc.root.fields[field] else {
        panic!("no items");
    };
    rows.reverse();
    let other = s.beside(doc).unwrap();
    (s, other)
}

#[test]
fn rows_are_found_by_key_wherever_they_are() {
    let (s, other) = pair();
    let lines = told(&s, &other);
    // An item has its name in two columns, which are one line.
    assert_eq!(
        lines,
        ["Removed 1004", "1003 name: Great Axe > Axe", "Added 3001"]
    );
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    assert!(list.iter().all(|c| c.twin.is_none()), "they agree");
    // The other way round says the same from the other side.
    let back = told(&other, &other.beside(s.doc.clone()).unwrap());
    assert_eq!(back.len(), 3, "{back:?}");
    assert!(told(&s, &s.beside(s.doc.clone()).unwrap()).is_empty());
}

#[test]
fn every_line_can_be_taken_each_as_one_undo_step() {
    let (mut s, other) = pair();
    let before = s.doc.root.clone();
    let mut steps = 0;
    loop {
        let known = s.differences(&other, 0);
        let Some(c) = s.compare_with(&other, &known, 0, 1, &NoNames).changes.pop() else {
            break;
        };
        s.use_from(&other, Some(&known), s.revision(), c.kind, &c.path)
            .unwrap();
        steps += 1;
        assert!(steps < 9, "{c:?} is still there");
    }
    // The table keeps its own order, and is unsaved: the other file is not what was saved.
    assert!(s.dirty());
    assert!(told(&s, &other).is_empty());
    for _ in 0..steps {
        assert!(s.undo().unwrap());
    }
    assert!(!s.can_undo());
    assert!(s.doc.root == before);
}

#[test]
fn another_table_and_a_stale_list_are_refused() {
    let (mut s, other) = pair();
    let quests = session(document());
    let e = s.beside(quests.doc.clone()).unwrap_err().to_string();
    assert!(e.contains("another table (NPCQ, this one is ITEM)"), "{e}");
    let seen = s.revision();
    let known = s.differences(&other, 0);
    let page = |s: &Session| s.compare_with(&other, &known, 0, 1, &NoNames);
    let c = page(&s).changes.remove(0);
    s.use_from(&other, Some(&known), seen, c.kind, &c.path)
        .unwrap();
    let e = s.use_from(&other, Some(&known), seen, c.kind, &c.path);
    let e = e.unwrap_err();
    // What was found before the edit is not told of the table after it.
    assert_eq!((page(&s).total, page(&s).revision), (2, s.revision()));
    assert!(e.to_string().contains("look at the list again"), "{e}");
}

/// The column of the item with the key `key`.
fn slot<'a>(doc: &'a mut TableDocument, key: u64, column: &str) -> &'a mut Option<Value> {
    let list = doc.schema.objects[doc.root_object]
        .field_index("items")
        .unwrap();
    let Some(Value::Vector(Vector::Tables(rows))) = &mut doc.root.fields[list] else {
        panic!("no items");
    };
    let object = &doc.schema.objects[rows[0].object];
    let (id, at) = (
        object.field_index("key").unwrap(),
        object.field_index(column).unwrap(),
    );
    let is =
        |t: &&mut Table| matches!(&t.fields[id], Some(Value::Scalar(k)) if k.as_u64() == Some(key));
    &mut rows.iter_mut().find(is).unwrap().fields[at]
}

fn bytes(doc: &mut TableDocument, key: u64, column: &str, to: &[u8]) {
    *slot(doc, key, column) = Some(Value::Vector(Vector::Scalars {
        base: crate::fb::BaseType::UByte,
        bytes: to.to_vec(),
    }));
}

#[test]
fn a_value_is_taken_with_its_own_bytes_and_with_the_column_that_says_the_same() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let (mut other, ..) = open("Item.SData", &item_file());
    // A name whose two columns do not agree, with a byte the code page has no letter for; and a color whose high byte
    // differs too.
    bytes(&mut other.doc, 259, "name_text", b"Ax\x81\0x");
    for (column, value) in [("record18", "1539"), ("stroke", "7")] {
        let row = (0..3).find(|&i| other.row_key(&path(&["items"]), i).as_deref() == Some("257"));
        let at = path(&["items", &row.unwrap().to_string(), column]);
        let edit = other.value_edit(&at, value).unwrap();
        other.apply(&edit).unwrap();
    }
    let mut theirs = other.doc.clone();
    let other = s.beside(other.doc).unwrap();
    let lines = told(&s, &other);
    assert_eq!(lines.len(), 2, "{lines:?}");
    // Both columns are taken, so both are told where they do not agree.
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    let of = |id: &str| list.iter().find(|c| c.id.as_deref() == Some(id)).unwrap();
    let (color, name) = (of("1001"), of("1003"));
    let twin = color.twin.as_ref().unwrap();
    let mut told = [
        (color.field.as_str(), color.was.as_str()),
        (twin.field, twin.was.as_str()),
    ];
    told.sort_unstable();
    assert_eq!(told, [("record18", "1539"), ("stroke", "7")]);
    assert_ne!(name.was, name.twin.as_ref().unwrap().was);
    while let Some(c) = (s
        .compare_with(&other, &s.differences(&other, 0), 0, 1, &NoNames)
        .changes)
        .pop()
    {
        s.use_from(&other, None, s.revision(), c.kind, &c.path)
            .unwrap();
        assert!(s.undo().unwrap() && s.redo().unwrap());
    }
    for (key, column) in [
        (259, "name_text"),
        (259, "name"),
        (257, "record18"),
        (257, "stroke"),
    ] {
        assert_eq!(
            slot(&mut s.doc, key, column),
            slot(&mut theirs, key, column),
            "{column}"
        );
    }
}

#[test]
fn a_taken_id_gives_no_second_row_the_same_one() {
    let mut s = session(document());
    let mut other = session(document());
    for (row, id) in [("0", "2"), ("1", "1")] {
        let edit = other.value_edit(&path(&["quests", row, "id"]), id).unwrap();
        other.apply(&edit).unwrap();
    }
    let other = s.beside(other.doc).unwrap();
    let before = s.doc.root.clone();
    let e = s.use_from(
        &other,
        None,
        s.revision(),
        ChangeKind::Cell,
        &path(&["quests", "0", "id"]),
    );
    let e = e.unwrap_err().to_string();
    assert!(e.contains("a row with the ID 2 already"), "{e}");
    assert!(s.doc.root == before);
}

#[test]
fn another_code_page_or_layout_ends_what_was_read() {
    let (mut s, other) = pair();
    assert!(s.still_beside(&other));
    let page = s.code_page;
    s.code_page = CodePage::from_label("windows-1251").unwrap();
    assert!(!s.still_beside(&other));
    s.code_page = page;
    s.doc.schema = session(document()).doc.schema;
    assert!(!s.still_beside(&other));
}

#[test]
fn a_page_past_the_lines_that_are_kept_is_looked_for_once() {
    let mut s = many_items(1);
    let mut doc = s.doc.clone();
    let rows = |doc: &mut TableDocument, to: usize| {
        let Some(Value::Vector(Vector::Tables(rows))) = &mut doc.root.fields[0] else {
            panic!("no items");
        };
        *rows = rows.iter().cycle().take(to).cloned().collect();
    };
    rows(&mut s.doc, 2 * KEPT + 50);
    rows(&mut doc, 0);
    let other = s.beside(doc).unwrap();
    let first = s.differences(&other, 0);
    assert!(first.holds(0, 200) && first.holds(KEPT - 200, 200) && first.holds(3 * KEPT, 200));
    assert!(!first.holds(KEPT - 199, 200));
    let last = 2 * KEPT;
    let known = s.differences(&other, last);
    assert!(known.holds(last, 200) && known.holds(last - 200, 200) && !known.holds(0, 200));
    let page = s.compare_with(&other, &known, last, 200, &NoNames);
    assert_eq!((page.total, page.changes.len()), (2 * KEPT + 50, 50));
    assert_eq!(
        page.changes[7].path,
        path(&["items", &(last + 7).to_string()])
    );
    assert!(
        known.spots.iter().any(|s| s.path == page.changes[7].path),
        "a take finds it"
    );
}

#[test]
fn a_text_with_letters_past_ascii_needs_its_code_page() {
    let (mut s, ..) = open("Item.SData", &item_file());
    assert!(!s.needs_code_page());
    bytes(&mut s.doc, 259, "name_text", b"\xC9p\xE9e");
    assert!(s.needs_code_page());
}

/// B10: Undo and Redo hold a text's bytes, of a cell and of a whole row, and a save leaves them there.
#[test]
fn undo_and_redo_hold_the_bytes_of_texts_after_a_save_too() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let items = path(&["items"]);
    let name = path(&["items", "0", "name_text"]);
    assert!(s.step_texts().is_empty());
    s.set(&name, "Mär").unwrap();
    s.set(&name, "Mar").unwrap();
    s.mark_saved();
    let texts = |list: &[&[u8]]| list.iter().map(|t| t.to_vec()).collect::<BTreeSet<_>>();
    assert_eq!(s.step_texts(), texts(&[b"M\xE4r"]));
    let row = s.insert_row(&items, None, Some(0)).unwrap();
    let name = path(&["items", &row.to_string(), "name_text"]);
    s.set(&name, "Bär").unwrap();
    s.remove_rows(&items, &[row]).unwrap();
    while s.undo().unwrap() {}
    assert!(!s.can_undo());
    assert_eq!(s.step_texts(), texts(&[b"B\xE4r", b"M\xE4r"]));
}

/// `cargo test -p studio-formats compare_timing -- --ignored --nocapture`
#[test]
#[ignore = "timing"]
fn compare_timing() {
    let mut s = many_items(40);
    let Some(Value::Vector(Vector::Tables(rows))) = &mut s.doc.root.fields[0] else {
        panic!("no items");
    };
    rows.extend(rows.clone());
    let mut doc = s.doc.clone();
    let Some(Value::Vector(Vector::Tables(rows))) = &mut doc.root.fields[0] else {
        panic!("no items");
    };
    for row in rows.iter_mut().step_by(2) {
        row.fields[1] = None;
    }
    let other = s.beside(doc).unwrap();
    let time = |what: &str, f: &mut dyn FnMut()| {
        let at = std::time::Instant::now();
        f();
        println!("{what}: {:?}", at.elapsed());
    };
    let mut known = None;
    time("copy", &mut || drop(s.for_changes()));
    time("walk", &mut || known = Some(s.differences(&other, 0)));
    let known = known.unwrap();
    time("page", &mut || {
        assert_eq!(
            s.compare_with(&other, &known, 0, 200, &NoNames)
                .changes
                .len(),
            200
        )
    });
    let c = s
        .compare_with(&other, &known, 200, 1, &NoNames)
        .changes
        .remove(0);
    let seen = s.revision();
    time("take", &mut || {
        s.use_from(&other, Some(&known), seen, c.kind, &c.path)
            .unwrap()
    });
}

/// The same bytes in both files, read in two pages: where they show two texts that is a difference, taken as the text
/// the other file shows. Bytes the other page reads no text in are one too, and there is nothing to take. Made-up names.
#[test]
fn equal_bytes_that_read_as_two_texts_are_a_difference() {
    let page = |label: &str| CodePage::from_label(label).unwrap();
    let (gbk, korean) = (page("GBK"), page("EUC-KR"));
    let stored = korean.encode_exact("大王").unwrap();
    let with = |to: &[u8]| {
        let (mut s, ..) = open("Item.SData", &item_file());
        bytes(&mut s.doc, 259, "name_text", to);
        s
    };
    let mut s = with(&stored);
    s.code_page = gbk;
    assert_ne!(gbk.decode_exact(&stored).as_deref(), Some("大王"));
    let same = s.beside_in(with(&stored).doc, gbk).unwrap();
    assert!(told(&s, &same).is_empty(), "one page: no difference");
    let other = s.beside_in(with(&stored).doc, korean).unwrap();
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        (&list[0].field[..], &list[0].was[..]),
        ("name_text", "大王")
    );
    let line = &list[0];
    s.use_from(&other, Some(&known), s.revision(), line.kind, &line.path)
        .unwrap();
    assert!(told(&s, &other).is_empty(), "{:?}", told(&s, &other));

    // `É` and `p`: the first is half a letter in EUC-KR, and `p` is no other half.
    let mut s = with(b"\xC9p");
    s.code_page = page("windows-1252");
    let other = s.beside_in(with(b"\xC9p").doc, korean).unwrap();
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].now, "Ép");
    let line = &list[0];
    let refused = s.use_from(&other, Some(&known), s.revision(), line.kind, &line.path);
    let why = refused.unwrap_err().to_string();
    assert!(
        why.contains("same bytes") && why.contains("EUC-KR"),
        "{why}"
    );
    assert!(!s.can_undo());
}

/// A file read in its own code page ([`Session::beside_in`]): a text both show alike is no difference, a line or a
/// row taken is the text the other file shows, in this table's bytes, and a text this table's page has no letters
/// for is refused with nothing changed. Made-up names.
#[test]
fn a_file_read_in_another_code_page_gives_its_texts_as_it_shows_them() {
    let page = |label: &str| CodePage::from_label(label).unwrap();
    let (gbk, korean) = (page("GBK"), page("EUC-KR"));
    let items = path(&["items"]);
    let name = |row: usize| path(&["items", &row.to_string(), "name_text"]);
    let row_of = |s: &Session, key: &str| {
        (0..9)
            .find(|&i| s.row_key(&items, i).as_deref() == Some(key))
            .unwrap()
    };
    let (mut s, ..) = open("Item.SData", &item_file());
    let (mut other, ..) = open("Item.SData", &item_file());
    (s.code_page, other.code_page) = (gbk, korean);
    // 大王 is in both pages, with other bytes in each; Korean's own letters are in EUC-KR alone.
    s.set(&name(row_of(&s, "257")), "大王").unwrap();
    other.set(&name(row_of(&other, "257")), "大王").unwrap();
    other.set(&name(row_of(&other, "259")), "大王").unwrap();
    other
        .set(&name(row_of(&other, "769")), "기사의 검")
        .unwrap();
    let new = other
        .insert_row(&items, None, Some(row_of(&other, "257")))
        .unwrap();
    other.set(&name(new), "大王").unwrap();
    let other = s.beside_in(other.doc, korean).unwrap();
    assert!(s.still_beside_in(&other) && !s.still_beside(&other));

    let lines = told(&s, &other);
    assert_eq!(
        lines.len(),
        3,
        "the name both show alike is none: {lines:?}"
    );
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    let line = |was: &str| {
        let is = |c: &&Change| c.kind == ChangeKind::Cell && c.was == was;
        list.iter().find(is).unwrap_or_else(|| panic!("{lines:?}"))
    };

    // Korean's letters are refused, by the text and both pages, and nothing changes.
    let before = s.doc.root.clone();
    let refused = line("기사의 검");
    let why = s
        .use_from(
            &other,
            Some(&known),
            s.revision(),
            refused.kind,
            &refused.path,
        )
        .unwrap_err()
        .to_string();
    for part in ["기사의 검", "EUC-KR", "GBK", "name_text"] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert!(s.doc.root == before);

    // The text both pages have is taken as GBK's bytes, and is no difference after.
    let taken = line("大王");
    s.use_from(&other, Some(&known), s.revision(), taken.kind, &taken.path)
        .unwrap();
    let stored = |s: &mut Session, key: u64| match slot(&mut s.doc, key, "name_text") {
        Some(Value::Vector(Vector::Scalars { bytes, .. })) => bytes.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(stored(&mut s, 259), gbk.encode_exact("大王").unwrap());

    // The row only the other file has comes with its name in GBK too.
    let known = s.differences(&other, 0);
    let list = s.compare_with(&other, &known, 0, 9, &NoNames).changes;
    let row = list.iter().find(|c| c.kind == ChangeKind::Removed).unwrap();
    s.use_from(&other, Some(&known), s.revision(), row.kind, &row.path)
        .unwrap();
    let left = told(&s, &other);
    assert_eq!(left.len(), 1, "Korean's name alone: {left:?}");
    assert!(left[0].contains("기사의 검"), "{left:?}");
}
