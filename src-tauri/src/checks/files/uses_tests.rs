//! The file references ([`super`]) held to a client made here, whose every edge and non-edge is written down
//! beside it: each expected line is found, and nothing else is.

use std::collections::BTreeSet;

use studio_formats::tables::Step;

use super::super::tests::{V, doc, items, row, uppers, weapons, worn};
use super::*;

const ITEMS: &str = r"Item\Item.SData";
const WEAPONS: &str = r"Item\01.ITM";

/// The client's files, by entry: two of one name in two folders, one in another case, and one no row names.
const FILES: [&str; 6] = [
    r"Item\3DO\A.3do",
    r"Item\DDS\a.dds",
    r"Monster\3DC\a.3DO",
    r"Monster\DDS\a.dds",
    r"Item\3DO\left.3DO",
    r"interface\icon\01.dds",
];

/// Items 1/1..1/4 with models 0, 1, 5, 1 and one icon sheet; a list of two weapons: model 0 is `a.3DO`, model 1 is
/// `gone.3DO`, both with the texture `a.dds`. `lists`: whether the client has the weapons' list at all.
fn made(lists: bool, there: &[&str]) -> FileLinks {
    let mut tables = vec![(ITEMS, items(&[0, 1, 5, 1]))];
    if lists {
        tables.push((WEAPONS, weapons(&["a.3DO", "gone.3DO"])));
    }
    made_of(tables, there)
}

/// The links of these tables in a client whose files are `there`, by entry.
fn made_of(tables: Vec<(&str, TableDocument)>, there: &[&str]) -> FileLinks {
    let place = |(entry, title): (usize, &str)| Place {
        title: title.to_owned(),
        archive_id: Some(1),
        entry: 100 + entry,
        ..Place::default()
    };
    let tables = (tables.into_iter().enumerate())
        .map(|(i, (path, doc))| (place((i, path)), path.to_owned(), doc))
        .collect();
    let input = Input {
        tables,
        unread: Vec::new(),
        files: Box::new(|_| Vec::new()),
        sdata: true,
        episode8: None,
        unopened: 0,
    };
    let find = |names: &[String]| {
        let at = |n: &String| there.iter().position(|f| f.eq_ignore_ascii_case(n));
        Ok(names
            .iter()
            .map(|n| at(n).map(|entry| (1, entry)))
            .collect())
    };
    let never = AtomicBool::new(false);
    links(input, 1, &find, &never).unwrap().unwrap()
}

fn item(row: usize) -> RowAt {
    (0, "items".to_owned(), row)
}

/// One file line: the table that names it, the row there, the file, how it stands, the entry, and through what.
type Seen = (usize, usize, String, FileState, Option<usize>, Vec<String>);

/// [`Seen`] as a test writes it down.
type Expected<'a> = (
    usize,
    usize,
    &'a str,
    FileState,
    Option<usize>,
    &'a [&'a str],
);

fn seen(files: &RecordFiles) -> BTreeSet<Seen> {
    let row = |path: &Path| match path[..] {
        [Step::Field(_), Step::Index(row), ..] => row,
        _ => usize::MAX,
    };
    let line = |f: &FileLine| {
        let file = f.file.to_ascii_lowercase();
        (
            f.table,
            row(&f.path),
            file,
            f.state,
            f.entry,
            f.through.clone(),
        )
    };
    files.files.iter().map(line).collect()
}

fn expect(lines: &[Expected<'_>]) -> BTreeSet<Seen> {
    let line = |&(table, row, file, state, entry, through): &(_, _, &str, _, _, &[&str])| {
        let through = through.iter().map(|t| (*t).to_owned()).collect();
        (table, row, file.to_ascii_lowercase(), state, entry, through)
    };
    lines.iter().map(line).collect()
}

impl PartialOrd for FileState {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FileState {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*other as u8))
    }
}

const SHEET: &str = r"interface\icon\01.dds";
const MESH: &str = r"Item\3DO\a.3DO";
const GONE: &str = r"Item\3DO\gone.3DO";
const SKIN: &str = r"Item\DDS\a.dds";

