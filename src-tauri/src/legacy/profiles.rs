//! The profile registry in the app: the built-in profiles and the user's own, kept as files in the studio's local
//! folder (`%LOCALAPPDATA%\Data Studio\profiles\<id>.json`), and the profile a client was given, kept with that
//! client's work and never in the client's folder.
//!
//! A profile file is read as data: JSON or TOML with the registry's own keys and no other
//! ([`studio_formats::sdata::profiles::Custom`]). The folder is read anew for every answer, so a file put right by
//! hand shows at once. An import shows what it would add or change before anything is written, and is refused whole
//! when the profile does not resolve. Giving a client a profile changes how nothing is read or saved: it says which
//! form each table is expected in, and [`client_profile`] lists the tables that are in another.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::sdata::Kind;
use studio_formats::sdata::episode;
use studio_formats::sdata::profiles::{self, Custom, Diagnostic, Profile};
use tauri::AppHandle;

use super::places;
use super::route;
use super::tables::{TableSet, list};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

const DIR: &str = "profiles";
/// The file in a client's work folder that names the profile it was given.
const CHOICE: &str = "client-profile.json";
/// A profile file is a few lines; a larger one is not read.
const FILE_MAX: u64 = 64 * 1024;

fn invalid(text: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", text)
}

/// The folder the user's profiles are kept in.
fn dir(state: &AppState) -> CommandResult<PathBuf> {
    Ok(places::profile(state)?.join(crate::edition::NAME).join(DIR))
}

/// The refusals of a place holding key material ([`super::import::refuse_key`]); the words name no path.
const KEY_NOT_READ: &str = "A file or folder holding key material was chosen: the studio never reads a profile from \
                            there. Nothing was imported.";
const KEY_NOT_WRITTEN: &str = "A file or folder holding key material was chosen: the studio never writes a profile \
                               there. Nothing was written.";

fn is_toml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

/// The profile the file `path` holds, read as TOML when its name ends so, else as JSON.
fn read(path: &Path) -> Result<Custom, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > FILE_MAX {
        return Err(format!(
            "it is {size} bytes, and a profile file is at most {FILE_MAX}"
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())?;
    let text = text.trim_start_matches('\u{feff}');
    match is_toml(path) {
        true => toml::from_str(text).map_err(|e| e.message().to_owned()),
        false => serde_json::from_str(text).map_err(|e| e.to_string()),
    }
}

fn leaf(path: &Path) -> String {
    let name = path.file_name();
    name.map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The profile files of `dir` (`.json` and `.toml`), in the order of their names. A folder that is not there holds
/// none.
fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let is_json = |p: &Path| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    };
    let mut files: Vec<PathBuf> = (entries.flatten().map(|e| e.path()))
        .filter(|p| p.is_file() && (is_json(p) || is_toml(p)))
        .collect();
    files.sort();
    files
}

/// The profiles of `dir`, in the order of their files' names, and what is said of the files that do not read.
fn read_all(dir: &Path) -> (Vec<Custom>, Vec<Diagnostic>) {
    let (mut customs, mut said) = (Vec::new(), Vec::new());
    for file in files(dir) {
        match read(&file) {
            Ok(custom) => customs.push(custom),
            Err(why) => said.push(Diagnostic {
                profile: leaf(&file),
                text: format!("not read: {why}"),
            }),
        }
    }
    (customs, said)
}

/// The files of `dir` that hold the profile `id`, whatever they are named: a path is never made from an id that
/// was not checked.
fn files_of(dir: &Path, id: &str) -> Vec<(PathBuf, Custom)> {
    let read = |file: PathBuf| read(&file).ok().map(|custom| (file, custom));
    let all = files(dir).into_iter().filter_map(read);
    all.filter(|(_, custom)| custom.id == id).collect()
}

/// Every profile, and what is said of the files that gave none.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    pub version: u32,
    pub profiles: Vec<Profile>,
    pub diagnostics: Vec<Diagnostic>,
    /// The folder the user's profiles are kept in, to be shown.
    pub folder: String,
}

pub(crate) fn registry(state: &AppState) -> CommandResult<Registry> {
    let dir = dir(state)?;
    let (customs, mut said) = read_all(&dir);
    let (profiles, more) = profiles::resolve(&customs);
    said.extend(more);
    Ok(Registry {
        version: profiles::VERSION,
        profiles,
        diagnostics: said,
        folder: dir.display().to_string(),
    })
}

