//! The user's own name, color, note and tier of each drop grade: one `grade-names.json` in the project folder, or for an
//! old client in its work folder. No game file has them. Kept as the table views are ([`crate::versioned_file`]): a file
//! of a newer studio or one that does not parse is never written over, and unknown fields stay.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::versioned_file;

pub const FILE: &str = "grade-names.json";
const VERSION: u32 = 1;
const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_NAME: usize = 60;
const MAX_TIER: usize = 20;
const MAX_NOTE: usize = 1000;

static WRITE: Mutex<()> = Mutex::new(());

/// What the user keeps of a grade; an empty text is none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub name: String,
    /// `#rrggbb`.
    pub color: String,
    pub note: String,
    pub tier: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The fields of a [`Mark`] to change; the others stay as the file has them, which another window may have written.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Changed {
    name: Option<String>,
    color: Option<String>,
    note: Option<String>,
    tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Marks {
    version: u32,
    #[serde(default)]
    grades: BTreeMap<u64, Mark>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for Marks {
    fn default() -> Self {
        Self {
            version: VERSION,
            grades: BTreeMap::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GradeNames {
    pub grades: BTreeMap<u64, Mark>,
    /// Why none is saved now.
    pub read_only: Option<String>,
}

/// The folder that keeps the names for the tables of `archive_id`: an old client's own, else the project's. Refused for
/// an archive that is closed: the names of an old client must not go into the project.
pub(crate) fn dir_of(state: &AppState, archive_id: Option<u64>) -> CommandResult<PathBuf> {
    let archive = archive_id.map(|id| state.archive(id)).transpose()?;
    match archive {
        Some(client) => crate::legacy::changes::work_of(state, &client),
        None => Ok(state.project()?.dir),
    }
}

pub(crate) fn names(dir: CommandResult<PathBuf>) -> GradeNames {
    let none = |why: String| GradeNames {
        grades: BTreeMap::new(),
        read_only: Some(why),
    };
    let dir = match dir {
        Ok(dir) => dir,
        Err(e) if e.code == "no_project" => return none("Open a project to name grades".into()),
        Err(e) => return none(e.message),
    };
    match versioned_file::load::<Marks>(&dir, FILE, MAX_FILE) {
        Ok(file) => GradeNames {
            read_only: (file.version > VERSION).then(|| {
                format!("{FILE} is from a newer studio: the names are shown, and not saved until the studio is updated")
            }),
            grades: file.grades.into_iter().map(|(g, m)| (g, shown(m))).collect(),
        },
        Err(e) => none(format!(
            "{}; names are not saved until it is fixed or removed",
            e.message
        )),
    }
}

/// `text` without what a window cannot show, cut to `most` letters.
pub(crate) fn cut(text: String, most: usize, lines: bool) -> String {
    let fits = |c: &char| !c.is_control() || (lines && matches!(c, '\n' | '\t'));
    text.chars().filter(fits).take(most).collect()
}

/// `mark` as the windows can show it, whatever someone wrote in the file; the file keeps what it has.
fn shown(mark: Mark) -> Mark {
    Mark {
        name: cut(mark.name, MAX_NAME, false),
        color: Some(mark.color).filter(|c| is_color(c)).unwrap_or_default(),
        note: cut(mark.note, MAX_NOTE, true),
        tier: cut(mark.tier, MAX_TIER, false),
        extra: mark.extra,
    }
}

pub(crate) fn is_color(text: &str) -> bool {
    let hex = text.strip_prefix('#');
    hex.is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Changes the mark of `grade`; one that then says nothing is taken out.
fn put(dir: &Path, grade: u64, changed: Changed) -> CommandResult<()> {
    let checked = |text: Option<String>, most: usize, what: &str| {
        let text = text.map(|t| t.trim().to_owned());
        let Some(now) = &text else { return Ok(None) };
        if now.chars().count() > most {
            return Err(invalid(format!("a grade's {what} can have {most} letters")));
        }
        if what != "note" && now.chars().any(char::is_control) {
            return Err(invalid(format!("a grade's {what} is one line of text")));
        }
        Ok(text)
    };
    let name = checked(changed.name, MAX_NAME, "name")?;
    let note = checked(changed.note, MAX_NOTE, "note")?;
    let tier = checked(changed.tier, MAX_TIER, "tier")?;
    let color = changed.color.map(|c| c.to_ascii_lowercase());
    if color
        .as_ref()
        .is_some_and(|c| !c.is_empty() && !is_color(c))
    {
        return Err(invalid("a grade's color is #rrggbb"));
    }
    if !(1..=u64::from(u16::MAX)).contains(&grade) {
        return Err(invalid("a grade is 1 to 65535"));
    }
    let change = |file: &mut Marks| {
        let was = file.grades.remove(&grade).unwrap_or_default();
        let mark = Mark {
            name: name.unwrap_or(was.name),
            color: color.unwrap_or(was.color),
            note: note.unwrap_or(was.note),
            tier: tier.unwrap_or(was.tier),
            extra: was.extra,
        };
        if mark != Mark::default() {
            file.grades.insert(grade, mark);
        }
        Ok(())
    };
    let version = |file: &Marks| file.version;
    versioned_file::update(dir, FILE, MAX_FILE, &WRITE, version, VERSION, change).map(drop)
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// The names of the grades of the archive's tables, or of the project's.
#[tauri::command]
pub fn grade_names(state: tauri::State<'_, AppState>, archive_id: Option<u64>) -> GradeNames {
    names(dir_of(&state, archive_id))
}

#[tauri::command]
pub fn grade_names_put(
    state: tauri::State<'_, AppState>,
    archive_id: Option<u64>,
    grade: u64,
    changed: Changed,
) -> CommandResult<GradeNames> {
    let dir = dir_of(&state, archive_id)?;
    put(&dir, grade, changed)?;
    Ok(names(Ok(dir)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "grade_names_tests.rs"]
mod tests;
