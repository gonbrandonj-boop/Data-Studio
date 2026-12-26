//! The "Original client" project. Its manifest and the move that keeps a client's work in it
//! The move loses nothing; a move refused or failed at any step changes nothing; a move, a
//! save and a rebuild of one client refuse each other.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::build::rebuild;
use super::changes::{self, create_folder};
use super::changes_more1_tests::work;
use super::changes_tests::{AT, Opened};
use super::hold::{REBUILT, SAVED, running};
use super::import::{import, replace};
use super::original::{AT_STEP, KEPT, adopt, keep};
use super::places;
use super::save::save;
use super::setup::{AFTER_READ, choose_server, setup_of};
use super::tests::refusal;
use crate::project::Project;

// ---- the manifest ---------------------------------------------------------------------------------------------------

// ---- the move -------------------------------------------------------------------------------------------------------

/// Every file below `dir` with its bytes, by its path below `dir`.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let below = path.strip_prefix(root).unwrap().to_path_buf();
                out.push((below, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Fails, naming the files only, when `got` is not `want`.
fn same_files(got: &[(PathBuf, Vec<u8>)], want: &[(PathBuf, Vec<u8>)], what: &str) {
    let names = |files: &[(PathBuf, Vec<u8>)]| {
        files
            .iter()
            .map(|(p, b)| format!("{} ({} bytes)", p.display(), b.len()))
            .collect::<Vec<_>>()
    };
    assert!(
        got == want,
        "{what}: {:?} is not {:?}",
        names(got),
        names(want)
    );
}

/// `dir` as a note names it: with forward slashes, which the words of a list that does not read keep as they are.
fn shown(dir: &Path) -> String {
    dir.display().to_string().replace('\\', "/")
}

/// A client with a change list (a replace, an import, a new folder) and a server folder linked, and where its project
/// goes.
struct Kept {
    o: Opened,
    own: PathBuf,
    project: PathBuf,
}

impl Kept {
    fn new() -> Self {
        let o = Opened::new(false);
        let seen = o.seen();
        replace(&o.state, o.id, &seen, 2, &o.file("b.dds", b"NEW B")).unwrap();
        let new = o.file("new.txt", b"a new file");
        import(&o.state, o.id, &seen, 0, &[new], &[], None).unwrap();
        create_folder(&o.state, o.id, &seen, 0, "New").unwrap();
        let server = o.dir.path().join("server").join("Data");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(server.join("Map.ini"), b"").unwrap(); // an old server's mark
        choose_server(&o.state, o.id, &server).unwrap();
        let own = work(&o.state, o.id);
        let project = o.dir.path().join("Projects").join("EP4 kept");
        Self { o, own, project }
    }

    /// The client's pair as bytes.
    fn pair(&self) -> Vec<Vec<u8>> {
        let sah = &self.o.sah;
        vec![
            std::fs::read(sah).unwrap(),
            std::fs::read(sah.with_extension("saf")).unwrap(),
        ]
    }

    fn keep(&self) -> crate::error::CommandResult<Project> {
        keep(&self.o.state, &self.o.sah, &self.project)
    }

    /// The old folder as it was, nothing in the new one, the list where it was and still taking changes.
    fn unchanged(&self, before: &[(PathBuf, Vec<u8>)], texts: &[String]) {
        same_files(&files(&self.own), before, "the old work folder");
        assert!(!self.project.exists(), "the new folder was left");
        assert_eq!(work(&self.o.state, self.o.id), self.own);
        assert_eq!(self.o.texts(), texts);
        let name = format!("After {}", texts.len());
        create_folder(&self.o.state, self.o.id, &self.o.seen(), 0, &name).unwrap();
        assert_eq!(self.o.texts().len(), texts.len() + 1);
    }
}

/// A command that took the old folder before the switch (it waited for the list while the move ran) is refused there
/// in words and changes nothing.
#[test]
fn a_command_that_took_the_old_folder_is_refused_there() {
    let k = Kept::new();
    k.keep().unwrap();
    let after = files(&k.own);
    let held = changes::hold(&k.own).unwrap();
    let refused = refusal(changes::read(&k.own));
    drop(held);
    assert!(refused.contains("open that project"), "{refused}");
    same_files(&files(&k.own), &after, "the old folder");
}

/// A move refused or failed at any step changes nothing: the old folder stays whole and usable, no new folder is
/// left, the claim and the hold are given back.
#[test]
fn a_move_refused_or_failed_at_each_step_changes_nothing() {
    for step in ["copy", "read back", "manifest", "switch", "notes"] {
        let k = Kept::new();
        let (before, texts) = (files(&k.own), k.o.texts());
        AT_STEP.with(|hook| *hook.borrow_mut() = Some(Box::new(move |at, _| at == step)));
        let refused = refusal(k.keep());
        AT_STEP.with(|hook| *hook.borrow_mut() = None);
        assert!(refused.contains("Nothing was moved"), "{step}: {refused}");
        k.unchanged(&before, &texts);
        assert!(k.keep().is_ok(), "{step}: the move runs when asked again");
    }
}

/// Refused before anything is copied: a folder that holds something, one in the client's folder or in the studio's
/// places, a client kept already; and a copy that cannot be read halfway through, which removes what it copied.
#[test]
fn a_move_into_a_wrong_folder_or_halfway_changes_nothing() {
    let k = Kept::new();
    let (before, texts) = (files(&k.own), k.o.texts());
    let other = k.o.dir.path().join("Projects").join("theirs");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("notes.txt"), b"the user's").unwrap();
    let client = k.o.sah.parent().unwrap().join("Project");
    let places = k.own.parent().unwrap().join("Project");
    for (dir, words) in [
        (&other, "holds files"),
        (&client, "inside the client's folder"),
        (&places, "the studio's own folder"),
    ] {
        let refused = refusal(keep(&k.o.state, &k.o.sah, dir));
        assert!(refused.contains(words), "{}: {refused}", dir.display());
        assert!(refused.contains("Nothing was moved"), "{refused}");
    }
    same_files(
        &files(&other),
        &[(PathBuf::from("notes.txt"), b"the user's".to_vec())],
        "the user's folder",
    );
    assert!(!client.exists() && !places.exists());
    k.unchanged(&before, &texts);

    let before = files(&k.own);
    let texts = k.o.texts();
    // The last copy of the list, which the move reaches after it has copied another: it fails halfway.
    let last = before
        .iter()
        .rev()
        .find(|(p, _)| p.starts_with("changes"))
        .unwrap()
        .0
        .clone();
    assert!(before.iter().position(|(p, _)| *p == last).unwrap() > 0);
    let locked = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &k.own.join(&last),
        studio_formats::share::Hold::Alone,
    )
    .unwrap();
    // Only Windows refuses to move a file another program holds.
    let refused = cfg!(windows).then(|| refusal(k.keep()));
    drop(locked);
    if let Some(refused) = refused {
        assert!(refused.contains("Nothing was moved"), "{refused}");
        k.unchanged(&before, &texts);
    }

    k.keep().unwrap();
    let refused = refusal(keep(&k.o.state, &k.o.sah, &other));
    assert!(refused.contains("kept as a project"), "{refused}");
}

