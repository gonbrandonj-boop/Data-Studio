//! Files opened so that others cannot change them meanwhile, on both systems this source builds for.
//!
//! On Windows the system refuses every other program by the handle's share mode, and a [`Temporary`] file goes with its
//! last handle. On Linux nothing refuses another program: each file gets a lock (`flock`) that every studio asks for and
//! other programs do not, so there a hold keeps studios apart and no one else. Both end with the process, crash or not.
//! A file held by another is refused on both with a code of [`IN_USE`](crate::error::IN_USE).

use std::fs::{File, OpenOptions};
use std::io;
use std::ops::{Deref, DerefMut};
use std::path::Path;

/// What a file is opened for, and what others may do with it meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Nobody else has it open.
    Alone,
    /// It is written here; others may read it.
    Writer,
    /// [`Self::Writer`], and others may move or remove it.
    WriterMovable,
    /// It is read here; others may read it, and nobody writes it.
    Reader,
    /// [`Self::Reader`], and others may move or remove it.
    ReaderMovable,
}

/// Opens `path` as `options` say, held as `hold` says. `options` must not truncate: [`open_anew`] does that.
pub fn open(options: &mut OpenOptions, path: &Path, hold: Hold) -> io::Result<File> {
    system::open(options, path, hold)
}

/// Opens `path` to read and write, held as `hold` says, made when missing and emptied when there. A file another holds is
/// refused with its content as it was.
pub fn open_anew(path: &Path, hold: Hold) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    let file = open(&mut options, path, hold)?;
    file.set_len(0)?;
    Ok(file)
}

/// Makes the new file `path` to write, held as `hold` says, that goes away when it drops, or with the process on Windows.
/// On Linux a killed process leaves it: nobody holds it then, which [`remove_unheld`] tells.
pub fn temporary(path: &Path, hold: Hold) -> io::Result<Temporary> {
    system::temporary(path, hold)
}

/// Removes `path` unless someone holds it, which is refused with a code of [`IN_USE`](crate::error::IN_USE).
pub fn remove_unheld(path: &Path) -> io::Result<()> {
    system::remove_unheld(path)
}

/// Refuses a file at `path` that Windows would not let be replaced or removed: a read-only one, or one another holds. Linux
/// asks only the folder for that, so whoever is about to do it asks this first. Always passes on Windows, which refuses by itself.
pub fn replaceable(path: &Path) -> io::Result<()> {
    system::replaceable(path)
}

/// Renames `from` over `to`, unless `to` is not [`replaceable`].
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
    replaceable(to)?;
    std::fs::rename(from, to)
}

/// A file of [`temporary`].
#[derive(Debug)]
pub struct Temporary(system::Temporary);

impl Deref for Temporary {
    type Target = File;
    fn deref(&self) -> &File {
        self.0.file()
    }
}

impl DerefMut for Temporary {
    fn deref_mut(&mut self) -> &mut File {
        self.0.file_mut()
    }
}

#[cfg(windows)]
mod system {
    use std::os::windows::fs::OpenOptionsExt as _;

    use super::{File, Hold, OpenOptions, Path, io};

    const READ: u32 = 1;
    const DELETE: u32 = 4;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;

    fn share(hold: Hold) -> u32 {
        match hold {
            Hold::Alone => 0,
            Hold::Writer | Hold::Reader => READ,
            Hold::WriterMovable | Hold::ReaderMovable => READ | DELETE,
        }
    }

    pub fn open(options: &mut OpenOptions, path: &Path, hold: Hold) -> io::Result<File> {
        options.share_mode(share(hold)).open(path)
    }

    #[derive(Debug)]
    pub struct Temporary(File);

    impl Temporary {
        pub fn file(&self) -> &File {
            &self.0
        }
        pub fn file_mut(&mut self) -> &mut File {
            &mut self.0
        }
    }

    pub fn temporary(path: &Path, hold: Hold) -> io::Result<super::Temporary> {
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create_new(true)
            .custom_flags(DELETE_ON_CLOSE);
        open(&mut options, path, hold).map(|file| super::Temporary(Temporary(file)))
    }

