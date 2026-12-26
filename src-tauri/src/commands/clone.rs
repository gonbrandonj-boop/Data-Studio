//! "Clone" in Quick edit: a copy of a row shown before it is made, and made together with what follows it into other
//! tables (a merchant's goods, a quest's rewards, a cash shop product that hold the original and are to hold the copy
//! too). The copy and every followed place are one action: one Undo takes all of it back, and a table that refuses its
//! part leaves every table as it was.
//!
//! The copy is a new row with the next free number, or, where its item type has no number left, it is written over a
//! row the user chose ([`Over`], `session/copy_over.rs`). The other tables are changed first and the copy last: the
//! table the user looks at changes only when everything else has. A table taken back counts as it did, so what the
//! page read of it is still good and the form can be sent again; the one exception is a new row whose typed value is
//! refused, which counts as a change of its table as any refused new row does (`session/draft.rs` `insert_then`).
//! The form shows such a refusal first, from the preview.
//!
//! An item's copy can get a look of its own ([`Skin`], `legacy/clone_skin.rs`): a model of its own in the lists the
//! game reads its files from (a weapon's one, an armour's one per body that wears it), and copies of the original's
//! files in the client's change list. Each list's table is one more table of the action; the files go in last, when
//! every table took its part, and Undo takes them out with the tables' steps.

use serde::{Deserialize, Serialize};
use studio_formats::tables::Step;
use studio_formats::tables::session::{ClonePreview, FieldEdit, RowsEdit, StepsNow};
use tauri::AppHandle;

use crate::commands::tables::{Named, Seen, TableState, rows_still, state_of, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::ClientChanges;
use crate::legacy::clone_icon::{self, IconOffer, IconPlan, OwnIcon};
use crate::legacy::clone_own::{self, HeldClient, OwnFile};
use crate::legacy::clone_skin::{self, Skin, SkinOffer, SkinPlan};
use crate::state::AppState;
use crate::undo_group::{Tables, Together};

/// The parts of the copy made in another open table: `revision` is the table's as the page read the places it
/// writes ([`studio_formats::tables::GridView::table_revision`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Linked {
    pub table_id: u64,
    pub revision: u64,
    pub parts: Vec<RowsEdit>,
}

/// A table the copy changed, as it is now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDone {
    pub table_id: u64,
    pub state: TableState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cloned {
    pub state: TableState,
    /// The copy's place in its list.
    pub value: usize,
    pub linked: Vec<LinkedDone>,
    /// The client's change list with the copy's files in it: only a copy with a look or an icon of its own has it.
    pub changes: Option<ClientChanges>,
}

/// What a copy would be, and what its own look and its own icon would add.
#[derive(Debug, Serialize)]
pub struct Previewed {
    #[serde(flatten)]
    pub preview: ClonePreview,
    pub skin: Option<SkinPlan>,
    pub icon: Option<IconPlan>,
}

/// What a copy gets of its own in its client beside its values.
#[derive(Clone, Copy, Default)]
pub(crate) struct Own<'a> {
    pub skin: Option<&'a Skin>,
    pub icon: Option<&'a OwnIcon>,
}

/// What a copy gets of its own, looked at with the client's change list held: until this is dropped.
struct Looked {
    held: HeldClient,
    skin: Option<clone_skin::Ready>,
    icon: Option<clone_icon::Ready>,
}

impl Looked {
    /// Looks at what `own` asks for the copy of `row` with `edits` typed; `write`: the files are read and made too,
    /// for the copy itself. `None`: nothing is asked, and nothing is held.
    fn of(
        state: &AppState,
        row: (u64, &[Step], usize),
        own: Own,
        edits: &[FieldEdit],
        write: bool,
    ) -> CommandResult<Option<Self>> {
        let seen = (own.skin.map(|s| &s.seen)).or(own.icon.map(|i| &i.seen));
        let Some(seen) = seen else {
            return Ok(None);
        };
        if own.skin.is_some() {
            clone_skin::refuse_typed_model(edits)?;
        }
        if own.icon.is_some() {
            clone_icon::refuse_typed_icon(edits)?;
        }
        // The client's change list is held before the tables are locked, and until the copy is made or refused.
        let held = clone_own::hold(state, row.0, seen)?;
        let skin = (own.skin)
            .map(|s| clone_skin::ready(state, &held, row, s, write))
            .transpose()?;
        if let Some(skin) = &skin {
            skin.refuse_typed(edits)?;
        }
        let icon = (own.icon)
            .map(|i| clone_icon::ready(state, &held, row, i, write))
            .transpose()?;
        Ok(Some(Self { held, skin, icon }))
    }

