//! "Replace from GLB" in an old client (plan 2026-12-15, T15): the files of a row, a mesh or a clip ([`Shape`]) made from
//! a `.glb`, or from a `.gltf`, an `.fbx` or an `.obj` read as one ([`super::model_source`]), as one change of the client's change list, which one Undo takes back. The `.glb` may come from anyone: it is
//! read only below [`MAX_GLB`], by the studio's own reader, which opens no other file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::file_name::{encode_ansi, fold, name_problem};
use studio_formats::legacy::looks::Part;
use studio_formats::legacy::{Reader, ani, convert, read};
use studio_formats::model::anim::Track;
use studio_formats::model::glb::to_original::{self, Original};
use studio_formats::model::glb::{GlbClip, GlbKind};
use studio_formats::sah::Sah;
use tauri::AppHandle;

use super::changes::{self, Change, ClientChanges, Imported, Which};
use super::convert::{ReadLists, users_of};
use super::file_format::{Kind, has_form};
use super::glb::{Of, Old, Shape, extension, frames, no_frames, read_clip, refuse};
use super::hold::part_of;
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// The largest `.glb` read: what it decodes to may take 64 MiB, and its maps the game does not read here come on top.
const MAX_GLB: u64 = 128 * 1024 * 1024;

/// How a file that does not read is made anew.
const MEND: &str = "If this file is damaged, delete or rename it, press Save, and replace again: the studio then adds it \
                    anew.";

/// What a replacement did, or on a dry run would do.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbReplaced {
    /// The files that change, by their paths in the client.
    pub files: Vec<String>,
    pub lost: Vec<String>,
    pub filled: Vec<String>,
    pub notes: Vec<String>,
    /// No mesh of the client has three weights a vertex (444), so the meshes got one (333).
    pub narrow: bool,
    /// What it was made from, which the change itself must find again.
    pub base: String,
    /// The change list after the change; none on a dry run.
    pub client: Option<ClientChanges>,
}

/// An item mesh (`.3DO`) made from a model file, for the mesh's own document ([`super::mesh_doc`]): its bytes and what
/// is said of them. Nothing is written and no list is touched.
pub(super) struct ItemMesh {
    pub bytes: Vec<u8>,
    /// What the file is, and what of it the mesh does not hold.
    pub notes: Vec<String>,
}

/// The item mesh the model file `source` gives: a `.glb` as it is, an `.fbx` read in the jailed child, a `.gltf` or an
/// `.obj` ([`super::model_source`]), with the same limits and the same reader as a replacement in the change list.
/// `title`: the client's file it stands for, for the words. Its picture is not taken: a `.3DO` names none.
pub(super) fn item_mesh(state: &AppState, title: &str, source: &Path) -> CommandResult<ItemMesh> {
    let super::model_source::Source { glb, mut notes } =
        super::model_source::read(state, source, MAX_GLB)?;
    let made = to_original::read(&glb, GlbKind::Item, Some(1), None)?;
    let [part] = &made.parts[..] else {
        return Err(refuse(format!(
            "The model file gives {} parts and {title} is one mesh: nothing was replaced.",
            made.parts.len()
        )));
    };
    if made.packed {
        return Err(refuse(format!(
            "The model file draws its meshes with several pictures. As one .3DO they share one packed picture, and the \
             mesh's UVs are places in that picture, which this step does not take: {title} would be drawn with a \
             picture that does not fit. Replace from the model file in the row that draws {title}: there the mesh and \
             the packed picture change together."
        )));
    }
    notes.extend(made.lost.iter().cloned());
    if !part.is_white() {
        notes.push(format!(
            "The picture of {}: a .3DO names no texture, so it is not taken here. Replace from the model file in the \
             row that draws {title} to bring its picture too.",
            part.materials
        ));
    }
    Ok(ItemMesh {
        bytes: part.mesh.clone(),
        notes,
    })
}

