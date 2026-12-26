//! A scene linked to a row of a client: what the game gets of the scene ([`super::scene_doc::exported`]) takes the
//! place of the mesh file the row's list record names, and the scene's picture that of the record's picture, as one
//! change of the client's change list that one Undo there takes back.
//!
//! **Nothing is guessed.** A row is linked only where the client's game finds its files through a list record the
//! studio reads: a weapon or a shield (an item's row, through its record of `Item\NN.ITM`), a monster (through its
//! record of `Monster\Monster.MON`), or a row of the client's own `.ITM` or `.MON`. Any other row is refused in
//! words ([`ONLY`]).
//!
//! **No record is written.** The files go under the names the record has already: a file the client has is replaced,
//! one it lacks is added. So at no moment does a record name a file that is not there because of a link, whatever
//! stops in the middle. A row gets a record and files of its own with "its own look" of a clone (`clone_skin.rs`),
//! and is linked after that.
//!
//! **Looked at first** ([`link`] without `base`): the client, the list file and the record, each file's path and
//! whether it is replaced or added, who else draws it, what the change list holds for it already, and what stops
//! the link when something does. The change gives the `base` of that look back: the scene, the row, the record or a
//! file of the client that is another by then refuses it, and nothing changes.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::edit::Kind;
use studio_formats::edit::file::{counts, reader_of};
use studio_formats::legacy::looks::{self, Drawn, MONSTER_MODELS, Wanted, in_client};
use studio_formats::legacy::{Reader, ani};
use studio_formats::scene::join::{Fate, Seen};
use studio_formats::tables::Path as ListPath;
use studio_formats::tables::looks::ItemLook;
use studio_formats::texture::import::read_image;
use studio_formats::texture::legacy_write::{self, Own};
use tauri::AppHandle;

use super::changes::{self, ClientChanges};
use super::glb::Old;
use super::glb_replace::{self, Made};
use super::rebase::added_copy;
use super::route::bytes_now;
use super::scene_doc;
use crate::commands::legacy_stage::{client, client_table, wanted};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::file_io::read_source;
use crate::legacy::row_files::entry_now;
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// What is said of a row the link does not take.
const ONLY: &str = "A scene is linked to a weapon or a shield, to a monster, or to a row of a client's own .ITM or \
                    .MON: those are the rows whose files the studio finds through a list record. This row is none of \
                    them. Nothing was changed.";

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// The row a scene is linked to, and how.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkTo {
    pub table_id: u64,
    pub list: ListPath,
    pub row: usize,
    /// Which mesh of the record the scene takes the place of, when the record has several.
    pub part: Option<usize>,
    /// The scene's picture takes the place of the record's picture too.
    pub picture: bool,
}

/// One mesh the record draws.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPart {
    pub mesh: String,
    /// The client has the file, in its archive or its change list.
    pub held: bool,
    pub texture: Option<String>,
    /// The game reads it as the kind of file the scene is exported as.
    pub fits: bool,
}

/// One file the link writes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkFile {
    pub path: String,
    /// `mesh` or `picture`.
    pub what: &'static str,
    /// The client has no file there yet.
    pub added: bool,
    pub size: u64,
}

/// What a link changes, or on a look would.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneLinked {
    /// The client's folder.
    pub client: String,
    /// The list file whose record names the files, by its path in the client, and the record's number there.
    pub list: String,
    pub record: usize,
    pub parts: Vec<LinkPart>,
    /// The mesh the scene takes the place of; none: it has to be chosen.
    pub part: Option<usize>,
    pub files: Vec<LinkFile>,
    pub notes: Vec<String>,
    /// Why the scene cannot be linked as asked. Empty: it can.
    pub stops: Vec<String>,
    /// What it was made from, which the change itself must find again.
    pub base: String,
    /// The change list after the change; none on a look.
    pub changes: Option<ClientChanges>,
}

/// Looks at the link of the scene `doc_id` to the row `to` of a client whose index the page shows as `seen`; with
/// the `base` that look gave, makes it.
#[tauri::command]
pub async fn scene_link(
    app: AppHandle,
    doc_id: u64,
    to: LinkTo,
    seen: String,
    base: Option<String>,
) -> CommandResult<SceneLinked> {
    on_state(&app, move |state| {
        link(state, doc_id, &to, &seen, base.as_deref())
    })
    .await
}

/// The record a row's files are found through.
struct Target {
    id: u64,
    archive: Arc<OpenArchive>,
    list: String,
    record: usize,
    drawn: Drawn,
}

