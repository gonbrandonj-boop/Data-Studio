//! The proof of an edit, on synthetic files: each edit the writer makes is proven against the file before it, and
//! the same file with one more byte changed is not.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::ground::{Area, set_heights_in, set_slots_in};
use super::proof::{Accounted, Added, Allowed, accounted, prove};
use super::tests::field;
use super::*;

const FIELD: Form = Form::World { episode8: false };

fn refused(before: &[u8], after: &[u8], allowed: &Allowed) -> String {
    prove(FIELD, before, after, allowed)
        .unwrap_err()
        .to_string()
}

fn cell(list: &str, row: usize, column: &str, holds: Option<Vec<u8>>) -> Allowed {
    let mut a = Allowed::default();
    a.rows(list).cells.push((row, column.to_owned(), holds));
    a
}

#[test]
fn every_byte_of_a_file_is_in_one_part_and_an_unchanged_file_proves() {
    for episode8 in [false, true] {
        let bytes = field(episode8);
        let form = Form::World { episode8 };
        let Accounted {
            rows,
            names,
            between,
        } = accounted(form, &bytes).unwrap();
        // Three buildings, a tree, a moving building, an effect, an object, a music zone, a sound zone, a sound, a
        // portal, three spawn records, an area, an NPC, the fog colour and the fog.
        assert_eq!(rows, 18, "episode8 {episode8}");
        // Two buildings, a tree, a MANI, an object, a music, a sound, the water and three sky names.
        assert_eq!(names, 11);
        assert!(between > 0 && between < bytes.len());
        prove(form, &bytes, &bytes, &Allowed::default()).unwrap();
    }
    // A file the reader refuses is not accounted for.
    assert!(accounted(FIELD, &field(false)[..900]).is_err());
}

#[test]
fn a_value_set_proves_only_where_the_edit_owns_it_and_holds_what_was_typed() {
    let before = field(false);
    let mut after = before.clone();
    assert!(
        set_cells(
            FIELD,
            &mut after,
            "place0",
            1,
            &[("x", Value::Number("7.5"))]
        )
        .unwrap()
    );
    let typed = 7.5f32.to_le_bytes().to_vec();
    prove(
        FIELD,
        &before,
        &after,
        &cell("place0", 1, "x", Some(typed.clone())),
    )
    .unwrap();
    prove(FIELD, &before, &after, &cell("place0", 1, "x", None)).unwrap();
    // Not owned at all; owned in another row; owned in another column; not the value typed.
    let words = refused(&before, &after, &Allowed::default());
    assert!(
        words.contains("row 2 of Buildings") && words.contains("does not own it"),
        "{words}"
    );
    assert!(refused(&before, &after, &cell("place0", 0, "x", None)).contains("row 2 of"));
    assert!(
        refused(&before, &after, &cell("place0", 1, "y", None))
            .contains("changed, and the edit does not own it")
    );
    let other = 7.25f32.to_le_bytes().to_vec();
    let words = refused(&before, &after, &cell("place0", 1, "x", Some(other)));
    assert!(
        words.contains("X does not hold the value the edit set"),
        "{words}"
    );
    // A value the edit says it set, in a file where it was not set.
    let words = refused(&before, &before, &cell("place0", 1, "x", Some(typed)));
    assert!(words.contains("does not hold the value"), "{words}");
    // A text is proven to its end.
    let mut named = before.clone();
    assert!(
        set_cells(
            FIELD,
            &mut named,
            "areas",
            0,
            &[("name", Value::Text(b"Port"))]
        )
        .unwrap()
    );
    prove(
        FIELD,
        &before,
        &named,
        &cell("areas", 0, "name", Some(b"Port".to_vec())),
    )
    .unwrap();
    assert!(
        refused(
            &before,
            &named,
            &cell("areas", 0, "name", Some(b"Town".to_vec()))
        )
        .contains("Name does not hold")
    );
}

