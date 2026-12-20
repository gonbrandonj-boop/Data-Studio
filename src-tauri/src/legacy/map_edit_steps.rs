//! Undo after a save. Each save of a map into its client's change list keeps what it did to the list
//! ([`Swap`]: the changes it took out, with their copies' bytes, and the ones it put in), so the map's tab can step
//! back over that save: the list holds again what it held before, every file of the save with it (the map, its label
//! files, the coverage its paint changed, its water layout), and the save's edits are the tab's own again, not saved.
//!
//! The copies are held in memory, under a budget the user sets ("History memory", in the History panel and in
//! Settings): past it the oldest save goes first, and a save that alone is larger is not kept. A save not kept is
//! said so, and Undo stops at it. Nothing is kept across a restart: the history is the session's.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use studio_formats::crypto::sha256;

use super::Saving;
use super::refuse_other;
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, ClientChanges, Swap};
use crate::legacy::route::bytes_now;
use crate::state::AppState;

/// The code of a step back refused because the save is no longer kept: the tab forgets it, and Undo has nothing more.
pub(crate) const GONE: &str = "gone";
/// The history memory when the user set none, in megabytes.
pub(crate) const DEFAULT_MB: u32 = 256;
/// The most the setting takes, in megabytes.
pub(crate) const MOST_MB: u32 = 16_384;
/// The most saves kept, whatever they hold: past it the oldest goes first, as when the memory is full.
pub(crate) const MOST_SAVES: usize = 1_000;

/// One save that can be stepped back over.
struct Step {
    id: u64,
    /// The client, by its index's path.
    client: PathBuf,
    entry: usize,
    /// The map's SHA-256 before the save, and after it.
    before: String,
    after: [u8; 32],
    swap: Swap,
}

/// The saves kept, the oldest first.
#[derive(Default)]
pub(crate) struct Keeper {
    next: u64,
    steps: Vec<Step>,
}

/// Why a save was not kept.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotKept {
    /// It alone holds more than the budget: the bytes it holds, and the budget.
    TooLarge(usize, usize),
    /// The budget is 0: no save is kept, also one that holds no bytes.
    Off,
}

impl Keeper {
    fn held(&self) -> usize {
        self.steps.iter().map(|s| s.swap.bytes()).sum()
    }

    /// Keeps `step` under `budget` bytes: the oldest go first. Its number, or why it was not kept. A save not kept
    /// ends what its tab could step back over, so the map's older saves go too: nothing could reach them.
    fn keep(&mut self, mut step: Step, budget: usize) -> Result<u64, NotKept> {
        let size = step.swap.bytes();
        if budget == 0 {
            self.steps.clear();
            return Err(NotKept::Off);
        }
        if size > budget {
            self.forget_map(&step.client, step.entry);
            return Err(NotKept::TooLarge(size, budget));
        }
        self.fit(budget - size);
        // A save that took no copy's place holds no bytes: the count has its own limit.
        while self.steps.len() >= MOST_SAVES {
            self.steps.remove(0);
        }
        self.next += 1;
        step.id = self.next;
        self.steps.push(step);
        Ok(self.next)
    }

    /// Lets the oldest saves go until what is held fits in `budget` bytes.
    fn fit(&mut self, budget: usize) {
        while !self.steps.is_empty() && self.held() > budget {
            self.steps.remove(0);
        }
    }

    /// Forgets the saves kept of map `entry` of the client at `client`.
    fn forget_map(&mut self, client: &Path, entry: usize) {
        (self.steps).retain(|s| !(s.client == client && s.entry == entry));
    }

    #[cfg(test)]
    fn take(&mut self, id: u64) -> Option<Step> {
        let at = self.steps.iter().position(|s| s.id == id)?;
        Some(self.steps.remove(at))
    }
}

static KEPT: Mutex<Keeper> = Mutex::new(Keeper {
    next: 0,
    steps: Vec::new(),
});