fn target(state: &AppState, to: &LinkTo) -> CommandResult<Target> {
    let (id, asked, _) = wanted(state, to.table_id, &to.list, to.row, &[])?;
    let archive = client(state, id)?;
    let asked = asked.map_err(|why| {
        refuse(format!(
            "This row has no model: {why}. Nothing was changed."
        ))
    })?;
    let (list, record) = match &asked {
        Wanted::Weapon { table, record } => (table.clone(), *record as usize),
        Wanted::Look {
            look: ItemLook::Monster { model, pet: false },
            ..
        } => (MONSTER_MODELS.to_owned(), *model),
        Wanted::Own { .. } => {
            let title = with_doc(state, to.table_id, |d| Ok(d.title.clone()))?;
            (in_client(&title).to_owned(), to.row)
        }
        _ => return Err(refuse(ONLY)),
    };
    let mut tables = |path: &str| client_table(state, &archive, id, path);
    let drawn = looks::drawn(&asked, &mut tables).map_err(|why| {
        refuse(format!(
            "This row has no model: {why}. Nothing was changed."
        ))
    })?;
    if drawn.worn || drawn.parts.is_empty() {
        return Err(refuse(ONLY));
    }
    Ok(Target {
        id,
        archive,
        list,
        record,
        drawn,
    })
}

/// A link looked at: what it shows, the files it writes and what it read of the client.
struct Plan {
    shown: SceneLinked,
    files: Vec<Made>,
    /// What [`SceneLinked::base`] is the digest of.
    from: Vec<u8>,
    /// The client's files it was made from, each with its digest; none: the client has no such file.
    read: Vec<(String, Option<[u8; 32]>)>,
}

fn old(state: &AppState, target: &Target, path: &str) -> CommandResult<Old> {
    Ok(match entry_now(state, &target.archive, path) {
        Some(at) => Some((Some(at), bytes_now(state, target.id, at)?)),
        None => added_copy(state, target.id, path)
            .map(|source| read_source(&source))
            .transpose()?
            .map(|bytes| (None, bytes)),
    })
}

impl Plan {
    fn new(target: &Target, to: &LinkTo, scene: &[u8]) -> Self {
        let folder = target.archive.pack.path().parent();
        let mut from = sha256(scene).to_vec();
        // The client itself: a look made for one client is none for another that has the same paths and files.
        from.extend(target.archive.canonical.to_string_lossy().as_bytes());
        from.extend(to.table_id.to_le_bytes());
        from.extend(target.list.as_bytes());
        from.extend((target.record as u64).to_le_bytes());
        from.extend((to.part.map_or(u64::MAX, |p| p as u64)).to_le_bytes());
        from.push(u8::from(to.picture));
        Self {
            shown: SceneLinked {
                client: folder.map(crate::file_io::shown).unwrap_or_default(),
                list: target.list.clone(),
                record: target.record,
                parts: Vec::new(),
                part: None,
                files: Vec::new(),
                notes: Vec::new(),
                stops: Vec::new(),
                base: String::new(),
                changes: None,
            },
            files: Vec::new(),
            from,
            read: Vec::new(),
        }
    }

    /// The client's file at `path`, kept in mind for the base.
    fn old(&mut self, state: &AppState, target: &Target, path: &str) -> CommandResult<Old> {
        let old = old(state, target, path)?;
        let digest = old.as_ref().map(|(_, bytes)| sha256(bytes));
        self.from.extend(path.as_bytes());
        self.from.extend(digest.unwrap_or_default());
        self.read.push((path.to_owned(), digest));
        Ok(old)
    }

    /// The file `bytes` at `path`, unless the client has it so already.
    fn write(&mut self, path: &str, what: &'static str, old: &Old, bytes: Vec<u8>) {
        if old.as_ref().is_some_and(|(_, was)| *was == bytes) {
            self.shown.notes.push(format!(
                "{path} is in the client as the scene gives it: it does not change."
            ));
            return;
        }
        self.from.extend(sha256(&bytes));
        self.shown.files.push(LinkFile {
            path: path.to_owned(),
            what,
            added: old.is_none(),
            size: bytes.len() as u64,
        });
        self.files.push(Made {
            path: path.to_owned(),
            entry: old.as_ref().and_then(|(entry, _)| *entry),
            bytes,
        });
    }

    fn stop(&mut self, why: String) {
        self.shown.stops.push(why);
    }