#[test]
fn bytes_no_list_names_and_bytes_a_row_holds_past_its_columns_are_never_an_edits() {
    let before = field(false);
    let m = map(FIELD, &before).unwrap();
    // The effect file's name before the effects, the 12 bytes after them, a 28-byte record, the first colour.
    let effects = m.list("effects").unwrap();
    let between = [
        effects.count_at - 200,
        effects.ends[0] + 5,
        m.list("portals").unwrap().count_at - 9,
        m.list("fogColour").unwrap().rows[0] - 20,
    ];
    let all = {
        let mut a = Allowed {
            heights: true,
            slots: true,
            layers: true,
            ..Allowed::default()
        };
        for l in &m.lists {
            let rows = a.rows(l.key);
            rows.columns = l.columns.iter().map(|c| c.key.to_owned()).collect();
        }
        for l in &m.names {
            a.names(l.key).changed = (0..l.slots.len()).map(|i| (i, None)).collect();
        }
        a
    };
    prove(FIELD, &before, &before, &all).unwrap();
    for at in between {
        let mut after = before.clone();
        after[at] ^= 0x40;
        if map(FIELD, &after).is_err() {
            panic!("byte {at} is one the reader checks: pick another");
        }
        let words = refused(&before, &after, &all);
        assert!(
            words.contains("a byte the studio does not read changed"),
            "{at}: {words}"
        );
    }
    // An NPC's bytes 20 to 23, a patrol point, and the 256 bytes of a portal the reader passes over: in the row, and
    // owned by no column.
    let (npc, portal) = (
        m.list("npcs").unwrap().rows[0],
        m.list("portals").unwrap().rows[0],
    );
    for (at, list) in [
        (npc + 21, "NPCs"),
        (npc + 30, "NPCs"),
        (portal + 300, "Portals"),
    ] {
        let mut after = before.clone();
        after[at] ^= 0x40;
        let words = refused(&before, &after, &all);
        assert!(
            words.contains(&format!("row 1 of {list}")) && words.contains("does not own it"),
            "{at}: {words}"
        );
    }
}

/// The 40 bytes of a place of file `file` at `place`.
fn place_row(file: u32, place: [f32; 9]) -> Vec<u8> {
    let mut row = file.to_le_bytes().to_vec();
    place.iter().for_each(|v| row.extend(v.to_le_bytes()));
    row
}

/// A row the edit says whole.
fn whole(row: Vec<u8>) -> Added {
    Added {
        cells: Vec::new(),
        rest: Some(row),
    }
}

