//! The journal of a client's table through the app (table_journal.rs): a studio that stops, at any point, and what the
//! table opened again is offered and takes back; a folder that cannot be written; a second window.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::{EP54_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use studio_formats::tables::session::{ChangeKind, GroupTable, StepGroup, journal_part_record};
use studio_formats::tables::text::CodePage;
use tauri::async_runtime::block_on;

use super::*;
use crate::commands::legacy_open::open;
use crate::commands::table_format::switch::switch_format;
use crate::commands::tables::{
    Only, close_table, info, open_table, stage, stage_only, undo, with_edit,
};
use crate::legacy::route::tests::{client_of, entry, state};

/// An Episode 5 `Item.SData`: item 1001 "Sword" at level 11, 1002 "Axe" at 12, 1003 "Bow" at 13.
fn items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP54_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), Vec::new()],
            fixed,
        }
    };
    let names: [&[u8]; 3] = [b"Sword", b"Axe", b"Bow"];
    let file = ItemFile {
        record: EP54_RECORD,
        groups: vec![
            names
                .iter()
                .zip(1..)
                .map(|(name, id)| item(name, id))
                .collect(),
        ],
    };
    envelope::seal(&file.write()).unwrap()
}

/// A client on disk and a studio that has its `Item.SData` open.
struct Run {
    state: AppState,
    table: u64,
}

struct Pc {
    dir: tempfile::TempDir,
    sah: PathBuf,
}

impl Pc {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sah = client_of(
            &dir.path().join("EP5"),
            &[("Item", vec![("Item.SData", items())])],
        );
        Self { dir, sah }
    }

    fn profile(&self) -> PathBuf {
        self.dir.path().join("profile")
    }

    /// Every file in the folder of the journals.
    fn files(&self) -> Vec<PathBuf> {
        let dir = Journals::dir(&self.profile());
        let files = std::fs::read_dir(dir).map(|d| d.flatten().map(|f| f.path()).collect());
        files.unwrap_or_default()
    }

    fn journals(&self) -> Vec<PathBuf> {
        let journal = |p: &PathBuf| p.to_string_lossy().ends_with(".wal");
        self.files().into_iter().filter(journal).collect()
    }

    /// A studio started on this PC, with the table open.
    fn start(&self) -> Run {
        let state = state(&self.profile());
        let id = open(&state, &self.sah).unwrap().id;
        let at = entry(&state, id, r"Item\Item.SData");
        let table = block_on(open_table(&state, id, at)).unwrap().table_id;
        Run { state, table }
    }
}

fn at(row: usize, column: &str) -> Vec<Step> {
    vec![
        Step::Field("items".into()),
        Step::Index(row),
        Step::Field(column.into()),
    ]
}

impl Run {
    fn set(&self, row: usize, column: &str, value: &str) {
        with_edit(&self.state, self.table, |doc| {
            Ok(doc.session.set(&at(row, column), value)?)
        })
        .unwrap();
    }

    fn cell(&self, row: usize, column: &str) -> String {
        with_doc(&self.state, self.table, |doc| {
            let view = doc
                .session
                .view(&[Step::Field("items".into())], row, 1, "", None, None)?;
            let column = view.columns.iter().position(|c| c.key == column).unwrap();
            Ok(view.rows[0].cells[column].text.clone())
        })
        .unwrap()
    }

    fn levels(&self) -> [String; 3] {
        [0, 1, 2].map(|row| self.cell(row, "required_level"))
    }

    fn state(&self) -> TableState {
        with_doc(&self.state, self.table, |doc| Ok(doc_state(doc))).unwrap()
    }

    fn found(&self) -> Vec<Found> {
        found(&self.state, self.table).unwrap()
    }

    /// The one journal left, brought back.
    fn recover(&self) -> Recovered {
        let left = self.found();
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].fits, "{left:?}");
        recover(&self.state, self.table, &left[0].file).unwrap()
    }

    fn only(&self, row: usize, column: &str) -> Only {
        with_doc(&self.state, self.table, |doc| {
            Ok(Only {
                seen: doc.session.revision(),
                keep: vec![(ChangeKind::Cell, at(row, column))],
            })
        })
        .unwrap()
    }

    /// The studio stops: nothing is closed, saved or told.
    fn stop(self) {
        drop(self);
    }
}

#[test]
fn edits_made_before_a_stop_are_offered_and_come_back_with_their_undo_steps() {
    let pc = Pc::new();
    let run = pc.start();
    assert!(run.found().is_empty());
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    run.set(1, "required_level", "41");
    with_edit(&run.state, run.table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(run.levels(), ["70", "40", "13"]);
    assert!(run.state().steps_trouble.is_none());
    // In the local profile, and nothing beside the client.
    assert_eq!(pc.journals().len(), 1);
    let beside: Vec<_> = std::fs::read_dir(pc.sah.parent().unwrap())
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(beside.len(), 2, "data.sah and data.saf only: {beside:?}");
    run.stop();

    let run = pc.start();
    assert_eq!(
        run.levels(),
        ["11", "12", "13"],
        "the table as it is on disk"
    );
    let left = run.found();
    assert_eq!(
        (left.len(), left[0].steps, left[0].fits, left[0].torn),
        (1, 4, true, false)
    );
    let back = run.recover();
    assert_eq!(
        (back.brought, back.of, back.stopped, back.broke),
        (4, 4, None, 0)
    );
    assert_eq!(run.levels(), ["70", "40", "13"]);
    let now = run.state();
    assert!(now.dirty && now.can_undo && now.can_redo, "{now:?}");
    assert_eq!(now.unsaved, 2);
    // The left journal is gone, its steps are in the table's own: a second stop loses none.
    assert!(run.found().is_empty());
    assert_eq!(pc.journals().len(), 1);
    run.set(2, "required_level", "50");
    run.stop();

    let run = pc.start();
    let back = run.recover();
    assert_eq!((back.brought, back.stopped), (5, None));
    assert_eq!(run.levels(), ["70", "40", "50"]);
    // Saved, then closed: nothing is left to offer.
    stage(&run.state, run.table).unwrap();
    close_table(&run.state, run.table, false).unwrap();
    assert!(pc.journals().is_empty(), "{:?}", pc.journals());
    let run = pc.start();
    assert_eq!(run.levels(), ["70", "40", "50"]);
    assert!(run.found().is_empty());
}

#[test]
fn a_stop_in_the_middle_of_writing_a_step_loses_that_step_and_no_other() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    run.stop();
    let journal = pc.journals().remove(0);
    let whole = std::fs::read(&journal).unwrap();
    // Every length the file could have had when the stop came during the second step.
    let read = journal_read(&whole).unwrap();
    let second = whole.len() - journal_frame(read.records[1]).len();
    for cut in [
        second + 1,
        second + 11,
        second + 12,
        second + 13,
        whole.len() - 1,
    ] {
        std::fs::write(&journal, &whole[..cut]).unwrap();
        let run = pc.start();
        let left = run.found();
        assert_eq!((left[0].steps, left[0].torn), (1, true), "cut at {cut}");
        let back = run.recover();
        assert_eq!((back.brought, back.stopped), (1, None));
        assert_eq!(run.levels(), ["70", "12", "13"], "cut at {cut}");
        close_table(&run.state, run.table, false).unwrap();
        assert!(pc.journals().is_empty());
        std::fs::write(&journal, &whole).unwrap();
    }
    // Bytes gone bad in the first step: nothing after them is trusted, and nothing is brought back wrong.
    let mut bad = whole.clone();
    let first = second - 3;
    bad[first] ^= 0x10;
    std::fs::write(&journal, &bad).unwrap();
    let run = pc.start();
    let left = run.found();
    assert_eq!((left[0].steps, left[0].torn, left[0].fits), (0, true, true));
    assert_eq!(run.recover().brought, 0);
    assert_eq!(run.levels(), ["11", "12", "13"]);
}

