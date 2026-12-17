//! The save journal: how a save that wrote data.saf anew puts it (or its parts) and data.sah in place together, and
//! how the next open finishes such a save a crash stopped. The journal lies beside the client, where any program can
//! put one, so it is followed only when it is whole, names this archive's own files alone, and each of them verifies;
//! otherwise nothing is changed and the open is refused.
//!
//! `data.saf.reseal` is text: [`MAGIC`], a line `<sha256> <length> <name>` for each new file, `files <count>`, and
//! `end <sha256 of every byte before this line>`.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};

use crate::crypto::{sha256, sha256_reader};

use super::saf_store::{found_parts, not_a_link, part_number, suffixed};

/// The journal's first line. Builds before it wrote bare names, which prove nothing and are refused.
const MAGIC: &str = "studio-save-journal 2";
/// The most bytes of a journal read: 1,000 names of 255 characters fit.
const MAX_JOURNAL: u64 = 1 << 20;

/// A new file as the save wrote it.
struct Record {
    name: String,
    len: u64,
    sha256: String,
}

fn text_of(records: &[Record]) -> String {
    let mut text = format!("{MAGIC}\n");
    for r in records {
        text += &format!("{} {} {}\n", r.sha256, r.len, r.name);
    }
    text += &format!("files {}\n", records.len());
    let sum = hex::encode(sha256(text.as_bytes()));
    text += &format!("end {sum}\n");
    text
}

