//! "Its own look" of a cloned item: the copy gets a model of its own in the lists the game reads its files from, which
//! names a copy of the original's texture, of its mesh, or of both, under new names. The new files go into the
//! client's change list, the model into each list's open table, and the copy's `model` names it: all of it is a part of
//! the clone's one action (`commands/clone.rs`).
//!
//! A weapon or a shield has one list, its type's (`Item\NN.ITM`, `looks::Wanted::Weapon`). An armour piece has one per
//! body that wears it (`Character\<race>\<stem>_<part>.MLT`), and one `model` for them all: the copy's model is the
//! number after the longest of the part's lists of every body, so that it is this armour on each, and a shorter list
//! is filled up to it with empty rows (mesh -1, as real lists have them). A costume is a record of the costume table
//! that names a row in the list of each part of each body that wears it ([`costume`]). A weapon skin is drawn from
//! its own table, and is not copied here.
//!
//! Everything is looked at before anything changes ([`ready`]): the client's change list is held first, as everywhere
//! ([`super::clone_own::hold`]), then the tables are read, then the files. [`Ready::still`] is asked again once the tables are locked for the copy.
//! A preview looks the same way, and so holds the list for that moment; it reads no file's bytes and writes nothing.
//!
//! Undo takes the new files out of the change list with the tables' steps. Two cases leave it to the user, who sees
//! the files in the list: a table of the action saved since names them in its saved file, so they stay; and a file
//! taken out of the list by hand is out already (`changes/step.rs`, `undo_group::step_list`).

mod costume;
mod files;
mod lists;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use studio_formats::tables::Step;
use studio_formats::tables::session::{FieldEdit, RowsEdit};

use super::ani6;
use super::changes::{self, ChangeList};
use super::clone_own::{HeldClient, OwnFile};
use super::rebase::added_copy;
use super::row_files::{change_list, entry_now};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

use files::{
    Client, Gathered, MOST_TRIED, file_of, folder_of, free_name, named, there, with_ending,
};
use lists::{
    Kind, ListShape, Shape, absent_words, asked, empty_words, has, listed, longest, read_table,
    shape,
};

/// What the form asks for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    /// The lists the copy's model goes into, open as tables: a weapon's one, an armour's one per body.
    pub tables: Vec<u64>,
    /// The client's index as the page saw it ([`changes::client_seen`]).
    pub seen: String,
    /// The copy gets textures of its own: a weapon's by this name, an armour's each by its own name with this ending
    /// (`plate.dds` with `2` is `plate_2.dds`); `None`: it keeps the original's.
    pub texture: Option<String>,
    /// The same for its meshes.
    pub mesh: Option<String>,
    /// The model the form showed for it; another one now refuses the copy.
    pub expect: Option<usize>,
}

/// A list of a look: its path in the client, and its entry there, which the form opens as a table.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct OfferList {
    pub entry: usize,
    pub list: String,
}

/// What the form offers for a row: where its model is listed, and names not taken yet.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinOffer {
    pub archive_id: u64,
    pub lists: Vec<OfferList>,
    pub record: u32,
    /// How the new files are named: `name`, each by the name typed for it (a weapon's two files); `ending`, each by
    /// its own name with the one ending typed (an armour's, a file or more per body).
    pub naming: &'static str,
    /// The original's files, the first of them; `meshes` and `textures` count them all.
    pub mesh: String,
    pub texture: Option<String>,
    pub meshes: usize,
    pub textures: usize,
    /// A name, or an ending, not taken yet.
    pub mesh_new: String,
    pub texture_new: Option<String>,
    /// What the copy will not get, in words: a body that draws nothing of the item.
    pub notes: Vec<String>,
    /// A costume's: its table and how many lists it is drawn from, none of which is opened as a table.
    pub costume: Option<CostumeWords>,
}

/// What the form says of a costume: the table its record is in, how many lists get a row for the copy, and how many
/// numbers an item's Model can still name for a costume (after the copy, in a plan).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CostumeWords {
    pub table: String,
    pub lists: usize,
    pub left: usize,
}