    /// Whether the client's files are still those it was made from.
    fn still(&self, state: &AppState, target: &Target) -> CommandResult<bool> {
        for (path, was) in &self.read {
            let now = old(state, target, path)?.map(|(_, bytes)| sha256(&bytes));
            if now != *was {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn kind_words(reader: Reader) -> &'static str {
    match reader {
        Reader::Item => "an item mesh (.3DO)",
        Reader::Character => "a character mesh (.3DC)",
        Reader::Cloth => "a cloak's cloth",
        Reader::Static => "a static model (.SMOD)",
        Reader::Morph => "a vertex-frame model (.VANI)",
        Reader::Dungeon => "a dungeon (.DG)",
    }
}

/// The mesh of the scene in place of the record's mesh `at`. `false`: something stops it, which is said.
fn mesh(
    plan: &mut Plan,
    state: &AppState,
    target: &Target,
    at: usize,
    (kind, bytes): (Kind, &[u8]),
) -> CommandResult<bool> {
    let Some(part) = target.drawn.parts.get(at) else {
        return Err(refuse(
            "The record has no such mesh any more: look at the link again. Nothing was changed.",
        ));
    };
    let path = &part.mesh;
    if part.reader != reader_of(kind) {
        plan.stop(format!(
            "The game reads {path} as {}, and the scene is exported as {}: one does not take the place of the \
             other.",
            kind_words(part.reader),
            kind_words(reader_of(kind))
        ));
        return Ok(false);
    }
    let was = plan.old(state, target, path)?;
    if let Some((_, was)) = &was
        && !was.is_empty()
        && let Err(e) = counts(kind, was)
    {
        plan.stop(format!(
            "{path} is no {} the studio reads ({e}), so it is not replaced: the record may name it by mistake.",
            &kind_words(part.reader)[2..]
        ));
        return Ok(false);
    }
    if kind == Kind::Character {
        let needed = counts(kind, bytes)?.bones;
        for clip in &target.drawn.clips {
            let Some((_, moved)) = plan.old(state, target, clip)? else {
                continue;
            };
            let bones = ani::bones(&moved, moved.len())?;
            if bones < needed {
                plan.stop(format!(
                    "{clip} moves {bones} bones and the scene's mesh follows {needed}: the game draws no model \
                     whose clip has fewer bones than its mesh."
                ));
                return Ok(false);
            }
        }
    }
    plan.write(path, "mesh", &was, bytes.to_vec());
    Ok(true)
}

/// The kind of picture file a path of the client is, by its ending.
fn picture_kind(path: &str) -> Option<Own> {
    let ending = path.rsplit_once('.')?.1.to_ascii_lowercase();
    match ending.as_str() {
        "dds" => Some(Own::Dds),
        "tga" => Some(Own::Tga),
        _ => None,
    }
}

/// The scene's picture in place of the record's, when it was asked for; what stays as it is, in words, when not.
fn picture(
    plan: &mut Plan,
    state: &AppState,
    target: &Target,
    (doc_id, at, to, seen): (u64, usize, &LinkTo, &Seen),
) -> CommandResult<()> {
    let texture = target.drawn.parts.get(at).and_then(|p| p.texture.clone());
    let (path, reference) = match (to.picture, seen.picture, texture) {
        (true, Some(reference), Some(path)) => (path, reference),
        (true, Some(_), None) => {
            plan.stop(format!(
                "Record {} of {} names no picture, so the game draws its mesh white and the scene's picture has no \
                 place: name one in the record first, or link without the picture.",
                target.record, target.list
            ));
            return Ok(());
        }
        (true, None, kept) => {
            let kept = kept.map_or_else(
                || "the record names none".to_owned(),
                |p| format!("{p} stays as it is"),
            );
            plan.shown.notes.push(format!(
                "The objects that go into the file name no picture: {kept}."
            ));
            return Ok(());
        }
        (false, _, Some(path)) => {
            plan.shown.notes.push(format!(
                "{path} stays as it is: the picture was not asked for."
            ));
            return Ok(());
        }
        (false, _, None) => {
            plan.shown
                .notes
                .push("The record names no picture: the game draws the mesh white.".to_owned());
            return Ok(());
        }
    };
    let (name, raw, same) = match scene_doc::ref_bytes_named(state, doc_id, reference) {
        Ok(found) => found,
        Err(e) => {
            plan.stop(format!("The scene's picture was not read: {}", e.message));
            return Ok(());
        }
    };
    plan.from.extend(sha256(&raw));
    if !same {
        // The scene names a picture by where it is and by what it was: another file at that place is not it, and
        // does not go into a client as if the scene had been drawn with it.
        plan.stop(format!(
            "{name} is not the picture the scene named any more: the file was changed or replaced outside the \
             studio. Name the picture again under Pictures (that takes the file as it is now), or link without \
             the picture."
        ));
        return Ok(());
    }
    let ending = name.rsplit_once('.').map_or("", |(_, e)| e);
    let image = match read_image(&raw, ending) {
        Ok(image) => image,
        Err(e) => {
            plan.stop(format!("{name} is no picture the studio reads: {e}."));
            return Ok(());
        }
    };
    let was = plan.old(state, target, &path)?;
    let written = match &was {
        Some((_, base)) if !base.is_empty() => legacy_write::write_with(base, &image, None),
        _ => match picture_kind(&path) {
            Some(kind) => legacy_write::write_new(kind, &image),
            None => {
                plan.stop(format!(
                    "{path} is not in the client and is no .dds or .tga: the studio does not know what kind of \
                     picture to make there."
                ));
                return Ok(());
            }
        },
    };
    match written {
        Ok(written) => {
            plan.shown
                .notes
                .extend(written.notes.iter().map(|n| format!("{path}: {n}")));
            plan.write(&path, "picture", &was, written.bytes);
        }
        Err(e) => plan.stop(format!("{name} was not written as {path}: {e}.")),
    }
    Ok(())
}

/// The link looked at. Nothing is written.
fn plan(state: &AppState, doc_id: u64, to: &LinkTo, target: &Target) -> CommandResult<Plan> {
    let (kind, bytes, seen) = scene_doc::exported(state, doc_id)?;
    let mut plan = Plan::new(target, to, &bytes);
    plan.shown.parts = (target.drawn.parts.iter())
        .map(|p| {
            Ok(LinkPart {
                mesh: p.mesh.clone(),
                held: old(state, target, &p.mesh)?.is_some(),
                texture: p.texture.clone(),
                fits: p.reader == reader_of(kind),
            })
        })
        .collect::<CommandResult<_>>()?;
    let left_out = (seen.parts.iter())
        .filter(|p| p.fate == Fate::LeftOut)
        .map(|p| p.name.as_str())
        .collect::<Vec<_>>();
    if !left_out.is_empty() {
        plan.shown.notes.push(format!(
            "Left out of the file, as the scene marks them: {}.",
            left_out.join(", ")
        ));
    }
    plan.shown.notes.extend(seen.notes.iter().cloned());
    let at = match (to.part, target.drawn.parts.len()) {
        (Some(at), _) => at,
        (None, 1) => 0,
        (None, n) => {
            plan.stop(format!(
                "Record {} of {} draws {n} meshes: choose the one the scene takes the place of.",
                target.record, target.list
            ));
            plan.shown.base = hex::encode(sha256(&plan.from));
            return Ok(plan);
        }
    };
    plan.shown.part = Some(at);
    if mesh(&mut plan, state, target, at, (kind, &bytes))? {
        picture(&mut plan, state, target, (doc_id, at, to, &seen))?;
    }
    if !plan.shown.stops.is_empty() {
        plan.files.clear();
        plan.shown.files.clear();
    }
    plan.shown.base = hex::encode(sha256(&plan.from));
    Ok(plan)
}

/// [`scene_link`] on the app state. Refused, nothing changes: not the change list, not a file.
pub(crate) fn link(
    state: &AppState,
    doc_id: u64,
    to: &LinkTo,
    seen: &str,
    base: Option<&str>,
) -> CommandResult<SceneLinked> {
    let target = target(state, to)?;
    let archive = changes::client_seen(state, target.id, seen)?;
    // Read and checked before the change list is held.
    let mut plan = plan(state, doc_id, to, &target)?;
    let Some(base) = base else {
        if !plan.files.is_empty() {
            let told =
                glb_replace::told(state, (&target.archive, target.id), &archive, &plan.files)?;
            plan.shown.notes.extend(told);
        }
        return Ok(plan.shown);
    };
    if !plan.shown.stops.is_empty() {
        return Err(refuse(format!(
            "The scene is not linked: {} Nothing was changed.",
            plan.shown.stops.join(" ")
        )));
    }
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, target.id, seen)?;
    if plan.shown.base != base || !plan.still(state, &target)? {
        return Err(refuse(
            "The scene, the row or one of the client's files changed since the link was looked at: nothing was \
             changed. Look at it again.",
        ));
    }
    if plan.files.is_empty() {
        return Err(refuse(
            "The client has these files as the scene gives them: there is nothing to change.",
        ));
    }
    let client = glb_replace::stage(&work, &archive, target.id, &plan.files)?;
    tracing::info!(
        "a scene linked to a row of an old client: {} files",
        plan.files.len()
    );
    plan.shown.changes = Some(client);
    Ok(plan.shown)
}

#[cfg(test)]
#[path = "scene_link_tests.rs"]
mod tests;
