//! "Its own look" of a cloned item: the copy gets an entry of its own in the item type's model list (`Item\NN.ITM`),
//! which names a copy of the original's texture, of its mesh, or of both, under new names. The new files go into the
//! client's change list, the entry into the list's open table, and the copy's `model` names the entry: all of it is a
//! part of the clone's one action (`commands/clone.rs`).
//!
//! Only an item whose model is an entry of such a list has one (a weapon or a shield, `looks::Wanted::Weapon`): armour
//! is drawn from a body's own lists and a weapon skin from its own table, and neither is copied here.
//!
//! Everything is looked at before anything changes ([`ready`]): the client's change list is held first, as everywhere,
//! then the tables are read, then the files. [`Ready::still`] is asked again once the tables are locked for the copy.
//! A preview looks the same way, and so holds the list for that moment; it reads no file's bytes and writes nothing.
//!
//! Undo takes the new files out of the change list with the tables' steps. Two cases leave it to the user, who sees
//! the files in the list: a table of the action saved since names them in its saved file, so they stay; and a file
//! taken out of the list by hand is out already (`changes/step.rs`, `undo_group::step_list`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::{self, Wanted};
use studio_formats::tables::characters::bad_name;
use studio_formats::tables::models::{bytes, item_model_assets, tables};
use studio_formats::tables::session::{FieldEdit, RowsEdit};
use studio_formats::tables::{Step, TableDocument};

use super::changes::{self, ChangeList, ClientChanges, ListStep};
use super::changes_table::client_table;
use super::glb_replace::{self, Made};
use super::hold::Held;
use super::rebase::{added_copy, refuse_deleted};
use super::route::bytes_now;
use super::row_files::entry_now;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

/// The most bytes of one file that is copied: the copy is kept with the action, so that Redo can put it back.
const MOST_COPIED: usize = 64 << 20;
/// The numbers tried for a name not taken yet: `sword_2.dds` to `sword_99.dds`.
const MOST_TRIED: u32 = 99;

/// What the form asks for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    /// The item type's model list, open as a table.
    pub table_id: u64,
    /// The client's index as the page saw it ([`changes::client_seen`]).
    pub seen: String,
    /// The name of the copy's own texture file; `None`: it keeps the original's.
    pub texture: Option<String>,
    /// The name of the copy's own mesh file; `None`: it keeps the original's.
    pub mesh: Option<String>,
    /// The entry the form showed for it; another one now refuses the copy.
    pub expect: Option<usize>,
}

/// What the form offers for a row: where its model is listed, and names not taken yet.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinOffer {
    pub archive_id: u64,
    /// The list's file in the client, which the form opens as a table.
    pub entry: usize,
    pub list: String,
    pub record: u32,
    pub mesh: String,
    pub texture: Option<String>,
    pub mesh_new: String,
    pub texture_new: Option<String>,
}

/// What a copy with its own look adds, in words for the form.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkinPlan {
    pub list: String,
    /// The entry the list gets, which the copy's `model` names.
    pub entry: usize,
    pub lines: Vec<String>,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// The row's model list as the tables say it: read with the tables locked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shape {
    archive_id: u64,
    /// The list's path in the client, and its entry there.
    list: String,
    entry: usize,
    record: u32,
    mesh: String,
    texture: Option<String>,
    /// How many rows `meshes`, `textures` and `entries` have.
    counts: [usize; 3],
    names: [Vec<String>; 2],
    /// The list's table as it was read.
    revision: u64,
}

/// A copy's own look, looked at and ready to be made: the client's change list is held until it is dropped.
pub(crate) struct Ready {
    shape: Shape,
    pub plan: SkinPlan,
    /// The list's table, and what is added to it.
    pub table_id: u64,
    pub parts: Vec<RowsEdit>,
    /// The new files: each one's path as the lists name it, its path in the index, and its bytes (none read: a
    /// preview).
    files: Vec<(String, Vec<u8>, Vec<u8>)>,
    archive: Arc<OpenArchive>,
    work: PathBuf,
    before: ChangeList,
    _held: Held,
}