/// What each item names, edge by edge: its icon sheet, the model it picks, and that model's mesh and texture.
/// The files of the same names in another folder are no file of it, and neither is the file no row names.
#[test]
fn a_record_names_its_own_files_and_those_of_the_model_it_picks_and_no_other() {
    let links = made(true, &FILES);
    let via0: &[&str] = &[r"model 0 of Item\01.ITM"];
    let via1: &[&str] = &[r"model 1 of Item\01.ITM"];
    use FileState::{Found, Missing};

    let one = links.of_rows(&[item(0)]);
    assert_eq!(
        seen(&one),
        expect(&[
            (0, 0, SHEET, Found, Some(5), &[]),
            (1, 0, MESH, Found, Some(0), via0),
            (1, 0, SKIN, Found, Some(1), via0),
        ])
    );
    assert_eq!((one.files_found, one.missing, one.complete), (3, 0, true));
    assert_eq!(one.models.len(), 1);
    let model = &one.models[0];
    assert_eq!(
        (model.model, model.state, model.catalog, model.row),
        (0, ModelState::Found, Some(1), Some(0))
    );

    // Its mesh is not in the client: said, first, and the texture it shares with the other model is found.
    let two = links.of_rows(&[item(1)]);
    assert_eq!(
        seen(&two),
        expect(&[
            (0, 1, SHEET, Found, Some(5), &[]),
            (1, 1, GONE, Missing, None, via1),
            (1, 1, SKIN, Found, Some(1), via1),
        ])
    );
    assert_eq!((two.files_found, two.missing), (3, 1));
    assert_eq!(two.files[0].state, Missing, "what is not there comes first");

    // A model its list does not have: the model is missing, and no file is made up for it.
    let three = links.of_rows(&[item(2)]);
    assert_eq!(seen(&three), expect(&[(0, 2, SHEET, Found, Some(5), &[])]));
    let model = &three.models[0];
    assert_eq!(
        (model.model, model.state, model.row),
        (5, ModelState::Missing, None)
    );
    assert!(
        three.complete,
        "the list was read: the model is known to be missing"
    );

    // Two rows of one record (a number held twice) are its rows both.
    let both = links.of_rows(&[item(1), item(3)]);
    assert_eq!((both.files_found, both.models.len()), (4, 2));
    // A row no table has names nothing.
    let none = links.of_rows(&[(0, "items".to_owned(), 99), (7, "items".to_owned(), 0)]);
    assert!(none.files.is_empty() && none.models.is_empty());
}

/// The other way: a file is named by the rows that name it and by the records whose model's row does, and by no
/// other. A file of the same name in another folder is named by none of them.
#[test]
fn a_file_is_named_by_the_rows_that_lead_to_it_and_by_no_other() {
    let links = made(true, &FILES);
    let rows = |entry: usize| -> BTreeSet<(usize, usize, bool)> {
        let users = links.users_of(entry, FILES[entry].to_owned());
        assert_eq!(users.found, users.rows.len());
        assert!(users.complete);
        let row = |u: &UserLine| match u.path[..] {
            [Step::Field(_), Step::Index(row), ..] => (u.table, row, u.direct),
            _ => unreachable!(),
        };
        users.rows.iter().map(row).collect()
    };
    let of = |lines: &[(usize, usize, bool)]| lines.iter().copied().collect::<BTreeSet<_>>();
    // The mesh: the list's row 0, and the one item that picks model 0.
    assert_eq!(rows(0), of(&[(1, 0, true), (0, 0, false)]));
    // The texture: both rows of the list, and the three items that pick one of the two; not the item of model 5.
    assert_eq!(
        rows(1),
        of(&[
            (1, 0, true),
            (1, 1, true),
            (0, 0, false),
            (0, 1, false),
            (0, 3, false)
        ])
    );
    // The icon sheet: the four items, each by itself.
    assert_eq!(
        rows(5),
        of(&[(0, 0, true), (0, 1, true), (0, 2, true), (0, 3, true)])
    );
    // The same names in the monsters' folders, and a file no row names: nothing names them.
    for entry in [2, 3, 4] {
        assert!(rows(entry).is_empty(), "{}", FILES[entry]);
    }
    let users = links.users_of(1, FILES[1].to_owned());
    let through = users.rows.iter().find(|u| !u.direct).unwrap();
    assert_eq!(through.through.len(), 1);
    assert!(through.through[0].ends_with(r"of Item\01.ITM"));
}