/// The files of `of` made from the `.glb` `source`, as one change of the change list. `seen`: the index the view shows;
/// `three`: meshes with three weights even when the client has none of its own. Without `base`, a dry run: nothing
/// changes; with the one it gave, refused when anything it was made from is another by now.
#[tauri::command]
pub async fn legacy_glb_replace(
    app: AppHandle,
    of: Of,
    seen: String,
    source: PathBuf,
    three: bool,
    base: Option<String>,
) -> CommandResult<GlbReplaced> {
    on_state(&app, move |state| {
        replace(state, &of, &seen, &source, three, base.as_deref())
    })
    .await
}

/// One file of the client to write: its path, the entry it replaces (none: a new file) and its bytes.
pub(super) struct Made {
    pub(super) path: String,
    pub(super) entry: Option<usize>,
    pub(super) bytes: Vec<u8>,
}

/// What a `.glb` makes of a [`Shape`]'s files.
#[derive(Default)]
struct Plan {
    files: Vec<Made>,
    lost: Vec<String>,
    filled: Vec<String>,
    notes: Vec<String>,
    narrow: bool,
    /// Digests of the .glb and of what the user chose.
    from: Vec<u8>,
    /// The client's files it was made from, each with its digest; none: the client has no such file.
    read: Vec<(String, Option<[u8; 32]>)>,
}

/// Where the files are read from.
struct Place<'a> {
    state: &'a AppState,
    shape: &'a Shape,
    three: bool,
}

/// [`legacy_glb_replace`] on the app state. Refused, nothing changes: no file, no row, not the change list.
pub(crate) fn replace(
    state: &AppState,
    of: &Of,
    seen: &str,
    source: &Path,
    three: bool,
    base: Option<&str>,
) -> CommandResult<GlbReplaced> {
    let shape = of.shape(state)?;
    let archive = changes::client_seen(state, shape.id, seen)?;
    let place = Place {
        state,
        shape: &shape,
        three,
    };
    // Read and checked before the change list is held: a large .glb takes its time.
    let mut plan = plan(&place, source)?;
    let Some(base) = base else {
        plan.notes.splice(0..0, shape.notes.iter().cloned());
        let told = told(state, (&shape.archive, shape.id), &archive, &plan.files)?;
        plan.notes.extend(told);
        return Ok(shown(plan, None));
    };
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, shape.id, seen)?;
    if plan.base() != base || !plan.still(&place)? {
        return Err(refuse(
            "The .glb, the row or one of the client's files changed since it was checked: nothing was changed. Check \
             it again.",
        ));
    }
    if plan.files.is_empty() {
        return Err(refuse(
            "The .glb gives the files as they are: there is nothing to change",
        ));
    }
    let client = stage(&work, &archive, shape.id, &plan.files)?;
    tracing::info!(
        "files of an old client replaced from a .glb: {}",
        plan.files.len()
    );
    Ok(shown(plan, Some(client)))
}

fn shown(plan: Plan, client: Option<ClientChanges>) -> GlbReplaced {
    GlbReplaced {
        base: plan.base(),
        files: plan.files.into_iter().map(|f| f.path).collect(),
        lost: plan.lost,
        filled: plan.filled,
        notes: plan.notes,
        narrow: plan.narrow,
        client,
    }
}

