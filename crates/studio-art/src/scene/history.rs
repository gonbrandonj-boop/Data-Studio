//! A scene's history: every step made on it, in order, with undo, redo and named checkpoints.
//!
//! The history is a log that only grows ([`Entry`]): a step (after a word saying how many of the steps before it
//! are kept, since a step made after an undo drops the undone ones), how many steps are in effect, a checkpoint, a
//! checkpoint let go, and the files that steps name. The scene is never written down: it is what the log's steps
//! make, run again by the code that made them the first time. A project file is the log ([`super::project`]).
//!
//! A **checkpoint** is a name for the scene as it stood when the name was given. It holds that scene, so no later
//! undo or step takes it away. Going back to one is itself a step ([`Step::Restore`]): it can be undone, and what
//! stood before it is not lost.
//!
//! **Numbers are not given twice.** An undo takes the scene back, and with it the numbers it would give next. The
//! history keeps the highest it ever reached ([`History::top`]); a step made on a scene that would give a lower one
//! is made on that scene with its numbering raised, and the log says so before the step ([`Entry::Floor`]), so the
//! same numbers come out when the log is made again. A log without such entries (layout 2 wrote none) is made as
//! it was made then: there an object made after an undo has the number the undone one had.
//!
//! Undo makes the scene again from the nearest scene kept ([`RECENT`], [`EVERY`]): a scene shares every mesh it did
//! not change with the one before, so the last ones are all kept and of the older ones every few.
//!
//! **A log that stops.** [`History::from_log_through`] makes a log as far as it can be made and says where and why
//! it stopped ([`Stop`]): an entry that says what cannot be, or a step that reads and can no longer be made. What
//! comes back is the history of the entries before the stop, with every checkpoint made before it. Nothing after
//! a stop is made, since every step builds on the one before.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::mesh::{Blobs, blob_name};
use super::ops::{Made, NOTHING_EDITED, SceneOp, apply, asked, edit_left_as_it_was};
use super::{MOST_WHOLE, Numbering, ObjectId, Scene};
use crate::edit::ops::Outcome;
use crate::edit::refuse;
use crate::error::{FormatError, Result};

/// The most steps a history holds.
pub const MOST_STEPS: usize = 100_000;
pub const MOST_CHECKPOINTS: usize = 1_000;
/// The scene after each of the last steps is kept, and after every few of the older ones.
const RECENT: usize = 24;
const EVERY: usize = 16;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Step {
    Op {
        op: SceneOp,
    },
    /// The scene becomes what it was at the checkpoint.
    Restore {
        checkpoint: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// A file that steps name, by its SHA-256 in hex ([`History::blobs`] holds it).
    Blob(String),
    Step {
        keep: usize,
        step: Step,
    },
    /// This many of the steps are in effect.
    Done(usize),
    /// The scene as it stands is given a name. `at`: when, in milliseconds since 1970.
    Check {
        id: u32,
        name: String,
        at: u64,
    },
    /// A checkpoint is no longer listed.
    Drop(u32),
    /// The step that follows is made on the scene giving no number below these.
    Floor(Numbering),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Checkpoint {
    pub name: String,
    pub at: u64,
    /// How many steps were in effect when it was made.
    pub steps: usize,
    /// No longer listed. A step that went back to it is still made again.
    pub dropped: bool,
    scene: Scene,
}

/// What a step said when it was made.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stepped {
    pub notes: Vec<String>,
    pub objects: Vec<ObjectId>,
    pub outcome: Option<Outcome>,
}

/// Where a log stopped being made, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    /// The entry of the log, counted from 0: it and every entry after it are not in the history.
    pub entry: usize,
    /// The step that could not be made again, counted from 1 among the steps in effect, when it is a step that
    /// read and was refused. `None`: the entry itself says what cannot be.
    pub step: Option<usize>,
    pub why: String,
}

impl Stop {
    pub fn words(&self) -> String {
        match self.step {
            Some(n) => format!("Step {n} of the project cannot be made again: {}", self.why),
            None => format!("The source project does not read: {}", self.why),
        }
    }
}