#[test]
fn a_stop_at_any_point_of_a_save_brings_back_only_what_the_save_does_not_hold() {
    // After the save, before anything else: nothing is offered, the saved table is whole.
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    stage(&run.state, run.table).unwrap();
    run.stop();
    let run = pc.start();
    assert_eq!(run.levels(), ["70", "12", "13"]);
    assert!(run.found().is_empty(), "{:?}", run.found());
    assert!(!run.state().dirty);
    // An edit after the save, then the stop: that edit alone comes back.
    run.set(1, "required_level", "40");
    run.stop();
    let run = pc.start();
    assert_eq!(run.levels(), ["70", "12", "13"]);
    let back = run.recover();
    assert_eq!((back.brought, back.of), (1, 1));
    assert_eq!(run.levels(), ["70", "40", "13"]);
    assert_eq!(run.state().unsaved, 1);
}

#[test]
fn a_save_of_some_changes_keeps_the_others_through_a_stop_at_every_point() {
    let edited = |run: &Run| {
        run.set(0, "required_level", "70");
        run.set(1, "required_level", "40");
        run.set(2, "required_level", "50");
    };
    // The whole of it, then a stop: the picked change is saved, the two others come back as the unsaved ones.
    let pc = Pc::new();
    let run = pc.start();
    edited(&run);
    stage_only(&run.state, run.table, &run.only(0, "required_level")).unwrap();
    assert_eq!(run.levels(), ["70", "40", "50"]);
    assert_eq!(run.state().unsaved, 1, "one Undo step past the save");
    run.stop();
    let run = pc.start();
    assert_eq!(
        run.levels(),
        ["70", "12", "13"],
        "only the picked change was saved"
    );
    let back = run.recover();
    assert_eq!((back.stopped, back.taken_back), (None, false));
    assert_eq!(run.levels(), ["70", "40", "50"]);
    assert!(run.state().dirty);
    run.stop();

    // Stopped after the bytes were written and before the Undo that gives the others back: the same.
    let pc = Pc::new();
    let run = pc.start();
    edited(&run);
    let only = run.only(0, "required_level");
    let revision = with_edit(&run.state, run.table, |doc| {
        assert!(doc.session.revert_but(only.seen, &only.keep)?);
        Ok(doc.session.revision())
    })
    .unwrap();
    run.state.journals.some_next(run.table, revision);
    stage(&run.state, run.table).unwrap();
    assert_eq!(run.levels(), ["70", "12", "13"]);
    run.stop();
    let run = pc.start();
    assert_eq!(run.levels(), ["70", "12", "13"]);
    let left = run.found();
    assert_eq!(
        (left.len(), left[0].steps, left[0].fits),
        (1, 1, true),
        "{left:?}"
    );
    let back = run.recover();
    assert_eq!(
        (back.stopped.clone(), back.taken_back),
        (None, false),
        "{back:?}"
    );
    assert_eq!(
        run.levels(),
        ["70", "40", "50"],
        "the changes that were not picked are back"
    );
    let now = run.state();
    assert!(now.dirty && now.can_redo && !now.can_undo, "{now:?}");
    // And a stop right after that: they come back again.
    run.stop();
    let run = pc.start();
    run.recover();
    assert_eq!(run.levels(), ["70", "40", "50"]);
    run.stop();

    // Stopped after the others were taken back and before any byte was written: every edit comes back, and the
    // one Undo the save would have made gives the others back.
    let pc = Pc::new();
    let run = pc.start();
    edited(&run);
    let only = run.only(0, "required_level");
    with_edit(&run.state, run.table, |doc| {
        Ok(doc.session.revert_but(only.seen, &only.keep)?)
    })
    .unwrap();
    run.stop();
    let run = pc.start();
    assert_eq!(run.levels(), ["11", "12", "13"]);
    assert_eq!(run.recover().brought, 4);
    assert_eq!(run.levels(), ["70", "12", "13"]);
    with_edit(&run.state, run.table, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(run.levels(), ["70", "40", "50"]);
}

#[test]
fn a_journal_of_other_bytes_is_named_and_never_brought_back() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.stop();
    let journal = pc.journals().remove(0);
    let kept = std::fs::read(&journal).unwrap();
    // The table is saved with another value by a studio that tells this journal nothing.
    let run = pc.start();
    run.set(0, "required_level", "33");
    stage(&run.state, run.table).unwrap();
    close_table(&run.state, run.table, false).unwrap();
    drop(run);
    std::fs::write(&journal, &kept).unwrap();

    let run = pc.start();
    let left = run.found();
    assert_eq!((left.len(), left[0].fits, left[0].steps), (1, false, 0));
    assert!(
        left[0].why.as_ref().unwrap().contains("other bytes"),
        "{left:?}"
    );
    let why = recover(&run.state, run.table, &left[0].file).unwrap_err();
    assert!(why.message.contains("other bytes"), "{}", why.message);
    assert_eq!(run.levels(), ["33", "12", "13"]);
    assert!(!run.state().dirty);
    // It stays until it is given up; names that are not a left journal of this table are refused.
    assert_eq!(pc.journals().len(), 2);
    for name in ["..\\..\\place.json", "other.1-1.wal", ""] {
        assert!(
            run.state.journals.drop_found(run.table, name).is_err(),
            "{name}"
        );
        assert!(recover(&run.state, run.table, name).is_err(), "{name}");
    }
    let own = pc.journals().into_iter().find(|p| *p != journal).unwrap();
    let own = own.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        run.state.journals.drop_found(run.table, &own).is_err(),
        "the table's own journal is not dropped"
    );
    run.state
        .journals
        .drop_found(run.table, &left[0].file)
        .unwrap();
    assert!(run.found().is_empty());

    // A table that was edited takes no kept steps: they are of the table as it was opened.
    std::fs::write(&journal, &kept).unwrap();
    run.set(1, "required_level", "40");
    assert!(recover(&run.state, run.table, &left[0].file).is_err());
    assert_eq!(run.levels(), ["33", "40", "13"]);
}

#[test]
fn a_folder_that_cannot_be_written_never_refuses_an_edit_and_says_so_until_it_is_put_right() {
    let pc = Pc::new();
    // A file where the studio's folder of journals would be: nothing can be made in it.
    let dir = Journals::dir(&pc.profile());
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(&dir, b"in the way").unwrap();
    let run = pc.start();
    let said = run
        .state()
        .steps_trouble
        .expect("the table says its steps are not kept");
    assert!(
        said.contains("Crash recovery is off") && said.contains("nothing is lost"),
        "{said}"
    );
    // Typing goes on, and so do Undo and a save.
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    assert_eq!(run.levels(), ["70", "40", "13"]);
    assert!(run.state().steps_trouble.is_some());
    // Tried again while it is still so: still said, nothing lost.
    assert!(
        retry(&run.state, run.table)
            .unwrap()
            .steps_trouble
            .is_some()
    );
    assert_eq!(run.levels(), ["70", "40", "13"]);
    // Put right: the steps that waited are written, and a stop now loses none of them.
    std::fs::remove_file(&dir).unwrap();
    assert!(
        retry(&run.state, run.table)
            .unwrap()
            .steps_trouble
            .is_none()
    );
    run.set(2, "required_level", "50");
    run.stop();
    let run = pc.start();
    assert_eq!(run.recover().brought, 3);
    assert_eq!(run.levels(), ["70", "40", "50"]);
    run.stop();

    // The file is taken away while the studio runs (the folder was cleaned): the next step says so, and trying
    // again starts the journal anew from the table as it is.
    let run = pc.start();
    run.recover();
    for path in pc.journals() {
        // Held by the studio: Windows refuses to remove it, which is what keeps it there; Linux refuses only a studio.
        let removed = match cfg!(windows) {
            true => std::fs::remove_file(&path),
            false => studio_formats::share::remove_unheld(&path),
        };
        assert!(removed.is_err(), "{}", path.display());
    }
    assert!(run.state().steps_trouble.is_none());
}