/// A move, a save and a rebuild of one client refuse each other in words, and the refused one writes nothing.
#[test]
fn a_move_a_save_and_a_rebuild_refuse_each_other() {
    let k = Kept::new();
    for (other, words) in [(SAVED, "being saved"), (REBUILT, "being rebuilt")] {
        let (before, texts) = (files(&k.own), k.o.texts());
        let claim = running(&k.o.state, k.o.id, other).unwrap();
        let refused = refusal(k.keep());
        drop(claim);
        assert!(refused.contains(words), "{refused}");
        assert!(refused.contains("Nothing was moved"), "{refused}");
        k.unchanged(&before, &texts);
    }
    let out = tempfile::tempdir().unwrap();
    let plan = rebuild(&k.o.state, k.o.id, out.path()).unwrap();
    let refused = refusal(k.keep());
    drop(plan);
    assert!(refused.contains("being rebuilt"), "{refused}");

    let (seen, pair, id) = (k.o.seen(), k.pair(), k.o.id);
    let into = out.path().join("rebuilt");
    let tried = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let said = std::rc::Rc::clone(&tried);
    AT_STEP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |at, state| {
            if at == "switch" {
                let saved = save(state, id, &seen, AT).map(|o| o.message);
                let rebuilt = rebuild(state, id, &into).map(|_| "rebuilt".to_owned());
                said.borrow_mut().extend([saved, rebuilt]);
            }
            false
        }));
    });
    let moved = k.keep();
    AT_STEP.with(|hook| *hook.borrow_mut() = None);
    moved.unwrap();
    let tried = tried.borrow();
    assert_eq!(tried.len(), 2, "the hook ran once");
    for refused in tried.iter() {
        let refused = refused.as_ref().unwrap_err().message.clone();
        assert!(refused.contains(&format!("being {KEPT}")), "{refused}");
    }
    assert_eq!(k.pair(), pair, "nothing was saved into the client");
    assert!(!out.path().join("rebuilt").exists(), "nothing was rebuilt");
}

