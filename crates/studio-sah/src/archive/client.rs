//! A client's `data.sah` and `data.saf`, opened together and held against other programs' changes: the first names the
//! files, the second holds their bytes.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use studio_base::error::in_use;
use studio_base::share::{self, Hold as Share};

use crate::crypto::sha256;
use crate::error::{FormatError, Result};
use crate::file_name::{fold, folder_of, id_of};
use crate::sah::saf_store::RawSaf;
use crate::sah::{MAX_INDEX_BYTES, Saf, Sah};

use super::pack::{ClientArchive, Entry};

/// The id of a shadowed entry ([`ClientArchive::is_shadowed`]): no name has it, as no name has a gone file's.
pub(super) const SHADOWED: u64 = 0;

impl ClientArchive {
    /// [`Self::from_sah_checked`], an encrypted index opened with the first of `keys` that opens it
    /// ([`Sah::parse_with_keys`]). Without one, an encrypted index is refused with [`FormatError::Key`].
    pub fn from_sah_with_keys(
        sah: &Path,
        is_at: fn(&std::fs::File, &Path) -> std::io::Result<bool>,
        keys: &[crate::sah::SahKey],
    ) -> Result<Self> {
        let saf_path = studio_base::disk::with_extension(sah, "saf");
        let missing = |e: std::io::Error| match e.kind() {
            ErrorKind::NotFound => {
                let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
                FormatError::invalid(format!(
                    "There is no {} beside {}",
                    name(&saf_path).unwrap_or_default(),
                    name(sah).unwrap_or_default()
                ))
            }
            _ => refused(&saf_path, e),
        };
        // Both files are opened in their folder as Windows resolves it once, so a link pointed elsewhere between
        // the opens cannot pair one client's index with another's data.saf.
        let (folder, sah_name, exact) = resolved(sah).map_err(missing)?;
        let saf_name = Path::new(&sah_name).with_extension("saf");
        // Both held first, so no other program changes them from before they are read until the client closes; the
        // data.saf held is the one read.
        #[cfg(test)]
        tests::step("resolved");
        // One script host child for the open: its index and its data.saf's recipes.
        let _host = studio_script::host_scope();
        // With no data.saf, its numbered parts (data.saf.001 on) are read as one.
        let saf_at = studio_base::disk::below(&folder, &saf_name);
        // A save that wrote data.saf anew and stopped part-way through putting it and data.sah in place: finished
        // before either is read, so the two are always of one save.
        crate::sah::saf_store::finish_reseal(&saf_at).map_err(|e| refused(&saf_path, e))?;
        let raw = match hold(&saf_at) {
            Ok(file) => RawSaf::one(file, &saf_path).map_err(|e| refused(&saf_path, e))?,
            Err(e) if e.kind() == ErrorKind::NotFound => match RawSaf::split(&saf_at, hold) {
                Ok(Some(raw)) => raw,
                Ok(None) => return Err(missing(e)),
                Err(e) => return Err(refused(&saf_path, e)),
            },
            Err(e) => return Err(missing(e)),
        };
        #[cfg(test)]
        tests::step("between");
        let held_index = hold(&folder.join(&sah_name)).map_err(|e| refused(sah, e))?;
        #[cfg(test)]
        tests::step("opened");
        // shortcut: of split parts only the first is checked to be the one its name gives; upgrade if parts are
        // seen swapped under an open client.
        let (first, first_path) = raw.first();
        let first_name = first_path.file_name().unwrap_or(saf_name.as_os_str());
        let held = [(first, first_name), (&held_index, &sah_name)];
        still_there(sah, &folder, exact, held, is_at)?;
        let mut saf = Saf::from_raw(raw, &saf_path);
        let bytes = read_index(&held_index, sah)?;
        let mut index = Sah::parse_for_saf(&bytes, keys, saf.len(), &Default::default())?;
        // A recipe for the data.saf or its entries: its entries are read through it.
        saf.attach_with_index(&index, &bytes, keys)?;
        index.check_within(saf.len())?;
        index.confirm_places(&bytes, saf.crypt(), saf.raw());
        let files = index.files();
        // The game keeps the later of two files with one path: an earlier one is listed
        // but answers no name. shortcut: two more rules of the game are not followed: a repeated folder drops the
        // earlier folder's files (in no sample), and two names of one folder with the same 32-bit NameHash
        // both get the later file (EP6's `fire_r2.dds`, then `FireA02.dds`; EP8's the other way round): here each
        // answers its own name, and the client tree marks the earlier one; upgrade when a lookup must give
        // what the game reads there.
        let last: HashMap<Vec<u8>, usize> = files
            .iter()
            .enumerate()
            .map(|(i, (name, _))| (fold(name), i))
            .collect();
        let entries = files
            .into_iter()
            .enumerate()
            .map(|(i, (name, file))| Entry {
                id: if last[&fold(&name)] == i {
                    id_of(&name)
                } else {
                    SHADOWED
                },
                size: u64::from(file.size),
                folder: folder_of(&name).to_vec(),
                name,
                offset: file.offset,
            })
            .collect();
        Ok(Self {
            path: sah.to_path_buf(),
            client: OpenedClient {
                source: Source::Archive {
                    saf,
                    _held_index: held_index,
                },
                index,
                index_sha256: sha256(&bytes),
            },
            entries,
            folders: Default::default(),
        })
    }