/// What an import does, or with `dry` would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// The profile as it resolves once it is in.
    pub profile: Profile,
    /// The profile of its id that is there now, which it replaces; none when it is new.
    pub replaces: Option<Profile>,
    /// What differs between the two, a line each; of a new one, what it holds.
    pub changes: Vec<String>,
    pub written: bool,
}

fn forms_text(profile: &Profile, table: &str) -> String {
    let held = profile.tables.iter().find(|t| t.table == table);
    let labels = held.map(|t| t.forms.iter().map(|f| f.label).collect::<Vec<_>>());
    labels.map_or_else(|| "nothing".to_owned(), |labels| labels.join("; or "))
}

/// What differs between `now` and `was`, a line each: the name, what it stands on, each table's forms, the notes.
/// `all` are the profiles as they would be, for the name of the one it stands on.
fn changes(now: &Profile, was: Option<&Profile>, all: &[Profile]) -> Vec<String> {
    let on = |p: &Profile| {
        let id = p.inherits.as_deref().unwrap_or(p.base);
        let named = all.iter().find(|o| o.id == id);
        named.map_or_else(|| id.to_owned(), |o| o.name.clone())
    };
    let Some(was) = was else {
        let pins = now.tables.iter().filter(|t| t.pinned);
        let mut lines = vec![format!("New profile \"{}\" on {}", now.name, on(now))];
        lines.extend(pins.map(|t| format!("{}: {}", t.table, forms_text(now, t.table))));
        return lines;
    };
    let mut lines = Vec::new();
    if was.name != now.name {
        lines.push(format!("Name: \"{}\" becomes \"{}\"", was.name, now.name));
    }
    if was.inherits != now.inherits {
        lines.push(format!("Stands on: {} becomes {}", on(was), on(now)));
    }
    let mut tables: Vec<&str> = (was.tables.iter().chain(&now.tables))
        .map(|t| t.table)
        .collect();
    tables.sort_unstable();
    tables.dedup();
    for table in tables {
        let (before, after) = (forms_text(was, table), forms_text(now, table));
        if before != after {
            lines.push(format!("{table}: {before} becomes {after}"));
        }
    }
    if was.notes != now.notes {
        lines.push("Notes: changed".to_owned());
    }
    if lines.is_empty() {
        lines.push("Nothing differs from the profile that is there".to_owned());
    }
    lines
}

/// Takes the profile file `path` into the registry as `<id>.json`; with `dry`, only says what that would do. Refused,
/// with nothing written, when the file does not read or its profile does not resolve among those that are there.
pub(crate) fn import(state: &AppState, path: &Path, dry: bool) -> CommandResult<Imported> {
    // Told by its name alone, before anything of it is read: what a file that does not parse says could repeat it.
    super::import::refuse_key(path).map_err(|_| invalid(KEY_NOT_READ))?;
    let dir = dir(state)?;
    let custom = read(path).map_err(|why| invalid(format!("{}: {why}", leaf(path))))?;
    let (held, _) = read_all(&dir);
    let (before, _) = profiles::resolve(&held);
    let replaces = before
        .iter()
        .find(|p| p.id == custom.id && !p.builtin)
        .cloned();
    // As the folder would be: the file of its id gives way to it.
    let mut next: Vec<Custom> = held.into_iter().filter(|c| c.id != custom.id).collect();
    next.push(custom.clone());
    let (after, said) = profiles::resolve(&next);
    let Some(profile) = after
        .iter()
        .find(|p| p.id == custom.id && !p.builtin)
        .cloned()
    else {
        let why = said.iter().find(|d| d.profile == custom.id);
        let why = why.map_or("it does not resolve", |d| d.text.as_str());
        return Err(invalid(format!("\"{}\" is {why}", custom.id)));
    };
    // A profile that stands on this one may be refused by the change: said before, not found after.
    if let Some(broken) = said
        .iter()
        .find(|d| before.iter().any(|p| p.id == d.profile))
    {
        return Err(invalid(format!(
            "\"{}\" would no longer resolve: {}",
            broken.profile, broken.text
        )));
    }
    let changes = changes(&profile, replaces.as_ref(), &after);
    if !dry {
        let text = serde_json::to_string_pretty(&custom)
            .map_err(|e| CommandError::new("internal", e.to_string()))?;
        // Its id resolved, so it is letters, digits and hyphens: a file name. One file an id: any other file that
        // holds this id (a TOML one, or one named by hand) gives way once the new one is written.
        let target = dir.join(format!("{}.json", custom.id));
        let others = files_of(&dir, &custom.id);
        write_atomically(&target, text.as_bytes())?;
        for (other, _) in others.iter().filter(|(file, _)| *file != target) {
            std::fs::remove_file(other)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", other.display())))?;
        }
    }
    Ok(Imported {
        profile,
        replaces,
        changes,
        written: !dry,
    })
}

