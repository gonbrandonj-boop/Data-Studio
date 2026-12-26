//! The record editor's model picker: what the model field of an item, monster or NPC row picks from
//! ([`studio_formats::tables::model_choices`]), each model named and counted, read from the client's own files. A
//! weapon skin's model is its `DBWeaponSkinData` row's: [`legacy_skin_model_set`] writes it there, as an edit of that
//! table.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use studio_formats::legacy::looks;
use studio_formats::tables::labels::costume_names;
use studio_formats::tables::model_choices::{
    Group, Pick, Records, SkinOf, Source, WEAPON_SKINS, records, row_pick, set_skin_model, skin_of,
    skin_row, uses,
};
use studio_formats::tables::models::{int, item_row_model, tables};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Path as ListPath, Step, TableDocument};
use tauri::AppHandle;

use crate::commands::legacy_stage::{client, client_table};
use crate::commands::tables::{TableState, state_of, with_doc, with_edit};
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
    /// A weapon skin's: where its model is kept, and the model each faction that may use it sees now.
    pub skin: Option<SkinChoice>,
}

/// A weapon skin item's row of `DBWeaponSkinData`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinChoice {
    pub skin: u32,
    /// The weapon type it is drawn on: the row's `type`.
    pub weapon: u8,
    /// The table's entry in the client; `None`: the client has none, so nothing can be kept.
    pub entry: Option<usize>,
    /// Its row there; `None`: there is none yet, and a choice adds it.
    pub row: Option<usize>,
    /// One per faction that may use the item, in the row's order.
    pub sides: Vec<SkinSide>,
}

/// The model one faction sees.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinSide {
    /// `weapon` or `weapon1`.
    pub column: &'static str,
    pub faction: &'static str,
    /// 0 (the weapon's own) when there is no row.
    pub model: i64,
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
    let skin = asked
        .skin
        .map(|of| skin_choice(state, &archive, archive_id, of))
        .transpose()?;
    let mut choices = asked.choices(path, archive_id, entry, &doc)?;
    choices.skin = skin;
    Ok(choices)
}

/// The skin `of`'s row in the client's `DBWeaponSkinData` as it is now (its open table's unsaved changes in).
fn skin_choice(
    state: &AppState,
    archive: &std::sync::Arc<crate::state::OpenArchive>,
    archive_id: u64,
    of: SkinOf,
) -> CommandResult<SkinChoice> {
    let doc = client_table(state, archive, archive_id, WEAPON_SKINS)
        .map_err(|m| CommandError::new("invalid_data", m))?;
    let read = |doc: &TableDocument| -> studio_formats::Result<(Option<usize>, Vec<i64>)> {
        let row = skin_row(&doc.schema, &doc.root, of.skin, of.weapon)?;
        let models = match row {
            Some(at) => {
                let cells = &tables(&doc.schema, &doc.root, "records")?[at];
                let model = |c: &&str| int(&doc.schema, cells, c);
                of.columns.iter().map(model).collect::<Result<_, _>>()?
            }
            None => vec![0; of.columns.len()],
        };
        Ok((row, models))
    };
    let (row, models) = match &doc {
        Some(doc) => read(doc).map_err(|e| {
            CommandError::new("invalid_data", format!("{WEAPON_SKINS} does not read: {e}"))
        })?,
        None => (None, vec![0; of.columns.len()]),
    };
    let sides = of
        .columns
        .iter()
        .zip(models)
        .map(|(&column, model)| SkinSide {
            column,
            faction: faction(column),
            model,
        })
        .collect();
    Ok(SkinChoice {
        skin: of.skin,
        weapon: of.weapon,
        entry: doc.and(entry_now(state, archive, WEAPON_SKINS)),
        row,
        sides,
    })
}

/// The faction that sees a skin row's column.
fn faction(column: &str) -> &'static str {
    match column {
        "weapon1" => "Union of Fury",
        _ => "Alliance of Light",
    }
}