    /// Whether entry `i` is an earlier copy of a path the client holds again: not read by the game, which reads the
    /// later one. It is reached only as its own entry, never by its name.
    pub fn is_shadowed(&self, i: usize) -> bool {
        self.entries.get(i).is_some_and(|e| e.id == SHADOWED)
    }

    /// The client itself, with its index as read when it opened.
    pub fn client(&self) -> &OpenedClient {
        &self.client
    }
}

/// An opened client: its `data.saf`, and its `data.sah` as read when it opened, with the SHA-256 of the bytes read. The
/// views show that one reading: the index is pinned, and a save must find it unchanged. While it is open no other
/// program can change `data.saf` or `data.sah` ([`hold`]), so every read gives the bytes the pinned index names, and the
/// index on the disk stays the one shown. A save must drop both holds first.
pub struct OpenedClient {
    pub(super) source: Source,
    pub(super) index: Sah,
    pub(super) index_sha256: [u8; 32],
}

/// Where an opened client's bytes are (one view, two sources).
pub(super) enum Source {
    Archive {
        /// `data.saf`, held against other programs' changes until the client closes, and read through that one handle.
        saf: Saf,
        /// `data.sah`, held as `data.saf` is.
        _held_index: std::fs::File,
    },
    /// A folder of extracted files ([`super::extracted`]): each file's size and time as listed, by entry, and their sum;
    /// how many files its listing left out, and the first of their names.
    Folder {
        listed: Vec<(u64, Option<std::time::SystemTime>)>,
        bytes: u64,
        left_out: (usize, Vec<String>),
    },
    /// A `data.spk`, read only ([`super::spk`]), and the plain bytes of its files.
    Spk { spk: super::spk::Spk, plain: u64 },
}

impl OpenedClient {
    /// `data.sah` as it was read when the client opened.
    pub fn index(&self) -> &Sah {
        &self.index
    }

    /// The SHA-256 of the `data.sah` bytes read when the client opened.
    pub fn index_sha256(&self) -> &[u8; 32] {
        &self.index_sha256
    }

    /// The bytes `data.saf` held when the client opened; of an extracted folder, the bytes of its files.
    pub fn saf_len(&self) -> u64 {
        match &self.source {
            Source::Archive { saf, .. } => saf.len(),
            Source::Folder { bytes, .. } => *bytes,
            Source::Spk { plain, .. } => *plain,
        }
    }

    /// Why the plain size of the entry stored at `offset` (`size` its index size) is not confirmed, a label to show
    /// beside it ([`crate::sah::encryption::PLAIN_SIZE_UNCONFIRMED`]); `None` when it is, or for a folder.
    pub fn unconfirmed(&self, offset: u64, size: u32) -> Option<String> {
        match &self.source {
            Source::Archive { saf, .. } => saf.unconfirmed(offset, size).ok().flatten(),
            Source::Folder { .. } | Source::Spk { .. } => None,
        }
    }

    /// Whether this is a `data.spk`: read only, so nothing is ever staged or saved into it.
    pub fn is_spk(&self) -> bool {
        matches!(self.source, Source::Spk { .. })
    }

    /// Whether this is a folder of extracted files shown as its client: no `data.sah` or `data.saf`,
    /// each file read from the disk, and its offsets only stand for its paths ([`super::extracted`]).
    pub fn is_folder(&self) -> bool {
        matches!(self.source, Source::Folder { .. })
    }

