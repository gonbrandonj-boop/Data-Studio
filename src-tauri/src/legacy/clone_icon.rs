//! "Its own icon" of a cloned item: the copy's `icon` names an icon of the sheet that no item of the table uses, and
//! that icon gets a copy of the original's picture, to be replaced by a picture of its own afterwards (the icon
//! picker's "Replace picture"). The sheet with the one icon written is one Replace in the client's change list
//! ([`super::clone_own::stage`]), a part of the clone's one action (`commands/clone.rs`): the other icons keep their
//! bytes ([`region::write_region`]).
//!
//! Which icon is free is asked of the sheets as the client resolves them: an item names its sheet by its type, and the
//! game reads another one when the client has not got that one (`icons::item_icon`), so two types can draw from one
//! file under two names. An icon is used when any row of the item table draws that cell of that file.
//!
//! Undo puts the sheet back as it was in the change list. A sheet that was changed again since (another icon
//! replaced) is left as it is: the copy's icon then stays in it as a picture no item uses (`changes/step.rs`).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use studio_formats::tables::Step;
use studio_formats::tables::icons::{IconCell, atlas_path, item_icons};
use studio_formats::tables::session::FieldEdit;
use studio_formats::texture::region::{self, Rect};

use super::changes;
use super::clone_own::{HeldClient, OwnFile};
use super::icon_sheet::{Sheet, SheetCell, sheet_of};
use super::row_files::entry_now;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, TableDoc};

/// An icon of its own for an item's copy, as the page asks for it: the client's index as it saw it, and the icon
/// value the preview showed (another one by now refuses the copy).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnIcon {
    pub seen: String,
    #[serde(default)]
    pub expect: Option<u32>,
    /// Whether the preview said that icon holds no picture: one painted into it since refuses the copy too.
    #[serde(default)]
    pub blank: Option<bool>,
}

/// What the clone form is offered for a row: the original's icon, the icon the copy would get, the sheet it is in as
/// the client shows it, whether it holds no picture now, and how many icons no item uses.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconOffer {
    pub archive_id: u64,
    pub current: u32,
    pub from: IconCell,
    pub value: u32,
    pub cell: IconCell,
    pub sheet: String,
    pub blank: bool,
    pub free: usize,
}

/// What an icon of its own does, in words: `value` is what the copy's `icon` becomes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconPlan {
    pub value: u32,
    /// Whether that icon holds no picture now.
    pub blank: bool,
    pub sheet: String,
    pub lines: Vec<String>,
}

/// A copy's own icon, looked at and ready to be made while the client's change list is held.
pub(crate) struct Ready {
    pub plan: IconPlan,
    taken: Taken,
    /// The sheet with the icon written; none: a preview, which writes nothing.
    file: Option<OwnFile>,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What the table says of the row's icon: its value and cell, and the values whose cell no row draws, each with the
/// file of the client it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    current: u32,
    from: (IconCell, usize),
    free: Vec<(u32, IconCell, usize)>,
}

/// The icon the copy takes: what was current and where, and the free value chosen with its file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Taken {
    current: u32,
    from: (IconCell, usize),
    value: u32,
    cell: IconCell,
    entry: usize,
}

/// The files of the client a cell may be drawn from, each if the client has it: its sheet first, then the one the
/// game reads in its place.
fn files_of(state: &AppState, archive: &OpenArchive, cell: &IconCell) -> Vec<usize> {
    let names = std::iter::once(cell.file.as_str()).chain(cell.fallback.as_deref());
    names
        .map(atlas_path)
        .filter_map(|path| entry_now(state, archive, &path))
        .collect()
}

fn asked(
    state: &AppState,
    archive: &OpenArchive,
    doc: &TableDoc,
    (list, row): (&[Step], usize),
) -> CommandResult<Asked> {
    let choices = (doc.session.icon_choices(list, row, None)).map_err(|e| refuse(e.to_string()))?;
    if choices.page.is_some() {
        return Err(refuse("Only an item's copy gets an icon of its own here"));
    }
    let Some(own) = choices.choices.iter().find(|c| c.value == choices.current) else {
        return Err(refuse(
            "The game draws no icon for this item, so there is none to copy",
        ));
    };
    // Every value draws the one picture: the Icon value is not what picks it.
    if choices.choices.iter().all(|c| c.cell == own.cell) {
        return Err(refuse(
            "The game picks this item's icon by its type and number, not by its Icon value: it cannot get one of \
             its own",
        ));
    }
    let Some(&from) = files_of(state, archive, &own.cell).first() else {
        return Err(CommandError::not_found(format!(
            "{} is not in this client, so the original has no picture to copy",
            atlas_path(&own.cell.file)
        )));
    };
    // Every cell a row draws, by the file it is in: two sheets' names can be one file.
    let mut files: HashMap<(String, Option<String>), Vec<usize>> = HashMap::new();
    let mut entries_of = |cell: &IconCell| {
        (files.entry((cell.file.clone(), cell.fallback.clone())))
            .or_insert_with(|| files_of(state, archive, cell))
            .clone()
    };
    let mut used: HashSet<(usize, u32, u32)> = HashSet::new();
    let cells = item_icons(&doc.session.doc).map_err(|e| refuse(e.to_string()))?;
    for cell in cells.iter().flatten() {
        // Booked in its sheet and in the one read in its place: which of the two the game draws (the sheet, unless
        // it cannot be read) is not asked for every row here, so neither gives the cell away.
        for entry in entries_of(cell) {
            used.insert((entry, cell.column, cell.row));
        }
    }
    let mut free = Vec::new();
    // Icon 0 wraps onto another row's cell: it is no icon to give away.
    for choice in (choices.choices.iter()).filter(|c| c.value != 0 && c.value != choices.current) {
        let Some(&entry) = entries_of(&choice.cell).first() else {
            continue;
        };
        if !used.contains(&(entry, choice.cell.column, choice.cell.row)) {
            free.push((choice.value, choice.cell.clone(), entry));
        }
    }
    Ok(Asked {
        current: choices.current,
        from: (own.cell.clone(), from),
        free,
    })
}

