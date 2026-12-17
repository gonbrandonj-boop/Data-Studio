//! Where a `data.saf`'s bytes lie: one file, or numbered parts (`data.saf.001`, `data.saf.002`, …; a first `.000` is
//! taken too) read as one when there is no `data.saf`. Reads and writes are positional, so one open store serves
//! several readers; a write past the end goes to the last part only, so a save touches no other.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub use super::saf_journal::finish_reseal;

/// The most parts a split `data.saf` is read in.
pub const MAX_PARTS: usize = 999;

/// A `data.saf`'s bytes, at 64-bit positions.
pub trait Store: Send + Sync {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Fills `buf` from `pos`, or fails (past the end: `UnexpectedEof`).
    fn read_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<()>;
    /// Writes `data` at `pos`, no further than the end (it then grows).
    fn write_at(&self, pos: u64, data: &[u8]) -> io::Result<()>;
}

/// How a store reads a file (a test gives one that fails).
pub type ReadAt = fn(&File, u64, &mut [u8]) -> io::Result<()>;

struct Part {
    file: File,
    path: PathBuf,
    /// Where the part starts in the whole.
    start: u64,
    len: AtomicU64,
}

/// A `data.saf` on the disk: one file or its parts, held as opened.
pub struct RawSaf {
    parts: Vec<Part>,
    read: ReadAt,
    /// Written anew from its start ([`RawSaf::fill`]): each part up to its place's end, then the next.
    filling: bool,
}

impl std::fmt::Debug for RawSaf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "RawSaf({} parts, {} bytes)",
            self.parts.len(),
            self.len()
        )
    }
}

impl RawSaf {
    /// One file, `path` its name.
    pub fn one(file: File, path: &Path) -> io::Result<Self> {
        Self::of(vec![(file, path.to_path_buf())])
    }

    /// The files in order as one.
    pub fn of(files: Vec<(File, PathBuf)>) -> io::Result<Self> {
        let mut start = 0u64;
        let mut parts = Vec::with_capacity(files.len());
        for (file, path) in files {
            let len = file.metadata()?.len();
            parts.push(Part {
                file,
                path,
                start,
                len: AtomicU64::new(len),
            });
            start = start
                .checked_add(len)
                .ok_or_else(|| io::Error::other("the parts are longer than 2^64 bytes"))?;
        }
        if parts.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no data.saf part"));
        }
        Ok(Self {
            parts,
            read: crate::fileio::read_exact_at,
            filling: false,
        })
    }

    /// New, empty parts written from the start in order (a split data.saf written anew): each but the last holds
    /// `caps[i]` bytes (the old part's length), the last the rest.
    pub fn fill(files: Vec<(File, PathBuf)>, caps: &[u64]) -> io::Result<Self> {
        if files.is_empty() || caps.len() + 1 != files.len() {
            return Err(io::Error::other(
                "a part's length for each part but the last",
            ));
        }
        let mut start = 0u64;
        let mut parts = Vec::with_capacity(files.len());
        for (i, (file, path)) in files.into_iter().enumerate() {
            file.set_len(0)?;
            parts.push(Part {
                file,
                path,
                start,
                len: AtomicU64::new(0),
            });
            if let Some(cap) = caps.get(i) {
                start = start
                    .checked_add(*cap)
                    .ok_or_else(|| io::Error::other("the parts are longer than 2^64 bytes"))?;
            }
        }
        Ok(Self {
            parts,
            read: crate::fileio::read_exact_at,
            filling: true,
        })
    }

    /// Each part's length now.
    pub fn part_lens(&self) -> Vec<u64> {
        self.parts
            .iter()
            .map(|p| p.len.load(Ordering::Acquire))
            .collect()
    }

    /// This store, reading through `read`.
    pub fn reading_with(self, read: ReadAt) -> Self {
        Self { read, ..self }
    }

    /// The parts of `saf` (`data.saf`) when it is split: `data.saf.001` on (or `.000` on), as many as follow each
    /// other, each opened by `open`; none when there is no first part.
    /// Refused when a number is missing between parts, or a part is a link.
    pub fn split(saf: &Path, open: impl Fn(&Path) -> io::Result<File>) -> io::Result<Option<Self>> {
        // Parts a stopped save was putting in place: put in place first, whoever opens them.
        finish_reseal(saf)?;
        let paths = part_paths(saf)?;
        if paths.is_empty() {
            return Ok(None);
        }
        let files = paths
            .into_iter()
            .map(|p| {
                not_a_link(&p)?;
                open(&p).map(|f| (f, p))
            })
            .collect::<io::Result<Vec<_>>>()?;
        Self::of(files).map(Some)
    }

    /// The parts' paths, in order.
    pub fn paths(&self) -> Vec<&Path> {
        self.parts.iter().map(|p| p.path.as_path()).collect()
    }

    /// Whether it is split in parts.
    pub fn is_split(&self) -> bool {
        self.parts.len() > 1 || self.parts[0].path.extension().is_some_and(|e| e != "saf")
    }

    /// The first part (the file itself when it is not split): its file and path.
    pub fn first(&self) -> (&File, &Path) {
        (&self.parts[0].file, &self.parts[0].path)
    }

    /// The last part (the one a save appends to): its file, path and length now.
    pub fn last(&self) -> (&File, &Path, u64) {
        let p = self.parts.last().unwrap_or(&self.parts[0]);
        (&p.file, &p.path, p.len.load(Ordering::Acquire))
    }

    /// Cuts the whole back to `len` bytes, within the last part (a save's appends taken back).
    pub fn cut_back(&self, len: u64) -> io::Result<()> {
        let p = self.parts.last().unwrap_or(&self.parts[0]);
        let within = len
            .checked_sub(p.start)
            .ok_or_else(|| io::Error::other("it would cut into an earlier part"))?;
        if within > p.len.load(Ordering::Acquire) {
            return Err(io::Error::other("cutting back never makes data.saf longer"));
        }
        p.file.set_len(within)?;
        p.len.store(within, Ordering::Release);
        p.file.sync_all()
    }

    /// Every part's bytes on the disk.
    pub fn sync(&self) -> io::Result<()> {
        self.parts.iter().try_for_each(|p| p.file.sync_all())
    }

    /// The part `pos` lies in (the last for the end), and the position within it.
    fn at(&self, pos: u64) -> (&Part, u64) {
        let i = self
            .parts
            .partition_point(|p| p.start <= pos)
            .saturating_sub(1);
        let p = &self.parts[i];
        (p, pos - p.start)
    }
}

