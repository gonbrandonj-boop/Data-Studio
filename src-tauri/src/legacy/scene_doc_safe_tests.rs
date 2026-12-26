//! A scene's save, Save As, open and close when something is in the way ([`super`]): another program at the file,
//! a disk that does not keep what it is given, a folder that is not there, a project too large, a scene that is
//! busy, a file opened twice at once, and a scene that changed since its closing was asked.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::mpsc;
use std::time::Duration;

use super::super::tests::state;
use super::tests::{a_box, close, kept_files, moved, step, told};
use super::*;

const V2: &[u8] =
    include_bytes!("../../../crates/studio-art/tests/fixtures/shmodel-v2/scene-linked.shmodel");

/// What a view says of the document itself: its name, its file, whether it holds something unsaved, the revision.
fn stands(v: &SceneView) -> (String, Option<String>, bool, u64, Vec<String>) {
    let refs = v.refs.iter().map(|r| r.path.clone()).collect();
    (v.title.clone(), v.file.clone(), v.changed, v.revision, refs)
}

#[cfg(windows)]
#[test]
fn a_save_is_refused_while_another_program_has_the_file_open_to_write_and_not_while_one_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let id = new(&s).unwrap().doc_id;
    step(&s, id, a_box([1.0; 3])).unwrap();
    let file = dir.path().join("sword.shmodel");
    save_as(&s, id, &file).unwrap();
    let was = std::fs::read(&file).unwrap();
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    let before = view(&s, id).unwrap();

    // Another program has it open to write, as an editor or a tool that copies folders does.
    let other = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
    let refused = save(&s, id).unwrap_err();
    assert_eq!(refused.code, "busy", "{}", refused.message);
    assert!(refused.message.contains("is open in another program"));
    assert!(refused.message.contains("Nothing was written"));
    assert_eq!(std::fs::read(&file).unwrap(), was, "not a byte was written");
    let after = view(&s, id).unwrap();
    assert_eq!(
        (told(&after), stands(&after)),
        (told(&before), stands(&before))
    );
    assert!(after.changed, "the step is still the document's");
    drop(other);

    // A program that only reads it is not in the way.
    let reader = std::fs::File::open(&file).unwrap();
    assert!(!save(&s, id).unwrap().changed);
    drop(reader);
    let saved = told(&view(&s, id).unwrap());
    close(&s, id, false).unwrap();
    assert_eq!(told(&open(&s, &file).unwrap()), saved);
}

#[cfg(windows)]
#[test]
fn a_file_held_for_a_save_can_be_read_and_not_written_replaced_renamed_or_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sword.shmodel");
    std::fs::write(&path, b"what it was").unwrap();
    let other = dir.path().join("other.shmodel");
    std::fs::write(&other, b"another file").unwrap();

    let held = opened_for_save(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"what it was");
    assert!(std::fs::write(&path, b"written over").is_err());
    assert!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .is_err()
    );
    assert!(std::fs::rename(&path, dir.path().join("moved.shmodel")).is_err());
    assert!(
        std::fs::rename(&other, &path).is_err(),
        "nor is another file put in its place"
    );
    assert!(std::fs::remove_file(&path).is_err());
    // A second save of the same file at the same time waits its turn by being refused, not by writing too.
    assert!(opened_for_save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"what it was");
    drop(held);

    // Let go, it is an ordinary file again.
    std::fs::write(&path, b"written after").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"written after");
}

/// A disk that says it wrote and gives back one byte less than it took.
struct Lossy {
    file: std::fs::File,
    wrote: bool,
}

