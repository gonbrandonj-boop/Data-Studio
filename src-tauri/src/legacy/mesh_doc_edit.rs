//! A model document's steps of the third kind: points and faces edited, each named by its id in the source mesh.
//!
//! The source mesh ([`EditMesh`]) is the file read with ids: a point is every vertex of the file that lies in one
//! place with one skin, a face is a triangle, or what a tool made of several. The editing view is sent it whole
//! ([`mesh`]) and asks for edits by those ids ([`edit`]). After each edit the file is written from the mesh
//! ([`studio_formats::edit::file::bake`]): in place while no vertex or triangle was added or taken away, so every
//! byte nobody edited stays, and whole otherwise, saying what a whole file does not keep.

use std::sync::Arc;

use serde::Serialize;
use studio_formats::edit::ops::{Op, Outcome};
use studio_formats::edit::{EditMesh, Kind, check, file, wire};
use tauri::AppHandle;
use tauri::ipc::Response;

use super::{MOST_STEPS, Made, MeshDocView, Step, look, not_open, refuse, tell, tell_as_it_is};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, on_state};

/// `at` with `op` made: the source mesh `at` carries, or the file read as one, edited and written as a file again.
pub(super) fn edited(kind: Kind, at: Made, op: &Op) -> CommandResult<(Made, Outcome)> {
    let mut mesh = match at.mesh {
        Some(mesh) => mesh,
        None => file::take(kind, &at.bytes)?,
    };
    let outcome = op.on(&mut mesh)?;
    let baked = file::bake(&mut mesh, &at.bytes)?;
    let made = Made {
        bytes: baked.bytes,
        mesh: Some(mesh),
        notes: baked.notes,
    };
    Ok((made, outcome))
}

/// What an edit answers: the document, and the points and faces the step made or left selected.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshEdited {
    pub doc: MeshDocView,
    pub points: Vec<u32>,
    pub faces: Vec<u32>,
    /// What the edit says of its own result, a line each: what it could not carry over exactly, and why.
    pub notes: Vec<String>,
    /// What the edit did to the joins, the seams, the weights and the vertex frames of the mesh, a line each.
    pub review: Vec<String>,
}

/// What is said of an edit, made or only looked at.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Said {
    pub points: Vec<u32>,
    pub faces: Vec<u32>,
    /// What the edit says of its own result and what writing the file says, a line each.
    pub notes: Vec<String>,
    /// [`check::review`] of the mesh before and after it, a line each.
    pub review: Vec<String>,
}

/// What a look at an edit that would leave the mesh as it is answers: no step would be made of it. `notes`: what
/// the edit says of itself, which is the reason where it gives one (an edge that was hard already).
pub(crate) fn nothing_to_make(notes: &[String]) -> CommandError {
    match notes {
        [] => refuse("This edit would change nothing of the mesh."),
        notes => refuse(format!(
            "This edit would change nothing of the mesh: {}.",
            notes.join("; ")
        )),
    }
}

/// What an edit of `before` into `after` is said to do ([`check::review`]).
pub(crate) fn reviewed(before: &EditMesh, after: &EditMesh) -> Vec<String> {
    check::review(before, after).lines
}

/// An edit that is only looked at, as the editing view takes it: how many bytes what is said of it has (one word),
/// what is said, as JSON ([`Said`]), then the mesh after the edit ([`wire::pack`]).
pub(crate) fn seen_as(said: &Said, after: &EditMesh) -> CommandResult<Vec<u8>> {
    let text =
        serde_json::to_vec(said).map_err(|e| CommandError::new("internal", e.to_string()))?;
    let mesh = wire::pack(after);
    let mut out = Vec::with_capacity(4 + text.len() + mesh.len());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&text);
    out.extend_from_slice(&mesh);
    Ok(out)
}

/// What `op` would make of the document's mesh, with nothing made: no step, no file written, the document as it
/// was. It goes the way [`edit`] goes (the same edit, the same file written from it), so what is shown is what the
/// step would be, and what the step would be refused for is said here in the same words.
pub(crate) fn would_edit(state: &AppState, id: u64, ids: u64, op: &Op) -> CommandResult<Vec<u8>> {
    look(state, id)?;
    let (kind, mut at, now) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        if d.ids != ids {
            return Err(refuse(
                "The mesh was replaced or started over since this was selected. Select again.",
            ));
        }
        (d.kind, d.at(), Arc::clone(&d.now))
    };
    // Made outside the lock: a large mesh takes its time, and nothing of the document is changed.
    let carried = at.mesh.is_some();
    let before = match at.mesh.take() {
        Some(mesh) => mesh,
        None => file::take(kind, &at.bytes)?,
    };
    at.mesh = Some(before.clone());
    // As the step would be asked: by the rules of now.
    let op = &op.clone().as_asked_now();
    let (made, outcome) = edited(kind, at, op)?;
    let after = made.mesh.ok_or_else(|| refuse("The edit made no mesh."))?;
    if made.bytes == *now && (!carried || before == after) {
        return Err(nothing_to_make(&outcome.notes));
    }
    let mut notes = outcome.notes;
    notes.extend(made.notes);
    let said = Said {
        points: outcome.points,
        faces: outcome.faces,
        notes,
        review: reviewed(&before, &after),
    };
    seen_as(&said, &after)
}