/// The user moves the project folder by hand: until it is opened from there, the client's list is refused in words
/// naming where it was; opened, the place follows it, with its list and its episode.
#[test]
fn a_project_moved_by_hand_is_followed_when_it_opens() {
    let k = Kept::new();
    let texts = k.o.texts();
    k.keep().unwrap();
    let profile = k.o.state.profile.clone().unwrap();
    // A copy opened while the project is still there is refused: the client stays with its project.
    let copy = k.o.dir.path().join("Copy");
    for (below, bytes) in files(&k.project) {
        std::fs::create_dir_all(copy.join(&below).parent().unwrap()).unwrap();
        std::fs::write(copy.join(&below), bytes).unwrap();
    }
    let refused = refusal(adopt(&profile, &Project::open(&copy).unwrap()));
    assert!(refused.contains("still there"), "{refused}");
    assert_eq!(work(&k.o.state, k.o.id), k.project);
    places::set_episode(&k.project, Some(5)).unwrap();
    let elsewhere = k.o.dir.path().join("Elsewhere");
    std::fs::rename(&k.project, &elsewhere).unwrap();
    let refused = refusal(changes::view(&k.o.state, k.o.id));
    assert!(refused.contains(&shown(&k.project)), "{refused}");

    adopt(&profile, &Project::open(&elsewhere).unwrap()).unwrap();
    assert_eq!(work(&k.o.state, k.o.id), elsewhere);
    assert_eq!(k.o.texts(), texts);
    assert_eq!(places::episode(&elsewhere), Some(5));
    assert!(places::set_episode(&elsewhere, Some(7)).is_err());
    assert_eq!(places::episode(&elsewhere), Some(5));
}

/// A setup change that has read the setup when the move starts, and writes after: the move waits for it on
/// setup's lock, so it is written first and goes into the project with the rest. The old folder keeps the note.
#[test]
fn a_setup_change_under_way_goes_into_the_project() {
    let k = Kept::new();
    let server = k.o.dir.path().join("Server Two").join("Data");
    std::fs::create_dir_all(&server).unwrap();
    std::fs::write(server.join("Map.ini"), b"").unwrap(); // an old server's mark
    let (read, was_read) = std::sync::mpsc::channel::<()>();
    let (go, may_go) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let linking = scope.spawn(|| {
            AFTER_READ.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    read.send(()).unwrap();
                    may_go.recv().unwrap();
                }));
            });
            choose_server(&k.o.state, k.o.id, &server)
        });
        was_read.recv().unwrap();
        let moving = scope.spawn(|| k.keep());
        // Without setup's lock the move runs to its end meanwhile; with it, the move waits for the change.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !moving.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        go.send(()).unwrap();
        linking.join().unwrap().unwrap();
        moving.join().unwrap().unwrap();
    });
    let kept = std::fs::read_to_string(k.project.join("setup.json")).unwrap();
    assert!(kept.contains("Server Two"), "the project's setup: {kept}");
    let old = std::fs::read(k.own.join("setup.json")).unwrap();
    assert!(
        serde_json::from_slice::<String>(&old).is_ok(),
        "the old folder's setup.json is no longer the note: {}",
        String::from_utf8_lossy(&old)
    );
}