    /// The values of the copy's row that name its own model and icon.
    fn edits(&self) -> impl Iterator<Item = FieldEdit> {
        (self.skin.iter().map(clone_skin::Ready::model))
            .chain(self.icon.iter().map(clone_icon::Ready::icon))
    }

    /// Refuses when the tables, now locked for the copy, are not as they were looked at.
    fn still(
        &self,
        state: &AppState,
        tables: &std::collections::HashMap<u64, crate::state::TableDoc>,
        row: (u64, &[Step], usize),
    ) -> CommandResult<()> {
        if let Some(skin) = &self.skin {
            skin.still(state, tables, row)?;
        }
        match &self.icon {
            Some(icon) => icon.still(state, &self.held, tables, row),
            None => Ok(()),
        }
    }

    fn files(&self) -> Vec<OwnFile> {
        let skin = self.skin.iter().flat_map(clone_skin::Ready::files);
        skin.chain(self.icon.iter().flat_map(clone_icon::Ready::files))
            .collect()
    }
}

/// What the clone form offers as an icon of its own for row `row` of `list`: refused, with the reason, where the row
/// can get none.
#[tauri::command]
pub async fn table_clone_icon_offer(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    row: usize,
) -> CommandResult<IconOffer> {
    crate::state::on_state(&app, move |state| {
        clone_icon::offer(state, table_id, &list, row)
    })
    .await
}

/// What the clone form offers as a look of its own for row `row` of `list`: refused, with the reason, where the row
/// has no entry of a model list.
#[tauri::command]
pub async fn table_clone_skin_offer(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    row: usize,
) -> CommandResult<SkinOffer> {
    crate::state::on_state(&app, move |state| {
        clone_skin::offer(state, table_id, &list, row)
    })
    .await
}

/// The row a copy is written over: its place, and the key it must still have.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Over {
    pub row: usize,
    pub key: u64,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What `table_clone` would make of a copy of row `copy`, with `edits` typed for it: every value that differs from
/// the copied row's. Changes nothing; refused as the copy would be.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_clone_preview(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    like: Option<u64>,
    key: Option<u64>,
    copy: usize,
    name: String,
    edits: Vec<FieldEdit>,
    over: Option<Over>,
    seen: Seen,
    skin: Option<Skin>,
    icon: Option<OwnIcon>,
) -> CommandResult<Previewed> {
    crate::state::on_state(&app, move |state| {
        // What it gets of its own is looked at as the copy would make it, the change list held meanwhile; no file is
        // read or written.
        let own = Own {
            skin: skin.as_ref(),
            icon: icon.as_ref(),
        };
        let looked = Looked::of(state, (table_id, &list, copy), own, &edits, false)?;
        let mut edits = edits;
        edits.extend(looked.iter().flat_map(Looked::edits));
        let preview = with_edit(state, table_id, |doc| {
            rows_still(doc, Some(&seen), Named::Rows)?;
            let s = &mut doc.session;
            Ok(match over {
                Some(to) => s.clone_over_preview(&list, copy, (to.row, to.key), &name, &edits)?,
                None => s.clone_preview(&list, like, key, copy, &name, &edits)?,
            })
        })?;
        Ok(Previewed {
            preview,
            skin: (looked.as_ref()).and_then(|l| Some(l.skin.as_ref()?.plan.clone())),
            icon: (looked.as_ref()).and_then(|l| Some(l.icon.as_ref()?.plan.clone())),
        })
    })
    .await
}