/// The records of a whole journal: written again they must give its very bytes, so one cut short or changed anywhere
/// has none.
fn records_of(bytes: &[u8]) -> Option<Vec<Record>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let lines = text.lines().skip(1);
    let records = lines
        .take_while(|l| !l.starts_with("files "))
        .map(|line| {
            let mut fields = line.splitn(3, ' ');
            Some(Record {
                sha256: fields.next()?.to_string(),
                len: fields.next()?.parse().ok()?,
                name: fields.next()?.to_string(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (text_of(&records) == text).then_some(records)
}

/// The file each record names, when they name data.sah once and data.saf once, or in its place parts as an open finds
/// them (one naming, none missing or twice), and nothing else. Letter case aside, as Windows compares names; the paths
/// are made from `saf`'s name and a part's number, never from the letters a journal holds.
fn own_files(saf: &Path, records: &[Record]) -> Option<Vec<PathBuf>> {
    let index = saf.with_extension("sah");
    let own = saf.file_name()?.to_str()?;
    let (whole, sah) = (
        own.to_ascii_lowercase(),
        index.file_name()?.to_str()?.to_ascii_lowercase(),
    );
    let (mut wholes, mut indexes, mut parts) = (0, 0, Vec::new());
    let mut files = Vec::with_capacity(records.len());
    for r in records {
        let name = r.name.to_ascii_lowercase();
        if name == sah {
            indexes += 1;
            files.push(index.clone());
        } else if name == whole {
            wholes += 1;
            files.push(saf.to_path_buf());
        } else {
            let part = part_number(&whole, &name)?;
            parts.push(part);
            files.push(saf.with_file_name(match part.0 {
                0 => format!("{own}{}", &name[own.len()..]),
                _ => {
                    let (base, ext) = own.rsplit_once('.')?;
                    let number = &name[base.len()..name.len() - ext.len()];
                    format!("{base}{number}{ext}")
                }
            }));
        }
    }
    parts.sort_unstable();
    let whole_set = match (wholes, parts.as_slice()) {
        (1, []) => true,
        (0, [(naming, first), ..]) => {
            *first <= 1 && (*first..).zip(&parts).all(|(n, p)| *p == (*naming, n))
        }
        _ => false,
    };
    (indexes == 1 && whole_set).then_some(files)
}

/// What an open would read of `saf` besides the parts `files` names: a whole data.saf, or another part (one restored
/// or left from an older split). Named parts need not be there: a stopped save may have moved one aside.
fn unnamed(saf: &Path, files: &[PathBuf]) -> io::Result<Option<PathBuf>> {
    if files.iter().any(|f| f == saf) {
        return Ok(None);
    }
    if regular(saf)?.is_some() {
        return Ok(Some(saf.to_path_buf()));
    }
    let named = |p: &Path| {
        let name = p.file_name().unwrap_or_default();
        files
            .iter()
            .any(|f| f.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    };
    Ok(found_parts(saf)?
        .into_iter()
        .map(|(_, path)| path)
        .find(|path| !named(path)))
}

/// The length of the file `path`, none when there is none; refused when it is a link or no file.
fn regular(path: &Path) -> io::Result<Option<u64>> {
    let m = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    not_a_link(path)?;
    if !m.is_file() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        return Err(io::Error::other(format!("{name} is not a file")));
    }
    Ok(Some(m.len()))
}

/// Whether `path` is there and holds the bytes `r` states (read in pieces).
fn holds(path: &Path, r: &Record) -> io::Result<bool> {
    Ok(regular(path)? == Some(r.len)
        && hex::encode(sha256_reader(&mut File::open(path)?)?) == r.sha256)
}

/// `path` with `suffix`, or `suffix-2` on, after its name: the first no file has.
/// shortcut: another program can make it between this look and its use; upgrade if one is seen to.
fn unused(path: &Path, suffix: &str) -> io::Result<PathBuf> {
    let mut n = 1u32;
    loop {
        let free = match n {
            1 => suffixed(path, suffix),
            _ => suffixed(path, &format!("{suffix}-{n}")),
        };
        match std::fs::symlink_metadata(&free) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(free),
            Err(e) => return Err(e),
            Ok(_) => n += 1,
        }
    }
}

/// Writes the journal of `files` (each data.saf part, or data.saf, and data.sah, each beside `saf` with its new copy
/// `<file>.new` written, synced and checked), synced under a name of its own and only then given the journal's, so a
/// torn one never has it. On an error there is no journal and nothing was moved.
pub(super) fn write_journal(saf: &Path, files: &[PathBuf]) -> io::Result<()> {
    let records = files
        .iter()
        .map(|file| {
            let name = file.file_name().and_then(|n| n.to_str());
            let name = name.filter(|_| file.parent() == saf.parent());
            let new = suffixed(file, ".new");
            Ok(Record {
                name: name
                    .ok_or_else(|| {
                        io::Error::other("a part lies beside data.saf, named in plain text")
                    })?
                    .to_string(),
                len: regular(&new)?.ok_or(ErrorKind::NotFound)?,
                sha256: hex::encode(sha256_reader(&mut File::open(&new)?)?),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    if own_files(saf, &records).is_none() {
        return Err(io::Error::other(
            "only data.saf (or its numbered parts) and the data.sah of the same name are put in place together",
        ));
    }
    let journal = suffixed(saf, ".reseal");
    if regular(&journal)?.is_some() {
        return Err(io::Error::other(format!(
            "{} is there already: another save is putting its files in place",
            journal.display()
        )));
    }
    let temp = unused(&journal, ".new")?;
    let mut file = File::create_new(&temp)?;
    let written = file
        .write_all(text_of(&records).as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    written
        .and_then(|()| std::fs::rename(&temp, &journal))
        .inspect_err(|_| {
            // Best effort: a left one is never read.
            let _ = std::fs::remove_file(&temp);
        })
}

/// A save a crash stopped while it put its files in place ([`write_journal`]) finished, when its journal is there;
/// nothing otherwise. Each original is kept beside the client as `<file>.replaced`.
pub fn finish_reseal(saf: &Path) -> io::Result<()> {
    put_in_place(saf, |from, to| std::fs::rename(from, to), false)
}

/// Follows the journal beside `saf`, when there is one: once it and every file it names verify, each file with a new
/// copy is moved aside and the copy takes its name; then the journal goes. `live` is the save that has just written
/// it: its copies are not hashed again, and the originals it moved aside go last. Stopped anywhere, the journal is
/// still there and the next open goes on.
pub(super) fn put_in_place(
    saf: &Path,
    rename: fn(&Path, &Path) -> io::Result<()>,
    live: bool,
) -> io::Result<()> {
    let journal = suffixed(saf, ".reseal");
    // What the disk refuses is said as it is (a file in use); what is wrong with the files, with what to do.
    let refuse = |e: io::Error| match e.raw_os_error() {
        Some(_) => e,
        None => refused(&journal, &e.to_string()),
    };
    if regular(&journal).map_err(refuse)?.is_none() {
        return Ok(());
    }
    let mut held = match hold(&journal) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    (&mut held).take(MAX_JOURNAL + 1).read_to_end(&mut bytes)?;
    let records = Some(bytes)
        .filter(|b| b.len() as u64 <= MAX_JOURNAL)
        .and_then(|b| records_of(&b))
        .ok_or_else(|| refused(&journal, "it is cut short, changed, or of an older build"))?;
    let files = own_files(saf, &records).ok_or_else(|| {
        refused(
            &journal,
            "it names other files than this client's own data.saf and data.sah",
        )
    })?;
    // Left there, it would be read with the new index.
    if let Some(other) = unnamed(saf, &files).map_err(refuse)? {
        let name = other.file_name().unwrap_or_default().to_string_lossy();
        let why = format!("{name} is there too, and it does not name it");
        return Err(refused(&journal, &why));
    }
    // Every file first, before any is moved.
    let mut moves = Vec::new();
    for (r, file) in records.iter().zip(files) {
        let new = suffixed(&file, ".new");
        regular(&file).map_err(refuse)?;
        if (live && regular(&new).map_err(refuse)?.is_some()) || holds(&new, r).map_err(refuse)? {
            moves.push((file, new));
        } else if !holds(&file, r).map_err(refuse)? {
            let why = format!("neither {0} nor {0}.new is the file it states", r.name);
            return Err(refused(&journal, &why));
        }
    }
    let mut originals = Vec::new();
    for (file, new) in &moves {
        if regular(file)?.is_some() {
            let aside = unused(file, ".replaced")?;
            rename(file, &aside)?;
            originals.push(aside);
        }
        rename(new, file)?;
    }
    std::fs::remove_file(&journal)?;
    if live {
        // The save is done: an original another program holds stays beside the client, and fails nothing.
        for original in &originals {
            let _ = std::fs::remove_file(original);
        }
    }
    Ok(())
}

/// The journal opened for one program at a time, so two opens do not move the same files at once. Others may still
/// read it, and it can be removed while held.
fn hold(journal: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_DELETE: u32 = 4;
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    options.open(journal)
}

fn refused(journal: &Path, why: &str) -> io::Error {
    io::Error::other(format!(
        "{} is left from a save that was putting a new data.saf and data.sah in place, and cannot be followed: {why}. \
         Nothing was changed. If no save was interrupted here, move that file away and open the client again; \
         otherwise data.saf and data.sah may be of different saves: restore both from a backup. Copies from an \
         interrupted save may lie beside them as <name>.new, <name>.replaced, or <name>.old from an older build: do \
         not delete those until the client opens",
        journal.display()
    ))
}

#[cfg(test)]
#[path = "saf_journal_tests.rs"]
mod tests;
