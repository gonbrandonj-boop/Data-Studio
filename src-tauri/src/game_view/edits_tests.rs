//! (l3-design.md 3.2): the game view draws the old-client page's edits as Save would stage them,
//! from a file in a temporary folder that goes on every path, and writes nothing into the client or its change list. A
//! start whose edits are refused still starts; later edits go only to the page's own start, never while the client
//! is being saved; a tool whose hello does not say `world` is never sent one. Made-up clients only, in temporary
//! folders, and the fake tool ([`super::tests::fake_tool`]); the temporary folder is a test's own, never `TEMP`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use serde_json::Value;
use studio_formats::crypto::sha256;

use super::edits::{self, Edits, TempWorld};
use super::protocol::{Answer, Event, Hello, Op, OpenArgs};
use super::service::{NOT_THIS_START, OLD_TOOL, Service, ViewState};
use super::tests::{Recorder, fake, tool};
use super::{BEING_SAVED, GameFile};

/// The fake tool's refusal of an open's `world` (the tool's words for one outside the temporary folder).
const REFUSED_WORLD: &str = "world must be in the temporary folder";
use crate::commands::legacy_open::open;
use crate::legacy::map_edit::{self, Op as Edit};
use crate::legacy::map_edit_tests::field;
use crate::legacy::route::tests::client_of;
use crate::state::AppState;