impl std::io::Write for Lossy {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.wrote = true;
        self.file.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl std::io::Seek for Lossy {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

impl Appended for Lossy {
    fn whole(&mut self) -> std::io::Result<Vec<u8>> {
        let mut bytes = self.file.whole()?;
        if self.wrote {
            bytes.pop();
        }
        Ok(bytes)
    }
    fn synced(&mut self) -> std::io::Result<()> {
        self.file.sync_all()
    }
    fn cut_to(&mut self, len: u64) -> std::io::Result<()> {
        self.wrote = false;
        self.file.set_len(len)
    }
}

#[test]
fn a_save_that_does_not_read_back_as_written_did_not_happen_and_the_file_is_what_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sword.shmodel");
    let before = b"what it was".to_vec();
    std::fs::write(&path, &before).unwrap();
    let at = FileAt {
        path: path.clone(),
        entries: 0,
        len: before.len() as u64,
        sha: sha256(&before),
    };

    let mut lossy = Lossy {
        file: opened_for_save(&path).unwrap(),
        wrote: false,
    };
    let refused = saved_through(&mut lossy, &at, b" and more", "sword.shmodel").unwrap_err();
    assert_eq!(refused.code, "io");
    assert!(
        refused
            .message
            .contains("does not read back as it was written"),
        "{}",
        refused.message
    );
    assert!(
        refused
            .message
            .contains("taken back to what it held before the save")
    );
    drop(lossy);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // A file that is not the one the document last saw is not written to, whatever it holds now.
    let stale = FileAt {
        len: at.len - 1,
        ..at.clone()
    };
    let mut held = opened_for_save(&path).unwrap();
    let refused = saved_through(&mut held, &stale, b" and more", "sword.shmodel").unwrap_err();
    assert_eq!(refused.code, "changed_outside");
    drop(held);
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // A disk that keeps what it is given: the file is what it was and what was added, and that is what is answered.
    let mut held = opened_for_save(&path).unwrap();
    let (len, sha) = saved_through(&mut held, &at, b" and more", "sword.shmodel").unwrap();
    drop(held);
    let now = std::fs::read(&path).unwrap();
    assert_eq!(now, b"what it was and more");
    assert_eq!((len, sha), (now.len() as u64, sha256(&now)));
}

#[test]
fn a_save_as_that_fails_leaves_the_scene_its_file_its_picture_names_and_every_step_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let picture = first.join("blade.dds");
    std::fs::write(&picture, b"blade picture").unwrap();
    let id = new(&s).unwrap().doc_id;
    step(&s, id, a_box([1.0; 3])).unwrap();
    ref_add(&s, id, &picture, None).unwrap();
    let file = first.join("sword.shmodel");
    save_as(&s, id, &file).unwrap();
    // Unsaved work, and a step that was undone and can be made again.
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    step(&s, id, moved(0, [0.0, 2.0, 0.0])).unwrap();
    go(&s, id, Go::Undo).unwrap();
    let before = view(&s, id).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(before.refs[0].path, "blade.dds");
    assert_eq!((before.steps.len(), before.done), (4, 3));
    let as_it_was = |why: &str| {
        let now = view(&s, id).unwrap();
        assert_eq!(told(&now), told(&before), "{why}");
        assert_eq!(stands(&now), stands(&before), "{why}");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{why}");
    };

    // Into a folder that cannot be made: a file has its name. The disk refuses after the pictures were named anew.
    let nowhere = picture.join("sword.shmodel");
    let refused = save_as(&s, id, &nowhere).unwrap_err();
    assert_eq!(refused.code, "io", "{}", refused.message);
    assert_eq!(std::fs::read(&picture).unwrap(), b"blade picture");
    as_it_was("a folder that cannot be made");

    // Into another folder, where the picture has another name, and the file would be too large to open again: the
    // names are back as they were, and no file is left there.
    with(&s, id, |d| {
        d.most_file = 64;
        Ok(())
    })
    .unwrap();
    let target = second.join("sword.shmodel");
    let refused = save_as(&s, id, &target).unwrap_err();
    assert_eq!(refused.code, "too_large", "{}", refused.message);
    assert!(refused.message.contains("Nothing was written"));
    assert!(!target.exists());
    as_it_was("too large");

    // Over a file that is there.
    std::fs::write(&target, b"somebody's file").unwrap();
    assert!(save_as(&s, id, &target).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"somebody's file");
    as_it_was("a file that is there");
    std::fs::remove_file(&target).unwrap();

    // The step that was undone is made again, and the scene saves to the file it always had.
    with(&s, id, |d| {
        d.most_file = MOST_FILE;
        Ok(())
    })
    .unwrap();
    let again = go(&s, id, Go::Redo).unwrap();
    assert_eq!((again.steps.len(), again.done), (4, 4));
    assert!(!save(&s, id).unwrap().changed);
    // And then as a new file in the other folder, with the picture named from there.
    let saved = save_as(&s, id, &target).unwrap();
    assert_eq!(saved.refs[0].path, "../first/blade.dds");
    let was = told(&saved);
    close(&s, id, false).unwrap();
    assert_eq!(told(&open(&s, &target).unwrap()), was);
}

