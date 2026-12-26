//! An action over several tables that is made in all of them or in none, also for a studio that stops part way.
//!
//! While the action is made, no table's crash journal is told anything: what each table would have told is held back.
//! An action that fails takes back what it wrote ([`Together::give_up`]) and what was held is dropped, so no journal
//! holds a step of it or the Undo of one, and a studio started again has no part of it to bring back or to redo. An
//! action that is made ([`Together::done`]) tells each journal that a part of an action over these tables follows
//! (`RECORD_PART`), then what was held, then the same word again, which says the part is all there; and, once the
//! disk holds every table's part and no journal is in trouble, that the action is whole (`RECORD_WHOLE`). No record
//! of a part is ever in a journal without the word before it, so a studio that stops at any point in between finds
//! parts without the last word and brings none of them back ([`crate::table_journal`]). The action's number in
//! these records is one no other action has, in this run or another ([`action_number`]).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use studio_formats::tables::session::{BeforeStep, StepSink};

use super::{ListStep, Tables, tie_tables, tie_tables_and_files};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc};

/// A number for an action's records in the journals that no other action has: the journals of a folder are read
/// together, also those an earlier run left, so a count that starts again with every run would let one action's
/// "whole" answer for another. The time in nanoseconds, the process and a count of this run, mixed.
pub(crate) fn action_number() -> u64 {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // Truncation is the point: the low 64 bits of the nanoseconds turn over every 584 years.
    #[allow(clippy::cast_possible_truncation)]
    let time = nanos as u64;
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    time ^ u64::from(std::process::id()).rotate_left(40) ^ count.rotate_left(52)
}

/// In the words of [`Together::give_up`] when a table could not be taken back: then something was changed, and a
/// caller that adds "nothing was changed" to a refusal leaves that out.
pub(crate) const STUCK: &str = "could not be taken back";

/// What a table told its journal while the action was made.
#[derive(Debug, Clone, Default)]
struct Held(Arc<Mutex<Vec<Vec<u8>>>>);

impl StepSink for Held {
    fn keep(&mut self, record: Vec<u8>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(record);
    }
}

pub(crate) struct Together {
    /// Each table's journal, taken out while the action is made, and what the table told meanwhile.
    journals: Vec<(u64, Box<dyn StepSink>, Held)>,
    /// The tables a step was made in, each with how it stood before, in the order they were made.
    made: Vec<(u64, BeforeStep)>,
    /// Tables that may hold values no step holds: an edit that failed part way, a step that could not be taken back.
    broke: Vec<u64>,
}

impl Together {
    /// Before the first table changes: the journals of `ids` are told nothing from here on.
    pub(crate) fn begin(
        state: &AppState,
        tables: &mut Tables,
        ids: impl IntoIterator<Item = u64>,
    ) -> Self {
        let mut journals = Vec::new();
        for id in ids {
            let Some(doc) = tables.get_mut(&id) else {
                continue;
            };
            if journals.iter().any(|(held, _, _)| *held == id) {
                continue;
            }
            state.journals.settle(id, doc);
            if let Some(sink) = doc.session.stop_keeping() {
                let held = Held::default();
                doc.session.keep_steps(Box::new(held.clone()));
                journals.push((id, sink, held));
            }
        }
        Self {
            journals,
            made: Vec::new(),
            broke: Vec::new(),
        }
    }

    /// One table's part: `act` makes at most one step. A part that fails is the error; the caller gives up.
    pub(crate) fn step<T>(
        &mut self,
        tables: &mut Tables,
        id: u64,
        act: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
    ) -> CommandResult<T> {
        self.part(tables, id, true, act)
    }

    /// The last table's part, where its step may be joined to the step before it: it is never taken back alone,
    /// and nothing is made after it that could fail.
    pub(crate) fn last<T>(
        &mut self,
        tables: &mut Tables,
        id: u64,
        act: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
    ) -> CommandResult<T> {
        self.part(tables, id, false, act)
    }

    fn part<T>(
        &mut self,
        tables: &mut Tables,
        id: u64,
        back: bool,
        act: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
    ) -> CommandResult<T> {
        let doc = tables
            .get_mut(&id)
            .ok_or_else(|| CommandError::not_found(format!("table {id} is not open")))?;
        let (revision, before) = (doc.session.revision(), doc.session.before_step());
        let done = act(doc);
        let moved = doc.session.revision() != revision;
        match (&done, moved) {
            (Ok(_), true) if back => self.made.push((id, before)),
            (Err(_), true) => self.broke.push(id),
            _ => {}
        }
        done
    }

