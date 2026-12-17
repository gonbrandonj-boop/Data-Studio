//! How an encrypted data.sah is opened when no recipe was given: the ladder of rungs, cheapest first.
//!
//! 1. Plain or scrambled ([`crate::sah::Sah::parse`], before this module).
//! 2. Key profiles ([`Profiles`]): a recipe the app saved for a key file, found by the key file's fingerprint.
//! 3. Library recipes: recipe files the app knows, each tried with each key file bound to its one role.
//! 4. The structured search over the declared common space (`space.json`, [`Space`]): derivations of each key file,
//!    then every cipher, mode, IV source and data start tested on the first plain bytes only, then each survivor grown
//!    into whole recipes run by the engine ([`super::doc::RecipeDoc`]), the only executor.
//! 5. A recipe is found only when the engine opens the file with it and the index reads whole: a tag checked over all
//!    of the data, each chunk's tag, or the index's structure. A magic alone never verifies.
//! 6. When none is found, a ranked shortlist of near misses, each with what passed and what failed.
//!
//! Nothing here knows any one format: what the search may try is the space's data, never code.
//!
//! The old AES search ([`aes`]) stays as its own rung, run by [`super::open`].

mod aes;
mod build;
mod deep;
pub mod hints;
mod keys;
mod modes;
mod probe;
mod profiles;
mod run;
mod scan;
mod solve;
pub mod space;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub(super) use aes::{CHEAP_STAGES, STAGES, stage};
pub use hints::{EvidenceSource, Hints};
pub use profiles::{Profile, Profiles, fingerprint};
pub use solve::{Found, NearMiss};
pub use space::Space;

use super::doc::RecipeDoc;

/// How long a quick search may take before it gives up (a release build; a debug build gets more).
pub const QUICK_BUDGET: Duration =
    Duration::from_secs(if cfg!(debug_assertions) { 300 } else { 25 });
/// How long a deep search runs before it stops and saves its place (resumed by running it again).
pub const DEEP_BUDGET: Duration = Duration::from_secs(30 * 60);
/// How many near misses a shortlist keeps.
pub const SHORTLIST: usize = 12;
/// The costliest tier of derivations a quick search tries (`space.json`'s `tier`); a deep one tries them all.
pub const QUICK_TIER: u8 = 2;

/// How a search runs.
#[derive(Clone)]
pub struct Options {
    /// A deep search: every tier, every data start, the costly IV sources; resumable from its checkpoint.
    pub deep: bool,
    /// How long the search may take ([`QUICK_BUDGET`] by default; a deep one is given [`DEEP_BUDGET`] or its own).
    /// A deep search that stops at it saves its place.
    pub budget: Duration,
    /// The most derivations tried in this run (a deep search's slice of work), `None` for no limit.
    pub max_units: Option<usize>,
    /// Set to stop: the search ends soon after, at the next derivation or candidate, and a deep one saves its place.
    pub cancel: Arc<AtomicBool>,
    /// Where a deep search keeps its place (JSON). Ignored by a quick one.
    pub checkpoint: Option<PathBuf>,
    /// The space searched; the built-in one when `None`.
    pub space: Option<Arc<Space>>,
    pub profiles: Profiles,
    /// Recipe files to try with each key file before the search.
    pub library: Vec<RecipeDoc>,
    /// Where hints come from (the order to try ciphers, modes and data starts in).
    pub evidence: Vec<Arc<dyn EvidenceSource>>,
    /// How many threads; 0 for as many as the machine has.
    pub threads: usize,
    /// Measure where the search's time goes ([`Stats::profile`]).
    pub profile: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            deep: false,
            budget: QUICK_BUDGET,
            max_units: None,
            cancel: Arc::new(AtomicBool::new(false)),
            checkpoint: None,
            space: None,
            profiles: Profiles::default(),
            library: Vec::new(),
            evidence: Vec::new(),
            threads: 0,
            profile: false,
        }
    }
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("deep", &self.deep)
            .field("budget", &self.budget)
            .field("max_units", &self.max_units)
            .field("checkpoint", &self.checkpoint)
            .field("profiles", &self.profiles.entries.len())
            .field("library", &self.library.len())
            .field("evidence", &self.evidence.len())
            .field("threads", &self.threads)
            .field("profile", &self.profile)
            .finish_non_exhaustive()
    }
}

/// What a search did.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    /// Work items (a key derivation under one pass of modes) tried, this run and any it resumed, of how many the search
    /// has.
    pub units_tried: usize,
    pub units_total: usize,
    /// Candidates whose first plain bytes passed.
    pub hits: usize,
    pub millis: u64,
    /// Whether every derivation was tried (a quick search may stop at its time limit).
    pub complete: bool,
    pub cancelled: bool,
    /// Whether it took up a deep search's saved place.
    pub resumed: bool,
    /// Why a saved place was set aside, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Where the time went (thread time, summed), when [`Options::profile`] asked: costliest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profile: Vec<Cost>,
}

/// Thread time spent on one part of the search.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cost {
    pub what: String,
    pub micros: u64,
    pub count: u64,
}

/// Collects [`Cost`]s across threads; a no-op when off.
#[derive(Default)]
pub(crate) struct Meter(Option<std::sync::Mutex<std::collections::HashMap<String, (u64, u64)>>>);

impl Meter {
    pub fn new(on: bool) -> Self {
        Self(on.then(Default::default))
    }

    pub fn on(&self) -> bool {
        self.0.is_some()
    }

