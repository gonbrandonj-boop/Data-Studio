//! The old-client page's game view says when the change list holds what the game
//! does not draw yet, never draws another file than the one shown, is stopped and refused by an extracted
//! folder's save as by a data.sah client's, says its saving words while a save has let go of the client, and gives
//! the tool the client the studio pinned. Made-up clients only, in temporary folders, and the fake tool.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use studio_formats::crypto::sha256;

use super::GameFile;
use super::service::{GameViewState, Service};
use super::tests::{Recorder, tool};
use crate::commands::archive::canonical;
use crate::commands::legacy_open::open;
use crate::legacy::route::tests::{Folders, client_of};
use crate::state::AppState;

const AT: &str = "2026-12-13 12.00.00";

fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// The open archive `id`'s `nth` entry named `name`.
fn entry(state: &AppState, id: u64, name: &str, nth: usize) -> usize {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    let all: Vec<usize> = (0..pack.entries().len())
        .filter(|&i| pack.display_name(i) == name)
        .collect();
    all[nth]
}

fn opened(state: &AppState, dir: &Path, folders: &Folders<'_>) -> (u64, PathBuf) {
    let sah = client_of(dir, folders);
    (open(state, &sah).unwrap().id, sah)
}

fn seen(state: &AppState, id: u64) -> String {
    let archive = state.archive(id).unwrap();
    hex::encode(archive.pack.client().index_sha256())
}

fn words(state: &AppState, file: GameFile) -> String {
    super::file_source(state, file).unwrap_err().message
}

/// A Replace of `entry` (now `was`) by `bytes` in the client's change list, as LegacyMapEdit's Save stages it.
fn stage(state: &AppState, id: u64, entry: usize, was: &[u8], bytes: &[u8]) {
    let part = crate::legacy::tables::Part {
        entry,
        was: sha256(was),
        bytes: bytes.to_vec(),
    };
    crate::legacy::tables::stage_files(state, id, vec![part]).unwrap();
}

/// The game draws the client as it holds it, so the page says when the change list holds the map's own copy (which
/// the studio draws) or any other change; Game stays (a note, not a refusal).
#[test]
fn the_change_list_is_said_beside_the_game_view() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (id, _) = opened(
        &state,
        &dir.path().join("EP6"),
        &[("world", vec![("3.wld", b"WLD".to_vec())])],
    );
    let three = GameFile {
        archive_id: id,
        entry: entry(&state, id, r"world\3.wld", 0),
    };
    let view = |state: &AppState| super::file_view(state, three).unwrap();
    assert_eq!(view(&state).map, 3);
    assert_eq!(view(&state).note, None, "nothing staged");
    assert_eq!(view(&state).drawn, None);
    crate::legacy::changes::create_folder(&state, id, &seen(&state, id), 0, "New").unwrap();
    assert_eq!(
        view(&state).note.as_deref(),
        Some(
            "The game draws this client as it holds it: the 1 change(s) in its change list show in the game once the \
             client is saved."
        )
    );
    // A tool that draws the page's edits draws this file, not the list's other changes.
    let others = r"The game draws your edits to world\3.wld: the 1 other change(s) in the change list show in the game once the client is saved.";
    assert_eq!(view(&state).drawn.as_deref(), Some(others));
    stage(&state, id, three.entry, b"WLD", b"WLD2");
    assert_eq!(
        view(&state),
        super::FileView {
            map: 3,
            note: Some(
                r"The game draws map 3 as the client holds it: the change list's copy of world\3.wld, which the studio draws, shows in the game once the client is saved."
                    .into()
            ),
            drawn: Some(others.into()),
        },
        "its own copy is drawn: still one other change"
    );
}

