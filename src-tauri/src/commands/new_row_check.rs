//! "Create new Item / Skill / Monster" looked at before it is made: the new row is made in the table as Create makes
//! it, read, and taken out again ([`Session::new_row_trial`]), so nothing changes, and what was read is held to what
//! the studio can tell of a row: the table's own rules ([`Session::validate`]), the ids the row names in other tables
//! ([`links`], with the names the grid shows), and, in a client, the files its model draws
//! ([`legacy_stage::resolve`]). A kept template was a row of another client once, so this is where a model, an icon
//! sheet or a skill that this client does not have is told before the row exists.
//!
//! What is found never refuses the row: the user may mean to add the file or the skill next. What Create itself
//! would refuse is refused here with the same words. What could not be looked at is said, never left out.

use serde::Serialize;
use studio_formats::fb::{Table, Value, Vector};
use studio_formats::legacy::looks;
use studio_formats::tables::links::links;
use studio_formats::tables::session::{FieldEdit, NewRowFrom, NewRowTrial, Session, Template};
use studio_formats::tables::{Issue, Path, Step, TableDocument, rules_for};
use tauri::AppHandle;

use super::legacy_stage::{client, client_table, resolve};
use super::tables::{
    EditResult, Named, Seen, labels_read, older_items, rows_still, state_of, with_edit,
};
use crate::error::CommandResult;
use crate::state::AppState;

/// The problems of one kind that are told; more are counted.
const MOST_TOLD: usize = 20;

/// Something the new row would have that is worth a look.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// `rule`: the table's own rules; `link`: an id no row has; `file`: a file the client does not have.
    pub kind: &'static str,
    /// `error`: the table would not save with it; `warning`: it saves.
    pub severity: &'static str,
    /// The column it is in, by its key; none when it is of the row as a whole.
    pub field: Option<String>,
    pub text: String,
}

/// A new row before it is made, and what was found of it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRowCheck {
    #[serde(flatten)]
    pub trial: NewRowTrial,
    pub found: Vec<Found>,
    /// Problems found past those told.
    pub more: usize,
    /// What was looked at, in words.
    pub looked: Vec<&'static str>,
    /// What could not be looked at, and why.
    pub not_looked: Vec<String>,
}

/// What a new row is made of, as its form sends it.
pub(crate) struct Form<'a> {
    pub list: &'a [Step],
    pub like: Option<u64>,
    pub key: Option<u64>,
    pub copy: Option<usize>,
    pub template: Option<&'a Template>,
    pub name: &'a str,
    pub edits: &'a [FieldEdit],
}

impl<'a> Form<'a> {
    /// Where its values come from: a template before a row, as Create takes them.
    pub(crate) fn from(&self, older: bool) -> NewRowFrom<'a> {
        match (self.template, self.copy) {
            (Some(template), _) => NewRowFrom::Kept { template, older },
            (None, Some(row)) => NewRowFrom::Row(row),
            (None, None) => NewRowFrom::Empty,
        }
    }
}

/// What is read of the table while the new row is in it.
struct Read {
    issues: Vec<Issue>,
    /// What the row draws, or why it draws nothing.
    wanted: Result<looks::Wanted, String>,
    /// The table with this row alone in its list.
    alone: Option<TableDocument>,
}

/// The table of `s` with only row `at` in its root list `list`: what [`links`] walks to look at one row.
fn alone(s: &Session, list: &[Step], at: usize) -> Option<TableDocument> {
    let [Step::Field(name)] = list else {
        return None;
    };
    let doc = &s.doc;
    let root = doc.schema.object(doc.root.object).ok()?;
    let field = root.field_index(name)?;
    let Some(Value::Vector(Vector::Tables(rows))) = doc.root.fields.get(field)?.as_ref() else {
        return None;
    };
    let mut only = Table::new(doc.root.object, doc.root.fields.len());
    only.fields[field] = Some(Value::Vector(Vector::Tables(vec![rows.get(at)?.clone()])));
    Some(TableDocument {
        schema_id: doc.schema_id,
        layout_id: doc.layout_id,
        schema: doc.schema.clone(),
        root_object: doc.root_object,
        root: only,
    })
}

/// The column a problem at `path` is in, when it is in the row at `row`.
fn column(path: &[Step], row: &[Step]) -> Option<String> {
    match path.get(row.len()) {
        Some(Step::Field(name)) => Some(name.clone()),
        _ => None,
    }
}

fn read(s: &Session, title: &str, list: &[Step], at: usize) -> Read {
    let row = [list, &[Step::Index(at)]].concat();
    let of_row = |i: &Issue| i.path.starts_with(&row);
    let schema_id = s.rules.map_or("", |r| r.schema_id);
    Read {
        issues: s.validate().into_iter().filter(of_row).collect(),
        wanted: looks::wanted(schema_id, title, &s.doc.schema, &s.doc.root, list, at),
        alone: alone(s, list, at),
    }
}

/// [`super::tables::table_create_row`] on the app state: the row is made as one undo step.
pub(crate) fn create(
    state: &AppState,
    table_id: u64,
    form: &Form<'_>,
    seen: &Seen,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        // `copy` names a row by its place in the list.
        rows_still(doc, Some(seen), Named::Rows)?;
        let from = form.from(older_items(doc));
        let value = (doc.session)
            .create_new(form.list, form.like, form.key, from, form.name, form.edits)?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}