#[test]
fn what_a_stop_left_is_told_before_its_table_is_opened_and_the_telling_touches_nothing() {
    let pc = Pc::new();
    // A studio with the client open and no table of it: what Home and the client's page ask.
    let look = || {
        let state = state(&pc.profile());
        let id = open(&state, &pc.sah).unwrap().id;
        let at = entry(&state, id, r"Item\Item.SData");
        (left_now(&state).unwrap(), id, at)
    };
    let held = || -> Vec<(PathBuf, Vec<u8>)> {
        let read = |p: PathBuf| (p.clone(), std::fs::read(p).unwrap());
        pc.files().into_iter().map(read).collect()
    };
    // A table that was opened and not edited leaves nothing to tell.
    pc.start().stop();
    assert!(look().0.is_empty(), "{:?}", look().0);
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    // While that studio runs, its journal is in use: another one is told nothing of it.
    assert!(look().0.is_empty(), "{:?}", look().0);
    run.stop();
    let before = held();
    let (left, id, at) = look();
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(
        (left[0].archive_id, left[0].entry, left[0].steps),
        (id, at, Some(2))
    );
    assert!(left[0].table.ends_with("Item.SData"), "{left:?}");
    assert!(left[0].at > 0 && left[0].unread.is_none());
    assert_eq!(held(), before, "nothing removed, nothing written");
    // A studio with no client open is told nothing, and reads no journal.
    assert!(left_now(&state(&pc.profile())).unwrap().is_empty());
    // Opened, the table offers the same steps. Saved and stopped with the table still open, it has no step the
    // save did not take; one made after the save is told again.
    let run = pc.start();
    assert_eq!(run.recover().brought, 2);
    stage(&run.state, run.table).unwrap();
    run.stop();
    assert!(look().0.is_empty(), "{:?}", look().0);
    let run = pc.start();
    run.set(2, "required_level", "50");
    run.stop();
    let left = look().0;
    assert_eq!((left.len(), left[0].steps), (1, Some(1)), "{left:?}");
}

/// What is told of the one table before it is opened, and what its own bar offers once it is.
fn told_and_offered(pc: &Pc) -> (Option<usize>, usize) {
    let told = {
        let state = state(&pc.profile());
        open(&state, &pc.sah).unwrap();
        let left = left_now(&state).unwrap();
        assert!(left.len() <= 1, "{left:?}");
        left.first().map(|l| l.steps)
    };
    let run = pc.start();
    let offered = run.found().iter().map(|f| f.steps).sum();
    run.stop();
    // A table nothing is told of is one nothing is offered of; one that is told with a count has that count.
    (told.flatten().or(told.map(|_| usize::MAX)), offered)
}

#[test]
fn what_is_told_before_a_table_is_opened_hides_no_edit_a_save_did_not_take() {
    // A save that told the journal its bytes and never wrote them (the disk failed, or the studio stopped there):
    // the table is as it was before, and every step comes back. Told the same.
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    let revision = with_doc(&run.state, run.table, |doc| Ok(doc.session.revision())).unwrap();
    run.state.journals.saving(run.table, [9; 32], revision);
    run.stop();
    assert_eq!(told_and_offered(&pc), (Some(2), 2));

    // After a good save, one that never wrote its bytes: only the steps between the two are told.
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    stage(&run.state, run.table).unwrap();
    run.set(1, "required_level", "40");
    let revision = with_doc(&run.state, run.table, |doc| Ok(doc.session.revision())).unwrap();
    run.state.journals.saving(run.table, [9; 32], revision);
    run.stop();
    assert_eq!(told_and_offered(&pc), (Some(1), 1));

    // A save of some changes, then a stop: the others are told.
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    run.set(2, "required_level", "50");
    stage_only(&run.state, run.table, &run.only(0, "required_level")).unwrap();
    run.stop();
    let (told, offered) = told_and_offered(&pc);
    assert!(offered > 0 && told == Some(offered), "{told:?} {offered}");

    // Stopped after such a save's bytes were written and before the Undo that gives the others back.
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    let only = run.only(0, "required_level");
    let revision = with_edit(&run.state, run.table, |doc| {
        assert!(doc.session.revert_but(only.seen, &only.keep)?);
        Ok(doc.session.revision())
    })
    .unwrap();
    run.state.journals.some_next(run.table, revision);
    stage(&run.state, run.table).unwrap();
    run.stop();
    assert_eq!(told_and_offered(&pc), (Some(1), 1));
}

#[test]
fn a_left_journal_that_does_not_read_is_told_as_such_and_two_of_one_table_are_told_together() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.stop();
    let first = pc.journals();
    assert_eq!(first.len(), 1);
    let look = || {
        let state = state(&pc.profile());
        open(&state, &pc.sah).unwrap();
        left_now(&state).unwrap()
    };
    // A second journal of the same table, left by another stop: the two are one line, their steps together.
    let name = first[0].file_name().unwrap().to_string_lossy().into_owned();
    let key = name.split_once('.').unwrap().0;
    let second = first[0].with_file_name(format!("{key}.1-1.wal"));
    std::fs::copy(&first[0], &second).unwrap();
    let left = look();
    assert_eq!((left.len(), left[0].steps), (1, Some(2)), "{left:?}");
    // One of them no longer reads: the table is told still, without a count, and with why.
    std::fs::write(&second, b"not a journal").unwrap();
    let left = look();
    assert_eq!((left.len(), left[0].steps), (1, None), "{left:?}");
    assert!(left[0].unread.is_some(), "{left:?}");
    assert_eq!(std::fs::read(&second).unwrap(), b"not a journal");
    // A journal of a table of no open client is not opened at all, whatever it holds.
    std::fs::rename(&second, second.with_file_name("0000000000000000.1-1.wal")).unwrap();
    let left = look();
    assert_eq!((left.len(), left[0].steps), (1, Some(1)), "{left:?}");
}

#[test]
fn a_journal_in_use_by_another_window_is_not_offered() {
    let pc = Pc::new();
    let first = pc.start();
    first.set(0, "required_level", "70");
    // A second studio on the same client while the first runs.
    let second = pc.start();
    assert!(second.found().is_empty(), "{:?}", second.found());
    let name = pc
        .journals()
        .into_iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
    for name in name {
        assert!(
            recover(&second.state, second.table, &name).is_err(),
            "{name}"
        );
        assert!(
            second
                .state
                .journals
                .drop_found(second.table, &name)
                .is_err(),
            "{name}"
        );
    }
    second.set(1, "required_level", "40");
    assert_eq!(pc.journals().len(), 2);
    // The first stops, the second goes on: now the first one's steps are offered to it, and refused, since it was
    // edited; they stay for a table opened anew.
    first.stop();
    let left = second.found();
    assert_eq!((left.len(), left[0].steps), (1, 1));
    assert!(recover(&second.state, second.table, &left[0].file).is_err());
    close_table(&second.state, second.table, false).unwrap();
    drop(second);
    let run = pc.start();
    assert_eq!(run.recover().brought, 1);
    assert_eq!(run.levels(), ["70", "12", "13"]);
}