impl Store for RawSaf {
    fn len(&self) -> u64 {
        if self.filling {
            // Filled in order: every part before the one being written is full.
            return self
                .parts
                .iter()
                .map(|p| p.len.load(Ordering::Acquire))
                .sum();
        }
        let (_, _, last) = self.last();
        self.parts.last().map_or(0, |p| p.start) + last
    }

    fn read_at(&self, mut pos: u64, mut buf: &mut [u8]) -> io::Result<()> {
        while !buf.is_empty() {
            let (part, within) = self.at(pos);
            let left = part.len.load(Ordering::Acquire).saturating_sub(within);
            if left == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "data.saf ended early",
                ));
            }
            let n = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let (now, rest) = buf.split_at_mut(n);
            (self.read)(&part.file, within, now)?;
            pos += n as u64;
            buf = rest;
        }
        Ok(())
    }

    fn write_at(&self, mut pos: u64, mut data: &[u8]) -> io::Result<()> {
        if pos > self.len() {
            return Err(io::Error::other("a write would leave a gap in data.saf"));
        }
        // A save changes only the part it grows: the earlier parts stay as they were.
        if !self.filling && pos < self.parts.last().map_or(0, |p| p.start) {
            return Err(io::Error::other(
                "a save writes only the last part of a split data.saf",
            ));
        }
        let last = self.parts.len() - 1;
        while !data.is_empty() {
            let (part, within) = self.at(pos);
            let is_last = std::ptr::eq(part, &self.parts[last]);
            let room = match is_last {
                true => data.len() as u64,
                // Filling: up to where the next part starts.
                false if self.filling => {
                    let next = self.parts.partition_point(|p| p.start <= part.start);
                    self.parts[next].start - part.start - within
                }
                false => part.len.load(Ordering::Acquire).saturating_sub(within),
            };
            let n = data.len().min(usize::try_from(room).unwrap_or(usize::MAX));
            write_all_at(&part.file, within, &data[..n])?;
            let end = within + n as u64;
            part.len.fetch_max(end, Ordering::AcqRel);
            pos += n as u64;
            data = &data[n..];
        }
        Ok(())
    }
}

/// The files `saf` is stored in: itself, or (absent) its numbered parts as an open finds them ([`part_paths`]); none
/// when neither is there.
pub fn saf_files(saf: &Path) -> io::Result<Vec<PathBuf>> {
    match std::fs::symlink_metadata(saf) {
        Ok(_) => Ok(vec![saf.to_path_buf()]),
        Err(e) if e.kind() == io::ErrorKind::NotFound => part_paths(saf),
        Err(e) => Err(e),
    }
}

