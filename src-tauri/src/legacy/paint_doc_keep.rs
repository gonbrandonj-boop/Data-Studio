//! A picture document's strokes kept on disk ([`super::super::step_keep`]): each stroke as it is made, how many are
//! in effect after an undo, and the strokes a studio that stopped left of the picture brought back or discarded.

use tauri::AppHandle;

use super::super::painted::{MOST_STROKES, Painted};
use std::sync::Arc;

use studio_formats::crypto::sha256;

use super::super::step_keep::{self, Staged, Whole};
use super::super::step_write::Writer;
use super::{PaintDoc, PaintDocView, changed, look, not_open, refuse};
use crate::error::CommandResult;
use crate::state::AppState;

pub(super) const WHAT: &str = "picture";
pub(super) const FOLDER: &str = "pictures";

impl PaintDoc {
    fn whole(&self) -> Whole {
        Whole {
            steps: self.painted.strokes_on_disk(),
            done: self.painted.steps().1,
        }
    }

    /// The stroke just made, the last of the strokes, waits to be kept: its pixels are written by the writer this
    /// answers with, which the caller flushes once it let the documents go ([`kept_outside`]). A large stroke is
    /// many megabytes, and no other picture waits for the disk to take them.
    pub(super) fn keep_step(&mut self) -> Arc<Writer> {
        if let Some(stroke) = self.painted.last_on_disk() {
            let painted = &self.painted;
            self.keeper.step_later(stroke, &self.base, || Whole {
                steps: painted.strokes_on_disk(),
                done: painted.steps().1,
            });
        }
        self.keeper.writer()
    }

    /// How many strokes are in effect now waits to be kept ([`Self::keep_step`]).
    pub(super) fn keep_done(&mut self) -> Arc<Writer> {
        let painted = &self.painted;
        let done = painted.steps().1;
        self.keeper.done_later(done, &self.base, || Whole {
            steps: painted.strokes_on_disk(),
            done,
        });
        self.keeper.writer()
    }

    /// The strokes are put on disk once more when they are not there ([`step_keep::Keeper::again`]).
    pub(crate) fn keep_again(&mut self) {
        if self.painted.steps().0 == 0 {
            return;
        }
        let painted = &self.painted;
        self.keeper.again(&self.base, || Whole {
            steps: painted.strokes_on_disk(),
            done: painted.steps().1,
        });
    }

    /// Why the strokes are not on disk now, when they are not.
    pub(crate) fn unkept(&self) -> Option<String> {
        self.keeper.unkept()
    }

    /// What the change list holds for this picture now waits to be kept with its strokes ([`Self::keep_step`]): a
    /// studio that opens the picture after a stop finds that file in the list, not the one the strokes began on,
    /// and tells the strokes by it. The file the strokes began on is kept with it, once, and is as large as the
    /// picture's file: it is written with the documents let go.
    pub(super) fn keep_listed(&mut self) -> Arc<Writer> {
        if self.painted.steps().0 != 0 {
            let painted = &self.painted;
            self.keeper.listed_later(
                painted.original(),
                (self.listed, self.listed_done),
                &self.base,
                || Whole {
                    steps: painted.strokes_on_disk(),
                    done: painted.steps().1,
                },
            );
        }
        self.keeper.writer()
    }

    /// The document began again on the file of the SHA-256 `base`: its strokes are gone, and what was left of the
    /// picture is said against that file.
    pub(super) fn begun_on(&mut self, base: [u8; 32]) {
        self.base = base;
        self.keeper.nothing();
        self.found = step_keep::found(&self.keeper, &self.base);
    }
}

/// What the document `id` put into `writer`'s line is written, with the documents let go, and the document answers
/// as it is then: its step is on disk, or it says why not. A file that a record did not go into is written anew and
/// whole here, as a step that is kept at once would have it.
pub(super) fn kept_outside(
    state: &AppState,
    id: u64,
    writer: &Writer,
) -> CommandResult<PaintDocView> {
    writer.flush();
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    // Everything the document has is put together only for a file that must be written anew.
    let painted = &d.painted;
    d.keeper.settle(&d.base, || Whole {
        steps: painted.strokes_on_disk(),
        done: painted.steps().1,
    });
    Ok(d.view(id))
}

