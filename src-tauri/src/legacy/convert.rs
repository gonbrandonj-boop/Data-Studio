//! An old client's mesh into a new file, in the other layout (333 or 444), scaled by three factors, or (an item mesh)
//! moved, turned and its UVs changed;
//! its `.MLX` sets, each drawn on a whole character of its profile and changed or added
//! as one Replace of the file in the change list; and the rows and sets of the client that name a file ("The model is
//! used by"). A new file never goes into a client's folder; the client's own files change only through its change list.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::Reader;
use studio_formats::legacy::convert::{self, Converted};
use studio_formats::legacy::looks::{Wanted, in_client};
use studio_formats::legacy::mlx::{self, NO_READER, PARTS, Set, SetList};
use studio_formats::legacy::uses::{self, Kind};
use studio_formats::tables::TableDocument;
use studio_formats::tables::looks::Body;
use tauri::AppHandle;

use super::ani6;
use super::changes::{self, Change, ClientChanges};
use super::route::bytes_now;
use crate::commands::legacy_stage::{ClientTarget, client_table, resolve};
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What a new mesh file says: its notes, and how many vertices a layout change could not keep.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshMade {
    pub notes: Vec<String>,
    pub changed: usize,
}

/// An item mesh's edit as the page sends it ([`convert::Reshape`]).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReshapeAsked {
    turned: [f32; 3],
    moved: [f32; 3],
    flip_u: bool,
    flip_v: bool,
    uv_scaled: [f32; 2],
    uv_moved: [f32; 2],
}

impl From<ReshapeAsked> for convert::Reshape {
    fn from(r: ReshapeAsked) -> Self {
        Self {
            turned: r.turned,
            moved: r.moved,
            flip_u: r.flip_u,
            flip_v: r.flip_v,
            uv_scaled: r.uv_scaled,
            uv_moved: r.uv_moved,
        }
    }
}

/// What the new file is of the mesh it is made from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum MeshWanted {
    Layout(u32),
    Scale([f32; 3]),
    Reshape(convert::Reshape),
}

/// Saves the mesh at `entry` of the client `archive_id`, read by `reader`, as a new file `target`: in layout `to` (333
/// or 444), scaled by `factors`, or (an item mesh) with `reshape` made. Exactly one of the three.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_mesh_save_as(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    to: Option<u32>,
    factors: Option<[f32; 3]>,
    reshape: Option<ReshapeAsked>,
    target: PathBuf,
) -> CommandResult<MeshMade> {
    let wanted = match (to, factors, reshape) {
        (Some(to), None, None) => MeshWanted::Layout(to),
        (None, Some(factors), None) => MeshWanted::Scale(factors),
        (None, None, Some(r)) => MeshWanted::Reshape(r.into()),
        _ => {
            return Err(refuse(
                "Give a layout, three factors or an edit, and one of them only",
            ));
        }
    };
    on_state(&app, move |state| {
        mesh_made(state, archive_id, entry, reader, wanted, &target)
    })
    .await
}

/// [`mesh_made`] for a layout or three factors.
#[cfg(test)]
pub(crate) fn mesh_save_as(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    to: Option<u32>,
    factors: Option<[f32; 3]>,
    target: &std::path::Path,
) -> CommandResult<MeshMade> {
    let wanted = match (to, factors) {
        (Some(to), None) => MeshWanted::Layout(to),
        (None, Some(factors)) => MeshWanted::Scale(factors),
        _ => return Err(refuse("Give a layout or three factors")),
    };
    mesh_made(state, archive_id, entry, reader, wanted, target)
}

/// Refuses a `target` a mesh is never saved to: a place holding key material, a client's own folder, a file that is
/// there already.
pub(crate) fn new_file_only(state: &AppState, target: &std::path::Path) -> CommandResult<()> {
    super::import::refuse_key(target).map_err(|_| {
        refuse("A place holding key material was chosen: the studio never writes a mesh there. Nothing was written.")
    })?;
    crate::project::refuse_export_into(state, target, "The file")?;
    // A new file only, whatever the Save dialog asked; `write_new` refuses one made meanwhile.
    if target.exists() {
        return Err(refuse(format!(
            "{} is there already: a mesh is saved as a new file only. Nothing was written: pick another name.",
            crate::file_io::shown(target)
        )));
    }
    Ok(())
}

