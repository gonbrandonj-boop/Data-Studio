//! The texts of an Episode 8 language file, taken into an open table ([`Session::texts_plan`]).

use super::super::cash::{CashFile, CashRecord, HEAD};
use super::super::ep8_file::Ep8Format;
use super::more_tables::ep8;
use super::*;
use crate::tables::session::ImportPlan;

/// A language file of these columns; a row starts with its keys.
fn language(columns: &[&str], rows: &[(&[i64], &[&[u8]])]) -> Vec<u8> {
    let mut out = ep8(columns, &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (keys, texts) in rows {
        out.extend(keys.iter().flat_map(|k| k.to_le_bytes()));
        for text in *texts {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

const ITEMS: [&str; 4] = ["itemtype", "itemtypeid", "itemname", "text"];
const GERMAN: &str = "DBItemText_GER.SData";

fn session(kind: Kind, body: &[u8], table: &str) -> Session {
    let made = convert(&[(kind, envelope::seal(body).unwrap())], &[], Some(LAYOUT));
    Session::of(doc_of(&made.unwrap(), table), CodePage::default())
}

fn at(list: &str) -> Vec<Step> {
    vec![Step::Field(list.to_owned())]
}

/// The plan, and the cells its import changed.
fn take(s: &mut Session, list: &str, name: &str, file: &[u8]) -> (ImportPlan, usize) {
    let plan = s.texts_plan(&at(list), name, file).unwrap();
    let changed = s.texts_previewed(&at(list), name, file, &plan.token);
    (plan, changed.unwrap())
}

/// What a plan leaves out: how often, and where.
fn left(plan: &ImportPlan) -> Vec<(usize, String)> {
    let one = |s: &crate::tables::session::ImportSkipped| (s.count, s.items.join(", "));
    plan.skipped.iter().map(one).collect()
}

fn text(s: &Session, row: &Table, field: &str) -> String {
    String::from_utf8_lossy(&bytes_of(&s.doc.schema, row, field).unwrap()).into_owned()
}

#[test]
fn a_language_file_changes_only_the_texts_of_its_rows() {
    let mut s = session(Kind::Item, &items().write(), "item table");
    let was = s.doc.root.clone();
    let file = language(
        &ITEMS,
        &[
            (&[1, 1], &[b"???", b"???"]),
            (&[9, 9], &[b"Nirgends", b""]),
            (&[300, 1], &[b"Zu weit", b""]),
            // 0x81 is no character of Windows-1252.
            (&[3, 1], &[b"B\x81gen", b"Lang und schwer"]),
            (&[1, 3], &[b" ", b"Stra\xDFe"]),
            // Of a key listed twice the last counts, as when the file is opened with its table.
            (&[1, 1], &[b"Kurzschwert", b""]),
        ],
    );
    let plan = s.texts_plan(&at("items"), GERMAN, &file).unwrap();
    assert!(s.doc.root == was && !s.can_undo(), "a plan changes nothing");
    assert_eq!((plan.rows, plan.changes), (5, 4));
    assert_eq!(plan.key.as_deref(), Some("key"));
    assert!(plan.problems.is_empty());
    assert_eq!(
        left(&plan),
        [
            (2, "9:9, 300:1".to_owned()),
            (2, "1:3 name, 1:1 description".to_owned()),
            (1, "3:1 name".to_owned()),
        ]
    );
    let changed = s.texts_previewed(&at("items"), GERMAN, &file, &plan.token);
    assert_eq!(changed.unwrap(), 4);

    let list = rows(&s.doc, "items");
    let of = |field: &str| [0, 1, 2].map(|r: usize| text(&s, &list[r], field));
    assert_eq!(of("name")[0], "Kurzschwert");
    assert_eq!(of("name_text")[0], "Kurzschwert");
    assert_eq!(
        of("description")[0],
        "A sword",
        "an empty text clears nothing"
    );
    assert_eq!(of("name")[1], "Café Axe");
    let axe = bytes_of(&s.doc.schema, &list[1], "description").unwrap();
    assert_eq!(axe, b"Stra\xDFe");
    assert_eq!((&*of("name")[2], &*of("name_text")[2]), ("Bow", "Bow"));
    assert_eq!(of("description")[2], "Lang und schwer");

    // Everything else is as it was, the key and the record among it.
    let object = s.doc.schema.object(list[0].object).unwrap();
    let old = tables_of(&s.doc.schema, &was, "items").unwrap();
    assert_eq!(list.len(), old.len());
    for (row, old) in list.iter().zip(old) {
        for (field, (new, old)) in object.fields.iter().zip(row.fields.iter().zip(&old.fields)) {
            let texts = ["name", "name_text", "description"].contains(&field.name.as_str());
            assert!(texts || new == old, "{}", field.name);
        }
    }
    assert!(s.undo().unwrap());
    assert!(s.doc.root == was && !s.can_undo() && !s.dirty());
}

#[test]
fn a_file_of_another_table_is_refused() {
    let mut s = session(Kind::Item, &items().write(), "item table");
    let was = s.doc.root.clone();
    let monsters = language(&["id", "name"], &[(&[1], &[b"Wolf"])]);
    let refused = |s: &Session, list: &[Step], name: &str, file: &[u8]| {
        s.texts_plan(list, name, file).unwrap_err().to_string()
    };
    let items = at("items");
    let no = refused(&s, &items, "DBMonsterText_GER.SData", &monsters);
    assert_eq!(
        no,
        "DBMonsterText_GER.SData has the texts of the monsters, and this is the items list: choose a DBItemText file"
    );
    let no = refused(&s, &items, "NpcQuestTrans_GERMANY.SData", b"");
    assert!(
        no.contains("by their place") && no.contains("no key"),
        "{no}"
    );
    for name in ["DBItemData.SData", "Item.SData", "other.SData"] {
        let no = refused(&s, &items, name, b"");
        assert!(no.contains("is not a language file"), "{no}");
    }
    // A monster file under an item file's name.
    let no = refused(&s, &items, GERMAN, &monsters);
    assert_eq!(
        no,
        "DBItemText_GER.SData cannot be read as the texts of the items: it has no column itemtype"
    );
    let short = &language(&ITEMS, &[(&[1, 1], &[b"A", b"B"])])[..150];
    assert!(refused(&s, &items, GERMAN, short).contains(GERMAN));
    let previewed = s.texts_previewed(&items, "DBMonsterText_GER.SData", &monsters, "");
    assert!(previewed.is_err());
    assert!(s.doc.root == was && !s.can_undo());

    let skill = language(&["id", "skilllevel", "name", "text"], &[]);
    let s = session(Kind::Skill, &skills(2, 0).write(), "skil table");
    let no = refused(&s, &at("skills"), "DBNpcSkillText_GER.SData", &skill);
    assert!(
        no.contains("the NPC skills, and this is the skills list: choose a DBSkillText file"),
        "{no}"
    );
    let levels = [&at("skills")[..], &[Step::Index(0)], &at("levels")].concat();
    let no = refused(&s, &levels, "DBSkillText_GER.SData", &skill);
    assert!(no.contains("go back to the skills list"), "{no}");
}

#[test]
fn skills_go_by_their_level_and_monsters_by_their_row() {
    let mut s = session(Kind::Skill, &skills(2, 0).write(), "skil table");
    let file = language(
        &["id", "skilllevel", "name", "text"],
        &[
            (&[2, 3], &[b"Hieb", b"Ein Hieb"]),
            (&[2, 16], &[b"x", b""]),
            (&[3, 1], &[b"x", b""]),
            (&[1, 1], &[b"S0L0", b"desc"]),
        ],
    );
    let (plan, changed) = take(&mut s, "skills", "DBSkillText_GER.SData", &file);
    assert_eq!(
        (changed, left(&plan)),
        (2, vec![(2, "2:16, 3:1".to_owned())])
    );
    let levels = tables_of(&s.doc.schema, &rows(&s.doc, "skills")[1], "levels").unwrap();
    assert_eq!(text(&s, &levels[2], "name"), "Hieb");
    assert_eq!(text(&s, &levels[2], "description"), "Ein Hieb");
    assert_eq!(text(&s, &levels[1], "name"), "S1L1");

    // A control character is shown as `?`, as when the file is opened.
    let mut s = session(Kind::Monster, &monsters().write(), "mons table");
    let file = language(
        &["id", "name"],
        &[(&[0], &[b"W\xF6lf\tchen"]), (&[3], &[b"x"])],
    );
    let (plan, changed) = take(&mut s, "monsters", "DBMonsterText_GER.SData", &file);
    assert_eq!((changed, left(&plan)), (1, vec![(1, "3".to_owned())]));
    assert_eq!(
        text(&s, &rows(&s.doc, "monsters")[0], "display_name"),
        "Wölf?chen"
    );
}

/// The table has an empty row for an id its data file skips: a name there would make it a monster.
#[test]
fn an_id_without_a_monster_stays_empty_and_only_the_text_file_changes() {
    let data = ep8(&["id", "level", "image"], &[&[0, 3, 1], &[2, 5, 3]]);
    let columns = ["id", "name"];
    let english = language(&columns, &[(&[0], &[b"Wolf"]), (&[2], &[b"Bear"])]);
    let (format, _) = Ep8Format::of_name("DBMonsterData.SData", CodePage::default()).unwrap();
    let table = format.open(&data, Some(&english), LAYOUT, &layouts());
    let doc = TableDocument::decode(&table.unwrap(), &layouts()).unwrap();
    let mut s = Session::of(doc, CodePage::default());
    let rows: [(&[i64], &[&[u8]]); 3] = [
        (&[0], &[b"Wolf"]),
        (&[1], &[b"Niemand"]),
        (&[2], &[b"B\xE4r"]),
    ];
    let german = language(&columns, &rows);
    let (plan, changed) = take(&mut s, "monsters", "DBMonsterText_GER.SData", &german);
    assert_eq!((changed, left(&plan)), (1, vec![(1, "1".to_owned())]));
    let saved = format.write(&s.doc, &data, Some(&english), &layouts(), &mut Vec::new());
    let (data_now, texts_now) = saved.unwrap();
    assert!(data_now == data);
    assert!(texts_now.unwrap() == language(&columns, &[rows[0], rows[2]]));

    let data = ep8(&["id", "skilllevel", "level"], &[&[1, 1, 5], &[1, 3, 5]]);
    let (format, _) = Ep8Format::of_name("DBSkillData.SData", CodePage::default()).unwrap();
    let table = format.open(&data, None, LAYOUT, &layouts()).unwrap();
    let doc = TableDocument::decode(&table, &layouts()).unwrap();
    let s = Session::of(doc, CodePage::default());
    let german = language(
        &["id", "skilllevel", "name", "text"],
        &[(&[1, 2], &[b"x", b"x"]), (&[1, 3], &[b"Hieb", b""])],
    );
    let plan = s
        .texts_plan(&at("skills"), "DBSkillText_GER.SData", &german)
        .unwrap();
    assert_eq!(
        (plan.changes, left(&plan)),
        (1, vec![(1, "1:2".to_owned())])
    );
}

#[test]
fn every_product_of_an_id_gets_its_text_and_keeps_its_code() {
    let product = |id: u8, name: &[u8], code: &[u8]| CashRecord {
        head: core::array::from_fn::<u8, HEAD, _>(|k| if k == 0 { id } else { 0 }),
        texts: [name.to_vec(), code.to_vec(), b"old\0".to_vec()],
    };
    let products = vec![
        product(1, b"Sword\0", b"A\0"),
        product(2, b"Bow\0", b"B\0"),
        product(1, b"Sword\0", b"C\0"),
    ];
    let body = CashFile { products }.write().unwrap();
    let mut s = session(Kind::Cash, &body, "cash table");
    // The real file does not name its key. The table holds 50 bytes of a name.
    let long = [b'x'; 60];
    let file = language(
        &["ProductName", "text"],
        &[(&[1], &[b"Schwert", b""]), (&[2], &[&long, b"neu"])],
    );
    let (plan, changed) = take(&mut s, "products", "DBItemSellText_GER.SData", &file);
    assert_eq!(
        (changed, left(&plan)),
        (4, vec![(1, "1 text90".to_owned())])
    );
    let list = rows(&s.doc, "products");
    let of = |field: &str| [0, 1, 2].map(|r: usize| text(&s, &list[r], field));
    assert_eq!(
        of("name"),
        ["Schwert".to_owned(), "x".repeat(50), "Schwert".to_owned()]
    );
    assert_eq!(of("text90"), ["old", "neu", "old"]);
    assert_eq!(of("code"), ["A", "B", "C"]);
}

/// A duplicated product keeps the id, and the user gave it a name of its own.
#[test]
fn rows_of_one_key_with_different_texts_keep_them() {
    let product = |name: &[u8], code: &[u8]| CashRecord {
        head: core::array::from_fn::<u8, HEAD, _>(|k| u8::from(k == 0)),
        texts: [name.to_vec(), code.to_vec(), b"old\0".to_vec()],
    };
    let products = vec![
        product(b"Sword\0", b"A\0"),
        product(b"My sword pack\0", b"B\0"),
    ];
    let body = CashFile { products }.write().unwrap();
    let mut s = session(Kind::Cash, &body, "cash table");
    let file = language(&["ProductName", "text"], &[(&[1], &[b"Schwert", b"neu"])]);
    let (plan, changed) = take(&mut s, "products", "DBItemSellText_GER.SData", &file);
    assert_eq!((changed, left(&plan)), (2, vec![(1, "1 name".to_owned())]));
    assert!(plan.skipped[0].reason.contains("share a key"));
    let list = rows(&s.doc, "products");
    let of = |field: &str| [0, 1].map(|r: usize| text(&s, &list[r], field));
    assert_eq!(of("name"), ["Sword", "My sword pack"]);
    assert_eq!(of("text90"), ["neu", "neu"]);
}

#[test]
fn a_text_without_a_letter_replaces_no_name() {
    let mut s = session(Kind::Item, &items().write(), "item table");
    for field in ["name", "name_text"] {
        let path = [&at("items")[..], &[Step::Index(0)], &at(field)].concat();
        s.set(&path, "???014").unwrap();
    }
    // Unreadable in this code page, so it may well be a name.
    let path = [&at("items")[..], &[Step::Index(1)], &at("description")].concat();
    s.set(&path, "#81 90").unwrap();
    let file = language(
        &ITEMS,
        &[
            (&[1, 1], &[b"0", b"-"]),
            (&[1, 3], &[b"???014", b"???"]),
            (&[3, 1], &[b"\xC4", b"12 %"]),
        ],
    );
    let (plan, changed) = take(&mut s, "items", GERMAN, &file);
    let kept = "1:1 description, 1:3 name, 1:3 description, 3:1 description";
    assert_eq!((changed, left(&plan)), (4, vec![(4, kept.to_owned())]));
    let list = rows(&s.doc, "items");
    let of = |field: &str| [0, 1, 2].map(|r: usize| text(&s, &list[r], field));
    assert_eq!(of("name"), ["0", "Café Axe", "Ä"]);
    assert_eq!(of("description")[0], "A sword");
    assert_eq!(of("description")[2], "Long");
}

#[test]
fn texts_are_read_in_the_tables_code_page_and_applied_only_as_previewed() {
    let mut s = session(Kind::Item, &items().write(), "item table");
    let file = language(&ITEMS, &[(&[1, 1], &[b"\xCC\xE5\xF7", b"#4A"])]);
    let western = s.texts_plan(&at("items"), GERMAN, &file).unwrap();
    s.code_page = CodePage::from_label("windows-1251").unwrap();
    let was = s.doc.root.clone();
    let stale = |s: &mut Session, file: &[u8], token: &str| {
        let no = s.texts_previewed(&at("items"), GERMAN, file, token);
        assert!(no.unwrap_err().to_string().contains("preview again"));
        assert!(s.doc.root == was);
    };
    stale(&mut s, &file, &western.token);
    let plan = s.texts_plan(&at("items"), GERMAN, &file).unwrap();
    stale(
        &mut s,
        &language(&ITEMS, &[(&[1, 1], &[b"A", b"B"])]),
        &plan.token,
    );
    let changed = s.texts_previewed(&at("items"), GERMAN, &file, &plan.token);
    assert_eq!(changed.unwrap(), 3);
    let sword = &rows(&s.doc, "items")[0];
    assert_eq!(text(&s, sword, "name"), "Меч");
    let bytes = |field: &str| bytes_of(&s.doc.schema, sword, field).unwrap();
    assert_eq!(bytes("name_text"), b"\xCC\xE5\xF7");
    assert_eq!(
        bytes("description"),
        b"#4A",
        "a text that looks like hex stays one"
    );
    let again = s.texts_plan(&at("items"), GERMAN, &file).unwrap();
    assert_eq!((again.changes, again.skipped.len()), (0, 0));
}

/// Every value below the two tables that is not the same: what it was, what it is now and what `other` has there.
fn changed(
    (was, now, other): (&Table, &Table, &Table),
    found: &mut impl FnMut(Option<&Value>, Option<&Value>, Option<&Value>),
) {
    for ((was, now), other) in was.fields.iter().zip(&now.fields).zip(&other.fields) {
        match (was, now, other) {
            (
                Some(Value::Vector(Vector::Tables(was))),
                Some(Value::Vector(Vector::Tables(now))),
                Some(Value::Vector(Vector::Tables(other))),
            ) => {
                assert_eq!((was.len(), was.len()), (now.len(), other.len()));
                for ((was, now), other) in was.iter().zip(now).zip(other) {
                    changed((was, now, other), found);
                }
            }
            _ => found(was.as_ref(), now.as_ref(), other.as_ref()),
        }
    }
}

/// `STUDIO_EP8_FILES`: an Episode 8 client's `BinarySData` folder, of which copies are read. A table opened with the
/// English texts takes each other language as opening it with that language would show it.
#[test]
fn real_language_files_give_the_texts_their_table_opens_with() {
    let Some(folder) = std::env::var_os("STUDIO_EP8_FILES").map(std::path::PathBuf::from) else {
        eprintln!("skipped: set STUDIO_EP8_FILES");
        return;
    };
    let copies = tempfile::tempdir().unwrap();
    let read = |name: &str| {
        let copy = copies.path().join(name);
        std::fs::copy(folder.join(name), &copy).unwrap();
        std::fs::read(copy).unwrap()
    };
    for (data, texts, list) in [
        ("DBItemData", "DBItemText", "items"),
        ("DBMonsterData", "DBMonsterText", "monsters"),
        ("DBSkillData", "DBSkillText", "skills"),
        ("DBNpcSkillData", "DBNpcSkillText", "npc_skills"),
        ("DBSetItemData", "DBSetItemText", "sets"),
        ("DBItemSellData", "DBItemSellText", "products"),
    ] {
        let name = format!("{data}.SData");
        let (format, _) = Ep8Format::of_name(&name, CodePage::default()).unwrap();
        let data = read(&name);
        let open = |texts: &[u8]| {
            let table = format.open(&data, Some(texts), LAYOUT, &layouts()).unwrap();
            TableDocument::decode(&table, &layouts()).unwrap()
        };
        let usa = read(&format!("{texts}_USA.SData"));
        let mut s = Session::of(open(&usa), CodePage::default());
        let was = s.doc.root.clone();
        for language in ["BRZ", "FRC", "GER", "ITA", "SPN"] {
            let name = format!("{texts}_{language}.SData");
            let file = read(&name);
            let (plan, cells) = take(&mut s, list, &name, &file);
            let skipped: Vec<_> = plan.skipped.iter().map(|s| (s.count, s.reason)).collect();
            eprintln!("{name}: {} keys, {cells} cells, {skipped:?}", plan.rows);
            assert!(plan.problems.is_empty());
            let (mut taken, mut kept) = (0, 0);
            let other = open(&file).root;
            changed((&was, &s.doc.root, &other), &mut |was, now, other| {
                let text = |v: Option<&Value>| match v {
                    Some(Value::String(b) | Value::Vector(Vector::Scalars { bytes: b, .. })) => {
                        !b.trim_ascii().is_empty()
                    }
                    _ => false,
                };
                let letter = |v: Option<&Value>| match v {
                    Some(Value::String(b) | Value::Vector(Vector::Scalars { bytes: b, .. })) => {
                        let text = CodePage::default().decode_lossy(b);
                        text.chars().any(char::is_alphabetic)
                    }
                    _ => false,
                };
                if now != was {
                    assert!(letter(now) || !letter(was), "{name}: {was:?} {now:?}");
                    assert!(
                        now == other && text(now),
                        "{name}: {was:?} {now:?} {other:?}"
                    );
                    taken += 1;
                } else if now != other && (letter(other) || text(other) && !letter(now)) {
                    kept += 1;
                }
            });
            assert_eq!(taken, cells);
            // A name of an item is in two cells.
            let held = plan.skipped.iter();
            let held = held.filter(|s| ["code page", "bonus"].iter().any(|r| s.reason.contains(r)));
            assert!(kept <= 2 * held.map(|s| s.count).sum::<usize>(), "{kept}");

            let saved = format.write(&s.doc, &data, Some(&usa), &layouts(), &mut Vec::new());
            let (data_now, texts_now) = saved.unwrap();
            assert!(data_now == data, "{name}: only the texts are saved");
            assert!(open(&texts_now.unwrap()).root == s.doc.root, "{name}");
            // Three of v68's mall text files are the English one.
            assert_eq!(s.undo().unwrap(), cells > 0);
            assert!(s.doc.root == was && !s.can_undo());
        }
    }
}
