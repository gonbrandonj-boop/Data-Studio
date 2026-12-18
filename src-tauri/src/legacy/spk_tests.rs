//! Opening a client's `data.spk`: only with the user's key notes, read only, and in Recent without a data.saf.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::tests::{refusal, state};
use super::{changes, places};
use crate::commands::legacy_open::{SPK_KEYS_NEEDED, open_with};

/// A data.spk opened with no key notes is refused, and the window is asked for them: nothing is read.
#[test]
fn a_spk_without_key_notes_asks_for_them() {
    let (profile, client) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let spk = client.path().join("data.spk");
    std::fs::write(&spk, b"not read").unwrap();
    let state = state(profile.path());
    let result = open_with(&state, &spk, None);
    assert_eq!(
        result.as_ref().err().map(|e| e.code.to_string()),
        Some("spk_keys".to_string())
    );
    assert!(refusal(result).contains(SPK_KEYS_NEEDED));
}

/// Key notes that do not name the four keys are refused without a key in the words.
#[test]
fn key_notes_without_the_keys_are_refused() {
    let (profile, client) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let spk = client.path().join("data.spk");
    std::fs::write(&spk, b"not read").unwrap();
    let notes = client.path().join("notes.md");
    std::fs::write(
        &notes,
        "| Index AES-GCM | `00112233445566778899aabbccddeeff` |\n",
    )
    .unwrap();
    let why = refusal(open_with(&state(profile.path()), &spk, Some(&notes)));
    assert!(why.contains("key notes"), "{why}");
    assert!(!why.contains("0011"), "{why}");
}

/// A data.spk has no data.saf beside it, and Recent does not call it gone for that.
#[test]
fn a_spk_needs_no_saf_beside_it() {
    let client = tempfile::tempdir().unwrap();
    let spk = client.path().join("data.spk");
    std::fs::write(&spk, b"x").unwrap();
    assert_eq!(places::sah_of(&spk).unwrap(), spk);
    assert!(places::is_spk(&spk));
}

/// The real data.spk (`STUDIO_SPK`, key notes `STUDIO_SPK_KEYS`) opens through the open command, its files read, and a
/// change is never written into it.
#[test]
#[ignore = "needs a real data.spk and its key notes"]
fn a_real_spk_opens_read_only() {
    let var = |n: &str| std::env::var_os(n).unwrap_or_else(|| panic!("{n} is not set"));
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let spk = Path::new(&var("STUDIO_SPK")).to_path_buf();
    let view = open_with(&state, &spk, Some(Path::new(&var("STUDIO_SPK_KEYS")))).unwrap();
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
