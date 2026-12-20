use super::*;
use crate::tables::labels::{Label, LabelState, Target};
use crate::tables::session::{Block, FieldEdit, RecordTarget, Span, TableFormat};
use crate::tables::text::CodePage;
use crate::tables::{CellKind, Path, RowView, Session, Step};
use crate::world::svmap::tests::sample;

/// Monster 12 is the Wolf, 13 to 16 have names too; 99 has none.
struct Names;

impl LabelSource for Names {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        let name = match (target, key) {
            (Target::Monster, 12) => "Wolf",
            (Target::Monster, 13) => "Larva",
            (Target::Monster, 14) => "Bat",
            (Target::Monster, 15) => "Crow",
            (Target::Monster, 16) => "Boar",
            (Target::Npc, n) if n == (8 << 16) | 21 => "Guard",
            (Target::Map, 5) => "Port",
            _ => return None,
        };
        Some(Label {
            name: name.to_owned(),
            server: None,
            note: None,
        })
    }
}

/// No client is open.
struct Nothing;

impl LabelSource for Nothing {
    fn label(&self, _: Target, _: u64) -> Option<Label> {
        None
    }

    fn covers(&self, _: Target) -> bool {
        false
    }
}

fn path(text: &str) -> Path {
    let step = |s: &str| {
        s.parse()
            .map_or_else(|_| Step::Field(s.to_owned()), Step::Index)
    };
    text.split('/').map(step).collect()
}

fn session(bytes: &[u8]) -> Session {
    Session::of(open(bytes).unwrap(), CodePage::default())
}

fn rows(s: &Session, list: &str, filter: &str, labels: &dyn LabelSource) -> Vec<RowView> {
    let view = s.view(&path(list), 0, usize::MAX, filter, None, Some(labels));
    view.unwrap().rows
}

fn columns(s: &Session, list: &str) -> Vec<String> {
    let view = s.view(&path(list), 0, 0, "", None, None).unwrap();
    view.columns.into_iter().map(|c| c.key).collect()
}

fn column(s: &Session, list: &str, key: &str) -> usize {
    columns(s, list).iter().position(|c| c == key).unwrap()
}

fn cell(s: &Session, list: &str, row: usize, key: &str) -> String {
    let at = column(s, list, key);
    rows(s, list, "", &Nothing)[row].cells[at].text.clone()
}

fn label(s: &Session, list: &str, row: usize, key: &str, labels: &dyn LabelSource) -> String {
    let at = column(s, list, key);
    let cell = &rows(s, list, "", labels)[row].cells[at];
    cell.label.clone().unwrap_or_default()
}

/// What `try_it` is refused with; the document is as before.
fn refused<T>(s: &mut Session, try_it: impl FnOnce(&mut Session) -> Result<T>) -> String {
    let was = s.doc.root.clone();
    let why = try_it(s).err().expect("refused").to_string();
    assert_eq!(s.doc.root, was, "{why}");
    assert!(!s.can_undo(), "{why}");
    why
}

#[test]
fn an_untouched_map_comes_back_byte_for_byte() {
    let bytes = svmap::write(&sample());
    {
        let doc = open(&bytes).unwrap();
        assert_eq!(write(&doc, &bytes).unwrap(), bytes);
        let map = map_of(&doc, &bytes).unwrap();
        assert_eq!(map.walls, sample().walls);
        assert_eq!(map.areas, sample().areas);
        assert_eq!(map.respawns, sample().respawns);
    }
    assert!(open(&bytes[..bytes.len() - 1]).is_err());
}

