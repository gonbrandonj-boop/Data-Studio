//! A copy shown before it is made (clone_preview.rs): what is shown is what Create writes, and showing it changes
//! nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::create_tests::{item_file, monster_file, open, skill_file};
use super::{FieldEdit, NewRowFrom, RowsEdit};
use crate::tables::{GridView, Session, Step};

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn typed(field: &str, text: &str) -> FieldEdit {
    FieldEdit {
        path: vec![f(field)],
        text: text.to_owned(),
    }
}

fn all(s: &Session, list: &[Step]) -> GridView {
    s.view(list, 0, 1000, "", None, None).unwrap()
}

fn cell(v: &GridView, row: usize, key: &str) -> String {
    let at = (v.columns.iter().position(|c| c.key == key)).unwrap();
    v.rows[row].cells[at].text.clone()
}

/// Every cell of every row, to hold a table to "nothing changed".
fn cells(s: &Session, list: &[Step]) -> Vec<Vec<String>> {
    let rows = all(s, list).rows.into_iter();
    rows.map(|r| r.cells.into_iter().map(|c| c.text).collect())
        .collect()
}

#[test]
fn an_items_copy_is_shown_as_create_writes_it_and_showing_it_changes_nothing() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let (before, revision) = (cells(&s, &items), s.revision());
    let level = typed("required_level", "77");
    let shown = s
        .clone_preview(
            &items,
            Some(1 << 8),
            None,
            0,
            " Long Sword ",
            std::slice::from_ref(&level),
        )
        .unwrap();
    // Nothing of it is in the table: no row, no undo step, no revision.
    assert_eq!(cells(&s, &items), before);
    assert_eq!(
        (s.revision(), s.can_undo(), s.dirty()),
        (revision, false, false)
    );
    // The next free id of the type, and every value that is not the copied row's: its key and the two values that
    // repeat it, its name, and the value typed for it.
    assert_eq!((shown.id, shown.at), (1 << 8 | 4, 2));
    let said = |column: &str| {
        let c = (shown.changes.iter().find(|c| c.column == column))
            .unwrap_or_else(|| panic!("{column} is not told: {:?}", shown.changes));
        assert_eq!(c.inside, None);
        (c.before.clone(), c.after.clone())
    };
    assert_eq!(said("key"), ("257".to_owned(), "260".to_owned()));
    assert_eq!(said("record09"), ("1".to_owned(), "4".to_owned()));
    assert_eq!(
        said("name_text"),
        ("Short Sword".to_owned(), "Long Sword".to_owned())
    );
    assert_eq!(said("required_level").1, "77");
    assert!(shown.copied > shown.changes.len(), "{}", shown.copied);
    assert_eq!((shown.same_name.len(), shown.named_so), (0, 0));

    // Create then writes exactly those values: every other one is the copied row's.
    let at = s
        .create_row_with(
            &items,
            Some(1 << 8),
            None,
            Some(0),
            " Long Sword ",
            std::slice::from_ref(&level),
        )
        .unwrap();
    assert_eq!(at, shown.at);
    let v = all(&s, &items);
    for (c, column) in v.columns.iter().enumerate() {
        let (from, made) = (&v.rows[0].cells[c].text, &v.rows[at].cells[c].text);
        match shown.changes.iter().find(|x| x.column == column.key) {
            Some(change) => assert_eq!((from, made), (&change.before, &change.after)),
            None => assert_eq!(from, made, "{}", column.key),
        }
    }
    // One undo step for the row, its name and the typed value.
    assert!(s.undo().unwrap());
    assert_eq!(cells(&s, &items), before);
    assert!(!s.can_undo());
}

#[test]
fn a_copy_that_create_would_refuse_is_refused_with_the_same_words_and_nothing_stays() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let before = cells(&s, &items);
    let show = |s: &mut Session, key: Option<u64>, name: &str, edits: &[FieldEdit]| {
        let refused = s
            .clone_preview(&items, Some(1 << 8), key, 0, name, edits)
            .unwrap_err()
            .to_string();
        let made = s
            .create_row_with(&items, Some(1 << 8), key, Some(0), name, edits)
            .unwrap_err()
            .to_string();
        assert_eq!(refused, made);
        refused
    };
    assert!(show(&mut s, None, "  ", &[]).contains("give it a name"));
    assert!(show(&mut s, Some(1 << 8 | 3), "Copy", &[]).contains("exists already"));
    // A value that says which row it is, one given twice (the name is the copy's name), one that is no number.
    assert!(show(&mut s, None, "Copy", &[typed("key", "999")]).contains("identifies the row"));
    assert!(show(&mut s, None, "Copy", &[typed("name_text", "Other")]).contains("given twice"));
    show(&mut s, None, "Copy", &[typed("required_level", "many")]);
    // A row of another type is not one to copy here.
    let other = s.clone_preview(&items, Some(1 << 8), None, 2, "Copy", &[]);
    assert!(other.unwrap_err().to_string().contains("of its own type"));
    assert_eq!(cells(&s, &items), before);
    assert!(!s.can_undo() && !s.dirty());

    // A name another row has already is told, not refused: names are not what the game finds an item by.
    let shown = s
        .clone_preview(&items, Some(1 << 8), None, 0, "axe", &[])
        .unwrap();
    assert_eq!(shown.named_so, 1);
    assert_eq!(shown.same_name[0].key, 1 << 8 | 3);
    assert_eq!(shown.same_name[0].name.as_deref(), Some("Axe"));
}