    /// Adds the time since `t` to `what`.
    pub fn add(&self, what: impl FnOnce() -> String, t: Option<std::time::Instant>) {
        let (Some(m), Some(t)) = (&self.0, t) else {
            return;
        };
        let us = t.elapsed().as_micros() as u64;
        let mut m = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let e = m.entry(what()).or_default();
        e.0 += us;
        e.1 += 1;
    }

    /// A start time, when on.
    pub fn start(&self) -> Option<std::time::Instant> {
        self.on().then(std::time::Instant::now)
    }

    pub fn costs(self) -> Vec<Cost> {
        let Some(m) = self.0 else {
            return Vec::new();
        };
        let mut v: Vec<Cost> = m
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .into_iter()
            .map(|(what, (micros, count))| Cost {
                what,
                micros,
                count,
            })
            .collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.micros));
        v
    }
}

/// What a search found: the recipe that opened the file, or the near misses.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub found: Option<Found>,
    pub shortlist: Vec<NearMiss>,
    pub stats: Stats,
}

/// The recipe that opens `file` with one of the key files `keys` (their bytes as they are on disk), as `reads` takes
/// the plain bytes (an index that reads whole; it returns how many bytes of noise follow the index, 0 for none), by
/// the rungs above (2 to 6). An error only for a bad space or a
/// checkpoint it cannot write; a bad checkpoint is set aside and the search starts afresh.
pub fn detect(
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    reads: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    options: &Options,
) -> Result<Outcome, String> {
    let started = std::time::Instant::now();
    // An empty index is chance (a wrong key's stream inflating to a few bytes that read as an index with no files):
    // over the billions of layouts tried, some do. A true reading holds files; what follows its index (a long tail
    // the format keeps, or a data end overshot) is weighed only between readings of one layout (the least noise
    // wins). An empty archive is refused rather than risk a wrong open.
    let reads = &|p: &[u8]| {
        reads(p).filter(|_| crate::sah::Sah::parse_plain(p).is_ok_and(|s| !s.files().is_empty()))
    };
    if let Some(found) = profiles::try_rungs(file, keys, reads, options) {
        return Ok(Outcome {
            found: Some(found),
            shortlist: Vec::new(),
            stats: Stats {
                millis: started.elapsed().as_millis() as u64,
                complete: true,
                ..Stats::default()
            },
        });
    }
    let space = match &options.space {
        Some(s) => Arc::clone(s),
        None => Arc::new(Space::built_in()),
    };
    run::search(&space, file, keys, reads, options, started)
}

/// The key, bound to the recipe the quick search finds for `file` with the key files of `keys` (a key with a recipe
/// is not searched), as [`detect`] finds it; else why not, in words (`None` when no key could be searched). The search
/// is quick (its time bounded) and stops when `cancel` is set.
pub(crate) fn open_searched(
    file: &[u8],
    keys: &[super::SahKey],
    noise: &(dyn Fn(&[u8]) -> Option<usize> + Sync),
    cancel: &Arc<AtomicBool>,
) -> Result<super::SahKey, Option<String>> {
    // Only keys that state no layout or recipe: a stated one that fails says why itself, and a search past what the
    // user stated would hide that and cost the whole budget.
    let files: Vec<Zeroizing<Vec<u8>>> = keys
        .iter()
        .filter(|k| k.layout().is_none() && k.recipe().is_none())
        .flat_map(super::SahKey::search_bytes)
        .collect();
    if files.is_empty() {
        return Err(None);
    }
    let options = Options {
        deep: false,
        // shortcut: a debug build (tests, `tauri dev`) gives up after 3 s and finds little; the search is meant for
        // optimised builds, where it runs the full quick budget.
        budget: if cfg!(debug_assertions) {
            Duration::from_secs(3)
        } else {
            QUICK_BUDGET
        },
        cancel: Arc::clone(cancel),
        ..Options::default()
    };
    let outcome = detect(file, &files, noise, &options).map_err(Some)?;
    let Some(found) = outcome.found else {
        return Err(Some(gave_up(&outcome)));
    };
    let raw = files.get(found.key_file).ok_or(None)?;
    super::SahKey::with_recipe(found.recipe, vec![(found.role, raw.to_vec())])
        .map_err(|e| Some(e.to_string()))
}

/// Why a search found nothing, in words: how far it went and its nearest misses (never a key's bytes).
pub fn gave_up(outcome: &Outcome) -> String {
    let s = &outcome.stats;
    let how = if s.cancelled {
        "was stopped"
    } else if s.complete {
        "tried every layout it knows"
    } else {
        "gave up at its time limit"
    };
    let mut out = format!(
        "The studio's search of common layouts {how} after {:.1} s ({} of {} key derivations and mode passes tried), and none opened it",
        s.millis as f64 / 1000.0,
        s.units_tried,
        s.units_total
    );
    if outcome.shortlist.is_empty() {
        out.push('.');
        return out;
    }
    out.push_str(". Nearest misses:");
    for (i, n) in outcome.shortlist.iter().take(3).enumerate() {
        out.push_str(&format!(" {}. {} (failed: {});", i + 1, n.words, n.failed));
    }
    out.pop();
    out.push('.');
    out
}

/// [`detect`] for a data.sah: the plain bytes must read as an index whole (its files within `saf_len` bytes, when
/// given), and the one with the least noise after it is taken.
pub fn detect_index(
    file: &[u8],
    keys: &[Zeroizing<Vec<u8>>],
    saf_len: Option<u64>,
    options: &Options,
) -> Result<Outcome, String> {
    detect(
        file,
        keys,
        &|p| crate::sah::read::index_noise(p, saf_len),
        options,
    )
}