/// An Episode 4 client with map 0 (one building at x 1) in a state of its own, and that map's world file.
fn client(dir: &Path) -> (AppState, PathBuf, GameFile) {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    let sah = client_of(
        &dir.join("EP4"),
        &[("world", vec![("0.wld", field(false))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let archive = state.archive(id).unwrap();
    let entry = (0..archive.pack.entries().len())
        .find(|&i| archive.pack.display_name(i) == r"world\0.wld")
        .unwrap();
    drop(archive);
    let file = GameFile {
        archive_id: id,
        entry,
    };
    (state, sah, file)
}

/// The building moved to x 5.5, as a move writes it, on the file as the studio reads it now (the tab's base, as the
/// page sends it).
pub(super) fn moved(state: &AppState, file: GameFile) -> Edits {
    let view =
        map_edit::edit_view(state, file.archive_id, file.entry, None, Vec::new(), None).unwrap();
    Edits {
        base: Some(view.base),
        ops: vec![Edit::Set {
            list: "place0".into(),
            row: 0,
            column: "x".into(),
            value: "5.5".into(),
            also: Vec::new(),
            held: None,
            was: Vec::new(),
        }],
    }
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return all;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            all.extend(tree(&path));
        } else {
            all.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    all
}

/// Whether nothing is left under `root` (or it was never made).
fn empty(root: &Path) -> bool {
    std::fs::read_dir(root).map_or(true, |mut left| left.next().is_none())
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(sha256(bytes))
}

/// The line the fake tool read, as JSON.
pub(super) fn line(answer: &Answer) -> Value {
    serde_json::from_str(answer.fields["line"].as_str().unwrap()).unwrap()
}

/// A start of map 0 at revision `revision` with `edits`, as `game_view_start` makes it.
fn start(
    service: &Service,
    state: &AppState,
    file: GameFile,
    edits: Option<&Edits>,
    root: &Path,
    revision: u64,
) -> edits::Started {
    let args = super::file_args(state, file, 0, [0.0; 2], revision).unwrap();
    let edits = edits.map(|e| (file, e));
    edits::start(state, edits, root, args, |args| {
        service.start(state, &tool(), args, Box::new(Recorder::default()))
    })
    .unwrap()
}

/// `game_view_edits` for map 0 at revision `revision` for the start `of`.
fn reload(
    service: &Service,
    state: &AppState,
    file: GameFile,
    edits: &Edits,
    root: &Path,
    of: u64,
    revision: u64,
) -> Result<Answer, String> {
    let args = super::file_args(state, file, 0, [0.0; 2], revision).unwrap();
    edits::reload(state, service, of, args, file, edits, root).map_err(|e| e.message)
}

/// The `n` of the next request the tool is sent: unchanged by a refusal that sent nothing.
fn next_n(service: &Service) -> u32 {
    service.request(Op::Show { on: true }).unwrap().n
}

/// "As Save would": the bytes are those a save then stages over the change list's copy; with no edits, the change
/// list's copy, else none (the client's own).
#[test]
fn the_bytes_are_those_save_stages() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    assert_eq!(
        edits::edited(&state, file, &Edits::default()).unwrap(),
        None
    );
    let bytes = edits::edited(&state, file, &moved(&state, file))
        .unwrap()
        .unwrap();
    assert_ne!(bytes, field(false));
    let view =
        map_edit::edit_view(&state, file.archive_id, file.entry, None, Vec::new(), None).unwrap();
    let ops = moved(&state, file).ops;
    let saved = map_edit::save(
        &state,
        file.archive_id,
        file.entry,
        &view.seen,
        &view.base,
        ops,
        None,
    );
    assert!(saved.unwrap().message.contains("change list"));
    let staged = edits::edited(&state, file, &Edits::default()).unwrap();
    assert_eq!(
        staged.as_deref(),
        Some(&bytes[..]),
        "the change list's copy"
    );
    // Edits over the staged copy apply to it, as the next save would.
    let again = edits::edited(&state, file, &moved(&state, file))
        .unwrap()
        .unwrap();
    assert_eq!(again, bytes, "x 5.5 again changes nothing more");
    // A stale base is refused in Save's words.
    let stale = Edits {
        base: Some(view.base),
        ..moved(&state, file)
    };
    let e = edits::edited(&state, file, &stale).unwrap_err();
    assert!(
        e.message.contains("changed since its edits began"),
        "{}",
        e.message
    );
    // An empty list asks for no base: the change list's copy, even with the stale one.
    let none = Edits {
        base: Some(stale.base.unwrap()),
        ops: Vec::new(),
    };
    assert_eq!(edits::edited(&state, file, &none).unwrap(), staged);
}

/// Edits are drawn only on the reading they began on, as Save stages them: with the tab's base they are
/// (above), and edits that name none are refused, as Save never skips its check.
#[test]
fn edits_without_their_base_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let bare = Edits {
        base: None,
        ..moved(&state, file)
    };
    let e = edits::edited(&state, file, &bare).unwrap_err();
    assert!(
        e.message
            .contains("which reading of the file they began on"),
        "{}",
        e.message
    );
}

/// A file written beside the world file (the map's own water layout) stands in its folder while it is held and goes
/// with it; a name that is not a plain file's, or one a file there has, writes nothing.
#[test]
fn a_file_beside_the_world_file_goes_with_it_and_only_a_plain_new_name_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("temp").join("game-view");
    let mut world = TempWorld::write(&root, 7, b"world").unwrap();
    let folder = world.path().parent().unwrap().to_path_buf();
    world.beside("7_water.wtr", b"layout").unwrap();
    assert_eq!(
        std::fs::read(folder.join("7_water.wtr")).unwrap(),
        b"layout"
    );
    for name in [
        r"..\out.wtr",
        "in/out.wtr",
        r"C:\out.wtr",
        "c:out.wtr",
        "",
        ".",
    ] {
        let why = world.beside(name, b"x").unwrap_err();
        assert_eq!(why.code, "refused", "{name:?}");
    }
    // The world file's own name, and the layout's a second time, are never written over.
    assert_eq!(world.beside("7.wld", b"x").unwrap_err().code, "io");
    assert_eq!(world.beside("7_water.wtr", b"x").unwrap_err().code, "io");
    assert_eq!(std::fs::read(world.path()).unwrap(), b"world");
    assert_eq!(
        std::fs::read(folder.join("7_water.wtr")).unwrap(),
        b"layout"
    );
    assert_eq!(tree(&root).len(), 2, "nothing else was written");
    drop(world);
    assert!(
        !folder.exists() && empty(&root),
        "both files and their folder are gone"
    );
}

/// A start with edits: the tool reads them (the fake refuses a world file it cannot read) from a file under the
/// temporary folder named `0.wld`, holding the bytes Save would stage, which is gone once the start returns; the client
/// and its change list are as they were.
#[test]
fn a_start_draws_the_edits_and_writes_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (state, sah, file) = client(dir.path());
    let root = dir.path().join("temp").join("game-view");
    let expected = edits::edited(&state, file, &moved(&state, file))
        .unwrap()
        .unwrap();
    let (client, profile) = (
        tree(sah.parent().unwrap()),
        tree(&dir.path().join("profile")),
    );
    let (service, _) = fake("draws");
    let args = super::file_args(&state, file, 0, [0.0; 2], 5).unwrap();
    let mut sent = None;
    let started = edits::start(
        &state,
        Some((file, &moved(&state, file))),
        &root,
        args,
        |args| {
            let world = args.world.clone().unwrap();
            assert_eq!(
                std::fs::read(&world).unwrap(),
                expected,
                "the bytes Save would stage"
            );
            sent = Some(world);
            service.start(&state, &tool(), args, Box::new(Recorder::default()))
        },
    )
    .unwrap();
    assert!(started.hello.world, "a K6 tool");
    assert_eq!(started.edits_refused, None);
    let path = sent.unwrap();
    assert!(
        path.starts_with(&root) && path.file_name().unwrap() == "0.wld",
        "{path:?}"
    );
    assert!(
        !path.exists() && empty(&root),
        "the file is gone once the start returns"
    );
    assert_eq!(
        tree(sah.parent().unwrap()),
        client,
        "the client is as it was"
    );
    assert_eq!(
        tree(&dir.path().join("profile")),
        profile,
        "the change list is as it was"
    );
    service.stop();
}

