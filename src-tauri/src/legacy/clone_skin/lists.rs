//! The lists a look adds to, as a row asks for them and as their open tables say them.

use std::collections::HashMap;
use std::sync::Arc;

use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::{self, Wanted};
use studio_formats::tables::looks::{Body, ItemLook, PARTS, item_look, worn_part};
use studio_formats::tables::models::{bytes, item_model_assets, item_row_model, tables};
use studio_formats::tables::{Step, TableDocument};

use super::files::{file_of, folder_of};
use super::refuse;
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes_table::client_table;
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive, TableDoc};

/// Whose lists a look adds to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// The item type's one model list.
    Weapon,
    /// The part's list of each body that wears the item.
    Armour,
    /// A record of the costume table, and a row in the list of each part of each body that wears it
    /// ([`super::costume`]).
    Costume,
}

impl Kind {
    pub(super) fn schema_id(self) -> &'static str {
        match self {
            Self::Weapon => "ITM_",
            Self::Armour => "MLT_",
            // Its lists are written into the client's change list, none opened as a table.
            Self::Costume => "",
        }
    }
}

/// What a row asks of the client's lists, read from the row alone: its model `record` in each of `lists`.
pub(super) struct Asked {
    pub(super) kind: Kind,
    pub(super) record: u32,
    pub(super) lists: Vec<String>,
    /// An armour's part, as its lists are named.
    pub(super) part: Option<&'static str>,
    /// A costume's wearers, whose lists of every part it is drawn from.
    pub(super) bodies: Vec<Body>,
    /// For a costume: the costume numbers the table's costume items name, the original's too. A number an item names
    /// is not free for a copy, record or not: that item would draw the copy's costume.
    pub(super) named: Vec<usize>,
}

/// The costume numbers the costume items of the item table `main` name, each once.
fn costumes_named(main: &TableDoc, list: &[Step]) -> Vec<usize> {
    let s = &main.session;
    let schema_id = s.rules.map_or("", |r| r.schema_id);
    let schema = &s.doc.schema;
    let rows = tables(schema, &s.doc.root, "items").map_or(0, <[_]>::len);
    let mut named = Vec::new();
    for row in 0..rows {
        let Ok((kind, model)) = item_row_model(schema_id, schema, &s.doc.root, list, row) else {
            continue;
        };
        if let Ok(ItemLook::Costume { model }) = item_look(schema, kind, model, &[])
            && !named.contains(&model)
        {
            named.push(model);
        }
    }
    named
}

/// A body's list of `part`.
pub(super) fn body_list(body: Body, part: &str) -> CommandResult<String> {
    let (race, stem) = body.profile().map_err(refuse)?;
    Ok(format!(r"Character\{race}\{stem}_{part}.MLT"))
}

/// One list as its open table says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ListShape {
    pub(super) table_id: u64,
    /// The list's path in the client, and its entry there.
    pub(super) list: String,
    pub(super) entry: usize,
    /// The mesh and the texture the row's model names here, as paths of the client; `None`: it draws nothing here
    /// (an armour's: a row past the list, or one without a mesh).
    pub(super) source: Option<(String, Option<String>)>,
    /// How many rows `meshes`, `textures` and `entries` have.
    pub(super) counts: [usize; 3],
    pub(super) names: [Vec<String>; 2],
    /// The list's table as it was read.
    pub(super) revision: u64,
}

/// The row's lists as the tables say them: read with the tables locked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shape {
    pub(super) archive_id: u64,
    pub(super) kind: Kind,
    pub(super) record: u32,
    pub(super) lists: Vec<ListShape>,
    /// The lists of bodies that wear the item which the client does not have.
    pub(super) absent: Vec<String>,
    /// A costume's: the bodies that wear it and the costume numbers the table's items name ([`Asked`]). Its lists are
    /// open in no table, so these are what the tables can still change of it.
    pub(super) bodies: Vec<Body>,
    pub(super) named: Vec<usize>,
}