/// What a copy with its own look adds, in words for the form.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkinPlan {
    /// The lists that get the model.
    pub lists: Vec<String>,
    /// The model they get, which the copy's `model` names.
    pub entry: usize,
    /// How many new files the client's change list gets.
    pub files: usize,
    pub lines: Vec<String>,
    /// A costume's: `entry` is its record in this table, and `lists` here stays empty.
    pub costume: Option<CostumeWords>,
}

/// The highest model an item's row can name: its `model` is one byte (`legacy_layout.rs`, `table Item`).
const MOST_MODEL: usize = 255;
/// The values of an item that decide which bodies wear it (`looks::wearers`), with their titles.
const WEARER_FIELDS: [(&str, &str); 3] =
    [("family", "Family"), ("jobs", "Jobs"), ("special", "Use")];

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// A copy's own look, looked at and ready to be made while the client's change list is held.
pub(crate) struct Ready {
    shape: Shape,
    pub plan: SkinPlan,
    /// The lists' tables as the form named them, and what is added to each that gets something.
    tables: Vec<u64>,
    pub lists: Vec<(u64, Vec<RowsEdit>)>,
    /// The new files: each one's path as the lists name it, its path in the index, and its bytes (none read: a
    /// preview).
    files: Vec<(String, Vec<u8>, Vec<u8>)>,
    /// A costume's: the costume table and the lists with their new rows, each in place of the client's file.
    replaced: Vec<OwnFile>,
}

/// Whether `path` is a file the change list of the client `id` adds: one that waits for the client's save.
pub(crate) fn waits(state: &AppState, id: u64, path: &str) -> bool {
    added_copy(state, id, path).is_some()
}

/// What the form offers for row `row` of `list` of the open table `table_id`; refused where the row's model is no row
/// of the client's lists.
pub(crate) fn offer(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
) -> CommandResult<SkinOffer> {
    let (archive_id, asked) = with_doc(state, table_id, |main| {
        Ok((main.archive_id, asked(main, list, row)?))
    })?;
    let archive = state.archive(archive_id)?;
    if asked.kind == Kind::Costume {
        return costume::offer(state, archive_id, &archive, &asked);
    }
    let mut lists = Vec::new();
    let mut notes = Vec::new();
    // The original's files, each once, and every name the lists have.
    let mut files: [Vec<String>; 2] = Default::default();
    let mut taken: [Vec<String>; 2] = Default::default();
    for path in asked.lists {
        let found = match entry_now(state, &archive, &path) {
            Some(entry) => read_table(state, &archive, archive_id, &path)?.map(|doc| (entry, doc)),
            None => None,
        };
        let Some((entry, doc)) = found else {
            if asked.kind == Kind::Weapon {
                return Err(CommandError::not_found(format!(
                    "{path} is not in this client"
                )));
            }
            notes.push(absent_words(&path));
            continue;
        };
        let (source, _, names) = listed(asked.kind, &path, &doc, asked.record)?;
        match source {
            Some((mesh, texture)) => {
                for (all, file) in files.iter_mut().zip([Some(mesh), texture]) {
                    if let Some(file) = file.filter(|f| !has(all, f)) {
                        all.push(file);
                    }
                }
            }
            None => notes.push(empty_words(&path, asked.record)),
        }
        for (all, names) in taken.iter_mut().zip(names) {
            all.extend(names);
        }
        lists.push(OfferList { entry, list: path });
    }
    let [meshes, textures] = files;
    let Some(mesh) = meshes.first() else {
        return Err(refuse(format!(
            "Model {} draws nothing on the bodies that wear this item, so there is no file to copy",
            asked.record
        )));
    };
    let free = |path: &str, names: &[String]| free_name(state, &archive, archive_id, path, names);
    let (mesh_new, texture_new) = match asked.kind {
        Kind::Weapon => (
            free(mesh, &taken[0]),
            textures.first().map(|t| free(t, &taken[1])),
        ),
        Kind::Armour | Kind::Costume => {
            let ending = free_ending(state, &archive, archive_id, [&meshes, &textures], &taken);
            (ending.clone(), textures.first().map(|_| ending))
        }
    };
    Ok(SkinOffer {
        archive_id,
        lists,
        record: asked.record,
        naming: match asked.kind {
            Kind::Weapon => "name",
            Kind::Armour | Kind::Costume => "ending",
        },
        mesh: file_of(mesh).to_owned(),
        texture: textures.first().map(|t| file_of(t).to_owned()),
        meshes: meshes.len(),
        textures: textures.len(),
        mesh_new,
        texture_new,
        notes,
        costume: None,
    })
}