#[test]
fn lists_and_columns_are_in_the_grids_order() {
    let s = session(&svmap::write(&sample()));
    let lists: Vec<&str> = s.lists().map(|l| l.field).collect();
    assert_eq!(
        lists,
        [
            "monster_areas",
            "npcs",
            "portals",
            "respawn_areas",
            "ladders",
            "named_areas",
            "objects"
        ]
    );
    for (list, keys) in [
        ("monster_areas", "monsters x0 z0 x1 z1 y0 y1"),
        ("monster_areas/0/monsters", "mob_id count"),
        ("npcs", "type id points"),
        ("npcs/0/points", "x y z angle"),
        (
            "portals",
            "map to_x to_y to_z min_level max_level faction x y z",
        ),
        ("respawn_areas", "faction boxes unread"),
        ("respawn_areas/0/boxes", "x0 z0 x1 z1 y0 y1"),
        ("ladders", "x y z"),
        ("named_areas", "x0 z0 x1 z1 y0 y1 name b1 b2 w"),
    ] {
        assert_eq!(columns(&s, list).join(" "), keys, "{list}");
    }
    let corners = ["x0", "z0", "x1", "z1", "y0", "y1"].map(|c| cell(&s, "monster_areas", 0, c));
    assert_eq!(corners, ["1", "1", "5.5", "4", "0", "0"]);
    assert_eq!(
        cell(&s, "respawn_areas", 0, "unread"),
        0xdead_beef_u32.to_string()
    );

    // The shipped maps have no such row: no empty tab.
    let mut map = sample();
    map.objects.clear();
    {
        let s = session(&svmap::write(&map));
        assert!(s.lists().all(|l| l.field != "objects"));
        assert_eq!(s.main_path(), path("monster_areas"));
    }
}

#[test]
fn one_edit_changes_only_its_four_bytes() {
    let bytes = svmap::write(&sample());
    for (at, text, stored) in [
        ("monster_areas/0/x1", "6.25", 6.25f32.to_bits()),
        ("monster_areas/0/monsters/1/count", "9", 9),
        ("npcs/0/points/0/angle", "-2", (-2f32).to_bits()),
        ("portals/0/to_y", "3", 3f32.to_bits()),
        ("respawn_areas/0/boxes/0/z1", "1.5", 1.5f32.to_bits()),
        ("ladders/0/x", "4.5", 4.5f32.to_bits()),
        ("named_areas/0/name", "78", 78),
    ] {
        let mut s = session(&bytes);
        s.set(&path(at), text).unwrap();
        let new = write(&s.doc, &bytes).unwrap();
        assert_eq!(new.len(), bytes.len());
        let differ: Vec<usize> = (0..new.len()).filter(|&i| new[i] != bytes[i]).collect();
        let (first, last) = (differ[0], differ[differ.len() - 1]);
        let found = (last.saturating_sub(3)..=first)
            .any(|start| new[start..start + 4] == stored.to_le_bytes());
        assert!(found, "{at}: {differ:?}");
        s.undo().unwrap();
        assert_eq!(write(&s.doc, &bytes).unwrap(), bytes, "{at}");
    }
}

#[test]
fn areas_are_added_copied_and_removed_and_undone() {
    let mut map = sample();
    map.respawns.push(map.respawns[0].clone());
    map.respawns[1].faction = 1;
    let bytes = svmap::write(&map);
    {
        let mut s = session(&bytes);
        let areas = path("monster_areas");
        // A new row is empty, a copy is the whole row with its monsters, also the fields nobody reads.
        assert_eq!(s.insert_row(&areas, Some(0), None).unwrap(), 0);
        assert_eq!(s.insert_row(&areas, None, Some(1)).unwrap(), 2);
        let respawns = path("respawn_areas");
        assert_eq!(s.insert_row(&respawns, None, Some(0)).unwrap(), 1);
        assert_eq!(s.insert_row(&respawns, None, None).unwrap(), 3);
        let now = map_of(&s.doc, &bytes).unwrap();
        let empty = svmap::MonsterArea {
            corners: [0.0; 6],
            monsters: vec![],
        };
        assert_eq!(
            now.areas,
            [empty, map.areas[0].clone(), map.areas[0].clone()]
        );
        assert_eq!(now.respawns[1], map.respawns[0]);
        assert_eq!(
            (now.respawns[3].unread, now.respawns[3].boxes.len()),
            (0, 0)
        );
        assert_eq!(cell(&s, "respawn_areas", 3, "unread"), "0");

        s.insert_row(&path("monster_areas/0/monsters"), None, None)
            .unwrap();
        s.set(&path("monster_areas/0/monsters/0/mob_id"), "12")
            .unwrap();
        // Any row goes, not only the last.
        s.remove_rows(&areas, &[1]).unwrap();
        s.remove_rows(&respawns, &[0, 2]).unwrap();
        let now = map_of(&s.doc, &bytes).unwrap();
        assert_eq!(now.areas[0].monsters, [(12, 0)]);
        assert_eq!(now.areas[1], map.areas[0]);
        assert_eq!(now.respawns.len(), 2);

        while s.undo().unwrap() {}
        assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    }
    // Portals are asked for by their row: only the last one goes.
    let mut s = session(&bytes);
    s.insert_row(&path("portals"), None, Some(0)).unwrap();
    assert!(s.insert_row(&path("portals"), Some(0), None).is_err());
    assert!(s.remove_rows(&path("portals"), &[0]).is_err());
    s.remove_rows(&path("portals"), &[1]).unwrap();
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
}

