//! Real (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail): EP4's `Skill.SData` and `NpcQuest.SData`, each copied out of its client's archive
//! into a temporary folder, open from disk; one edit is saved over the copy as only that value's bytes, and no Save a
//! copy of the old table is written. The samples are only read.
#![allow(clippy::unwrap_used)]

use std::path::Path;

use crate::state::AppState;

/// A profile; a file opens editable through the built-in layout.
pub(super) fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}
