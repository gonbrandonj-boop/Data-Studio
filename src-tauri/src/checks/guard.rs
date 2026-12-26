//! What is asked before a record of an open old client is taken away: its row removed, or its row given another
//! number, so that what names the old number finds nothing.
//!
//! The three doors a record can go by are the removal of rows (`table_remove_rows`), text typed into a column
//! that says which record a row is (`table_set`), and the record form's draft (`table_set_fields`). Each goes
//! through [`guarded_edit`], which looks at the client's index under the same lock the edit is made under:
//!
//! - No row names the record in the tables that were read, every table was read, and no kind of reference that
//!   names such a record by number is left unread ([`Gap::may_break`]): the edit goes on, nothing is asked.
//! - Otherwise it is refused with the code [`IMPACT`] and a token. [`table_change_impact`] tells the window what
//!   there is to say ([`Asked`]); the edit sent again with that token is made.
//! - The index is not there, or is of the tables as they were: the same, with nothing known ([`Asked::known`]).
//!
//! The token is of the operation, the client, the index it was looked up in, the table, its revision, and the
//! records before and after. Anything of that changing makes another token: an answer given to one question is
//! never taken for another.
//!
//! Every other door leaves a row the record it was: pastes, fills, scaling, batch edits and imports skip the
//! columns that say which record a row is ([`Session::identity_columns`]); a reference column refuses them
//! (`table_set_ref`); a position-numbered list grows and shrinks at its end only; NPC numbers have their own
//! reviewed dialog, which says which references follow and which do not ([`crate::npc_numbers`]).

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::tables::relations::Gap;
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Path, Session, Step};
use tauri::AppHandle;

use super::graph::{
    BeforeStand, Gone, Graph, Impact, Node, Seen, before_stand, kept_now, rows_records,
};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc};

/// The code of an edit refused until what it takes away was asked about.
pub(crate) const IMPACT: &str = "impact";

/// The records named in a question; the rest are counted.
const MOST_NAMED: usize = 8;

/// An edit that may take a record away.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Change<'a> {
    Remove {
        list: &'a [Step],
        rows: &'a [usize],
    },
    Set {
        path: &'a [Step],
        text: &'a str,
    },
    SetFields {
        row: &'a [Step],
        edits: &'a [FieldEdit],
    },
}

/// [`Change`] as the window sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ChangeAsked {
    Remove { list: Path, rows: Vec<usize> },
    Set { path: Path, text: String },
    SetFields { row: Path, edits: Vec<FieldEdit> },
}

impl ChangeAsked {
    fn change(&self) -> Change<'_> {
        match self {
            Self::Remove { list, rows } => Change::Remove { list, rows },
            Self::Set { path, text } => Change::Set { path, text },
            Self::SetFields { row, edits } => Change::SetFields { row, edits },
        }
    }
}

/// What there is to say before the edit is made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    /// Says yes to this question, and to no other: the edit sent again with it is made.
    pub token: String,
    pub archive_id: u64,
    /// `remove` or `renumber`.
    pub op: &'static str,
    /// The client's index is of its tables as they are now. Without it nothing below is known.
    pub known: bool,
    /// The records whose rows would be gone or would be another record; the first [`MOST_NAMED`] of them.
    pub gone: Vec<Seen>,
    pub gone_count: usize,
    /// Of those, the records another row of the same table still is afterwards: what names them still finds a row.
    pub kept: usize,
    /// `renumber`: the record the row would be.
    pub now: Option<Seen>,
    /// `renumber`: a row of the client is that record already.
    pub taken: bool,
    /// What names the records that are gone for good, and what follows through that.
    pub impact: Option<Impact>,
    /// The kinds of reference that name such a record by number and are not read: whether one of them names these
    /// records cannot be said here.
    pub gaps: Vec<Gap>,
}

impl Asked {
    /// The question in one sentence, for whatever shows the refusal without asking it.
    fn words(&self) -> String {
        let what = match self.op {
            "remove" => "Removing these rows takes away records",
            _ => "Giving this row another number takes away a record",
        };
        match self.known {
            true => format!(
                "{what} that other rows may name. Nothing was changed: look at what names them first."
            ),
            false => format!(
                "{what}, and what names them is not known until the client's tables are read. Nothing was changed."
            ),
        }
    }
}

/// What a guarded edit needs of the client before the tables are locked.
struct Client {
    id: u64,
    /// `None`: the client's tables could not be listed, so nothing is known of its index.
    before: Option<BeforeStand>,
}

