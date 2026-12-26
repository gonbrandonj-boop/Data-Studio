//! Actions over several tables through a stop where the journals did not go the plain way: work that was itself
//! cut off, a stop inside a part while it is brought back, a journal started again, an edit the action took as its
//! part, a journal that does not read, and an action taken back in one table only.

#[cfg(windows)]
use std::fs::OpenOptions;

use super::*;
use crate::undo_group::{Way, step};

fn not_back(group: &StepGroup) -> usize {
    let missing = |t: &&GroupTable| t.id == GroupTable::NOT_BACK;
    group.tables.iter().filter(missing).count()
}

impl Two {
    pub(super) fn on(&self, table: usize, f: &dyn Fn(&mut Session)) {
        with_doc(&self.state, self.tables[table], |doc| {
            f(&mut doc.session);
            Ok(())
        })
        .unwrap();
    }

    pub(super) fn names(&self) -> Vec<String> {
        let title = |table: u64| with_doc(&self.state, table, |doc| Ok(doc.title.clone())).unwrap();
        self.tables.map(title).to_vec()
    }

    fn undo(&self, table: usize) {
        step(&self.state, self.tables[table], Way::Undo, None)
            .unwrap()
            .unwrap();
    }
}

/// Work after a part keeps the part only if that work is itself brought back. Steps of a later action that the
/// stop cut off are left out, and keep nothing: with them counted, this table would get its part of the first
/// action back and the other table, which has no such steps, would not.
#[test]
fn steps_that_are_themselves_cut_off_keep_no_earlier_part() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.act(3, "33", &[]);
    // A second action, cut off inside the first table's part: the other table has nothing of it.
    let names = two.names();
    two.on(0, &|s| s.tell_part(4, ACTION, &names));
    two.set(0, 1, "44");
    drop(two);

    let two = Two::start(&pc, &other);
    for (table, cut) in [(0, 2), (1, 1)] {
        let back = two.recover(table);
        assert_eq!(
            (back.brought, back.cut_off.len(), back.parts.len()),
            (0, cut, 0),
            "table {table}"
        );
        assert!(!["33", "44"].contains(&two.level(table, 1).as_str()));
    }
}

/// A step inside a table's part that does not fit when it is brought back: the part is taken back whole, and the
/// table's own journal holds no mark of it. Edits made afterwards are kept as ever; behind an opening mark that
/// never closes they would all count as the cut-off part at the next stop, and be lost.
#[test]
fn a_part_that_stops_while_it_is_brought_back_is_taken_back_and_later_edits_are_kept() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    // A step that fits no state of the first table: of a value only the second ever had.
    two.set(1, 1, "50");
    two.set(1, 1, "60");
    let strange = with_doc(&two.state, two.tables[1], |doc| {
        Ok(doc.session.unsaved_as_records().unwrap()[1].clone())
    })
    .unwrap();
    two.set(0, 0, "70");
    let names = two.names();
    two.on(0, &|s| s.tell_part(9, ACTION, &names));
    two.set(0, 1, "44");
    two.on(0, &|s| s.tell_held(vec![strange.clone()]));
    two.on(0, &|s| s.tell_part(9, ACTION, &names));
    two.on(0, &|s| s.tell_whole(9));
    drop(two);

    let two = Two::start(&pc, &other);
    let left = two.left(0);
    let back = recover(&two.state, two.tables[0], &left[0].file).unwrap();
    let why = back
        .stopped
        .expect("it stops at the step that does not fit");
    assert!(why.contains("none of that part was brought back"), "{why}");
    assert_eq!(back.brought, 1, "the edit before the action");
    assert_eq!(two.level(0, 0), "70");
    assert_ne!(two.level(0, 1), "44", "the part's first step is taken back");
    let state = two.state(0);
    assert!(state.undo_group.is_none() && !state.can_redo);
    two.set(0, 2, "77");
    drop(two);

    let two = Two::start(&pc, &other);
    // The journal that stopped stays, and the run's own is newer.
    let left = two.found(0);
    let newest = left.iter().max_by_key(|f| f.at).unwrap();
    let back = recover(&two.state, two.tables[0], &newest.file).unwrap();
    assert_eq!(
        (back.brought, back.cut_off.len(), back.stopped),
        (2, 0, None)
    );
    assert_eq!(
        (two.level(0, 0), two.level(0, 2)),
        ("70".into(), "77".into())
    );
}