/// Brings the strokes of the kept file `file` back into the document `id`, each painted again on the file they
/// began on. The document must have no stroke of its own. A stroke that is refused ends it there: those before it
/// are taken. Once the document keeps the strokes in a file of its own, the left file is removed when all of it was
/// brought back, and set aside unchanged when not; refused, everything is as it was.
pub(crate) fn bring_back(state: &AppState, id: u64, file: &str) -> CommandResult<PaintDocView> {
    look(state, id)?;
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.painted.steps().0 != 0 {
        return Err(refuse(
            "This document has strokes of its own: nothing was brought back. Add them to the change list or start \
             the document over first; the kept strokes stay where they are.",
        ));
    }
    let (path, left) = step_keep::take(&d.keeper, &d.found, file, &d.base)?;
    let of = left.steps.len();
    // The strokes of a document that had put its picture into the change list: this one was opened on what the list
    // holds, and the strokes are painted again on the file they began on, which the kept file carries.
    let began = match &left.staged {
        Some(staged) if left.on_listed(&d.base) => {
            let first = Painted::of(staged.base.to_vec()).map_err(|e| {
                refuse(format!(
                    "The file the kept strokes began on is not read ({}): nothing was brought back.",
                    e.message
                ))
            })?;
            Some((staged.clone(), first))
        }
        _ => None,
    };
    // On a copy: a refusal leaves the document as it was.
    let first = began.as_ref().map_or(&d.painted, |(_, first)| first);
    let (mut painted, mut taken, mut stopped) = (first.clone(), 0usize, None);
    for bytes in &left.steps {
        if taken >= MOST_STROKES {
            stopped = Some(format!("a picture keeps {MOST_STROKES} strokes"));
            break;
        }
        match painted.stroke_from_disk(bytes) {
            Ok(_) => taken += 1,
            Err(e) => {
                stopped = Some(e.message);
                break;
            }
        }
    }
    if taken == 0 {
        return Err(refuse(format!(
            "None of the kept strokes was painted again ({}): nothing was brought back. They can be discarded.",
            stopped
                .as_deref()
                .unwrap_or("the file holds none")
                .trim_end_matches('.')
        )));
    }
    let done = left.done.min(taken);
    // Every record read and every stroke painted: only then is nothing of the left file lost by its going.
    let every = stopped.is_none() && left.unread.is_none();
    for _ in done..taken {
        painted.undo();
    }
    d.painted = painted;
    d.moved();
    d.notes = step_keep::brought(of, taken, done, stopped, left.unread.as_ref());
    if let Some((staged, _)) = began {
        // The document is as it was before the stop: on the file the strokes began on, with the list holding what
        // it put there (`listed` is that file's already: the document was opened on it).
        d.base = sha256(d.painted.original());
        // Said only when it is seen to be so: the picture with that many strokes made is the file the list holds.
        d.listed_done = (staged.done.filter(|n| *n <= taken))
            .filter(|n| baked_at(&d.painted, *n).is_some_and(|sha| sha == d.listed));
        d.keeper.set_staged(Some(Staged {
            base: staged.base,
            listed: d.listed,
            done: d.listed_done,
        }));
        let changed = d.changed();
        step_keep::brought_on_listed(&mut d.notes, changed);
    }
    let all = d.whole();
    d.keeper.anew(&d.base, all);
    d.found = step_keep::settled(&d.keeper, &path, every, &d.base, &mut d.notes);
    Ok(d.view(id))
}

/// The SHA-256 of the picture's file with the first `done` of its strokes in effect; none when it is not written.
fn baked_at(painted: &Painted, done: usize) -> Option<[u8; 32]> {
    let mut at = painted.clone();
    while at.steps().1 > done {
        at.undo()?;
    }
    while at.steps().1 < done {
        at.redo()?;
    }
    Some(sha256(&at.baked().ok()?.bytes))
}

/// Removes the kept file `file` the document `id` was told of.
pub(crate) fn discard(state: &AppState, id: u64, file: &str) -> CommandResult<PaintDocView> {
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    step_keep::discard(&d.keeper, &d.found, file)?;
    d.found.retain(|f| f.file != file);
    d.notes = vec!["The kept strokes were discarded.".to_owned()];
    Ok(d.view(id))
}

/// Brings the strokes a studio that stopped left of the picture back into its document.
#[tauri::command]
pub async fn paint_doc_bring_back(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<PaintDocView> {
    changed(app, doc_id, move |state| bring_back(state, doc_id, &file)).await
}

/// Discards the strokes a studio that stopped left of the picture.
#[tauri::command]
pub async fn paint_doc_discard_kept(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<PaintDocView> {
    changed(app, doc_id, move |state| discard(state, doc_id, &file)).await
}