/// A copy of row `copy` of `list`, named `name`, with `edits` typed for it, and the parts of `linked` in their
/// tables: one action, or nothing.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_clone(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    like: Option<u64>,
    key: Option<u64>,
    copy: usize,
    name: String,
    edits: Vec<FieldEdit>,
    over: Option<Over>,
    seen: Seen,
    linked: Vec<Linked>,
    skin: Option<Skin>,
    icon: Option<OwnIcon>,
) -> CommandResult<Cloned> {
    crate::state::on_state(&app, move |state| {
        let of = Copy {
            table_id,
            list: &list,
            like,
            key,
            copy,
            name: &name,
            edits: &edits,
            over,
        };
        let own = Own {
            skin: skin.as_ref(),
            icon: icon.as_ref(),
        };
        clone_with(state, &of, &seen, &linked, own)
    })
    .await
}

/// The copy asked for.
pub(crate) struct Copy<'a> {
    pub table_id: u64,
    pub list: &'a [Step],
    pub like: Option<u64>,
    pub key: Option<u64>,
    pub copy: usize,
    pub name: &'a str,
    pub edits: &'a [FieldEdit],
    /// Written over this row instead of made as a new one.
    pub over: Option<Over>,
}

/// [`table_clone`] on the app state, for a copy with no icon of its own.
#[cfg(test)]
pub(crate) fn clone(
    state: &AppState,
    of: &Copy,
    seen: &Seen,
    linked: &[Linked],
    skin: Option<&Skin>,
) -> CommandResult<Cloned> {
    clone_with(state, of, seen, linked, Own { skin, icon: None })
}

/// [`table_clone`] on the app state.
pub(crate) fn clone_with(
    state: &AppState,
    of: &Copy,
    seen: &Seen,
    linked: &[Linked],
    own: Own,
) -> CommandResult<Cloned> {
    let row = (of.table_id, of.list, of.copy);
    let looked = Looked::of(state, row, own, of.edits, true)?;
    let ready = looked.as_ref().and_then(|l| l.skin.as_ref());
    let mut tables = state.tables();
    // Every table is looked at before the first one changes.
    for (at, l) in linked.iter().enumerate() {
        let doc = (tables.get(&l.table_id))
            .ok_or_else(|| refuse("a table was closed meanwhile: look at the copy again"))?;
        let no = |why: &str| refuse(format!("{}: {why}. Nothing was changed", doc.title));
        if l.table_id == of.table_id {
            return Err(no("the copy is made in this table, so its rows move"));
        }
        let listed = ready.is_some_and(|r| r.lists(l.table_id));
        if listed || linked[..at].iter().any(|b| b.table_id == l.table_id) {
            return Err(no("it is there twice"));
        }
        if let Some(why) = &doc.older {
            return Err(no(why));
        }
        if doc.session.revision() != l.revision {
            return Err(no("it changed meanwhile: look at the copy again"));
        }
        if l.parts.is_empty() || (l.parts.iter()).any(|p| matches!(p, RowsEdit::Remove { .. })) {
            return Err(no("a copy only adds to a table"));
        }
    }
    let main = (tables.get(&of.table_id))
        .ok_or_else(|| CommandError::not_found(format!("table {} is not open", of.table_id)))?;
    if let Some(why) = &main.older {
        return Err(refuse(why.clone()));
    }
    rows_still(main, Some(seen), Named::Rows)?;
    if let Some(looked) = &looked {
        looked.still(state, &tables, row)?;
    }
    // The copy's own model, which its list is about to get, and its own icon are typed values more.
    let edits: Vec<FieldEdit> = (of.edits.iter().cloned())
        .chain(looked.iter().flat_map(Looked::edits))
        .collect();
    let others = (linked.iter().map(|l| (l.table_id, &l.parts[..])))
        .chain((ready.iter()).flat_map(|r| r.lists.iter().map(|(id, parts)| (*id, &parts[..]))));
    // The other tables first, the copy last: each is taken back if one after it refuses. Only a table that got a
    // step is a part of the action: tying one that recorded nothing would tie an older step of its own. No table's
    // crash journal is told anything until every part is made (`undo_group/together.rs`): a studio that stops in
    // between brings no part of the copy back, and one that stops after it brings all of them or none.
    let ids: Vec<u64> = (others.clone().map(|(id, _)| id))
        .chain([of.table_id])
        .collect();
    let mut together = Together::begin(state, &mut tables, ids);
    let mut changed = Vec::new();
    let copy = Made {
        of,
        edits: &edits,
        files: looked.is_some(),
    };
    // The files last: every table took its part, so only the disk can still refuse.
    let made = make(&copy, others, &mut together, &mut tables, &mut changed).and_then(|made| {
        let files = (looked.as_ref())
            .map(|l| clone_own::stage(&l.held, &l.files()))
            .transpose()?;
        Ok((made, files))
    });
    let ((value, stepped), files) = match made {
        Ok(made) => made,
        Err(why) => {
            // Taken back so that each table also counts as it did: what the page read of it is still good.
            for (id, then) in changed.into_iter().rev() {
                if let Some(doc) = tables.get_mut(&id) {
                    doc.session.back_to(then);
                }
            }
            return Err(together.give_up(&mut tables, why));
        }
    };
    let name = format!("Clone as {}", of.name.trim());
    let (changes, files) = match files {
        Some((view, archive, step)) => (Some(view), Some((archive, step))),
        None => (None, None),
    };
    together.done_with(state, &mut tables, &name, &stepped, files);
    tracing::info!(
        "a row was cloned, with parts in {} other table(s)",
        linked.len()
    );
    let state_now = |id: &u64| tables.get(id).map(|doc| state_of(&doc.session));
    Ok(Cloned {
        state: state_now(&of.table_id)
            .ok_or_else(|| CommandError::not_found("the table was closed meanwhile"))?,
        value,
        linked: (linked.iter().map(|l| l.table_id))
            .chain((ready.iter()).flat_map(|r| r.lists.iter().map(|(id, _)| *id)))
            .filter_map(|table_id| {
                Some(LinkedDone {
                    table_id,
                    state: state_now(&table_id)?,
                })
            })
            .collect(),
        changes,
    })
}