/// The list and the rows of it the change is of, when the list's rows are records a number names and the change
/// can take one away.
fn place<'a>(doc: &TableDoc, change: &Change<'a>) -> Option<(&'a str, Vec<usize>)> {
    let identity = |list: &str, fields: &[&str]| {
        let columns = doc
            .session
            .identity_columns(&[Step::Field(list.to_owned())]);
        fields.iter().any(|field| columns.contains(field))
    };
    let first = |edit: &'a FieldEdit| match edit.path.first() {
        Some(Step::Field(field)) => Some(field.as_str()),
        _ => None,
    };
    let (list, rows) = match *change {
        Change::Remove {
            list: [Step::Field(list)],
            rows,
        } => (list.as_str(), rows.to_vec()),
        Change::Set {
            path: [Step::Field(list), Step::Index(row), Step::Field(field)],
            ..
        } if identity(list, &[field.as_str()]) => (list.as_str(), vec![*row]),
        Change::SetFields {
            row: [Step::Field(list), Step::Index(row)],
            edits,
        } if identity(list, &edits.iter().filter_map(first).collect::<Vec<_>>()) => {
            (list.as_str(), vec![*row])
        }
        _ => return None,
    };
    // An NPC's number has its own question, with every place that points at it and whether that follows
    // ([`crate::npc_numbers`]): a typed number, and a removal that would leave a gap in a type's numbers.
    let npcs = [Step::Field(list.to_owned())];
    let own_question = match change {
        Change::Remove { .. } => doc.session.npc_gap(&npcs, &rows).is_some(),
        _ => doc.session.numbers_npcs(&npcs),
    };
    if own_question {
        return None;
    }
    rows_records(&doc.session.doc, list, &[]).ok().flatten()?;
    Some((list, rows))
}

/// The client of the table, when the change is one that is looked at: read before the tables are locked for it.
fn client_of(state: &AppState, table_id: u64, change: &Change<'_>) -> Option<Client> {
    let id = {
        let tables = state.tables();
        let doc = tables.get(&table_id)?;
        place(doc, change)?;
        doc.archive_id
    };
    crate::commands::legacy_stage::client(state, id).ok()?;
    Some(Client {
        id,
        before: before_stand(state, id).ok(),
    })
}

/// The row's record once the change is made, tried on a copy; `None` when the change is refused there, as it will
/// be on the table itself.
fn after(doc: &TableDoc, change: &Change<'_>, list: &str, row: usize) -> Option<Node> {
    let mut copy: Session = doc.session.scratch();
    match *change {
        Change::Set { path, text } => copy.set(path, text).ok()?,
        Change::SetFields { row, edits } => copy.set_fields(row, edits).ok()?,
        Change::Remove { .. } => return None,
    };
    let now = rows_records(&copy.doc, list, &[row]).ok().flatten()?;
    now.first().copied()
}

fn token(of: &[&dyn std::fmt::Debug]) -> String {
    let said: Vec<String> = of.iter().map(|part| format!("{part:?}")).collect();
    hex::encode(&sha256(said.join("|").as_bytes())[..12])
}

/// What the change takes away in the client and what names it, with the tables locked; `None`: nothing to ask.
fn look(
    state: &AppState,
    client: &Client,
    tables: &HashMap<u64, TableDoc>,
    table_id: u64,
    change: &Change<'_>,
) -> CommandResult<Option<Asked>> {
    let Some(doc) = tables.get(&table_id) else {
        return Ok(None);
    };
    let kept = || {
        let before = client.before.as_ref()?;
        kept_now(state, before, client.id, tables)
    };
    look_in(client.id, &kept, doc, table_id, change)
}