/// A reload of the page's own start draws the edits (`updating` with its revision), keeps nothing behind and writes
/// nothing into the client or its change list; Undo of every edit draws the client as saved (no `world`).
#[test]
fn a_reload_draws_the_edits_and_deletes_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let (state, sah, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (client, profile) = (
        tree(sah.parent().unwrap()),
        tree(&dir.path().join("profile")),
    );
    let (service, said) = fake("draws");
    let started = start(&service, &state, file, None, &root, 5);
    assert_eq!(started.edits_refused, None, "no edits, nothing refused");
    let expected = edits::edited(&state, file, &moved(&state, file))
        .unwrap()
        .unwrap();
    let answer = reload(&service, &state, file, &moved(&state, file), &root, 5, 6).unwrap();
    let path = PathBuf::from(line(&answer)["world"].as_str().unwrap());
    assert!(
        path.starts_with(&root) && path.file_name().unwrap() == "0.wld",
        "{path:?}"
    );
    assert_eq!(answer.fields["world"], sha(&expected), "what the tool read");
    assert!(!path.exists() && empty(&root));
    let last = said
        .all()
        .into_iter()
        .rev()
        .find(|s| s.state == ViewState::Updating)
        .unwrap();
    assert_eq!(last.revision, Some(6));
    let saved = reload(&service, &state, file, &Edits::default(), &root, 5, 7).unwrap();
    assert!(
        line(&saved).get("world").is_none(),
        "no edits: the client as saved"
    );
    assert!(empty(&root));
    assert_eq!(next_n(&service), 4, "the start's open and the two reloads");
    assert_eq!(tree(sah.parent().unwrap()), client);
    assert_eq!(tree(&dir.path().join("profile")), profile);
    service.stop();
}

/// The file goes when the tool refuses the open (it was there when the tool read it) and when the tool ends unanswered.
#[test]
fn a_refused_or_ended_reload_leaves_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("draws");
    let _ = start(&service, &state, file, None, &root, 5);
    let at = |x: f32| OpenArgs {
        x,
        ..super::file_args(&state, file, 0, [0.0; 2], 6).unwrap()
    };
    let bytes = edits::edited(&state, file, &moved(&state, file))
        .unwrap()
        .unwrap();
    let world = || TempWorld::write(&root, 0, &bytes).map(Some);
    let refused = service.reload(5, at(999.0), world).unwrap_err();
    assert_eq!(refused.message, "world was there: true");
    assert!(empty(&root));
    let ended = service.reload(5, at(666.0), world).unwrap_err();
    assert_eq!(ended.message, "The view tool stopped");
    assert!(empty(&root));
}