/// Both ways agree on every edge: a record's file is a file that record's row names, and the reverse.
#[test]
fn both_directions_hold_the_same_edges() {
    let links = made(true, &FILES);
    for row in 0..4 {
        for file in &links.of_rows(&[item(row)]).files {
            let Some(entry) = file.entry else { continue };
            let users = links.users_of(entry, file.file.clone());
            let names_it = |u: &UserLine| {
                u.table == 0 && u.path[..2] == [Step::Field("items".into()), Step::Index(row)]
            };
            assert!(
                users.rows.iter().any(names_it),
                "item row {row} names {}",
                file.file
            );
        }
    }
    for (entry, name) in FILES.iter().enumerate() {
        for user in links.users_of(entry, (*name).to_owned()).rows {
            let Some(row) = row_at(user.table as u32, &user.path) else {
                unreachable!()
            };
            let files = links.of_rows(&[row]);
            assert!(
                files.files.iter().any(|f| f.entry == Some(entry)),
                "{:?} names {name}",
                user.path,
            );
        }
    }
    assert_eq!(
        links.counts(),
        (8, 8),
        "4 sheets, 2 meshes, 2 textures; 4 picks, and the 4 rows the items draw of their type's list"
    );
}

/// A list of models that is not in the client: its records are not known, which is said, and no file of a model
/// is claimed. A file that is not there is missing, never found by a name that looks alike.
#[test]
fn what_is_not_known_is_said_and_nothing_is_guessed() {
    let links = made(false, &FILES);
    let one = links.of_rows(&[item(0)]);
    assert_eq!(seen(&one).len(), 1, "its icon sheet, and nothing else");
    assert_eq!(one.models[0].state, ModelState::NotIndexed);
    assert!(!one.complete, "the model's files are not known");
    assert!(links.users_of(0, FILES[0].to_owned()).rows.is_empty());

    // No icon sheet and no texture in the items' folder: the monsters' files of those names do not stand in.
    let bare = made(true, &[FILES[0], FILES[2], FILES[3]]);
    let one = bare.of_rows(&[item(0)]);
    let states: Vec<_> = one.files.iter().map(|f| (f.what, f.state)).collect();
    assert_eq!(
        states,
        [
            ("icon sheet", FileState::Missing),
            ("texture", FileState::Missing),
            ("model", FileState::Found),
        ]
    );
    assert_eq!(one.missing, 2);
    assert!(bare.users_of(2, FILES[3].to_owned()).rows.is_empty());
}

/// The client of the body tests: each human's upper list has the bare part (row 0) and one part more (row 1),
/// all with the one texture; of the meshes only the bare one is in the client.
const BODY: [&str; 4] = [
    r"Character\Human\3DC\bare.3DC",
    r"Character\Human\DDS\a.dds",
    r"interface\icon\icon_DualLayer.dds",
    r"interface\icon\17.dds",
];

fn users(links: &FileLinks, entry: usize) -> BTreeSet<(usize, usize, bool)> {
    let users = links.users_of(entry, BODY[entry].to_owned());
    let row = |u: &UserLine| match u.path[..] {
        [Step::Field(_), Step::Index(row), ..] => (u.table, row, u.direct),
        _ => unreachable!(),
    };
    users.rows.iter().map(row).collect()
}