/// The naming and the number of the part `name` of `whole` (both in lower case), none when it is no part of it: 0 for
/// `data.saf.001` on, 1 for `data.1.saf` / `data.001.saf` on (L1: the number before the extension, 1 to 4 digits).
pub(super) fn part_number(whole: &str, name: &str) -> Option<(usize, usize)> {
    let (base, ext) = whole.rsplit_once('.').unwrap_or((whole, ""));
    let after = name
        .strip_prefix(whole)
        .and_then(|r| r.strip_prefix('.'))
        .filter(|d| d.len() == 3);
    let before = name
        .strip_prefix(base)
        .and_then(|r| r.strip_prefix('.'))
        .and_then(|r| r.strip_suffix(ext))
        .and_then(|r| r.strip_suffix('.'))
        .filter(|d| (1..=4).contains(&d.len()) && !ext.is_empty());
    [after, before]
        .into_iter()
        .enumerate()
        .find_map(|(naming, digits)| {
            let digits = digits.filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
            let n = digits.parse::<usize>().ok().filter(|n| *n <= MAX_PARTS)?;
            Some((naming, n))
        })
}

fn stem_of(saf: &Path) -> String {
    let name = saf.file_name().unwrap_or_default();
    name.to_string_lossy().to_ascii_lowercase()
}

/// Every part of `saf` beside it, with its naming and number ([`part_number`]), in no order.
pub(super) fn found_parts(saf: &Path) -> io::Result<Vec<((usize, usize), PathBuf)>> {
    let stem = stem_of(saf);
    let folder = match saf.parent() {
        Some(f) if !f.as_os_str().is_empty() => f,
        _ => Path::new("."),
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for e in entries {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some(part) = part_number(&stem, &name) {
            found.push((part, e.path()));
        }
    }
    Ok(found)
}

/// `data.saf.001`, `.002`, … (or from `.000`) beside `saf`; refused when one is missing between them.
fn part_paths(saf: &Path) -> io::Result<Vec<PathBuf>> {
    let stem = stem_of(saf);
    // One naming only.
    let mut found: Vec<(usize, PathBuf)> = Vec::new();
    let mut namings = [false; 2];
    for ((naming, n), path) in found_parts(saf)? {
        namings[naming] = true;
        found.push((n, path));
    }
    if namings == [true, true] {
        return Err(io::Error::other(
            "data.saf is split, but its parts are named two ways (data.saf.001 and data.1.saf): remove the others",
        ));
    }
    found.sort();
    let Some(&(first, _)) = found.first() else {
        return Ok(Vec::new());
    };
    if first > 1 {
        return Err(io::Error::other(format!(
            "data.saf is split, but its part {}.001 is missing",
            stem
        )));
    }
    for (want, (n, _)) in (first..).zip(&found) {
        if *n != want {
            return Err(io::Error::other(format!(
                "data.saf is split, but its part {stem}.{want:03} is missing (part .{n:03} is there)"
            )));
        }
    }
    Ok(found.into_iter().map(|(_, p)| p).collect())
}

/// A path with `suffix` after its file name.
pub(super) fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Refused when `path` is a symbolic link or another reparse point (a junction): data.saf and its parts are read and
/// written as the files they are, never through a link to another file.
/// shortcut: checked by name just before it is opened, upgrade to opening the handle with FILE_FLAG_OPEN_REPARSE_POINT
/// if a link swapped in between is seen.
pub(crate) fn not_a_link(path: &Path) -> io::Result<()> {
    let m = std::fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt as _;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    if m.file_type().is_symlink() || reparse {
        return Err(io::Error::other(format!(
            "{} is a link to another file (a symbolic link or junction), which is not opened",
            path.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    Ok(())
}

pub(crate) fn write_all_at(file: &File, mut at: u64, mut data: &[u8]) -> io::Result<()> {
    while !data.is_empty() {
        let n = write_at(file, at, data)?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "nothing written"));
        }
        at += n as u64;
        data = &data[n..];
    }
    Ok(())
}

#[cfg(windows)]
fn write_at(file: &File, at: u64, data: &[u8]) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    file.seek_write(data, at)
}

#[cfg(unix)]
fn write_at(file: &File, at: u64, data: &[u8]) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    file.write_at(data, at)
}

/// A store in memory, for tests and small files.
#[derive(Debug, Default)]
pub struct MemSaf(pub std::sync::RwLock<Vec<u8>>);

impl Store for MemSaf {
    fn len(&self) -> u64 {
        self.0.read().map_or(0, |v| v.len() as u64)
    }

