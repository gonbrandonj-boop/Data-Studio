//! Places: each old client, or folder of its extracted files, opened without a project keeps its work in its own
//! folder of the local profile, `%LOCALAPPDATA%\Data Studio\places\<id>`, never in or under the client's folder.
//! Its `place.json` says which client or folder it is; Home's Recent lists the places, and names one that is gone. A
//! client's work kept as a project ([`super::original`]) is found there: its `place.json` names the project.

use std::cmp::Reverse;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;

use crate::error::{CommandError, CommandResult};
use crate::project::Project;
use crate::state::AppState;

pub(crate) const PLACE_FILE: &str = "place.json";
const RECENT_MAX: usize = 10;

/// What a place is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaceKind {
    /// An old client's `data.sah` and `data.saf`.
    #[default]
    Client,
    /// A folder of an old client's extracted files (its `Data`), opened as a folder project kept in the work folder.
    Folder,
}

/// A client opened here: which one, when, and what its index was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    /// Its work folder's name, from the client's `data.sah` or the folder ([`id_of`]).
    pub id: String,
    #[serde(default)]
    pub kind: PlaceKind,
    /// The client's `data.sah`, or the folder.
    pub path: PathBuf,
    /// The client's folder name.
    pub name: String,
    pub opened_ms: u64,
    /// The SHA-256 of `data.sah` as the open tab shows it (its pin), and the bytes `data.saf` held then: Recent's
    /// record. A save's baseline is the open archive's own pin ([`studio_formats::archive::client::OpenedClient`]).
    pub index_sha256: String,
    pub saf_bytes: u64,
}

/// What a `place.json` holds: the place; in the profile's, the project its work was kept as; in that
/// project's, the episode set for it. Read by a build without these, it is still the place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Record {
    #[serde(flatten)]
    pub place: Place,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<u8>,
}

/// A place as Recent lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentPlace {
    #[serde(flatten)]
    pub place: Place,
    /// Why it does not open any more, or `None`.
    pub gone: Option<String>,
    /// The project its work was kept as, or `None`.
    pub kept: Option<PathBuf>,
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The name of the client of `sah`: its folder's.
pub(crate) fn client_name(sah: &Path) -> String {
    sah.parent().and_then(Path::file_name).map_or_else(
        || sah.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The name of the extracted folder `root`: `Extracted at … · Data`, as such a folder's own name is mostly Data.
pub(crate) fn folder_name(root: &Path) -> String {
    let name_of = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    match (root.parent().and_then(name_of), name_of(root)) {
        (Some(up), Some(own)) => format!("{up} · {own}"),
        (_, own) => own.unwrap_or_else(|| root.display().to_string()),
    }
}

/// "There is no data.saf beside data.sah": `wanted` is not beside `picked`.
fn not_beside(wanted: &Path, picked: &Path) -> String {
    format!(
        "There is no {} beside {}",
        file_name(wanted),
        file_name(picked)
    )
}

/// The `data.sah` of the client `picked` names: itself, or the index beside a picked `data.saf`.
pub(crate) fn sah_of(picked: &Path) -> CommandResult<PathBuf> {
    let picked = std::path::absolute(picked).unwrap_or_else(|_| picked.to_path_buf());
    let extension = picked
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("sah" | "spk") => Ok(picked),
        Some("saf") => {
            let sah = studio_formats::disk::with_extension(&picked, "sah");
            if sah.is_file() {
                Ok(sah)
            } else {
                Err(CommandError::new("not_found", not_beside(&sah, &picked)))
            }
        }
        _ => Err(CommandError::new(
            "invalid_input",
            format!(
                "Choose a client's data.sah, data.saf or data.spk; {} is none of them",
                file_name(&picked)
            ),
        )),
    }
}

/// A place's id: from the canonical path of its `data.sah` (on Windows in lower case, as it reads paths), so the same client
/// always finds its work folder.
pub(crate) fn id_of(canonical: &Path) -> String {
    let path = canonical.to_string_lossy();
    let path = if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.into_owned()
    };
    hex::encode(&sha256(path.as_bytes())[..8])
}

/// The folder of the places in `profile` (`%LOCALAPPDATA%`).
pub(crate) fn root(profile: &Path) -> PathBuf {
    profile.join(crate::edition::NAME).join("places")
}

/// The folder of place `id` in `profile`, where its `place.json` is kept.
pub(crate) fn own(profile: &Path, id: &str) -> PathBuf {
    root(profile).join(id)
}

/// The work folder of place `id` in `profile`: its own, or the project its work was kept as while that folder
/// is still that project. A project that is not there any more leaves the own folder, whose notes refuse in words.
pub(crate) fn folder(profile: &Path, id: &str) -> PathBuf {
    let own = own(profile, id);
    record_of(&own)
        .and_then(|r| r.kept)
        .filter(|kept| is_kept(kept, id))
        .unwrap_or(own)
}

/// Whether `dir` is the Original client project of place `id`.
pub(crate) fn is_kept(dir: &Path, id: &str) -> bool {
    Project::open(dir).is_ok() && record_of(dir).is_some_and(|r| r.place.id == id)
}

/// The local profile the places are kept in (`%LOCALAPPDATA%`).
pub(crate) fn profile(state: &AppState) -> CommandResult<&Path> {
    profile_of(state.profile.as_deref())
}