fn kept() -> std::sync::MutexGuard<'static, Keeper> {
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The history memory the user set, in megabytes ([`DEFAULT_MB`] when none is set, and where the studio has no
/// settings folder); why, when the settings are there and could not be read.
fn budget(state: &AppState) -> Result<u32, String> {
    let Some(dir) = state.settings.as_deref() else {
        return Ok(DEFAULT_MB);
    };
    crate::prefs::load(dir)
        .map(|p| p.history_mb.map_or(DEFAULT_MB, |mb| mb.min(MOST_MB)))
        .map_err(|e| e.message)
}

/// The history memory in force, in megabytes, for words: [`DEFAULT_MB`] where the settings could not be read (a save
/// then keeps nothing, and says why: [`keep`]).
pub(crate) fn budget_mb(state: &AppState) -> u32 {
    budget(state).unwrap_or(DEFAULT_MB)
}

/// `megabytes` in bytes.
fn bytes_of(megabytes: u32) -> usize {
    usize::try_from(megabytes)
        .unwrap_or(usize::MAX)
        .saturating_mul(1 << 20)
}

fn megabytes(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / f64::from(1u32 << 20))
}

/// Keeps what the save of map `entry` of client `id` did to the list. The step's number for the tab, else the
/// sentence the save's message ends with.
pub(super) fn keep(
    state: &AppState,
    id: u64,
    entry: usize,
    (before, after): (&str, [u8; 32]),
    swap: Result<Swap, String>,
) -> Result<u64, String> {
    let client = state
        .archive(id)
        .map(|a| a.canonical.clone())
        .map_err(|e| format!(" Undo will not step back over this save: {}", e.message))?;
    // Not kept, it ends what the tab could step back over: the map's older saves go with it.
    let not_kept = |why: String| {
        kept().forget_map(&client, entry);
        format!(" Undo will not step back over this save: {why}")
    };
    let swap = swap.map_err(|why| {
        not_kept(format!(
            "what it took the place of in the change list could not be kept ({why})."
        ))
    })?;
    let mb = budget(state).map_err(|why| {
        not_kept(format!(
            "the history memory's size could not be read ({why})."
        ))
    })?;
    let step = Step {
        id: 0,
        client,
        entry,
        before: before.to_ascii_lowercase(),
        after,
        swap,
    };
    kept()
        .keep(step, bytes_of(mb))
        .map_err(|why| match why {
            NotKept::TooLarge(size, _) => format!(
                " Undo will not step back over this save: what it replaced takes {}, more than the history memory \
                 ({mb} MB, set in the History panel).",
                megabytes(size)
            ),
            NotKept::Off => " Undo will not step back over this save: the history memory is set to 0 MB (in the \
                             History panel)."
                .to_owned(),
        })
}

/// The history memory was set to `mb` megabytes: the oldest saves kept go until the rest fit; with 0, all of them.
pub(crate) fn fit(mb: u32) {
    let mut keeper = kept();
    match mb {
        0 => keeper.steps.clear(),
        mb => keeper.fit(bytes_of(mb.min(MOST_MB))),
    }
}

/// What stepping back over a save left.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapBack {
    pub changes: ClientChanges,
    /// The map's SHA-256 now: the file the save's edits began on.
    pub base: String,
    /// The client's index as read.
    pub seen: String,
    pub message: String,
}

/// What the history holds now, for the tab and for Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    pub saves: usize,
    pub bytes: usize,
    pub budget_mb: u32,
    /// Which of the steps asked about are still kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<usize>,
}

/// What is kept now; with `steps`, how many of those are.
pub(crate) fn held(state: &AppState, steps: &[u64]) -> Held {
    let keeper = kept();
    Held {
        saves: keeper.steps.len(),
        bytes: keeper.held(),
        budget_mb: budget_mb(state),
        kept: (!steps.is_empty()).then(|| {
            (steps.iter())
                .filter(|id| keeper.steps.iter().any(|s| s.id == **id))
                .count()
        }),
    }
}