/// An item worn on the body draws its row of every body's own list: the files of those rows are its files, and
/// each of those files is named by it. The item of another row is no user of this row's files.
#[test]
fn an_item_worn_on_the_body_names_the_files_of_its_row_in_every_bodys_list() {
    let mut tables = uppers();
    // Type 17, an upper: item 17/1 draws row 0, item 17/3 row 1.
    tables.push((ITEMS, worn(&[(17 << 8 | 1, 0), (17 << 8 | 3, 1)])));
    let links = made_of(tables, &BODY);
    let item = |row: usize| (4, "items".to_owned(), row);

    let bare = links.of_rows(&[item(0)]);
    let files: Vec<_> = bare.files.iter().map(|f| (f.what, f.state)).collect();
    let (model, skin) = (("model", FileState::Found), ("texture", FileState::Found));
    let mut expected = vec![("icon sheet", FileState::Found)];
    expected.extend([model, skin, model, skin, model, skin, model, skin]);
    assert_eq!(
        files, expected,
        "its sheet, and a mesh and a texture of each of the four bodies"
    );
    assert!(bare.files[1..].iter().all(|f| f.through.len() == 1));
    assert!(bare.files[1].through[0].contains(" 0 of Character\\Human\\"));

    let other = links.of_rows(&[item(1)]);
    assert_eq!(
        (other.files_found, other.missing),
        (9, 4),
        "its four meshes are not there"
    );

    // The bare mesh: row 0 of the four lists, and the one item that draws row 0.
    let named: BTreeSet<_> = [
        (0, 0, true),
        (1, 0, true),
        (2, 0, true),
        (3, 0, true),
        (4, 0, false),
    ]
    .into();
    assert_eq!(users(&links, 0), named);
    // The texture: both rows of the four lists, and both items.
    assert_eq!(users(&links, 1).len(), 10);
    assert!(users(&links, 1).contains(&(4, 1, false)));
}

/// A costume draws its six part rows on each body an item wears it on: the item names the costume, the costume
/// the rows, the rows the files. A costume no item wears draws nothing.
#[test]
fn a_costumes_files_are_those_of_its_part_rows_and_its_items_name_them_too() {
    let parts: Vec<u8> = [1u16, 0, 0, 0, 0, 0]
        .iter()
        .flat_map(|p| p.to_le_bytes())
        .collect();
    let costume = |index, parts| {
        let values = vec![("index", V::N(index)), ("parts", V::Bytes(parts))];
        row("DualLayerClothes", values)
    };
    let records = vec![costume(7, vec![0; 12]), costume(61, parts)];
    let costumes = row("DualLayerClothesTable", vec![("records", V::Rows(records))]);
    let key = |id: u64| 150 << 8 | id;
    let mut tables = uppers();
    tables.push((ITEMS, worn(&[(key(1), 61), (key(2), 61)])));
    tables.push((r"Item\DualLayerClothes.SData", doc(*b"DLCL", costumes)));
    let links = made_of(tables, &BODY);
    let record = |row: usize| (5, "records".to_owned(), row);

    // The costume itself: row 1 of the four upper lists, a mesh that is not there and the texture that is.
    let worn = links.of_rows(&[record(1)]);
    assert_eq!((worn.files_found, worn.missing), (8, 4));
    assert!(worn.files.iter().all(|f| f.through.len() == 1));
    assert!(worn.files[0].through[0].starts_with("part row 1 of Character\\Human\\"));
    // The costume no item wears.
    assert_eq!(links.of_rows(&[record(0)]).files_found, 0);

    // An item that is the costume: its own sheet, and the costume's files through the costume.
    let item = links.of_rows(&[(4, "items".to_owned(), 0)]);
    assert_eq!((item.files_found, item.missing), (9, 4));
    let through = item.files.iter().map(|f| f.through.len()).max();
    assert_eq!(
        through,
        Some(2),
        "the item names the costume, the costume the row"
    );

    // The texture: the rows of the four lists, the costume, and the two items; not the costume no item wears.
    let named = users(&links, 1);
    assert_eq!(named.iter().filter(|u| u.2).count(), 8);
    let through: BTreeSet<_> = named.into_iter().filter(|u| !u.2).collect();
    assert_eq!(
        through,
        [(5, 1, false), (4, 0, false), (4, 1, false)].into()
    );
}