/// [`profile`] of the profile `profile` taken from the app state.
pub(crate) fn profile_of(profile: Option<&Path>) -> CommandResult<&Path> {
    profile.ok_or_else(|| {
        CommandError::new(
            "io",
            "%LOCALAPPDATA% is not set: the studio has no folder to keep an old client's work in",
        )
    })
}

/// Refuses a work folder that is the folder of the client `sah`, or lies under it: the studio never writes there.
pub(crate) fn refuse_under_client(work: &Path, sah: &Path) -> CommandResult<()> {
    sah.parent().map_or(Ok(()), |client| {
        refuse_under(work, client, PlaceKind::Client)
    })
}

/// Refuses a work folder that is the folder of the place, `opened` (the client's folder, or the extracted folder), or
/// lies under it.
pub(crate) fn refuse_under(work: &Path, opened: &Path, kind: PlaceKind) -> CommandResult<()> {
    if crate::project::depth_below(work, opened).is_none() {
        return Ok(());
    }
    let (work, opened) = (work.display(), opened.display());
    Err(CommandError::new(
        "invalid_input",
        match kind {
            PlaceKind::Client => format!(
                "The studio keeps this client's work in {work}, which is inside the client's folder {opened}: the \
                 studio never writes into a client's folder, so it does not open this one. Move the client to another \
                 folder first."
            ),
            PlaceKind::Folder => format!(
                "The studio keeps this folder's work in {work}, which is inside the folder you picked, {opened}: pick \
                 the extracted Data folder itself."
            ),
        },
    ))
}

/// Keeps `place` in its own folder in `profile`, refused when that folder would lie under the client. The project its
/// work was kept as stays named, read and written under the lists' lock, which a move's switch
/// and an adopt hold, so neither is written over.
pub(crate) fn record(profile: &Path, place: &Place) -> CommandResult<()> {
    let work = own(profile, &place.id);
    match place.kind {
        PlaceKind::Client => refuse_under_client(&work, &place.path)?,
        PlaceKind::Folder => refuse_under(&work, &place.path, PlaceKind::Folder)?,
    }
    let _switching = super::hold::lock();
    write_record(
        &work,
        &Record {
            place: place.clone(),
            kept: record_of(&work).and_then(|r| r.kept),
            episode: None,
        },
    )
}

/// Writes `record` as the `place.json` of `work`, whole or not at all.
pub(crate) fn write_record(work: &Path, record: &Record) -> CommandResult<()> {
    let text = serde_json::to_string_pretty(record).map_err(|e| {
        CommandError::new("internal", format!("the place could not be written: {e}"))
    })?;
    write_atomically(&work.join(PLACE_FILE), text.as_bytes())?;
    Ok(())
}

/// Why `place` does not open any more, or `None`.
fn gone(place: &Place) -> Option<String> {
    let (path, client) = (&place.path, place.kind == PlaceKind::Client);
    let saf = studio_formats::disk::with_extension(path, "saf");
    if !(if client {
        path.is_file()
    } else {
        path.is_dir()
    }) {
        Some(format!("{} is not there any more", path.display()))
    } else if client && !is_spk(path) && !saf.is_file() {
        Some(not_beside(&saf, path))
    } else {
        None
    }
}

/// Whether `path` names a `data.spk`, which has no data.saf beside it.
pub(crate) fn is_spk(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("spk"))
}

/// The record kept in `work` ([`record`]), when its `place.json` can be read.
pub(crate) fn record_of(work: &Path) -> Option<Record> {
    let text = std::fs::read_to_string(work.join(PLACE_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The places of `profile`, the latest first, each gone one with the reason. A folder without a readable `place.json`
/// is left out.
pub(crate) fn recent(profile: &Path) -> Vec<RecentPlace> {
    let Ok(folders) = std::fs::read_dir(root(profile)) else {
        return Vec::new();
    };
    let mut list: Vec<RecentPlace> = folders
        .filter_map(Result::ok)
        .filter_map(|f| record_of(&f.path()))
        .map(|r| RecentPlace {
            gone: gone(&r.place),
            kept: r.kept,
            place: r.place,
        })
        .collect();
    list.sort_by_key(|p| Reverse(p.place.opened_ms));
    list.truncate(RECENT_MAX);
    list
}

/// The episode set for the old client's project in `dir` (4, 5, 6 or 8), or `None` when none is.
pub(crate) fn episode(dir: &Path) -> Option<u8> {
    record_of(dir).and_then(|r| r.episode)
}

/// Sets the episode of the old client's project in `dir`: 4, 5, 6 or 8, or `None` for none. Another number,
/// or a folder that is not such a project, is refused and nothing is written.
pub(crate) fn set_episode(dir: &Path, episode: Option<u8>) -> CommandResult<()> {
    if episode.is_some_and(|n| !matches!(n, 4 | 5 | 6 | 8)) {
        return Err(CommandError::new(
            "invalid_input",
            "Choose Episode 4, 5, 6 or 8, or Not set. Nothing was changed.",
        ));
    }
    let record = record_of(dir)
        .filter(|r| is_kept(dir, &r.place.id))
        .ok_or_else(|| {
            CommandError::new(
                "invalid_input",
                format!(
                    "{} is not an old client's project. Nothing was changed.",
                    dir.display()
                ),
            )
        })?;
    write_record(dir, &Record { episode, ..record })
}