#[test]
fn a_new_row_gets_its_values_in_the_same_step_or_there_is_no_row() {
    let map = sample();
    let bytes = svmap::write(&map);
    let mut s = session(&bytes);
    let typed = |values: &[(&str, &str)]| -> Vec<FieldEdit> {
        let edit = |&(at, text): &(&str, &str)| FieldEdit {
            path: path(at),
            text: text.to_owned(),
        };
        values.iter().map(edit).collect()
    };
    let (areas, monsters) = (path("monster_areas"), path("monster_areas/0/monsters"));
    for bad in [
        typed(&[("x0", "3"), ("x1", "wide")]),
        typed(&[("x0", "3"), ("x0", "4")]),
    ] {
        assert!(s.insert_with(&areas, Some(1), Some(0), &bad).is_err());
        assert!(!s.can_undo() && !s.dirty());
        assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    }

    let beside = typed(&[("x0", "3"), ("x1", "4.5")]);
    assert_eq!(s.insert_with(&areas, Some(1), Some(0), &beside).unwrap(), 1);
    let wolf = typed(&[("mob_id", "12"), ("count", "1")]);
    let last = map.areas[0].monsters.len();
    assert_eq!(s.insert_with(&monsters, None, None, &wolf).unwrap(), last);
    let now = map_of(&s.doc, &bytes).unwrap();
    assert_eq!(
        (now.areas[1].corners[0], now.areas[1].corners[3]),
        (3.0, 4.5)
    );
    assert_eq!(now.areas[1].monsters, map.areas[0].monsters);
    assert_eq!(now.areas[0].monsters[last], (12, 1));
    assert_eq!(s.unsaved(), 2);

    s.undo().unwrap();
    s.undo().unwrap();
    assert!(!s.can_undo());
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    s.redo().unwrap();
    assert_eq!(map_of(&s.doc, &bytes).unwrap().areas[1], now.areas[1]);
}

#[test]
fn a_float_keeps_its_bits_when_its_neighbour_changes() {
    let mut map = sample();
    map.areas[0].corners[0] = -0.0;
    map.areas[0].corners[1] = f32::from_bits(0x7fc0_1234);
    let bytes = svmap::write(&map);
    let mut s = session(&bytes);
    s.set(&path("monster_areas/0/z0"), "2").unwrap();
    let corners = map_of(&s.doc, &bytes).unwrap().areas[0].corners;
    assert_eq!(corners[0].to_bits(), (-0.0f32).to_bits());
    assert_eq!(corners[1].to_bits(), 0x7fc0_1234);
    assert_eq!(corners[2], 2.0);
    // A copy too.
    s.insert_row(&path("monster_areas"), None, Some(0)).unwrap();
    let corners = map_of(&s.doc, &bytes).unwrap().areas[1].corners;
    assert_eq!(corners[0].to_bits(), (-0.0f32).to_bits());
    assert_eq!(corners[1].to_bits(), 0x7fc0_1234);
}

