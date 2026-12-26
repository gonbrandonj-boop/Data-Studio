//! What a studio that was ended while it wrote left in a folder of extracted files. A file of the write can be missing
//! then: its old version was moved away, and the new one had not taken its name yet.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_base::disk::{below, client_name, relative};

use crate::crypto::sha256_file;
use crate::error::{FormatError, Result};

use super::folder_write::{TEMPORARY, new_folder};

/// The digits of a write's name.
const TAG: usize = 16;

/// A file a write was cut off at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CutOff {
    /// Its path below the folder.
    pub name: String,
    /// When the write began.
    pub at_ms: u64,
    /// It was missing from the folder. If not, the folder only lacks the new version.
    pub missing: bool,
    /// It is not missing now. If it is, nothing was changed: its old version was not found among the kept files.
    pub back: bool,
    /// The temporary file its old version is in, below the folder.
    pub left: String,
    /// Its new version is with the kept files now; `false`: that one may be incomplete.
    pub whole: Option<bool>,
}

/// What a temporary file's name says.
struct Temporary<'a> {
    tag: &'a str,
    old: bool,
    target: PathBuf,
}

fn parse(name: &str) -> Option<Temporary<'_>> {
    let (folder, file) = name.rsplit_once('\\').unwrap_or(("", name));
    let rest = file.strip_prefix(TEMPORARY)?;
    let rest = rest.strip_suffix(".tmp")?;
    let (tag, rest) = rest.split_at_checked(TAG)?;
    let old = rest.strip_prefix("-old-");
    let target = old.or_else(|| rest.strip_prefix("-new-"))?;
    let hex = tag.bytes().all(|b| b.is_ascii_hexdigit());
    (hex && !target.is_empty()).then(|| Temporary {
        tag,
        old: old.is_some(),
        target: relative(folder).join(target),
    })
}

/// The file whose old version the temporary file `name` holds, or whose new version, as a path below the folder.
pub fn target_of(name: &str) -> Option<String> {
    parse(name).map(|t| client_name(&t.target))
}

/// Whether the project keeps the version of `target` that is in `file`.
fn is_kept(project: &Path, target: &Path, file: &Path) -> Result<bool> {
    let (size, sha256) = (len(file)?, sha256_file(file)?);
    for kind in ["backup", "deleted"] {
        let Ok(folders) = std::fs::read_dir(project.join(kind)) else {
            continue;
        };
        for folder in folders.flatten() {
            let kept = below(&folder.path(), target);
            if len(&kept).is_ok_and(|l| l == size) && sha256_file(&kept).is_ok_and(|s| s == sha256)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Copies the new version `t`, which is `path`, to the kept files, unless they have it. `folders` has one for each write:
/// two can have a version of the same file.
fn keep<'a>(
    project: &Path,
    time: &str,
    t: &Temporary<'a>,
    path: &Path,
    folders: &mut HashMap<&'a str, PathBuf>,
) -> Result<()> {
    if is_kept(project, &t.target, path)? {
        return Ok(());
    }
    let folder = match folders.entry(t.tag) {
        Entry::Occupied(folder) => folder.into_mut(),
        Entry::Vacant(none) => none.insert(new_folder(&project.join("backup"), time)?),
    };
    let kept = below(folder, &t.target);
    let at = |e| FormatError::io(&kept, e);
    std::fs::create_dir_all(kept.parent().unwrap_or(folder)).map_err(at)?;
    let mut to = File::create_new(&kept).map_err(at)?;
    let copied = File::open(path).and_then(|mut from| std::io::copy(&mut from, &mut to));
    copied.and_then(|_| to.sync_all()).map_err(|e| {
        drop(to);
        let _ = std::fs::remove_file(&kept); // half a copy
        at(e)
    })
}

fn len(file: &Path) -> Result<u64> {
    let meta = file.symlink_metadata();
    meta.map(|m| m.len()).map_err(|e| FormatError::io(file, e))
}

/// Puts right what the cut-off writes behind the temporary files `found` of `root` left, with the versions `project`
/// keeps: a file that is missing is put back, and every new version goes to the kept files of `time`. Only then is
/// anything of the write removed. What fails is left as it is for the next time. The caller holds the folder's
/// [`super::folder_write::FolderLock`], so no write is running.
pub fn repair(root: &Path, project: &Path, found: &[String], time: &str) -> Result<Vec<CutOff>> {
    let found = found
        .iter()
        .filter_map(|name| Some((name, below(root, name), parse(name)?)))
        .filter(|(_, path, _)| path.exists());
    let (old, new): (Vec<_>, Vec<_>) = found.partition(|(_, _, t)| t.old);
    let gone = |t: &Temporary| below(root, &t.target).symlink_metadata().is_err();
    let (mut begun, mut stuck, mut kept) = (HashSet::new(), HashSet::new(), Vec::new());
    for (_, path, t) in &old {
        let is_kept = is_kept(project, &t.target, path)?;
        begun.insert(t.tag);
        if !is_kept && gone(t) {
            stuck.insert(t.tag);
        }
        kept.push(is_kept);
    }
    let (mut folders, mut safe) = (HashMap::new(), HashMap::new());
    for (_, path, t) in &new {
        if stuck.contains(t.tag) {
            continue;
        }
        if keep(project, time, t, path, &mut folders).is_ok() {
            // Complete for sure only then: every new version is written before the first old one is moved away.
            safe.insert((t.tag, &t.target), begun.contains(t.tag));
        } else {
            stuck.insert(t.tag);
        }
    }
    let cut_off = |name: &str, t: &Temporary, missing, back, whole| CutOff {
        name: client_name(&t.target),
        at_ms: u64::from_str_radix(t.tag, 16).unwrap_or(0) / 1_000_000,
        missing,
        back,
        left: name.to_owned(),
        whole,
    };
    let mut out = Vec::new();
    for ((name, path, t), kept) in old.iter().zip(kept) {
        if gone(t) {
            let back = kept && put_back(path, &below(root, &t.target));
            let whole = safe.remove(&(t.tag, &t.target));
            out.push(cut_off(name, t, true, back, whole));
        } else if kept && !stuck.contains(t.tag) {
            let _ = std::fs::remove_file(path);
        }
    }
    for (name, path, t) in new.iter().filter(|(_, _, t)| !stuck.contains(t.tag)) {
        let _ = std::fs::remove_file(path);
        if let Some(&whole) = safe.get(&(t.tag, &t.target)) {
            out.push(cut_off(name, t, false, true, Some(whole)));
        }
    }
    Ok(out)
}

/// Gives `file` the name `target`, never in the place of another file.
fn put_back(file: &Path, target: &Path) -> bool {
    let Ok(file) = tempfile::TempPath::try_from_path(file) else {
        return false;
    };
    let moved = file.persist_noclobber(target);
    moved.map_err(|e| e.path.keep()).is_ok() // dropped, the file would be deleted
}
