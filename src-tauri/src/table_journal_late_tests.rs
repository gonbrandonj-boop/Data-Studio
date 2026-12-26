//! What is known of an action over several tables after the journal that knew it is gone or late: a table saved
//! while its journal was in trouble, a journal that went with its table's save or close, the word of an earlier
//! action that comes between an edit and the action that took it, and a journal that never reads.

#[cfg(windows)]
use std::fs::OpenOptions;

use super::*;

impl Two {
    /// As a save leaves the table: other bytes on disk, nothing unsaved.
    fn saved(&self, table: usize) {
        with_doc(&self.state, self.tables[table], |doc| {
            doc.on_disk = Some([7u8; 32]);
            doc.session.mark_saved();
            Ok(())
        })
        .unwrap();
    }

    fn parts_back(&self, table: usize) -> (usize, usize, usize) {
        let back = self.recover(table);
        (back.brought, back.cut_off.len(), back.parts.len())
    }
}

/// A journal in trouble says to try again or to save the table. Saved, the table's file holds its part of the
/// action, and the other table's journal is told that the action is whole: without that word a stop would drop
/// the other table's part while this one's is in its file.
#[test]
fn a_save_of_the_table_whose_journal_was_in_trouble_makes_the_action_whole_in_the_others() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    let group = 1 << 45;
    // The second table's journal cannot be written: its place is under a file.
    let under = pc.journals()[0].join("no.wal");
    two.state.journals.lose_file(two.tables[1], under);
    two.act(group, "55", &[]);
    assert!(two.state(1).steps_trouble.is_some(), "it is in trouble");
    // As the action itself does where the disk does not hold every part.
    two.state.journals.whole_later(group, &two.tables);
    two.saved(1);
    drop(two);

    let two = Two::start(&pc, &other);
    assert_eq!(two.parts_back(0), (1, 0, 1));
    assert_eq!(two.level(0, 1), "55");
}

/// The journal that held the word that an action is whole goes when its table is saved and edited again, or closed.
/// What it said stays written down: the other table, whose journal never got the word, still has its part brought
/// back, in whatever order the tables are opened and saved.
#[test]
fn what_a_journal_said_of_an_action_outlives_the_journal() {
    for close in [false, true] {
        let pc = Pc::new();
        let other = second_client(&pc);
        let two = Two::start(&pc, &other);
        // The stop came between the two journals' word that the action is whole: only the first has it.
        two.act(1 << 46, "55", &[0]);
        drop(two);

        let two = Two::start(&pc, &other);
        assert_eq!(two.parts_back(0), (1, 0, 1), "close {close}");
        if close {
            crate::commands::tables::close_table(&two.state, two.tables[0], false).unwrap();
            assert_eq!(two.parts_back(1), (1, 0, 1), "after the first was closed");
            continue;
        }
        two.saved(0);
        two.set(0, 2, "77");
        drop(two);

        let two = Two::start(&pc, &other);
        assert_eq!(two.parts_back(1), (1, 0, 1), "after the first was saved");
        assert_eq!(two.level(1, 1), "55");
    }
}

/// The word that an earlier action is whole can come late, after the next edit: between that edit and the marks of
/// the action that took the edit as its part. The edit is that action's part again all the same.
#[test]
fn a_late_word_of_an_earlier_action_does_not_part_an_edit_from_the_action_that_took_it() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    let group = 1 << 47;
    let names = two.names();
    two.set(0, 1, "44");
    two.on(0, &|s| s.tell_whole(1 << 40));
    two.on(0, &|s| s.tell_part(group, ACTION, &names));
    two.on(0, &|s| s.tell_part(group, ACTION, &names));
    two.on(1, &|s| s.tell_part(group, ACTION, &names));
    two.set(1, 1, "44");
    two.on(1, &|s| s.tell_part(group, ACTION, &names));
    for table in [0, 1] {
        two.on(table, &|s| s.hold_steps());
        two.on(table, &|s| s.tell_whole(group));
    }
    drop(two);

    let two = Two::start(&pc, &other);
    two.recover(0);
    let tied = two.state(0).undo_group;
    assert_eq!(tied.map(|g| g.name), Some(ACTION.to_owned()));
}

/// A journal that never reads holds the steps of another for good, where an action's fate hangs on it. The window
/// says so, and the person may have the steps without that action's part: everything else comes back.
#[cfg(windows)]
#[test]
fn a_journal_that_never_reads_can_be_left_out_of_the_question() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.set(1, 0, "70");
    two.act(1 << 48, "55", &[0]);
    drop(two);

    let two = Two::start(&pc, &other);
    let first = Journals::dir(&pc.profile()).join(&two.left(0)[0].file);
    let held = studio_formats::share::open(
        OpenOptions::new().read(true),
        &first,
        studio_formats::share::Hold::Alone,
    )
    .unwrap();
    let left = two.left(1);
    assert!(left[0].unsure, "{left:?}");
    let back = recover_as(&two.state, two.tables[1], &left[0].file, true).unwrap();
    assert_eq!(
        (back.brought, back.cut_off.len(), back.parts.len()),
        (1, 1, 0)
    );
    assert_eq!(two.level(1, 0), "70");
    assert_ne!(two.level(1, 1), "55");
    drop(held);
}

/// A folder of journals that cannot be listed is not one that says nothing: what its journals hold is not known.
#[test]
fn a_folder_that_does_not_list_is_not_read_as_saying_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a file");
    std::fs::write(&file, b"x").unwrap();
    let said = whole_elsewhere(&said_in(&file), Path::new("none"));
    assert_eq!(said.unread.len(), 1, "{said:?}");
    // No folder at all holds no journal.
    let none = whole_elsewhere(&said_in(&dir.path().join("none")), Path::new("none"));
    assert!(none.unread.is_empty() && none.whole.is_empty());
}

/// A copy with a part in another table (Clone, with a place the original is in ticked) is told to the journals as
/// one action over both tables: after a stop both parts come back, and one Undo takes the copy and its part.
#[test]
fn a_clone_with_a_part_in_another_table_comes_back_as_one_action() {
    use crate::commands::clone::{Copy, Linked, clone};
    use studio_formats::tables::session::{FieldEdit, RowsEdit};
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    let list = vec![Step::Field("items".into())];
    let read = |table: u64| {
        with_doc(&two.state, table, |doc| {
            let seen = crate::commands::tables::seen_of(doc, None);
            Ok((seen, doc.session.revision()))
        })
        .unwrap()
    };
    let linked = [Linked {
        table_id: two.tables[1],
        revision: read(two.tables[1]).1,
        parts: vec![RowsEdit::Set {
            row: vec![Step::Field("items".into()), Step::Index(1)],
            edits: vec![FieldEdit {
                path: vec![Step::Field("required_level".into())],
                text: "77".into(),
            }],
        }],
    }];
    let copy = Copy {
        table_id: two.tables[0],
        list: &list,
        like: Some(1 << 8),
        key: None,
        copy: 0,
        name: "Great Sword",
        edits: &[],
        over: None,
    };
    clone(&two.state, &copy, &read(two.tables[0]).0, &linked, None).unwrap();
    drop(two);

    let two = Two::start(&pc, &other);
    assert_eq!(two.parts_back(0), (1, 0, 1));
    assert_eq!(two.parts_back(1), (1, 0, 1));
    assert_eq!(two.level(1, 1), "77");
    crate::undo_group::step(
        &two.state,
        two.tables[1],
        crate::undo_group::Way::Undo,
        None,
    )
    .unwrap()
    .unwrap();
    assert_ne!(two.level(1, 1), "77");
    assert!(!two.state(0).can_undo, "the copy went with it");
}
