//! An old client whose names all start with `data\` is shown by the view tool through a stand-in pair
//! without it (a data.sah client) or from its `Data` folder (an extracted one), with no change to the game or the tool.
//! Made-up clients only, in temporary folders (the pair's folder too, so no test touches `TEMP`), and the fake tool of
//! [`super::tests`].
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use studio_formats::sah::{Folder, Sah};

use super::GameFile;
use super::data_root::{stand_in, stand_in_with, sweep};
use super::edits::{self, Edits};
use super::edits_tests::{line, moved};
use super::service::Service;
use super::tests::{Recorder, fake, tool};
use crate::commands::archive::canonical;
use crate::commands::legacy_open::open;
use crate::legacy::map_edit_tests::field;
use crate::legacy::route::tests::{Folders, client_of};
use crate::state::AppState;

/// An app state with a profile of its own, where a client's change list is kept.
fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// A made-up client in `dir` holding `folders`, its index changed by `change` (a plain index in every case).
fn client(dir: &Path, folders: &Folders<'_>, change: impl FnOnce(&mut Sah)) -> PathBuf {
    let sah = client_of(dir, folders);
    let mut index = Sah::read(&sah).unwrap();
    change(&mut index);
    std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
    sah
}

/// Episode 8's: the root folder named `data`, the index in mode 1 with plain names, as a real client's is.
fn episode8(index: &mut Sah) {
    (index.version, index.root.name) = (1, b"data\0".to_vec());
}

/// The root's folders moved into one folder `name` under a root named "".
fn under(name: &[u8]) -> impl FnOnce(&mut Sah) {
    move |index: &mut Sah| {
        let folders = std::mem::take(&mut index.root.folders);
        index.root.folders.push(Folder {
            name: [name, b"\0"].concat(),
            files: Vec::new(),
            folders,
        });
    }
}

/// The client's data.sah and data.saf, byte for byte.
fn bytes(sah: &Path) -> [Vec<u8>; 2] {
    ["sah", "saf"].map(|e| std::fs::read(sah.with_extension(e)).unwrap())
}

/// The open archive `id`'s entry named `name`.
fn entry(state: &AppState, id: u64, name: &str) -> GameFile {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    let entry = (0..pack.entries().len()).find(|&i| pack.display_name(i) == name);
    GameFile {
        archive_id: id,
        entry: entry.unwrap(),
    }
}

