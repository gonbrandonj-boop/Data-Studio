//! A cloned costume's own files. The game draws a costume (item types 150 and 151) from a record of the costume table
//! (`looks::COSTUMES`, Episode 8's `looks::EP8_COSTUMES`) whose index is the item's `model` and which names six rows,
//! one per part ([`PARTS`]), in the part's list of each body that wears it (`looks::costume_rows`, `body_rows`). The
//! copy gets a record of its own under a number no record has, and for every part the original covers (a row other
//! than 0, which is the bare body) one new row number, past the longest of that part's lists of every body, in the
//! list of each body that wears it: a copy of the original's row that names the new files.
//!
//! One faction's costume is drawn from about forty lists, so none is opened as a table: the costume table and each
//! list are written with their new rows into the client's change list, each in place of the client's file, beside
//! the new files, as a part of the clone's one action ([`super::super::clone_own`]). A list or the costume table that
//! is open in a tab is refused: its tab would hold other rows than its file.

use std::sync::Arc;

use studio_formats::legacy::looks::{COSTUMES, EP8_COSTUMES};
use studio_formats::tables::looks::{Body, PARTS, costume_rows_of};
use studio_formats::tables::models::{bytes, int, tables};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Step, TableDocument};

use super::files::{Client, Gathered, file_of};
use super::lists::{Asked, Kind, ListShape, Shape, body_list, has, listed, longest, read_table};
use super::{
    CostumeWords, MOST_MODEL, Ready, Skin, SkinOffer, SkinPlan, free_ending, list_parts, refuse,
    value,
};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes;
use crate::legacy::changes_table::edited;
use crate::legacy::clone_own::{HeldClient, OwnFile};
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive};

/// The highest row a costume's record can name: a part is a 16-bit number (`plain_tables.rs`, `SLOTS`).
const MOST_ROW: usize = u16::MAX as usize;

fn bad(e: studio_formats::error::FormatError) -> CommandError {
    CommandError::new("invalid_data", e.to_string())
}

/// The costume table the client reads, and its entry: Episode 8's own where the client has it (`looks.rs`,
/// `costume`).
fn table_of(state: &AppState, archive: &OpenArchive) -> CommandResult<(&'static str, usize)> {
    [EP8_COSTUMES, COSTUMES]
        .into_iter()
        .find_map(|path| entry_now(state, archive, path).map(|entry| (path, entry)))
        .ok_or_else(|| {
            refuse(format!(
                "{COSTUMES} is not in this client, so the game draws no costume and there is none to copy"
            ))
        })
}

/// The original's record: the six rows it names, the rows every record names, and the numbers an item's Model can
/// name that no record has and no costume item of the table names (`named`). 0 is left alone: the game's own table
/// starts at 1.
struct Record {
    rows: [usize; 6],
    all: Vec<Vec<usize>>,
    free: Vec<usize>,
}

impl Record {
    /// The first row number from `from` on that no record names for part `part`: a record may name a row past its
    /// lists, and would draw the copy's part once a list had that row.
    fn free_row(&self, part: usize, from: usize) -> Option<usize> {
        let named = |n: &usize| self.all.iter().any(|rows| rows.get(part) == Some(n));
        (from..=MOST_ROW).find(|n| !named(n))
    }
}

fn record(doc: &TableDocument, table: &str, model: u32, named: &[usize]) -> CommandResult<Record> {
    let records = tables(&doc.schema, &doc.root, "records").map_err(bad)?;
    let mut used = Vec::with_capacity(records.len());
    let mut all = Vec::with_capacity(records.len());
    for record in records {
        used.push(int(&doc.schema, record, "index").map_err(bad)?);
        let parts = bytes(&doc.schema, record, "parts").map_err(bad)?;
        let rows = parts.as_chunks::<2>().0.iter();
        all.push(rows.map(|p| usize::from(u16::from_le_bytes(*p))).collect());
    }
    let none = || {
        refuse(format!(
            "{table} has no record {model}, so the game draws no body for this costume and there is no file to copy"
        ))
    };
    // The record the game takes: the last with the model in Episode 8's table, the first in the older file.
    let last = table == EP8_COSTUMES;
    let rows = costume_rows_of(&doc.schema, &doc.root, model as usize, last)
        .map_err(bad)?
        .ok_or_else(none)?;
    let free = (1..=MOST_MODEL)
        .filter(|n| !used.contains(&(*n as i64)) && !named.contains(n))
        .collect();
    Ok(Record { rows, all, free })
}