    /// The files an extracted folder's listing left out (a name the game cannot ask for, a link, a key), and the first
    /// of their names; none for an archive.
    pub fn left_out(&self) -> (usize, &[String]) {
        match &self.source {
            Source::Folder { left_out, .. } => (left_out.0, &left_out.1),
            Source::Archive { .. } | Source::Spk { .. } => (0, &[]),
        }
    }

    /// The size and time entry `entry` of an extracted folder was listed with; `None` for an archive.
    pub fn listed(&self, entry: usize) -> Option<(u64, Option<std::time::SystemTime>)> {
        match &self.source {
            Source::Folder { listed, .. } => listed.get(entry).copied(),
            Source::Archive { .. } | Source::Spk { .. } => None,
        }
    }
}

/// A file of the client opened for reading and shared for reading only, so that while the handle lives no other program
/// can write it (a tool writing `data.saf` in place would show other bytes at the pinned offsets), delete it
/// or rename over it (the v2.2 tool rewrites `data.sah` even when its `data.saf` write was refused; Explorer would
/// split the pair). Readers that share reading, as the game client and v2.2's extract do, still read.
/// The studio never browses with write access: that would lock those readers out. Refused as [`in_use`]
/// while another program writes the file or reads it exclusively. The system closes it when the studio ends, crash or not.
///
/// On Linux only another studio is kept out ([`share`](studio_base::share)).
pub(super) fn hold(path: &Path) -> std::io::Result<std::fs::File> {
    share::open(OpenOptions::new().read(true), path, Share::Reader)
}

/// `path`'s folder as Windows finally opens it (through a junction, a subst drive or an 8.3 name), its file name, and
/// whether Windows gave that final path: a drive that gives none (some RAM, virtual and cloud drives) is opened by the
/// folder as given.
fn resolved(path: &Path) -> std::io::Result<(PathBuf, OsString, bool)> {
    let path = std::path::absolute(path)?;
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            "not the path of a file",
        ));
    };
    Ok(match canonical(folder) {
        Ok(real) => (real, name.to_owned(), true),
        Err(_) => (folder.to_path_buf(), name.to_owned(), false),
    })
}

/// Refused unless each file `held` is, by `is_at`, the one its name in `folder` gives now, and `folder` (when `exact`,
/// its final path) still resolves to itself. A drive with no final path passes a file id it cannot give.
fn still_there(
    sah: &Path,
    folder: &Path,
    exact: bool,
    held: [(&std::fs::File, &std::ffi::OsStr); 2],
    is_at: fn(&std::fs::File, &Path) -> std::io::Result<bool>,
) -> Result<()> {
    let moved = || {
        FormatError::invalid(format!(
            "{} was not opened: its folder leads to another folder now. Open it again.",
            sah.display()
        ))
    };
    if exact && canonical(folder).ok().as_deref() != Some(folder) {
        return Err(moved());
    }
    for (file, name) in held {
        match is_at(file, &folder.join(name)) {
            Ok(true) => {}
            Err(_) if !exact => {}
            Ok(false) | Err(_) => return Err(moved()),
        }
    }
    Ok(())
}

/// `folder` as Windows finally opens it ([`std::fs::canonicalize`]).
fn canonical(folder: &Path) -> std::io::Result<PathBuf> {
    #[cfg(test)]
    if tests::CANONICAL_FAILS.get() {
        return Err(std::io::Error::other("this drive gives no final path"));
    }
    std::fs::canonicalize(folder)
}

/// Why `path` could not be held (the words fit a writer and an exclusive reader alike).
fn refused(path: &Path, e: std::io::Error) -> FormatError {
    if !in_use(&e) {
        return FormatError::io(path, e);
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    FormatError::invalid(format!(
        "{name} is in use by another program that is writing it or does not let others read it: close it there, \
         then open the client again"
    ))
}

/// The bytes of `data.sah`, read through `held`; one above [`MAX_INDEX_BYTES`] is refused before it is read, as
/// [`Sah::read`] refuses it.
fn read_index(held: &std::fs::File, sah: &Path) -> Result<Vec<u8>> {
    use std::io::Read as _;
    let len = held.metadata().map_err(|e| FormatError::io(sah, e))?.len();
    if len > MAX_INDEX_BYTES {
        return Err(FormatError::invalid(format!(
            "{} is {len} bytes: an index above 32 MiB is not read",
            sah.display()
        )));
    }
    let mut bytes = Vec::new();
    let mut reader = held;
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| FormatError::io(sah, e))?;
    Ok(bytes)
}