#[test]
fn rows_added_and_taken_out_keep_every_other_row_as_it_was() {
    let before = field(false);
    // A place of a file the list holds: one row after the last, and no name.
    let at = [3.0, 0.0, 3.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let mut after = before.clone();
    let (file, new) = add_place(false, &mut after, "place0", b"tower.smod", at).unwrap();
    assert!(!new);
    let mut one = Allowed::default();
    one.rows("place0")
        .added
        .push(whole(place_row(file as u32, at)));
    prove(FIELD, &before, &after, &one).unwrap();
    // Of a new file: one row, and its name after the last.
    let there = [5.0, 0.0, 5.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let mut newer = after.clone();
    let (file, new) = add_place(false, &mut newer, "place0", b"well.smod", there).unwrap();
    assert!(new);
    let mut named = Allowed::default();
    named
        .rows("place0")
        .added
        .push(whole(place_row(file as u32, there)));
    named.names("place0").added.push(b"well.smod".to_vec());
    prove(FIELD, &after, &newer, &named).unwrap();
    assert!(
        refused(&before, &after, &Allowed::default())
            .contains("Buildings holds 4 rows after the edit: 3 were meant")
    );
    assert!(refused(&before, &newer, &one).contains("holds 5 rows after the edit: 4 were meant"));
    let mut rows_only = Allowed::default();
    rows_only
        .rows("place0")
        .added
        .push(whole(place_row(file as u32, there)));
    assert!(
        refused(&after, &newer, &rows_only)
            .contains("holds 3 names after the edit and held 2: 2 were meant")
    );
    // A name the edit did not need is not proven either: the count is exact.
    let mut needless = one.clone();
    needless.names("place0").added.push(b"tower.smod".to_vec());
    let words = refused(&before, &after, &needless);
    assert!(
        words.contains("holds 2 names after the edit and held 2: 3 were meant"),
        "{words}"
    );
    // A row added with an older row changed under it is not proven.
    let mut tampered = after.clone();
    let first = map(FIELD, &tampered).unwrap().list("place0").unwrap().rows[0];
    tampered[first + 8] ^= 1;
    assert!(refused(&before, &tampered, &one).contains("row 1 of Buildings"));

    // A row taken out: exactly the row the edit names goes, and the others stay in order, each with every byte.
    let mut fewer = before.clone();
    remove_place(false, &mut fewer, "place0", 1).unwrap();
    let gone = |rows: &[usize]| {
        let mut a = Allowed::default();
        a.rows("place0").gone = rows.to_vec();
        a
    };
    prove(FIELD, &before, &fewer, &gone(&[1])).unwrap();
    assert!(
        refused(&before, &fewer, &Allowed::default())
            .contains("holds 2 rows after the edit: 3 were meant")
    );
    // Another row than the one meant; two where one was meant; none where one was meant; a row the list has not.
    let words = refused(&before, &fewer, &gone(&[0]));
    assert!(
        words.contains("row 2 of Buildings") && words.contains("does not own it"),
        "{words}"
    );
    assert!(
        refused(&before, &fewer, &gone(&[0, 1]))
            .contains("holds 2 rows after the edit: 1 were meant")
    );
    assert!(
        refused(&before, &before, &gone(&[1]))
            .contains("holds 3 rows after the edit: 2 were meant")
    );
    assert!(
        refused(&before, &fewer, &gone(&[7]))
            .contains("takes row 8 out of Buildings, which held 3 rows")
    );
    let mut tampered = fewer.clone();
    let last = map(FIELD, &tampered).unwrap().list("place0").unwrap().rows[1];
    tampered[last + 8] ^= 1;
    let words = refused(&before, &tampered, &gone(&[1]));
    assert!(
        words.contains("row 3 of Buildings") && words.contains("does not own it"),
        "{words}"
    );
    // Taking a file out takes its places and, for a building, its moving buildings; its name only when it is last.
    let naming = |bytes: &[u8], list: &str, file: u32| -> Vec<usize> {
        let m = map(FIELD, bytes).unwrap();
        let rows = &m.list(list).unwrap().rows;
        (0..rows.len())
            .filter(|&i| read_u32(bytes, rows[i]) == file as usize)
            .collect()
    };
    let file = |at: u32, last: bool| {
        let mut a = Allowed::default();
        a.rows("place0").gone = naming(&before, "place0", at);
        a.rows("mani").gone = naming(&before, "mani", at);
        a.names("place0").last_removed = last;
        a
    };
    let mut without = before.clone();
    delete_file(false, &mut without, "place0", 1).unwrap();
    prove(FIELD, &before, &without, &file(1, true)).unwrap();
    let mut first = before.clone();
    delete_file(false, &mut first, "place0", 0).unwrap();
    prove(FIELD, &before, &first, &file(0, false)).unwrap();
    // The rows of another file, or the name where it was meant to stay, are not what the edit took.
    assert!(prove(FIELD, &before, &first, &file(1, true)).is_err());
    assert!(
        refused(&before, &first, &file(0, true))
            .contains("holds 2 names after the edit and held 2: 1 were meant")
    );
    assert!(
        refused(&before, &first, &gone(&naming(&before, "place0", 0)))
            .contains("Moving buildings holds 0 rows")
    );
}

#[test]
fn a_row_and_a_name_an_edit_adds_hold_what_it_set() {
    let before = field(false);
    let at = [5.0, 1.0, 6.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    let mut after = before.clone();
    let (file, _) = add_place(false, &mut after, "place0", b"well.smod", at).unwrap();
    let with = |row: Added, name: &[u8]| {
        let mut a = Allowed::default();
        a.rows("place0").added.push(row);
        a.names("place0").added.push(name.to_vec());
        a
    };
    prove(
        FIELD,
        &before,
        &after,
        &with(whole(place_row(file as u32, at)), b"well.smod"),
    )
    .unwrap();
    // Another place; another file; another name; a row of another length.
    let mut other = at;
    other[2] = 6.5;
    let words = refused(
        &before,
        &after,
        &with(whole(place_row(file as u32, other)), b"well.smod"),
    );
    assert!(
        words.contains(
            "row 4 of Buildings, which the edit added: its byte 14 is not what the edit meant"
        ),
        "{words}"
    );
    let words = refused(
        &before,
        &after,
        &with(whole(place_row(0, at)), b"well.smod"),
    );
    assert!(
        words.contains("which the edit added: its byte 0"),
        "{words}"
    );
    let words = refused(
        &before,
        &after,
        &with(whole(place_row(file as u32, at)), b"wall.smod"),
    );
    assert!(
        words.contains("name 3 of Buildings, which the edit added, does not hold the name it set"),
        "{words}"
    );
    let words = refused(&before, &after, &with(whole(vec![0; 44]), b"well.smod"));
    assert!(
        words.contains("is 40 bytes, and the edit meant a row of 44"),
        "{words}"
    );
    // Said by its values alone: each holds what was set, one the edit does not say (a height the ground gives) is
    // any, and a value it never named is the whole row's.
    let cells = |x: f32, y: Option<f32>| Added {
        cells: vec![
            (
                "file".to_owned(),
                Some((file as u32).to_le_bytes().to_vec()),
            ),
            ("x".to_owned(), Some(x.to_le_bytes().to_vec())),
            ("y".to_owned(), y.map(|y| y.to_le_bytes().to_vec())),
        ],
        rest: None,
    };
    prove(
        FIELD,
        &before,
        &after,
        &with(cells(5.0, None), b"well.smod"),
    )
    .unwrap();
    prove(
        FIELD,
        &before,
        &after,
        &with(cells(5.0, Some(1.0)), b"well.smod"),
    )
    .unwrap();
    assert!(
        refused(&before, &after, &with(cells(5.5, None), b"well.smod"))
            .contains("X does not hold the value the edit set")
    );
    assert!(
        refused(&before, &after, &with(cells(5.0, Some(2.0)), b"well.smod"))
            .contains("Y does not hold the value")
    );
    let mut both = cells(5.0, None);
    both.rest = Some(place_row(file as u32, [0.0; 9]));
    assert!(
        refused(&before, &after, &with(both, b"well.smod"))
            .contains("its byte 14 is not what the edit meant")
    );
    // A name that is not alone in its 256 bytes is not the name the edit added.
    let mut dirty = after.clone();
    let slot = map(FIELD, &dirty)
        .unwrap()
        .name_list("place0")
        .unwrap()
        .slots[2];
    dirty[slot + 200] = b'x';
    if map(FIELD, &dirty).is_ok() {
        let words = refused(
            &before,
            &dirty,
            &with(whole(place_row(file as u32, at)), b"well.smod"),
        );
        assert!(
            words.contains("which the edit added, does not hold the name it set"),
            "{words}"
        );
    }
}

#[test]
fn a_name_the_ground_and_a_file_index_change_only_when_the_edit_owns_them() {
    let before = field(false);
    let mut after = before.clone();
    rename(false, &mut after, "place0", 1, b"keep.smod").unwrap();
    let mut named = Allowed::default();
    named
        .names("place0")
        .changed
        .push((1, Some(b"keep.smod".to_vec())));
    prove(FIELD, &before, &after, &named).unwrap();
    assert!(refused(&before, &after, &Allowed::default()).contains("name 2 of Buildings changed"));
    let mut wrong = Allowed::default();
    wrong
        .names("place0")
        .changed
        .push((1, Some(b"tower.smod".to_vec())));
    assert!(refused(&before, &after, &wrong).contains("does not hold the name the edit set"));

    let all = Area::of(3, 0, 0, 3, 9).unwrap();
    let mut raised = before.clone();
    assert!(set_heights_in(false, &mut raised, all, &[500; 9]).unwrap());
    let ground = |heights, slots| Allowed {
        heights,
        slots,
        ..Allowed::default()
    };
    prove(FIELD, &before, &raised, &ground(true, false)).unwrap();
    assert!(
        refused(&before, &raised, &ground(false, true)).contains("the field's heights changed")
    );
    // A slot painted where the field has no second texture is refused by the writer; with one it is the slots' edit.
    let mut painted = before.clone();
    assert!(!set_slots_in(false, &mut painted, all, &[0; 9]).unwrap());
    let m = map(FIELD, &painted).unwrap();
    let h = m.heights.unwrap();
    painted[h.at + h.side * h.side * 2] = 0;
    prove(FIELD, &before, &painted, &Allowed::default()).unwrap();

    // A row made to name a file past the end of its names, where none did: the reader checks no placement's index.
    let mut lost = before.clone();
    let row = m.list("place2").unwrap().rows[0];
    lost[row] = 9;
    let words = refused(&before, &lost, &cell("place2", 0, "file", None));
    assert!(
        words.starts_with("1 of the rows of ")
            && words.contains("name a file past the end of their names; 0 did"),
        "{words}"
    );
}