/// A log made as far as it can be.
#[derive(Debug, Clone)]
pub struct Replayed {
    /// The history of the entries before the stop: all of them when there is none.
    pub history: History,
    pub stop: Option<Stop>,
}

/// A step that was refused while a scene was made again: which, counted from 0, and what the refusal said.
struct Failed {
    step: usize,
    why: FormatError,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    log: Vec<Entry>,
    blobs: Blobs,
    steps: Vec<Step>,
    /// Each step in words, as said when it was last made.
    words: Vec<String>,
    /// For each step, the numbering its scene is raised to before it is made.
    floors: Vec<Option<Numbering>>,
    /// For each step, the entry of the log it is.
    from: Vec<usize>,
    done: usize,
    /// The scene after the first `n` steps, for some `n`; the first is the empty scene.
    kept: Vec<Option<Scene>>,
    now: Scene,
    /// The highest numbers any scene of this history gave.
    top: Numbering,
    checkpoints: BTreeMap<u32, Checkpoint>,
}

fn no_checkpoint(id: u32) -> FormatError {
    refuse(format!(
        "Checkpoint {id} is not in this project. Nothing was changed"
    ))
}

/// Whether a scene numbering from `now` would give a number below `top`.
fn below(now: Numbering, top: Numbering) -> bool {
    now.most(top) != now
}

impl History {
    pub fn new() -> Self {
        Self {
            kept: vec![Some(Scene::default())],
            ..Self::default()
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.now
    }

    pub fn log(&self) -> &[Entry] {
        &self.log
    }

    pub fn blobs(&self) -> &Blobs {
        &self.blobs
    }

    /// Every step in words, and how many are in effect.
    pub fn steps(&self) -> (&[String], usize) {
        (&self.words, self.done)
    }

    /// The highest numbers any scene of this history gave: the next step gives none below them.
    pub fn top(&self) -> Numbering {
        self.top
    }

    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.steps.len()
    }

    /// The checkpoints that are listed, oldest first.
    pub fn checkpoints(&self) -> impl Iterator<Item = (u32, &Checkpoint)> {
        (self.checkpoints.iter())
            .filter(|(_, c)| !c.dropped)
            .map(|(id, c)| (*id, c))
    }

    /// `bytes` kept for steps to name; the name.
    pub fn keep_blob(&mut self, bytes: Vec<u8>) -> String {
        let name = blob_name(&bytes);
        if !self.blobs.contains_key(&name) {
            self.blobs.insert(name.clone(), std::sync::Arc::new(bytes));
            self.log.push(Entry::Blob(name.clone()));
        }
        name
    }

    fn run(&self, scene: &Scene, step: &Step) -> Result<(Made, String)> {
        match step {
            Step::Op { op } => Ok((apply(scene, op, &self.blobs)?, op.words(scene))),
            Step::Restore { checkpoint } => {
                let at =
                    (self.checkpoints.get(checkpoint)).ok_or_else(|| no_checkpoint(*checkpoint))?;
                let made = Made {
                    scene: at.scene.restored_over(scene),
                    notes: Vec::new(),
                    objects: Vec::new(),
                    outcome: None,
                };
                Ok((made, format!("Went back to the checkpoint \"{}\"", at.name)))
            }
        }
    }

    /// The scene after the first `n` steps, made from the nearest one kept. Refused when a step cannot be made
    /// again; nothing is changed then, also not what a step is said as.
    fn scene_at(&mut self, n: usize) -> std::result::Result<Scene, Failed> {
        let from = (0..=n.min(self.kept.len().saturating_sub(1)))
            .rev()
            .find(|k| self.kept[*k].is_some())
            .unwrap_or(0);
        let mut scene = self.kept.get(from).cloned().flatten().unwrap_or_default();
        let (mut said, mut top) = (Vec::with_capacity(n - from), self.top);
        for k in from..n {
            if let Some(floor) = self.floors.get(k).copied().flatten() {
                scene = scene.raised(floor);
            }
            let (made, words) =
                (self.run(&scene, &self.steps[k])).map_err(|why| Failed { step: k, why })?;
            scene = made.scene;
            top = top.most(scene.numbering());
            said.push(words);
        }
        for (k, words) in (from..n).zip(said) {
            self.words[k] = words;
        }
        self.top = top;
        Ok(scene)
    }