fn none_left(table: &str) -> CommandError {
    refuse(format!(
        "Every number an item's Model can name (1 to {MOST_MODEL}) has a record in {table} or is named by a costume \
         item already: there is none left for a costume of its own"
    ))
}

/// Refuses a file of the client that is open in a tab: it is about to be written in the change list.
fn refuse_open(state: &AppState, id: u64, entry: usize, path: &str) -> CommandResult<()> {
    match state.open_documents(id, Some(entry)).is_empty() {
        true => Ok(()),
        false => Err(refuse(format!(
            "{path} is open in the studio: save and close it, then make the copy. A costume's own rows are written \
             into the client's change list, not into an open table"
        ))),
    }
}

/// The lists of `part` of the bodies that wear the costume, each once, as the client has them now: the row the
/// original names in each. `absent` counts the bodies' lists the client does not have.
struct PartLists {
    lists: Vec<ListShape>,
    absent: usize,
}

fn part_lists(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    (bodies, part, row): (&[Body], &str, usize),
    closed: bool,
) -> CommandResult<PartLists> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = PartLists {
        lists: Vec::new(),
        absent: 0,
    };
    for body in bodies {
        let path = body_list(*body, part)?;
        if seen.contains(&path) {
            continue;
        }
        seen.push(path.clone());
        let found = match entry_now(state, archive, &path) {
            Some(entry) => read_table(state, archive, id, &path)?.map(|doc| (entry, doc)),
            None => None,
        };
        let Some((entry, doc)) = found else {
            // A list that waits in the change list as a new file is one the game will read, and no row can be
            // added to it here before the client has it.
            if super::waits(state, id, &path) {
                return Err(refuse(format!(
                    "{path} is a new file that waits in the client's change list: save the client first, so that the \
                     copy's row can go into it"
                )));
            }
            out.absent += 1;
            continue;
        };
        if closed {
            refuse_open(state, id, entry, &path)?;
        }
        let row = u32::try_from(row).map_err(|_| refuse("A costume's row is too high a number"))?;
        let (source, counts, names) = listed(Kind::Armour, &path, &doc, row)?;
        out.lists.push(ListShape {
            table_id: 0,
            list: path,
            entry,
            source,
            counts,
            names,
            revision: 0,
        });
    }
    Ok(out)
}

/// What the form offers for a costume: how many files it is drawn from, and an ending no copy of them has yet.
pub(super) fn offer(
    state: &AppState,
    archive_id: u64,
    archive: &Arc<OpenArchive>,
    asked: &Asked,
) -> CommandResult<SkinOffer> {
    let (table, _) = table_of(state, archive)?;
    let doc = read_table(state, archive, archive_id, table)?
        .ok_or_else(|| CommandError::not_found(format!("{table} is not in this client")))?;
    let found = record(&doc, table, asked.record, &asked.named)?;
    if found.free.is_empty() {
        return Err(none_left(table));
    }
    let mut files: [Vec<String>; 2] = Default::default();
    let mut taken: [Vec<String>; 2] = Default::default();
    let (mut drawn, mut empty, mut absent) = (0, 0, 0);
    for (part, row) in PARTS.iter().zip(found.rows).filter(|(_, row)| *row != 0) {
        let of = part_lists(
            state,
            archive,
            archive_id,
            (&asked.bodies, part, row),
            false,
        )?;
        absent += of.absent;
        for l in of.lists {
            match l.source {
                Some((mesh, texture)) => {
                    drawn += 1;
                    for (all, file) in files.iter_mut().zip([Some(mesh), texture]) {
                        if let Some(file) = file.filter(|f| !has(all, f)) {
                            all.push(file);
                        }
                    }
                }
                None => empty += 1,
            }
            for (all, names) in taken.iter_mut().zip(l.names) {
                all.extend(names);
            }
        }
    }
    let [meshes, textures] = files;
    let Some(mesh) = meshes.first() else {
        return Err(refuse(format!(
            "Costume {} draws nothing on the bodies that wear this item, so there is no file to copy",
            asked.record
        )));
    };
    let ending = free_ending(state, archive, archive_id, [&meshes, &textures], &taken);
    Ok(SkinOffer {
        archive_id,
        lists: Vec::new(),
        record: asked.record,
        naming: "ending",
        mesh: file_of(mesh).to_owned(),
        texture: textures.first().map(|t| file_of(t).to_owned()),
        meshes: meshes.len(),
        textures: textures.len(),
        mesh_new: ending.clone(),
        texture_new: textures.first().map(|_| ending),
        notes: not_drawn(empty, absent).into_iter().collect(),
        costume: Some(CostumeWords {
            table: table.to_owned(),
            lists: drawn,
            left: found.free.len(),
        }),
    })
}

