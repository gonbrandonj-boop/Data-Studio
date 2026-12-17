//! Imports. An SData the game reads raw is stored raw, and
//! the size bound and the envelope follow the reader of the episode that reads the name.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::Sah;
use studio_formats::sdata::{envelope, file as sdata_file};

use super::changes::view;
use super::changes_more1_tests::work;
use super::changes_tests::{kept, seen, write};
use super::import::{import, replace};
use super::tests::{Saf, folder, refusal, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const BODY: &[u8] = b"THE PLAIN BODY OF A TABLE";

/// A client whose root holds `files`.
fn client_of(dir: &Path, files: &[(&[u8], Vec<u8>)]) -> PathBuf {
    let mut saf = Saf::default();
    let entries = files.iter().map(|(n, b)| saf.file(n, b)).collect();
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", entries, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// The bytes the list keeps for its last change, whether the studio sealed them, and the change's words.
fn last_copy(state: &AppState, id: u64) -> (Vec<u8>, bool, String) {
    let list = kept(state, id);
    let copy = list.changes.last().unwrap().change.copy().unwrap().clone();
    let bytes = std::fs::read(work(state, id).join("changes").join(&copy.file)).unwrap();
    let text = view(state, id).unwrap().rows.last().unwrap().text.clone();
    (bytes, copy.sealed, text)
}

/// The plain entries the game reads raw or plain, and one of Episode 8's own envelope that is plain.
fn plain_client(dir: &Path) -> (AppState, u64) {
    let old = b"OLD TABLE BODY".to_vec();
    let sah = client_of(
        &dir.join("EP"),
        &[
            (b"GuildHouse.SData", old.clone()),
            (b"DBDropData.SData", old.clone()),
            (b"Monster.SData", old.clone()),
            (b"DBSkillData.SData", old),
        ],
    );
    let state = state(&dir.join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id)
}

/// An enveloped import under a name the game reads raw, over a plain entry or as a new file, is opened (from either
/// envelope) and stored as its plain body: GuildHouse.SData is read raw, and
/// Episode 8 opens its DB tables but the four of its own envelope with none. Over any plain
/// entry of a name not in Episode 8's own envelope, the game read the plain original, so the body goes plain too.
#[test]
fn ma_an_sdata_the_game_reads_raw_is_stored_raw_from_either_envelope() {
    let legacy = envelope::seal(BODY).unwrap();
    let db = sdata_file::sealed_as("DBItemData.SData", BODY).unwrap();
    for (entry, name, bytes) in [
        (0, "GuildHouse.SData", &legacy),
        (0, "GuildHouse.SData", &db),
        (1, "DBDropData.SData", &legacy),
        (2, "Monster.SData", &legacy),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (state, id) = plain_client(dir.path());
        let file = write(&dir.path().join("in").join(name), bytes);
        replace(&state, id, &seen(&state, id), entry, &file).unwrap();
        let (stored, sealed, text) = last_copy(&state, id);
        assert_eq!(stored, BODY, "{name} over its plain entry");
        assert!(!sealed);
        assert!(text.contains("opened from its SData envelope"), "{text}");
    }
    for name in [
        "GuildHouse.SData",
        "DBDropData.SData",
        "dbdropdata (2).SData",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let sah = client_of(&dir.path().join("EP"), &[(b"Item.SData", legacy.clone())]);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        let file = write(&dir.path().join("in").join(name), &legacy);
        import(&state, id, &seen(&state, id), 0, &[file], &[], None).unwrap();
        assert_eq!(last_copy(&state, id).0, BODY, "a new {name}");
    }
    // A plain one stays as it is; one whose envelope opens in neither form is refused.
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = plain_client(dir.path());
    let s = seen(&state, id);
    replace(
        &state,
        id,
        &s,
        0,
        &write(&dir.path().join("in").join("g"), BODY),
    )
    .unwrap();
    let (stored, sealed, text) = last_copy(&state, id);
    assert!(
        stored == BODY && !sealed && !text.contains("opened"),
        "{text}"
    );
    let mut broken = legacy.clone();
    broken.truncate(envelope::SIGNATURE.len() + 4);
    let why = refusal(replace(
        &state,
        id,
        &s,
        1,
        &write(&dir.path().join("in").join("b"), &broken),
    ));
    assert!(why.contains("does not open in either SData form"), "{why}");
}

/// A plain body under a name of Episode 8's own envelope is sealed in it, over a plain entry too (EP8 reads those
/// four through `DecodeEnvelope` alone).
#[test]
fn mb_a_plain_table_of_episode_8_s_own_envelope_is_sealed_over_a_plain_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = plain_client(dir.path());
    let file = write(&dir.path().join("in").join("DBSkillData.SData"), BODY);
    replace(&state, id, &seen(&state, id), 3, &file).unwrap();
    let (stored, sealed, _) = last_copy(&state, id);
    assert!(sealed);
    assert_eq!(&envelope::open_db(&stored).unwrap()[..BODY.len()], BODY);
}

/// The 16 MiB bound is the legacy reader's (`DecodeLegacySData`); Episode 8's
/// `DecodeEnvelope` has none, and its DBItemData sample is already 16,227,760 bytes. A table
/// of Episode 8's own envelope over 16 MiB goes in, sealed; a legacy one is refused, naming the legacy reader.
#[test]
fn mb_the_size_bound_follows_the_episode_s_reader() {
    let big = vec![7u8; envelope::MAX_FILE + 16];
    let dir = tempfile::tempdir().unwrap();
    let sah = client_of(&dir.path().join("EP"), &[(b"readme.txt", b"R".to_vec())]);
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    let s = seen(&state, id);
    let file = write(&dir.path().join("in").join("DBItemData.SData"), &big);
    import(&state, id, &s, 0, &[file], &[], None).unwrap();
    let (stored, sealed, _) = last_copy(&state, id);
    assert!(sealed && stored.len() > big.len());
    let file = write(&dir.path().join("in").join("Item.SData"), &big);
    let why = refusal(import(&state, id, &s, 0, &[file], &[], None));
    assert!(why.contains("16 MiB") && why.contains("legacy"), "{why}");
}