#[test]
fn a_table_saved_by_a_way_that_tells_no_journal_starts_its_journal_again_at_the_next_edit() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    // As a save that tells the journal nothing leaves the table: other bytes on disk, nothing unsaved.
    let sha = [7u8; 32];
    with_doc(&run.state, run.table, |doc| {
        doc.on_disk = Some(sha);
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    run.set(1, "required_level", "40");
    run.stop();
    let journal = pc.journals();
    assert_eq!(journal.len(), 1, "the journal of the bytes before is gone");
    let bytes = std::fs::read(&journal[0]).unwrap();
    let read = journal_read(&bytes).unwrap();
    assert_eq!(read.head.base, hex::encode(sha));
    assert_eq!(
        read.records.len(),
        1,
        "the edit made after that save, and no step the save holds"
    );
}

#[test]
fn the_name_of_a_journal_tells_clients_and_tables_apart_whatever_the_case() {
    let key = |client: &str, table: &str| Journals::key(Path::new(client), table);
    assert_eq!(
        key(r"C:\Games\EP5\data.sah", r"Item\Item.SData"),
        key(r"c:\games\ep5\DATA.SAH", r"item\item.sdata")
    );
    assert_ne!(
        key(r"C:\Games\EP5\data.sah", r"Item\Item.SData"),
        key(r"C:\Games\EP6\data.sah", r"Item\Item.SData")
    );
    assert_ne!(
        key(r"C:\Games\EP5\data.sah", r"Item\Item.SData"),
        key(r"C:\Games\EP5\data.sah", r"Monster\Monster.SData")
    );
    assert!(is_of("0123456789abcdef.5-7.wal", "0123456789abcdef"));
    assert!(!is_of("0123456789abcdef0.5-7.wal", "0123456789abcdef"));
    assert!(!is_of("0123456789abcdef.5-7.wal.bak", "0123456789abcdef"));
}

/// Every door an edit of a table goes through, by file: a new one is looked at here before it counts. What each
/// checks first is said beside it.
const DOORS: &[(&str, usize, &str)] = &[
    (
        "commands/tables.rs",
        15,
        "seen (still, rows_still, the list's revision); add_file_name and import name their rows by value",
    ),
    ("commands/compare.rs", 1, "the change list's revision"),
    (
        "commands/clone.rs",
        1,
        "rows_still; a preview, taken back before it is let go",
    ),
    (
        "commands/new_row_check.rs",
        2,
        "rows_still, for Create new and for the look before it",
    ),
    ("commands/grades.rs", 1, "items named by id"),
    ("commands/map_rows.rs", 1, "shown_at"),
    ("commands/model_choices.rs", 1, "the row named by its key"),
    ("commands/name_text.rs", 1, "rows_still"),
    ("commands/scale.rs", 1, "rows_still"),
    ("commands/template_over.rs", 2, "rows_still"),
    (
        "commands/world_store.rs",
        1,
        "a map of the world, by its ids",
    ),
    ("legacy/db/grades.rs", 1, "items named by id"),
    (
        "legacy/db/sync.rs",
        1,
        "the revision the comparison was made at",
    ),
    (
        "legacy/monster_ex.rs",
        1,
        "rows named by id, read as a draft first",
    ),
    (
        "legacy/pairs_review.rs",
        2,
        "the bytes the pair was opened from; the revision",
    ),
    (
        "table_journal.rs",
        1,
        "a table as it was opened, and each step's old values",
    ),
];

#[test]
fn every_edit_door_is_known_and_an_edit_that_says_nothing_of_what_it_saw_is_refused() {
    // The doors: each `with_edit(` outside tests, counted by file.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        for at in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
            let name = at
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if at.is_dir() {
                dirs.push(at);
            } else if name.ends_with(".rs")
                && !name.ends_with("tests.rs")
                && !name.ends_with("fake_db.rs")
            {
                let text = std::fs::read_to_string(&at).unwrap();
                // An edit that asks first what it takes away goes through `guarded_edit(`, which is the same door
                // under a lock it took itself (checks/guard.rs).
                let doors = text.matches("with_edit(").count()
                    + text.matches("guarded_edit(").count()
                    - text.matches("fn with_edit(").count();
                if doors > 0 {
                    found.push((name, doors));
                }
            }
        }
    }
    found.sort();
    let mut known: Vec<_> = DOORS
        .iter()
        .map(|(file, count, _)| ((*file).to_owned(), *count))
        .collect();
    known.sort();
    assert_eq!(
        found, known,
        "an edit door was added, moved or removed: say here what it checks first"
    );

    // The four commands that may come without `seen` ask at the door.
    let commands = std::fs::read_to_string(root.join("commands/tables.rs")).unwrap();
    assert_eq!(
        commands
            .matches("seen: Option<Seen>,\n) -> CommandResult<")
            .count()
            + 1,
        4,
        "table_insert_row has more after it"
    );
    assert_eq!(
        commands
            .matches("seen_or_refused(state, table_id, seen.as_ref())?;")
            .count(),
        4
    );
    // And the map editor's own command for several rows at once.
    let rows = std::fs::read_to_string(root.join("commands/map_rows.rs")).unwrap();
    assert!(rows.contains("seen_or_refused(state, table_id, seen.map(Seen::Revision).as_ref())?;"));

    // On a table that is no map: refused, nothing changed, the table as it was. With what was seen: taken.
    let pc = Pc::new();
    let run = pc.start();
    let why = crate::commands::tables::seen_or_refused(&run.state, run.table, None).unwrap_err();
    assert_eq!(why.code, crate::commands::tables::ROWS_MOVED);
    assert!(
        why.message.contains("nothing was changed"),
        "{}",
        why.message
    );
    assert_eq!(run.levels(), ["11", "12", "13"]);
    assert!(!run.state().dirty);
    let seen = crate::commands::tables::Seen::Revision(0);
    assert!(crate::commands::tables::seen_or_refused(&run.state, run.table, Some(&seen)).is_ok());
}

fn typed(row: usize, column: &str, text: &str) -> TypedOne {
    TypedOne {
        path: at(row, column),
        text: text.to_owned(),
        was: Some("11".to_owned()),
    }
}

