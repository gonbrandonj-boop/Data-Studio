//! What a map's outline is given by the user: folders, the rows put in them, the user's own names for rows, and how
//! the list is grouped. A folder is also a layer of the editor's own: hidden or locked as a whole, and kept so. Kept
//! in `outline.json` beside the map's history. It changes neither half.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;

use crate::Result;

const FILE: &str = "outline.json";
/// The most folders on one map.
const MOST_FOLDERS: usize = 2_000;
/// The longest folder name, in characters.
const LONGEST_FOLDER: usize = 80;
/// The most rows kept on one map.
const MOST_THINGS: usize = 200_000;
/// The longest key of a list, in characters.
const LONGEST_LIST: usize = 64;
/// The longest of what a row held, in characters.
const LONGEST_NAME: usize = 260;
/// The longest label, in characters.
const LONGEST_LABEL: usize = 120;
/// The longest word for the grouping, in characters.
const LONGEST_GROUP: usize = 32;
/// The most groups kept closed.
const MOST_CLOSED: usize = 4_096;
/// The longest key of a closed group, in characters.
const LONGEST_CLOSED: usize = 96;
/// The largest outline file read, and so the largest written.
const MOST_BYTES: u64 = 64 << 20;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A map's outline as the user arranged it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Outline {
    pub folders: Vec<Folder>,
    /// Only the rows that are in a folder or have a label.
    pub things: Vec<Thing>,
    /// How the window groups the list: its own word for it.
    pub group: String,
    /// The groups shown closed, by the window's keys.
    pub closed: Vec<String>,
}

/// A folder the user made: a collection of rows, and a layer of the editor's own. `hidden`: its rows are not drawn
/// and not chosen in the picture; `locked`: they are not chosen there and not changed. Both are the editor's alone:
/// the rows are in the map's files as before, and are saved as before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Folder {
    pub id: u64,
    pub name: String,
    /// Written only when it is so: a folder that is neither is in the file as it was before folders were layers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
}

/// A row of the map the user put in a folder or named.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Thing {
    /// The window's key of the kind of rows it is one of.
    pub list: String,
    /// Its number in that list when it was kept.
    pub row: u32,
    /// What the row held when it was kept, to find it again after rows shift.
    pub name: String,
    pub at: Option<[f32; 3]>,
    /// The id of the [`Folder`] it is in.
    pub folder: Option<u64>,
    /// The user's own name for it.
    pub label: String,
    /// How many rows its list had when it was kept; 0 when that is not known.
    pub of: u32,
    /// No row of the map was it when the outline was kept: `row` is the one it had last, and may be another's now.
    pub gone: bool,
}

/// The outline of one map, in its history folder.
pub struct Outlines {
    dir: PathBuf,
}

impl Outlines {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The outline as it was last kept; an empty one when none was.
    pub fn list(&self) -> Result<Outline> {
        let _one = Self::lock();
        self.read()
    }

