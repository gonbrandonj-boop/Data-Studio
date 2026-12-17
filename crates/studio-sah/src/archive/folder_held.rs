//! The folders writing jobs hold, for [`FolderLock`]: no job writes in, above or below a
//! folder another one writes, in this studio or in another studio of this Windows account. This studio's holds are kept
//! in [`HELD`]. Every studio's are noted, a file each, in the folder the studio gives at its start ([`NOTES`],
//! `%LOCALAPPDATA%\Data Studio\held`): its process id, when that process first held a folder, what holds it,
//! and the folder as Windows finally opens it. A note is open while its hold lasts and goes with its last handle, also
//! when its studio is killed; one that no studio holds open (a power cut leaves it) is stale: it is ignored, and
//! removed. A notes folder that cannot be made, written or read is told in words ([`Hold::unnoted`]), never passed over,
//! and a note's own words never reach the studio's: only its process number and a few plain words do.
//!
//! [`FolderLock`]: super::folder_write::FolderLock

use std::fs::File;
use std::io::{ErrorKind, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::folder_write::DELETE_ON_CLOSE;

/// How long a writing job, a save included, waits for its folder, in all.
pub const PATIENCE: Duration = Duration::from_secs(2);
/// How often a waiting job asks again.
pub const STEP: Duration = Duration::from_millis(20);
/// The longest a note may say holds its folder for those words to be shown: the studio's own say it in fewer.
const WHAT_SHOWN: usize = 40;
/// Windows: others may read a note, and neither change, move nor delete it.
const SHARE_READ: u32 = 1;
/// Windows: the file is open in another program.
const SHARING_VIOLATION: i32 = 32;
/// Windows: access is denied; also the answer for a file that goes away with its last handle, while that one closes.
const DENIED: i32 = 5;
/// How long a file may take to go: past it the denial is a real one, and is told.
const GOING: Duration = Duration::from_millis(500);

/// This studio's holds: each folder as Windows finally opens it, and what holds it.
static HELD: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());
/// This studio's process id, and when it first held a folder (seconds since 1970): what its notes' names start with.
static STUDIO: LazyLock<(u32, u64)> = LazyLock::new(|| {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    (std::process::id(), since)
});
/// Numbers this studio's notes.
static NEXT: AtomicU64 = AtomicU64::new(0);
/// The folder of every studio's notes, given once by the studio at its start; never given in a test, which so writes
/// nothing into the user's profile.
static NOTES: OnceLock<PathBuf> = OnceLock::new();

/// Notes this process's holds in `notes` from now on; a folder given before stays.
pub(super) fn note_in(notes: PathBuf) {
    let _ = NOTES.set(notes);
}

/// The folder of every studio's notes, when the studio gave it.
pub(super) fn notes() -> Option<&'static Path> {
    NOTES.get().map(PathBuf::as_path)
}

/// `open`, asked again while Windows denies it because another studio is closing the file at this moment (a lock file and
/// a note go with their last handle). No other error tells the two denials apart, so a real one is told a little later.
pub(super) fn settled<T>(open: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    let until = Instant::now() + GOING;
    loop {
        match open() {
            Err(e) if e.raw_os_error() == Some(DENIED) && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(1));
            }
            done => return done,
        }
    }
}