/// Edits go only to the tool of the page's own start, showing its client and map, and never while the client is
/// being saved: each refusal makes no file and sends nothing.
#[test]
fn edits_go_only_to_the_pages_own_start() {
    let dir = tempfile::tempdir().unwrap();
    let (state, sah, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("draws");
    let none = reload(&service, &state, file, &moved(&state, file), &root, 5, 6).unwrap_err();
    assert_eq!(none, "The view tool stopped", "no tool runs");
    let _ = start(&service, &state, file, None, &root, 5);
    let other = reload(&service, &state, file, &moved(&state, file), &root, 4, 6).unwrap_err();
    assert_eq!(other, NOT_THIS_START, "another start's edits");
    let args = super::file_args(&state, file, 0, [0.0; 2], 6).unwrap();
    let never = || -> Result<Option<TempWorld>, _> { panic!("no file is made") };
    for shown in [
        OpenArgs {
            map: 8,
            ..args.clone()
        },
        OpenArgs {
            source: dir.path().join("other").join("data.sah"),
            ..args.clone()
        },
    ] {
        let e = service.reload(5, shown, never).unwrap_err();
        assert_eq!(e.message, NOT_THIS_START, "another map or client");
    }
    let saving = service.saving(&sah);
    let e = reload(&service, &state, file, &moved(&state, file), &root, 5, 6).unwrap_err();
    assert_eq!(e, BEING_SAVED);
    drop(saving);
    // Edits Save would refuse (a stale base) are refused before the lock, in Save's words.
    let stale = Edits {
        base: Some("00".repeat(32)),
        ..moved(&state, file)
    };
    let e = reload(&service, &state, file, &stale, &root, 5, 6).unwrap_err();
    assert!(e.contains("changed since its edits began"), "{e}");
    assert!(!root.exists(), "no file was ever made");
    assert_eq!(next_n(&service), 2, "only the start's open was sent");
    service.stop();
}

/// A start whose edits are refused still starts, drawing the map as saved, with the words why; so does one whose
/// file cannot be written (a temporary folder that is a link).
#[test]
fn a_start_whose_edits_are_refused_still_starts() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("draws");
    let stale = Edits {
        base: Some("00".repeat(32)),
        ..moved(&state, file)
    };
    let started = start(&service, &state, file, Some(&stale), &root, 5);
    let words = started.edits_refused.unwrap();
    assert!(words.contains("changed since its edits began"), "{words}");
    let shown = service.request(Op::Show { on: true }).unwrap();
    assert_eq!(shown.n, 2, "the start's open was sent");
    assert!(!root.exists(), "no file");
    service.stop();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    junction(&root, &outside);
    let (service, _) = fake("draws");
    let started = start(&service, &state, file, Some(&moved(&state, file)), &root, 6);
    let words = started.edits_refused.unwrap();
    assert!(
        words.ends_with("is a link: the game view writes no file through it."),
        "{words}"
    );
    assert!(empty(&outside), "nothing written through the link");
    service.stop();
}

/// A second start on the running tool makes it that start's: the edits of the start before are refused,
/// the new start's are drawn.
#[test]
fn a_second_start_on_the_running_tool_takes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("draws");
    let _ = start(&service, &state, file, None, &root, 5);
    let _ = start(&service, &state, file, None, &root, 7);
    let edits = moved(&state, file);
    let before = reload(&service, &state, file, &edits, &root, 5, 8).unwrap_err();
    assert_eq!(before, NOT_THIS_START, "the start before's edits");
    let answer = reload(&service, &state, file, &edits, &root, 7, 9).unwrap();
    assert!(answer.fields["world"].is_string(), "drawn: {answer:?}");
    service.stop();
}

/// A start whose `world` the tool refuses still starts, opened again without it, drawing the map as
/// saved with the tool's words: on a new tool and on the running one, so Start again works with the same edits.
#[test]
fn a_start_whose_world_the_tool_refuses_still_starts() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("refuses");
    for revision in [5, 6] {
        let args = super::file_args(&state, file, 0, [0.0; 2], revision).unwrap();
        let mut sent = Vec::new();
        let edits = moved(&state, file);
        let started = edits::start(&state, Some((file, &edits)), &root, args, |args| {
            sent.push(args.world.is_some());
            service.start(&state, &tool(), args, Box::new(Recorder::default()))
        })
        .unwrap();
        assert_eq!(
            sent,
            [true, false],
            "opened again without world ({revision})"
        );
        assert_eq!(started.edits_refused.as_deref(), Some(REFUSED_WORLD));
        assert!(started.hello.world);
        assert!(empty(&root), "the file is gone");
    }
    service.stop();
}