#[test]
fn a_skills_copy_tells_every_levels_new_name_and_a_monsters_its_id() {
    let (mut s, _, _) = open("Skill.SData", &skill_file());
    let skills = [f("skills")];
    let count = all(&s, &skills).count;
    let shown = s
        .clone_preview(&skills, None, None, 0, "Fire Storm", &[])
        .unwrap();
    assert_eq!((shown.id, shown.at), (count as u64 + 1, count));
    let levels: Vec<_> = (shown.changes.iter())
        .filter(|c| c.inside.is_some() && c.column == "name")
        .collect();
    assert!(!levels.is_empty(), "{:?}", shown.changes);
    assert!(levels.iter().all(|c| c.after.starts_with("Fire Storm")));
    assert_eq!(all(&s, &skills).count, count);
    assert!(!s.can_undo());

    let (mut m, _, _) = open("Monster.SData", &monster_file());
    let monsters = [f("monsters")];
    let count = all(&m, &monsters).count;
    let shown = m
        .clone_preview(&monsters, None, None, 1, "Elder Wolf", &[])
        .unwrap();
    assert_eq!((shown.id, shown.at), (count as u64, count));
    assert!(shown.changes.iter().any(|c| c.after == "Elder Wolf"));
    assert_eq!(all(&m, &monsters).count, count);
}

#[test]
fn a_table_is_put_back_as_it_was_when_another_table_refuses_a_shared_action() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    // A step, undone: the redo step and the saved state are what a refused action must leave.
    s.set_fields(
        &[f("items"), Step::Index(0)],
        &[typed("required_level", "9")],
    )
    .unwrap();
    assert!(s.undo().unwrap());
    let before = cells(&s, &items);
    let then = s.steps_now(2);
    s.create_row(&items, Some(1 << 8), None, Some(0), "Copy")
        .unwrap();
    s.edit_rows(&[RowsEdit::Set {
        row: vec![f("items"), Step::Index(0)],
        edits: vec![typed("required_level", "11")],
    }])
    .unwrap();
    assert!(!s.can_redo());
    s.back_to(then);
    assert_eq!(cells(&s, &items), before);
    assert!(!s.can_undo() && s.can_redo() && !s.dirty());
    assert!(s.redo().unwrap());
    assert_eq!(cell(&all(&s, &items), 0, "required_level"), "9");
}

#[test]
fn a_copy_over_a_row_is_shown_as_it_is_written_and_showing_it_leaves_no_trace() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    // A step, undone: the redo step is what a preview must leave too.
    let sword = [f("items"), Step::Index(0)];
    s.set_fields(&sword, &[typed("required_level", "9")])
        .unwrap();
    assert!(s.undo().unwrap());
    let before = cells(&s, &items);
    let counted = (s.revision(), s.shape());
    let axe = (1, 1 << 8 | 3);

    let level = [typed("required_level", "60")];
    // The name's outer spaces are not the copy's, shown or written.
    let shown = (s.clone_over_preview(&items, 0, axe, " Short Sword ", &level)).unwrap();
    assert_eq!((shown.id, shown.at), (1 << 8 | 3, 1));
    // The Axe's own level and name go: every value of the row but its number is the copy's.
    assert!(
        shown.replaced.is_some_and(|n| n >= 2),
        "{:?}",
        shown.replaced
    );
    // The copied row has this name; the row written over is not counted, whatever it was named.
    assert_eq!(shown.named_so, 1);
    let said = |column: &str| {
        let of = shown.changes.iter().find(|c| c.column == column);
        of.map(|c| (c.before.as_str(), c.after.as_str()))
    };
    assert_eq!(said("required_level"), Some(("5", "60")));
    assert_eq!(said("key"), Some(("257", "259")));
    assert_eq!(said("name_text"), None, "the name typed is the original's");
    assert_eq!(cells(&s, &items), before);
    assert_eq!((s.revision(), s.shape()), counted, "it counts as it did");
    assert!(!s.can_undo() && s.can_redo() && !s.dirty());

    // What is shown is what is written, in one undo step.
    s.copy_over_with(&items, 0, axe.0, axe.1, " Short Sword ", &level)
        .unwrap();
    let made = all(&s, &items);
    for change in shown.changes.iter().filter(|c| c.inside.is_none()) {
        assert_eq!(
            cell(&made, 1, &change.column),
            change.after,
            "{}",
            change.column
        );
    }
    assert_eq!(cell(&made, 1, "name_text"), "Short Sword");
    assert!(s.undo().unwrap());
    assert_eq!(cells(&s, &items), before);
    assert!(!s.can_undo(), "the copy and its typed value were one step");
}