#[test]
fn text_typed_and_not_entered_is_kept_as_typed_and_shown_after_a_stop_never_put_in_the_table() {
    let pc = Pc::new();
    let run = pc.start();
    let keep = |run: &Run, source: &str, typed: Vec<TypedOne>| {
        run.state
            .journals
            .keep_typed(run.table, source.to_owned(), typed)
    };
    // As the window sends it: once for every key, the whole text each time; the last one counts.
    let name = "Épée «longue» 劍 \u{1F5E1} 한글";
    for end in name.char_indices().map(|(i, c)| i + c.len_utf8()) {
        keep(&run, "grid", vec![typed(0, "name_text", &name[..end])]).unwrap();
    }
    keep(
        &run,
        "quick",
        vec![
            typed(1, "required_level", "4"),
            typed(2, "required_level", "55"),
        ],
    )
    .unwrap();
    assert!(
        run.state.journals.found_typed(run.table).is_empty(),
        "its own typed text is not offered to itself"
    );
    assert!(!run.state().dirty, "typed text is no edit");
    run.stop();
    // Before the table is opened, it is named as one something was left of: no step, so no number is said.
    let told = |pc: &Pc| {
        let state = state(&pc.profile());
        open(&state, &pc.sah).unwrap();
        let left = left_now(&state).unwrap();
        left.iter().map(|l| l.steps).collect::<Vec<_>>()
    };
    assert_eq!(told(&pc), [None]);

    let run = pc.start();
    // Opened: the journal without a step is taken over, and the text stays to be read. Still named elsewhere
    // while this table is closed again without the text being removed.
    run.stop();
    assert_eq!(told(&pc), [None], "typed text whose journal is gone");
    let run = pc.start();
    assert_eq!(
        run.levels(),
        ["11", "12", "13"],
        "nothing typed is put in the table by the studio"
    );
    assert_eq!(run.cell(0, "name_text"), "Sword");
    let left = run.state.journals.found_typed(run.table);
    assert_eq!(left.len(), 1);
    let texts: Vec<_> = left[0].typed.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(texts, [name, "4", "55"]);
    assert_eq!(left[0].typed[0].path, at(0, "name_text"));
    assert_eq!(left[0].typed[0].was.as_deref(), Some("11"));
    // Typing in the new run does not touch what was left; it is there until it is given up.
    keep(&run, "grid", vec![typed(0, "required_level", "7")]).unwrap();
    assert_eq!(run.state.journals.found_typed(run.table).len(), 1);
    let stream = left[0].file.replace(".wal.typed", ".wal:x.wal.typed");
    for bad in [
        "..\\x.wal.typed",
        "other.1-1.wal.typed",
        &left[0].file.replace(".typed", ""),
        &stream,
    ] {
        assert!(
            run.state.journals.drop_typed(run.table, bad).is_err(),
            "{bad}"
        );
    }
    run.state
        .journals
        .drop_typed(run.table, &left[0].file)
        .unwrap();
    assert!(run.state.journals.found_typed(run.table).is_empty());

    // Entered or abandoned: the place holds none any more, and with no place holding any the file goes.
    let typed_files = |pc: &Pc| {
        pc.files()
            .into_iter()
            .filter(|p| p.to_string_lossy().ends_with(".typed"))
            .count()
    };
    assert_eq!(typed_files(&pc), 1);
    keep(&run, "grid", Vec::new()).unwrap();
    assert_eq!(typed_files(&pc), 0);
    // A save starts the journal again under another name: the typed text goes with it.
    keep(&run, "quick", vec![typed(1, "required_level", "9")]).unwrap();
    run.set(0, "required_level", "70");
    stage(&run.state, run.table).unwrap();
    run.set(2, "required_level", "50");
    assert_eq!(typed_files(&pc), 1);
    run.stop();
    let run = pc.start();
    let left = run.state.journals.found_typed(run.table);
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0].typed, [typed(1, "required_level", "9")]);
    // More than is kept: refused and said, what was kept before stays.
    let long = "x".repeat((1 << 20) + 1);
    let why = keep(&run, "grid", vec![typed(0, "name_text", &long)]).unwrap_err();
    assert!(why.message.contains("keeps none of it"), "{}", why.message);
    // Everything that would be written counts, not the text alone: where it was typed, and how many places of the
    // window hold some.
    let mut far = typed(0, "name_text", "a");
    far.path = vec![Step::Field(long.clone())];
    assert!(keep(&run, "grid", vec![far]).is_err());
    let many: Vec<_> = (0..9)
        .map(|i| {
            keep(
                &run,
                &format!("place {i}"),
                vec![typed(0, "name_text", "a")],
            )
            .is_ok()
        })
        .collect();
    assert_eq!(
        many,
        [true, true, true, true, true, true, true, true, false]
    );
    for i in 0..9 {
        keep(&run, &format!("place {i}"), Vec::new()).unwrap();
    }
    // A table closed has nothing typed left.
    keep(&run, "grid", vec![typed(0, "name_text", "abc")]).unwrap();
    close_table(&run.state, run.table, false).unwrap();
    drop(run);
    let run = pc.start();
    assert_eq!(
        run.state.journals.found_typed(run.table).len(),
        1,
        "what the stopped run left is still there"
    );
    assert!(
        run.state.journals.found_typed(run.table)[0]
            .typed
            .iter()
            .all(|t| t.text != "abc")
    );
}

#[test]
fn text_being_typed_in_another_window_is_not_offered() {
    let pc = Pc::new();
    let first = pc.start();
    first
        .state
        .journals
        .keep_typed(
            first.table,
            "grid".to_owned(),
            vec![typed(0, "name_text", "Sw")],
        )
        .unwrap();
    let second = pc.start();
    assert!(second.state.journals.found_typed(second.table).is_empty());
    first.stop();
    assert_eq!(second.state.journals.found_typed(second.table).len(), 1);
}

#[test]
fn a_table_no_step_leads_to_any_more_says_that_nothing_is_kept_and_keeps_the_journal_there_was() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    let before = pc.journals();
    assert_eq!(before.len(), 1);
    // The table is left as nothing saved leads to (a save that failed half way marks it so), and its bytes on disk
    // are others than the journal's: no journal of those bytes can hold all of the table's unsaved work.
    with_doc(&run.state, run.table, |doc| {
        doc.session.mark_unsaved();
        doc.on_disk = Some([9u8; 32]);
        Ok(())
    })
    .unwrap();
    let said = run.state().steps_trouble.expect("it says so");
    let held = std::fs::metadata(&before[0]).unwrap().len();
    assert!(
        said.contains("off for this table until it is saved"),
        "{said}"
    );
    // Editing goes on. Nothing is written as though it were kept: no new journal, and the old one as it was.
    run.set(2, "required_level", "50");
    assert_eq!(run.levels(), ["70", "40", "50"]);
    assert_eq!(
        pc.journals(),
        before,
        "no journal that holds only the end of the work"
    );
    assert_eq!(std::fs::metadata(&before[0]).unwrap().len(), held);
    let again = retry(&run.state, run.table).unwrap();
    assert!(again.steps_trouble.is_some(), "trying again cannot mend it");
    // A save does: from the saved bytes on, every step is kept again.
    with_doc(&run.state, run.table, |doc| {
        doc.session.mark_saved();
        doc.on_disk = Some([10u8; 32]);
        Ok(())
    })
    .unwrap();
    assert!(run.state().steps_trouble.is_none());
    run.set(0, "required_level", "71");
    run.stop();
    let now = pc.journals();
    let newest = (now.iter().find(|p| !before.contains(p))).expect("a journal of the saved bytes");
    let bytes = std::fs::read(newest).unwrap();
    let read = journal_read(&bytes).unwrap();
    assert_eq!(read.head.base, hex::encode([10u8; 32]));
    assert_eq!(read.records.len(), 1);
}

#[test]
fn an_undo_after_a_save_that_told_no_journal_is_kept_in_a_journal_of_the_saved_bytes() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    let sha = [7u8; 32];
    with_doc(&run.state, run.table, |doc| {
        doc.on_disk = Some(sha);
        doc.session.mark_saved();
        Ok(())
    })
    .unwrap();
    // Undo is no edit command: it reaches the journal all the same, and the journal is of the saved bytes by then.
    undo(&run.state, run.table).unwrap();
    assert_eq!(run.levels(), ["11", "12", "13"]);
    run.stop();
    let journal = pc.journals();
    assert_eq!(journal.len(), 1);
    let bytes = std::fs::read(&journal[0]).unwrap();
    let read = journal_read(&bytes).unwrap();
    assert_eq!(
        read.head.base,
        hex::encode(sha),
        "of the bytes the save wrote"
    );
    assert_eq!(read.records.len(), 1, "the Undo");
    let kind = journal_record(read.records[0]).map(|r| r.0);
    assert_eq!(kind, Some(studio_formats::tables::session::RECORD_BACK));
}