// ---- a kill at any step loses nothing and leaves the client usable ------------------------------

/// A kill of a move into `dir` at the `nth` call of step `at`: the process stops there, and nothing is undone (a panic skips the undo).
fn kill_at(k: &Kept, dir: &Path, at: &'static str, nth: usize) {
    let seen = std::cell::Cell::new(0);
    AT_STEP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |name, _| {
            if name == at {
                seen.set(seen.get() + 1);
                if seen.get() == nth {
                    panic!("killed at {at} #{nth}");
                }
            }
            false
        }));
    });
    let moved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        keep(&k.o.state, &k.o.sah, dir)
    }));
    AT_STEP.with(|hook| *hook.borrow_mut() = None);
    assert!(moved.is_err(), "{at} #{nth}: the move ran to its end");
}

/// Every file the old folder held is still there byte for byte: under its own name or, for a list a note took the
/// place of, under its before-project name.
fn survived(own: &Path, before: &[(PathBuf, Vec<u8>)], what: &str) {
    let now = files(own);
    for (path, bytes) in before {
        let aside = match path.to_str() {
            Some("changes.json") => Some("changes.before-project.json"),
            Some("setup.json") => Some("setup.before-project.json"),
            _ => None,
        };
        let there = now.contains(&(path.clone(), bytes.clone()))
            || aside.is_some_and(|aside| now.contains(&(PathBuf::from(aside), bytes.clone())));
        assert!(there, "{what}: {} is lost", path.display());
    }
}

/// Killed while the notes are written, the client keeps its
/// whole list; a new Replace and the next view's cleanup leave every copy the list names as it was.
#[test]
fn a_kill_in_the_notes_loses_no_copy() {
    let k = Kept::new();
    let (before, texts) = (files(&k.own), k.o.texts());
    kill_at(&k, &k.project, "notes", 1);
    survived(&k.own, &before, "notes #1");
    assert_eq!(k.o.texts(), texts, "the client's list after the kill");
    let seen = k.o.seen();
    replace(
        &k.o.state,
        k.o.id,
        &seen,
        3,
        &k.o.file("other.dds", b"OTHER BYTES"),
    )
    .unwrap();
    create_folder(&k.o.state, k.o.id, &seen, 0, "Later").unwrap();
    let _ = k.o.texts();
    for step in changes::read(&k.own).unwrap().changes {
        if let Some(copy) = step.change.copy() {
            let bytes = std::fs::read(k.own.join("changes").join(&copy.file)).unwrap();
            let sha = hex::encode(studio_formats::crypto::sha256(&bytes));
            assert_eq!(sha, copy.sha256, "{} was written over", copy.file);
        }
    }
    for (path, bytes) in &before {
        if path.starts_with("changes") {
            assert_eq!(
                &std::fs::read(k.own.join(path)).unwrap(),
                bytes,
                "{}",
                path.display()
            );
        }
    }
    // The folder of the stopped move holds its files: the move runs again into another.
    let again = k.o.dir.path().join("Projects").join("Again");
    keep(&k.o.state, &k.o.sah, &again).unwrap();
    assert_eq!(work(&k.o.state, k.o.id), again);
    assert_eq!(k.o.texts().len(), texts.len() + 2);
}