/// The file of the custom profile `id` in `dir`, and the profile in it.
fn held(dir: &Path, id: &str) -> CommandResult<(PathBuf, Custom)> {
    let found = files_of(dir, id).into_iter().next();
    found.ok_or_else(|| invalid(format!("\"{id}\" is no custom profile here")))
}

/// Writes the custom profile `id` to `path`, as TOML when its name ends so, else as JSON.
pub(crate) fn export(state: &AppState, id: &str, path: &Path) -> CommandResult<()> {
    super::import::refuse_key(path).map_err(|_| invalid(KEY_NOT_WRITTEN))?;
    crate::project::refuse_export_into(state, path, "The profile file")?;
    let (_, custom) = held(&dir(state)?, id)?;
    let text = match is_toml(path) {
        true => toml::to_string_pretty(&custom).map_err(|e| e.to_string()),
        false => serde_json::to_string_pretty(&custom).map_err(|e| e.to_string()),
    };
    let text = text.map_err(|e| CommandError::new("internal", e))?;
    write_atomically(path, text.as_bytes())?;
    Ok(())
}

/// Takes the custom profile `id` out of the registry. Refused while another profile stands on it.
pub(crate) fn remove(state: &AppState, id: &str) -> CommandResult<()> {
    let dir = dir(state)?;
    let (file, _) = held(&dir, id)?;
    let (customs, _) = read_all(&dir);
    if let Some(child) = customs.iter().find(|c| c.inherits == id) {
        return Err(invalid(format!(
            "\"{}\" stands on it: take that one out first, or change what it stands on",
            child.id
        )));
    }
    std::fs::remove_file(&file)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", file.display())))
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Choice {
    profile: Option<String>,
}

/// The work folder of the open client `id`.
fn work(state: &AppState, id: u64) -> CommandResult<PathBuf> {
    let archive = state.archive(id)?;
    let place = places::id_of(&archive.canonical);
    Ok(places::folder(places::profile(state)?, &place))
}

/// A table of the client that is in another form than its profile expects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherForm {
    pub path: String,
    /// The form its bytes are, in the Format menu's words.
    pub form: String,
    /// The forms the profile expects, in those words.
    pub expected: Vec<&'static str>,
    /// The profile names that one form itself.
    pub pinned: bool,
}

/// The profile of an open client and how its tables stand to it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientProfile {
    /// The id the client was given, also when no profile has it any more.
    pub chosen: Option<String>,
    pub profile: Option<Profile>,
    /// Why the id it was given names no profile now.
    pub missing: Option<String>,
    /// Nobody chose it here: it is the episode set for the client's project, read as that episode's profile.
    pub from_project: bool,
    /// The tables that were checked, those in another form, and those that could not be read.
    pub checked: usize,
    pub other: Vec<OtherForm>,
    pub unread: Vec<String>,
}

fn leaf_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The words of the forms `ids` of `kind`, as the Format menu has them.
fn words(kind: Kind, ids: &[&str]) -> String {
    let formats = episode::formats(kind);
    let own = formats.iter().filter(|f| ids.contains(&f[0].id));
    let labels: Vec<String> = own.map(|f| episode::label_of(f)).collect();
    labels.join("; or ")
}

/// The tables of the open client `id` the game reads, each against `profile`: how many were checked, which are in
/// another form, which did not read. Each is read as it is now (the change list's copy, else the pack's).
fn check(
    state: &AppState,
    id: u64,
    profile: &Profile,
) -> CommandResult<(usize, Vec<OtherForm>, Vec<String>)> {
    let (mut checked, mut other, mut unread) = (0, Vec::new(), Vec::new());
    for table in list(state, id)?.tables {
        if !matches!(table.set, TableSet::Game) {
            continue;
        }
        let name = leaf_of(&table.path).to_owned();
        let Some(kind) = Kind::of_file(&name).filter(|k| !episode::targets(*k).is_empty()) else {
            continue;
        };
        if !profile.tables.iter().any(|t| t.table == kind.file_name()) {
            continue;
        }
        let bytes = match route::bytes_now(state, id, table.entry) {
            Ok(bytes) => bytes,
            Err(e) => {
                unread.push(format!("{}: {}", table.path, e.message));
                continue;
            }
        };
        let Some(form) = episode::form(kind, &[(name, bytes)]) else {
            unread.push(format!(
                "{}: its bytes are none of the forms the studio knows",
                table.path
            ));
            continue;
        };
        checked += 1;
        if let Some(expected) = profiles::expected(profile, kind, &form.targets) {
            other.push(OtherForm {
                path: table.path,
                form: words(kind, &form.targets),
                expected: expected.forms.iter().map(|f| f.label).collect(),
                pinned: expected.pinned,
            });
        }
    }
    Ok((checked, other, unread))
}