/// Every way to write into the first row of `list`, `key` one of its columns: each is refused with `why`.
fn nothing_goes_in(s: &mut Session, list: &str, key: &str, why: &str) {
    let at = path(list);
    let left = column(s, list, key);
    let cell_at = path(&format!("{list}/0/{key}"));
    let block = Block {
        top: 0,
        left,
        rows: 1,
        cols: 1,
    };
    let check = |what: &str, message: String| {
        assert!(message.contains(why), "{list}/{key}, {what}: {message}");
    };
    check("typing", refused(s, |s| s.set(&cell_at, "123")));
    check("batch", refused(s, |s| s.batch(&at, &[0], key, "=123")));
    check(
        "paste",
        refused(s, |s| s.paste_block(&at, "", &[], None, block, "123", &[])),
    );
    check(
        "clear",
        refused(s, |s| s.clear_block(&at, "", &[], None, block, &[])),
    );
    let over = RecordTarget::Over {
        spans: vec![Span { top: 0, rows: 1 }],
    };
    let records = format!("{key}\n123\n");
    check(
        "record paste",
        refused(s, |s| s.paste_records(&at, "", &[], None, &records, &over)),
    );
    let file = format!("#\t{key}\n0\t123\n");
    check("import", refused(s, |s| s.import_tsv(&at, &file)));
    let plan = s
        .import_plan(&at, &file, TableFormat::Tsv, None, None)
        .unwrap();
    assert_eq!(plan.changes, 0);
    check("import plan", plan.problems[0].message.clone());
    // The rows themselves.
    let new = RecordTarget::New { at: None };
    check(
        "paste as new",
        refused(s, |s| s.paste_records(&at, "", &[], None, &records, &new)),
    );
    check("insert", refused(s, |s| s.insert_row(&at, None, None)));
    check(
        "duplicate",
        refused(s, |s| s.insert_row(&at, None, Some(0))),
    );
    check("delete", refused(s, |s| s.remove_rows(&at, &[0])));
    // The file its own export gives changes nothing and is no problem.
    let same = s.export_tsv(&at, "", &[], None).unwrap();
    assert_eq!(s.import_tsv(&at, &same).unwrap(), 0);
    let view = s.view(&at, 0, 1, "", None, None).unwrap();
    assert!(!view.columns[left].editable && view.columns[left].note.starts_with(why));
    assert!(!view.rows[0].cells[left].editable);
}

#[test]
fn what_nobody_reads_is_locked_everywhere() {
    {
        let mut s = session(&svmap::write(&sample()));
        nothing_goes_in(&mut s, "objects", "c", "no map of the game has one");
        let unread = path("respawn_areas/0/unread");
        let why = refused(&mut s, |s| s.set(&unread, "1"));
        assert!(why.contains("the server never reads it"), "{why}");
    }
}

/// A row of these lists may have moved since the file was written, and nothing in a line says which row it is.
#[test]
fn an_import_never_lands_on_another_area() {
    let mut s = session(&svmap::write(&sample()));
    for list in [
        "monster_areas",
        "monster_areas/0/monsters",
        "npcs",
        "npcs/0/points",
        "respawn_areas",
        "respawn_areas/0/boxes",
        "named_areas",
    ] {
        let file = s.export_tsv(&path(list), "", &[], None).unwrap();
        let why = refused(&mut s, |s| s.import_tsv(&path(list), &file));
        assert!(why.contains("may have moved"), "{list}: {why}");
    }
    for list in ["portals", "ladders"] {
        let file = s.export_tsv(&path(list), "", &[], None).unwrap();
        assert_eq!(s.import_tsv(&path(list), &file).unwrap(), 0);
    }
}