#[test]
fn a_left_journal_stays_until_its_steps_are_held_again_and_one_that_cannot_be_read_is_named() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.set(1, "required_level", "40");
    run.stop();
    let left = pc.journals();
    assert_eq!(left.len(), 1);

    // The table's own journal cannot be written when the steps are brought back (its place is under a file). They
    // are in the table; the left journal is still their only copy on the disk, so it stays, and the table says so.
    let run = pc.start();
    run.state
        .journals
        .lose_file(run.table, left[0].join("no.wal"));
    let back = run.recover();
    assert_eq!((back.brought, back.stopped), (2, None));
    assert_eq!(run.levels(), ["70", "40", "13"]);
    assert!(
        left[0].exists(),
        "the only copy of the steps on the disk is not removed"
    );
    assert!(run.state().steps_trouble.is_some());
    run.stop();

    // A file of the table's name that is larger than any journal the studio writes: named, never read whole, and
    // never brought back.
    let run = pc.start();
    let name = left[0].file_name().unwrap().to_string_lossy().into_owned();
    let key = name.split('.').next().unwrap();
    let huge = left[0].with_file_name(format!("{key}.1-1.wal"));
    let file = std::fs::File::create(&huge).unwrap();
    file.set_len((64 << 20) * 2 + 1).unwrap();
    drop(file);
    let found = run.found();
    let named = (found.iter().find(|f| huge.ends_with(&f.file))).expect("it is listed");
    assert!(!named.fits);
    let why = named.why.as_deref().unwrap_or("");
    assert!(why.contains("larger than any journal"), "{named:?}");
    assert!(recover(&run.state, run.table, &named.file).is_err());
    assert_eq!(run.levels(), ["11", "12", "13"]);
    std::fs::remove_file(&huge).unwrap();
}

#[test]
fn a_profile_inside_the_clients_folder_opens_no_client_so_no_journal_is_ever_written_there() {
    // The journal's own rule (no journal inside the client's folder, not after a save either) is a second guard:
    // the first is that such a client is not opened at all.
    let pc = Pc::new();
    let inside = pc.sah.parent().unwrap().join("profile");
    let refused = open(&state(&inside), &pc.sah).unwrap_err();
    assert_eq!(refused.code, "invalid_input", "{refused:?}");
    assert!(!Journals::dir(&inside).exists());
}

#[test]
fn temporary_files_a_stop_left_are_removed_and_nothing_else_is() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    run.stop();
    let dir = Journals::dir(&pc.profile());
    let (old, young) = (dir.join(".tmpAb12Cd"), dir.join(".tmpEf34Gh"));
    for path in [&old, &young] {
        std::fs::write(path, b"typed").unwrap();
    }
    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let file = OpenOptions::new().write(true).open(&old).unwrap();
    file.set_modified(hour_ago).unwrap();
    drop(file);
    // The journal is as old as that, and stays: only a temporary file is ever taken for left.
    let journal = pc.journals();
    let open = || OpenOptions::new().write(true).open(&journal[0]);
    let file = past_a_moment(open).unwrap();
    file.set_modified(hour_ago).unwrap();
    drop(file);

    let run = pc.start();
    assert!(!old.exists(), "the one a stop left");
    assert!(young.exists(), "one that may be being written now");
    assert_eq!(run.found().len(), 1, "the journal is offered as ever");
}

#[test]
fn steps_made_after_a_change_of_format_come_back_with_the_change() {
    let format =
        |run: &Run| with_doc(&run.state, run.table, |doc| Ok(info(run.table, doc).format)).unwrap();
    let pc = Pc::new();
    let run = pc.start();
    let opened = format(&run);
    run.set(0, "required_level", "70");
    let dry = switch_format(&run.state, run.table, "ep6", true, None).unwrap();
    switch_format(&run.state, run.table, "ep6", false, Some(dry.revision)).unwrap();
    let changed = format(&run);
    assert_ne!(changed, opened);
    run.set(1, "required_level", "40");
    run.stop();

    // The table opened again is in the format of its file. The change of format names, as the file it was made on,
    // the file the table was opened from: it is taken, and so is the edit made after it.
    let run = pc.start();
    assert_eq!(format(&run), opened);
    let back = run.recover();
    assert_eq!(
        (back.brought, back.of, back.stopped.clone()),
        (3, 3, None),
        "{back:?}"
    );
    assert_eq!(run.levels(), ["70", "40", "13"]);
    assert_eq!(format(&run), changed);
    // Its Undo steps came back with it: two of them take the change of format back, and the edit made after it. (The
    // table then names its form as a table does that was changed and changed back, here as in a run with no stop.)
    undo(&run.state, run.table).unwrap();
    undo(&run.state, run.table).unwrap();
    let undone = (format(&run), run.levels());
    assert_ne!(undone.0, changed);
    assert_eq!(undone.1, ["70", "12", "13"]);
    // And a stop after that: the same again, the change taken back included.
    run.stop();
    let run = pc.start();
    let back = run.recover();
    assert_eq!(back.stopped, None, "{back:?}");
    assert_eq!((format(&run), run.levels()), undone);
}

#[test]
fn a_code_page_changed_in_place_starts_the_journal_again_under_the_new_page() {
    let pc = Pc::new();
    let run = pc.start();
    run.set(0, "required_level", "70");
    let before = pc.journals();
    // As a client's page is changed for a table whose bytes stay as they are: the session's page alone.
    let other = with_doc(&run.state, run.table, |doc| {
        let other = ["windows-1252", "windows-1251"]
            .into_iter()
            .filter_map(|label| CodePage::from_label(label).ok())
            .find(|page| page.label() != doc.session.code_page.label());
        doc.session.code_page = other.expect("another code page");
        Ok(doc.session.code_page)
    })
    .unwrap();
    run.set(1, "required_level", "40");
    run.stop();
    let now = pc.journals();
    assert_eq!(now.len(), 1, "{now:?}");
    assert_ne!(
        now, before,
        "a journal under the new page, the old one gone"
    );
    let bytes = std::fs::read(&now[0]).unwrap();
    let read = journal_read(&bytes).unwrap();
    assert_eq!(read.head.page, other.label());
    assert_eq!(
        read.records.len(),
        2,
        "both steps, the one made under the old page too"
    );
}

/// Edits kept under one code page, and a table that is shown in another after the stop (its page is told by its texts
/// now, or was given back to Automatic meanwhile): they are offered, named as of the other page and not brought
/// back; given that page by hand, the table takes them back whole.
#[test]
fn steps_kept_under_another_code_page_wait_until_the_table_is_shown_in_it() {
    use crate::legacy::route::pages::{reset_pages, set_pages};
    let pc = Pc::new();
    let run = pc.start();
    assert_eq!(
        set_pages(&run.state, &[run.table], "windows-1251").unwrap()[0].why,
        None
    );
    run.set(0, "required_level", "70");
    run.set(1, "name_text", "Меч");
    run.stop();

    let run = pc.start();
    // The owner's request "Preserve manual selection and Reset to Auto": the page chosen by hand is the table's
    // again when it opens, so the steps fit at once; they wait only once the table is back on its automatic page.
    let left = run.found();
    assert_eq!((left.len(), left[0].fits), (1, true), "{left:?}");
    assert_eq!(reset_pages(&run.state, &[run.table])[0].why, None);
    let left = run.found();
    assert_eq!((left.len(), left[0].fits), (1, false), "{left:?}");
    let why = left[0].why.as_deref().unwrap();
    assert!(
        why.contains("code page windows-1251") && why.contains("code page windows-1252"),
        "{why}"
    );
    assert!(recover(&run.state, run.table, &left[0].file).is_err());
    assert_eq!(run.levels(), ["11", "12", "13"]);
    assert_eq!(run.found().len(), 1, "the kept steps are still there");

    assert_eq!(
        set_pages(&run.state, &[run.table], "windows-1251").unwrap()[0].why,
        None
    );
    let left = run.found();
    assert!(left[0].fits, "{left:?}");
    let back = recover(&run.state, run.table, &left[0].file).unwrap();
    assert_eq!((back.brought, back.of, back.stopped), (2, 2, None));
    assert_eq!(run.levels(), ["70", "12", "13"]);
    assert_eq!(run.cell(1, "name_text"), "Меч");
}

/// Two clients' item tables open in one studio: an action over both, as a repair of references over two tables
/// tells their journals of it.
struct Two {
    state: AppState,
    tables: [u64; 2],
}