/// What row `row` of `list` of the main table asks for, if that is an entry of a model list.
fn weapon(main: &TableDoc, list: &[Step], row: usize) -> CommandResult<(String, u32)> {
    let s = &main.session;
    let schema_id = s.rules.map_or("", |r| r.schema_id);
    match looks::wanted(
        schema_id,
        &main.title,
        &s.doc.schema,
        &s.doc.root,
        list,
        row,
    ) {
        Ok(Wanted::Weapon { table, record }) => Ok((table, record)),
        Ok(Wanted::Skin { .. }) => Err(refuse(
            "A weapon skin's model is kept in the weapon skin table: choose it with the model picker",
        )),
        Ok(_) => Err(refuse(
            "Only an item whose model is an entry of a model list (a weapon or a shield) gets files of its own here",
        )),
        Err(why) => Err(refuse(why)),
    }
}

/// The names of the list `names` of a model list's document.
fn names_of(doc: &TableDocument, names: &str) -> CommandResult<Vec<String>> {
    let read = || -> studio_formats::error::Result<Vec<String>> {
        (tables(&doc.schema, &doc.root, names)?.iter())
            .map(|t| bytes(&doc.schema, t, "bytes").map(decode_ansi))
            .collect()
    };
    read().map_err(|e| CommandError::new("invalid_data", e.to_string()))
}

/// A model of a model list: its mesh, its texture, how many rows `meshes`, `textures` and `entries` have, and the
/// names of the first two.
type Listed = (String, Option<String>, [usize; 3], [Vec<String>; 2]);

/// The model `record` of the model list `doc`: its mesh, its texture, and the list's names and counts.
fn listed(doc: &TableDocument, record: u32) -> CommandResult<Listed> {
    let (mesh, texture, _) = item_model_assets(record, &doc.schema, &doc.root).map_err(refuse)?;
    let entries = tables(&doc.schema, &doc.root, "entries")
        .map_err(|e| CommandError::new("invalid_data", e.to_string()))?
        .len();
    let names = [names_of(doc, "meshes")?, names_of(doc, "textures")?];
    let counts = [names[0].len(), names[1].len(), entries];
    Ok((mesh, texture, counts, names))
}

/// The file's own name of a path of the client.
fn file_of(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(folder, _)| folder)
}

/// Whether `path` is a file the change list of the client `id` adds: one that waits for the client's save.
pub(crate) fn waits(state: &AppState, id: u64, path: &str) -> bool {
    added_copy(state, id, path).is_some()
}

/// Whether the client, with its change list as it is, has a file at `path`.
fn there(state: &AppState, archive: &OpenArchive, id: u64, path: &str) -> bool {
    entry_now(state, archive, path).is_some() || added_copy(state, id, path).is_some()
}

/// A name beside `path` that neither the client nor the list `names` has: `sword_2.dds`.
fn free_name(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    path: &str,
    names: &[String],
) -> String {
    let name = file_of(path);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if ext.is_empty() { "" } else { "." };
    let free = |new: &String| {
        !names.iter().any(|n| n.eq_ignore_ascii_case(new))
            && !there(state, archive, id, &format!("{}\\{new}", folder_of(path)))
    };
    (2..=MOST_TRIED)
        .map(|n| format!("{stem}_{n}{dot}{ext}"))
        .find(free)
        .unwrap_or_else(|| format!("{stem}_copy{dot}{ext}"))
}

/// What the form offers for row `row` of `list` of the open table `table_id`; refused where the row has no entry of a
/// model list.
pub(crate) fn offer(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
) -> CommandResult<SkinOffer> {
    let (archive_id, (table, record)) = with_doc(state, table_id, |main| {
        Ok((main.archive_id, weapon(main, list, row)?))
    })?;
    let archive = state.archive(archive_id)?;
    let missing = || CommandError::not_found(format!("{table} is not in this client"));
    let entry = entry_now(state, &archive, &table).ok_or_else(missing)?;
    let doc = crate::commands::legacy_stage::client_table(state, &archive, archive_id, &table)
        .map_err(|m| CommandError::new("invalid_data", m))?
        .ok_or_else(missing)?;
    let (mesh, texture, _, names) = listed(&doc, record)?;
    Ok(SkinOffer {
        archive_id,
        entry,
        mesh_new: free_name(state, &archive, archive_id, &mesh, &names[0]),
        texture_new: (texture.as_deref())
            .map(|t| free_name(state, &archive, archive_id, t, &names[1])),
        mesh: file_of(&mesh).to_owned(),
        texture: texture.as_deref().map(|t| file_of(t).to_owned()),
        list: table,
        record,
    })
}