/// The files of the place's shape made from the `.glb` `source`. Nothing is written.
fn plan(place: &Place, source: &Path) -> CommandResult<Plan> {
    let Place {
        state,
        shape,
        three,
    } = *place;
    // An .fbx is read as the .glb the studio makes of it: the digest is of that, so a picture beside the .fbx that
    // changed since the check is a change too.
    let super::model_source::Source { glb, notes } =
        super::model_source::read(state, source, MAX_GLB)?;
    let mut plan = Plan {
        notes,
        ..Plan::default()
    };
    plan.from.extend(sha256(&glb));
    plan.from.push(u8::from(three));
    let body = match &shape.idle {
        Some(path) => (plan.old(place, path)?)
            .map(|(_, bytes)| read_clip(path, &bytes))
            .transpose()?,
        None => None,
    };
    let made = to_original::read(&glb, shape.kind, Some(shape.parts.len()), body.as_ref())?;
    plan.lost.extend(made.lost.iter().cloned());
    for (part, to) in made.parts.iter().zip(&shape.parts) {
        plan.mesh(place, part, to)?;
        plan.picture(place, part, to)?;
    }
    plan.clips(place, &made)?;
    // A file that comes out as it is needs no change.
    let mut files = Vec::new();
    for file in std::mem::take(&mut plan.files) {
        let old = shape.bytes(state, &file.path)?;
        if old.is_none_or(|(_, old)| old != file.bytes) {
            files.push(file);
        }
    }
    plan.files = files;
    Ok(plan)
}

fn digest(old: &Old) -> Option<[u8; 32]> {
    old.as_ref().map(|(_, bytes)| sha256(bytes))
}

fn twice(path: &str) -> CommandError {
    refuse(format!(
        "Two parts of the row draw {path}, and the .glb has different ones for them: give each part its own file in the \
         row first. Nothing was changed."
    ))
}

impl Plan {
    /// The client's file at `path`, kept in mind for [`Plan::base`].
    fn old(&mut self, place: &Place, path: &str) -> CommandResult<Old> {
        let old = place.shape.bytes(place.state, path)?;
        self.read.push((path.to_owned(), digest(&old)));
        Ok(old)
    }

    /// [`Plan::old`] of a file it makes anew, and what `read` finds in it. Refused: one that holds something else, which
    /// the row may name by mistake. An empty one holds nothing to lose, and is told.
    fn held<T>(
        &mut self,
        place: &Place,
        path: &str,
        what: &str,
        read: impl FnOnce(&[u8]) -> studio_formats::Result<T>,
    ) -> CommandResult<(Old, Option<T>)> {
        let old = self.old(place, path)?;
        let was = match &old {
            Some((_, bytes)) if bytes.is_empty() => {
                self.notes
                    .push(format!("{path}: the file there is empty, and is filled now."));
                None
            }
            Some((_, bytes)) => Some(read(bytes).map_err(|e| {
                refuse(format!(
                    "{path} is no {what} the studio reads ({e}), so it is not replaced: the row may name it by mistake. \
                     Nothing was changed. {MEND}"
                ))
            })?),
            None => None,
        };
        Ok((old, was))
    }