/// A respawn area starts at row 0, and a rebirth position asks Map.ini first. The map a portal leads to has a level
/// limit too.
#[test]
fn notes_say_where_the_dead_and_the_low_go() {
    let s = session(&svmap::write(&sample()));
    let note = |list, key| {
        let view = s.view(&path(list), 0, 0, "", None, None).unwrap();
        view.columns[column(&s, list, key)].note.clone()
    };
    let faction = note("respawn_areas", "faction");
    assert!(faction.contains("or, when none fits, to the first row, whatever its faction"));
    assert!(faction.contains("Map.ini may send them elsewhere"));
    for key in ["min_level", "max_level"] {
        assert!(note("portals", key).contains("the map it leads to can have its own level limit"));
    }
    let first_row = "the dead go to the first row when no area fits them";
    let mut lists = map_rules().iter().flat_map(|r| r.rows);
    assert!(lists.any(|r| r.field == "respawn_areas" && r.referenced_by == first_row));
}

#[test]
fn numbers_out_of_range_are_refused() {
    let mut s = session(&svmap::write(&sample()));
    for (at, text) in [
        ("portals/0/max_level", "65536"),
        ("portals/0/min_level", "-1"),
        ("named_areas/0/b1", "256"),
        ("monster_areas/0/monsters/0/count", "4294967296"),
        ("monster_areas/0/monsters/0/mob_id", "2147483648"),
    ] {
        refused(&mut s, |s| s.set(&path(at), text));
    }
}

#[test]
fn lists_show_what_is_in_them() {
    let mut map = sample();
    map.areas[0].monsters = vec![(12, 8), (13, 3)];
    map.areas.push(map.areas[0].clone());
    map.areas[1].monsters = vec![(13, 1), (14, 1), (15, 1), (16, 2), (99, 4), (-1, 0)];
    map.areas.push(map.areas[0].clone());
    map.areas[2].monsters.clear();
    map.npcs[0].points[0] = [577.6, 0.0, 1762.2, 1.5];
    map.npcs[0].points.push([1.0; 4]);
    map.npcs[1].points = vec![[577.6, 0.0, 1762.2, f32::NAN]];
    let s = session(&svmap::write(&map));
    let monsters =
        |row, names: &dyn LabelSource| label(&s, "monster_areas", row, "monsters", names);
    assert_eq!(monsters(0, &Names), "Wolf x8, Larva x3");
    // Every name, or a filter would miss the fourth monster.
    assert_eq!(
        monsters(1, &Names),
        "Larva x1, Bat x1, Crow x1, Boar x2, 99 x4, -1 x0"
    );
    assert_eq!(monsters(2, &Names), "");
    assert_eq!(monsters(0, &Nothing), "12 x8, 13 x3");
    let found = |filter| -> Vec<usize> {
        let rows = rows(&s, "monster_areas", filter, &Names);
        rows.iter().map(|r| r.index).collect()
    };
    assert_eq!(found("wolf"), [0]);
    assert_eq!(found("boar"), [1]);
    assert_eq!(found("larva"), [0, 1]);
    let state = |row: usize| {
        let cell = &rows(&s, "monster_areas", "", &Names)[row].cells[0];
        cell.label_state
    };
    assert_eq!(state(0), Some(LabelState::Resolved));
    assert_eq!(state(1), Some(LabelState::Unresolved));

    assert_eq!(
        label(&s, "npcs", 0, "points", &Names),
        "577, 1762 (3 points)"
    );
    assert_eq!(label(&s, "npcs", 1, "points", &Names), "577, 1762");
    assert_eq!(label(&s, "npcs", 0, "id", &Names), "Guard");
    assert_eq!(label(&s, "npcs/0/points", 0, "angle", &Nothing), "274°");
    assert_eq!(label(&s, "npcs/0/points", 1, "angle", &Nothing), "0°");
    assert_eq!(label(&s, "npcs/1/points", 0, "angle", &Nothing), "");
    assert_eq!(label(&s, "portals", 0, "map", &Names), "Port");
    assert_eq!(label(&s, "portals", 0, "max_level", &Nothing), "read as 70");
    assert_eq!(label(&s, "portals", 0, "min_level", &Nothing), "");
    assert_eq!(
        label(&s, "monster_areas/0/monsters", 0, "mob_id", &Names),
        "Wolf"
    );
    // One row as a record.
    let view = s.view(&path("portals/0"), 0, 50, "", None, Some(&Nothing));
    let rows = view.unwrap().rows;
    let level = rows
        .iter()
        .find(|r| r.step == Step::Field("max_level".to_owned()));
    assert_eq!(level.unwrap().cells[0].label.as_deref(), Some("read as 70"));
}

