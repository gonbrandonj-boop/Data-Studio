//! The record editor's model picker: what the model field of an item, monster or NPC row picks from
//! ([`studio_formats::tables::model_choices`]), each model named and counted, read from the client's own files.
//! Read-only.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use studio_formats::legacy::looks;
use studio_formats::tables::labels::costume_names;
use studio_formats::tables::model_choices::{Pick, Records, Source, records, row_pick, uses};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Path as ListPath, Step, TableDocument};
use tauri::AppHandle;

use crate::commands::legacy_stage::{client, client_table};
use crate::commands::tables::{code_page, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::legacy::row_files::entry_now;
use crate::state::AppState;

/// What a row's model field picks from: its catalog, where that is, and every model of it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoices {
    /// The catalog's file, as the game names it.
    pub catalog: String,
    /// Where the catalog is: its tab opens at a model's row ([`Choice::row`]).
    pub archive_id: u64,
    pub entry: usize,
    /// The list of the catalog's table its models are rows of; `None`: they are no rows.
    pub list: Option<&'static str>,
    /// Whose list it is when every body has its own, or what else there is to know of it.
    pub note: Option<String>,
    /// What the rows counted in [`Choice::uses`] are: "items", "monsters", "NPCs".
    pub rows: &'static str,
    pub models: Vec<Choice>,
}

/// One model of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub model: usize,
    pub row: Option<usize>,
    pub name: String,
    /// How many rows of the table name it, as the table is (unsaved changes in, the record editor's draft not).
    pub uses: u32,
}

/// What the model field of a table's row picks from: the catalog is the client's own file, read as the game reads it.
#[tauri::command]
pub async fn legacy_model_choices(
    app: AppHandle,
    table_id: u64,
    list: ListPath,
    row: usize,
    draft: Option<Vec<FieldEdit>>,
) -> CommandResult<ModelChoices> {
    crate::state::on_state(&app, move |state| {
        client_choices(state, table_id, &list, row, &draft.unwrap_or_default())
    })
    .await
}

/// [`legacy_model_choices`] on the app state.
pub(crate) fn client_choices(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
) -> CommandResult<ModelChoices> {
    // An old client's NPCs are only in its NpcQuest.SData, whose Portrait model is the body.
    let (archive_id, asked) = ask(state, table_id, list, row, draft)?;
    let archive = client(state, archive_id)?;
    // Episode 8's tables are read when the client has them (`legacy::looks::template`).
    let either = |ep8: &str, old: &str| match entry_now(state, &archive, ep8) {
        Some(_) => ep8.to_owned(),
        None => old.to_owned(),
    };
    let path = match &asked.pick.source {
        Source::File(path) => path.clone(),
        Source::Monsters => either(looks::EP8_MONSTERS, looks::MONSTERS),
        Source::Costumes => either(looks::EP8_COSTUMES, looks::COSTUMES),
    };
    let missing = || CommandError::not_found(format!("{path} is not in this client"));
    let entry = entry_now(state, &archive, &path).ok_or_else(missing)?;
    let doc = client_table(state, &archive, archive_id, &path)
        .map_err(|m| CommandError::new("invalid_data", m))?
        .ok_or_else(missing)?;
    asked.choices(path, archive_id, entry, &doc)
}

/// What a row picks from and how many rows of its list name each model of that catalog.
struct Asked {
    pick: Pick,
    uses: BTreeMap<usize, u32>,
    rows: &'static str,
    /// The names the asked table gives the catalog's models: a costume's is its item's, as the costume table shows it.
    names: HashMap<u64, String>,
}

impl Asked {
    /// The models of the catalog `doc`, read from `path` at `entry` of the archive `archive_id`.
    fn choices(
        self,
        path: String,
        archive_id: u64,
        entry: usize,
        doc: &TableDocument,
    ) -> CommandResult<ModelChoices> {
        let read = records(self.pick.records, &doc.schema, &doc.root)
            .map_err(|e| CommandError::new("invalid_data", format!("{path} does not read: {e}")))?;
        let models = read
            .into_iter()
            .map(|r| Choice {
                uses: self.uses.get(&r.model).copied().unwrap_or(0),
                model: r.model,
                row: r.row,
                name: self.names.get(&(r.model as u64)).cloned().unwrap_or(r.name),
            })
            .collect();
        Ok(ModelChoices {
            catalog: path,
            archive_id,
            entry,
            list: self.pick.records.list(),
            note: self.pick.note,
            rows: self.rows,
            models,
        })
    }
}

/// The archive table `table_id` was opened from, and what its row picks, `draft` in it.
fn ask(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
    draft: &[FieldEdit],
) -> CommandResult<(u64, Asked)> {
    let at = [list, &[Step::Index(row)]].concat();
    let page = code_page(state);
    with_doc(state, table_id, |doc| {
        let schema_id = doc.session.rules.map_or("", |r| r.schema_id);
        let rows = match schema_id {
            "ITEM" => "items",
            "MONS" => "monsters",
            _ => "NPCs",
        };
        let pick = doc
            .session
            .with_draft(&at, draft, |s| {
                row_pick(schema_id, &s.doc.schema, &s.doc.root, list, row, true)
            })
            .0
            .ok_or_else(|| CommandError::new("invalid_input", NO_PICKER))?
            .map_err(|m| CommandError::new("invalid_input", m))?;
        // Counted as the table is: the record editor's draft is one row's, and not yet in it.
        let s = &doc.session;
        let uses = uses(
            schema_id,
            &s.doc.schema,
            &s.doc.root,
            list,
            true,
            &pick.group,
        );
        // DLCL rows have no names: the first type-150 item of this table with each model names it.
        let names = match pick.records {
            Records::Costumes => costume_names(&s.doc, page),
            _ => HashMap::new(),
        };
        let asked = Asked {
            pick,
            uses,
            rows,
            names,
        };
        Ok((doc.archive_id, asked))
    })
}

/// Why a list has no model picker.
const NO_PICKER: &str = "The model picker serves the Model of items, monsters and NPC bodies";

#[cfg(test)]
mod tests;