impl Shape {
    /// The lists, in words: the one, or how many.
    pub(super) fn said(&self) -> String {
        match &self.lists[..] {
            [] if self.kind == Kind::Costume => "The costume of the copy's look".to_owned(),
            [one] => one.list.clone(),
            lists => format!("One of the {} lists of the copy's look", lists.len()),
        }
    }
}

/// What row `row` of `list` of the main table asks for, if its model is a row of the client's lists.
pub(super) fn asked(main: &TableDoc, list: &[Step], row: usize) -> CommandResult<Asked> {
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
        Ok(Wanted::Weapon { table, record }) => Ok(Asked {
            kind: Kind::Weapon,
            record,
            lists: vec![table],
            part: None,
            bodies: Vec::new(),
            named: Vec::new(),
        }),
        Ok(Wanted::Skin { .. }) => Err(refuse(
            "A weapon skin's model is kept in the weapon skin table: choose it with the model picker",
        )),
        Ok(Wanted::Look {
            look: ItemLook::Armour { part, model },
            body,
            bodies,
        }) => {
            let no = || refuse("This armour's model is not one a body's list can have");
            let part = *PARTS.get(part).ok_or_else(no)?;
            let mut lists = Vec::new();
            for body in bodies.unwrap_or_else(|| vec![body]) {
                let path = body_list(body, part)?;
                if !lists.contains(&path) {
                    lists.push(path);
                }
            }
            Ok(Asked {
                kind: Kind::Armour,
                record: u32::try_from(model).map_err(|_| no())?,
                lists,
                part: Some(part),
                bodies: Vec::new(),
                named: Vec::new(),
            })
        }
        Ok(Wanted::Look {
            look: ItemLook::Costume { model },
            body,
            bodies,
        }) => Ok(Asked {
            kind: Kind::Costume,
            record: u32::try_from(model).map_err(|_| {
                refuse("This costume's model is not one the costume table can have")
            })?,
            lists: Vec::new(),
            part: None,
            bodies: bodies.unwrap_or_else(|| vec![body]),
            named: costumes_named(main, list),
        }),
        Ok(_) => Err(refuse(
            "Only an item whose model is a row of the client's lists (a weapon, a shield, an armour piece or a costume) \
             gets files of its own here",
        )),
        Err(why) => Err(refuse(why)),
    }
}

/// The names of the list `names` of a model list's document.
pub(super) fn names_of(doc: &TableDocument, names: &str) -> CommandResult<Vec<String>> {
    let read = || -> studio_formats::error::Result<Vec<String>> {
        (tables(&doc.schema, &doc.root, names)?.iter())
            .map(|t| bytes(&doc.schema, t, "bytes").map(decode_ansi))
            .collect()
    };
    read().map_err(|e| CommandError::new("invalid_data", e.to_string()))
}

/// A model of a list: its mesh and its texture (`None`: an armour's that draws nothing there), how many rows
/// `meshes`, `textures` and `entries` have, and the names of the first two.
pub(super) type Listed = (
    Option<(String, Option<String>)>,
    [usize; 3],
    [Vec<String>; 2],
);

/// The model `record` of the list `doc` at `list` of the client.
pub(super) fn listed(
    kind: Kind,
    list: &str,
    doc: &TableDocument,
    record: u32,
) -> CommandResult<Listed> {
    let bad =
        |e: studio_formats::error::FormatError| CommandError::new("invalid_data", e.to_string());
    let source = match kind {
        Kind::Weapon => {
            let (mesh, texture, _) =
                item_model_assets(record, &doc.schema, &doc.root).map_err(refuse)?;
            Some((mesh, texture))
        }
        // A body's files are beside its lists (`Character\<race>`).
        Kind::Armour | Kind::Costume => {
            worn_part(folder_of(list), &doc.schema, &doc.root, record as usize)
                .map_err(bad)?
                .map(|part| (part.mesh, part.texture))
        }
    };
    let entries = tables(&doc.schema, &doc.root, "entries")
        .map_err(bad)?
        .len();
    let names = [names_of(doc, "meshes")?, names_of(doc, "textures")?];
    let counts = [names[0].len(), names[1].len(), entries];
    Ok((source, counts, names))
}