/// Types another value into every column of the row `at` that takes one, and into a row of each list in it.
fn change_row(s: &mut Session, list: &str, row: usize) -> usize {
    let mut changed = 0;
    let view = s.view(&path(list), row, 1, "", None, None).unwrap();
    for (c, now) in view.columns.iter().zip(&view.rows[0].cells) {
        let at = format!("{list}/{row}/{}", c.key);
        if c.kind == CellKind::List {
            s.insert_row(&path(&at), None, None).unwrap();
            changed += change_row(s, &at, 0);
        } else if c.editable {
            let values = match c.kind {
                CellKind::Float => ["12.25", "12.5"],
                _ => ["7", "8"],
            };
            let new = values[usize::from(now.text == values[0])];
            s.set(&path(&at), new).unwrap();
            assert_eq!(cell(s, list, row, &c.key), new, "{at}");
            changed += 1;
        }
    }
    changed
}

/// `bytes` with every field that takes a value changed once, and a row added and another removed in every list.
pub(crate) fn changed_everywhere(bytes: &[u8]) -> Vec<u8> {
    let mut s = session(bytes);
    let mut changed = 0;
    for list in [
        "monster_areas",
        "npcs",
        "portals",
        "respawn_areas",
        "ladders",
        "named_areas",
    ] {
        let at = path(list);
        // Two rows more than the file has: one to change when it has none, one to remove.
        s.insert_row(&at, None, None).unwrap();
        s.insert_row(&at, None, Some(0)).unwrap();
        changed += change_row(&mut s, list, 0);
        let last = s.view(&at, 0, 0, "", None, None).unwrap().count - 1;
        s.remove_rows(&at, &[last]).unwrap();
    }
    assert_eq!(changed, 8 + 6 + 10 + 7 + 3 + 10);
    let new = write(&s.doc, bytes).unwrap();
    while s.undo().unwrap() {}
    assert_eq!(write(&s.doc, bytes).unwrap(), bytes);
    new
}

#[test]
fn every_field_changes_and_undoes() {
    let new = svmap::read(&changed_everywhere(&svmap::write(&sample()))).unwrap();
    assert_eq!(new.areas[0].corners, [12.25; 6]);
    assert_eq!(new.areas[0].monsters[0], (7, 7));
    assert_eq!(new.npcs[0].points[0], [12.25; 4]);
    assert_eq!((new.npcs[0].kind, new.npcs[0].id), (7, 7));
    assert_eq!((new.portals[0].map, new.portals[0].to), (7, [12.25; 3]));
    assert_eq!(new.respawns[0].boxes[0], [12.25; 6]);
    assert_eq!(new.respawns[0].unread, 0xdead_beef);
    assert_eq!(
        (new.named[0].b1, new.named[0].b2, new.named[0].w),
        (7, 7, 7)
    );
}

#[test]
fn a_session_takes_a_document_kept_elsewhere_as_a_new_revision_without_history() {
    let bytes = svmap::write(&sample());
    let mut s = session(&bytes);
    s.set(&path("monster_areas/0/x0"), "2").unwrap();
    let revision = s.revision();
    let mut map = sample();
    map.areas[0].corners[0] = 9.0;
    s.replace(open(&svmap::write(&map)).unwrap());
    assert!(s.revision() > revision);
    assert!(!s.dirty() && !s.can_undo() && !s.can_redo());
    // As bytes: the sample's ladder has a NaN.
    assert_eq!(write(&s.doc, &bytes).unwrap(), svmap::write(&map));
}