#[test]
fn a_copy_over_a_row_with_a_refused_value_changes_nothing_and_counts_nothing() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let before = cells(&s, &items);
    let counted = (s.revision(), s.shape());
    for edits in [[typed("required_level", "many")], [typed("key", "999")]] {
        assert!(
            s.clone_over_preview(&items, 0, (1, 1 << 8 | 3), "Copy", &edits)
                .is_err()
        );
        assert!(
            s.copy_over_with(&items, 0, 1, 1 << 8 | 3, "Copy", &edits)
                .is_err()
        );
        assert_eq!(cells(&s, &items), before);
        assert_eq!((s.revision(), s.shape()), counted);
        assert!(!s.can_undo() && !s.dirty());
    }
    // The row is another item by now: refused as the copy is, before anything is written.
    assert!(
        s.clone_over_preview(&items, 0, (1, 1 << 8 | 9), "Copy", &[])
            .is_err()
    );
    assert_eq!((s.revision(), s.shape()), counted);
}

#[test]
fn a_full_undo_list_is_put_back_whole_when_an_action_is_taken_back() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let sword = [f("items"), Step::Index(0)];
    for level in 0..super::MAX_UNDO + 3 {
        let text = (level % 200 + 1).to_string();
        s.set_fields(&sword, &[typed("required_level", &text)])
            .unwrap();
    }
    let before = cells(&s, &items);
    let then = s.steps_now(2);
    // Two steps on a full list: each pushes the oldest step off.
    s.create_row(&items, Some(1 << 8), None, Some(0), "Copy")
        .unwrap();
    s.set_fields(&sword, &[typed("required_level", "77")])
        .unwrap();
    s.back_to(then);
    assert_eq!(cells(&s, &items), before, "both steps were taken back");
    // Every step that was there is there again: the list is as deep as it was.
    let mut steps = 0;
    while s.undo().unwrap() {
        steps += 1;
    }
    assert_eq!(steps, super::MAX_UNDO);
    assert_eq!(cell(&all(&s, &items), 0, "required_level"), "3");
}

/// What a trial reads of the new row: its name and two of its values.
fn read_new(list: &[Step]) -> impl Fn(&Session, usize) -> (String, String, String) + '_ {
    move |s, at| {
        let v = all(s, list);
        (
            cell(&v, at, "name"),
            cell(&v, at, "special"),
            cell(&v, at, "word24"),
        )
    }
}

#[test]
fn a_new_row_is_tried_from_a_row_a_template_or_nothing_and_trying_changes_nothing() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let kept = s.template(&items, 1, false).unwrap(); // 1:3 Axe
    let before = (cells(&s, &items), s.revision());
    let like = Some(1 << 8);
    // A random box from nothing: its use and its contents are typed.
    let typed = [typed("special", "42"), typed("word24", "7")];
    let (trial, read) = s
        .new_row_trial(
            &items,
            like,
            None,
            NewRowFrom::Empty,
            "Box",
            &typed,
            read_new(&items),
        )
        .unwrap();
    assert_eq!((trial.id, trial.at), (1 << 8 | 4, 2));
    assert_eq!(read, ("Box".to_owned(), "42".to_owned(), "7".to_owned()));
    // From a row and from a kept template: the row is there while it is read, with its new name.
    let from = [
        NewRowFrom::Row(0),
        NewRowFrom::Kept {
            template: &kept,
            older: false,
        },
    ];
    for from in from {
        let (trial, read) = s
            .new_row_trial(
                &items,
                like,
                Some(1 << 8 | 9),
                from,
                "Axe",
                &[],
                read_new(&items),
            )
            .unwrap();
        assert_eq!((trial.id, read.0.as_str()), (1 << 8 | 9, "Axe"));
        // The Axe of the table has this name already.
        assert_eq!((trial.named_so, trial.same_name[0].key), (1, 1 << 8 | 3));
    }
    assert_eq!((cells(&s, &items), s.revision()), before);
    assert!(!s.can_undo() && !s.dirty());
}