/// The folders under the stand-in pairs' `root`.
fn pairs(root: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(root)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// Every file of `index` as the tool names it: name, offset, size, last u32.
fn records(index: &Sah) -> Vec<(Vec<u8>, u64, u32, u32)> {
    let files = index.files().into_iter();
    files.map(|(n, f)| (n, f.offset, f.size, f.kept)).collect()
}

/// The pair holds the client's every file without `data\`, at the same offset and size of the same data.saf (a hard
/// link, not a copy), in an index of mode 0 with plain names under a root named ""; the client stays byte for byte as it
/// was, and the pair goes with its last holder.
#[test]
fn a_data_root_client_is_read_through_a_pair_without_data() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folders: &Folders<'_> = &[
        (
            "world",
            vec![("3.wld", b"WLD".to_vec()), ("3.zon", b"ZON".to_vec())],
        ),
        ("Character", vec![("Human.3DC", b"3DC".to_vec())]),
    ];
    let sah = client(&dir.path().join("EP8"), folders, episode8);
    let before = bytes(&sah);
    let id = open(&state, &sah).unwrap().id;
    let three = entry(&state, id, r"data\world\3.wld");
    let (source, map) = super::file_source(&state, three).unwrap();
    assert_eq!((canonical(&source), map), (canonical(&sah), 3));
    let root = dir.path().join("temp");
    let args = super::file_args(&state, three, 3, [0.0; 2], 1).unwrap();
    let args = stand_in(args, &root).unwrap();
    let pair = args.source.clone();
    assert_eq!(pairs(&root), [pair.parent().unwrap()]);
    assert_eq!(pair.file_name().unwrap(), "data.sah");
    assert_eq!(
        args.shown(),
        source,
        "the client, which a save stops the tool for"
    );
    let index = Sah::read(&sah).unwrap();
    let read = Sah::read(&pair).unwrap();
    assert_eq!(
        (read.version, read.keyed, &read.root.name[..]),
        (0, None, &b"\0"[..])
    );
    let without: Vec<_> = (records(&index).into_iter())
        .map(|(n, o, s, k)| (n.strip_prefix(br"data\").unwrap().to_vec(), o, s, k))
        .collect();
    assert_eq!(records(&read), without);
    assert_eq!(without.len(), 3);
    let saf = pair.with_extension("saf");
    assert!(same_file::is_same_file(&saf, sah.with_extension("saf")).unwrap());
    drop(args);
    assert!(pairs(&root).is_empty(), "both files and the folder go");
    assert_eq!(bytes(&sah), before, "the client is byte for byte as it was");
}

/// Every name must start with `data\`: a root named so in any case, or a root "" holding only a folder so named, is read
/// without it; a folder `data` beside others keeps its saving words, and a client under no `data` gets no pair.
#[test]
fn a_pair_is_made_only_when_every_name_is_under_data() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let root = dir.path().join("temp");
    let world: &Folders<'_> = &[("world", vec![("3.wld", b"WLD".to_vec())])];
    let start = |sah: &Path, name: &str| {
        let id = open(&state, sah).unwrap().id;
        let args = super::file_args(&state, entry(&state, id, name), 3, [0.0; 2], 1);
        let args = args.map_err(|e| e.message)?;
        Ok::<_, String>(stand_in(args, &root).unwrap())
    };
    let only = client(&dir.path().join("Only"), world, under(b"DATA"));
    let args = start(&only, r"DATA\world\3.wld").unwrap();
    assert_ne!(args.source, only);
    let read = Sah::read(&args.source).unwrap();
    assert_eq!(records(&read)[0].0, br"world\3.wld");
    drop(args);
    let mixed = client(&dir.path().join("Mixed"), world, |index| {
        under(b"data")(index);
        index.root.folders.push(Folder {
            name: b"Models\0".to_vec(),
            files: Vec::new(),
            folders: Vec::new(),
        });
    });
    // Not every name is under data\: no pair, the client as it is; the view finds data\world\3.wld itself.
    let args = start(&mixed, r"data\world\3.wld").unwrap();
    assert_eq!(canonical(&args.source), canonical(&mixed));
    assert_eq!(args.stand_in, None);
    let plain = client_of(&dir.path().join("EP6"), world);
    let args = start(&plain, r"world\3.wld").unwrap();
    assert_eq!(canonical(&args.source), canonical(&plain));
    assert_eq!(args.stand_in, None);
    assert!(pairs(&root).is_empty());
}

/// No link can be made (another drive than the temporary folder's): refused in words, nothing left in the folder, the
/// client untouched.
#[test]
fn no_link_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let root = dir.path().join("temp");
    let world: &Folders<'_> = &[("world", vec![("3.wld", b"WLD".to_vec())])];
    let sah = client(&dir.path().join("EP8"), world, episode8);
    let before = bytes(&sah);
    let id = open(&state, &sah).unwrap().id;
    let args = super::file_args(
        &state,
        entry(&state, id, r"data\world\3.wld"),
        3,
        [0.0; 2],
        1,
    );
    // ERROR_NOT_SAME_DEVICE, as CreateHardLinkW says across volumes.
    let other_drive = |_: &Path, _: &Path| Err(std::io::Error::from_raw_os_error(17));
    let refused = stand_in_with(args.unwrap(), &root, other_drive).unwrap_err();
    let words = format!(
        "The game view cannot show this client: its files are named under data\\, so the view tool reads it through a \
         link to its data.saf in {}, and Windows made no link there ({}). Such a link is made only on the client's \
         own drive.",
        root.display(),
        std::io::Error::from_raw_os_error(17)
    );
    assert_eq!((refused.code, refused.message), ("unsupported", words));
    assert!(pairs(&root).is_empty());
    assert_eq!(bytes(&sah), before);
}

/// An extracted client whose files are under `Data\` (a folder named data holding its Data): the tool is handed that
/// Data folder, where it reads `world\<n>.wld`; a save of the client stops a tool reading it.
#[test]
fn an_extracted_client_under_data_is_drawn_from_that_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let picked = dir.path().join("EP8").join("data");
    let world = picked.join("Data").join("world");
    std::fs::create_dir_all(&world).unwrap();
    std::fs::write(world.join("3.wld"), b"WLD").unwrap();
    let id = crate::legacy::extract::open_folder(&state, &picked, Some(false))
        .unwrap()
        .id;
    let three = entry(&state, id, r"Data\world\3.wld");
    let (found, map) = super::file_source(&state, three).unwrap();
    assert_eq!(
        (canonical(&found), map),
        (canonical(&picked.join("Data")), 3)
    );
    assert!(
        found.join("world").join("3.wld").is_file(),
        "where the tool reads it"
    );
    let root = dir.path().join("temp");
    let args = super::file_args(&state, three, 3, [0.0; 2], 1).unwrap();
    let args = stand_in(args, &root).unwrap();
    assert_eq!((args.source, args.stand_in), (found.clone(), None));
    assert!(super::holds(&found, &picked) && !super::holds(&picked, &found));
}