const ACTION: &str = "Repair references";

impl Two {
    fn start(pc: &Pc, other: &Path) -> Self {
        let state = state(&pc.profile());
        let table = |sah: &Path| {
            let id = open(&state, sah).unwrap().id;
            let at = entry(&state, id, r"Item\Item.SData");
            block_on(open_table(&state, id, at)).unwrap().table_id
        };
        let tables = [table(&pc.sah), table(other)];
        Self { state, tables }
    }

    fn set(&self, table: usize, row: usize, value: &str) {
        with_edit(&self.state, self.tables[table], |doc| {
            Ok(doc.session.set(&at(row, "required_level"), value)?)
        })
        .unwrap();
    }

    /// A step in each table with the action's mark before it; `closed`: the tables whose journal also got the mark
    /// after it, which says that table's part is all there. A table left open is one the stop came inside of.
    fn act_cut(&self, group: u64, value: &str, closed: [bool; 2]) {
        // The tables by their names, as an action names them: here the two clients' tables have one name.
        let title = |table: u64| with_doc(&self.state, table, |doc| Ok(doc.title.clone())).unwrap();
        let names = self.tables.map(title).to_vec();
        let on = |table: usize, f: &dyn Fn(&mut Session)| {
            with_doc(&self.state, self.tables[table], |doc| {
                f(&mut doc.session);
                Ok(())
            })
            .unwrap();
        };
        for table in [0, 1] {
            on(table, &|s| s.tell_part(group, ACTION, &names));
            self.set(table, 1, value);
            if closed[table] {
                on(table, &|s| s.tell_part(group, ACTION, &names));
            }
        }
    }

    /// A step in each table, and each journal told that its step is a part of the action `group`; `whole`: the
    /// tables whose journals are told that every part is made, after the disk holds every part.
    fn act(&self, group: u64, value: &str, whole: &[usize]) {
        self.act_cut(group, value, [true, true]);
        // As the action itself does: the last step of each table is its part.
        crate::undo_group::tie_tables(&mut self.state.tables(), ACTION, &self.tables, group);
        let on = |table: usize, f: &dyn Fn(&mut Session)| {
            with_doc(&self.state, self.tables[table], |doc| {
                f(&mut doc.session);
                Ok(())
            })
            .unwrap();
        };
        for table in [0, 1] {
            on(table, &|s| s.hold_steps());
        }
        for &table in whole {
            on(table, &|s| s.tell_whole(group));
        }
    }

    fn level(&self, table: usize, row: usize) -> String {
        with_doc(&self.state, self.tables[table], |doc| {
            let view = doc
                .session
                .view(&[Step::Field("items".into())], row, 1, "", None, None)?;
            let column = view.columns.iter().position(|c| c.key == "required_level");
            Ok(view.rows[0].cells[column.unwrap()].text.clone())
        })
        .unwrap()
    }

    fn found(&self, table: usize) -> Vec<Found> {
        found(&self.state, self.tables[table]).unwrap()
    }

