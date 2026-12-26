//! What is written to be dragged, and when it goes again, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::commands::legacy_open::{open, tree_of};
use crate::legacy::tests::client_with_copies;

const FREE: u64 = 1 << 40;

/// A client of the studio's tests, open, with its number; EP8's root folder is named `data`.
fn opened(dir: &Path, ep8: bool) -> (AppState, u64) {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    let id = open(&state, &client_with_copies(&dir.join("EP"), ep8))
        .unwrap()
        .id;
    (state, id)
}

fn node(state: &AppState, id: u64, name: &str) -> usize {
    let nodes = tree_of(state, id).unwrap();
    nodes.iter().position(|n| n.name == name).unwrap()
}

/// The entry shown as `name` (its last, where two have it).
fn entry(state: &AppState, id: u64, name: &str) -> usize {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    (0..pack.entries().len())
        .rfind(|&i| pack.display_name(i).ends_with(name))
        .unwrap()
}

fn written(plan: Plan, files: &Path) -> (Vec<PathBuf>, ExtractReport) {
    let never = AtomicBool::new(false);
    write(plan, files, || Ok(FREE), &never, |_| {}).unwrap()
}

/// A chosen folder and a chosen file each land by their own name, wherever in the client they lie, with the bytes
/// Extract gives.
#[test]
fn each_chosen_item_is_dragged_by_its_own_name() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (state, id) = opened(dir.path(), ep8);
        let file = entry(&state, id, "a.dg");
        let plan = plan(&state, id, &[file], &[node(&state, id, "DDS")]).unwrap();
        assert_eq!((plan.files, plan.bytes), (4, 18));

        let files = dir.path().join("files");
        let (items, report) = written(plan, &files);
        let data = files.join("Data");
        assert_eq!(
            items,
            [
                data.join("Effect").join("DDS"),
                data.join("world").join("dungeon").join("a.dg")
            ],
            "ep8 {ep8}"
        );
        assert_eq!((report.written, report.failed), (4, 0));
        assert_eq!(std::fs::read(&items[1]).unwrap(), b"NEW");
        assert_eq!(std::fs::read(items[0].join("b.dds")).unwrap(), b"B");
    }
}

#[test]
fn the_whole_client_is_dragged_as_data() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), false);
    let files = dir.path().join("files");
    let (items, _) = written(plan(&state, id, &[], &[0]).unwrap(), &files);
    assert_eq!(items, [files.join("Data")]);
    assert!(!items[0].as_os_str().to_string_lossy().ends_with('\\'));
}

/// The copy of a twice held path the game does not read is not written, as with Extract; alone it leaves nothing.
#[test]
fn an_item_that_is_not_written_is_not_dragged() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), false);
    let live = entry(&state, id, "B.dg");
    let files = dir.path().join("files");
    let (items, report) = written(plan(&state, id, &[live - 1, live], &[]).unwrap(), &files);
    assert_eq!(
        items,
        [files
            .join("Data")
            .join("world")
            .join("dungeon")
            .join("B.dg")]
    );
    assert_eq!((report.written, report.shadowed), (1, 1));
    assert_eq!(std::fs::read(&items[0]).unwrap(), b"LIVE");

    let gone = dir.path().join("gone");
    assert_eq!(to_drag(vec![gone], dir.path()).unwrap(), [] as [PathBuf; 0]);
}

#[test]
fn items_of_one_name_are_dragged_in_their_folders() {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["one", "two"] {
        std::fs::create_dir(dir.path().join(folder)).unwrap();
    }
    let (a, b) = (
        dir.path().join("one").join("x.dds"),
        dir.path().join("two").join("X.dds"),
    );
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    let mut items = to_drag(vec![a.clone(), b], dir.path()).unwrap();
    items.sort();
    assert_eq!(items, [dir.path().join("one"), dir.path().join("two")]);
    assert_eq!(
        to_drag(vec![a.clone(), a.clone()], dir.path()).unwrap(),
        [a]
    );
}

#[test]
fn nothing_chosen_is_refused_not_taken_as_all() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), false);
    assert!(plan(&state, id, &[], &[]).is_err());
    assert!(plan(&state, id, &[], &[node(&state, id, "Empty")]).is_err());
    assert!(plan(&state, id, &[9999], &[]).is_err());
}

#[test]
fn too_much_for_a_drag_is_refused_with_a_word_about_extract() {
    assert!(refuse_size(MOST_FILES, MOST_BYTES, FREE).is_ok());
    for (files, bytes, free) in [
        (MOST_FILES + 1, 1, FREE),
        (1, MOST_BYTES + 1, FREE),
        (1, 10, SPARE + 9),
        (1, u64::MAX, FREE),
    ] {
        let why = refuse_size(files, bytes, free).unwrap_err().message;
        assert!(why.ends_with("Use Extract instead."), "{why}");
    }
    assert!(refuse_size(1, 10, SPARE + 10).is_ok());
}

/// The sizes of a package's files come from the page: the objects' own are what counts.
#[test]
fn the_real_sizes_are_looked_at_before_each_part() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), false);
    let mut plan = plan(&state, id, &[0], &[]).unwrap();
    plan.bytes = 0;
    let files = dir.path().join("files");
    let never = AtomicBool::new(false);
    assert!(write(plan, &files, || Ok(SPARE), &never, |_| {}).is_err());
    assert!(!files.exists());
}

fn drags(dir: &Path) -> DragOut {
    DragOut::at(dir.join("studio").join("drag-out"))
}