/// The copy as [`make`] makes it: with every typed value, the copy's own files' among them.
struct Made<'a> {
    of: &'a Copy<'a>,
    edits: &'a [FieldEdit],
    /// Files are still to come: the copy's own table is then one that may have to be taken back too.
    files: bool,
}

/// Every part of the copy, the other tables first: the row the copy is at, and the tables that got a step. Each
/// table's steps before its part are put in `changed`, for the caller to take the parts back by. A part's refusal
/// is the table's own and leaves it clean, so it is never told to the action as an edit that failed part way.
fn make<'p>(
    copy: &Made,
    others: impl Iterator<Item = (u64, &'p [RowsEdit])>,
    together: &mut Together,
    tables: &mut Tables,
    changed: &mut Vec<(u64, StepsNow)>,
) -> CommandResult<(usize, Vec<u64>)> {
    let gone = || refuse("a table was closed meanwhile");
    let of = copy.of;
    let mut stepped = Vec::new();
    for (id, parts) in others {
        let doc = tables.get(&id).ok_or_else(gone)?;
        changed.push((id, doc.session.steps_now(parts.len())));
        let moved = together.last(tables, id, |doc| {
            let before = doc.session.revision();
            let made = (doc.session.edit_rows(parts))
                .map_err(|e| refuse(format!("{}: {e}. Nothing was changed", doc.title)));
            Ok(made.map(|_| doc.session.revision() != before))
        })??;
        if moved {
            stepped.push(id);
        }
    }
    let main = &tables.get(&of.table_id).ok_or_else(gone)?.session;
    // A copy over a row is two steps before they are joined.
    let then = copy.files.then(|| main.steps_now(2));
    let (at, moved) = together.last(tables, of.table_id, |doc| {
        let main = &mut doc.session;
        let before = main.revision();
        let at = match of.over {
            Some(to) => (main
                .copy_over_with(of.list, of.copy, to.row, to.key, of.name, copy.edits))
            .map(|()| to.row),
            None => {
                main.create_row_with(of.list, of.like, of.key, Some(of.copy), of.name, copy.edits)
            }
        };
        Ok(at.map(|at| (at, main.revision() != before)))
    })??;
    changed.extend(then.map(|then| (of.table_id, then)));
    if moved {
        stepped.push(of.table_id);
    }
    Ok((at, stepped))
}

#[cfg(test)]
#[path = "clone_tests.rs"]
mod tests;