/// What the document's mesh is checked for, as it is with its steps in effect ([`check::report`]).
pub(crate) fn checked(state: &AppState, id: u64) -> CommandResult<check::Report> {
    let (kind, now, carried) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (d.kind, Arc::clone(&d.now), d.mesh.clone())
    };
    let source: Arc<EditMesh> = match carried {
        Some(mesh) => mesh,
        None => Arc::new(file::take(kind, &now)?),
    };
    Ok(check::report(&source))
}

/// Makes `op` the document's next step: the steps undone before it can no longer be made again, and the preview
/// goes. `ids`: the ids the view selected by ([`MeshDocView::ids`]); another number by now means its selection names
/// other points. Refused, the document is as it was.
pub(crate) fn edit(state: &AppState, id: u64, ids: u64, op: Op) -> CommandResult<MeshEdited> {
    // An edit asked now, and not made again from kept steps, is made by the rules of now.
    let op = op.as_asked_now();
    // Before the first step is made: it is made on the file the list has now.
    look(state, id)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.ids != ids {
        return Err(refuse(
            "The mesh was replaced or started over since this was selected: nothing changed. Select again.",
        ));
    }
    if d.done >= MOST_STEPS {
        return Err(refuse(format!(
            "This document has {MOST_STEPS} steps, the most it keeps. Add it to the change list, then start it \
             over (it keeps what the list has) to go on. No step was added."
        )));
    }
    let mut at = d.at();
    // The mesh before the edit, read from the file where the document carries none yet: what the edit did is said
    // against it.
    let carried = at.mesh.is_some();
    let before = match at.mesh.take() {
        Some(mesh) => mesh,
        None => file::take(d.kind, &at.bytes)?,
    };
    at.mesh = Some(before.clone());
    let (mut made, outcome) = edited(d.kind, at, &op)?;
    // An edit that leaves every byte may still have changed the source mesh (two points made one where both lay).
    let same_mesh = || !carried || made.mesh.as_ref().is_none_or(|now| *now == before);
    if made.bytes == *d.now && same_mesh() {
        return Err(refuse(
            "This edit changes nothing of the mesh: no step was added.",
        ));
    }
    let review = (made.mesh.as_ref()).map_or_else(Vec::new, |after| reviewed(&before, after));
    d.steps.truncate(d.done);
    d.steps.push(Step::Edit(Arc::new(op)));
    d.done += 1;
    d.notes = std::mem::take(&mut made.notes);
    d.set(made, None);
    d.keep_step();
    Ok(MeshEdited {
        doc: d.view(id),
        points: outcome.points,
        faces: outcome.faces,
        notes: outcome.notes,
        review,
    })
}

/// The document's mesh with its steps in effect, as the editing view takes it: the document's revision and its ids
/// number (two words each, low first), then the source mesh ([`wire::pack`]).
pub(crate) fn mesh(state: &AppState, id: u64) -> CommandResult<Vec<u8>> {
    let (revision, ids, kind, now, carried) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (
            d.revision,
            d.ids,
            d.kind,
            Arc::clone(&d.now),
            d.mesh.clone(),
        )
    };
    // Read outside the lock: a large file takes its time.
    let source: Arc<EditMesh> = match carried {
        Some(mesh) => mesh,
        None => Arc::new(file::take(kind, &now)?),
    };
    let mut out = Vec::new();
    out.extend_from_slice(&revision.to_le_bytes());
    out.extend_from_slice(&ids.to_le_bytes());
    out.extend_from_slice(&wire::pack(&source));
    Ok(out)
}

/// Makes `op` the document's next step ([`edit`]).
#[tauri::command]
pub async fn mesh_doc_edit(
    app: AppHandle,
    doc_id: u64,
    ids: u64,
    op: Op,
) -> CommandResult<MeshEdited> {
    match on_state(&app, move |state| edit(state, doc_id, ids, op)).await {
        Ok(edited) => {
            tell(&app, &edited.doc);
            Ok(edited)
        }
        Err(refused) => {
            tell_as_it_is(&app, Some(doc_id)).await;
            Err(refused)
        }
    }
}

/// What `op` would make, with nothing made ([`would_edit`]).
#[tauri::command]
pub async fn mesh_doc_edit_seen(
    app: AppHandle,
    doc_id: u64,
    ids: u64,
    op: Op,
) -> CommandResult<Response> {
    on_state(&app, move |state| would_edit(state, doc_id, ids, &op))
        .await
        .map(Response::new)
}

/// What the document's mesh is checked for ([`checked`]).
#[tauri::command]
pub async fn mesh_doc_check(app: AppHandle, doc_id: u64) -> CommandResult<check::Report> {
    on_state(&app, move |state| checked(state, doc_id)).await
}

/// The document's mesh for the editing view ([`mesh`]).
#[tauri::command]
pub async fn mesh_doc_mesh(app: AppHandle, doc_id: u64) -> CommandResult<Response> {
    on_state(&app, move |state| mesh(state, doc_id))
        .await
        .map(Response::new)
}