    fn read_at(&self, pos: u64, buf: &mut [u8]) -> io::Result<()> {
        let v = self.0.read().map_err(|_| io::Error::other("poisoned"))?;
        let at = usize::try_from(pos).map_err(io::Error::other)?;
        let src = at
            .checked_add(buf.len())
            .and_then(|end| v.get(at..end))
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "past the end"))?;
        buf.copy_from_slice(src);
        Ok(())
    }

    fn write_at(&self, pos: u64, data: &[u8]) -> io::Result<()> {
        let mut v = self.0.write().map_err(|_| io::Error::other("poisoned"))?;
        let at = usize::try_from(pos).map_err(io::Error::other)?;
        if at > v.len() {
            return Err(io::Error::other("a write would leave a gap"));
        }
        let end = at + data.len();
        if end > v.len() {
            v.resize(end, 0);
        }
        v[at..end].copy_from_slice(data);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// L1: parts numbered before the extension (`data.1.saf`, `data.10.saf`) read as one, in number order; two
    /// namings at once are refused.
    #[test]
    fn parts_numbered_before_the_extension_read_as_one() {
        let dir = tempfile::tempdir().unwrap();
        let saf = dir.path().join("data.saf");
        for (n, b) in (1..=10).zip(b"abcdefghij") {
            std::fs::write(dir.path().join(format!("data.{n}.saf")), [*b]).unwrap();
        }
        let open = |p: &Path| std::fs::File::open(p);
        let raw = RawSaf::split(&saf, open).unwrap().unwrap();
        let mut buf = [0u8; 10];
        raw.read_at(0, &mut buf).unwrap();
        assert_eq!(&buf, b"abcdefghij");
        drop(raw);
        std::fs::write(dir.path().join("data.saf.001"), b"x").unwrap();
        let words = RawSaf::split(&saf, open).unwrap_err().to_string();
        assert!(words.contains("named two ways"), "{words}");
    }

    /// Split parts read as one, a write past the end grows the last part only, and cutting back takes it back.
    #[test]
    fn parts_read_as_one_and_grow_the_last() {
        let dir = tempfile::tempdir().unwrap();
        let saf = dir.path().join("data.saf");
        std::fs::write(dir.path().join("data.saf.001"), b"abcd").unwrap();
        std::fs::write(dir.path().join("data.saf.002"), b"ef").unwrap();
        std::fs::write(dir.path().join("DATA.SAF.003"), b"gh").unwrap();
        let open = |p: &Path| std::fs::OpenOptions::new().read(true).write(true).open(p);
        let raw = RawSaf::split(&saf, open).unwrap().unwrap();
        assert_eq!(raw.len(), 8);
        assert!(raw.is_split());
        let mut buf = [0u8; 4];
        raw.read_at(2, &mut buf).unwrap();
        assert_eq!(&buf, b"cdef");
        assert!(raw.read_at(6, &mut [0u8; 3]).is_err());
        // Only the last part is written: into it and past its end.
        let words = raw.write_at(3, b"XYZW").unwrap_err().to_string();
        assert!(words.contains("last part"), "{words}");
        raw.write_at(7, b"HIJ").unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("DATA.SAF.003")).unwrap(),
            b"gHIJ"
        );
        assert_eq!(
            std::fs::read(dir.path().join("data.saf.001")).unwrap(),
            b"abcd"
        );
        assert!(raw.write_at(12, b"gap").is_err());
        // Cut back within the last part, never longer, never into an earlier one.
        raw.cut_back(8).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("DATA.SAF.003")).unwrap(),
            b"gH"
        );
        assert!(raw.cut_back(9).is_err());
        assert!(raw.cut_back(5).is_err());
        assert!(
            RawSaf::split(&dir.path().join("other.saf"), open)
                .unwrap()
                .is_none()
        );
        drop(raw);
        // A missing part between two is refused in words.
        std::fs::write(dir.path().join("data.saf.005"), b"far").unwrap();
        let words = RawSaf::split(&saf, open).unwrap_err().to_string();
        assert!(words.contains("data.saf.004 is missing"), "{words}");
        std::fs::remove_file(dir.path().join("data.saf.001")).unwrap();
        std::fs::remove_file(dir.path().join("data.saf.005")).unwrap();
        let words = RawSaf::split(&saf, open).unwrap_err().to_string();
        assert!(words.contains(".001 is missing"), "{words}");
    }

    /// A part that is a link to another file is not opened.
    #[cfg(windows)]
    #[test]
    fn a_part_that_is_a_link_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = dir.path().join("elsewhere.bin");
        std::fs::write(&elsewhere, b"secret").unwrap();
        std::fs::write(dir.path().join("data.saf.001"), b"abcd").unwrap();
        let link = dir.path().join("data.saf.002");
        // Symbolic links need a privilege or developer mode; a hard link is no reparse point and is not tested.
        if std::os::windows::fs::symlink_file(&elsewhere, &link).is_err() {
            eprintln!("skipped: symbolic links are not allowed here");
            return;
        }
        let open = |p: &Path| std::fs::OpenOptions::new().read(true).open(p);
        let words = RawSaf::split(&dir.path().join("data.saf"), open)
            .unwrap_err()
            .to_string();
        assert!(words.contains("link"), "{words}");
        assert!(not_a_link(&link).is_err());
        assert!(not_a_link(&elsewhere).is_ok());
    }
}