    /// Keeps the scene after `n` steps and lets go of older ones that are neither recent nor one of every few.
    fn keep(&mut self, n: usize, scene: &Scene) {
        if self.kept.len() <= n {
            self.kept.resize(n + 1, None);
        }
        self.kept[n] = Some(scene.clone());
        let old = n.saturating_sub(RECENT);
        for (k, kept) in self.kept.iter_mut().enumerate().take(old).skip(1) {
            if k % EVERY != 0 {
                *kept = None;
            }
        }
    }

    /// `new`: the step is asked now, and not made again from a log. Only then is an edit of points and faces that
    /// leaves its mesh as it was refused ([`edit_left_as_it_was`]): a project an earlier studio wrote with such a
    /// step in it still opens.
    fn push(&mut self, step: Step, new: bool) -> Result<Stepped> {
        if self.done >= MOST_STEPS {
            return Err(refuse(format!(
                "A project's history holds {MOST_STEPS} steps at most. Nothing was changed"
            )));
        }
        // A scene an undo took back would give numbers again that named other things: it gives none below the
        // highest this history reached.
        let floor = below(self.now.numbering(), self.top).then_some(self.top);
        let (made, words) = match floor {
            Some(floor) => self.run(&self.now.raised(floor), &step)?,
            None => self.run(&self.now, &step)?,
        };
        if let (true, Step::Op { op }) = (new, &step)
            && edit_left_as_it_was(&self.now, &made.scene, op)
        {
            return Err(refuse(NOTHING_EDITED));
        }
        let keep = self.done;
        self.steps.truncate(keep);
        self.words.truncate(keep);
        self.floors.truncate(keep);
        self.from.truncate(keep);
        self.kept.truncate(keep + 1);
        if let Some(floor) = floor {
            // Said already since the last step (the undo before this said it): it is read for this step as it is.
            let said = Entry::Floor(floor);
            let since = (self.log.iter().rev()).take_while(|e| !matches!(e, Entry::Step { .. }));
            if !since.into_iter().any(|e| *e == said) {
                self.log.push(said);
            }
        }
        self.steps.push(step.clone());
        self.words.push(words);
        self.floors.push(floor);
        self.from.push(self.log.len());
        self.done = keep + 1;
        self.now = made.scene;
        self.top = self.top.most(self.now.numbering());
        let now = self.now.clone();
        self.keep(self.done, &now);
        self.log.push(Entry::Step { keep, step });
        Ok(Stepped {
            notes: made.notes,
            objects: made.objects,
            outcome: made.outcome,
        })
    }

    /// A step made on the scene. Refused, nothing is changed.
    pub fn step(&mut self, op: SceneOp) -> Result<Stepped> {
        // Only here: a step read from a project is made again as it was made then.
        let op = op.as_asked_now();
        asked(&self.now, &op)?;
        self.push(Step::Op { op }, true)
    }

    /// This history with every step read as `later` gives it (`None`: as it is), made again from its first step:
    /// the same steps in the same order, the undone ones and those a checkpoint was made of among them, each as it
    /// reads now. For what changes how a step names something and nothing a step makes, such as a picture named
    /// from another folder. It is no step: Undo does not take it back, and the scene at every step and at every
    /// checkpoint reads the new way. Refused, this history is as it was.
    ///
    /// The log of the one returned is this log with those steps read anew, entry for entry.
    pub fn retold(&self, later: impl Fn(&SceneOp) -> Option<SceneOp>) -> Result<Self> {
        let mut any = false;
        let log: Vec<Entry> = (self.log.iter())
            .map(|entry| match entry {
                Entry::Step {
                    keep,
                    step: Step::Op { op },
                } => match later(op) {
                    Some(op) => {
                        any = true;
                        Entry::Step {
                            keep: *keep,
                            step: Step::Op { op },
                        }
                    }
                    None => entry.clone(),
                },
                other => other.clone(),
            })
            .collect();
        if !any {
            return Ok(self.clone());
        }
        let mut told = Self::from_log(log, self.blobs.clone())?;
        // Numbers this history gave to things its log no longer makes stay given.
        told.top = told.top.most(self.top);
        Ok(told)
    }