/// What is said of the lists where a body draws nothing of a part, and of those the client does not have.
fn not_drawn(empty: usize, absent: usize) -> Option<String> {
    let lists = |n: usize| {
        if n == 1 {
            "1 list".to_owned()
        } else {
            format!("{n} lists")
        }
    };
    match (empty, absent) {
        (0, 0) => None,
        (e, 0) => Some(format!(
            "In {} the original's row draws nothing: those bodies draw nothing of that part of the copy either.",
            lists(e)
        )),
        (0, a) => Some(format!(
            "{} of bodies that wear it {} not in this client: those bodies draw nothing of that part.",
            lists(a),
            if a == 1 { "is" } else { "are" }
        )),
        (e, a) => Some(format!(
            "In {} the original's row draws nothing, and {} of bodies that wear it {} not in this client: those \
             bodies draw nothing of that part of the copy either.",
            lists(e),
            lists(a),
            if a == 1 { "is" } else { "are" }
        )),
    }
}

/// A file of the client with its new rows, for the change list: in place of the one it has for it now, which Undo
/// puts back.
fn written(held: &HeldClient, path: &str, entry: usize, bytes: Vec<u8>) -> CommandResult<OwnFile> {
    Ok(OwnFile {
        path: path.to_owned(),
        index_path: Vec::new(),
        entry: Some(entry),
        bytes,
        earlier: changes::copy_of(&held.work, &held.before, entry)?,
        // The record names the lists' rows: one without the other draws another costume's part, or nothing.
        tied: true,
    })
}

