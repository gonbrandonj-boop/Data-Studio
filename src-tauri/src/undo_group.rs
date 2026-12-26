//! One Undo over several tables and files (B17): a step of a table that is a part of a larger action ([`StepGroup`]) is
//! undone and redone with every other part of it, or not at all.
//!
//! Everything is looked at first, with the tables locked; then the tables step, then the client's change list is put as it
//! was. A part that fails steps the others back.

use std::collections::HashMap;
use std::sync::Arc;

use studio_formats::tables::Session;
use studio_formats::tables::session::{GroupTable, Marks, StepGroup};

use crate::commands::tables::{TableState, state_of};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::ListStep;
use crate::state::{AppState, TableDoc};

mod together;
#[cfg(test)]
pub(crate) use together::action_number;
pub(crate) use together::{STUCK, Together};

pub(crate) type Tables = HashMap<u64, TableDoc>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Undo,
    Redo,
}

impl Way {
    fn group(self, session: &Session) -> Option<&StepGroup> {
        match self {
            Self::Undo => session.undo_group(),
            Self::Redo => session.redo_group(),
        }
    }

    fn step(self, session: &mut Session) -> CommandResult<bool> {
        Ok(match self {
            Self::Undo => session.undo()?,
            Self::Redo => session.redo()?,
        })
    }