    /// The scene goes back to what it was at a checkpoint. This is a step: undo brings back what stood before.
    pub fn restore(&mut self, checkpoint: u32) -> Result<Stepped> {
        match self.checkpoints.get(&checkpoint) {
            Some(c) if !c.dropped => self.push(Step::Restore { checkpoint }, false),
            _ => Err(no_checkpoint(checkpoint)),
        }
    }

    /// `n` of the steps in effect.
    pub fn go(&mut self, n: usize) -> Result<()> {
        if n > self.steps.len() {
            return Err(refuse("There is no such step. Nothing was changed"));
        }
        if n == self.done {
            return Ok(());
        }
        let scene = self.scene_at(n).map_err(|f| {
            refuse(format!(
                "Step {} of the project cannot be made again: {}. Nothing was changed",
                f.step + 1,
                f.why
            ))
        })?;
        self.keep(n, &scene);
        self.now = scene;
        self.done = n;
        // Taken back below the highest numbers given: the log says them now, and not only before the next step.
        // A project saved and opened between this and that step has made none of the steps taken back, and would
        // give their numbers again.
        let said = Entry::Floor(self.top);
        if below(self.now.numbering(), self.top) && !self.log.contains(&said) {
            self.log.push(said);
        }
        self.log.push(Entry::Done(n));
        Ok(())
    }

    /// The last step in effect taken back. `false`: there is none.
    pub fn undo(&mut self) -> Result<bool> {
        if self.done == 0 {
            return Ok(false);
        }
        self.go(self.done - 1).map(|()| true)
    }

    pub fn redo(&mut self) -> Result<bool> {
        if self.done >= self.steps.len() {
            return Ok(false);
        }
        self.go(self.done + 1).map(|()| true)
    }

    /// The scene as it stands is given `name`. `at`: now, in milliseconds since 1970.
    pub fn checkpoint(&mut self, name: &str, at: u64) -> Result<u32> {
        let name = super::named(name)?;
        if at > MOST_WHOLE {
            return Err(refuse(
                "A checkpoint's time is no number the studio can show. Nothing was changed",
            ));
        }
        if self.checkpoints().count() >= MOST_CHECKPOINTS {
            return Err(refuse(format!(
                "A project holds {MOST_CHECKPOINTS} checkpoints at most: let go of one first. Nothing was changed"
            )));
        }
        let id = (self.checkpoints.keys().next_back()).map_or(0, |last| last + 1);
        self.set_checkpoint(id, name.clone(), at);
        self.log.push(Entry::Check { id, name, at });
        Ok(id)
    }

    fn set_checkpoint(&mut self, id: u32, name: String, at: u64) {
        self.checkpoints.insert(
            id,
            Checkpoint {
                name,
                at,
                steps: self.done,
                dropped: false,
                scene: self.now.clone(),
            },
        );
    }

    /// A checkpoint is no longer listed.
    pub fn drop_checkpoint(&mut self, id: u32) -> Result<()> {
        match self.checkpoints.get_mut(&id) {
            Some(c) if !c.dropped => {
                c.dropped = true;
                self.log.push(Entry::Drop(id));
                Ok(())
            }
            _ => Err(no_checkpoint(id)),
        }
    }

    fn failed(&self, f: Failed) -> Stop {
        Stop {
            entry: self.from.get(f.step).copied().unwrap_or(0),
            step: Some(f.step + 1),
            why: f.why.to_string(),
        }
    }