/// The row's model list as the two open tables say it.
fn shape(
    state: &AppState,
    tables: &HashMap<u64, TableDoc>,
    (main_id, list, row): (u64, &[Step], usize),
    table_id: u64,
) -> CommandResult<Shape> {
    let main = (tables.get(&main_id))
        .ok_or_else(|| CommandError::not_found(format!("table {main_id} is not open")))?;
    let (table, record) = weapon(main, list, row)?;
    let of = (tables.get(&table_id))
        .filter(|_| table_id != main_id)
        .ok_or_else(|| {
            refuse(format!(
                "{table} was closed meanwhile: look at the copy again"
            ))
        })?;
    if let Some(why) = &of.older {
        return Err(refuse(format!("{table}: {why}")));
    }
    let own = client_table(state, of).filter(|(id, _)| *id == main.archive_id);
    let is_list = (of.session.rules).is_some_and(|r| r.schema_id == "ITM_")
        && looks::in_client(&of.title).eq_ignore_ascii_case(&table);
    let Some((archive_id, entry)) = own.filter(|_| is_list) else {
        return Err(refuse(format!(
            "The table opened for the copy's look is not {table} of this client"
        )));
    };
    let (mesh, texture, counts, names) = listed(&of.session.doc, record)?;
    Ok(Shape {
        archive_id,
        list: table,
        entry,
        record,
        mesh,
        texture,
        counts,
        names,
        revision: of.session.revision(),
    })
}

/// The new name `new` for a copy of the file `old`, checked: `kind` is "texture" or "model".
fn new_name(kind: &str, old: &str, new: &str, names: &[String]) -> CommandResult<String> {
    let new = new.trim();
    let old = file_of(old);
    if new.is_empty() {
        return Err(refuse(format!("Type a name for the copy's {kind} file")));
    }
    // A list keeps a name as bytes the game reads; plain characters are the same bytes in every code page.
    if !new.is_ascii() {
        return Err(refuse(format!(
            "\"{new}\": use plain letters, digits and signs for a file name"
        )));
    }
    if let Some(why) = bad_name(new.as_bytes()) {
        return Err(refuse(format!("\"{new}\" {why}")));
    }
    changes::name_bytes(new)?;
    let ext = |name: &str| name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match (ext(old), ext(new)) {
        (Some(was), is) if is.as_ref() != Some(&was) => {
            return Err(refuse(format!(
                "\"{new}\" must end in .{was}, as {old} does: the game reads a file by its ending"
            )));
        }
        _ => {}
    }
    if names.iter().any(|n| n.eq_ignore_ascii_case(new)) {
        return Err(refuse(format!(
            "The list names {new} already: choose another name for the copy's {kind} file"
        )));
    }
    Ok(new.to_owned())
}

/// The bytes of the file at `path` as the client has it now, its staged copy if it has one.
fn bytes_at(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    path: &str,
) -> CommandResult<Vec<u8>> {
    let bytes = match entry_now(state, archive, path) {
        Some(entry) => bytes_now(state, id, entry)?,
        None => {
            let copy = added_copy(state, id, path).ok_or_else(|| {
                refuse(format!(
                    "{path} is not in this client: there is no file to copy"
                ))
            })?;
            std::fs::read(&copy)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", copy.display())))?
        }
    };
    if bytes.len() > MOST_COPIED {
        return Err(refuse(format!(
            "{path} is larger than {} MB: copy it in the client's files instead",
            MOST_COPIED >> 20
        )));
    }
    Ok(bytes)
}

/// The client a copy's files are made in, its change list held and read.
struct Client<'a> {
    state: &'a AppState,
    archive: &'a OpenArchive,
    id: u64,
    before: &'a ChangeList,
}