/// A start whose edits are refused draws the file as the studio reads it, the change list's copy, with the
/// words why; then a reload draws edits over that copy. Neither writes into the client or the change list holding it
/// (review, in part).
#[test]
fn a_start_whose_edits_are_refused_draws_the_change_lists_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (state, sah, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let view =
        map_edit::edit_view(&state, file.archive_id, file.entry, None, Vec::new(), None).unwrap();
    let ops = moved(&state, file).ops;
    map_edit::save(
        &state,
        file.archive_id,
        file.entry,
        &view.seen,
        &view.base,
        ops,
        None,
    )
    .unwrap();
    let staged = edits::edited(&state, file, &Edits::default())
        .unwrap()
        .unwrap();
    let stale = Edits {
        base: Some(view.base),
        ..moved(&state, file)
    };
    let (client, profile) = (
        tree(sah.parent().unwrap()),
        tree(&dir.path().join("profile")),
    );
    let (service, _) = fake("draws");
    let args = super::file_args(&state, file, 0, [0.0; 2], 5).unwrap();
    let mut read = None;
    let started = edits::start(&state, Some((file, &stale)), &root, args, |args| {
        read = args.world.as_ref().map(|w| std::fs::read(w).unwrap());
        service.start(&state, &tool(), args, Box::new(Recorder::default()))
    })
    .unwrap();
    let words = started.edits_refused.unwrap();
    assert!(words.contains("changed since its edits began"), "{words}");
    assert_eq!(read.as_deref(), Some(&staged[..]), "the change list's copy");
    assert!(empty(&root));
    let answer = reload(&service, &state, file, &moved(&state, file), &root, 5, 6).unwrap();
    assert!(answer.fields["world"].is_string());
    assert!(empty(&root));
    assert_eq!(
        tree(sah.parent().unwrap()),
        client,
        "the client is as it was"
    );
    assert_eq!(
        tree(&dir.path().join("profile")),
        profile,
        "the change list is as it was"
    );
    service.stop();
}

/// A tool whose hello does not say `world` is never sent one: a start draws the client as saved and says
/// to update the tool; later edits are refused in those words, with nothing sent.
#[test]
fn an_old_tool_is_never_sent_the_edits() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, file) = client(dir.path());
    let root = dir.path().join("game-view");
    let (service, _) = fake("answers");
    let started = start(&service, &state, file, Some(&moved(&state, file)), &root, 5);
    assert!(!started.hello.world);
    assert_eq!(started.edits_refused.as_deref(), Some(OLD_TOOL));
    assert!(empty(&root), "the file is gone");
    let e = reload(&service, &state, file, &moved(&state, file), &root, 5, 6).unwrap_err();
    assert_eq!(e, OLD_TOOL);
    assert_eq!(next_n(&service), 2, "only the start's open was sent");
    // A start's open to it carries no world: the tool was greeted before.
    let args = super::file_args(&state, file, 0, [0.0; 2], 7).unwrap();
    let again = edits::start(
        &state,
        Some((file, &moved(&state, file))),
        &root,
        args,
        |args| {
            assert!(args.world.is_some(), "the file is made before the start");
            service.start(&state, &tool(), args, Box::new(Recorder::default()))
        },
    )
    .unwrap();
    assert_eq!(again.edits_refused.as_deref(), Some(OLD_TOOL));
    let open = service.request(Op::Show { on: true }).unwrap();
    assert_eq!(open.n, 4, "the open was 3");
    assert!(empty(&root));
    service.stop();
}