    /// The journals an earlier run left of the table. That run's thread that asks the disk to hold the journals
    /// may still have one open for a moment after the run was dropped, which a studio that really stopped never
    /// has: waited out here, so that no test reads a journal in use as none left.
    fn left(&self, table: usize) -> Vec<Found> {
        for _ in 0..200 {
            let left = self.found(table);
            if !left.is_empty() {
                return left;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Vec::new()
    }

    fn recover(&self, table: usize) -> Recovered {
        let left = self.left(table);
        assert_eq!(left.len(), 1, "{left:?}");
        recover(&self.state, self.tables[table], &left[0].file).unwrap()
    }

    fn state(&self, table: usize) -> TableState {
        with_doc(&self.state, self.tables[table], |doc| Ok(doc_state(doc))).unwrap()
    }
}

fn second_client(pc: &Pc) -> PathBuf {
    client_of(
        &pc.dir.path().join("EP5 other"),
        &[("Item", vec![("Item.SData", items())])],
    )
}

/// A studio that stops while an action over two tables is written, before any journal was told that every table
/// has its part: no table gets its part back, each says which action was cut off, and the steps before it come
/// back as ever. Nothing of the action is there to undo or to redo.
#[test]
fn a_part_of_an_action_cut_off_by_a_stop_is_brought_back_in_no_table_and_is_said() {
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.set(0, 0, "70");
    two.act(7, "44", &[]);
    assert_eq!(
        (two.level(0, 1), two.level(1, 1)),
        ("44".into(), "44".into())
    );
    drop(two);

    // Before either table is opened, both are named, without a number: what of the action comes back is settled
    // only by the table's own look (here one step in the first, none in the second).
    {
        let state = state(&pc.profile());
        let ids = [&pc.sah, &other].map(|sah| open(&state, sah).unwrap().id);
        let left = left_now(&state).unwrap();
        let named = |id: u64| left.iter().filter(|l| l.archive_id == id).count();
        assert_eq!(ids.map(named), [1, 1], "{left:?}");
        assert!(left.iter().all(|l| l.steps.is_none()), "{left:?}");
    }

    let two = Two::start(&pc, &other);
    let said = |part: &Part| (part.name.clone(), part.tables.len());
    for (table, steps) in [(0, 1), (1, 0)] {
        let left = two.found(table);
        assert_eq!(
            left.len(),
            1,
            "a journal that says so is not removed unread"
        );
        assert_eq!((left[0].steps, left[0].fits), (steps, true), "{left:?}");
        assert_eq!(
            left[0].cut_off.iter().map(said).collect::<Vec<_>>(),
            [(ACTION.to_owned(), 2)]
        );
        let back = two.recover(table);
        assert_eq!(
            (back.brought, back.of, back.stopped.clone()),
            (steps, steps, None)
        );
        assert_eq!(back.cut_off.len(), 1);
        assert!(back.parts.is_empty());
        assert_eq!(two.level(table, 1), "12", "the part is not in the table");
        let now = two.state(table);
        assert_eq!((now.can_undo, now.can_redo), (steps == 1, false), "{now:?}");
        assert!(two.found(table).is_empty(), "read and brought back: gone");
    }
    assert_eq!(two.level(0, 0), "70", "the step before the action is back");
    // A second stop brings no part of it back either: it is in no journal now.
    drop(two);
    let two = Two::start(&pc, &other);
    assert_eq!(two.recover(0).brought, 1);
    assert_eq!(
        (two.level(0, 1), two.level(1, 1)),
        ("12".into(), "12".into())
    );
    assert!(two.found(1).is_empty());
}

/// The word that every table has its part reaches a journal only once the disk holds every part. A stop after the
/// first journal has the word and before the second: both tables get their parts back, whichever is asked first,
/// and each says that its step is a part of an action over these tables.
#[test]
fn an_action_one_journal_says_is_whole_is_brought_back_in_every_table() {
    for whole in [&[0][..], &[0, 1]] {
        for first in [0, 1] {
            let pc = Pc::new();
            let other = second_client(&pc);
            let two = Two::start(&pc, &other);
            two.act(9, "55", whole);
            drop(two);

            let two = Two::start(&pc, &other);
            for table in [first, 1 - first] {
                let left = two.found(table);
                assert_eq!(
                    (left[0].steps, left[0].cut_off.len()),
                    (1, 0),
                    "{whole:?} {first}"
                );
                let back = two.recover(table);
                assert_eq!((back.brought, back.cut_off.len()), (1, 0));
                assert_eq!(back.parts.len(), 1, "it is said to be a part");
                assert_eq!(two.level(table, 1), "55");
            }
            // And after another stop, from the tables' own journals.
            drop(two);
            let two = Two::start(&pc, &other);
            for table in [1 - first, first] {
                assert_eq!(two.recover(table).brought, 1, "{whole:?} {first}");
                assert_eq!(two.level(table, 1), "55");
            }
        }
    }
}

/// A stop inside one table's part: its journal has the mark that a part follows and the step, and not the mark
/// after it. That step is no edit of its own: it is left out and said, in the table the stop came inside of and in
/// the one whose part was all there.
#[test]
fn a_stop_inside_a_tables_part_brings_back_no_step_of_it() {
    for closed in [[true, false], [false, false], [false, true]] {
        let pc = Pc::new();
        let other = second_client(&pc);
        let two = Two::start(&pc, &other);
        two.set(0, 0, "70");
        two.act_cut(11, "44", closed);
        drop(two);

        let two = Two::start(&pc, &other);
        for (table, steps) in [(0, 1), (1, 0)] {
            let left = two.found(table);
            assert_eq!((left[0].steps, left[0].fits), (steps, true), "{closed:?}");
            assert_eq!(left[0].cut_off.len(), 1, "{closed:?}: it is said");
            let back = two.recover(table);
            assert_eq!(
                (back.brought, back.of, back.cut_off.len(), back.parts.len()),
                (steps, steps, 1, 0),
                "{closed:?}"
            );
            assert_ne!(two.level(table, 1), "44", "{closed:?}: no part is back");
        }
        assert_eq!(two.level(0, 0), "70", "the edit before the action is back");
    }
}

/// Another journal's word that an action is whole answers only for that action: its number, its name and its
/// tables. A number alone is not it: an action cut off in this run is not made whole by an older action that had
/// the same number.
#[test]
fn another_actions_word_that_it_is_whole_answers_for_no_other_action() {
    use std::collections::HashSet;
    let names = |tables: &[&str]| tables.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
    let mark = journal_part_record(3, 12, "Repair references", &names(&["a", "b"]));
    // The marks around this table's part, as its journal holds them; the step between them is no matter here.
    let records: Vec<&[u8]> = vec![&mark, &mark];
    let said = |whole: HashSet<Action>| Elsewhere {
        whole,
        unread: Vec::new(),
    };
    let cut = |elsewhere: HashSet<Action>| {
        Parts::of(&records, &|| said(elsewhere.clone()))
            .cut_off
            .len()
    };
    let other = |name: &str, tables: &[&str]| HashSet::from([(12, name.to_owned(), names(tables))]);
    assert_eq!(cut(HashSet::new()), 1, "no word anywhere: cut off");
    assert_eq!(
        cut(other("Repair references", &["a", "b"])),
        0,
        "its own action"
    );
    assert_eq!(cut(other("Give numbers", &["a", "b"])), 1, "another name");
    assert_eq!(
        cut(other("Repair references", &["a", "c"])),
        1,
        "other tables"
    );
    // What another journal said is whole is written for the journal that takes the steps over.
    let whole = Parts::of(&records, &|| said(other("Repair references", &["a", "b"])));
    assert_eq!(whole.said_whole.len(), 1);
    assert_eq!(journal_whole(&whole.said_whole[0]), Some(12));
    // A journal that did not read may hold the word: the part is not called cut off on a guess, it is not known.
    let unread = || Elsewhere {
        whole: HashSet::new(),
        unread: vec!["other.wal".to_owned()],
    };
    assert_eq!(Parts::of(&records, &unread).unsure, ["other.wal"]);
    assert!(
        Parts::of(&records, &|| said(HashSet::new()))
            .unsure
            .is_empty()
    );
}

/// The number an action's records carry is of that action alone: two made one after the other differ, and neither
/// is the small count a run starts again from.
#[test]
fn an_actions_number_is_not_one_another_run_gives_again() {
    use crate::undo_group::action_number;
    let numbers: std::collections::HashSet<u64> = (0..1000).map(|_| action_number()).collect();
    assert_eq!(numbers.len(), 1000);
    assert!(numbers.iter().all(|n| *n > 1 << 32));
}

/// A whole action brought back after a stop is one action again: while only one table has its part back, its Undo
/// asks before it goes there alone; once both have theirs, one Undo takes both back and one Redo makes both again.
#[test]
fn an_action_brought_back_in_every_table_is_one_undo_and_one_redo_again() {
    use crate::undo_group::{Way, step};
    let pc = Pc::new();
    let other = second_client(&pc);
    let two = Two::start(&pc, &other);
    two.act(1 << 40, "55", &[0, 1]);
    drop(two);

    let two = Two::start(&pc, &other);
    two.recover(0);
    let tied = two.state(0).undo_group.expect("the part is tied again");
    assert_eq!((tied.name.as_str(), tied.tables.len()), (ACTION, 2));
    let not_back = |g: &StepGroup| {
        g.tables
            .iter()
            .filter(|t| t.id == GroupTable::NOT_BACK)
            .count()
    };
    assert_eq!(not_back(&tied), 1, "the other table's part is not back yet");
    let asked = step(&two.state, two.tables[0], Way::Undo, None).unwrap_err();
    assert_eq!(asked.code, "undo_here");
    assert!(
        asked
            .message
            .contains("has not had its kept edits brought back"),
        "{}",
        asked.message
    );
    assert_eq!(two.level(0, 1), "55", "a question changes nothing");

    let back = two.recover(1);
    let tied = back
        .state
        .undo_group
        .expect("tied, and said in what recovery returns");
    assert_eq!(not_back(&tied), 0);
    let ids: Vec<u64> = tied.tables.iter().map(|t| t.id).collect();
    assert!(
        ids.contains(&two.tables[0]) && ids.contains(&two.tables[1]),
        "{ids:?}"
    );
    assert_eq!(
        not_back(&two.state(0).undo_group.unwrap()),
        0,
        "the first knows it too"
    );

    // One Undo from either table takes both; one Redo from the other makes both again.
    step(&two.state, two.tables[1], Way::Undo, None)
        .unwrap()
        .unwrap();
    assert_ne!(two.level(0, 1), "55");
    assert_ne!(two.level(1, 1), "55");
    assert!(!two.state(0).dirty && !two.state(1).dirty);
    step(&two.state, two.tables[0], Way::Redo, None)
        .unwrap()
        .unwrap();
    assert_eq!(
        (two.level(0, 1), two.level(1, 1)),
        ("55".into(), "55".into())
    );

    // After another stop the same holds, from the tables' own journals.
    drop(two);
    let two = Two::start(&pc, &other);
    two.recover(1);
    two.recover(0);
    step(&two.state, two.tables[0], Way::Undo, None)
        .unwrap()
        .unwrap();
    assert_ne!(two.level(1, 1), "55", "both go back together");
}

/// A part with work after it stays, also without the word that the action is whole: the steps after it were made
/// on the table with it. The other table's part then stays too, whichever is brought back first: its journal holds
/// all of it, and the first one's journal shows that the action was made.
#[test]
fn a_part_with_steps_after_it_is_brought_back_with_them_and_so_is_the_other_tables() {
    for order in [[0, 1], [1, 0]] {
        let pc = Pc::new();
        let other = second_client(&pc);
        let two = Two::start(&pc, &other);
        two.act(3, "33", &[]);
        two.set(0, 1, "34");
        drop(two);
        let two = Two::start(&pc, &other);
        for table in order {
            let back = two.recover(table);
            let steps = [2, 1][table];
            assert_eq!(
                (back.brought, back.cut_off.len(), back.parts.len()),
                (steps, 0, 1),
                "{order:?}: table {table}"
            );
        }
        assert_eq!(
            (two.level(0, 1), two.level(1, 1)),
            ("34".into(), "33".into()),
            "{order:?}"
        );
    }
}

#[path = "table_journal_actions_tests.rs"]
mod actions;
#[path = "table_journal_late_tests.rs"]
mod late;