/// [`table_new_row_check`] on the app state.
pub(crate) fn check(
    state: &AppState,
    table_id: u64,
    form: &Form<'_>,
    seen: &Seen,
) -> CommandResult<NewRowCheck> {
    let list = form.list;
    // By the door of an edit, as Create goes: a table that takes no edit refuses the look with the same words.
    let (trial, read, archive_id) = with_edit(state, table_id, |doc| {
        // `copy` names a row by its place in the list.
        rows_still(doc, Some(seen), Named::Rows)?;
        let from = form.from(older_items(doc));
        let title = doc.title.clone();
        let look = |s: &Session, at: usize| read(s, &title, list, at);
        let (trial, read) = (doc.session)
            .new_row_trial(list, form.like, form.key, from, form.name, form.edits, look)?;
        Ok((trial, read, doc.archive_id))
    })?;
    let mut out = NewRowCheck {
        trial,
        found: Vec::new(),
        more: 0,
        looked: vec!["the table's rules"],
        not_looked: Vec::new(),
    };
    let row = [list, &[Step::Index(out.trial.at)]].concat();
    let rules = read.issues.into_iter().map(|i| Found {
        kind: "rule",
        severity: i.severity,
        field: column(&i.path, &row),
        text: i.message,
    });
    tell(&mut out, rules.collect());
    look_at_links(state, table_id, read.alone.as_ref(), &mut out);
    look_at_files(state, archive_id, read.wanted, &mut out);
    Ok(out)
}

/// Adds what one look found: the first [`MOST_TOLD`] of it, the rest counted.
fn tell(out: &mut NewRowCheck, found: Vec<Found>) {
    out.more += found.len().saturating_sub(MOST_TOLD);
    out.found.extend(found.into_iter().take(MOST_TOLD));
}

/// The ids the row names in other tables, looked up by the names the grid shows for this table.
fn look_at_links(
    state: &AppState,
    table_id: u64,
    alone: Option<&TableDocument>,
    out: &mut NewRowCheck,
) {
    let Some(doc) = alone else {
        out.not_looked
            .push("Its links: this list is not one the studio looks links up in.".to_owned());
        return;
    };
    let Some(rules) = rules_for(&doc.schema_id).filter(|r| !r.refs.is_empty()) else {
        return;
    };
    let labels = match labels_read(state, table_id) {
        Ok(labels) => labels,
        Err(e) => {
            out.not_looked.push(format!(
                "Its links: the names could not be read ({}).",
                e.message
            ));
            return;
        }
    };
    if let Some(why) = labels.failed() {
        out.not_looked
            .push(format!("Its links: the names could not be read ({why})."));
        return;
    }
    let found = match links(doc, rules, &*labels, &|| false) {
        Ok(Some(found)) => found,
        Ok(None) => return,
        Err(e) => {
            out.not_looked
                .push(format!("Its links: they could not be looked up ({e})."));
            return;
        }
    };
    // Only what was looked up is said to be looked at.
    if found.checked > 0 {
        out.looked.push("the ids it names in other tables");
    }
    let unknown: usize = found.not_checked.values().sum();
    if unknown > 0 {
        out.not_looked.push(format!(
            "{unknown} of the ids it names: their tables are not here to look them up in."
        ));
    }
    // The row is the only one of its list there.
    let row: Path = (doc_list(doc).into_iter())
        .chain([Step::Index(0)])
        .collect();
    let broken = found.broken.into_iter().map(|b| Found {
        kind: "link",
        severity: "warning",
        field: column(&b.path, &row),
        text: b.why,
    });
    tell(out, broken.collect());
}

/// The one list [`alone`] left in the document, as a path's first step.
fn doc_list(doc: &TableDocument) -> Option<Step> {
    let root = doc.schema.object(doc.root.object).ok()?;
    let at = doc.root.fields.iter().position(Option::is_some)?;
    Some(Step::Field(root.fields.get(at)?.name.clone()))
}

/// The files the row's model draws, looked for in the client the table was opened from.
fn look_at_files(
    state: &AppState,
    archive_id: u64,
    wanted: Result<looks::Wanted, String>,
    out: &mut NewRowCheck,
) {
    let Ok(archive) = client(state, archive_id) else {
        out.not_looked.push(
            "Its model's files: this table was not opened from a client, so there is none to look in."
                .to_owned(),
        );
        return;
    };
    let wanted = match wanted {
        Ok(wanted) => wanted,
        // A row that draws nothing has no files to miss.
        Err(why) => {
            out.not_looked.push(format!("Its model's files: {why}."));
            return;
        }
    };
    out.looked.push("the files its model draws");
    let mut tables = |path: &str| client_table(state, &archive, archive_id, path);
    let file = |text: String| Found {
        kind: "file",
        severity: "warning",
        field: Some("model".to_owned()),
        text,
    };
    let found = match resolve(state, &archive, archive_id, &wanted, &mut tables) {
        // What the view says of a model it draws in part: a texture that is not there, a part left out.
        Ok(target) => target.notes.into_iter().map(file).collect(),
        Err(e) => vec![file(e.message)],
    };
    tell(out, found);
}

/// What "Create new" would make, and what is found of it: nothing is changed. `copy`: a row to copy, by its place;
/// `template`: a kept row instead; neither: an empty row. `edits`: values typed for it.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_new_row_check(
    app: AppHandle,
    table_id: u64,
    list: Path,
    like: Option<u64>,
    key: Option<u64>,
    copy: Option<usize>,
    template: Option<Template>,
    name: String,
    edits: Option<Vec<FieldEdit>>,
    seen: Seen,
) -> CommandResult<NewRowCheck> {
    crate::state::on_state(&app, move |state| {
        let form = Form {
            list: &list,
            like,
            key,
            copy,
            template: template.as_ref(),
            name: &name,
            edits: edits.as_deref().unwrap_or_default(),
        };
        check(state, table_id, &form, &seen)
    })
    .await
}

#[cfg(test)]
#[path = "new_row_check_tests.rs"]
mod tests;