/// Forgets every save kept for the client at `client`: it was closed, or saved (its change list is written into it
/// and holds nothing to step back to).
pub(crate) fn forget(client: &Path) {
    kept().steps.retain(|s| s.client != client);
}

/// Steps back over save `step` of the map `entry` (named `name`) of client `id`: the change list holds again what it
/// held before that save. Refused, with nothing changed, when the save is no longer kept, or the map or the list is
/// not as that save left it.
pub(crate) fn back(
    state: &AppState,
    id: u64,
    (entry, name): (usize, Option<&str>),
    step: u64,
) -> CommandResult<MapBack> {
    let archive = state.archive(id)?;
    let _one = Saving::start(&archive.canonical)?;
    let title = archive.pack.display_name(entry);
    refuse_other(name, &title)?;
    let seen = hex::encode(archive.pack.client().index_sha256());
    let client = archive.canonical.clone();
    // The list is taken before the saves kept are, here as in a save of the client, which holds its list while it
    // lets go of the saves kept for it (save.rs): taken the other way round, each would wait for the other for good.
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let mut keeper = kept();
    let Some(at) =
        (keeper.steps.iter()).position(|s| s.id == step && s.client == client && s.entry == entry)
    else {
        return Err(CommandError::new(
            GONE,
            format!(
                "The studio no longer holds {title} as it was before that save, so Undo stops here: the history \
                 memory ({} MB, set in the History panel) let it go for later saves or a smaller size, or the \
                 client was saved or opened again since. Nothing was changed.",
                budget_mb(state)
            ),
        ));
    };
    let now = sha256(&bytes_now(state, id, entry)?);
    if now != keeper.steps[at].after {
        return Err(CommandError::new(
            "conflict",
            format!(
                "{title} changed since that save (by another tab, or in the change list), so Undo does not step \
                 back over it. Nothing was changed."
            ),
        ));
    }
    let changes = keeper.steps[at]
        .swap
        .back_held(id, &archive, &work)
        .map_err(|e| CommandError {
            // The list is not as that save left it: a conflict, as the map's own bytes are above.
            code: match e.code {
                "invalid_input" => "conflict",
                code => code,
            },
            message: format!(
                "Undo did not step back over the save of {title}: {}. Nothing was changed.",
                e.message
            ),
            ..e
        })?;
    let done = keeper.steps.remove(at);
    drop(keeper);
    // The step back is done: nothing after it may answer as a refusal. A map that cannot be read again here is taken
    // as the one the save began on, which the list now names; the tab's next reading checks it against that.
    let base = bytes_now(state, id, entry)
        .map_or_else(|_| done.before.clone(), |bytes| hex::encode(sha256(&bytes)));
    let same = base.eq_ignore_ascii_case(&done.before);
    Ok(MapBack {
        changes,
        base,
        seen,
        message: match same {
            true => format!(
                "Undo stepped back over the last save of {title}: the change list holds it as it was before that \
                 save, and that save's edits are in this tab again, not saved."
            ),
            false => format!(
                "Undo took the last save of {title} out of the change list, but the map there is not the one that \
                 save began on: its edits are in this tab, and may not apply."
            ),
        },
    })
}

#[cfg(test)]
impl Keeper {
    pub(crate) fn sizes(&self) -> Vec<usize> {
        self.steps.iter().map(|s| s.swap.bytes()).collect()
    }
}

#[cfg(test)]
pub(crate) fn keep_in(keeper: &mut Keeper, swap: Swap, budget: usize) -> Result<u64, NotKept> {
    let step = Step {
        id: 0,
        client: PathBuf::new(),
        entry: 0,
        before: String::new(),
        after: [0; 32],
        swap,
    };
    keeper.keep(step, budget)
}

#[cfg(test)]
pub(crate) fn taken(keeper: &mut Keeper, id: u64) -> bool {
    keeper.take(id).is_some()
}