#[test]
fn a_new_row_that_create_would_refuse_is_refused_by_its_trial_with_the_same_words() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let kept = s.template(&items, 2, false).unwrap(); // 3:1 Bow
    let before = (cells(&s, &items), s.revision());
    let nothing = |_: &Session, _: usize| ();
    // A template of another item type, a key that is taken, a value that identifies the row.
    let other = NewRowFrom::Kept {
        template: &kept,
        older: false,
    };
    let tried = s.new_row_trial(&items, Some(1 << 8), None, other, "Bow 2", &[], nothing);
    let made = s.create_kept(&items, Some(1 << 8), None, &kept, false, "Bow 2");
    assert_eq!(
        tried.unwrap_err().to_string(),
        made.unwrap_err().to_string()
    );
    let taken = Some(1 << 8 | 3);
    let tried = s.new_row_trial(
        &items,
        Some(1 << 8),
        taken,
        NewRowFrom::Row(0),
        "X",
        &[],
        nothing,
    );
    let made = s.create_row(&items, Some(1 << 8), taken, Some(0), "X");
    assert_eq!(
        tried.unwrap_err().to_string(),
        made.unwrap_err().to_string()
    );
    let id = [typed("key", "9")];
    assert!(
        s.new_row_trial(
            &items,
            Some(1 << 8),
            None,
            NewRowFrom::Empty,
            "X",
            &id,
            nothing
        )
        .is_err()
    );
    assert_eq!((cells(&s, &items), s.revision()), before);
    assert!(!s.can_undo());
}

#[test]
fn a_new_row_from_nothing_with_typed_values_is_one_undo_step_and_the_plan_tells_its_use() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let typed = [typed("special", "42"), typed("word24", "7")];
    let at = s
        .create_new(&items, Some(1 << 8), None, NewRowFrom::Empty, "Box", &typed)
        .unwrap();
    assert_eq!(read_new(&items)(&s, at).1, "42");
    // The plan tells each row's use, and each type's uses with how many items have them.
    let plan = s.new_row_plan(&items, Some(1 << 8)).unwrap();
    let uses: Vec<_> = plan.samples.iter().map(|x| x.special).collect();
    assert_eq!(uses, [Some(115), Some(115), Some(42)]);
    let kinds: Vec<_> = (plan.kinds.iter())
        .map(|k| (k.kind, k.count, k.specials.clone()))
        .collect();
    assert_eq!(
        kinds,
        [(1, 3, vec![(42, 1), (115, 2)]), (3, 1, vec![(115, 1)])]
    );
    s.undo().unwrap();
    assert!(!s.can_undo());
    assert_eq!(all(&s, &items).count, 3);
}

#[test]
fn a_trial_keeps_what_can_be_undone_and_redone_even_when_its_reading_fails_hard() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let items = [f("items")];
    let like = Some(1 << 8);
    // Two rows made, the second taken back: unsaved, with a step to undo and one to redo.
    for name in ["One", "Two"] {
        s.create_new(&items, like, None, NewRowFrom::Empty, name, &[])
            .unwrap();
    }
    assert!(s.undo().unwrap());
    let state = |s: &Session| (s.revision(), s.dirty(), s.can_undo(), s.can_redo());
    let before = (cells(&s, &items), state(&s));
    assert!(before.1.1 && before.1.2 && before.1.3);
    // Looked at, refused for a value that identifies the row, and a reading that panics with the row in place.
    s.new_row_trial(
        &items,
        like,
        None,
        NewRowFrom::Row(0),
        "Three",
        &[],
        |_, _| (),
    )
    .unwrap();
    let id = [typed("key", "9")];
    assert!(
        s.new_row_trial(&items, like, None, NewRowFrom::Empty, "X", &id, |_, _| ())
            .is_err()
    );
    let hard = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let boom = |_: &Session, _: usize| -> () { panic!("the reading failed") };
        let _ = s.new_row_trial(&items, like, None, NewRowFrom::Empty, "Y", &[], boom);
    }));
    assert!(hard.is_err());
    assert_eq!((cells(&s, &items), state(&s)), before);
    // The step taken back is still there to redo, and gives the row it made.
    assert!(s.redo().unwrap());
    let v = all(&s, &items);
    assert!((0..v.rows.len()).any(|at| cell(&v, at, "name") == "Two"));
}
