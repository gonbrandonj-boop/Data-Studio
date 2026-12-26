//! An old client open beside other work: nothing is written into its folder, a project
//! answers its lookups from its own files and keeps the client open, every change is refused in one set of words, and a
//! second open records the index the open tab shows.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sah::{Sah, SahFile};

use super::places::{self, Place};
use super::tests::{client, listing, refusal, state};
use crate::commands::archive::{close, refuse_extract_into_client};
use crate::commands::legacy_open::open;
use crate::project::refuse_export_into;

/// No export or extraction lands in or under the folder of a client open now; beside it, and once it closed, they do.
#[test]
fn nothing_is_exported_or_extracted_into_an_open_clients_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let ep = dir.path().join("EP");
    let id = open(&state, &client(&ep, false)).unwrap().id;
    let before = listing(&ep);
    for target in [
        ep.join("FireA02.png"),
        ep.clone(),
        ep.join("Effect").join("x.wav"),
    ] {
        let refused = refusal(refuse_export_into(&state, &target, "The export file"));
        assert!(
            refused.starts_with("The export file")
                && refused.contains("inside the old client's folder"),
            "{refused}"
        );
    }
    let refused = refusal(refuse_extract_into_client(&state, &ep.join("out")));
    assert!(
        refused.starts_with("The extraction folder")
            && refused.contains("inside the old client's folder"),
        "{refused}"
    );
    // The way out names the client's tab too.
    assert!(
        refused.ends_with("Close the client's tab here, or choose a folder outside it."),
        "{refused}"
    );
    refuse_export_into(
        &state,
        &dir.path().join("exports").join("x.png"),
        "The export file",
    )
    .unwrap();
    assert_eq!(listing(&ep), before);
    close(&state, id).unwrap();
    refuse_export_into(&state, &ep.join("FireA02.png"), "The export file").unwrap();
}

/// Opening a client that is open already records the index its tab shows, even when data.sah changed meanwhile.
#[test]
fn a_second_open_records_the_index_the_open_tab_shows() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let sah = client(&dir.path().join("EP"), false);
    let first = open(&state, &sah).unwrap();
    let facts = first.client.clone().unwrap();
    assert_eq!(facts.name, "EP");
    let mut index = Sah::read(&sah).unwrap();
    index.root.files.push(SahFile {
        name: b"new.txt\0".to_vec(),
        offset: 0,
        size: 5,
        kept: 0,
    });
    // Another program cannot change data.sah while the client is open (on Linux it can); the second open still
    // answers before reading anything.
    assert_eq!(
        std::fs::write(&sah, index.to_bytes().unwrap()).is_err(),
        cfg!(windows)
    );
    let again = open(&state, &sah.with_extension("saf")).unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(again.client.unwrap().index_sha256, facts.index_sha256);
    let text =
        std::fs::read_to_string(places::folder(&profile, &facts.place).join("place.json")).unwrap();
    let recorded: Place = serde_json::from_str(&text).unwrap();
    assert_eq!(recorded.index_sha256, facts.index_sha256);
}