pub(crate) fn client_profile(state: &AppState, id: u64) -> CommandResult<ClientProfile> {
    let work = work(state, id)?;
    let mut out = ClientProfile {
        chosen: None,
        profile: None,
        missing: None,
        from_project: false,
        checked: 0,
        other: Vec::new(),
        unread: Vec::new(),
    };
    // A choice made here stands, also the choice of none. With no choice ever made, a project whose episode was set
    // before profiles were there reads as that episode's profile; its own record is left as it is.
    match std::fs::read(work.join(CHOICE)) {
        Ok(bytes) => match serde_json::from_slice::<Choice>(&bytes) {
            Ok(choice) => out.chosen = choice.profile,
            Err(e) => {
                out.missing = Some(format!(
                    "The file that names this client's profile ({CHOICE}) does not read: {e}. Choose a profile \
                     again to write it anew."
                ));
                return Ok(out);
            }
        },
        Err(_) => {
            out.chosen = places::episode(&work).map(|n| format!("ep{n}"));
            out.from_project = out.chosen.is_some();
        }
    }
    let Some(chosen) = out.chosen.clone() else {
        return Ok(out);
    };
    let registry = registry(state)?;
    let Some(profile) = registry.profiles.into_iter().find(|p| p.id == chosen) else {
        let said = registry.diagnostics.iter().find(|d| d.profile == chosen);
        out.missing = Some(said.map_or_else(
            || format!("No profile \"{chosen}\" is in the registry any more."),
            |d| format!("The profile \"{chosen}\" is {}.", d.text),
        ));
        return Ok(out);
    };
    (out.checked, out.other, out.unread) = check(state, id, &profile)?;
    out.profile = Some(profile);
    Ok(out)
}

/// Gives the open client `id` the profile `profile`, or with `None` takes its profile away. Refused for an id that
/// names no profile. Written into the client's work folder; the client itself is not touched.
pub(crate) fn set_client_profile(
    state: &AppState,
    id: u64,
    profile: Option<String>,
) -> CommandResult<ClientProfile> {
    if let Some(wanted) = &profile
        && !registry(state)?.profiles.iter().any(|p| &p.id == wanted)
    {
        return Err(invalid(format!(
            "\"{wanted}\" is no profile in the registry"
        )));
    }
    let text = serde_json::to_string_pretty(&Choice { profile })
        .map_err(|e| CommandError::new("internal", e.to_string()))?;
    write_atomically(&work(state, id)?.join(CHOICE), text.as_bytes())?;
    client_profile(state, id)
}

#[tauri::command]
pub async fn profiles_list(app: AppHandle) -> CommandResult<Registry> {
    crate::state::on_state(&app, registry).await
}

#[tauri::command]
pub async fn profiles_import(app: AppHandle, path: PathBuf, dry: bool) -> CommandResult<Imported> {
    crate::state::on_state(&app, move |state| import(state, &path, dry)).await
}

#[tauri::command]
pub async fn profiles_export(app: AppHandle, id: String, path: PathBuf) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| export(state, &id, &path)).await
}

#[tauri::command]
pub async fn profiles_remove(app: AppHandle, id: String) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| remove(state, &id)).await
}

#[tauri::command]
pub async fn legacy_client_profile(app: AppHandle, id: u64) -> CommandResult<ClientProfile> {
    crate::state::on_state(&app, move |state| client_profile(state, id)).await
}

#[tauri::command]
pub async fn legacy_set_client_profile(
    app: AppHandle,
    id: u64,
    profile: Option<String>,
) -> CommandResult<ClientProfile> {
    crate::state::on_state(&app, move |state| set_client_profile(state, id, profile)).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "profiles_tests.rs"]
mod tests;