/// Starts a run and writes one file of it.
fn begun(drags: &DragOut) -> (u64, PathBuf, Arc<AtomicBool>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (n, files) = drags.begin(stop.clone()).unwrap();
    std::fs::create_dir(&files).unwrap();
    std::fs::write(files.join("a"), "a").unwrap();
    (n, files, stop)
}

#[test]
fn a_run_never_dropped_goes_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let drags = drags(dir.path());
    let left = || std::fs::read_dir(drags.root()).unwrap().count();

    let (n, files, _) = begun(&drags);
    assert!(drags.give(n).is_err(), "still being written");
    assert!(drags.ready(n, vec![files.join("a")]));
    drags.forget(n + 1);
    assert_eq!(left(), 1, "another run's number");
    drags.forget(n);
    assert_eq!(left(), 0);

    let (n, files, stop) = begun(&drags);
    drags.forget(n);
    assert!(stop.load(Ordering::SeqCst), "its job is told");
    assert!(!drags.ready(n, vec![files.join("a")]));
    assert_eq!(left(), 0, "given up while it was written");

    let (n, ..) = begun(&drags);
    assert!(!drags.ready(n, vec![]), "nothing was written");
    assert_eq!(left(), 0);

    let (n, files, _) = begun(&drags);
    assert!(drags.ready(n, vec![files.join("a")]));
    let (next, ..) = begun(&drags);
    assert_eq!(left(), 1, "the next takes its place");
    assert!(next > n);
    assert!(drags.give(n).is_err());
}

#[test]
fn one_drag_at_a_time_and_a_dropped_run_stays() {
    let dir = tempfile::tempdir().unwrap();
    let drags = drags(dir.path());
    let (n, files, _) = begun(&drags);
    assert!(drags.ready(n, vec![files.join("a")]));
    assert_eq!(drags.give(n).unwrap(), [files.join("a")]);
    assert!(drags.give(n).is_err(), "no second drag of it");
    assert!(drags.begin(Arc::default()).is_err(), "nor a new run");
    drags.forget(n);
    assert!(files.exists(), "not while it is dragged");

    drags.gave(n, None);
    assert!(drags.give(n).is_ok(), "a drag cancelled can be done again");
    drags.gave(n, Some(KEPT_AFTER_DROP));
    drags.forget(n);
    drags.end();
    clear(drags.root());
    assert!(files.join("a").exists(), "a program may be copying it");
}

/// A program opens a dropped file where it is: what it saves there stays, and the rest goes when its time is over.
#[test]
fn a_dropped_file_that_was_changed_since_is_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let drags = drags(dir.path());
    let dropped = || {
        let (n, files, _) = begun(&drags);
        assert!(drags.ready(n, vec![files.join("a")]));
        drags.give(n).unwrap();
        drags.gave(n, Some(Duration::ZERO));
        files
    };
    let (same, changed) = (dropped(), dropped());
    let saved = std::fs::File::options().write(true).open(changed.join("a"));
    (saved
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(1)))
    .unwrap();
    clear(drags.root());
    assert!(!same.exists());
    assert!(changed.join("a").exists());
}

/// Files gone from the temporary folder are not dragged.
#[test]
fn files_that_are_gone_are_to_be_dragged_again() {
    let dir = tempfile::tempdir().unwrap();
    let drags = drags(dir.path());
    let (n, files, _) = begun(&drags);
    assert!(drags.ready(n, vec![files.join("a")]));
    std::fs::remove_file(files.join("a")).unwrap();
    assert!(drags.give(n).is_err());
}

/// Only a real folder with a number for a name and the studio's marker goes, and only when its time is over; what a link
/// in it leads to stays.
#[test]
fn the_cleaner_takes_only_the_studios_own_folders_past_their_time() {
    let dir = tempfile::tempdir().unwrap();
    let drags = drags(dir.path());
    let root = drags.root().to_path_buf();
    let past = |folder: &Path| keep(folder, Duration::ZERO).unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("mine"), "mine").unwrap();

    let (_, over) = new_folder(&root, 0).unwrap();
    std::fs::create_dir(over.join(FILES)).unwrap();
    crate::legacy::build_guard_tests::junction(&over.join(FILES).join("link"), &outside);
    past(&over);
    let (_, young) = new_folder(&root, 0).unwrap();
    let (_, unmarked) = new_folder(&root, 0).unwrap();
    std::fs::write(unmarked.join(MARKER), "something else").unwrap();
    past(&unmarked);
    let (_, named) = new_folder(&root, 0).unwrap();
    past(&named);
    std::fs::rename(&named, root.join("mine")).unwrap();
    // A folder elsewhere that looks like a run, behind a link that does too.
    let (_, elsewhere) = new_folder(&outside, 0).unwrap();
    past(&elsewhere);
    crate::legacy::build_guard_tests::junction(&root.join("99"), &elsewhere);

    clear(&root);
    let mut left: Vec<_> = (std::fs::read_dir(&root).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    left.sort();
    assert_eq!(left, [young, unmarked, root.join("99"), root.join("mine")]);
    assert!(outside.join("mine").exists() && elsewhere.join(MARKER).exists());
}

#[test]
fn a_root_that_is_a_link_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    let (_, run) = new_folder(&outside, 0).unwrap();
    keep(&run, Duration::ZERO).unwrap();
    let root = dir.path().join("drag-out");
    crate::legacy::build_guard_tests::junction(&root, &outside);
    clear(&root);
    assert!(run.exists());
}

#[test]
fn a_temporary_folder_in_a_client_is_refused_as_extract_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _) = opened(dir.path(), false);
    refuse_root(&state, drags(dir.path()).root()).unwrap();
    assert!(refuse_root(&state, &dir.path().join("EP").join("drag-out")).is_err());
}
