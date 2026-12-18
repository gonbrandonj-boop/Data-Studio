//! Opening a client's `data.spk`: with no key notes, read only, and in Recent without a data.saf.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::tests::{refusal, state};
use super::{changes, places};
use crate::commands::legacy_open::open;

/// A data.spk has no data.saf beside it, and Recent does not call it gone for that.
#[test]
fn a_spk_needs_no_saf_beside_it() {
    let client = tempfile::tempdir().unwrap();
    let spk = client.path().join("data.spk");
    std::fs::write(&spk, b"x").unwrap();
    assert_eq!(places::sah_of(&spk).unwrap(), spk);
    assert!(places::is_spk(&spk));
}

/// The real data.spk (`STUDIO_SPK`) opens, with nothing more, through the open command, its files read, and a
/// change is never written into it.
#[test]
#[ignore = "needs a real data.spk"]
fn a_real_spk_opens_read_only() {
    let var = |n: &str| std::env::var_os(n).unwrap_or_else(|| panic!("{n} is not set"));
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let spk = Path::new(&var("STUDIO_SPK")).to_path_buf();
    let view = open(&state, &spk).unwrap();
    let archive = state.archive(view.id).unwrap();
    assert!(archive.pack.client().is_spk());
    let first = archive.pack.read_entry(0).unwrap();
    assert_eq!(first.len() as u64, archive.pack.entries()[0].size);
    let work = changes::work_of(&state, &archive).unwrap();
    let why = refusal(changes::write(&work, &changes::ChangeList::default()));
    assert!(why.contains("read only"), "{why}");
    assert!(
        places::recent(profile.path())
            .iter()
            .all(|r| r.gone.is_none())
    );
}