/// A journal started again from the table as it is (its file was gone) says of an action's step what the first
/// journal said: after a stop the step is a part of the action still, tied to the other table's.
#[test]
fn a_journal_started_again_keeps_what_was_said_of_an_action() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.set(0, 0, "70");
    two.act(1 << 41, "55", &[0, 1]);
    with_doc(&two.state, two.tables[0], |doc| {
        let handle = two.state.journals.handle(two.tables[0]).unwrap();
        lock(&handle.0).restart(&doc.session, doc.on_disk.unwrap());
        Ok(())
    })
    .unwrap();
    drop(two);

    let two = Two::start(&pc, &other);
    let back = two.recover(0);
    assert_eq!((back.brought, back.parts.len()), (2, 1));
    two.recover(1);
    let tied = two.state(0).undo_group.expect("a part of the action still");
    assert_eq!((tied.name.as_str(), not_back(&tied)), (ACTION, 0));
    two.undo(1);
    assert_ne!(two.level(0, 1), "55", "one Undo takes both");
    assert_eq!(two.level(0, 0), "70", "and nothing else");
}

/// An action over a table that made no step of its own there took the edit before it as its part (a number typed,
/// and what followed it in another table). Brought back, that edit is a part of the action again: its Undo does not
/// go alone and leave the other table following a number that is no more.
#[test]
fn an_edit_an_action_took_as_its_part_is_a_part_of_it_again() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    let group = 1 << 42;
    let names = two.names();
    two.set(0, 1, "44");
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
    let tied = two
        .state(0)
        .undo_group
        .expect("the edit is the action's part");
    assert_eq!(not_back(&tied), 1);
    two.recover(1);
    two.undo(0);
    assert_ne!(two.level(0, 1), "44");
    assert_ne!(two.level(1, 1), "44", "both go back together");
}

/// Another table's journal that is there and does not read may hold the word that an action is whole. Until it
/// reads nothing is brought back and nothing is dropped; taken as saying nothing, this table would lose its part for
/// good while the other keeps its own.
#[cfg(windows)]
#[test]
fn a_journal_that_does_not_read_just_now_decides_nothing() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    // The stop came between the two journals' word that the action is whole: only the first has it.
    two.act(1 << 43, "55", &[0]);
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
    let said = left[0].why.clone().expect("it says what it waits for");
    assert!(said.contains("could not be read just now"), "{said}");
    assert!(left[0].cut_off.is_empty(), "nothing is called cut off");
    let why = recover(&two.state, two.tables[1], &left[0].file).unwrap_err();
    assert!(why.message.contains("Nothing was brought back"), "{why:?}");
    assert_ne!(two.level(1, 1), "55");
    assert_eq!(two.found(1).len(), 1, "the journal is still there");
    drop(held);
    let back = two.recover(1);
    assert_eq!(
        (back.brought, back.cut_off.len(), back.parts.len()),
        (1, 0, 1)
    );
    assert_eq!(two.level(1, 1), "55");
}

/// An action taken back in one table only, by the yes to Undo's question, and then a stop: brought back, the
/// tables stand on different sides of it. Tied again, each would refuse its step for the other's sake and neither
/// could move; the step is each table's own, and recovery says so.
#[test]
fn an_action_undone_in_one_table_only_is_each_tables_own_step_after_a_stop() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.act(1 << 44, "55", &[0, 1]);
    drop(two);

    let two = Two::start(&pc, &other);
    two.recover(0);
    let asked = step(&two.state, two.tables[0], Way::Undo, None).unwrap_err();
    let yes = asked.token.expect("a question");
    // The yes takes the step out of the action, and the Undo is then the table's own.
    crate::commands::tables::undo_with(&two.state, two.tables[0], Some(&yes)).unwrap();
    assert_ne!(two.level(0, 1), "55");
    drop(two);

    let two = Two::start(&pc, &other);
    two.recover(1);
    let back = two.recover(0);
    assert_eq!(back.apart.len(), 1, "said: {:?}", back.apart);
    assert_ne!(two.level(0, 1), "55", "it is undone here");
    assert_eq!(two.level(1, 1), "55", "and made there");
    for table in [0, 1] {
        let state = two.state(table);
        assert!(state.undo_group.is_none() && state.redo_group.is_none());
    }
    // Each moves by itself.
    undo(&two.state, two.tables[1]).unwrap();
    assert_ne!(two.level(1, 1), "55");
}