/// [`legacy_mesh_save_as`] on the app state.
pub(crate) fn mesh_made(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    wanted: MeshWanted,
    target: &std::path::Path,
) -> CommandResult<MeshMade> {
    new_file_only(state, target)?;
    let bytes = bytes_now(state, archive_id, entry)?;
    let made: Converted = match wanted {
        MeshWanted::Layout(to) => convert::layout(reader, &bytes, to)?,
        MeshWanted::Scale(factors) => convert::scale(reader, &bytes, factors)?,
        MeshWanted::Reshape(edit) if reader == Reader::Item => convert::reshape(&bytes, &edit)?,
        MeshWanted::Reshape(_) => {
            return Err(refuse(
                "Move, turn and UV changes are offered for a .3DO item mesh: this file is read by another of the client's readers. Nothing was written.",
            ));
        }
    };
    crate::file_io::write_new(target, &made.bytes)?;
    tracing::info!("mesh saved as a new file: {}", target.display());
    Ok(MeshMade {
        notes: made.notes,
        changed: made.changed.len(),
    })
}

/// An `.MLX` as its page shows it: its words, its sets, the bodies its profile is, and the SHA-256 of the bytes read,
/// which its save checks.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MlxView {
    pub title: String,
    /// The form in words; `None` for a file of 0 bytes, which holds no set.
    pub form: Option<String>,
    pub second: bool,
    pub words: String,
    pub sets: Vec<Set>,
    pub bodies: Vec<Body>,
    pub sha256: String,
}

/// The open client `archive_id` and the path of its file `entry`, as the client's lookup takes it.
fn client_file(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<(std::sync::Arc<OpenArchive>, String)> {
    let archive = state.archive(archive_id)?;
    let path = archive.pack.display_name(entry);
    Ok((archive, in_client(&path).to_owned()))
}

/// The `.MLX` at `entry` of the client `archive_id`, as the change list has it.
#[tauri::command]
pub async fn legacy_mlx_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<MlxView> {
    on_state(&app, move |state| mlx_open(state, archive_id, entry)).await
}

/// [`legacy_mlx_open`] on the app state.
pub(crate) fn mlx_open(state: &AppState, archive_id: u64, entry: usize) -> CommandResult<MlxView> {
    let (_, path) = client_file(state, archive_id, entry)?;
    let bytes = bytes_now(state, archive_id, entry)?;
    let list = SetList::read(&bytes)?;
    let bodies = mlx::bodies_of(&path);
    let mut words = NO_READER.to_owned();
    if bodies.is_empty() {
        words.push_str(" No body's profile has this file's name, so its sets are drawn on none.");
    }
    if list.is_none() {
        words.push_str(" It is 0 bytes: it holds no set, and its form (MLX1 or MLX2) is not known, so none is added.");
    }
    Ok(MlxView {
        title: path,
        form: list.as_ref().map(SetList::form),
        second: list.as_ref().is_some_and(|l| l.second),
        words,
        sets: list.map(|l| l.sets()).unwrap_or_default(),
        bodies,
        sha256: hex::encode(sha256(&bytes)),
    })
}

/// Set `set` of the `.MLX` at `entry` drawn on `body` (one its profile is; `None`, the first), as a model tab draws it;
/// `sets`: the page's sets, not saved yet, drawn instead of the file's.
#[tauri::command]
pub async fn legacy_mlx_target(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    set: usize,
    body: Option<Body>,
    sets: Option<Vec<Set>>,
) -> CommandResult<ClientTarget> {
    on_state(&app, move |state| {
        mlx_target(state, archive_id, entry, set, body, sets.as_deref())
    })
    .await
}

/// [`legacy_mlx_target`] on the app state.
pub(crate) fn mlx_target(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    set: usize,
    body: Option<Body>,
    sets: Option<&[Set]>,
) -> CommandResult<ClientTarget> {
    let (archive, path) = client_file(state, archive_id, entry)?;
    let list = SetList::read(&bytes_now(state, archive_id, entry)?)?
        .ok_or_else(|| refuse("It is 0 bytes: it holds no set to draw"))?;
    let list = match sets {
        Some(sets) => list.with(sets)?,
        None => list,
    };
    let bodies = mlx::bodies_of(&path);
    let body = match body {
        Some(b) if bodies.contains(&b) => b,
        Some(_) => {
            return Err(refuse(
                "This set list is not that body's: pick one of its own",
            ));
        }
        None => *bodies.first().ok_or_else(|| {
            refuse("No body's profile has this file's name, so its sets are drawn on none")
        })?,
    };
    let mut tables = |p: &str| client_table(state, &archive, archive_id, p);
    let drawn = mlx::on_body(&list, set, &body, &mut tables)
        .map_err(|e| refuse(format!("Not drawn: {e}.")))?;
    let mut target = resolve(
        state,
        &archive,
        archive_id,
        &Wanted::Own {
            drawn,
            kind: "armour",
        },
        &mut tables,
    )?;
    let id = list.sets().get(set).map_or(0, |s| s.id);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    target.title = format!("{name} set {id}");
    target.notes.insert(0, NO_READER.to_owned());
    target.bodies = bodies;
    Ok(target)
}

/// Saves `sets` (every set the file has, changed or not, then new ones) into the `.MLX` at `entry` as one Replace of
/// the client's change list. `seen`: the index the page's client view shows; `base`: the SHA-256 the page read.
#[tauri::command]
pub async fn legacy_mlx_save(
    app: AppHandle,
    archive_id: u64,
    seen: String,
    entry: usize,
    base: String,
    sets: Vec<Set>,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        mlx_save(state, archive_id, &seen, entry, &base, &sets)
    })
    .await
}