impl Client<'_> {
    /// A copy of the file `old` named `new` beside it: its path as the lists name it, its path in the index and, when
    /// `read`, its bytes. Refused where the client or its change list has such a file, or none to copy.
    fn copied(
        &self,
        kind: &str,
        old: &str,
        new: &str,
        read: bool,
    ) -> CommandResult<(String, Vec<u8>, Vec<u8>)> {
        let Self {
            state,
            archive,
            id,
            before,
        } = *self;
        let to = format!("{}\\{new}", folder_of(old));
        if there(state, archive, id, &to) {
            return Err(refuse(format!(
                "{to} is there already: choose another name for the copy's {kind} file"
            )));
        }
        let index = archive.pack.client().index();
        let path = glb_replace::new_path(index, &to)?;
        refuse_deleted(&before.changes, index, &path, None)?;
        changes::refuse_added_twin(index, changes::added(&before.changes), &path)?;
        let bytes = match read {
            true => bytes_at(state, archive, id, old)?,
            false if there(state, archive, id, old) => Vec::new(),
            false => {
                return Err(refuse(format!(
                    "{old} is not in this client: there is no file to copy"
                )));
            }
        };
        Ok((to, path, bytes))
    }
}

/// Refuses a model typed for a copy whose own look gives it one.
pub(crate) fn refuse_typed_model(edits: &[FieldEdit]) -> CommandResult<()> {
    let model = |e: &FieldEdit| matches!(&e.path[..], [Step::Field(f)] if f == "model");
    match edits.iter().any(model) {
        true => Err(refuse(
            "The copy's model is the new one its own files get: take Model out of the values typed for it, or untick \
             its own files",
        )),
        false => Ok(()),
    }
}

/// The client's change list as it is after the new files went in.
#[cfg(not(test))]
fn read_list(work: &std::path::Path) -> CommandResult<ChangeList> {
    changes::read(work)
}

/// [`read_list`] for the tests, which can make it fail: the one step after the files are in the list.
#[cfg(test)]
fn read_list(work: &std::path::Path) -> CommandResult<ChangeList> {
    match tests::FAIL_READ.with(std::cell::Cell::get) {
        true => Err(CommandError::new("io", "the list could not be read")),
        false => changes::read(work),
    }
}

/// Looks at the look `skin` asks for the copy of row `row` of `list` of table `main_id`; `read`: the files' bytes are
/// read too, for the copy itself. Refused, nothing is held.
pub(crate) fn ready(
    state: &AppState,
    (main_id, list, row): (u64, &[Step], usize),
    skin: &Skin,
    read: bool,
) -> CommandResult<Ready> {
    if skin.texture.is_none() && skin.mesh.is_none() {
        return Err(refuse("Choose which file the copy gets of its own"));
    }
    let archive_id = with_doc(state, main_id, |main| Ok(main.archive_id))?;
    let archive = changes::client_seen(state, archive_id, &skin.seen)?;
    let work = changes::work_of(state, &archive)?;
    // The list first, then the documents: the order the list's save and Undo take them in.
    let held = super::hold::hold(&work)?;
    let before = changes::current(&archive, &work)?;
    let shape = shape(state, &state.tables(), (main_id, list, row), skin.table_id)?;
    if entry_now(state, &archive, &shape.list) != Some(shape.entry) {
        return Err(refuse(format!(
            "{} is another file in the client now: look at the copy again",
            shape.list
        )));
    }
    let [meshes, textures, entry] = shape.counts;
    let mut parts = Vec::new();
    let mut files = Vec::new();
    let mut lines = Vec::new();
    let mut entry_edits = Vec::new();
    let wanted = [
        (
            "model",
            "meshes",
            "mesh",
            meshes,
            skin.mesh.as_deref(),
            Some(shape.mesh.as_str()),
            &shape.names[0],
        ),
        (
            "texture",
            "textures",
            "texture",
            textures,
            skin.texture.as_deref(),
            shape.texture.as_deref(),
            &shape.names[1],
        ),
    ];
    let client = Client {
        state,
        archive: &archive,
        id: archive_id,
        before: &before,
    };
    for (kind, names, field, at, new, old, taken) in wanted {
        let Some(new) = new else { continue };
        let old = old.ok_or_else(|| {
            refuse(format!(
                "Model {} of {} names no {kind} file, so there is none to copy",
                shape.record, shape.list
            ))
        })?;
        let new = new_name(kind, old, new, taken)?;
        let (to, path, bytes) = client.copied(kind, old, &new, read)?;
        parts.push(RowsEdit::Add {
            list: vec![Step::Field(names.to_owned())],
            duplicate: None,
            edits: vec![FieldEdit {
                path: vec![Step::Field("bytes".to_owned())],
                text: new,
            }],
        });
        entry_edits.push(FieldEdit {
            path: vec![Step::Field(field.to_owned())],
            text: at.to_string(),
        });
        lines.push(format!(
            "{old} is copied as {to}: a new file in the client's change list."
        ));
        files.push((to, path, bytes));
    }
    parts.push(RowsEdit::Add {
        list: vec![Step::Field("entries".to_owned())],
        duplicate: Some(shape.record as usize),
        edits: entry_edits,
    });
    lines.insert(
        0,
        format!(
            "{} gets model {entry}, a copy of model {} that names the new file{}.",
            file_of(&shape.list),
            shape.record,
            if files.len() == 1 { "" } else { "s" }
        ),
    );
    if skin.expect.is_some_and(|e| e != entry) {
        return Err(refuse(format!(
            "{} changed meanwhile: look at the copy again",
            shape.list
        )));
    }
    Ok(Ready {
        plan: SkinPlan {
            list: shape.list.clone(),
            entry,
            lines,
        },
        shape,
        table_id: skin.table_id,
        parts,
        files,
        archive,
        work,
        before,
        _held: held,
    })
}