/// The save's last look ([`verify`]): the map's own file passes; one cut short anywhere, one with bytes added, and one
/// with any single byte changed are each refused, and so is the file of the map as it was before the edit.
#[test]
fn a_file_to_save_that_is_cut_longer_or_has_a_byte_changed_is_refused() {
    let bytes = svmap::write(&sample());
    let mut s = session(&bytes);
    s.set(&path("monster_areas/0/monsters/0/count"), "7")
        .unwrap();
    let good = write(&s.doc, &bytes).unwrap();
    verify(&s.doc, &bytes, &good).unwrap();

    for cut in 0..good.len() {
        let why = verify(&s.doc, &bytes, &good[..cut])
            .unwrap_err()
            .to_string();
        assert!(
            why.contains("does not read as a server map"),
            "{cut}: {why}"
        );
    }
    for more in [&[0u8][..], &[0, 0, 0, 0], &good] {
        let longer = [&good[..], more].concat();
        let why = verify(&s.doc, &bytes, &longer).unwrap_err().to_string();
        assert!(why.contains("does not read as a server map"), "{why}");
    }
    // Every byte in turn, one bit changed: whether the file still reads or not, it is not saved.
    for at in 0..good.len() {
        let mut damaged = good.clone();
        damaged[at] ^= 0x10;
        let why = verify(&s.doc, &bytes, &damaged).unwrap_err().to_string();
        let said = why.contains("does not read as a server map")
            || why.contains(&format!("differs from byte {at} on"));
        assert!(said, "{at}: {why}");
    }
    // The file as it was opened is another map than the edited one.
    let why = verify(&s.doc, &bytes, &bytes).unwrap_err().to_string();
    assert!(why.contains("is not the map as it was edited"), "{why}");
}

/// A spawn put in is looked at by itself, apart from the ones the file had: it holds what was typed and nothing
/// else, each area the file had is byte for byte what it was, and so is every other list.
#[test]
fn a_new_spawn_is_checked_apart_from_the_ones_the_file_had() {
    let old = sample();
    let bytes = svmap::write(&old);
    let mut s = session(&bytes);
    let at = s.insert_row(&path("monster_areas"), None, None).unwrap();
    assert_eq!(
        at,
        old.areas.len(),
        "after the last: no area gets another number"
    );
    for (key, value) in [
        ("x0", "10"),
        ("y0", "1.5"),
        ("z0", "20"),
        ("x1", "30"),
        ("y1", "4"),
        ("z1", "44"),
    ] {
        s.set(&path(&format!("monster_areas/{at}/{key}")), value)
            .unwrap();
    }
    let monsters = path(&format!("monster_areas/{at}/monsters"));
    s.insert_row(&monsters, None, None).unwrap();
    s.set(
        &path(&format!("monster_areas/{at}/monsters/0/mob_id")),
        "12",
    )
    .unwrap();
    s.set(&path(&format!("monster_areas/{at}/monsters/0/count")), "3")
        .unwrap();

    let saved = write(&s.doc, &bytes).unwrap();
    verify(&s.doc, &bytes, &saved).unwrap();
    let now = svmap::read(&saved).unwrap();
    // The new one, by itself.
    let new = &now.areas[at];
    assert_eq!(new.corners, [10.0, 1.5, 20.0, 30.0, 4.0, 44.0]);
    assert_eq!(new.monsters, [(12, 3)]);
    // The ones the file had, each as bytes: a float is kept by its bits.
    assert_eq!(now.areas.len(), old.areas.len() + 1);
    let bits = |a: &svmap::MonsterArea| (a.corners.map(f32::to_bits), a.monsters.clone());
    for (was, is) in old.areas.iter().zip(&now.areas) {
        assert_eq!(bits(was), bits(is));
    }
    // Everything else of the file: the same bytes once the new area is taken out again.
    let mut without = now.clone();
    without.areas.pop();
    assert_eq!(svmap::write(&without), bytes);
}