/// Looks at the costume's own files as `skin` asks for them; `read`: the files' bytes are read and the lists written
/// too, for the copy itself. The costume table is written either way, so that what it refuses is said in the form.
pub(super) fn ready(
    state: &AppState,
    held: &HeldClient,
    skin: &Skin,
    read: bool,
    asked: &Asked,
) -> CommandResult<Ready> {
    let (archive, id) = (&held.archive, held.id);
    let (table, table_entry) = table_of(state, archive)?;
    refuse_open(state, id, table_entry, table)?;
    let doc = read_table(state, archive, id, table)?
        .ok_or_else(|| CommandError::not_found(format!("{table} is not in this client")))?;
    let found = record(&doc, table, asked.record, &asked.named)?;
    let Some(&new) = found.free.first() else {
        return Err(none_left(table));
    };
    if skin.expect.is_some_and(|e| e != new) {
        return Err(refuse(format!(
            "{table} changed meanwhile: look at the copy again"
        )));
    }
    let client = Client {
        state,
        archive,
        id,
        before: &held.before,
    };
    let mut made = Gathered::default();
    let mut rows = found.rows;
    let mut replaced = Vec::new();
    let mut lines = Vec::new();
    let (mut got, mut empty, mut absent, mut filled) = (0, 0, 0, 0);
    for (p, part) in PARTS.iter().enumerate() {
        let row = found.rows[p];
        // Row 0 is the bare body (`looks::body_rows`): a part the costume does not cover stays so.
        if row == 0 {
            continue;
        }
        let of = part_lists(state, archive, id, (&asked.bodies, part, row), true)?;
        absent += of.absent;
        // One number for the part on every body: past the longest list, the bodies that do not wear it too, and one
        // no record names yet.
        let most = longest(state, archive, id, part)?;
        let past = (of.lists.iter().map(|l| l.counts[2])).fold(most, usize::max);
        let entry = found.free_row(p, past).ok_or_else(|| {
            refuse(format!(
                "The lists of the part {part} have {past} rows already, and a costume's record counts to {MOST_ROW}"
            ))
        })?;
        let shape = Shape {
            archive_id: id,
            kind: Kind::Armour,
            record: u32::try_from(row)
                .map_err(|_| refuse("A costume's row is too high a number"))?,
            lists: of.lists,
            absent: Vec::new(),
            bodies: Vec::new(),
            named: Vec::new(),
        };
        let mut wearing = 0;
        for l in &shape.lists {
            let parts = list_parts(&shape, l, entry, skin, (&client, read), &mut made)?;
            if parts.is_empty() {
                empty += 1;
                continue;
            }
            wearing += 1;
            filled += usize::from(l.counts[2] < entry);
            if read {
                let bytes = edited(state, id, archive, l.entry, |s| {
                    s.edit_rows(&parts).map(drop)
                })?;
                replaced.push(written(held, &l.list, l.entry, bytes)?);
            }
        }
        if wearing > 0 {
            rows[p] = entry;
            got += wearing;
            lines.push(format!(
                "{part}: row {entry} in {wearing} list{}, a copy of row {row} that names the new files.",
                if wearing == 1 { "" } else { "s" }
            ));
        }
    }
    let Gathered {
        files,
        lines: copied,
        kinds,
    } = made;
    if got == 0 {
        return Err(refuse(format!(
            "Costume {} draws nothing on the bodies that wear this item, so there is no file to copy",
            asked.record
        )));
    }
    // What was asked for and no list has: nothing is made for half of what the form shows.
    let wanted = [("model", &skin.mesh), ("texture", &skin.texture)];
    let none = |(kind, typed): &(&str, &Option<String>)| typed.is_some() && !kinds.contains(kind);
    if let Some((kind, _)) = wanted.iter().find(|a| none(a)) {
        return Err(refuse(format!(
            "No list names a {kind} file for costume {}, so there is none to copy",
            asked.record
        )));
    }
    // The copy's record: its own number, the new rows, and the original's where a part stays as it is.
    let mut edits = vec![value("index", new.to_string())];
    edits.extend(rows.iter().enumerate().map(|(p, row)| FieldEdit {
        path: vec![Step::Field("parts".to_owned()), Step::Index(p)],
        text: row.to_string(),
    }));
    let records = [Step::Field("records".to_owned())];
    let bytes = edited(state, id, archive, table_entry, |s| {
        s.insert_set(&records, &edits).map(drop)
    })?;
    if read {
        replaced.push(written(held, table, table_entry, bytes)?);
    }
    lines.insert(
        0,
        format!(
            "{} gets costume {new}, a copy of costume {} that names the new rows.",
            file_of(table),
            asked.record
        ),
    );
    let example = (copied.iter().find(|l| l.contains(" is copied as ")))
        .map(|l| format!(" For example: {l}"))
        .unwrap_or_default();
    lines.push(format!(
        "{} file{} copied under {} own name{} with the ending, as new files in the client's change list.{example}",
        files.len(),
        if files.len() == 1 { " is" } else { "s are" },
        if files.len() == 1 { "its" } else { "their" },
        if files.len() == 1 { "" } else { "s" },
    ));
    if filled > 0 {
        lines.push(format!(
            "{filled} list{} filled with empty rows first, so that a part's row is the same number on every body.",
            if filled == 1 { " is" } else { "s are" }
        ));
    }
    lines.extend(not_drawn(empty, absent));
    lines.push(format!(
        "{} and the {got} list{} are changed in the client's change list: none is opened as a table, and one Undo \
         takes all of it back.",
        file_of(table),
        if got == 1 { "" } else { "s" }
    ));
    let left = found.free.len() - 1;
    lines.push(format!(
        "After this copy {left} costume number{} left: an item's Model counts to {MOST_MODEL}.",
        if left == 1 { " is" } else { "s are" }
    ));
    Ok(Ready {
        plan: SkinPlan {
            lists: Vec::new(),
            entry: new,
            files: files.len(),
            lines,
            costume: Some(CostumeWords {
                table: table.to_owned(),
                lists: got,
                left,
            }),
        },
        // As [`super::lists::shape`] reads a costume's row: it has no list open as a table.
        shape: Shape {
            archive_id: id,
            kind: Kind::Costume,
            record: asked.record,
            lists: Vec::new(),
            absent: Vec::new(),
            bodies: asked.bodies.clone(),
            named: asked.named.clone(),
        },
        tables: Vec::new(),
        lists: Vec::new(),
        files,
        replaced,
    })
}