/// A pair left by a studio that ended while its tool showed it (over a day old) goes with the next one made; another
/// name, a younger one, and a junction (and what it points to) stay.
#[test]
fn a_pair_left_over_a_day_is_taken_away() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("temp");
    for name in ["123-4", "other", "7-8"] {
        let folder = root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        for file in ["data.sah", "data.saf"] {
            std::fs::write(folder.join(file), b"x").unwrap();
        }
    }
    // One sweep for both of the game view's files (l34): an edits' world file left beside them goes too.
    std::fs::write(root.join("7-8").join("3.wld"), b"OLD").unwrap();
    let target = dir.path().join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("data.saf"), b"client").unwrap();
    super::file_more_tests::junction(&root.join("5-6"), &target);
    sweep(&root, SystemTime::now());
    assert_eq!(pairs(&root).len(), 4, "none is a day old");
    sweep(
        &root,
        SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60),
    );
    let left: Vec<_> = pairs(&root)
        .iter()
        .map(|p| p.file_name().unwrap().to_owned())
        .collect();
    assert_eq!(left, ["5-6", "other"]);
    assert_eq!(std::fs::read(target.join("data.saf")).unwrap(), b"client");
}

/// A start of map 3 of the data-root client's `three` through a pair under `root`, with `edits`:
/// the pair's data.sah, which the start sent with the edits as `world`.
fn started(
    service: &Service,
    state: &AppState,
    three: GameFile,
    edits: &Edits,
    root: &Path,
) -> PathBuf {
    let args = super::file_args(state, three, 3, [0.0; 2], 1).unwrap();
    let args = stand_in(args, root).unwrap();
    let pair = args.source.clone();
    let mut sent = None;
    let started = edits::start(state, Some((three, edits)), root, args, |args| {
        sent = Some((args.source.clone(), args.world.is_some()));
        service.start(state, &tool(), args, Box::new(Recorder::default()))
    })
    .unwrap();
    assert_eq!(started.edits_refused, None);
    assert_eq!(sent, Some((pair.clone(), true)), "the pair, with the edits");
    pair
}

/// A data-root client with unsaved edits (l34): the start sends the pair with the edits as `world`, and a reload opens
/// the same pair again (the same path, so the tool keeps its camera) with the edits; the edits' file
/// goes with the answer, the pair stays while shown, and the client is unchanged.
#[test]
fn a_data_root_clients_edits_reload_on_the_same_pair() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let root = dir.path().join("game-view");
    let world: &Folders<'_> = &[("world", vec![("3.wld", field(false))])];
    let sah = client(&dir.path().join("EP8"), world, episode8);
    let before = bytes(&sah);
    let id = open(&state, &sah).unwrap().id;
    let three = entry(&state, id, r"data\world\3.wld");
    let edits = moved(&state, three);
    let (service, _) = fake("draws");
    let pair = started(&service, &state, three, &edits, &root);
    let args = super::file_args(&state, three, 3, [0.0; 2], 2).unwrap();
    let answer = edits::reload(&state, &service, 1, args, three, &edits, &root).unwrap();
    let sent = line(&answer);
    let source = sent["source"].as_str().map(PathBuf::from);
    assert_eq!(
        source,
        Some(pair.clone()),
        "the running pair, not the client"
    );
    assert!(
        sent["world"].is_string() && answer.fields["world"].is_string(),
        "with the edits"
    );
    assert_eq!(
        pairs(&root),
        [pair.parent().unwrap()],
        "the pair stays; the edits' file is gone"
    );
    service.stop();
    assert!(pairs(&root).is_empty());
    assert_eq!(bytes(&sah), before, "the client is byte for byte as it was");
}

/// A studio quit stops the game view, so the tool ends and its pair (and any edits' file) goes;
/// the Exit handler never dropped the Service, so nothing else does (lib.rs).
#[test]
fn a_studio_quit_stops_the_game_view() {
    let lib = include_str!("../lib.rs");
    let exit = &lib[lib.find("if let tauri::RunEvent::Exit = event {").unwrap()..];
    let stop = exit.find(
        "if let Some(view) = handle.try_state::<game_view::service::Service>() {\n                view.stop();",
    );
    let kill = exit.find("process::kill_tree(pid);").unwrap();
    assert!(
        stop.is_some_and(|at| at < kill),
        "Exit stops the game view before the trees"
    );
}
