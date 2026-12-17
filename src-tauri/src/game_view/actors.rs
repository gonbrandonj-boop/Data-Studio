//! W7-A: the monsters and NPCs the game view draws (plan section 1). The page sends `actors` lists, each with its own
//! number; the tool answers at once and installs the list in its own time, then says so in an `actors` event. The
//! service keeps, for the running tool's start, the lists the tool accepted and the newest installed, and passes on to
//! the page only the events of lists accepted in that start: a stale start's are dropped. It never resends a list: a
//! reload keeps the tool's own (plan section 1, No resend).

use std::sync::Arc;

use serde::Serialize;

use super::protocol::{Actor, ActorsDone, Op};
use super::service::{Running, Service, ended, lock, refused};
use crate::error::{CommandError, CommandResult};

/// What the page says when the running tool's hello does not say `actors` (plan section 1, An older tool).
pub const OLD_TOOL: &str = "This view tool is older than the studio, so it draws no monsters or NPCs. Update the view \
                            tool to see them.";
/// A list for a start the running tool no longer shows.
pub const NOT_THIS_START: &str =
    "These monsters and NPCs were for a game view that is no longer shown: nothing was sent.";
/// The tool's words for a list sent before any map is open.
pub const NO_MAP: &str = "no map is open";

/// The `game-view-actors` event: list `done.list` of the page's start `start` is installed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ActorsInstalled {
    pub start: u64,
    #[serde(flatten)]
    pub done: ActorsDone,
}

/// Sends one `game-view-actors` event.
pub type ActorEvents = Arc<dyn Fn(ActorsInstalled) + Send + Sync>;

/// The running tool's lists in its start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lists {
    start: u64,
    /// The lists the tool accepted in this start, oldest first, none older than the newest installed.
    accepted: Vec<u32>,
    /// Tests only: the page keeps the newest installed list itself (S4).
    #[cfg(test)]
    installed: Option<u32>,
}

impl Lists {
    pub(super) fn new(start: u64) -> Self {
        Self {
            start,
            accepted: Vec::new(),
            #[cfg(test)]
            installed: None,
        }
    }

    /// The tool accepted `list`.
    pub(super) fn accepted(&mut self, list: u32) {
        self.accepted.push(list);
    }

    /// The event for the page, when `done` names a list accepted in this start; `None` for any other (a stale start's,
    /// or one never accepted).
    pub(super) fn installed(&mut self, done: ActorsDone) -> Option<ActorsInstalled> {
        if !self.accepted.contains(&done.list) {
            tracing::debug!(
                "game view: actors list {} is not this start's; dropped",
                done.list
            );
            return None;
        }
        self.accepted.retain(|&list| list >= done.list);
        #[cfg(test)]
        {
            self.installed = self.installed.max(Some(done.list));
        }
        Some(ActorsInstalled {
            start: self.start,
            done,
        })
    }

    /// Tests: the start, the lists accepted and the newest installed.
    #[cfg(test)]
    pub(super) fn seen(&self) -> (u64, Vec<u32>, Option<u32>) {
        (self.start, self.accepted.clone(), self.installed)
    }
}

impl Service {
    /// W7-A: where the `game-view-actors` events go.
    pub fn with_actors(mut self, actor_events: ActorEvents) -> Self {
        self.actor_events = actor_events;
        self
    }

    /// W7-A: the page's monsters and NPCs as list `list`, for the tool of its start `start`; answered at once, the tool
    /// installing it after (its event goes to the page). Refused in words, with nothing sent, for a bad list (the tool's
    /// own checks), another start's tool ([`NOT_THIS_START`]) or a tool whose hello does not say `actors`
    /// ([`OLD_TOOL`]). A refused list changes nothing: the lists before stay as they were.
    pub fn actors(&self, start: u64, list: u32, actors: Vec<Actor>) -> CommandResult<()> {
        let op = Op::Actors { list, actors };
        if let Some(words) = op.refusal() {
            return Err(refused(&words));
        }
        let mut running = lock(&self.running);
        if !running.as_mut().is_some_and(Running::alive) {
            return Err(ended());
        }
        let run = running.as_ref().ok_or_else(ended)?;
        if run.start != start {
            return Err(CommandError::new("conflict", NOT_THIS_START));
        }
        if !run.hello.actors {
            return Err(refused(OLD_TOOL));
        }
        if run.map.is_none() {
            return Err(refused(NO_MAP));
        }
        let answer = self.ask(&mut running, op)?;
        match answer.field::<u32>("list")? {
            echoed if echoed == list => Ok(()),
            echoed => Err(CommandError::new(
                "invalid_data",
                format!("the view tool answered list {echoed} to list {list}"),
            )),
        }
    }

    /// Tests: the running tool's start, its accepted lists and the newest installed.
    #[cfg(test)]
    pub(super) fn actor_lists(&self) -> Option<(u64, Vec<u32>, Option<u32>)> {
        let running = lock(&self.running);
        Some(lock(&running.as_ref()?.link.lists).seen())
    }
}