/// The first `max` bytes of an old client's entry.
pub(super) fn read(client: &OpenedClient, entry: &Entry, max: u64) -> Result<Vec<u8>> {
    let saf = match &client.source {
        Source::Archive { saf, .. } => saf,
        Source::Spk { spk, .. } => return super::spk::read(spk, entry, max),
        Source::Folder { .. } => {
            return Err(FormatError::invalid(
                "an extracted folder's file is read from the disk",
            ));
        }
    };
    let size = u32::try_from(entry.size.min(max))
        .map_err(|_| FormatError::invalid("data.saf entry above 4 GiB"))?;
    saf.read(entry.offset, size)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::sah::{Folder, SahFile};

    /// What a test does at a step it is told of.
    type AtStep = Box<dyn FnMut(&str)>;

    std::thread_local! {
        /// What a test does at a step of an open: its folder `resolved`, `between` the opens of the client's files, both
        /// `opened`; there it points a link elsewhere.
        static AT_STEP: std::cell::RefCell<Option<AtStep>> =
            const { std::cell::RefCell::new(None) };
        /// Windows cannot give the client's folder's final path, as on some RAM, virtual and cloud drives.
        pub(super) static CANONICAL_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Runs the test's [`AT_STEP`] for `step`.
    pub(super) fn step(step: &str) {
        AT_STEP.with_borrow_mut(|at| {
            if let Some(run) = at {
                run(step);
            }
        });
    }

    /// `from_sah` with `at` run at each of its steps.
    fn opened_with(sah: &Path, at: impl FnMut(&str) + 'static) -> Result<ClientArchive> {
        AT_STEP.set(Some(Box::new(at)));
        let opened = ClientArchive::from_sah_with_keys(sah, same_bytes, &[]);
        AT_STEP.set(None);
        opened
    }

    /// Stands for the studio's file id check in this crate's tests: whether `file` holds the bytes of the file at
    /// `path` (each test client here has bytes of its own).
    fn same_bytes(file: &std::fs::File, path: &Path) -> std::io::Result<bool> {
        use std::io::{Read as _, Seek as _};
        let mut held = file.try_clone()?;
        held.rewind()?;
        let mut bytes = Vec::new();
        held.read_to_end(&mut bytes)?;
        held.rewind()?;
        Ok(bytes == std::fs::read(path)?)
    }

    /// A client of [`pair`]'s index in the new folder `dir`, its data.saf holding `saf`.
    fn client_in(dir: &Path, index: &Sah, saf: &[u8]) {
        std::fs::create_dir(dir).unwrap();
        std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
        std::fs::write(dir.join("data.saf"), saf).unwrap();
    }

    /// A junction swapped in for the client's folder after it was resolved, re-pointed between the opens
    /// and taken out again once both are open, would leave one client's data.saf held with another's data.sah. Refused,
    /// as the files held are not those the folder names; nothing stays held.
    #[test]
    fn two_clients_files_held_through_a_swapped_link_are_refused() {
        let (_, _, index) = pair();
        let root = tempfile::tempdir().unwrap();
        let (client, away) = (root.path().join("C"), root.path().join("Away"));
        let (one, two) = (root.path().join("One"), root.path().join("Two"));
        client_in(&client, &index, b"helloDDSz");
        client_in(&one, &index, b"HELLOddsZ");
        let mut other = index.clone();
        other.root.files[0].name = b"z.txt\0".to_vec();
        client_in(&two, &other, b"12345678z");
        let (c, a, o1, o2) = (client.clone(), away.clone(), one.clone(), two.clone());
        let refused = opened_with(&client.join("data.sah"), move |at| match at {
            "resolved" => {
                std::fs::rename(&c, &a).unwrap();
                junction(&c, &o1);
            }
            "between" => {
                remove_junction(&c);
                junction(&c, &o2);
            }
            _ => {
                remove_junction(&c);
                std::fs::rename(&a, &c).unwrap();
            }
        });
        let words = refused.map(|_| ()).unwrap_err().to_string();
        assert!(words.contains("leads to another folder now"), "{words}");
        for dir in [&one, &two] {
            std::fs::rename(dir, dir.with_extension("moved")).unwrap();
        }
        assert_eq!(
            ClientArchive::from_sah_with_keys(&client.join("data.sah"), |_, _| Ok(true), &[])
                .unwrap()
                .client()
                .index(),
            &index
        );
    }

    /// A client on a drive whose final path Windows cannot give opens again, by its
    /// folder as given; its files are still held against other programs' writes.
    #[cfg(windows)]
    #[test]
    fn a_client_whose_folder_windows_cannot_resolve_opens_as_given() {
        let (dir, _, index) = pair();
        CANONICAL_FAILS.set(true);
        let opened =
            ClientArchive::from_sah_with_keys(&dir.path().join("data.sah"), |_, _| Ok(true), &[]);
        CANONICAL_FAILS.set(false);
        let pack = opened.unwrap();
        assert_eq!(pack.client().index(), &index);
        assert_eq!(pack.read_entry(0).unwrap(), b"hello");
        let writer = std::fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("data.saf"));
        assert_eq!(writer.map_err(|e| e.raw_os_error()).err(), Some(Some(32)));
    }

    /// Makes `link` a junction to `target`.
    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, target])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }

    #[cfg(not(windows))]
    fn junction(link: &Path, target: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    /// Removes the link [`junction`] made, and nothing it leads to.
    fn remove_junction(link: &Path) {
        if cfg!(windows) {
            std::fs::remove_dir(link).unwrap();
        } else {
            std::fs::remove_file(link).unwrap();
        }
    }

    /// A client opened through a junction that is pointed at another client between
    /// the opens of its files is still one client: its index and its `data.saf` are both of the first, and every read
    /// gives the first's bytes.
    #[test]
    fn a_link_pointed_elsewhere_between_the_opens_gives_one_client() {
        let (dir, _, index) = pair();
        let other = tempfile::tempdir().unwrap();
        let mut renamed = index.clone();
        renamed.root.files[0].name = b"z.txt\0".to_vec();
        std::fs::write(other.path().join("data.sah"), renamed.to_bytes().unwrap()).unwrap();
        std::fs::write(other.path().join("data.saf"), b"HELLOddsZ").unwrap();
        let links = tempfile::tempdir().unwrap();
        let link = links.path().join("J");
        junction(&link, dir.path());
        let (moved, to) = (link.clone(), other.path().to_path_buf());
        let opened = opened_with(&link.join("data.sah"), move |at| {
            if at == "between" {
                remove_junction(&moved);
                junction(&moved, &to);
            }
        });
        let pack = opened.unwrap();
        assert_eq!(pack.client().index(), &index);
        assert_eq!(pack.read_entry(0).unwrap(), b"hello");
        assert_eq!(pack.read_entry(1).unwrap(), b"DDS");
        drop(pack);
        remove_junction(&link);
    }

    /// A client of two files, `a.txt` and `b.dds`, in a new temporary folder: the folder, the index's bytes and the index.
    fn pair() -> (tempfile::TempDir, Vec<u8>, Sah) {
        let file = |name: &[u8], offset, size| SahFile {
            name: [name, b"\0"].concat(),
            offset,
            size,
            kept: 0,
        };
        let index = Sah {
            version: 1,
            reserved: [0; 40],
            root: Folder {
                name: b"data\0".to_vec(),
                files: vec![file(b"a.txt", 0, 5), file(b"b.dds", 5, 3)],
                folders: Vec::new(),
            },
            tail: vec![0; 8],
            keyed: None,
            protection: None,
        };
        let bytes = index.to_bytes().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("data.sah"), &bytes).unwrap();
        std::fs::write(dir.path().join("data.saf"), b"helloDDSz").unwrap();
        (dir, bytes, index)
    }

    /// The client keeps its index as it read it when it opened, and the SHA-256 of the bytes read: the views are
    /// pinned to that reading, whatever happens to the file afterwards.
    #[test]
    fn the_client_keeps_its_index_as_read_and_that_reading_s_sha256() {
        let (dir, bytes, index) = pair();
        let sah = dir.path().join("data.sah");

        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
        let client = pack.client();
        assert_eq!(client.index(), &index);
        assert_eq!(client.index_sha256(), &crate::crypto::sha256(&bytes));
        assert_eq!(client.saf_len(), 9);
        assert_eq!(pack.read_entry(1).unwrap(), b"DDS");
        drop(pack);
        // Closed, the client lets its index change; the next open reads the new one.
        std::fs::write(&sah, b"SAH and something else").unwrap();
        assert!(ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).is_err());
    }

    /// While the client is open no other program can write `data.saf` (so no read shows other bytes than the
    /// pinned index names), reading it stays possible, and a client whose `data.saf` another program holds for writing
    /// does not open. Closing the client lets writers in again.
    #[cfg(windows)]
    #[test]
    fn no_other_program_writes_data_saf_while_the_client_is_open() {
        use std::fs::OpenOptions;
        let (dir, _, _) = pair();
        let (sah, saf) = (dir.path().join("data.sah"), dir.path().join("data.saf"));
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
        let writer = OpenOptions::new().write(true).open(&saf);
        assert_eq!(
            writer.map_err(|e| e.raw_os_error()).err(),
            Some(Some(32)),
            "a writer got in"
        );
        assert_eq!(std::fs::read(&saf).unwrap(), b"helloDDSz");
        // Neither deleted (Explorer) nor renamed over (a tool's new copy) while the client is open.
        let other_saf = dir.path().join("other.saf");
        std::fs::write(&other_saf, b"ZZZZZ").unwrap();
        assert!(std::fs::remove_file(&saf).is_err(), "data.saf was deleted");
        assert!(
            std::fs::rename(&other_saf, &saf).is_err(),
            "data.saf was renamed over"
        );
        assert_eq!(pack.read_entry(0).unwrap(), b"hello");
        drop(pack);

        let writer = OpenOptions::new().write(true).open(&saf).unwrap();
        let refused = match ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]) {
            Ok(_) => panic!("opened while another program writes data.saf"),
            Err(e) => e.to_string(),
        };
        assert!(
            refused.contains("data.saf is in use by another program that is writing it or does not let others read it"),
            "{refused}"
        );
        drop(writer);
        ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    }

    /// `access` and `share` as `CreateFileW` takes them: a handle other programs open.
    #[cfg(windows)]
    fn other(path: &std::path::Path, write: bool, share: u32) -> std::io::Result<std::fs::File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .read(!write)
            .write(write)
            .share_mode(share)
            .open(path)
    }

    /// While the client is open no other program can write, delete or rename over `data.sah` (the v2.2
    /// tool rewrites it even when its `data.saf` write was refused), while readers that share reading, as the game
    /// client and .NET's `File.OpenRead` do, still read it. A client whose `data.sah` another program writes, or reads
    /// exclusively, does not open, in words. Closing the client lets them in again.
    #[cfg(windows)]
    #[test]
    fn no_other_program_changes_data_sah_while_the_client_is_open() {
        const READ: u32 = 1;
        const ALL: u32 = 7;
        let (dir, bytes, _) = pair();
        let sah = dir.path().join("data.sah");
        let other_index = dir.path().join("other.sah");
        std::fs::write(&other_index, b"SAH other").unwrap();
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
        let code = |r: std::io::Result<std::fs::File>| r.map_err(|e| e.raw_os_error()).err();
        assert_eq!(
            code(other(&sah, true, ALL)),
            Some(Some(32)),
            "a writer got in"
        );
        assert!(std::fs::remove_file(&sah).is_err(), "data.sah was deleted");
        assert!(
            std::fs::rename(&other_index, &sah).is_err(),
            "data.sah was renamed over"
        );
        other(&sah, false, READ).unwrap();
        std::fs::File::open(&sah).unwrap();
        assert_eq!(std::fs::read(&sah).unwrap(), bytes);
        assert_eq!(pack.read_entry(0).unwrap(), b"hello");
        drop(pack);
        other(&sah, true, ALL).unwrap();

        for (write, share) in [(true, ALL), (false, 0)] {
            let held = other(&sah, write, share).unwrap();
            let refused = match ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]) {
                Ok(_) => panic!("opened while another program holds data.sah"),
                Err(e) => e.to_string(),
            };
            assert!(
                refused.contains("data.sah is in use by another program that is writing it or does not let others read it"),
                "{refused}"
            );
            drop(held);
        }
        ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    }
}