/// A kill at each step of a move leaves every file of the old folder, and a client that works. Before the
/// notes its list is where it was, whole, and "Keep as a project…" runs again; after them, the project opens and takes
/// the client up with its list and its setup.
#[test]
fn a_kill_at_each_step_leaves_a_client_that_works() {
    let steps = [
        ("copy", 1),
        ("copy", 3),
        ("read back", 1),
        ("manifest", 1),
        ("notes", 1),
        ("notes", 2),
        ("switch", 1),
    ];
    for (at, nth) in steps {
        let what = format!("{at} #{nth}");
        let k = Kept::new();
        let (before, texts) = (files(&k.own), k.o.texts());
        let setup = setup_of(&k.o.state, k.o.id).unwrap();
        kill_at(&k, &k.project, at, nth);
        survived(&k.own, &before, &what);
        if changes::read(&k.own).is_ok() {
            assert_eq!(work(&k.o.state, k.o.id), k.own, "{what}");
            assert_eq!(k.o.texts(), texts, "{what}: the list where it was");
            let again = k.o.dir.path().join("Projects").join("Again");
            keep(&k.o.state, &k.o.sah, &again).unwrap_or_else(|e| panic!("{what}: {}", e.message));
            assert_eq!(work(&k.o.state, k.o.id), again, "{what}");
        } else {
            let profile = k.o.state.profile.clone().unwrap();
            let project =
                Project::open(&k.project).unwrap_or_else(|e| panic!("{what}: {}", e.message));
            adopt(&profile, &project).unwrap_or_else(|e| panic!("{what}: {}", e.message));
            assert_eq!(work(&k.o.state, k.o.id), k.project, "{what}");
        }
        assert_eq!(k.o.texts(), texts, "{what}: the list");
        assert_eq!(
            setup_of(&k.o.state, k.o.id).unwrap(),
            setup,
            "{what}: the setup"
        );
        create_folder(&k.o.state, k.o.id, &k.o.seen(), 0, "After").unwrap();
        assert_eq!(k.o.texts().len(), texts.len() + 1, "{what}");
    }
}

// ---- a change under way and the lock --------------------------------------------------------------------------------

/// A setup change holds the client's folder lock from before its read to after its write, so another studio's
/// setup change or move never crosses it; it is refused while another studio holds that lock, and a move holds it at
/// every step. The other studio is a second AppState over the same profile, and the folder lock it takes: the
/// in-process locks are one per process, so only the folder lock stands between two processes.
#[test]
fn a_setup_change_and_another_studio_never_cross() {
    use studio_formats::archive::folder_write::FolderLock;
    let k = Kept::new();
    let lock = k.own.join("changes");
    let other = super::tests::state(&k.o.dir.path().join("profile"));
    let id = crate::commands::legacy_open::open(&other, &k.o.sah)
        .unwrap()
        .id;
    let s3 = k.o.dir.path().join("S3").join("Data");
    std::fs::create_dir_all(&s3).unwrap();
    std::fs::write(s3.join("Map.ini"), b"").unwrap(); // an old server's mark
    let before = std::fs::read(k.own.join("setup.json")).unwrap();
    let held = FolderLock::take(&lock).unwrap().unwrap();
    let refused = refusal(choose_server(&other, id, &s3));
    assert!(refused.contains("held right now by"), "{refused}");
    assert_eq!(std::fs::read(k.own.join("setup.json")).unwrap(), before);
    drop(held);
    let free = std::rc::Rc::new(std::cell::Cell::new(None));
    let (at, seen) = (lock.clone(), free.clone());
    AFTER_READ.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            seen.set(Some(FolderLock::take(&at).unwrap().is_some()));
        }));
    });
    let changed = choose_server(&other, id, &s3);
    AFTER_READ.with(|hook| *hook.borrow_mut() = None);
    changed.unwrap();
    assert_eq!(
        free.get(),
        Some(false),
        "the folder was free between the read and the write"
    );
    let steps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (at, seen) = (lock.clone(), steps.clone());
    AT_STEP.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move |name, _| {
            let free = FolderLock::take(&at).unwrap().is_some();
            seen.borrow_mut().push((name.to_owned(), free));
            false
        }));
    });
    let moved = k.keep();
    AT_STEP.with(|hook| *hook.borrow_mut() = None);
    moved.unwrap();
    assert!(
        steps.borrow().iter().all(|(_, free)| !free),
        "{:?}",
        steps.borrow()
    );
    let project = setup_of(&k.o.state, k.o.id).unwrap().server.unwrap().path;
    assert_eq!(project, s3);
}