/// [`legacy_mlx_save`] on the app state. Refused, nothing is staged.
pub(crate) fn mlx_save(
    state: &AppState,
    archive_id: u64,
    seen: &str,
    entry: usize,
    base: &str,
    sets: &[Set],
) -> CommandResult<ClientChanges> {
    let archive = changes::client_seen(state, archive_id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, archive_id, seen)?;
    let was = bytes_now(state, archive_id, entry)?;
    let title = archive.pack.display_name(entry);
    if hex::encode(sha256(&was)) != base {
        return Err(refuse(format!(
            "{title} is not the file this page read any more (the change list replaced it or took a replacement back). \
             Nothing was saved: open it again and make the change there."
        )));
    }
    let list = SetList::read(&was)?.ok_or_else(|| {
        refuse(format!(
            "{title} is 0 bytes: its form is not known, so no set is added to it"
        ))
    })?;
    let bytes = list.with(sets)?.write();
    if bytes == was {
        return Err(refuse(format!(
            "{title} holds these sets already: nothing was added to the change list."
        )));
    }
    super::own_format::replace_in_list(&work, &archive, archive_id, entry, &bytes)
}

/// The rows and sets of the client `archive_id` naming its file `path` (`<folder>\3DC\<name>`, `\3DO\` or `\DDS\`).
#[tauri::command]
pub async fn legacy_file_users(
    app: AppHandle,
    archive_id: u64,
    path: String,
) -> CommandResult<Vec<Users>> {
    on_state(&app, move |state| {
        let archive = state.archive(archive_id)?;
        users_of(state, &archive, archive_id, &path, &mut HashMap::new())
    })
    .await
}

/// A file of the client naming another: its path, and its rows (or an `.MLX`'s sets) naming it, each with the place in
/// its name list (an `.MLX` part's place in its set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Users {
    pub file: String,
    pub sets: bool,
    pub rows: Vec<(usize, usize)>,
    pub words: String,
    /// The rows name a texture whose colour mask the file is ([`uses::mask_of`]), not the file itself.
    #[serde(skip)]
    pub mask: bool,
}

/// The tables [`users_of`] has read, by entry: a `.MON` row names up to 29 files, each looked for in the same lists.
pub(crate) type ReadLists = HashMap<usize, Result<Option<Arc<TableDocument>>, String>>;