/// Whether one of two folders is the other or lies in it, part by part (`P2` does not lie in `P`).
fn nests(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// A folder this studio holds, given back when it drops.
pub(super) struct Hold {
    real: PathBuf,
    _note: Option<File>,
    /// Why other studios may not see this hold, or may hold a folder above or below it unseen, in words.
    pub(super) unnoted: Option<String>,
}

impl Hold {
    /// Holds the folder `real` (as Windows finally opens it) for `what` (`"a build"`), or names what holds one at, above
    /// or below it: a job of this studio, or one of another studio by its note. No lock is held while a file is made or
    /// read: the hold is taken under [`HELD`]'s lock, then noted, then the other studios' notes are read;
    /// one found there gives it back. Two studios that take at once each find the other's note, so neither writes in
    /// the other's folder. The notes are in `notes` ([`NOTES`]).
    pub(super) fn take(real: &Path, what: &str, notes: Option<&Path>) -> Result<Self, String> {
        {
            let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((_, by)) = held.iter().find(|(h, _)| nests(h, real)) {
                return Err(format!("{by} in this studio"));
            }
            held.push((real.to_path_buf(), what.to_owned()));
        }
        let mut hold = Self {
            real: real.to_path_buf(),
            _note: None,
            unnoted: None,
        };
        // A process given no notes folder (a test; a studio with no %LOCALAPPDATA%) sees holds within itself only.
        let Some(notes) = notes else {
            return Ok(hold);
        };
        if let Err(e) = std::fs::create_dir_all(notes) {
            hold.unnoted = Some(format!(
                "the studio could not make {} for its notes of the folders its jobs hold ({e}), so other studios may \
                 not see this folder held",
                notes.display()
            ));
            return Ok(hold);
        }
        let mut troubles = Vec::new();
        match noted(notes, real, what) {
            Ok(note) => hold._note = Some(note),
            Err(e) => troubles.push(format!(
                "the studio could not note in {} that it holds this folder ({e}), so other studios may not see it held",
                notes.display()
            )),
        }
        let found = other_studio(notes, real, &mut troubles);
        hold.unnoted = (!troubles.is_empty()).then(|| troubles.join("; "));
        match found {
            Some(by) => Err(by),
            None => Ok(hold),
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = held.iter().position(|(h, _)| *h == self.real) {
            held.swap_remove(at);
        }
    }
}

/// A new note in `notes` of this studio's hold of `real` for `what`, open until the hold ends.
fn noted(notes: &Path, real: &Path, what: &str) -> std::io::Result<File> {
    let (pid, since) = *STUDIO;
    let name = format!("{pid}-{since}-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    let mut note = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(SHARE_READ)
        .custom_flags(DELETE_ON_CLOSE)
        .open(notes.join(name))?;
    note.write_all(format!("{pid}\n{since}\n{what}\n{}", real.display()).as_bytes())?;
    Ok(note)
}

/// What of another studio holds a folder at, above or below `real`, by the first live note of it in `notes`. Every
/// note that no studio holds open any more is removed on the way. A note counts only when its first line is a process
/// number and its second a time; what it says holds its folder is shown only as a few plain words ([`plain`]). What
/// could not be read is told in `troubles`.
fn other_studio(notes: &Path, real: &Path, troubles: &mut Vec<String>) -> Option<String> {
    let (pid, since) = *STUDIO;
    let mine = format!("{pid}-{since}-");
    let unread = |e: &std::io::Error| {
        format!(
            "the studio could not read the notes of the folders other studios hold in {} ({e}), so one they hold above \
             or below this folder may not have been seen",
            notes.display()
        )
    };
    let entries = match std::fs::read_dir(notes) {
        Ok(entries) => entries,
        Err(e) => {
            troubles.push(unread(&e));
            return None;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                troubles.push(unread(&e));
                continue;
            }
        };
        if entry.file_name().to_string_lossy().starts_with(&mine) {
            continue;
        }
        // A note its studio holds open cannot be removed; one that can be is stale, and goes.
        match std::fs::remove_file(entry.path()) {
            Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => {}
            _ => continue,
        }
        let text = match settled(|| std::fs::read_to_string(entry.path())) {
            Ok(text) => text,
            // Given back since: it holds nothing any more.
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                troubles.push(unread(&e));
                continue;
            }
        };
        let mut lines = text.splitn(4, '\n');
        let (Some(Ok(holder)), Some(Ok(_)), Some(what), Some(folder)) = (
            lines.next().map(str::parse::<u32>),
            lines.next().map(str::parse::<u64>),
            lines.next(),
            lines.next(),
        ) else {
            continue;
        };
        if nests(Path::new(folder), real) {
            return Some(format!(
                "{} in another studio (process {holder})",
                plain(what)
            ));
        }
    }
    None
}

/// What a note says holds its folder, when it is a few plain words, as the studio's own are; otherwise "a job".
fn plain(what: &str) -> &str {
    let plain = (1..=WHAT_SHOWN).contains(&what.len())
        && what.bytes().all(|b| b.is_ascii_lowercase() || b == b' ');
    if plain { what } else { "a job" }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::io::{BufRead as _, BufReader, Write as _};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::super::folder_write::{FolderLock, LOCK};

    /// The folder the other studio of [`other_studio`] holds, given it by the test that starts it.
    const OTHER_STUDIO: &str = "STUDIO_TEST_OTHER_STUDIO";
    /// The folder of the notes the other studio is given, as the studio gives its own at its start.
    const OTHER_NOTES: &str = "STUDIO_TEST_OTHER_NOTES";
    /// What [`other_studio`] says once it holds its folder.
    const HOLDING: &str = "other studio holds its folder";

    /// The other studio's process, killed when the test ends, passed or not.
    struct Other(std::process::Child);

    impl Drop for Other {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// A parent folder `P`, its `Sub`, and `B` beside it, in a new temporary folder.
    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("P");
        let (sub, beside) = (parent.join("Sub"), dir.path().join("B"));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(&beside).unwrap();
        (dir, parent, sub, beside)
    }

    /// A folder is not taken while this studio holds one above or below it, in either order; one beside it is.
    #[test]
    fn a_folder_above_or_below_a_held_one_is_not_taken() {
        let (_dir, parent, sub, beside) = folders();
        for (first, then) in [(&parent, &sub), (&sub, &parent)] {
            let held = FolderLock::take(first).unwrap().unwrap();
            assert!(
                FolderLock::take(then).unwrap().is_none(),
                "{} while {} is held",
                then.display(),
                first.display()
            );
            assert!(FolderLock::take(&beside).unwrap().is_some());
            drop(held);
            assert!(FolderLock::take(then).unwrap().is_some());
        }
    }

    /// A hold is taken, and the lock of this studio's holds let go, before any file is opened; given back,
    /// it is gone. A folder Windows cannot give the final path of (here, a missing one) is refused.
    #[test]
    fn a_hold_is_taken_before_any_file_is_opened() {
        let (_dir, parent, sub, _) = folders();
        let real = std::fs::canonicalize(&parent).unwrap();
        let hold = super::Hold::take(&real, "a build", None).unwrap();
        // The tests beside this one take it too, each for a moment, which on a busy computer is longer than a few tries.
        let until = Instant::now() + Duration::from_secs(10);
        while super::HELD.try_lock().is_err() {
            assert!(Instant::now() < until, "the lock of the holds is kept");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!parent.join(LOCK).exists());
        let by = FolderLock::take_for(&sub, "a test").unwrap().err().unwrap();
        assert_eq!(by, "a build in this studio");
        drop(hold);
        assert!(FolderLock::take_for(&sub, "a test").unwrap().is_ok());
        assert!(FolderLock::take_for(&parent.join("Missing"), "a test").is_err());
    }

    /// The notes in `notes` that name `folder` (as Windows finally opens it).
    fn naming(notes: &Path, folder: &Path) -> Vec<PathBuf> {
        let real = std::fs::canonicalize(folder).unwrap();
        let real = real.to_string_lossy();
        let Ok(entries) = std::fs::read_dir(notes) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|note| std::fs::read_to_string(note).is_ok_and(|text| text.ends_with(&*real)))
            .collect()
    }

    /// Tests never write into the user's profile. Only the studio gives the folder of the notes, at
    /// its start; without it, as in every test, a hold notes nothing in `%LOCALAPPDATA%\Data Studio\held`.
    /// Given one, a hold is noted there alone, while it lasts.
    #[test]
    fn a_hold_is_noted_only_in_the_folder_given() {
        let (dir, parent, sub, _) = folders();
        let real = std::env::var_os("LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join("Data Studio").join("held"));
        let held = FolderLock::take_for(&parent, "a test").unwrap().unwrap();
        if let Some(real) = &real {
            assert!(
                naming(real, &parent).is_empty(),
                "noted in {}",
                real.display()
            );
        }
        drop(held);
        let notes = dir.path().join("notes");
        let held = FolderLock::take_in(&sub, "a test", Some(&notes))
            .unwrap()
            .unwrap();
        assert_eq!(naming(&notes, &sub).len(), 1);
        if let Some(real) = &real {
            assert!(naming(real, &sub).is_empty(), "noted in {}", real.display());
        }
        drop(held);
        assert!(naming(&notes, &sub).is_empty());
    }

    /// While another studio (this test program run again, a second process, given the folder of
    /// the notes as the studio is) holds a folder for a build, this one takes no folder at, above or below it and is
    /// told which studio holds it; one beside it is taken. Once that studio is killed (as a crash ends it), its hold is
    /// gone.
    #[test]
    fn a_folder_another_studio_holds_above_or_below_is_not_taken() {
        let (dir, parent, sub, beside) = folders();
        let notes = tempfile::tempdir().unwrap();
        let take =
            |folder: &Path| FolderLock::take_in(folder, "a test", Some(notes.path())).unwrap();
        let mut other = Other(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "archive::folder_held::tests::other_studio",
                    "--exact",
                    "--ignored",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(OTHER_STUDIO, &parent)
                .env(OTHER_NOTES, notes.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let said = BufReader::new(other.0.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .any(|line| line.contains(HOLDING));
        assert!(said, "the other studio did not take its folder");
        for folder in [&parent, &sub, &dir.path().to_path_buf()] {
            let by = take(folder).err();
            let by = by.unwrap_or_else(|| panic!("{} was taken", folder.display()));
            assert!(
                by.contains("a build in another studio") && by.contains(&other.0.id().to_string()),
                "{by}"
            );
        }
        assert!(take(&beside).is_ok());
        drop(other);
        for folder in [&parent, &sub] {
            assert!(take(folder).is_ok(), "{}", folder.display());
        }
    }

    /// The other studio of [`a_folder_another_studio_holds_above_or_below_is_not_taken`]: given the folder of the notes
    /// as the studio is at its start, holds the folder it is given for a build until it is killed. Run alone it does
    /// nothing.
    #[test]
    #[ignore = "the other studio of a test, started by it"]
    fn other_studio() {
        let (Some(folder), Some(notes)) = (
            std::env::var_os(OTHER_STUDIO),
            std::env::var_os(OTHER_NOTES),
        ) else {
            return;
        };
        FolderLock::note_holds_in(PathBuf::from(notes));
        let _lock = FolderLock::take_for(Path::new(&folder), "a build")
            .unwrap()
            .unwrap();
        println!("{HOLDING}");
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read_line(&mut String::new());
    }

    /// A note no studio holds open any more (one a power cut left) holds nothing, and is removed, whatever
    /// folder it names.
    #[test]
    fn a_note_no_studio_holds_is_ignored_and_removed() {
        let (dir, parent, sub, _) = folders();
        let notes = dir.path().join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        let real = std::fs::canonicalize(&parent).unwrap();
        let gone = real.parent().unwrap().join("Gone");
        let left = [(0, &real), (1, &gone)].map(|(i, folder)| {
            let note = notes.join(format!("4000000000-1-{}-{i}", std::process::id()));
            let text = format!("4000000000\n1\na build\n{}", folder.display());
            std::fs::write(&note, text).unwrap();
            note
        });
        assert!(
            FolderLock::take_in(&sub, "a test", Some(&notes))
                .unwrap()
                .is_ok()
        );
        for note in left {
            assert!(!note.exists(), "{} stays", note.display());
        }
        drop(dir);
    }

    /// A folder whose lock file another studio holds (open for writing, shared with none)
    /// is not taken, and the words say so; a studio up to 0.1.0 holds it by its old name. An empty one left there is in
    /// nobody's way and stays.
    #[test]
    fn a_folder_whose_lock_file_another_studio_holds_is_not_taken() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let (_dir, parent, ..) = folders();
        {
            let lock = LOCK;
            let held = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(parent.join(lock))
                .unwrap();
            assert!(FolderLock::take(&parent).unwrap().is_none(), "{lock}");
            let by = FolderLock::take_for(&parent, "a test")
                .unwrap()
                .err()
                .unwrap();
            assert!(by.contains("lock file"), "{by}");
            drop(held);
            assert!(FolderLock::take(&parent).unwrap().is_some(), "{lock}");
            assert_eq!(std::fs::read(parent.join(lock)).unwrap(), b"", "{lock}");
            std::fs::remove_file(parent.join(lock)).unwrap();
        }
    }

    /// A lock file another studio is closing at this moment is held, not an error: Windows refuses it as "Access is
    /// denied" until its last handle is gone. Here another studio takes and gives back the lock all the time.
    #[test]
    fn a_lock_file_another_studio_is_closing_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt as _;
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_dir, parent, ..) = folders();
        let lock = std::fs::canonicalize(&parent).unwrap().join(LOCK);
        let done = AtomicBool::new(false);
        let failed = std::thread::scope(|s| {
            for _ in 0..2 {
                s.spawn(|| {
                    while !done.load(Ordering::Relaxed) {
                        let _ = std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .share_mode(0)
                            .custom_flags(super::DELETE_ON_CLOSE)
                            .open(&lock);
                    }
                });
            }
            let takes = (0..2_000).map(|_| FolderLock::take_for(&parent, "a test").err());
            let failed: Vec<_> = takes.flatten().map(|e| e.to_string()).collect();
            done.store(true, Ordering::Relaxed);
            failed
        });
        assert!(failed.is_empty(), "{} failed: {}", failed.len(), failed[0]);
    }

    /// The same of a note: one given back between two looks at it holds nothing, and is no trouble to tell.
    #[test]
    fn a_note_another_studio_is_closing_is_no_trouble() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (dir, parent, sub, _) = folders();
        let notes = dir.path().join("notes");
        std::fs::create_dir(&notes).unwrap();
        let real = std::fs::canonicalize(&parent).unwrap();
        let text = format!("4000000000\n2\na build\n{}", real.join("Beside").display());
        let done = AtomicBool::new(false);
        let told = std::thread::scope(|s| {
            for i in 0..2 {
                let (notes, text, done) = (&notes, &text, &done);
                s.spawn(move || {
                    for n in (0..).take_while(|_| !done.load(Ordering::Relaxed)) {
                        drop(live(notes, &format!("{i}-2-{n}"), text));
                    }
                });
            }
            let take = |_| FolderLock::take_in(&sub, "a test", Some(&notes)).unwrap();
            let locks = (0..2_000).map(take).map(|lock| lock.unwrap());
            let told: Vec<_> = locks
                .filter_map(|lock| lock.unnoted().map(str::to_owned))
                .collect();
            done.store(true, Ordering::Relaxed);
            told
        });
        assert!(told.is_empty(), "{} told: {}", told.len(), told[0]);
    }

    /// A file of the user's that has the lock's name is not the studio's: it stays as it is, and the folder is refused.
    #[test]
    fn a_file_with_content_under_the_lock_s_name_is_kept_and_the_folder_refused() {
        let (_dir, parent, ..) = folders();
        {
            let lock = LOCK;
            std::fs::write(parent.join(lock), b"mine").unwrap();
            let refused = FolderLock::take(&parent).err().unwrap().to_string();
            assert!(refused.contains(lock), "{refused}");
            assert_eq!(std::fs::read(parent.join(lock)).unwrap(), b"mine");
            std::fs::remove_file(parent.join(lock)).unwrap();
            assert_eq!(std::fs::read_dir(&parent).unwrap().count(), 1, "{lock}");
            assert!(FolderLock::take(&parent).unwrap().is_some(), "{lock}");
        }
    }

    /// A note as a studio writes and holds it, named `name` in `notes`, saying `text`: open until it drops.
    fn live(notes: &Path, name: &str, text: &str) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt as _;
        let mut note = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(1)
            .custom_flags(super::DELETE_ON_CLOSE)
            .open(notes.join(name))
            .unwrap();
        note.write_all(text.as_bytes()).unwrap();
        note
    }

    /// A note's own words never reach the words. A note whose first
    /// line is no process number counts for nothing; one that names what holds it in other than a few plain words is
    /// "a job" there, and still holds its folder.
    #[test]
    fn a_note_s_own_words_never_reach_the_words() {
        let (dir, parent, sub, _) = folders();
        let notes = dir.path().join("notes");
        std::fs::create_dir(&notes).unwrap();
        let real = std::fs::canonicalize(&parent)
            .unwrap()
            .display()
            .to_string();
        let take = || FolderLock::take_in(&sub, "a test", Some(&notes)).unwrap();
        let crafted = live(
            &notes,
            "1-1-0",
            &format!("C:\\dummy\\x\n1\na build\n{real}"),
        );
        assert!(
            take().is_ok(),
            "a note with no process number held the folder"
        );
        drop(crafted);
        let said = format!("4000000000\n2\nD:\\dummy-keys\\a.key was here\n{real}");
        let worded = live(&notes, "2-2-0", &said);
        let by = take().err().unwrap();
        assert_eq!(by, "a job in another studio (process 4000000000)");
        drop(worded);
        let long = live(
            &notes,
            "3-3-0",
            &format!("3\n3\n{}\n{real}", "a ".repeat(60)),
        );
        assert_eq!(take().err().unwrap(), "a job in another studio (process 3)");
        drop(long);
    }

    /// A notes folder that cannot be made, or listed, never goes
    /// unsaid: the folder is still held within this studio, and the lock says, naming the notes folder, that other
    /// studios' holds may not be seen.
    #[test]
    fn a_notes_folder_that_cannot_be_used_is_told() {
        let (dir, parent, ..) = folders();
        let file = dir.path().join("notes-file");
        std::fs::write(&file, b"").unwrap();
        let lock = FolderLock::take_in(&parent, "a test", Some(&file))
            .unwrap()
            .unwrap();
        let told = lock.unnoted().unwrap_or_default().to_owned();
        assert!(
            told.contains("notes-file") && told.contains("could not"),
            "{told}"
        );
        drop(lock);
        let notes = dir.path().join("notes");
        std::fs::create_dir(&notes).unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let icacls = |change: [&str; 2]| {
            let done = Command::new("icacls")
                .arg(&notes)
                .args(change)
                .output()
                .unwrap();
            assert!(done.status.success(), "{done:?}");
        };
        icacls(["/deny", &format!("{user}:(RD)")]);
        let lock = FolderLock::take_in(&parent, "a test", Some(&notes)).unwrap();
        icacls(["/remove:d", &user]);
        let told = lock.unwrap().unnoted().unwrap_or_default().to_owned();
        assert!(
            told.contains(&notes.display().to_string()) && told.contains("read"),
            "{told}"
        );
    }

    /// A waiting take gets a folder a brief hold lets go of, and after its wait names a long one.
    #[test]
    fn a_waiting_take_outlasts_a_brief_hold_and_names_a_long_one() {
        let (_dir, parent, sub, _) = folders();
        std::thread::scope(|s| {
            let brief = FolderLock::take_for(&parent, "a build").unwrap().unwrap();
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                drop(brief);
            });
            assert!(FolderLock::take_waiting(&sub, "a test").unwrap().is_ok());
        });
        let _long = FolderLock::take_for(&parent, "an extraction")
            .unwrap()
            .unwrap();
        let started = Instant::now();
        let by = FolderLock::take_waiting(&sub, "a test")
            .unwrap()
            .err()
            .unwrap();
        assert!(started.elapsed() >= Duration::from_millis(1900));
        assert!(by.contains("an extraction in this studio"), "{by}");
    }
}
