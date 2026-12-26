//! The check of files ([`super`]) on tables made here, and on the old clients.

use std::path::PathBuf;

use studio_formats::fb::{BaseType, Scalar, Table, Value, Vector};
use studio_formats::tables::Step;
use studio_formats::tables::legacy_layout::{LAYOUT, schema, store};

use super::*;

pub(in crate::checks) enum V {
    N(u64),
    Text(&'static str),
    Bytes(Vec<u8>),
    Rows(Vec<Table>),
}

pub(in crate::checks) fn row(object: &str, values: Vec<(&str, V)>) -> Table {
    let s = schema().unwrap();
    let at = s.objects.iter().position(|o| o.short_name() == object);
    let at = at.unwrap();
    let mut out = Table::new(at, s.objects[at].fields.len());
    let bytes = |bytes| {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes,
        })
    };
    for (name, value) in values {
        let i = s.objects[at].field_index(name).unwrap();
        let base = s.objects[at].fields[i].ty.base;
        out.fields[i] = Some(match value {
            V::N(n) => Value::Scalar(Scalar::new(base, n)),
            V::Text(text) => bytes(text.as_bytes().to_vec()),
            V::Bytes(data) => bytes(data),
            V::Rows(rows) => Value::Vector(Vector::Tables(rows)),
        });
    }
    out
}

pub(in crate::checks) fn doc(id: [u8; 4], root: Table) -> TableDocument {
    TableDocument::from_root(id, LAYOUT, &store().unwrap(), root).unwrap()
}

/// Items of type 1 with these models.
pub(in crate::checks) fn items(models: &[u64]) -> TableDocument {
    let item = |(id, model): (u64, &u64)| {
        let key = (1 << 8) | (id + 1);
        let values = [("key", key), ("model", *model), ("icon", 1)];
        row("Item", values.map(|(f, n)| (f, V::N(n))).into())
    };
    let rows = (0..).zip(models).map(item).collect();
    doc(*b"ITEM", row("ItemTable", vec![("items", V::Rows(rows))]))
}