/// [`look`] at one table; `kept`: the client's index and its serial, when it is of the tables as they are now.
fn look_in(
    client: u64,
    kept: &dyn Fn() -> Option<(Arc<Graph>, u64)>,
    doc: &TableDoc,
    table_id: u64,
    change: &Change<'_>,
) -> CommandResult<Option<Asked>> {
    let Some((list, rows)) = place(doc, change) else {
        return Ok(None);
    };
    let Some(was) = rows_records(&doc.session.doc, list, &rows)? else {
        return Ok(None);
    };
    let (op, now) = match change {
        Change::Remove { .. } => ("remove", None),
        _ => match (was.first(), rows.first()) {
            (Some(&old), Some(&row)) => match after(doc, change, list, row) {
                Some(now) if now != old => ("renumber", Some(now)),
                // The same record afterwards, or an edit the table refuses by itself.
                _ => return Ok(None),
            },
            _ => return Ok(None),
        },
    };
    if was.is_empty() {
        return Ok(None);
    }
    let revision = doc.session.revision();
    let kept = kept();
    let serial = kept.as_ref().map(|(_, serial)| *serial);
    let token = token(&[&op, &client, &serial, &table_id, &revision, &was, &now]);
    let mut asked = Asked {
        token,
        archive_id: client,
        op,
        known: false,
        gone: Vec::new(),
        gone_count: 0,
        kept: 0,
        now: None,
        taken: false,
        impact: None,
        gaps: Vec::new(),
    };
    let Some((graph, _)) = kept else {
        asked.gone_count = was.len();
        return Ok(Some(asked));
    };
    asked.known = true;
    // A record another row of this table still is afterwards is not gone: what names it finds that row.
    let table = graph.table_at(doc.entry);
    let mut taken: Vec<(Node, usize)> = Vec::new();
    for &node in &was {
        match taken.iter_mut().find(|(n, _)| *n == node) {
            Some((_, count)) => *count += 1,
            None => taken.push((node, 1)),
        }
    }
    let stays =
        |(node, count): &(Node, usize)| table.is_some_and(|t| graph.rows_in(*node, t) > *count);
    let gone: Vec<Node> = (taken.iter().filter(|t| !stays(t)).map(|t| t.0)).collect();
    asked.kept = taken.len() - gone.len();
    asked.gone_count = gone.len();
    asked.gone = (gone.iter().take(MOST_NAMED).map(|&n| graph.seen(n))).collect();
    asked.now = now.map(|n| graph.seen(n));
    asked.taken = asked.now.as_ref().is_some_and(|now| now.there);
    if !gone.is_empty() {
        // A removed row takes what it holds with it; a row given another number stays, and a reference it holds to
        // its own old number is left leading nowhere like any other.
        // Only the rows taken out of this table go: a row of another table that is the same record stays there,
        // and what it names is left leading nowhere like anything else.
        let how = match (now, table) {
            (Some(_), _) => Gone::No,
            (None, Some(table)) => Gone::From(table),
            (None, None) => Gone::No,
        };
        let impact = graph.impact_of(&gone, how);
        asked.gaps = (impact.gaps.iter().filter(|g| g.may_break()).copied()).collect();
        asked.impact = Some(impact);
    }
    let named = (asked.impact.as_ref()).is_some_and(|i| i.breaks > 0 || !i.unread.is_empty());
    Ok((named || asked.taken || !asked.gaps.is_empty()).then_some(asked))
}

/// Makes `edit` on the table `table_id` once what `change` takes away was asked about: with nothing to ask, or
/// with `ack` the token of the question as it stands now. Otherwise nothing is changed and the refusal carries the
/// token. The look and the edit are under one lock of the tables.
pub(crate) fn guarded_edit<T>(
    state: &AppState,
    table_id: u64,
    change: Change<'_>,
    ack: Option<&str>,
    edit: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let client = client_of(state, table_id, &change);
    let mut tables = state.tables();
    if let Some(client) = &client
        && let Some(asked) = look(state, client, &tables, table_id, &change)?
        && ack != Some(asked.token.as_str())
    {
        return Err(CommandError {
            token: Some(asked.token.clone()),
            ..CommandError::new(IMPACT, asked.words())
        });
    }
    crate::commands::tables::edit_in(state, &mut tables, table_id, edit)
}

/// What there is to say before `change` is made on the open table `table_id`; `None`: nothing, the edit goes on
/// by itself. Reads only.
#[tauri::command]
pub async fn table_change_impact(
    app: AppHandle,
    table_id: u64,
    change: ChangeAsked,
) -> CommandResult<Option<Asked>> {
    crate::state::on_state(&app, move |state| asked(state, table_id, &change.change())).await
}

/// [`table_change_impact`] on the app state.
pub(crate) fn asked(
    state: &AppState,
    table_id: u64,
    change: &Change<'_>,
) -> CommandResult<Option<Asked>> {
    let Some(client) = client_of(state, table_id, change) else {
        return Ok(None);
    };
    let tables = state.tables();
    look(state, &client, &tables, table_id, change)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "guard_tests.rs"]
mod tests;