/// An ending not taken yet for the copies of `meshes` and `textures`, whose lists have the names `taken`: one with
/// which the copy itself would take every name it makes, a colour mask's too.
fn free_ending(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    [meshes, textures]: [&Vec<String>; 2],
    taken: &[Vec<String>; 2],
) -> String {
    let before = change_list(state, archive);
    let masked = ani6::episode8(archive);
    let fits = |ending: &String| {
        let mut tried = Gathered::default();
        let kinds = [
            ("model", meshes, &taken[0]),
            ("texture", textures, &taken[1]),
        ];
        kinds.into_iter().all(|(kind, files, names)| {
            files.iter().all(|old| {
                let new = with_ending(file_of(old), ending);
                let Some(before) = &before else {
                    let to = format!("{}\\{new}", folder_of(old));
                    return !has(names, &new) && !there(state, archive, archive_id, &to);
                };
                let client = Client {
                    state,
                    archive,
                    id: archive_id,
                    before,
                };
                let masked = masked && kind == "texture";
                (tried.copy(&client, (kind, masked), (old, &new), names, false)).is_ok()
            })
        })
    };
    (2..=MOST_TRIED)
        .map(|n| n.to_string())
        .find(fits)
        .unwrap_or_else(|| "copy".to_owned())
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
pub(super) fn read_list(work: &std::path::Path) -> CommandResult<ChangeList> {
    changes::read(work)
}

/// [`read_list`] for the tests, which can make it fail: the one step after the files are in the list.
#[cfg(test)]
pub(super) fn read_list(work: &std::path::Path) -> CommandResult<ChangeList> {
    match tests::FAIL_READ.with(std::cell::Cell::get) {
        true => Err(CommandError::new("io", "the list could not be read")),
        false => changes::read(work),
    }
}

fn value(field: &str, text: impl Into<String>) -> FieldEdit {
    FieldEdit {
        path: vec![Step::Field(field.to_owned())],
        text: text.into(),
    }
}

fn add_to(list: &str, duplicate: Option<usize>, edits: Vec<FieldEdit>) -> RowsEdit {
    RowsEdit::Add {
        list: vec![Step::Field(list.to_owned())],
        duplicate,
        edits,
    }
}

/// What one list gets for model `entry`: the rows that fill it up to there, the new files' names, and the model, a
/// copy of the original's that names them. Nothing where the original draws nothing.
fn list_parts(
    shape: &Shape,
    l: &ListShape,
    entry: usize,
    skin: &Skin,
    (client, read): (&Client<'_>, bool),
    made: &mut Gathered,
) -> CommandResult<Vec<RowsEdit>> {
    let Some((mesh, texture)) = &l.source else {
        made.lines.push(empty_words(&l.list, shape.record));
        return Ok(Vec::new());
    };
    let [meshes, textures, rows] = l.counts;
    let armour = shape.kind == Kind::Armour;
    let mut parts = Vec::new();
    if rows < entry {
        // A row that names no mesh draws nothing, as a number past the list does.
        let empty = || vec![value("mesh", "-1"), value("texture", "-1")];
        parts.extend((rows..entry).map(|_| add_to("entries", None, empty())));
        made.lines.push(format!(
            "{} gets {} empty row{} first, so that model {entry} is the same number in every list.",
            file_of(&l.list),
            entry - rows,
            if entry - rows == 1 { "" } else { "s" }
        ));
    }
    let wanted = [
        ("model", "meshes", "mesh", meshes, &skin.mesh, Some(mesh)),
        (
            "texture",
            "textures",
            "texture",
            textures,
            &skin.texture,
            texture.as_ref(),
        ),
    ];
    let mut entry_edits = Vec::new();
    for ((kind, names, field, at, typed, old), taken) in wanted.into_iter().zip(&l.names) {
        let Some(typed) = typed else { continue };
        let Some(old) = old else {
            // A weapon's one list is the whole look; a body drawn without a texture stays so, and is told.
            if !armour {
                return Err(refuse(format!(
                    "Model {} of {} names no {kind} file, so there is none to copy",
                    shape.record, l.list
                )));
            }
            made.lines.push(format!(
                "{} names no {kind} file for model {}, so the copy has none of its own there.",
                file_of(&l.list),
                shape.record
            ));
            continue;
        };
        made.kinds.push(kind);
        if armour && typed.trim().is_empty() {
            return Err(refuse(format!(
                "Type an ending for the names of the copy's {kind} files"
            )));
        }
        let masked = armour && kind == "texture" && ani6::episode8(client.archive);
        let new = named(shape.kind, old, typed);
        let new = made.copy(client, (kind, masked), (old, &new), taken, read)?;
        parts.push(add_to(names, None, vec![value("bytes", new)]));
        entry_edits.push(value(field, at.to_string()));
    }
    parts.push(add_to("entries", Some(shape.record as usize), entry_edits));
    Ok(parts)
}

/// Looks at the look `skin` asks for the copy of row `row` of `list` of table `main_id`, whose client's change list
/// is `held`; `read`: the files' bytes are read too, for the copy itself.
pub(crate) fn ready(
    state: &AppState,
    held: &HeldClient,
    (main_id, list, row): (u64, &[Step], usize),
    skin: &Skin,
    read: bool,
) -> CommandResult<Ready> {
    if skin.texture.is_none() && skin.mesh.is_none() {
        return Err(refuse("Choose which file the copy gets of its own"));
    }
    let asked = with_doc(state, main_id, |main| asked(main, list, row))?;
    if asked.kind == Kind::Costume {
        return costume::ready(state, held, skin, read, &asked);
    }
    let part = asked.part;
    let (archive, archive_id, before) = (&held.archive, held.id, &held.before);
    // An armour's model is past every body's list of its part, the bodies that do not wear it too.
    let most = match part {
        Some(part) => longest(state, archive, archive_id, part)?,
        None => 0,
    };
    let shape = shape(state, &state.tables(), (main_id, list, row), &skin.tables)?;
    for l in &shape.lists {
        if entry_now(state, archive, &l.list) != Some(l.entry) {
            return Err(refuse(format!(
                "{} is another file in the client now: look at the copy again",
                l.list
            )));
        }
    }
    let entry = (shape.lists.iter().map(|l| l.counts[2])).fold(most, usize::max);
    // Said before a list is filled up to a number the copy could not name.
    if shape.kind == Kind::Armour && entry > MOST_MODEL {
        return Err(refuse(format!(
            "The lists of this part have {entry} models already, and an item's Model counts to {MOST_MODEL}: there \
             is no number left for a model of its own"
        )));
    }
    let client = Client {
        state,
        archive,
        id: archive_id,
        before,
    };
    let mut made = Gathered::default();
    let mut lists = Vec::new();
    for l in &shape.lists {
        let parts = list_parts(&shape, l, entry, skin, (&client, read), &mut made)?;
        if !parts.is_empty() {
            lists.push((l.table_id, parts));
        }
    }
    let Gathered {
        files,
        mut lines,
        kinds,
    } = made;
    let got: Vec<&str> = (shape.lists.iter())
        .filter(|l| l.source.is_some())
        .map(|l| file_of(&l.list))
        .collect();
    if got.is_empty() {
        return Err(refuse(format!(
            "Model {} draws nothing on the bodies that wear this item, so there is no file to copy",
            shape.record
        )));
    }
    // What was asked for and no list has: nothing is made for half of what the form shows.
    let asked = [("model", &skin.mesh), ("texture", &skin.texture)];
    let none = |(kind, typed): &(&str, &Option<String>)| typed.is_some() && !kinds.contains(kind);
    if let Some((kind, _)) = asked.iter().find(|a| none(a)) {
        return Err(refuse(format!(
            "No list names a {kind} file for model {}, so there is none to copy",
            shape.record
        )));
    }
    let many = if files.len() == 1 { "" } else { "s" };
    lines.insert(
        0,
        match &got[..] {
            [one] => format!(
                "{one} gets model {entry}, a copy of model {} that names the new file{many}.",
                shape.record
            ),
            _ => format!(
                "{} lists get model {entry}, a copy of their model {} with the new file{many} where it names the \
                 original's: {}.",
                got.len(),
                shape.record,
                got.join(", ")
            ),
        },
    );
    lines.extend(shape.absent.iter().map(|path| absent_words(path)));
    if skin.expect.is_some_and(|e| e != entry) {
        return Err(refuse(format!(
            "{} changed meanwhile: look at the copy again",
            shape.said()
        )));
    }
    Ok(Ready {
        plan: SkinPlan {
            lists: (shape.lists.iter())
                .filter(|l| l.source.is_some())
                .map(|l| l.list.clone())
                .collect(),
            entry,
            files: files.len(),
            lines,
            costume: None,
        },
        shape,
        tables: skin.tables.clone(),
        lists,
        files,
        replaced: Vec::new(),
    })
}

impl Ready {
    /// The value of the copy's row that names its new model.
    pub(crate) fn model(&self) -> FieldEdit {
        value("model", self.plan.entry.to_string())
    }

    /// Refuses a value typed for the copy that would make other bodies wear it than the original's: an armour's new
    /// model goes into the lists of those, and any other body would draw nothing of the copy.
    pub(crate) fn refuse_typed(&self, edits: &[FieldEdit]) -> CommandResult<()> {
        let typed = |field: &str| {
            (edits.iter()).any(|e| matches!(e.path.first(), Some(Step::Field(f)) if f == field))
        };
        match WEARER_FIELDS.iter().find(|(field, _)| typed(field)) {
            Some((_, title)) if self.shape.kind != Kind::Weapon => Err(refuse(format!(
                "The copy's own files are made for the bodies that wear the original: take {title} out of the values \
                 typed for it, or untick its own files"
            ))),
            _ => Ok(()),
        }
    }

    /// Whether `table_id` is one of the look's lists.
    pub(crate) fn lists(&self, table_id: u64) -> bool {
        self.tables.contains(&table_id)
    }

    /// Refuses when the tables, now locked for the copy, are not as they were looked at.
    pub(crate) fn still(
        &self,
        state: &AppState,
        tables: &HashMap<u64, TableDoc>,
        main: (u64, &[Step], usize),
    ) -> CommandResult<()> {
        match shape(state, tables, main, &self.tables) {
            Ok(now) if now == self.shape => self.still_closed(tables),
            Ok(_) => Err(refuse(format!(
                "{} changed meanwhile: look at the copy again. Nothing was changed",
                self.shape.said()
            ))),
            Err(why) => Err(why),
        }
    }

    /// Refuses a costume's table or list that was opened in a tab since it was looked at: it is about to be written
    /// in the change list, and its tab would hold other rows than its file.
    fn still_closed(&self, tables: &HashMap<u64, TableDoc>) -> CommandResult<()> {
        let id = self.shape.archive_id;
        let open = |f: &&OwnFile| {
            (f.entry).is_some_and(|e| tables.values().any(|d| d.archive_id == id && d.entry == e))
        };
        match self.replaced.iter().find(open) {
            None => Ok(()),
            Some(file) => Err(refuse(format!(
                "{} was opened in the studio meanwhile: close it, then make the copy. Nothing was changed",
                file.path
            ))),
        }
    }

    /// The new files, for the client's change list ([`super::clone_own::stage`]).
    pub(crate) fn files(&self) -> Vec<OwnFile> {
        (self.files.iter())
            .map(|(path, index_path, bytes)| OwnFile {
                path: path.clone(),
                index_path: index_path.clone(),
                entry: None,
                bytes: bytes.clone(),
                earlier: None,
                tied: false,
            })
            .chain(self.replaced.iter().cloned())
            .collect()
    }
}

#[cfg(test)]
#[path = "clone_skin_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "clone_skin_armour_tests.rs"]
mod armour_tests;

#[cfg(test)]
#[path = "clone_skin_costume_tests.rs"]
mod costume_tests;