/// `Item\01.ITM`: model n is mesh n with the one texture.
pub(in crate::checks) fn weapons(meshes: &[&'static str]) -> TableDocument {
    mapping(*b"ITM_", meshes)
}

fn mapping(id: [u8; 4], meshes: &[&'static str]) -> TableDocument {
    let name = |n: &&'static str| row("Name", vec![("bytes", V::Text(n))]);
    let entry = |mesh| {
        let values = vec![("mesh", V::N(mesh)), ("texture", V::N(0))];
        row("MappingEntry", values)
    };
    let root = vec![
        ("meshes", V::Rows(meshes.iter().map(name).collect())),
        ("textures", V::Rows(vec![name(&"a.dds")])),
        (
            "entries",
            V::Rows((0..meshes.len() as u64).map(entry).collect()),
        ),
    ];
    doc(id, row("Mapping", root))
}

fn check(tables: Vec<(&str, TableDocument)>, files: &[&str]) -> LinkCheck {
    check_with(tables, files, 0, None)
}

fn check_with(
    tables: Vec<(&str, TableDocument)>,
    files: &[&str],
    unopened: usize,
    episode8: Option<bool>,
) -> LinkCheck {
    let place = |title: &str| Place {
        title: title.to_owned(),
        ..Place::default()
    };
    let list = |wanted: &dyn Fn(&str) -> bool| {
        let all = files.iter().enumerate().map(|(entry, name)| UnusedFile {
            archive_id: 1,
            entry,
            name: format!("data\\{name}"),
            size: 10,
        });
        all.filter(|f| wanted(&f.name)).collect()
    };
    let input = Input {
        tables: (tables.into_iter())
            .map(|(path, doc)| (place(path), path.to_owned(), doc))
            .collect(),
        unread: Vec::new(),
        files: Box::new(list),
        sdata: true,
        episode8,
        unopened,
    };
    let find = |names: &[String]| {
        let at = |n: &String| files.iter().position(|f| f.eq_ignore_ascii_case(n));
        Ok(names
            .iter()
            .map(|n| at(n).map(|entry| (1, entry)))
            .collect())
    };
    let page = crate::commands::tables::code_page(&AppState::default());
    let found = compare(input, page, &find, &AtomicBool::new(false), &mut |_, _| {});
    found.unwrap().unwrap()
}

fn whys(check: &LinkCheck) -> Vec<(&str, usize, &str)> {
    let row = |b: &crate::checks::links::BrokenLink| match b.path[1] {
        Step::Index(row) => row,
        Step::Field(_) => usize::MAX,
    };
    let broken = check.broken.iter();
    broken
        .map(|b| (&*check.tables[b.table].title, row(b), &*b.why))
        .collect()
}

const ITEMS: &str = r"Item\Item.SData";
const WEAPONS: &str = r"Item\01.ITM";
const SHEET: &str = r"interface\icon\01.dds";

#[test]
fn a_missing_and_an_unused_file_are_found() {
    let tables = || {
        vec![
            (ITEMS, items(&[0, 1, 5, 5])),
            (WEAPONS, weapons(&["a.3DO", "gone.3DO"])),
        ]
    };
    let there = [
        r"Item\3DO\A.3do",
        r"Item\DDS\a.dds",
        r"Item\3DO\left.3DO",
        r"Monster\3DC\other.3DC",
    ];
    let found = check(tables(), &there);
    let sheet = whys(&found)[1].2;
    let gone = r"Item\3DO\gone.3DO is not there; item 1, 2 draws it";
    assert!(sheet.starts_with(r"interface\icon\"), "{sheet}");
    assert!(sheet.ends_with(" is not there, named by 4 rows"), "{sheet}");
    assert_eq!(
        whys(&found),
        [
            (ITEMS, 2, r"Item\01.ITM has no model 5, named by 2 rows"),
            (ITEMS, 0, sheet),
            (WEAPONS, 1, gone),
        ]
    );
    // A folder that no table names is not judged.
    let unused: Vec<&str> = found.unused.iter().map(|f| &*f.name).collect();
    assert_eq!(
        (unused, found.unused_found),
        (vec![r"data\Item\3DO\left.3DO"], 1)
    );
}

/// The game looks for `a_M.dds` beside `a.dds`, the texture of an `.MLT` row (ps0032 0x51f6b4): it is no left-over file.
#[test]
fn a_body_textures_colour_mask_is_used() {
    let list = || mapping(*b"MLT_", &["a.3DC"]);
    let there = [
        r"Character\Human\DDS\A_m.dds",
        r"Character\Human\DDS\b_M.dds",
    ];
    let unused = |episode8| {
        let tables = vec![(r"Character\Human\humf_upper.MLT", list())];
        let unused = check_with(tables, &there, 0, episode8).unused;
        unused.into_iter().map(|f| f.name).collect::<Vec<_>>()
    };
    assert_eq!(unused(Some(false)), [r"data\Character\Human\DDS\b_M.dds"]);
    // The games before Episode 8 have no colour masks.
    assert_eq!(unused(None).len(), 2);
}

/// With ANIMATIONS=1 Episode 8 plays the copies in `ANI6` (ps0032 0x40891d): those must be there, and the others are no
/// left-over files.
#[test]
fn a_bodys_clips_are_looked_for_in_the_folder_the_game_plays() {
    let clip = |name| row("ActionEntry", vec![("clip", V::Text(name))]);
    let list = || {
        let rows = vec![clip("a.ANI"), clip("b.ANI")];
        let root = row("ActionTable", vec![("actions", V::Rows(rows))]);
        vec![(r"Character\Human\humf_action.ALT", doc(*b"ALT_", root))]
    };
    let there = [
        r"Character\Human\ANI\a.ANI",
        r"Character\Human\ANI\b.ANI",
        r"Character\Human\ANI6\a.ANI",
        r"Character\Human\ANI6\c.ANI",
    ];
    for (ani6, gone) in [
        (true, &[r"Character\Human\ANI6\b.ANI is not there"][..]),
        (false, &[]),
    ] {
        let found = check_with(list(), &there, 0, Some(ani6));
        let whys: Vec<&str> = whys(&found).into_iter().map(|(_, _, why)| why).collect();
        assert_eq!(whys, gone);
        let unused: Vec<&str> = found.unused.iter().map(|f| &*f.name).collect();
        assert_eq!(unused, [r"data\Character\Human\ANI6\c.ANI"]);
    }
}

/// A row that itself names a clip in an `ANI6` folder is that file, whatever the setting; its copy in `ANI` is no left-over.
#[test]
fn a_clip_named_in_ani6_is_not_looked_for_in_ani() {
    let list = || {
        let rows = vec![row(
            "ActionEntry",
            vec![("clip", V::Text(r"Elf\ANI6\a.ANI"))],
        )];
        let root = row("ActionTable", vec![("actions", V::Rows(rows))]);
        vec![(r"Character\Human\humf_action.ALT", doc(*b"ALT_", root))]
    };
    let there = [
        r"Character\Human\ANI\Elf\ANI6\a.ANI",
        r"Character\Human\ANI\Elf\ANI\a.ANI",
    ];
    for ani6 in [true, false] {
        let found = check_with(list(), &there, 0, Some(ani6));
        assert!(whys(&found).is_empty() && found.unused.is_empty(), "{ani6}");
        let found = check_with(list(), &there[1..], 0, Some(ani6));
        let gone = format!("{} is not there", there[0]);
        assert_eq!(whys(&found)[0].2, gone, "{ani6}");
    }
}

#[test]
fn only_a_row_that_something_draws_misses_its_file() {
    let names = ["a.3DO", "Gone.3DO", "gone.3do", "never.3DO"];
    let tables = || vec![(ITEMS, items(&[1, 2, 4])), (WEAPONS, weapons(&names))];
    let found = check(tables(), &[r"Item\DDS\a.dds"]);
    let files: Vec<_> = whys(&found)
        .into_iter()
        .filter(|w| w.0 == WEAPONS)
        .collect();
    // Two spellings are one file, named by the two rows the items draw; the first of them opens.
    let gone = r"Item\3DO\Gone.3DO is not there, named by 2 rows; item 1, 1 draws it";
    assert_eq!(files[0], (WEAPONS, 1, gone));
    let idle: Vec<&str> = found.idle.iter().map(|f| &*f.name).collect();
    assert_eq!(idle, [r"Item\3DO\a.3DO", r"Item\3DO\never.3DO"]);
    assert_eq!((found.idle_found, &*found.idle[0].list), (2, WEAPONS));
    let counted = found.tables.iter().map(|t| t.found).sum::<usize>();
    assert_eq!(counted, found.found);
    // A row without a key is known by what it holds.
    let of = |b: &&crate::checks::links::BrokenLink| b.why == gone;
    let row = found.broken.iter().find(of).unwrap();
    assert!(row.key.is_none() && row.held.is_some());
}

/// Items for every human and elf, of these keys and models.
pub(in crate::checks) fn worn(items: &[(u64, u64)]) -> TableDocument {
    let item = |&(key, model): &(u64, u64)| {
        let values = [("key", key), ("model", model), ("icon", 1), ("family", 2)];
        let values = values.map(|(f, n)| (f, V::N(n)));
        let jobs = ("jobs", V::Bytes(vec![1; 6]));
        row("Item", values.into_iter().chain([jobs]).collect())
    };
    let rows = items.iter().map(item).collect();
    doc(*b"ITEM", row("ItemTable", vec![("items", V::Rows(rows))]))
}

/// Each human's upper part list: the bare part, and a part with a mesh and a texture that are not there.
pub(in crate::checks) fn uppers() -> Vec<(&'static str, TableDocument)> {
    let list = |(path, mesh)| (path, mapping(*b"MLT_", &["bare.3DC", mesh]));
    [
        (r"Character\Human\humf_upper.MLT", "a.3DC"),
        (r"Character\Human\humm_upper.MLT", "b.3DC"),
        (r"Character\Human\huwf_upper.MLT", "c.3DC"),
        (r"Character\Human\huwm_upper.MLT", "d.3DC"),
    ]
    .map(list)
    .into()
}

const THERE: [&str; 5] = [
    r"Character\Human\3DC\bare.3DC",
    r"Character\Human\DDS\a.dds",
    SHEET,
    r"interface\icon\icon_DualLayer.dds",
    r"interface\icon\17.dds",
];

#[test]
fn of_two_rows_with_one_costume_model_the_row_the_game_takes_is_the_one_checked() {
    let parts = |upper: u16| -> Vec<u8> {
        [upper, 0, 0, 0, 0, 0]
            .iter()
            .flat_map(|p| p.to_le_bytes())
            .collect()
    };
    let costume = |upper: u16| {
        row(
            "DualLayerClothes",
            vec![("index", V::N(61)), ("parts", V::Bytes(parts(upper)))],
        )
    };
    let table = |rows: [u16; 2]| {
        let records = V::Rows(rows.map(costume).into());
        doc(
            *b"DLCL",
            row("DualLayerClothesTable", vec![("records", records)]),
        )
    };
    let rows_of = |path: &'static str, rows: [u16; 2]| {
        let mut tables = uppers();
        tables.push((ITEMS, worn(&[(150 << 8 | 1, 61)])));
        tables.push((path, table(rows)));
        let found = check(tables, &THERE);
        let lines = whys(&found).into_iter().filter(|w| w.0 == path);
        lines.map(|w| w.1).collect::<Vec<_>>()
    };
    // Upper row 1 names files that are not there, row 0 none. The older file's first record is the one the game
    // takes, Episode 8's table's last (the client of 2026, 0x140057560).
    const OLDER: &str = r"Item\DualLayerClothes.SData";
    const NEWER: &str = r"BinarySData\DBDualLayerClothesData.SData";
    assert_eq!(rows_of(OLDER, [1, 0]), [0]);
    assert_eq!(rows_of(OLDER, [0, 1]), [] as [usize; 0]);
    assert_eq!(rows_of(NEWER, [1, 0]), [] as [usize; 0]);
    assert_eq!(rows_of(NEWER, [0, 1]), [1]);
}

#[test]
fn a_costume_is_one_line_with_its_files_under_it() {
    let parts: Vec<u8> = [1u16, 0, 0, 0, 0, 0]
        .iter()
        .flat_map(|p| p.to_le_bytes())
        .collect();
    let costume = row(
        "DualLayerClothes",
        vec![("index", V::N(61)), ("parts", V::Bytes(parts))],
    );
    let other = row(
        "DualLayerClothes",
        vec![("index", V::N(7)), ("parts", V::Bytes(vec![0; 12]))],
    );
    let costumes = row(
        "DualLayerClothesTable",
        vec![("records", V::Rows(vec![other, costume]))],
    );
    const COSTUMES: &str = r"Item\DualLayerClothes.SData";
    let key = |id: u64| 150 << 8 | id;
    let mut tables = uppers();
    tables.push((ITEMS, worn(&[(key(1), 61), (key(2), 61)])));
    tables.push((COSTUMES, doc(*b"DLCL", costumes)));
    let found = check(tables, &THERE);
    let why = "costume 61, named by 2 items: 4 files are not there";
    assert_eq!(whys(&found), [(COSTUMES, 1, why)]);
    assert_eq!((found.found, found.costumes, found.items), (4, 1, 0));
    let line = &found.broken[0];
    assert_eq!(
        (line.files_found, &*line.files[0]),
        (4, r"Character\Human\3DC\a.3DC")
    );
}

#[test]
fn an_item_that_lacks_many_files_is_one_line() {
    let key = 17 << 8 | 3;
    let tables = || {
        let mut tables = uppers();
        tables.push((ITEMS, worn(&[(17 << 8 | 1, 0), (key, 1)])));
        tables
    };
    // Four files are four lines.
    let found = check(tables(), &THERE);
    assert_eq!((found.found, found.items, found.broken.len()), (4, 0, 4));
    assert!(found.broken.iter().all(|b| b.files.is_empty()));
    // Five are one line.
    let mut more = tables();
    let elf = mapping(*b"MLT_", &["bare.3DC", "e.3DC"]);
    more.push((r"Character\Elf\elmm_upper.MLT", elf));
    let there = [r"Character\Elf\3DC\bare.3DC", r"Character\Elf\DDS\a.dds"];
    let found = check(more, &[&THERE[..], &there].concat());
    let why = "item 17, 3: 5 files are not there";
    assert_eq!(whys(&found), [(ITEMS, 1, why)]);
    assert_eq!((found.found, found.items), (5, 1));
}

#[test]
fn nothing_is_found_when_all_is_there() {
    let tables = vec![(ITEMS, items(&[0])), (WEAPONS, weapons(&["a.3DO"]))];
    let there = [r"Item\3DO\a.3DO", r"Item\DDS\a.dds", SHEET];
    let found = check(tables, &there);
    assert_eq!(whys(&found), []);
    // The mesh, its texture, the icon sheet and the item's model.
    assert_eq!((found.unused_found, found.checked), (0, 4));
}

#[test]
fn a_model_list_that_is_not_there_is_not_checked() {
    let found = check(vec![(ITEMS, items(&[0, 7]))], &[SHEET]);
    assert_eq!(whys(&found), []);
    let why = "it was not found, so the models of 2 rows were not checked".to_owned();
    let title = WEAPONS.to_owned();
    assert_eq!(found.unread, [Unread { title, why }]);
}

#[test]
fn a_file_is_not_called_missing_while_a_pack_is_closed() {
    let tables = vec![(ITEMS, items(&[0])), (WEAPONS, weapons(&["a.3DO"]))];
    let found = check_with(tables, &[], 2, None);
    // The item's model was found.
    assert_eq!((whys(&found), found.checked), (Vec::new(), 1));
    assert_eq!(found.unread[0].title, "3 files that were not found");
}

/// A type-121 wing reads the list of Episode 8 wings, a type-221 one the old list; an old client has that alone.
#[test]
fn a_wing_is_looked_up_in_the_list_its_items_read() {
    let mut fixed = vec![0; 134];
    (fixed[0], fixed[114]) = (121, 1);
    let wing = vec![
        ("key", V::N((121 << 8) | 1)),
        ("fixed_record", V::Bytes(fixed)),
    ];
    let items = doc(
        *b"ITEM",
        row(
            "ItemTable",
            vec![("items", V::Rows(vec![row("Item", wing)]))],
        ),
    );
    let template = |model| {
        let values = [("level", V::N(1000)), ("model", V::N(model))];
        let name = ("display_name", V::Text("Wing"));
        row("Monster", values.into_iter().chain([name]).collect())
    };
    let monsters = row(
        "MonsterTable",
        vec![("monsters", V::Rows(vec![template(3), template(4)]))],
    );
    let monsters = doc(*b"MONS", monsters);
    let lists = |sdata| {
        let uses = Uses::read(&[&items, &monsters], sdata, &|_| false).unwrap();
        let picks = picks(&monsters, sdata, &uses).unwrap();
        let of = |pick: studio_formats::tables::model_choices::Pick| match pick.source {
            Source::File(list) => (pick.model, list),
            _ => unreachable!(),
        };
        let picks: Vec<_> = picks.into_iter().map(|(_, pick)| of(pick)).collect();
        let drawn = |list: &str| -> Vec<usize> {
            let mut rows: Vec<_> = uses.of(&monsters, list).unwrap().into_keys().collect();
            rows.sort_unstable();
            rows
        };
        (picks, drawn(OLD), drawn(NEW))
    };
    const OLD: &str = r"Character\Wing\Wing.MON";
    const NEW: &str = r"Character\WingEp8\Wing.MON";
    let (picks, old, new) = lists(false);
    assert_eq!(picks, [(3, OLD.to_owned()), (4, NEW.to_owned())]);
    assert_eq!((old, new), (vec![3], vec![4]));
    let (picks, old, new) = lists(true);
    assert_eq!(picks, [(3, OLD.to_owned()), (4, OLD.to_owned())]);
    assert_eq!((old, new), (vec![3, 4], vec![]));
}

/// What it finds in real clients is printed. Needs `STUDIO_LEGACY_SAMPLES`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn old_clients_files_are_compared_with_their_own_tables() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from) else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let work = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(work.path().to_owned());
        let sah = samples.join(client).join("data.sah");
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        let cancel = AtomicBool::new(false);
        let check = check_client(&state, id, &cancel, &mut |_, _| {});
        let check = check.unwrap().unwrap();
        eprintln!("{client}: {}; unread {:?}", summary(&check), check.unread);
        let lines: usize = check.tables.iter().map(|t| t.found).sum();
        let (costumes, items) = (check.costumes, check.items);
        eprintln!("  {lines} lines: {costumes} costumes, {items} items");
        let mut tables: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
        for b in &check.broken {
            let table = &check.tables[b.table].title;
            tables.entry(table).or_insert((0, &b.why)).0 += 1;
        }
        eprintln!("  missing {tables:#?}");
        let per: Vec<_> = check.tables.iter().map(|t| (&*t.title, t.found)).collect();
        eprintln!("  per table {per:?}");
        let mut lists: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
        for f in &check.idle {
            lists.entry(&*f.list).or_insert((0, &*f.name)).0 += 1;
        }
        eprintln!("  only listed {}: {lists:#?}", check.idle_found);
        let step = (check.broken.len() / 10).max(1);
        for b in check.broken.iter().step_by(step).take(10) {
            eprintln!(
                "  sample {}: {:?} {}",
                check.tables[b.table].title, b.path, b.why
            );
        }
        let mut folders: BTreeMap<String, (usize, &str)> = BTreeMap::new();
        for f in &check.unused {
            let at = folders.entry(folder(&f.name)).or_insert((0, &f.name));
            at.0 += 1;
        }
        eprintln!("  unused {folders:#?}");
        assert!(check.checked > 1000, "{client}");
    }
}