    pub fn remove_unheld(path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    pub fn replaceable(_path: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(unix)]
mod system {
    use std::fs::TryLockError;
    use std::os::unix::fs::MetadataExt as _;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{File, Hold, OpenOptions, Path, io};
    use crate::error::IN_USE;

    fn in_use() -> io::Error {
        io::Error::from_raw_os_error(IN_USE[0])
    }

    /// Whether `path` still names `file`: its holder may have removed it between the opening and the lock, and a lock on
    /// a file with no name keeps nobody out.
    fn names(path: &Path, file: &File) -> io::Result<bool> {
        let held = file.metadata()?;
        match std::fs::metadata(path) {
            Ok(there) => Ok((there.dev(), there.ino()) == (held.dev(), held.ino())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn lock(file: &File, hold: Hold) -> io::Result<()> {
        let locked = match hold {
            Hold::Alone | Hold::Writer | Hold::WriterMovable => file.try_lock(),
            Hold::Reader | Hold::ReaderMovable => file.try_lock_shared(),
        };
        match locked {
            Ok(()) => Ok(()),
            Err(TryLockError::WouldBlock) => Err(in_use()),
            // A drive that knows no locks (some network drives) still opens its files, as another program would.
            Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => Ok(()),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    pub fn open(options: &mut OpenOptions, path: &Path, hold: Hold) -> io::Result<File> {
        let file = options.open(path)?;
        // A folder is opened to be looked at; `flock` takes one as it takes a file.
        lock(&file, hold)?;
        if names(path, &file)? {
            Ok(file)
        } else {
            Err(in_use())
        }
    }

    #[derive(Debug)]
    pub struct Temporary {
        file: File,
        path: PathBuf,
    }

    impl Temporary {
        pub fn file(&self) -> &File {
            &self.file
        }
        pub fn file_mut(&mut self) -> &mut File {
            &mut self.file
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            // Removed while it is still locked, and only when the name is this file's.
            if names(&self.path, &self.file).unwrap_or(false) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    /// The file is locked before it has its name, so nobody ever finds it there unheld and takes it for a stale one.
    pub fn temporary(path: &Path, hold: Hold) -> io::Result<super::Temporary> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        let made = |file| {
            super::Temporary(Temporary {
                file,
                path: path.to_path_buf(),
            })
        };
        let mut unnamed = path.as_os_str().to_owned();
        unnamed.push(format!(
            "-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let unnamed = PathBuf::from(unnamed);
        let file = options.open(&unnamed)?;
        let linked = lock(&file, hold).and_then(|()| std::fs::hard_link(&unnamed, path));
        let _ = std::fs::remove_file(&unnamed);
        match linked {
            Ok(()) => Ok(made(file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
            // A drive without hard links (FAT): made under its name, then locked. A studio that looks in between holds
            // it for a moment, and this one is refused as if the file were in use.
            Err(_) => open(&mut options, path, hold).map(made),
        }
    }

    pub fn remove_unheld(path: &Path) -> io::Result<()> {
        let _held = open(OpenOptions::new().read(true), path, Hold::Alone)?;
        std::fs::remove_file(path)
    }

    pub fn replaceable(path: &Path) -> io::Result<()> {
        match path.symlink_metadata() {
            Ok(there) if there.is_file() && there.permissions().readonly() => {
                Err(io::ErrorKind::PermissionDenied.into())
            }
            Ok(there) if there.is_file() => {
                open(OpenOptions::new().read(true), path, Hold::Alone).map(drop)
            }
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::error::in_use;

    fn read() -> OpenOptions {
        let mut options = OpenOptions::new();
        options.read(true);
        options
    }

    #[test]
    fn a_held_file_is_refused_as_in_use_and_opens_once_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"kept").unwrap();
        for held in [Hold::Alone, Hold::Writer, Hold::WriterMovable] {
            let first = open(read().write(true), &path, held).unwrap();
            for second in [Hold::Alone, Hold::Reader] {
                let refused = open(&mut read(), &path, second).unwrap_err();
                assert!(in_use(&refused), "{held:?} then {second:?}: {refused}");
            }
            drop(first);
            open(&mut read(), &path, Hold::Alone).unwrap();
        }
    }

    #[test]
    fn readers_share_a_file_and_keep_a_writer_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"kept").unwrap();
        let _one = open(&mut read(), &path, Hold::Reader).unwrap();
        let _two = open(&mut read(), &path, Hold::Reader).unwrap();
        assert!(in_use(
            &open(read().write(true), &path, Hold::Alone).unwrap_err()
        ));
    }

    #[test]
    fn a_held_file_is_not_emptied_by_opening_it_anew() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"kept").unwrap();
        let held = open(read().write(true), &path, Hold::Writer).unwrap();
        assert!(in_use(&open_anew(&path, Hold::Writer).unwrap_err()));
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        drop(held);
        drop(open_anew(&path, Hold::Writer).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), b"");
    }

    #[test]
    fn a_temporary_file_is_held_while_it_lives_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note");
        let note = temporary(&path, Hold::Writer).unwrap();
        assert_eq!(
            temporary(&path, Hold::Writer).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert!(in_use(&remove_unheld(&path).unwrap_err()));
        assert!(path.exists());
        drop(note);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        std::fs::write(&path, b"stale").unwrap();
        remove_unheld(&path).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn a_held_or_read_only_file_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        replaceable(&path).unwrap();
        std::fs::write(&path, b"kept").unwrap();
        replaceable(&path).unwrap();
        if cfg!(windows) {
            return;
        }
        let held = open(&mut read(), &path, Hold::Reader).unwrap();
        assert!(in_use(&replaceable(&path).unwrap_err()));
        drop(held);
        let mut rights = std::fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&path, rights).unwrap();
        assert_eq!(
            replaceable(&path).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn of_many_that_take_a_temporary_file_at_once_one_has_it_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let holders = std::sync::atomic::AtomicU32::new(0);
        let taken = std::sync::atomic::AtomicU32::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..500 {
                        let _ = remove_unheld(&path);
                        if let Ok(lock) = temporary(&path, Hold::Alone) {
                            use std::sync::atomic::Ordering::SeqCst;
                            assert_eq!(holders.fetch_add(1, SeqCst), 0);
                            taken.fetch_add(1, SeqCst);
                            holders.fetch_sub(1, SeqCst);
                            drop(lock);
                        }
                    }
                });
            }
        });
        assert!(taken.into_inner() > 0);
    }
}