/// The game keys a folder's files by their 32-bit NameHash and keeps the later, and a
/// folder listed again drops the earlier listing's files: such a world file is never drawn in place of
/// another, Game is greyed in the client tree's words.
#[test]
fn a_file_the_game_reads_as_another_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    // `dfrdlzb` and `3.wld` hash alike: the game reads the later for both names.
    assert_eq!(
        studio_formats::sah::name_hash(b"dfrdlzb"),
        studio_formats::sah::name_hash(b"3.wld")
    );
    let (id, _) = opened(
        &state,
        &dir.path().join("EP6"),
        &[(
            "world",
            vec![("3.wld", b"WLD".to_vec()), ("dfrdlzb", b"X".to_vec())],
        )],
    );
    let said = words(
        &state,
        GameFile {
            archive_id: id,
            entry: entry(&state, id, r"world\3.wld", 0),
        },
    );
    assert!(
        said.starts_with("The game does not read this file as map 3. Its name and dfrdlzb"),
        "{said}"
    );
    let (id, _) = opened(
        &state,
        &dir.path().join("EP5"),
        &[
            ("world", vec![("3.wld", b"WLD".to_vec())]),
            ("world", vec![("4.wld", b"WLD".to_vec())]),
        ],
    );
    let said = words(
        &state,
        GameFile {
            archive_id: id,
            entry: entry(&state, id, r"world\3.wld", 0),
        },
    );
    assert!(
        said.starts_with(
            "The game does not read this file as map 3. data.sah lists its folder world again"
        ),
        "{said}"
    );
    let four = GameFile {
        archive_id: id,
        entry: entry(&state, id, r"world\4.wld", 0),
    };
    assert_eq!(super::file_source(&state, four).unwrap().1, 4);
}

/// A service whose page presses Start again as it hears the save's stop (for the file route): what the
/// file's source and the start then say.
fn pressing_start_again(
    state: &Arc<AppState>,
    file: GameFile,
) -> (Arc<Service>, Arc<Mutex<Vec<String>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let service = Arc::new_cyclic(|me: &std::sync::Weak<Service>| {
        let (me, state, heard) = (me.clone(), state.clone(), heard.clone());
        let mut service = Service::new(Arc::new(move |e: GameViewState| {
            let Some(service) = me
                .upgrade()
                .filter(|_| e.reason.as_deref() == Some(super::CLOSED_TO_SAVE))
            else {
                return;
            };
            let said = match super::file_args(&state, file, 3, [0.0; 2], 9) {
                Err(e) => e.message,
                Ok(shown) => (service.start(&state, &tool(), shown, Box::new(Recorder::default())))
                    .map_or_else(|e| e.message, |_| "started".into()),
            };
            heard.lock().unwrap().push(said);
        }));
        service.fake = Some("holds");
        service
    });
    (service, heard)
}

/// A Start pressed while a data.sah client's save has let go of it gets its saving words, not "archive N is not open".
#[test]
fn a_start_while_the_save_has_let_go_gets_the_saving_words() {
    let dir = tempfile::tempdir().unwrap();
    let state = Arc::new(state(dir.path()));
    let (id, _) = opened(
        &state,
        &dir.path().join("EP6"),
        &[("world", vec![("3.wld", b"WLD".to_vec())])],
    );
    let three = GameFile {
        archive_id: id,
        entry: entry(&state, id, r"world\3.wld", 0),
    };
    crate::legacy::changes::create_folder(&state, id, &seen(&state, id), 0, "New").unwrap();
    let (service, heard) = pressing_start_again(&state, three);
    let shown = super::file_args(&state, three, 3, [0.0; 2], 5).unwrap();
    service
        .start(&state, &tool(), shown, Box::new(Recorder::default()))
        .unwrap();
    let saved = super::save_client(&state, &service, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(*heard.lock().unwrap(), [super::BEING_SAVED]);
    assert_eq!(
        super::file_source(&state, three).unwrap().1,
        3,
        "found again once saved"
    );
    service.stop();
}

/// The tool gets the client the studio pinned when it opened it, not the path as typed: a junction re-pointed since
/// cannot show another client's map.
#[test]
fn the_tool_gets_the_client_the_studio_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let real = dir.path().join("EP6");
    client_of(&real, &[("world", vec![("3.wld", b"WLD".to_vec())])]);
    let link = dir.path().join("link");
    junction(&link, &real);
    let id = open(&state, &link.join("data.sah")).unwrap().id;
    let three = GameFile {
        archive_id: id,
        entry: entry(&state, id, r"world\3.wld", 0),
    };
    let pinned = super::plain_path(&canonical(&real.join("data.sah")));
    assert_eq!(super::file_source(&state, three).unwrap().0, pinned);
    assert_eq!(
        super::file_args(&state, three, 3, [0.0; 2], 1)
            .unwrap()
            .source,
        pinned
    );
}

/// A directory junction at `link` to `target` (no privilege needed, unlike a symbolic link).
#[cfg(windows)]
pub(super) fn junction(link: &Path, target: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(not(windows))]
pub(super) fn junction(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}