#[test]
fn a_project_at_the_size_limit_is_saved_and_one_byte_over_it_is_refused_with_nothing_written() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let id = new(&s).unwrap().doc_id;
    step(&s, id, a_box([1.0; 3])).unwrap();
    let file = dir.path().join("sword.shmodel");
    save_as(&s, id, &file).unwrap();
    let was = std::fs::read(&file).unwrap();
    step(&s, id, a_box([2.0; 3])).unwrap();
    let before = view(&s, id).unwrap();
    // What the save will add is counted without building it.
    let more = with(&s, id, |d| {
        let at = d.file.clone().unwrap();
        Ok(project::added_len(&d.history, at.entries)?)
    })
    .unwrap();
    assert!(more > 0);
    let whole = was.len() as u64 + more;
    let most = |most: u64| {
        with(&s, id, |d| {
            d.most_file = most;
            Ok(())
        })
        .unwrap();
    };

    most(whole - 1);
    let refused = save(&s, id).unwrap_err();
    assert_eq!(refused.code, "too_large", "{}", refused.message);
    assert_eq!(std::fs::read(&file).unwrap(), was);
    let after = view(&s, id).unwrap();
    assert_eq!(
        (told(&after), stands(&after)),
        (told(&before), stands(&before))
    );

    // At the limit to the byte it is saved, and it is as long as it was counted.
    most(whole);
    assert!(!save(&s, id).unwrap().changed);
    assert_eq!(std::fs::read(&file).unwrap().len() as u64, whole);
    let saved = told(&view(&s, id).unwrap());
    close(&s, id, false).unwrap();
    assert_eq!(told(&open(&s, &file).unwrap()), saved);
}

#[test]
fn a_scene_that_is_busy_keeps_no_other_scene_waiting_and_what_is_asked_of_it_waits_its_turn() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let busy = new(&s).unwrap().doc_id;
    let other = new(&s).unwrap().doc_id;
    step(&s, busy, a_box([1.0; 3])).unwrap();
    step(&s, other, a_box([1.0; 3])).unwrap();
    let long = Duration::from_secs(20);
    let s = &s;

    let (entered, is_in) = mpsc::channel::<()>();
    let (let_go, may_go) = mpsc::channel::<()>();
    let (answered, answer) = mpsc::channel::<usize>();
    let (waited, turn) = mpsc::channel::<usize>();
    std::thread::scope(|scope| {
        // Slow work in one scene: a large save, a long export.
        scope.spawn(move || {
            with(s, busy, |_| {
                entered.send(()).unwrap();
                may_go.recv().unwrap();
                Ok(())
            })
            .unwrap();
        });
        is_in.recv_timeout(long).unwrap();

        // The other scene takes a step and answers; a new scene is made and closed; the scenes are listed.
        scope.spawn(move || {
            let made = step(s, other, a_box([2.0; 3])).unwrap();
            answered.send(made.view.objects.len()).unwrap();
        });
        assert_eq!(answer.recv_timeout(long).unwrap(), 2);
        let third = new(s).unwrap().doc_id;
        close(s, third, false).unwrap();
        assert_eq!(slots(s).len(), 2);

        // What is asked of the busy scene waits for it, and is then made on the scene as that work left it.
        scope.spawn(move || {
            let made = step(s, busy, a_box([2.0; 3])).unwrap();
            waited.send(made.view.objects.len()).unwrap();
        });
        assert!(
            turn.recv_timeout(Duration::from_millis(300)).is_err(),
            "it waits while the scene is busy"
        );
        let_go.send(()).unwrap();
        assert_eq!(turn.recv_timeout(long).unwrap(), 2);
    });
}