/// Writes `model` as the `column` model of row `row`'s weapon skin (`draft` in the row) into the client's
/// `DBWeaponSkinData`, open as `skin_table_id`: one undo step there, a new row when the skin has none yet.
#[tauri::command]
pub async fn legacy_skin_model_set(
    app: AppHandle,
    item: SkinItem,
    skin_table_id: u64,
    column: String,
    model: u16,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        set_skin(state, &item, skin_table_id, &column, model)
    })
    .await
}

/// The item a skin model is written for: its table, list and row, and the record editor's draft.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinItem {
    pub table_id: u64,
    pub list: ListPath,
    pub row: usize,
    #[serde(default)]
    pub draft: Vec<FieldEdit>,
}

/// [`legacy_skin_model_set`] on the app state.
pub(crate) fn set_skin(
    state: &AppState,
    item: &SkinItem,
    skin_table_id: u64,
    column: &str,
    model: u16,
) -> CommandResult<TableState> {
    let SkinItem {
        table_id,
        ref list,
        row,
        ref draft,
    } = *item;
    let at = [list, &[Step::Index(row)][..]].concat();
    let (archive_id, of) = with_doc(state, table_id, |doc| {
        let schema_id = doc.session.rules.map_or("", |r| r.schema_id);
        let of = doc.session.with_draft(&at, draft, |s| {
            let (item_type, _) = item_row_model(schema_id, &s.doc.schema, &s.doc.root, list, row)?;
            skin_of(&s.doc.schema, &s.doc.root, row, item_type)
        });
        Ok((doc.archive_id, of.0))
    })?;
    let refused = |m: &str| CommandError::new("invalid_input", m.to_owned());
    let of = of
        .map_err(|m| refused(&m))?
        .ok_or_else(|| refused("This item is no weapon skin"))?;
    if of.skin == 0 {
        return Err(refused("This weapon skin has no skin number yet"));
    }
    if !of.columns.contains(&column) {
        return Err(refused("That faction does not use this item"));
    }
    let archive = client(state, archive_id)?;
    let entry = entry_now(state, &archive, WEAPON_SKINS);
    with_edit(state, skin_table_id, |doc| {
        if doc.archive_id != archive_id || Some(doc.entry) != entry {
            return Err(refused("That table is not this client's DBWeaponSkinData"));
        }
        set_skin_model(&mut doc.session, of.skin, of.weapon, column, model)?;
        Ok(state_of(&doc.session))
    })
}

/// What a row picks from and how many rows of its list name each model of that catalog.
struct Asked {
    pick: Pick,
    /// A weapon skin's row.
    skin: Option<SkinOf>,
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
            skin: None,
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
    with_doc(state, table_id, |doc| {
        // The names are read in the page the table itself is shown in.
        let page = doc.session.code_page;
        let schema_id = doc.session.rules.map_or("", |r| r.schema_id);
        let rows = match schema_id {
            "ITEM" => "items",
            "MONS" => "monsters",
            _ => "NPCs",
        };
        let (pick, skin) = doc
            .session
            .with_draft(&at, draft, |s| {
                let (doc_schema, root) = (&s.doc.schema, &s.doc.root);
                let pick = row_pick(schema_id, doc_schema, root, list, row, true);
                let skin = item_row_model(schema_id, doc_schema, root, list, row)
                    .and_then(|(t, _)| skin_of(doc_schema, root, row, t));
                (pick, skin.ok().flatten())
            })
            .0;
        let pick = pick
            .ok_or_else(|| CommandError::new("invalid_input", NO_PICKER))?
            .map_err(|m| CommandError::new("invalid_input", m))?;
        // A skin's catalog is its weapon type's: counted by the weapons that name its models.
        let counted = match &pick.group {
            Group::Skin(table) => Group::Held(table.clone()),
            other => other.clone(),
        };
        // Counted as the table is: the record editor's draft is one row's, and not yet in it.
        let s = &doc.session;
        let uses = uses(schema_id, &s.doc.schema, &s.doc.root, list, true, &counted);
        // DLCL rows have no names: the first type-150 item of this table with each model names it.
        let names = match pick.records {
            Records::Costumes => costume_names(&s.doc, page),
            _ => HashMap::new(),
        };
        let asked = Asked {
            pick,
            skin,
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
mod perf_tests;
#[cfg(test)]
mod tests;