    /// How many tables a step was made in so far.
    pub(crate) fn made(&self) -> usize {
        self.made.len()
    }

    /// The action failed with `why`: every table written so far is taken back, also when one of them cannot be,
    /// which is then named in the error. No journal holds anything of the action.
    pub(crate) fn give_up(mut self, tables: &mut Tables, why: CommandError) -> CommandError {
        let mut stuck = Vec::new();
        for (id, before) in std::mem::take(&mut self.made).into_iter().rev() {
            if let Some(doc) = tables.get_mut(&id)
                && !matches!(doc.session.undo_for_good(before), Ok(true))
            {
                stuck.push(doc.title.clone());
                self.broke.push(id);
            }
        }
        for (id, sink, _) in self.journals {
            if let Some(doc) = tables.get_mut(&id) {
                doc.session.keep_steps(sink);
            }
        }
        for id in self.broke {
            if let Some(doc) = tables.get_mut(&id) {
                doc.session.tell_broke();
            }
        }
        if stuck.is_empty() {
            return why;
        }
        CommandError::new(
            why.code,
            format!(
                "{}. What was already changed in {} {STUCK}: undo it there",
                why.message,
                stuck.join(", ")
            ),
        )
    }

    /// The action `name` is made, and `changed` are the tables it made a step in: each journal is told what its
    /// table held back, and with more than one table the steps are one Undo and each journal says so.
    pub(crate) fn done(self, state: &AppState, tables: &mut Tables, name: &str, changed: &[u64]) {
        self.done_with(state, tables, name, changed, None);
    }

    /// [`Together::done`] for an action that also did `files` to a client's change list (a copy that got files of
    /// its own): the tables' steps and the files are one Undo, also where only one table has a step. The files
    /// are in no journal; after a stop the tables' parts come back as the action over the tables alone.
    pub(crate) fn done_with(
        self,
        state: &AppState,
        tables: &mut Tables,
        name: &str,
        changed: &[u64],
        files: Option<(u64, ListStep)>,
    ) {
        let ids: Vec<u64> = self.journals.iter().map(|(id, _, _)| *id).collect();
        // An earlier action that waited for the disk to hold a table's part is said to be whole first, where it
        // holds it now.
        state.journals.tell_whole_late(tables);
        let several = changed.len() > 1;
        let group = action_number();
        let title = |id: &u64| tables.get(id).map(|doc| doc.title.clone());
        let titles: Vec<String> = changed.iter().filter_map(title).collect();
        for (id, mut sink, held) in self.journals {
            let told = std::mem::take(&mut *held.0.lock().unwrap_or_else(PoisonError::into_inner));
            let Some(doc) = tables.get_mut(&id) else {
                for record in told {
                    sink.keep(record);
                }
                continue;
            };
            doc.session.keep_steps(sink);
            // The word that a part follows is in the journal before any record of the part, and again after the
            // last: a studio that stops between two of these writes leaves no step that reads as an edit of its
            // own.
            let part = several && changed.contains(&id);
            if part {
                doc.session.tell_part(group, name, &titles);
            }
            doc.session.tell_held(told);
            if part {
                doc.session.tell_part(group, name, &titles);
            }
        }
        match files {
            Some(files) => tie_tables_and_files(tables, name, changed, group, files),
            None if several => tie_tables(tables, name, changed, group),
            None => {}
        }
        if several {
            for id in changed {
                if let Some(doc) = tables.get_mut(id) {
                    doc.session.hold_steps();
                }
            }
            // The word that all parts are made goes to no journal before the disk holds every part: where any
            // journal has it, every table's part is to be had. A table whose steps are not kept, or whose journal
            // is in trouble, has no part on the disk, so then no journal gets the word, and a studio that stops
            // brings back no part of the action rather than some.
            let held = |id: &u64| {
                tables
                    .get_mut(id)
                    .is_some_and(|d| d.session.steps_on_disk())
            };
            if changed.iter().all(held) {
                for id in changed {
                    if let Some(doc) = tables.get_mut(id) {
                        doc.session.tell_whole(group);
                    }
                }
            } else {
                // Said once the disk does hold them ([`crate::table_journal::Journals::tell_whole_late`]); the
                // table whose steps are not kept says so itself until then.
                state.journals.whole_later(group, changed);
                tracing::warn!(
                    "{name}: a table's steps are not held, so no journal says the action is whole yet"
                );
            }
        }
        for id in ids {
            if let Some(doc) = tables.get_mut(&id) {
                state.journals.settle(id, doc);
            }
        }
    }
}