/// A sheet as the change list has it now, with its pixels.
struct Pixels {
    sheet: Sheet,
    rgba: Vec<u8>,
}

fn pixels(state: &AppState, id: u64, cell: &IconCell, entry: usize) -> CommandResult<Pixels> {
    let of = SheetCell {
        file: cell.file.clone(),
        fallback: cell.fallback.clone(),
        columns: cell.columns,
        column: cell.column,
        row: cell.row,
    };
    let sheet = sheet_of(state, id, &of)?;
    if sheet.entry != entry {
        return Err(refuse(format!(
            "{} cannot be read as a picture, so the game draws these icons from another file",
            atlas_path(&cell.file)
        )));
    }
    let (_, _, rgba) =
        region::read_level0(&sheet.bytes).map_err(|e| refuse(format!("{}: {e}", sheet.name)))?;
    Ok(Pixels { sheet, rgba })
}

fn rect(cell: &IconCell, sheet: &Sheet) -> Option<Rect> {
    Rect::icon(sheet.size, cell.columns, (cell.column, cell.row)).ok()
}

/// Whether the pixels hold no picture: all clear, or all one colour.
fn blank(rgba: &[u8]) -> bool {
    let (pixels, _) = rgba.as_chunks::<4>();
    pixels.iter().all(|p| p[3] == 0) || pixels.windows(2).all(|w| w[0] == w[1])
}

/// What was looked at for a copy's icon: the choice, the sheet it is in with its pixels, the original's picture and
/// its size, whether the chosen icon holds no picture, and how many icons are free.
struct Looked {
    taken: Taken,
    target: Pixels,
    at: Rect,
    picture: (Vec<u8>, (u32, u32)),
    blank: bool,
    free: usize,
}

/// The icon the copy takes of what the table `asked` for: the first free one that holds no picture, else the first
/// free one. The sheets are read here, with no table locked.
fn look(state: &AppState, id: u64, asked: Asked) -> CommandResult<Looked> {
    let source = pixels(state, id, &asked.from.0, asked.from.1)?;
    let Some(from) = rect(&asked.from.0, &source.sheet) else {
        return Err(refuse(format!(
            "The original's icon {} lies past the end of {}, so there is no picture to copy",
            asked.current, source.sheet.name
        )));
    };
    let picture = region::crop(&source.rgba, source.sheet.size.0, from)
        .map_err(|e| refuse(format!("{}: {e}", source.sheet.name)))?;
    // The sheets the free icons are in, each read once; one that cannot be read offers none.
    let mut sheets: HashMap<usize, Option<Pixels>> = HashMap::new();
    let mut found: Vec<(usize, Rect, bool)> = Vec::new();
    for (i, (_, cell, entry)) in asked.free.iter().enumerate() {
        let sheet = (sheets.entry(*entry)).or_insert_with(|| pixels(state, id, cell, *entry).ok());
        let Some(sheet) = sheet else { continue };
        let Some(at) = rect(cell, &sheet.sheet) else {
            continue;
        };
        let now =
            region::crop(&sheet.rgba, sheet.sheet.size.0, at).map_err(|e| refuse(e.to_string()))?;
        found.push((i, at, blank(&now)));
    }
    let chosen = (found.iter().find(|f| f.2)).or(found.first()).copied();
    let Some((i, at, blank)) = chosen else {
        return Err(refuse(format!(
            "Every icon of {} is used by an item, so there is none left for one of its own",
            source.sheet.name
        )));
    };
    let (value, cell, entry) = asked.free[i].clone();
    let target = (sheets.remove(&entry).flatten())
        .ok_or_else(|| CommandError::new("internal", "the icon's sheet was not read"))?;
    Ok(Looked {
        taken: Taken {
            current: asked.current,
            from: asked.from,
            value,
            cell,
            entry,
        },
        target,
        at,
        picture: (picture, (from.width, from.height)),
        blank,
        free: found.len(),
    })
}