    /// Whether the client's files are still those it was made from.
    fn still(&self, place: &Place) -> CommandResult<bool> {
        for (path, was) in &self.read {
            if digest(&place.shape.bytes(place.state, path)?) != *was {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What it was made from and what it makes: the second for what was read beside them, as the layouts of a
    /// picture.
    fn base(&self) -> String {
        let mut all = self.from.clone();
        for (path, digest) in &self.read {
            all.extend(path.as_bytes());
            all.extend(digest.unwrap_or_default());
        }
        for file in &self.files {
            all.extend(file.path.as_bytes());
            all.extend(sha256(&file.bytes));
        }
        let words = self.lost.iter().chain(&self.filled);
        words.for_each(|line| all.extend(line.as_bytes()));
        hex::encode(sha256(&all))
    }

    /// Adds `bytes` as the file at `path`; `false`, nothing added, when the plan has other bytes for it.
    fn put(&mut self, path: &str, entry: Option<usize>, bytes: Vec<u8>) -> bool {
        match (self.files.iter()).find(|f| f.path.eq_ignore_ascii_case(path)) {
            Some(known) => known.bytes == bytes,
            None => {
                self.files.push(Made {
                    path: path.to_owned(),
                    entry,
                    bytes,
                });
                true
            }
        }
    }

    fn mesh(&mut self, place: &Place, part: &to_original::Part, to: &Part) -> CommandResult<()> {
        let shape = place.shape;
        let (old, was) = self.held(place, &to.mesh, "mesh", |bytes| {
            read(to.reader, bytes, false, 0)
        })?;
        let mut bytes = part.mesh.clone();
        if to.reader == Reader::Item {
            let count = was.map_or(0, |w| frames(&w.model));
            self.lost.extend(no_frames(&to.mesh, count));
        } else {
            // By itself, its clips are not known: one that moves fewer bones makes the game draw nothing.
            let bones = was
                .and_then(|w| w.model.skeleton)
                .map_or(usize::MAX, |s| s.joints.len());
            if shape.kind == GlbKind::Entity && shape.clips.is_empty() && bones < part.bones {
                return Err(refuse(format!(
                    "The mesh of the .glb follows {} bones and {} has {bones}: its clips may not move the others. \
                     Replace it in its row of the .MON, with its clips.",
                    part.bones, to.mesh
                )));
            }
            let kind = Kind::Mesh(to.reader);
            if !place.three && !has_form(place.state, shape.id, &shape.archive, kind, "444")? {
                let made = convert::layout(to.reader, &bytes, 333)?;
                let notes = made.notes.iter().map(|n| format!("{}: {n}", to.mesh));
                self.lost.extend(notes);
                (bytes, self.narrow) = (made.bytes, true);
            }
        }
        match self.put(&to.mesh, old.and_then(|o| o.0), bytes) {
            true => Ok(()),
            false => Err(twice(&to.mesh)),
        }
    }

    fn picture(&mut self, place: &Place, part: &to_original::Part, to: &Part) -> CommandResult<()> {
        self.from.push(to.alpha);
        let Some(path) = &to.texture else {
            if !part.is_white() {
                self.lost.push(format!(
                    "The picture of {}: nothing here names a texture for {}",
                    part.materials, to.mesh
                ));
            }
            return Ok(());
        };
        if part.cuts_out && to.alpha != 0 {
            self.lost.push(format!(
                "The clear pixels of {}: the row does not cut them out, so they are drawn",
                part.materials
            ));
        }
        // What it holds is for [`to_original::picture`] to refuse.
        let (old, _) = self.held(place, path, "picture", |_| Ok(()))?;
        let held = old.as_ref().map(|(_, bytes)| &bytes[..]);
        let made = to_original::picture(part, to.alpha == 0, held, extension(path))
            .map_err(|e| refuse(format!("{path}: {e}. {MEND}")))?;
        let (entry, old) = old.unwrap_or_default();
        let bytes = match made {
            Some(made) => {
                let notes = made.notes.iter().map(|n| format!("{path}: {n}"));
                self.notes.extend(notes);
                made.bytes
            }
            None => old,
        };
        match self.put(path, entry, bytes) {
            true => Ok(()),
            false => Err(twice(path)),
        }
    }

    fn clips(&mut self, place: &Place, made: &Original) -> CommandResult<()> {
        let shape = place.shape;
        let needed = made.parts.iter().map(|p| p.bones).max().unwrap_or(0);
        for (name, path) in &shape.clips {
            let (old, was) = self.held(place, path, "clip", ani::read)?;
            let clip = match shape.kind {
                GlbKind::Clip => made.clips.first(),
                _ => made.clips.iter().find(|c| c.name == *name),
            };
            let bytes = self.clip(place, (name, path), clip, &old)?;
            let bones = ani::bones(&bytes, bytes.len())?;
            if bones < needed {
                return Err(refuse(format!(
                    "{path} moves {bones} bones and the .glb's mesh follows {needed}: the game draws no model whose \
                     clip has fewer bones than its mesh. Nothing was changed."
                )));
            }
            if let Some(was) = was {
                let whole = shape.kind == GlbKind::Clip;
                same_bones(path, &made.bones, &was.tracks, whole)?;
            }
            if !self.put(path, old.and_then(|o| o.0), bytes) {
                self.lost.push(format!(
                    "The clip \"{name}\": the row plays {path} for it too, which holds another clip of the .glb"
                ));
            }
        }
        if shape.kind == GlbKind::Entity {
            let named = |c: &&GlbClip| shape.clips.iter().any(|(name, _)| *name == c.name);
            let others = made.clips.iter().filter(|c| !named(c));
            let words =
                |c: &GlbClip| format!("The clip \"{}\": nothing here names a file for it", c.name);
            self.lost.extend(others.map(words));
        }
        Ok(())
    }

    /// The bytes of the clip `name` at `path`: the `.glb`'s, in the form of the old one, or the old one when the `.glb`
    /// has none.
    fn clip(
        &mut self,
        place: &Place,
        (name, path): (&str, &str),
        clip: Option<&GlbClip>,
        old: &Old,
    ) -> CommandResult<Vec<u8>> {
        let shape = place.shape;
        match (clip, old) {
            (Some(clip), old) => {
                let v2 = match old {
                    Some((_, bytes)) if !bytes.is_empty() => bytes.starts_with(b"ANI_V2"),
                    _ => has_form(place.state, shape.id, &shape.archive, Kind::Clip, "ani_v2")?,
                };
                to_original::clip(clip, v2).map_err(|e| refuse(format!("{path}: {e}")))
            }
            (None, Some((_, bytes))) if !bytes.is_empty() => {
                self.filled.push(format!(
                    "The clip \"{name}\": the .glb has none, so {path} stays as it is"
                ));
                Ok(bytes.clone())
            }
            (None, _) => Err(refuse(format!(
                "The .glb has no clip \"{name}\", and {path}, which the row names for it, is not in this client or empty. \
                 Nothing was changed."
            ))),
        }
    }
}

/// Refuses bones that do not hang as those of the client's clip `path` do; `whole`: fewer of them too, as the models
/// that play the clip would not be drawn.
fn same_bones(path: &str, is: &[Track], was: &[Track], whole: bool) -> CommandResult<()> {
    if let Some(bone) = is.iter().zip(was).position(|(a, b)| a.parent != b.parent) {
        return Err(refuse(format!(
            "Bone {bone} of the .glb hangs from another bone than in {path}: they are not the same skeleton. Nothing was \
             changed."
        )));
    }
    if whole && is.len() < was.len() {
        return Err(refuse(format!(
            "The .glb has {} bones and {path} moves {}: the models that play it would not be drawn. Nothing was \
             changed.",
            is.len(),
            was.len()
        )));
    }
    Ok(())
}

/// `files` as one change of the change list, which the caller holds. Refused, no copy stays and the list is as it was.
pub(super) fn stage(
    work: &Path,
    archive: &OpenArchive,
    id: u64,
    files: &[Made],
) -> CommandResult<ClientChanges> {
    let mut list = changes::current(archive, work)?;
    let index = archive.pack.client().index();
    let indexed = index.files();
    let (mut made, mut staged) = (Vec::new(), Vec::new());
    let written: CommandResult<()> = files.iter().try_for_each(|file| {
        let n = changes::reserve(&mut list);
        let copy = Imported {
            file: format!("{n}.copy"),
            size: file.bytes.len() as u64,
            sha256: hex::encode(sha256(&file.bytes)),
            from: None,
            sealed: false,
            opened: false,
            paired: None,
        };
        made.push(copy.file.clone());
        let change = match file.entry {
            Some(entry) => Change::Replace {
                entry,
                path: (indexed.get(entry).map(|(path, _)| path.clone()))
                    .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?,
                copy,
                which: Which::at(&indexed, entry),
            },
            None => {
                let path = new_path(index, &file.path)?;
                Change::Add { path, copy }
            }
        };
        write_atomically(&part_of(work, n), &file.bytes)?;
        staged.push((n, change));
        Ok(())
    });
    if let Err(e) = written {
        let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
        changes::remove_copies(work, &parts);
        return Err(e);
    }
    changes::commit_as(work, archive, id, list, staged, &made, true)
}

/// The path in `index` of a new file the client's lists name `path`; refused when the client cannot hold it.
pub(super) fn new_path(index: &Sah, path: &str) -> CommandResult<Vec<u8>> {
    let (folder, name) = path.rsplit_once('\\').unwrap_or(("", path));
    let folder = encode_ansi(folder)
        .ok_or_else(|| refuse(format!("{folder} is no folder of an old client")))?;
    let folder = changes::join(&changes::folder_path(index, 0)?, &folder);
    let full = changes::join(&folder, &changes::name_bytes(name)?);
    if name_problem(&full).is_some() {
        return Err(refuse(format!(
            "{path} cannot be a file of the client: a folder in it has a name Windows does not take, or it is longer than \
             240 characters. Nothing was changed."
        )));
    }
    changes::refuse_twin(index, &full, None, true)?;
    Ok(full)
}

/// What the user is told of `files` before they are written: who else draws them, and the changes of the list whose place
/// they take. Refused: a new file that cannot be written.
pub(super) fn told(
    state: &AppState,
    of: (&Arc<OpenArchive>, u64),
    archive: &OpenArchive,
    files: &[Made],
) -> CommandResult<Vec<String>> {
    let (mut out, mut read) = (Vec::new(), ReadLists::new());
    for file in files {
        let found = users_of(state, of.0, of.1, &file.path, &mut read);
        // A list that does not read, or is new in the change list, has no rows.
        let (users, unread): (Vec<_>, Vec<_>) = match found {
            Ok(users) => users.into_iter().partition(|u| !u.rows.is_empty()),
            Err(e) => {
                let path = &file.path;
                out.push(format!(
                    "Who else draws {path} was not checked: {}",
                    e.message
                ));
                continue;
            }
        };
        if !unread.is_empty() {
            let why: Vec<_> = unread.iter().map(|u| u.words.as_str()).collect();
            out.push(format!(
                "Who else draws {} was not checked: {}",
                file.path,
                why.join("; ")
            ));
        }
        if users.iter().map(|u| u.rows.len()).sum::<usize>() > 1 {
            let words: Vec<_> = users.iter().map(|u| u.words.as_str()).collect();
            out.push(format!(
                "{} changes for all that name it, not only here: {}",
                file.path,
                words.join("; ")
            ));
        }
    }
    let index = archive.pack.client().index();
    let work = changes::work_of(state, archive)?;
    let _held = changes::hold(&work)?;
    let list = changes::current(archive, &work)?.changes;
    let mut new: Vec<Vec<u8>> = Vec::new();
    for file in files {
        let path = match file.entry {
            Some(_) => None,
            None => Some(new_path(index, &file.path)?),
        };
        if let Some(path) = &path {
            let others = changes::added(&list).chain(new.iter().map(Vec::as_slice));
            changes::refuse_added_twin(index, others, path)?;
        }
        let mut earlier = list.iter().filter(|s| s.lost.is_none());
        let earlier = earlier.find(|s| match &s.change {
            Change::Replace { entry, .. } => Some(*entry) == file.entry,
            Change::Add { path: at, .. } => path.as_ref().is_some_and(|p| fold(p) == fold(at)),
            _ => false,
        });
        if let Some(earlier) = earlier {
            let undo = match file.entry {
                Some(_) => "Undo brings back the client's own file, not that change",
                None => "Undo takes the file away, and does not bring back that change",
            };
            let more = match earlier.with {
                Some(_) => ". That change was made with others as one, which Undo takes back too",
                None => "",
            };
            out.push(format!(
                "{} is in the change list already: this takes the place of that change, and {undo}{more}.",
                file.path
            ));
        }
        new.extend(path);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "glb_tests.rs"]
pub(in crate::legacy) mod tests;