#[test]
fn a_file_opened_twice_at_the_same_moment_is_one_scene_and_keeps_one_file_of_steps() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let s = state(&profile);
    // A layout 2 project: it opens as a copy that keeps its steps, so a second document would leave a second file.
    let file = dir.path().join("linked.shmodel");
    std::fs::write(&file, V2).unwrap();
    for round in 0..8 {
        let gate = std::sync::Barrier::new(2);
        let (a, b) = std::thread::scope(|scope| {
            let one = scope.spawn(|| {
                gate.wait();
                open(&s, &file).unwrap().doc_id
            });
            let two = scope.spawn(|| {
                gate.wait();
                open(&s, &file).unwrap().doc_id
            });
            (one.join().unwrap(), two.join().unwrap())
        });
        assert_eq!(a, b, "round {round}: one file, one scene");
        assert_eq!(slots(&s).len(), 1, "round {round}");
        assert_eq!(kept_files(&profile).len(), 1, "round {round}");
        close(&s, a, true).unwrap();
        assert!(kept_files(&profile).is_empty(), "round {round}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), V2);
}

#[test]
fn a_close_that_gives_up_work_is_refused_when_the_scene_changed_since_it_was_asked() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let s = state(&profile);
    let id = new(&s).unwrap().doc_id;
    let asked = step(&s, id, a_box([1.0; 3])).unwrap().view.revision;
    // A step that was still being made when the question was put lands while the answer is given.
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    let before = view(&s, id).unwrap();

    let refused = super::close(&s, id, true, Some(asked)).unwrap_err();
    assert_eq!(refused.code, "stale", "{}", refused.message);
    assert!(refused.message.contains("Nothing was closed"));
    let after = view(&s, id).unwrap();
    assert_eq!(
        (told(&after), stands(&after)),
        (told(&before), stands(&before))
    );
    assert_eq!(
        kept_files(&profile).len(),
        1,
        "what it kept is still on the disk"
    );

    // Without a yes it is the same question as ever.
    assert_eq!(
        super::close(&s, id, false, Some(after.revision))
            .unwrap_err()
            .code,
        "unsaved"
    );
    // Asked of the scene as it is, it closes; whatever still waited for it finds it closed.
    let slot = slots(&s).into_iter().find(|(i, _)| *i == id).unwrap().1;
    super::close(&s, id, true, Some(after.revision)).unwrap();
    assert!(slot.doc().closed);
    let gone = step(&s, id, a_box([1.0; 3])).unwrap_err();
    assert!(gone.message.contains("is not open"), "{}", gone.message);
    assert!(kept_files(&profile).is_empty());

    // A scene with nothing unsaved closes whatever revision the page saw.
    let empty = new(&s).unwrap().doc_id;
    super::close(&s, empty, false, Some(999)).unwrap();
}

#[test]
fn a_folder_of_unsaved_scenes_that_cannot_be_read_is_not_passed_for_an_empty_one() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    // Where the folder of kept steps should be there is a file: it cannot be listed, and nothing can be kept in it.
    let journals = crate::table_journal::Journals::dir(&profile);
    std::fs::create_dir_all(&journals).unwrap();
    let folder = journals.join(keep::FOLDER);
    std::fs::write(&folder, b"not a folder").unwrap();
    let s = state(&profile);

    let refused = keep::found(&s).unwrap_err();
    assert_eq!(refused.code, "io");
    assert!(
        refused.message.contains("cannot be read"),
        "{}",
        refused.message
    );
    assert!(refused.message.contains("still on the disk"));
    assert!(
        keep::bring_back(&s, "anything").is_err() && keep::discard(&s, "anything").is_err(),
        "nor is anything opened or removed from it"
    );
    // A scene made meanwhile says that its steps are on no disk, at once and for as long as that is so.
    let id = new(&s).unwrap().doc_id;
    let made = step(&s, id, a_box([1.0; 3])).unwrap().view;
    assert!(made.changed);
    assert!(made.unkept.is_some(), "the steps are not said to be kept");
    assert_eq!(view(&s, id).unwrap().unkept, made.unkept);
    assert_eq!(std::fs::read(&folder).unwrap(), b"not a folder");
    close(&s, id, true).unwrap();

    // With the folder readable again, a studio that finds nothing left says so.
    std::fs::remove_file(&folder).unwrap();
    assert!(keep::found(&s).unwrap().is_empty());
}