/// What the form offers for row `row` of `list` of the open table `table_id`; refused where the row can get no icon
/// of its own.
pub(crate) fn offer(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    row: usize,
) -> CommandResult<IconOffer> {
    let (archive_id, asked) = with_doc(state, table_id, |doc| {
        let archive = state.archive(doc.archive_id)?;
        Ok((doc.archive_id, asked(state, &archive, doc, (list, row))?))
    })?;
    let looked = look(state, archive_id, asked)?;
    Ok(IconOffer {
        archive_id,
        current: looked.taken.current,
        from: looked.taken.from.0,
        value: looked.taken.value,
        cell: looked.taken.cell,
        sheet: looked.target.sheet.name,
        blank: looked.blank,
        free: looked.free,
    })
}

/// Refuses an icon typed for a copy that gets one of its own.
pub(crate) fn refuse_typed_icon(edits: &[FieldEdit]) -> CommandResult<()> {
    let icon = |e: &FieldEdit| matches!(&e.path[..], [Step::Field(f)] if f == "icon");
    match edits.iter().any(icon) {
        true => Err(refuse(
            "The copy's icon is the one it gets of its own: take Icon out of the values typed for it, or untick its \
             own icon",
        )),
        false => Ok(()),
    }
}

/// Looks at the icon the copy of row `row` of `list` of table `main_id` gets, the client's change list `held`;
/// `write`: the sheet is written with it too, for the copy itself.
pub(crate) fn ready(
    state: &AppState,
    held: &HeldClient,
    (main_id, list, row): (u64, &[Step], usize),
    own: &OwnIcon,
    write: bool,
) -> CommandResult<Ready> {
    let asked = with_doc(state, main_id, |doc| {
        asked(state, &held.archive, doc, (list, row))
    })?;
    let Looked {
        taken,
        target,
        at,
        picture,
        blank,
        ..
    } = look(state, held.id, asked)?;
    if own.expect.is_some_and(|e| e != taken.value) || own.blank.is_some_and(|b| b != blank) {
        return Err(refuse(
            "The icons of the table changed meanwhile: look at the copy again",
        ));
    }
    let name = &target.sheet.name;
    let mut lines = vec![format!(
        "The copy's Icon becomes {}: icon {} of row {} in {name}, which no item uses{}.",
        taken.value,
        taken.cell.column + 1,
        taken.cell.row + 1,
        if blank {
            " and which holds no picture"
        } else {
            ""
        }
    )];
    if !blank {
        lines.push(
            "That icon holds a picture now, which no item draws: the original's picture is written over it."
                .to_owned(),
        );
    }
    lines.push(format!(
        "It gets a copy of the original's icon {}; {name} is changed in the client's change list, its other icons \
         as they are.",
        taken.current
    ));
    let mut file = None;
    if write {
        let (rgba, size) = picture;
        let fitted = region::fit(rgba, size, (at.width, at.height))
            .and_then(|rgba| region::write_region(&target.sheet.bytes, at, &rgba))
            .map_err(|e| refuse(format!("{name}: {e}")))?;
        lines.extend(fitted.notes);
        file = Some(OwnFile {
            path: name.clone(),
            index_path: Vec::new(),
            entry: Some(taken.entry),
            bytes: fitted.bytes,
            earlier: changes::copy_of(&held.work, &held.before, taken.entry)?,
            tied: false,
        });
    }
    Ok(Ready {
        plan: IconPlan {
            value: taken.value,
            blank,
            sheet: name.clone(),
            lines,
        },
        taken,
        file,
    })
}

impl Ready {
    /// The value of the copy's row that names its icon.
    pub(crate) fn icon(&self) -> FieldEdit {
        FieldEdit {
            path: vec![Step::Field("icon".to_owned())],
            text: self.plan.value.to_string(),
        }
    }

    /// Refuses when the item table, now locked for the copy, no longer leaves the icon free or draws the original
    /// from another one.
    pub(crate) fn still(
        &self,
        state: &AppState,
        held: &HeldClient,
        tables: &HashMap<u64, TableDoc>,
        (main_id, list, row): (u64, &[Step], usize),
    ) -> CommandResult<()> {
        let doc = (tables.get(&main_id))
            .ok_or_else(|| CommandError::not_found(format!("table {main_id} is not open")))?;
        let now = asked(state, &held.archive, doc, (list, row))?;
        let t = &self.taken;
        let free = |f: &(u32, IconCell, usize)| (f.0, &f.1, f.2) == (t.value, &t.cell, t.entry);
        match (now.current, &now.from) == (t.current, &t.from) && now.free.iter().any(free) {
            true => Ok(()),
            false => Err(refuse(
                "The icons of the table changed meanwhile: look at the copy again. Nothing was changed",
            )),
        }
    }

    /// The sheet with the icon written, for the client's change list ([`super::clone_own::stage`]).
    pub(crate) fn files(&self) -> Vec<OwnFile> {
        self.file.iter().cloned().collect()
    }
}

#[cfg(test)]
#[path = "clone_icon_tests.rs"]
mod tests;