    /// The history `log` gives when every entry of it can be made; else where it stops.
    fn try_log(log: &[Entry], blobs: &Blobs) -> std::result::Result<Self, Stop> {
        let mut h = Self::new();
        h.blobs = blobs.clone();
        // The numbering said for the step that follows.
        let mut floor: Option<Numbering> = None;
        for (at, entry) in log.iter().enumerate() {
            let no = |why: String| Stop {
                entry: at,
                step: None,
                why,
            };
            match entry {
                Entry::Blob(name) => {
                    if !h.blobs.contains_key(name) {
                        return Err(no(format!("a file a step names ({name}) is not in it")));
                    }
                }
                Entry::Floor(from) => floor = Some(floor.map_or(*from, |f| f.most(*from))),
                Entry::Step { keep, step } => {
                    if *keep > h.steps.len() || *keep >= MOST_STEPS {
                        return Err(no(format!(
                            "a step follows {keep} others where {} stand",
                            h.steps.len()
                        )));
                    }
                    h.steps.truncate(*keep);
                    h.words.truncate(*keep);
                    h.floors.truncate(*keep);
                    h.from.truncate(*keep);
                    h.kept.truncate(*keep + 1);
                    h.steps.push(step.clone());
                    h.words.push(String::new());
                    if let Some(floor) = floor {
                        h.top = h.top.most(floor);
                    }
                    h.floors.push(floor.take());
                    h.from.push(at);
                    h.done = h.steps.len();
                }
                Entry::Done(n) => {
                    if *n > h.steps.len() {
                        return Err(no(format!(
                            "{n} steps are said to be in effect of {}",
                            h.steps.len()
                        )));
                    }
                    h.done = *n;
                }
                Entry::Check { id, name, at: when } => {
                    if h.checkpoints.contains_key(id) {
                        return Err(no(format!("checkpoint {id} is made twice")));
                    }
                    let scene = h.scene_at(h.done).map_err(|f| h.failed(f))?;
                    h.keep(h.done, &scene);
                    h.now = scene;
                    h.set_checkpoint(*id, name.clone(), *when);
                }
                Entry::Drop(id) => match h.checkpoints.get_mut(id) {
                    Some(c) => c.dropped = true,
                    None => {
                        return Err(no(format!(
                            "entry {} lets go of a checkpoint never made",
                            at + 1
                        )));
                    }
                },
            }
        }
        let scene = h.scene_at(h.done).map_err(|f| h.failed(f))?;
        h.keep(h.done, &scene);
        // Steps that are undone are said as they would be on the scene as it stands.
        for k in h.done..h.steps.len() {
            if h.words[k].is_empty() {
                h.words[k] = match &h.steps[k] {
                    Step::Op { op } => op.words(&scene),
                    Step::Restore { checkpoint } => match h.checkpoints.get(checkpoint) {
                        Some(c) => format!("Went back to the checkpoint \"{}\"", c.name),
                        None => "Went back to a checkpoint".to_owned(),
                    },
                };
            }
        }
        h.now = scene;
        // A numbering no step follows (an undo wrote it, or a save stopped before its step) stays in the log, so
        // it will be read before whatever step is made next: that step is made above it now, as it will be then.
        if let Some(floor) = floor {
            h.top = h.top.most(floor);
        }
        h.top = h.top.most(h.now.numbering());
        h.log = log.to_vec();
        Ok(h)
    }

    /// The history a log gives: every step in effect at its end, and at each checkpoint, is made again. Refused in
    /// words when the log says what cannot be or a step cannot be made again.
    pub fn from_log(log: Vec<Entry>, blobs: Blobs) -> Result<Self> {
        Self::try_log(&log, &blobs).map_err(|stop| refuse(stop.words()))
    }

    /// The history a log gives as far as it can be made, and where it stopped. The entries from the stop on are
    /// not in the history: its log is the entries before. When cutting the log there leaves steps in effect that
    /// the whole log had dropped and that cannot be made either, the log is cut before the first of those, and
    /// that earlier stop is the one said.
    pub fn from_log_through(log: Vec<Entry>, blobs: Blobs) -> Replayed {
        let (mut n, mut first) = (log.len(), None::<Stop>);
        loop {
            // A numbering at the cut stays in the log: the step it was written for is not made, and the numbers it
            // holds were given all the same, so the next step is given none below them.
            match Self::try_log(&log[..n], &blobs) {
                Ok(history) => {
                    return Replayed {
                        history,
                        stop: first,
                    };
                }
                Err(stop) => {
                    n = stop.entry.min(n.saturating_sub(1));
                    first = Some(match first {
                        Some(earlier) if earlier.entry <= stop.entry => earlier,
                        _ => stop,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stops_tests.rs"]
mod stops_tests;