/// The client's table at `path`, as the game reads it now.
pub(super) fn read_table(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    path: &str,
) -> CommandResult<Option<Arc<TableDocument>>> {
    crate::commands::legacy_stage::client_table(state, archive, id, path)
        .map_err(|m| CommandError::new("invalid_data", m))
}

/// How many models the longest list of `part` has, of every body's: the first number that is no body's yet. Not to
/// be called with the tables locked.
pub(super) fn longest(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    part: &str,
) -> CommandResult<usize> {
    let mut seen = Vec::new();
    let mut most = 0;
    let bodies = (0..4u8)
        .flat_map(|race| (0..6u8).flat_map(move |job| (0..2u8).map(move |sex| (race, job, sex))));
    for (race, job, sex) in bodies {
        let path = body_list(Body { race, job, sex }, part)?;
        if seen.contains(&path) {
            continue;
        }
        if let Some(doc) = read_table(state, archive, id, &path)? {
            let rows = tables(&doc.schema, &doc.root, "entries")
                .map_err(|e| CommandError::new("invalid_data", e.to_string()))?;
            most = most.max(rows.len());
        }
        seen.push(path);
    }
    Ok(most)
}

/// Whether `names` has `name`, in any case.
pub(super) fn has(names: &[String], name: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// What is said of a body's list the client does not have.
pub(super) fn absent_words(list: &str) -> String {
    format!(
        "{} is not in this client: that body draws nothing of the item, and nothing of the copy.",
        file_of(list)
    )
}

/// What is said of a body's list where the original's model draws nothing.
pub(super) fn empty_words(list: &str, record: u32) -> String {
    format!(
        "{} has no mesh for model {record}: that body draws nothing of the item, and nothing of the copy.",
        file_of(list)
    )
}

/// The row's lists as the open tables say them: each list the row asks for that the client has is one of `table_ids`.
pub(super) fn shape(
    state: &AppState,
    tables: &HashMap<u64, TableDoc>,
    (main_id, list, row): (u64, &[Step], usize),
    table_ids: &[u64],
) -> CommandResult<Shape> {
    let main = (tables.get(&main_id))
        .ok_or_else(|| CommandError::not_found(format!("table {main_id} is not open")))?;
    let asked = asked(main, list, row)?;
    let archive = state.archive(main.archive_id)?;
    let closed = table_ids.is_empty()
        || (table_ids.iter()).any(|id| *id == main_id || !tables.contains_key(id));
    let mut lists = Vec::new();
    let mut absent = Vec::new();
    for path in asked.lists {
        if asked.kind == Kind::Armour && entry_now(state, &archive, &path).is_none() {
            absent.push(path);
            continue;
        }
        let open = table_ids.iter().find_map(|id| {
            let of = tables.get(id).filter(|_| *id != main_id)?;
            let is_list = (of.session.rules).is_some_and(|r| r.schema_id == asked.kind.schema_id())
                && looks::in_client(&of.title).eq_ignore_ascii_case(&path);
            let own = client_table(state, of).filter(|(id, _)| *id == main.archive_id);
            own.filter(|_| is_list).map(|(_, entry)| (*id, of, entry))
        });
        let Some((table_id, of, entry)) = open else {
            return Err(refuse(match closed {
                true => format!("{path} was closed meanwhile: look at the copy again"),
                false => {
                    format!("The table opened for the copy's look is not {path} of this client")
                }
            }));
        };
        if let Some(why) = &of.older {
            return Err(refuse(format!("{path}: {why}")));
        }
        let (source, counts, names) = listed(asked.kind, &path, &of.session.doc, asked.record)?;
        lists.push(ListShape {
            table_id,
            list: path,
            entry,
            source,
            counts,
            names,
            revision: of.session.revision(),
        });
    }
    Ok(Shape {
        archive_id: main.archive_id,
        kind: asked.kind,
        record: asked.record,
        lists,
        absent,
        bodies: asked.bodies,
        named: asked.named,
    })
}
