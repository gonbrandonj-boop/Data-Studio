//! What becomes of the kept steps of model, picture and clip documents when the studio closes.
//!
//! Four things are told apart, and the next studio is told which one it was:
//!
//! - **A studio that stopped** (it crashed, or was ended) does none of this. Its files stay under the names they
//!   were written with, and are offered as steps a studio that stopped left.
//! - **A close with nothing unsaved**: a document that has nothing the change list lacks goes, and its file with
//!   it ([`close`]). Nothing is offered.
//! - **A close that keeps unfinished work**: a document with steps the list lacks leaves its file, renamed to say
//!   that it was kept on purpose ([`close`], [`super::kept_names`]). It is offered as steps the studio was closed
//!   with.
//! - **A discard**: the user was told what goes and said yes. The documents' own files are removed before the
//!   window closes ([`discard_unsaved`]), and one that could not be removed is said. Files other studios left, of
//!   these documents or of any other, are not touched: only a file this studio holds is removed here.
//!
//! Tables keep their unsaved edits by rules of their own (`table_journal.rs`), which nothing here changes.

use serde::Serialize;
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::state::{AppState, on_state};

/// A document with steps the change list lacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsavedSteps {
    /// "model", "picture", "clip" or "scene".
    pub what: &'static str,
    /// The file's name in its client.
    pub title: String,
    pub steps: usize,
    /// Why these steps are on no disk now, when they are not: a studio that closes and "keeps" them would lose
    /// them, and the question it asks must say so. `None`: they are kept, and a close leaves them for the next
    /// studio.
    pub unkept: Option<String>,
}

/// Every model, picture, clip and scene document with steps the change list (or the scene's project file) lacks, in
/// that order. A document whose steps are not on disk tries once more to put them there first, so that
/// [`UnsavedSteps::unkept`] is what a close would find.
pub(crate) fn unsaved(state: &AppState) -> Vec<UnsavedSteps> {
    let of = |what, title: &str, steps, unkept| UnsavedSteps {
        what,
        title: title.to_owned(),
        steps,
        unkept,
    };
    let mut out = Vec::new();
    for d in state.mesh_docs().values_mut().filter(|d| d.changed()) {
        d.keep_again();
        out.push(of("model", &d.title, d.steps_made(), d.unkept()));
    }
    for d in state.paint_docs().values_mut().filter(|d| d.changed()) {
        d.keep_again();
        out.push(of("picture", &d.title, d.steps_made(), d.unkept()));
    }
    for d in state.clip_docs().values_mut().filter(|d| d.changed()) {
        d.keep_again();
        out.push(of("clip", &d.title, d.steps_made(), d.unkept()));
    }
    // Each scene is asked under its own lock, the list of scenes let go first: one that is still saving is
    // waited for, and what is said of it is true after that save.
    for (_, slot) in crate::legacy::scene_doc::slots(state) {
        let mut d = slot.doc();
        if d.changed() {
            d.keep_again();
            out.push(of("scene", &d.title, d.unsaved(), d.keeper.unkept()));
        }
    }
    out
}

/// The steps the change list lacks are discarded on purpose: each such document's own kept file is removed now.
/// The documents stay open as they are. Answers what could not be removed, a line a file; those stay on disk and
/// the next studio offers them, which the caller says before the window closes.
pub(crate) fn discard_unsaved(state: &AppState) -> Vec<String> {
    let mut failed = Vec::new();
    for d in state.mesh_docs().values_mut().filter(|d| d.changed()) {
        failed.extend(d.discard_kept_own().err());
    }
    for d in state.paint_docs().values_mut().filter(|d| d.changed()) {
        failed.extend(d.discard_kept_own().err());
    }
    for d in state.clip_docs().values_mut().filter(|d| d.changed()) {
        failed.extend(d.discard_kept_own().err());
    }
    for (_, slot) in crate::legacy::scene_doc::slots(state) {
        let mut d = slot.doc();
        if d.changed() {
            // A studio that stays open after all says of the scene what it says of the other documents: its
            // steps are on no disk until the next one keeps them again.
            failed.extend(d.keeper.discarded().err());
        }
    }
    for line in &failed {
        tracing::warn!("discarded steps were not removed: {line}");
    }
    failed
}