    fn back(self) -> Self {
        match self {
            Self::Undo => Self::Redo,
            Self::Redo => Self::Undo,
        }
    }
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Undoes or redoes the action the next step of table `table_id` is a part of; `None`: its step is its own.
///
/// `over`: the token of the question the user said yes to: a file changed outside is written over, or the step of this
/// table alone is taken out of an action that cannot be whole any more ([`alone`]), and is then its own.
pub(crate) fn step(
    state: &AppState,
    table_id: u64,
    way: Way,
    over: Option<&str>,
) -> CommandResult<Option<TableState>> {
    let group = {
        let tables = state.tables();
        let doc = (tables.get(&table_id))
            .ok_or_else(|| CommandError::not_found(format!("table {table_id} is not open")))?;
        match way.group(&doc.session) {
            Some(group) => group.clone(),
            None => return Ok(None),
        }
    };
    let done = match alone(state, table_id, &group, way, over) {
        Ok(true) => return Ok(None),
        Err(e) => Err(e),
        Ok(false) => match group.files.clone().map(Arc::downcast::<ListStep>) {
            None => with_tables(state, &group, way, |_| Ok(())).map(|()| None),
            Some(Ok(list)) => step_list(state, &group, &list, way),
            Some(Err(_)) => Err(CommandError::new(
                "internal",
                "what it did to files is not known",
            )),
        },
    };
    let files_note = done.map_err(|e| {
        // A question: a yes sends its token back.
        if e.token.is_some() {
            return e;
        }
        let what = match way {
            Way::Undo => "undone",
            Way::Redo => "redone",
        };
        let why = e.message.trim_end_matches('.');
        CommandError::new(
            if e.code == "internal" { e.code } else { "invalid_input" },
            format!("\"{}\" was not {what}: {why}. It goes in one step or not at all, so nothing changed.", group.name),
        )
    })?;
    let tables = state.tables();
    let doc = (tables.get(&table_id))
        .ok_or_else(|| CommandError::not_found(format!("table {table_id} is not open")))?;
    tracing::info!(
        "{way:?}: {} over {} table(s)",
        group.name,
        group.tables.len()
    );
    Ok(Some(TableState {
        files_note: files_note.map(str::to_owned),
        ..state_of(&doc.session)
    }))
}

/// Whether the step of table `table_id` is its own now: another table of `group` was closed, or lost the step, so the
/// action can never go as one again, and `over` is the yes to the question whether it goes here alone. Without that
/// yes, the question; with files in the action, a refusal.
fn alone(
    state: &AppState,
    table_id: u64,
    group: &StepGroup,
    way: Way,
    over: Option<&str>,
) -> CommandResult<bool> {
    let mut tables = state.tables();
    let gone = group.tables.iter().find_map(|t| match tables.get(&t.id) {
        None if t.id == GroupTable::NOT_BACK => {
            Some((t, "has not had its kept edits brought back"))
        }
        None => Some((t, "was closed since")),
        Some(d) if !d.session.holds_group(group.id) => {
            Some((t, "does not have this step any more"))
        }
        Some(_) => None,
    });
    let Some((gone, why)) = gone else {
        return Ok(false);
    };
    let why = format!("{} {why}", file_of(&gone.title));
    if group.files.is_some() {
        return Err(refuse(format!(
            "{why}, and the action also changed files: with only a part of it taken back, a row could name a file that \
             is not there"
        )));
    }
    let Some(doc) = tables.get_mut(&table_id).filter(|d| d.older.is_none()) else {
        return Ok(false);
    };
    let token = format!("{way:?} {} {table_id} {}", group.id, doc.session.revision());
    if over == Some(token.as_str()) {
        return Ok(doc.session.untie(way == Way::Redo));
    }
    let (code, done) = match way {
        Way::Undo => ("undo_here", "undone"),
        Way::Redo => ("redo_here", "redone"),
    };
    let others = group.tables.iter().filter(|t| t.id != table_id);
    let others: Vec<&str> = others.map(|t| file_of(&t.title)).collect();
    Err(CommandError {
        token: Some(token),
        ..CommandError::new(
            code,
            format!(
                "{why}, so \"{}\" cannot be {done} in one step any more. If it is {done} only in this table, these stay \
                 as they are: {}.",
                group.name,
                others.join(", ")
            ),
        )
    })
}

/// Steps every table of `group`, then runs `files`; a failure steps them back.
fn with_tables(
    state: &AppState,
    group: &StepGroup,
    way: Way,
    files: impl FnOnce(&mut Tables) -> CommandResult<()>,
) -> CommandResult<()> {
    let mut tables = state.tables();
    for GroupTable { id, title } in &group.tables {
        let title = file_of(title);
        let doc = tables
            .get(id)
            .ok_or_else(|| refuse(format!("{title} was closed since")))?;
        if doc.older.is_some() {
            return Err(refuse(format!("{title} is read-only now")));
        }
        if way.group(&doc.session).map(|g| g.id) == Some(group.id) {
            continue;
        }
        return Err(refuse(match (doc.session.holds_group(group.id), way) {
            (true, Way::Undo) => format!("{title} was changed since: undo that there first"),
            (true, Way::Redo) => format!("{title} is at another step: undo or redo there first"),
            (false, _) => format!("{title} does not have this step any more"),
        }));
    }
    let mut stepped: Vec<u64> = Vec::new();
    let mut done = Ok(());
    for GroupTable { id, .. } in &group.tables {
        done = match tables.get_mut(id) {
            Some(doc) => way.step(&mut doc.session).map(|_| ()),
            None => Err(CommandError::not_found(format!("table {id} is not open"))),
        };
        if done.is_err() {
            break;
        }
        stepped.push(*id);
    }
    let done = done.and_then(|()| files(&mut tables));
    if done.is_err() {
        for id in stepped.iter().rev() {
            if let Some(doc) = tables.get_mut(id) {
                way.back().step(&mut doc.session)?;
            }
        }
    }
    done
}

/// The file's own name of a table's title.
fn file_of(title: &str) -> &str {
    title.rsplit(['\\', '/']).next().unwrap_or(title)
}

/// What an Undo says of new files it left in the change list.
const FILES_STAY: &str = "Its new files stay in the client's change list, because a table saved since names them: \
     undo them there if they are not wanted.";
/// What a step says of new files after the client was saved.
const FILES_SAVED: &str =
    "The client was saved or changed since, so its new files stay as they are.";

/// What a step says of a file of the client that was changed again since the action.
const FILES_LEFT: &str = "A file of it was changed again in the client's change list since, so that file stays as it \
     is now.";
/// The same of Redo, where the file then lacks what the action put into it.
const FILES_LEFT_REDO: &str = "A file of it was changed again in the client's change list since, so that file stays as \
     it is now and does not get what this action put into it: a copy's own icon may be without its picture. Look at \
     it in the icon picker.";

/// Steps the tables of `group` and what it did to the files. Answers what is to be said of files it left alone.
fn step_list(
    state: &AppState,
    group: &StepGroup,
    list: &ListStep,
    way: Way,
) -> CommandResult<Option<&'static str>> {
    let held = list.hold(state)?;
    // New files alone (a copy's own look) are left where they are in two cases, so the tables' steps never wait for
    // them for ever. The client was saved or changed since: the files are no longer this step's to move. And on
    // Undo, a table of the action that was saved with the step in it names them in its saved file, so they stay in
    // the list, where they are shown and can be taken out. That is asked of where the table was saved, not of
    // whether it is unsaved now: an edit saved and undone since leaves it unsaved, with the step in its saved file
    // all the same. The list is held, so no table of this client is saved meanwhile.
    let stays = match list.only_files() {
        false => None,
        true if list.client_moved_on(state, &held)? => Some(FILES_SAVED),
        true => {
            let tables = state.tables();
            let saved = |t: &GroupTable| {
                (tables.get(&t.id)).is_some_and(|d| d.session.saved_may_hold_last_step())
            };
            (way == Way::Undo && group.tables.iter().any(saved)).then_some(FILES_STAY)
        }
    };
    // Files that name each other's rows (a costume's) which an Undo left in the list are found there by its Redo,
    // which then steps the tables alone, as that Undo did.
    let in_place =
        way == Way::Redo && stays.is_none() && list.in_place() && list.files_there(state, &held)?;
    if stays.is_none() && !in_place {
        list.refuse_open(state)?;
    }
    let left = std::cell::Cell::new(false);
    with_tables(state, group, way, |tables| {
        if let Some(why) = stays {
            tracing::info!("{}: stepped in its tables only. {why}", group.name);
            return Ok(());
        }
        if in_place {
            tracing::info!(
                "{}: stepped in its tables only: its files stayed in the list",
                group.name
            );
            return Ok(());
        }
        let put = list.put(state, &held, way)?;
        left.set(put.left);
        for doc in group.tables.iter().map(|t| t.id) {
            if let Some(doc) = tables.get_mut(&doc).filter(|d| Some(d.entry) == list.entry) {
                doc.session.mark_saved();
                (doc.on_disk, doc.from_staged) = (put.on_disk, put.staged);
            }
        }
        Ok(())
    })?;
    // Noted only for a step that was made: a refused one leaves what the last one noted. A client saved since has
    // the files for good, whatever was noted.
    if stays != Some(FILES_SAVED) {
        list.left_in_place(stays == Some(FILES_STAY));
    }
    let left = left.get().then_some(match way {
        Way::Undo => FILES_LEFT,
        Way::Redo => FILES_LEFT_REDO,
    });
    Ok(stays.or(left))
}

