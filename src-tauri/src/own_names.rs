//! The user's own names of the item types and own categories of items: one `own-names.json` beside `grade-names.json`
//! ([`crate::grade_names`], whose rules these are): in the project folder, or for an old client in its work folder. No
//! game file, server file or database has them. A file of a newer studio or one that does not parse is never written
//! over, and unknown fields stay. What is exported and taken in elsewhere has the same shape ([`transfer`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use studio_formats::tables::icons::is_atlas_file;

use crate::error::{CommandError, CommandResult};
use crate::grade_names::{cut, dir_of, is_color};
use crate::state::AppState;
use crate::versioned_file;

mod transfer;
pub use transfer::*;

pub const FILE: &str = "own-names.json";
const VERSION: u32 = 1;
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_NAME: usize = 60;
const MAX_NOTE: usize = 200;
const MAX_ID: usize = 64;
const MAX_CATEGORIES: usize = 100;
/// The single items of a category are numbers in a filter and in every saved view on it.
const MAX_ITEMS: usize = 2000;
const NO_NAME: &str = "(no name)";

static WRITE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TypeName {
    pub name: String,
    pub note: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A cell of an icon atlas, as the windows draw an item's icon (`IconCell`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    file: String,
    fallback: Option<String>,
    columns: u32,
    rows: u32,
    column: u32,
    row: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Category {
    pub id: String,
    pub name: String,
    /// `#rrggbb`, or empty.
    pub color: String,
    /// An [`Icon`]; the file keeps one this studio cannot draw.
    pub icon: Option<Value>,
    /// Whole item types, 1 to 255.
    pub types: BTreeSet<u64>,
    /// Single items by their keys, `type << 8 | id`.
    pub items: BTreeSet<u64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Names {
    version: u32,
    #[serde(default)]
    types: BTreeMap<u64, TypeName>,
    #[serde(default)]
    categories: Vec<Category>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            version: VERSION,
            types: BTreeMap::new(),
            categories: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnNames {
    pub types: BTreeMap<u64, TypeName>,
    pub categories: Vec<Category>,
    /// Why none is saved now.
    pub read_only: Option<String>,
}

/// One act of the user; what it does not say stays as the file has it, which another window may have written.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "act", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    /// The own name and note of a type; both empty is the built-in name again.
    Type {
        of: u64,
        name: Option<String>,
        note: Option<String>,
    },
    Add {
        id: String,
        name: String,
        #[serde(default)]
        types: BTreeSet<u64>,
        #[serde(default)]
        items: BTreeSet<u64>,
    },
    Category {
        id: String,
        name: Option<String>,
        color: Option<String>,
        /// A list of one, so that "no icon" (`[null]`) is not "as it was".
        icon: Option<[Option<Icon>; 1]>,
    },
    Members {
        id: String,
        #[serde(default)]
        add_types: BTreeSet<u64>,
        #[serde(default)]
        remove_types: BTreeSet<u64>,
        #[serde(default)]
        add_items: BTreeSet<u64>,
        #[serde(default)]
        remove_items: BTreeSet<u64>,
    },
    /// To the place of the category `before`, or to the end.
    Move {
        id: String,
        before: Option<String>,
    },
    Remove {
        id: String,
    },
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

fn names(dir: CommandResult<PathBuf>) -> OwnNames {
    let none = |why: String| OwnNames {
        types: BTreeMap::new(),
        categories: Vec::new(),
        read_only: Some(why),
    };
    let dir = match dir {
        Ok(dir) => dir,
        Err(e) if e.code == "no_project" => {
            return none("Open a project to name types and make categories".into());
        }
        Err(e) => return none(e.message),
    };
    match versioned_file::load::<Names>(&dir, FILE, MAX_FILE) {
        Ok(file) => {
            let read_only = (file.version > VERSION).then(|| {
                format!("{FILE} is from a newer studio: the names are shown, and not saved until the studio is updated")
            });
            let seen = shown(file);
            OwnNames {
                types: seen.types,
                categories: seen.categories,
                read_only,
            }
        }
        Err(e) => none(format!(
            "{}; names and categories are not saved until it is fixed or removed",
            e.message
        )),
    }
}

fn is_type(n: u64) -> bool {
    (1..=255).contains(&n)
}

/// `type << 8 | id` of an item type.
fn is_item(key: u64) -> bool {
    is_type(key >> 8)
}

/// `file` as the windows can show it, whatever someone wrote in it; the file keeps what it has.
fn shown(file: Names) -> Names {
    let mut ids = BTreeSet::new();
    let types = file.types.into_iter().filter(|(t, _)| is_type(*t));
    let types = types.map(|(t, of)| {
        let named = TypeName {
            name: cut(of.name, MAX_NAME, false).trim().to_owned(),
            note: cut(of.note, MAX_NOTE, false),
            extra: of.extra,
        };
        (t, named)
    });
    let categories = file.categories.into_iter().filter(|c| is_id(&c.id));
    let categories = categories
        .filter(|c| ids.insert(c.id.clone()))
        .map(|c| Category {
            id: c.id,
            name: Some(cut(c.name, MAX_NAME, false).trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| NO_NAME.into()),
            color: Some(c.color).filter(|c| is_color(c)).unwrap_or_default(),
            icon: c
                .icon
                .filter(|i| Icon::deserialize(i).is_ok_and(|i| is_icon(&i))),
            types: c.types.into_iter().filter(|&t| is_type(t)).collect(),
            items: (c.items.into_iter().filter(|&i| is_item(i)))
                .take(MAX_ITEMS)
                .collect(),
            extra: c.extra,
        });
    Names {
        version: file.version,
        types: types.collect(),
        categories: categories.take(MAX_CATEGORIES).collect(),
        extra: file.extra,
    }
}

fn is_id(id: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    (1..=MAX_ID).contains(&id.len()) && id.bytes().all(plain)
}

/// An icon whose atlas is a plain file name and whose cell is in it.
fn is_icon(icon: &Icon) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b' ');
    let file = |f: &String| f.len() <= MAX_ID && is_atlas_file(f) && f.bytes().all(plain);
    file(&icon.file)
        && icon.fallback.as_ref().is_none_or(file)
        && icon.column < icon.columns
        && icon.row < icon.rows
        && icon.columns <= 256
        && icon.rows <= 256
}

/// `text` as one line of at most `most` letters.
fn line(text: &str, most: usize, what: &str) -> CommandResult<String> {
    let text = text.trim();
    if text.chars().count() > most {
        return Err(invalid(format!("{what} can have {most} letters")));
    }
    if text.chars().any(char::is_control) {
        return Err(invalid(format!("{what} is one line of text")));
    }
    Ok(text.to_owned())
}

/// A category's name, which no other category than `id` has.
fn category_name(file: &Names, id: &str, name: &str) -> CommandResult<String> {
    let name = line(name, MAX_NAME, "a category's name")?;
    if name.is_empty() {
        return Err(invalid("Give the category a name"));
    }
    let mut others = file.categories.iter().filter(|c| c.id != id);
    if others.any(|c| same_name(&c.name, &name)) {
        return Err(invalid(format!("There is a category {name} already")));
    }
    Ok(name)
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn at<'a>(file: &'a mut Names, id: &str) -> CommandResult<&'a mut Category> {
    let found = file.categories.iter_mut().find(|c| c.id == id);
    found.ok_or_else(|| {
        CommandError::not_found("That category is gone: it was deleted in another window")
    })
}