    fn read(&self) -> Result<Outline> {
        let path = self.dir.join(FILE);
        // Only a file that is not there is an empty outline. One that is there and cannot be looked at (held by
        // another program, not allowed) is refused, so `set` never writes over what it could not read.
        let size = match std::fs::metadata(&path) {
            Ok(found) => found.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Outline::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if size > MOST_BYTES {
            return Err(format!(
                "{} is larger than the studio reads",
                path.display()
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} cannot be read: {e}", path.display()))
    }

    /// Keeps `outline` in place of the one before, with names and labels trimmed and without the rows that are in
    /// no folder and have no label. Refused whole, with nothing written, when any of it breaks a rule, or when the
    /// file that is there cannot be read: what the user made in it is not written over.
    pub fn set(&self, outline: Outline) -> Result<Outline> {
        let outline = checked(outline)?;
        let text = serde_json::to_vec(&outline).map_err(|e| e.to_string())?;
        if text.len() as u64 > MOST_BYTES {
            return Err(
                "The outline is larger than the studio keeps: nothing was written".to_owned(),
            );
        }
        let _one = Self::lock();
        self.read()
            .map_err(|why| format!("{why}. The outline was not kept: nothing was written"))?;
        write_atomically(&self.dir.join(FILE), &text).map_err(|e| e.to_string())?;
        Ok(outline)
    }
}

fn longer(text: &str, most: usize) -> bool {
    text.chars().count() > most
}

/// `outline` as it is written, or the first rule it breaks.
fn checked(mut outline: Outline) -> Result<Outline> {
    let ids = checked_folders(&mut outline.folders)?;
    checked_things(&mut outline.things, &ids)?;
    outline
        .things
        .retain(|t| t.folder.is_some() || !t.label.is_empty());
    if longer(&outline.group, LONGEST_GROUP) {
        return Err(format!(
            "The grouping's name is at most {LONGEST_GROUP} characters"
        ));
    }
    if outline.closed.len() > MOST_CLOSED {
        return Err(format!("At most {MOST_CLOSED} groups are kept closed"));
    }
    if outline.closed.iter().any(|k| longer(k, LONGEST_CLOSED)) {
        return Err(format!(
            "A closed group's name is at most {LONGEST_CLOSED} characters"
        ));
    }
    Ok(outline)
}

/// Trims each folder's name; the folders' ids, when every folder has a name and an id of its own.
fn checked_folders(folders: &mut [Folder]) -> Result<HashSet<u64>> {
    if folders.len() > MOST_FOLDERS {
        return Err(format!("A map has at most {MOST_FOLDERS} folders"));
    }
    let mut ids = HashSet::with_capacity(folders.len());
    let mut names = HashSet::with_capacity(folders.len());
    for folder in folders {
        let name = folder.name.trim();
        if name.is_empty() {
            return Err("A folder needs a name".to_owned());
        }
        if longer(name, LONGEST_FOLDER) {
            return Err(format!(
                "A folder's name is at most {LONGEST_FOLDER} characters"
            ));
        }
        if !ids.insert(folder.id) {
            return Err(format!("Two folders have the id {}", folder.id));
        }
        if !names.insert(name.to_lowercase()) {
            return Err(format!("There is already a folder named \"{name}\""));
        }
        if name.len() != folder.name.len() {
            folder.name = name.to_owned();
        }
    }
    Ok(ids)
}

/// Trims each row's label; refused when a row breaks a rule, is in a folder not among `folders`, or is there twice.
/// A row that is gone from the map holds no row of it, so it may say the number another row has.
fn checked_things(things: &mut [Thing], folders: &HashSet<u64>) -> Result<()> {
    if things.len() > MOST_THINGS {
        return Err(format!("An outline keeps at most {MOST_THINGS} rows"));
    }
    for thing in things.iter_mut() {
        if thing.list.is_empty() {
            return Err("A row of the outline does not say which list it is in".to_owned());
        }
        if longer(&thing.list, LONGEST_LIST) {
            return Err(format!(
                "A list's name is at most {LONGEST_LIST} characters"
            ));
        }
        let label = thing.label.trim();
        if label.len() != thing.label.len() {
            thing.label = label.to_owned();
        }
        if let Some(why) = wrong(thing, folders) {
            return Err(format!("Row {} of {}{why}", thing.row, thing.list));
        }
    }
    let mut seen = HashSet::with_capacity(things.len());
    for thing in things.iter().filter(|t| !t.gone) {
        if !seen.insert((thing.list.as_str(), thing.row)) {
            return Err(format!(
                "Row {} of {} is in the outline twice",
                thing.row, thing.list
            ));
        }
    }
    Ok(())
}

/// The rule `thing` breaks, in words that follow the row's name.
fn wrong(thing: &Thing, folders: &HashSet<u64>) -> Option<String> {
    if longer(&thing.name, LONGEST_NAME) {
        return Some(format!(": its name is at most {LONGEST_NAME} characters"));
    }
    if longer(&thing.label, LONGEST_LABEL) {
        return Some(format!(": its label is at most {LONGEST_LABEL} characters"));
    }
    if thing.at.is_some_and(|at| at.iter().any(|n| !n.is_finite())) {
        return Some(": its place is not a number".to_owned());
    }
    if thing.folder.is_some_and(|id| !folders.contains(&id)) {
        return Some(" is in a folder that is not there".to_owned());
    }
    None
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
