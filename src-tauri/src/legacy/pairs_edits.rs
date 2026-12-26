//! The edits of a pair, kept in order until they are saved. Each keeps the
//! key of the root row it is in (that list's identity field, as `same_layout` compares rows), so when a save is refused
//! because a file changed elsewhere, the edits are applied to both files read again only where their row is still that
//! row and their column is still there; the others are named, never put in another row.

use serde::Serialize;
use studio_formats::fb::Value;
use studio_formats::tables::path::{At, resolve, resolve_mut};
use studio_formats::tables::{Identity, Session, Step};

use super::changes::refuse;
use super::pairs::Side;
use super::pairs_values::{Raw, put, words};
use crate::error::{CommandError, CommandResult};

/// An edit of the pair, by row and column.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditView {
    pub side: Side,
    /// The list the row is in (its path).
    pub list: Vec<Step>,
    /// `None` for a field of a record (the root's own fields).
    pub row: Option<usize>,
    /// The field; empty for a whole row.
    pub column: String,
    /// Where, in words: `quests 12 › results 0 › experience`.
    pub at: String,
    /// What was typed, or whose value was used.
    pub value: String,
}

/// What an edit puts.
#[derive(Clone)]
pub(super) enum Put {
    Typed(String),
    /// The other side's value as its table held it (a cell, or a whole row).
    Used(Raw),
}

/// One edit: the side or sides it went into, where, what, and the key of its root row then.
#[derive(Clone)]
pub(super) struct Edit {
    side: Side,
    path: Vec<Step>,
    put: Put,
    key: Option<(Vec<Step>, Option<Value>)>,
}

impl Edit {
    /// An edit just made into `side` at `path` of `doc` (the side it went into; the client's for both).
    pub(super) fn new(doc: &Session, side: Side, path: &[Step], put: Put) -> Self {
        Self {
            side,
            path: path.to_vec(),
            put,
            key: key_of(doc, path),
        }
    }

    pub(super) fn view(&self) -> EditView {
        let at = self.path.iter().rposition(|s| matches!(s, Step::Index(_)));
        let (list, row, column) = match at {
            Some(i) => (
                self.path[..i].to_vec(),
                match self.path[i] {
                    Step::Index(n) => Some(n),
                    Step::Field(_) => None,
                },
                words(&self.path[i + 1..]),
            ),
            None => (Vec::new(), None, words(&self.path)),
        };
        let value = match &self.put {
            Put::Typed(text) => text.clone(),
            Put::Used(_) => {
                let from = if self.side == Side::Server {
                    "client"
                } else {
                    "server"
                };
                let what = if column.is_empty() { "row" } else { "value" };
                format!("the {from}'s {what}")
            }
        };
        EditView {
            side: self.side,
            list,
            row,
            column,
            at: words(&self.path),
            value,
        }
    }

    /// Whether the edit holds a text past plain letters that was taken from a table, not typed: such a text is the
    /// letters its table showed in the code page it was read in, and is another text in a table read in another.
    pub(super) fn text_as_read(&self) -> bool {
        match &self.put {
            Put::Typed(_) => false,
            Put::Used(raw) => raw.past_plain(),
        }
    }

    /// The edit in words, for one that could not be applied.
    pub(super) fn words(&self) -> String {
        let view = self.view();
        let side = match self.side {
            Side::Client => "the client's",
            Side::Server => "the server's",
            Side::Both => "both sides",
        };
        format!("{} ({side}): {}", view.at, view.value)
    }
}

/// The key of the root row `path` is in: its list's identity field and that field's value, when the list has one.
fn key_of(s: &Session, path: &[Step]) -> Option<(Vec<Step>, Option<Value>)> {
    let (Some(Step::Field(list)), Some(Step::Index(_))) = (path.first(), path.get(1)) else {
        return None;
    };
    let rule = s.lists().find(|r| r.field == list)?;
    let field = match rule.identity {
        Identity::UniqueKey { field }
        | Identity::FirstMatchId { field }
        | Identity::LastMatchId { field }
        | Identity::IdIsPosition { field }
        | Identity::FirstMatchText { field } => field,
        _ => return None,
    };
    let at = vec![
        path[0].clone(),
        path[1].clone(),
        Step::Field(field.to_owned()),
    ];
    match resolve(&s.doc.schema, &s.doc.root, &at) {
        Ok(At::Slot(t, i)) => Some((at, t.fields.get(i).cloned().flatten())),
        _ => None,
    }
}

/// `text` typed into both sides, or neither.
pub(super) fn set_both(
    client: &mut Session,
    server: &mut Session,
    path: &[Step],
    text: &str,
) -> CommandResult<()> {
    client.set(path, text)?;
    if let Err(e) = server.set(path, text) {
        client.undo()?;
        return Err(e.into());
    }
    Ok(())
}

/// `raw` put at `path` of `target`, as its table holds it; false when it held it already.
pub(super) fn put_raw(target: &mut Session, path: &[Step], raw: Raw) -> CommandResult<bool> {
    let mut doc = target.doc.clone();
    let schema = doc.schema.clone();
    put(resolve_mut(&schema, &mut doc.root, path)?, raw).ok_or_else(|| {
        refuse("That value is laid out differently on the other side: nothing was changed.")
    })?;
    if doc.root == target.doc.root {
        return Ok(false);
    }
    target.replace(doc);
    target.mark_unsaved();
    Ok(true)
}

/// Why `edit` does not go into `s` now: its row holds another row, or its place is gone.
fn gone(s: &Session, edit: &Edit) -> Option<String> {
    let (schema, root) = (&s.doc.schema, &s.doc.root);
    if let Some((at, was)) = &edit.key {
        let now = match resolve(schema, root, at) {
            Ok(At::Slot(t, i)) => t.fields.get(i).cloned().flatten(),
            _ => return Some("its row is not there any more".to_owned()),
        };
        if now != *was {
            return Some("its row is another row now".to_owned());
        }
    }
    resolve(schema, root, &edit.path)
        .err()
        .map(|_| "its row or column is not there any more".to_owned())
}

fn apply(client: &mut Session, server: &mut Session, edit: &Edit) -> Result<(), String> {
    let sides = match edit.side {
        Side::Client => vec![&*client],
        Side::Server => vec![&*server],
        Side::Both => vec![&*client, &*server],
    };
    if let Some(why) = sides.into_iter().find_map(|s| gone(s, edit)) {
        return Err(why);
    }
    let path = &edit.path;
    let done = match (&edit.put, edit.side) {
        (Put::Typed(text), Side::Both) => set_both(client, server, path, text),
        (Put::Typed(text), Side::Client) => client.set(path, text).map_err(CommandError::from),
        (Put::Typed(text), Side::Server) => server.set(path, text).map_err(CommandError::from),
        (Put::Used(raw), Side::Client) => put_raw(client, path, raw.clone()).map(drop),
        (Put::Used(raw), Side::Server) => put_raw(server, path, raw.clone()).map(drop),
        (Put::Used(_), Side::Both) => Err(refuse("a value is used for one side")),
    };
    done.map_err(|e| e.message)
}

/// `edits` applied in order to both sides read again: the ones applied, and the others in words.
pub(super) fn replay(
    client: &mut Session,
    server: &mut Session,
    edits: Vec<Edit>,
) -> (Vec<Edit>, Vec<String>) {
    let (mut applied, mut left) = (Vec::new(), Vec::new());
    for edit in edits {
        match apply(client, server, &edit) {
            Ok(()) => applied.push(edit),
            Err(why) => left.push(format!("{}: {why}", edit.words())),
        }
    }
    (applied, left)
}