impl Ready {
    /// The value of the copy's row that names its new model.
    pub(crate) fn model(&self) -> FieldEdit {
        FieldEdit {
            path: vec![Step::Field("model".to_owned())],
            text: self.plan.entry.to_string(),
        }
    }

    /// Refuses when the tables, now locked for the copy, are not as they were looked at.
    pub(crate) fn still(
        &self,
        state: &AppState,
        tables: &HashMap<u64, TableDoc>,
        main: (u64, &[Step], usize),
    ) -> CommandResult<()> {
        match shape(state, tables, main, self.table_id) {
            Ok(now) if now == self.shape => Ok(()),
            Ok(_) => Err(refuse(format!(
                "{} changed meanwhile: look at the copy again. Nothing was changed",
                self.shape.list
            ))),
            Err(why) => Err(why),
        }
    }

    /// Puts the new files into the client's change list as one change. What the list shows then, and the step that
    /// takes them out again with the tables' steps.
    pub(crate) fn stage(&self) -> CommandResult<(ClientChanges, u64, ListStep)> {
        let id = self.shape.archive_id;
        let made: Vec<Made> = (self.files.iter())
            .map(|(path, _, bytes)| Made {
                path: path.clone(),
                entry: None,
                bytes: bytes.clone(),
            })
            .collect();
        let view = glb_replace::stage(&self.work, &self.archive, id, &made)?;
        let now = match read_list(&self.work) {
            Ok(now) => now,
            // The files are in the list and the tables are about to be taken back: the list goes back with them.
            Err(why) => {
                let copies: Vec<String> = (self.before.next..)
                    .take(made.len())
                    .map(|n| format!("{n}.copy"))
                    .collect();
                return Err(match changes::put_back(&self.work, &self.before, &copies) {
                    Ok(()) => why,
                    Err(e) => refuse(format!(
                        "The copy was not made ({}), and its new files stayed in the client's change list ({}): \
                         undo them there",
                        why.message, e.message
                    )),
                });
            }
        };
        let files: Vec<(Vec<u8>, Vec<u8>)> = (self.files.iter())
            .map(|(_, path, bytes)| (path.clone(), bytes.clone()))
            .collect();
        let step = ListStep::of_added(id, (&self.before, &now), &files);
        Ok((view, id, step))
    }
}

#[cfg(test)]
#[path = "clone_skin_tests.rs"]
mod tests;