/// The protocol: `world` follows `revision` and is left out when there is none (every line without edits stays as it
/// was); an empty one is never sent; the hello's flag reads, and a hello without it is an older tool.
#[test]
fn the_world_field_and_the_hello_flag() {
    let args = super::tests::args(9);
    let without = serde_json::to_string(&Op::Open(args.clone())).unwrap();
    assert!(!without.contains("world"), "{without}");
    let with = OpenArgs {
        world: Some(PathBuf::from(r"C:\t\3.wld")),
        ..args.clone()
    };
    let sent = serde_json::to_string(&Op::Open(with)).unwrap();
    assert!(
        sent.ends_with(r#""revision":9,"world":"C:\\t\\3.wld"}"#),
        "{sent}"
    );
    let empty = Op::Open(OpenArgs {
        world: Some(PathBuf::new()),
        ..args
    });
    assert_eq!(empty.unsendable(), Some("world must be a path or null"));
    let k6 = r#"{"hello":{"version":1,"build":"other","luid":"0x0000000000000001","adapter":"A","warp":false,"world":true}}"#;
    let Event::Hello(hello) = serde_json::from_str(k6).unwrap() else {
        panic!("not a hello");
    };
    assert!(hello.world);
    assert_eq!(serde_json::to_string(&Event::Hello(hello)).unwrap(), k6);
    let old: Hello = serde_json::from_str(
        r#"{"version":1,"build":"public","luid":"0x1","adapter":"A","warp":true}"#,
    )
    .unwrap();
    assert!(!old.world);
}

/// The temporary file: `<root>\<pid>-<k>\<map>.wld` in a folder of its own (a number already taken is passed over),
/// gone with its folder when dropped.
#[test]
fn a_world_file_has_a_folder_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("game-view");
    let pid = std::process::id();
    // The next numbers, whatever other tests took before.
    let next = edits::LAST.load(Ordering::Relaxed) + 1;
    let taken: Vec<PathBuf> = (next..next + 300)
        .map(|k| root.join(format!("{pid}-{k}")))
        .collect();
    for folder in &taken {
        std::fs::create_dir_all(folder).unwrap();
    }
    let world = TempWorld::write(&root, 7, b"WLD").unwrap();
    let folder = world.path().parent().unwrap().to_path_buf();
    assert!(!taken.contains(&folder), "a new folder: {folder:?}");
    let name = folder.file_name().unwrap().to_str().unwrap().to_owned();
    assert!(name.starts_with(&format!("{pid}-")), "{name}");
    assert_eq!(world.path().file_name().unwrap(), "7.wld");
    assert_eq!(std::fs::read(world.path()).unwrap(), b"WLD");
    drop(world);
    assert!(!folder.exists(), "the file and its folder are gone");
    assert!(taken.iter().all(|t| t.is_dir()), "the others are kept");
}

/// Folders left by a studio that ended mid-open go after a day, at the next write: only `<pid>-<k>` folders, never
/// through a link, never another name.
#[test]
fn the_sweep_takes_only_old_folders_of_its_own_form() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("game-view");
    let left = root.join("123-4");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("3.wld"), b"OLD").unwrap();
    // sl3a-r1 security MEDIUM-1: only the studio's own `<digits>.wld` names go from such a folder.
    let mixed = root.join("124-5");
    std::fs::create_dir_all(&mixed).unwrap();
    for name in ["7.wld", "notes.txt", "x7.wld", ".wld"] {
        std::fs::write(mixed.join(name), b"OLD").unwrap();
    }
    let other = root.join("notes");
    std::fs::create_dir_all(&other).unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("3.wld"), b"KEEP").unwrap();
    junction(&root.join("5-6"), &outside);
    edits::sweep(&root, SystemTime::now());
    assert!(left.join("3.wld").is_file(), "not a day old yet");
    edits::sweep(
        &root,
        SystemTime::now() + Duration::from_secs(2 * 24 * 60 * 60),
    );
    assert!(!left.exists(), "left a day ago: gone");
    let mut kept: Vec<_> = std::fs::read_dir(&mixed)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    kept.sort();
    assert_eq!(kept, [".wld", "notes.txt", "x7.wld"], "no other name goes");
    assert!(other.is_dir(), "another name is kept");
    assert!(root.join("5-6").exists(), "a link is kept");
    assert_eq!(std::fs::read(outside.join("3.wld")).unwrap(), b"KEEP");
}

/// No folder from the temporary folder down to the file is a link, and none is made through one; a folder
/// outside the temporary folder is refused before anything is made (as the tool refuses a world file there).
#[test]
fn no_world_file_is_written_through_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    junction(&dir.path().join("studio"), &outside);
    let root = dir.path().join("studio").join("game-view");
    let e = TempWorld::write(&root, 0, b"WLD").unwrap_err();
    assert!(
        e.message
            .ends_with("is a link: the game view writes no file through it."),
        "{}",
        e.message
    );
    assert!(empty(&outside), "nothing made through the link");
    let far = TempWorld::write(Path::new(r"Y:\nowhere\game-view"), 0, b"WLD").unwrap_err();
    assert!(
        far.message.contains("is not in the temporary folder"),
        "{}",
        far.message
    );
}

/// A directory junction at `link` to `target` (no privilege needed, unlike a symbolic link).
#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(not(windows))]
fn junction(link: &Path, target: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, link).unwrap();
}