/// What names `path` in the client: the `.MLT`, `.ITM` and `.MON` lists and `.MLX` set lists (a clip: the `.MON` and
/// `.ALT`) in the folder its kind's folder is in (a mesh of `Character\Human\3DC` is named from `Character\Human`), each
/// read as the change list has it, an open table as it is now; `read` keeps them for the row's next file. A list renamed in the change list is named by its new name, one it deletes is left out; one that is
/// new in it, or does not read, is named with no rows, as not looked at.
pub(crate) fn users_of(
    state: &AppState,
    archive: &std::sync::Arc<OpenArchive>,
    archive_id: u64,
    path: &str,
    read: &mut ReadLists,
) -> CommandResult<Vec<Users>> {
    let work = changes::work_of(state, archive)?;
    let list = {
        let _held = changes::hold(&work)?;
        changes::current(archive, &work)?
    };
    users_by(state, archive, archive_id, path, read, (&list, None))
}

/// [`users_of`] by the change list `list`, looking through the lists of the extension `only` when given.
pub(super) fn users_by(
    state: &AppState,
    archive: &std::sync::Arc<OpenArchive>,
    archive_id: u64,
    path: &str,
    read: &mut ReadLists,
    (list, only): (&changes::ChangeList, Option<&str>),
) -> CommandResult<Vec<Users>> {
    let path = in_client(path);
    let (folder, name, kind) = uses::named_from(path)
        .ok_or_else(|| refuse(format!("{path} is in no 3DC, 3DO, DDS or ANI folder")))?;
    let mut names = vec![name];
    let lists: &[&str] = match kind {
        // A `.MON`'s clips are never in ANI6.
        Kind::Clip if uses::in_ani6(path) => &["alt"],
        Kind::Clip => &["mon", "alt"],
        Kind::Mesh | Kind::Texture => &["mlt", "itm", "mlx", "mon"],
    };
    let index = archive.pack.client().index();
    let of_folder = |p: &str| {
        let ext = p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        p.rsplit_once('\\')
            .is_some_and(|(f, _)| f.eq_ignore_ascii_case(&folder))
            && lists.contains(&ext.as_str())
            && only.is_none_or(|o| o == ext)
    };
    // shortcut: a folder renamed or deleted in the change list is not followed; upgrade if "Used by" must see it.
    let (mut renamed, mut deleted, mut added) = (Vec::new(), Vec::new(), Vec::new());
    for staged in &list.changes {
        match &staged.change {
            Change::RenameFile { entry, name, .. } => renamed.push((*entry, decode_ansi(name))),
            Change::DeleteFile { entry, .. } => deleted.push(*entry),
            Change::Add { path, .. } => added.push(in_client(&decode_ansi(path)).to_owned()),
            _ => {}
        }
    }
    // A file renamed in the change list is named by its old name and its new one; a path held twice by each copy's.
    for staged in &list.changes {
        if let Change::RenameFile {
            path: was, name, ..
        } = &staged.change
        {
            let was = in_client(&decode_ansi(was)).to_owned();
            let now = match was.rsplit_once('\\') {
                Some((folder, _)) => format!("{folder}\\{}", decode_ansi(name)),
                None => decode_ansi(name),
            };
            if was.eq_ignore_ascii_case(path) || now.eq_ignore_ascii_case(path) {
                for p in [&was, &now] {
                    let name = p.rsplit('\\').next().unwrap_or(p);
                    // A set list answers once for each name: one in two cases would count its sets twice.
                    if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                        names.push(name.to_owned());
                    }
                }
            }
        }
    }
    let mut files: Vec<(usize, String)> = (index.files().iter().enumerate())
        .map(|(entry, (p, _))| (entry, in_client(&decode_ansi(p)).to_owned()))
        .filter(|(entry, p)| of_folder(p) && !deleted.contains(entry))
        .collect();
    files.sort_by(|a, b| a.1.cmp(&b.1));
    let mut out = Vec::new();
    for (entry, file) in files {
        let sets = file.to_ascii_lowercase().ends_with(".mlx");
        let mut masked = Vec::new();
        let rows: Result<Vec<(usize, usize)>, String> = if sets {
            SetList::read(&bytes_now(state, archive_id, entry)?)
                .map(|list| {
                    (list.iter())
                        .flat_map(|l| {
                            names
                                .iter()
                                .flat_map(|n| l.naming(kind == Kind::Texture, n))
                        })
                        .map(|(s, p)| (s as usize, p))
                        .collect()
                })
                .map_err(|e| e.to_string())
        } else {
            let table = read
                .entry(entry)
                .or_insert_with(|| client_table(state, archive, archive_id, &file));
            match table {
                Ok(Some(doc)) => {
                    let rows = uses::rows_naming(&file, &doc.schema, &doc.root, kind, &names);
                    if kind == Kind::Texture && rows.is_ok() && ani6::episode8(archive) {
                        masked = uses::rows_masked_by(&file, &doc.schema, &doc.root, &names)?;
                    }
                    rows.map_err(|e| e.to_string())
                }
                Ok(None) => Err("not found".to_owned()),
                Err(e) => Err((e
                    .strip_prefix(&format!("{file} does not read: "))
                    .unwrap_or(e))
                .to_owned()),
            }
        };
        // The words name it as the change list does; `file` stays the client's path.
        let shown = match renamed.iter().rev().find(|(at, _)| *at == entry) {
            Some((_, new)) => new.as_str(),
            None => file.rsplit('\\').next().unwrap_or(&file),
        };
        if !masked.is_empty() {
            masked.dedup_by_key(|(row, _)| *row);
            out.push(Users {
                words: mask_words(shown, &masked),
                file: file.clone(),
                sets,
                rows: masked,
                mask: true,
            });
        }
        match rows {
            Ok(rows) if rows.is_empty() => {}
            Ok(rows) => out.push(Users {
                words: words(shown, &rows, sets),
                file,
                sets,
                rows,
                mask: false,
            }),
            Err(why) => out.push(Users {
                words: format!("{shown} does not read ({why}): not looked at"),
                file,
                sets,
                rows: Vec::new(),
                mask: false,
            }),
        }
    }
    for file in added.into_iter().filter(|p| of_folder(p)) {
        out.push(Users {
            words: format!(
                "{} is new in the change list: not looked at until the list is saved",
                file.rsplit('\\').next().unwrap_or(&file)
            ),
            sets: file.to_ascii_lowercase().ends_with(".mlx"),
            file,
            rows: Vec::new(),
            mask: false,
        });
    }
    Ok(out)
}

