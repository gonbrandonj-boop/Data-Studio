//! One Undo over several tables and files (B17): a step of a table that is a part of a larger action ([`StepGroup`]) is
//! undone and redone with every other part of it, or not at all.
//!
//! Everything is looked at first, with the tables locked; then the tables step, then the client's change list is put as it
//! was. A part that fails steps the others back.

use std::collections::HashMap;
use std::sync::Arc;

use studio_formats::tables::Session;
use studio_formats::tables::session::{GroupTable, StepGroup};

use crate::commands::tables::{TableState, state_of};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::ListStep;
use crate::state::{AppState, TableDoc};

type Tables = HashMap<u64, TableDoc>;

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
            None => with_tables(state, &group, way, |_| Ok(())),
            Some(Ok(list)) => step_list(state, &group, &list, way),
            Some(Err(_)) => Err(CommandError::new(
                "internal",
                "what it did to files is not known",
            )),
        },
    };
    done.map_err(|e| {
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
    Ok(Some(state_of(&doc.session)))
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

fn step_list(state: &AppState, group: &StepGroup, list: &ListStep, way: Way) -> CommandResult<()> {
    let held = list.hold(state)?;
    with_tables(state, group, way, |tables| {
        let (on_disk, staged) = list.put(state, &held, way)?;
        for doc in group.tables.iter().map(|t| t.id) {
            if let Some(doc) = tables.get_mut(&doc).filter(|d| d.entry == list.entry) {
                doc.session.mark_saved();
                (doc.on_disk, doc.from_staged) = (on_disk, staged);
            }
        }
        Ok(())
    })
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
    }
}

fn of_table(id: u64, doc: &TableDoc) -> GroupTable {
    GroupTable {
        id,
        title: doc.title.clone(),
    }
}

/// Makes the last step of each of `ids` one action `name`.
pub(crate) fn tie_tables(state: &AppState, tables: &mut Tables, name: &str, ids: &[u64]) {
    let of = |id: &u64| tables.get(id).map(|doc| of_table(*id, doc));
    let group = StepGroup {
        id: state.next_id(),
        name: name.to_owned(),
        tables: ids.iter().filter_map(of).collect(),
        archives: Vec::new(),
        files: None,
    };
    for id in ids {
        if let Some(doc) = tables.get_mut(id) {
            doc.session.tie(group.clone());
        }
    }
}