/// The group of an action `name` that changed the table `doc` and did `list` to the files of `archives`.
pub(crate) fn group_of(
    state: &AppState,
    name: &str,
    (table_id, doc): (u64, &TableDoc),
    archives: Vec<u64>,
    list: ListStep,
) -> StepGroup {
    StepGroup {
        id: state.next_id(),
        name: name.to_owned(),
        tables: vec![of_table(table_id, doc)],
        archives,
        files: Some(Arc::new(list)),
        marks: Marks::None,
    }
}

fn of_table(id: u64, doc: &TableDoc) -> GroupTable {
    GroupTable {
        id,
        title: doc.title.clone(),
    }
}

/// Makes the last step of each of `ids` one action `name`, of the number `group`: the one the tables' journals
/// were told its parts by, so a journal started again tells them the same ([`Marks`]).
pub(crate) fn tie_tables(tables: &mut Tables, name: &str, ids: &[u64], group: u64) {
    tie_all(tables, name, ids, group, None);
}

/// [`tie_tables`] for an action that also did `list` to the files of the client `archive`: Undo takes the tables'
/// steps and the files back together ([`step_list`]). The files are in no table's journal: after a stop the
/// tables' parts come back as the action over the tables alone.
pub(crate) fn tie_tables_and_files(
    tables: &mut Tables,
    name: &str,
    ids: &[u64],
    group: u64,
    (archive, list): (u64, ListStep),
) {
    tie_all(tables, name, ids, group, Some((archive, list)));
}

fn tie_all(
    tables: &mut Tables,
    name: &str,
    ids: &[u64],
    group: u64,
    files: Option<(u64, ListStep)>,
) {
    let of = |id: &u64| tables.get(id).map(|doc| of_table(*id, doc));
    let (archives, files) = match files {
        Some((archive, list)) => (
            vec![archive],
            Some(Arc::new(list) as Arc<dyn std::any::Any + Send + Sync>),
        ),
        None => (Vec::new(), None),
    };
    let group = StepGroup {
        id: group,
        name: name.to_owned(),
        tables: ids.iter().filter_map(of).collect(),
        archives,
        files,
        // The journals are told of parts only where the action is over several tables.
        marks: match ids.len() > 1 {
            true => Marks::Parts,
            false => Marks::None,
        },
    };
    for id in ids {
        if let Some(doc) = tables.get_mut(id) {
            doc.session.tie(group.clone());
        }
    }
}