fn members(types: &BTreeSet<u64>, items: &BTreeSet<u64>) -> CommandResult<()> {
    if let Some(t) = types.iter().find(|&&t| !is_type(t)) {
        return Err(invalid(format!("an item type is 1 to 255, not {t}")));
    }
    if let Some(i) = items.iter().find(|&&i| !is_item(i)) {
        return Err(invalid(format!("{i} is no item's key")));
    }
    Ok(())
}

fn not_too_many(category: &Category) -> CommandResult<()> {
    if category.items.len() > MAX_ITEMS {
        return Err(invalid(format!(
            "A category holds {MAX_ITEMS} single items at most: put whole types in it instead"
        )));
    }
    Ok(())
}

fn apply(file: &mut Names, change: Change) -> CommandResult<()> {
    match change {
        Change::Type { of, name, note } => {
            members(&BTreeSet::from([of]), &BTreeSet::new())?;
            let was = file.types.remove(&of).unwrap_or_default();
            let text = |new: Option<String>, was: String, most, what| {
                new.map_or(Ok(was), |t| line(&t, most, what))
            };
            let now = TypeName {
                name: text(name, was.name, MAX_NAME, "a type's name")?,
                note: text(note, was.note, MAX_NOTE, "a type's note")?,
                extra: was.extra,
            };
            if now != TypeName::default() {
                file.types.insert(of, now);
            }
        }
        Change::Add {
            id,
            name,
            types,
            items,
        } => {
            if !is_id(&id) || file.categories.iter().any(|c| c.id == id) {
                return Err(invalid("that category cannot be made: try again"));
            }
            if file.categories.len() >= MAX_CATEGORIES {
                return Err(invalid(format!("{MAX_CATEGORIES} categories at most")));
            }
            members(&types, &items)?;
            let category = Category {
                name: category_name(file, &id, &name)?,
                id,
                types,
                items,
                ..Category::default()
            };
            not_too_many(&category)?;
            file.categories.push(category);
        }
        Change::Category {
            id,
            name,
            color,
            icon,
        } => {
            let name = name.map(|n| category_name(file, &id, &n)).transpose()?;
            let color = color.map(|c| c.to_ascii_lowercase());
            if color.iter().any(|c| !c.is_empty() && !is_color(c)) {
                return Err(invalid("a category's color is #rrggbb"));
            }
            if icon.iter().flatten().flatten().any(|i| !is_icon(i)) {
                return Err(invalid("that icon cannot be used"));
            }
            let category = at(file, &id)?;
            if let Some(name) = name {
                category.name = name;
            }
            if let Some(color) = color {
                category.color = color;
            }
            if let Some([icon]) = icon {
                category.icon = icon.map(serde_json::to_value).transpose()?;
            }
        }
        Change::Members {
            id,
            add_types,
            remove_types,
            add_items,
            remove_items,
        } => {
            members(&add_types, &add_items)?;
            let category = at(file, &id)?;
            category.types.retain(|t| !remove_types.contains(t));
            category.items.retain(|i| !remove_items.contains(i));
            category.types.extend(add_types);
            category.items.extend(add_items);
            not_too_many(category)?;
        }
        Change::Move { id, before } => {
            let moved = at(file, &id)?.clone();
            if before.as_ref() == Some(&id) {
                return Ok(());
            }
            file.categories.retain(|c| c.id != id);
            let to = before.and_then(|b| file.categories.iter().position(|c| c.id == b));
            let to = to.unwrap_or(file.categories.len());
            file.categories.insert(to, moved);
        }
        // Gone already is what was asked.
        Change::Remove { id } => file.categories.retain(|c| c.id != id),
    }
    Ok(())
}

fn update(dir: &Path, f: impl FnOnce(&mut Names) -> CommandResult<()>) -> CommandResult<()> {
    let version = |file: &Names| file.version;
    versioned_file::update(dir, FILE, MAX_FILE, &WRITE, version, VERSION, f).map(drop)
}

/// The own names for the tables of the archive, or the project's.
#[tauri::command]
pub fn own_names(state: tauri::State<'_, AppState>, archive_id: Option<u64>) -> OwnNames {
    names(dir_of(&state, archive_id))
}

#[tauri::command]
pub fn own_names_put(
    state: tauri::State<'_, AppState>,
    archive_id: Option<u64>,
    change: Change,
) -> CommandResult<OwnNames> {
    let dir = dir_of(&state, archive_id)?;
    update(&dir, |file| apply(file, change))?;
    Ok(names(Ok(dir)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