/// The studio closes. A document that has nothing the change list lacks goes, and its kept file with it: the
/// managed state is never dropped, so nothing else removes them. A document with steps the list lacks leaves its
/// file, named as one kept on purpose.
///
/// Steps that are on no disk when this is called because a write failed are written once more first; steps that
/// were discarded on purpose ([`discard_unsaved`]) are not, and stay gone. Answers, a line a document, what is lost
/// all the same without having been given up: the window is going by now, so the question before it
/// ([`unsaved`]) is where the user is told; this is for the log and the tests.
pub(crate) fn close(state: &AppState) -> Vec<String> {
    // Given up after a yes: not written again, and not counted as lost.
    let given_up =
        |unkept: &Option<String>| unkept.as_deref() == Some(super::clip_doc::DISCARDED_FOR_CLOSING);
    let mut lost = Vec::new();
    let mut said = |title: &str, unkept: Option<String>, kept: Result<(), String>| {
        if given_up(&unkept) {
            return;
        }
        if let Some(why) = unkept {
            tracing::warn!("{title}: the studio closed with steps that are on no disk: {why}");
            lost.push(format!("{title}: {why}"));
        } else if let Err(why) = kept {
            // The file stays under the name a stopped studio leaves: the next studio offers it as that.
            tracing::warn!("{title}: its kept steps were not marked as kept on purpose: {why}");
        }
    };
    let mut meshes = state.mesh_docs();
    meshes.retain(|_, d| d.changed());
    for d in meshes.values_mut() {
        if !given_up(&d.unkept()) {
            d.keep_again();
        }
        let (unkept, kept) = (d.unkept(), d.close_kept());
        said(&d.title, unkept, kept);
    }
    drop(meshes);
    let mut pictures = state.paint_docs();
    pictures.retain(|_, d| d.changed());
    for d in pictures.values_mut() {
        if !given_up(&d.unkept()) {
            d.keep_again();
        }
        let (unkept, kept) = (d.unkept(), d.close_kept());
        said(&d.title, unkept, kept);
    }
    drop(pictures);
    let mut clips = state.clip_docs();
    clips.retain(|_, d| d.changed());
    for d in clips.values_mut() {
        if !given_up(&d.unkept()) {
            d.keep_again();
        }
        let (unkept, kept) = (d.unkept(), d.close_kept());
        said(&d.title, unkept, kept);
    }
    drop(clips);
    // A scene whose project file holds all of it leaves nothing; one that holds more leaves its steps, named as
    // kept on purpose.
    for (id, slot) in crate::legacy::scene_doc::slots(state) {
        let mut d = slot.doc();
        if d.changed() {
            if !given_up(&d.keeper.unkept()) {
                d.keep_again();
            }
            let (unkept, kept) = (d.keeper.unkept(), d.keeper.close_kept());
            said(&d.title, unkept, kept);
        } else {
            let gone = d.keeper.nothing();
            said(&d.title, None, gone);
        }
        // Whatever still waits for this scene finds it closed.
        d.set_closed();
        drop(d);
        state.scene_docs().remove(&id);
    }
    lost
}

/// [`unsaved`], for the question the window asks before it closes.
#[tauri::command]
pub async fn asset_docs_unsaved(app: AppHandle) -> CommandResult<Vec<UnsavedSteps>> {
    on_state(&app, |state| Ok(unsaved(state))).await
}

/// [`discard_unsaved`], after a yes to that question.
#[tauri::command]
pub async fn asset_docs_discard_unsaved(app: AppHandle) -> CommandResult<Vec<String>> {
    on_state(&app, |state| Ok(discard_unsaved(state))).await
}