/// [`words`] for rows whose texture has the file as its colour mask.
pub(super) fn mask_words(file: &str, rows: &[(usize, usize)]) -> String {
    let whose = if rows.len() == 1 { "its" } else { "their" };
    let rows = words(file, rows, false);
    format!("{rows} (as the colour mask of {whose} texture)")
}

/// "humf_upper.MLT rows 0, 3" or "humf.MLX sets 2 (lower), 7 (lower)", the first twenty.
pub(super) fn words(file: &str, rows: &[(usize, usize)], sets: bool) -> String {
    let mut rows = rows.to_vec();
    if !sets {
        rows.dedup_by_key(|(row, _)| *row); // a .MON row names one texture for several parts
    }
    let name = file.rsplit('\\').next().unwrap_or(file);
    let each: Vec<String> = (rows.iter().take(20))
        .map(|&(r, p)| match sets {
            true => format!("{r} ({})", PARTS[p.min(3)]),
            false => r.to_string(),
        })
        .collect();
    let more = match rows.len() {
        n if n > 20 => format!(" and {} more", n - 20),
        _ => String::new(),
    };
    let kind = match (sets, rows.len()) {
        (true, 1) => "set",
        (true, _) => "sets",
        (false, 1) => "row",
        (false, _) => "rows",
    };
    format!("{name} {kind} {}{more}", each.join(", "))
}

#[cfg(test)]
#[path = "convert_tests.rs"]
pub(in crate::legacy) mod tests;