/// A job of this studio holding the client's work folder (an extraction above it) refuses a setup
/// change in the lock's own words, naming that job, never as another studio; nothing is changed.
#[test]
fn a_job_of_this_studio_above_the_work_folder_is_named_by_a_refused_setup_change() {
    use studio_formats::archive::folder_write::FolderLock;
    let k = Kept::new();
    let s3 = k.o.dir.path().join("S3").join("Data");
    std::fs::create_dir_all(&s3).unwrap();
    std::fs::write(s3.join("Map.ini"), b"").unwrap(); // an old server's mark
    let before = std::fs::read(k.own.join("setup.json")).unwrap();
    let held = FolderLock::take_for(&k.own, "an extraction")
        .unwrap()
        .unwrap();
    let refused = refusal(choose_server(&k.o.state, k.o.id, &s3));
    assert!(
        refused.contains("an extraction in this studio"),
        "{refused}"
    );
    assert!(!refused.contains("Another studio"), "{refused}");
    assert_eq!(std::fs::read(k.own.join("setup.json")).unwrap(), before);
    drop(held);
}

/// An undo that cannot put a list back (its kept copy held open: the rename back over the note is refused) keeps
/// the project, whose lists are whole, and says how to go on; the project then takes the client up. For each list.
#[cfg(windows)]
#[test]
fn an_undo_that_cannot_put_a_list_back_keeps_the_project() {
    for stuck in ["changes.before-project.json", "setup.before-project.json"] {
        let k = Kept::new();
        let (before, texts) = (files(&k.own), k.o.texts());
        let setup = setup_of(&k.o.state, k.o.id).unwrap();
        let aside = k.own.join(stuck);
        let held = std::rc::Rc::new(std::cell::RefCell::new(None));
        let open = held.clone();
        AT_STEP.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move |name, _| {
                let at = name == "switch";
                if at {
                    // Read sharing only.
                    let file = studio_formats::share::open(
                        std::fs::OpenOptions::new().read(true),
                        &aside,
                        studio_formats::share::Hold::Reader,
                    );
                    *open.borrow_mut() = Some(file.unwrap());
                }
                at
            }));
        });
        let refused = refusal(k.keep());
        AT_STEP.with(|hook| *hook.borrow_mut() = None);
        drop(held.borrow_mut().take());
        assert!(
            refused.contains(&k.project.display().to_string()),
            "{stuck}: {refused}"
        );
        assert!(refused.contains("Open a project"), "{stuck}: {refused}");
        survived(&k.own, &before, stuck);
        let profile = k.o.state.profile.clone().unwrap();
        adopt(&profile, &Project::open(&k.project).unwrap()).unwrap();
        assert_eq!(work(&k.o.state, k.o.id), k.project, "{stuck}");
        assert_eq!(k.o.texts(), texts, "{stuck}");
        assert_eq!(setup_of(&k.o.state, k.o.id).unwrap(), setup, "{stuck}");
    }
}

/// A move stopped after its manifest, then a newer one stopped after its notes. The older project, opened by hand,
/// is refused in words naming the newer one, which then takes the client up with the newest list.
#[test]
fn an_older_stopped_project_does_not_take_the_client() {
    let k = Kept::new();
    kill_at(&k, &k.project, "manifest", 1);
    let seen = k.o.seen();
    replace(
        &k.o.state,
        k.o.id,
        &seen,
        3,
        &k.o.file("later.dds", b"LATER"),
    )
    .unwrap();
    create_folder(&k.o.state, k.o.id, &seen, 0, "Later").unwrap();
    let texts = k.o.texts();
    let newer = k.o.dir.path().join("Projects").join("Second");
    kill_at(&k, &newer, "switch", 1);
    let profile = k.o.state.profile.clone().unwrap();
    let refused = refusal(adopt(&profile, &Project::open(&k.project).unwrap()));
    assert!(refused.contains(&newer.display().to_string()), "{refused}");
    assert!(places::record_of(&k.own).unwrap().kept.is_none());
    adopt(&profile, &Project::open(&newer).unwrap()).unwrap();
    assert_eq!(work(&k.o.state, k.o.id), newer);
    assert_eq!(k.o.texts(), texts);
}
