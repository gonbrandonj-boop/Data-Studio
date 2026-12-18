//! `open`, `extract`, `save` and `compare`: a whole client (its `data.sah` and `data.saf`) read through recipes, as the
//! app reads it, from a console. Key files are named by path only; their bytes are never printed and are wiped when
//! dropped. Entries are read a [`PIECE`] at a time (a per-entry recipe opens one whole entry at a time), so memory stays
//! bounded however large the client.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use sha2::{Digest as _, Sha256};
use studio_formats::file_name::{decode_ansi, fold};
use studio_formats::sah::build::{PIECE, pieces_of_saf};
use studio_formats::sah::{Edit, Saf, Sah, SahFile, SahKey, apply_cancellable, envelope};
use zeroize::Zeroizing;

use super::{clean, read, recipe, split_any};

/// The largest file `--edit` takes in.
const MAX_EDIT: u64 = 1 << 30;
/// The most differences `compare` lists (all are counted).
const MAX_LISTED: usize = 50;
/// Names Windows keeps for devices in every folder, which an extracted path may not take.
const DEVICES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// What every client command takes.
pub(super) struct Args {
    pub(super) folder: PathBuf,
    pub(super) keys: Vec<SahKey>,
    pub(super) json: bool,
    pub(super) out: Option<PathBuf>,
    edits: Vec<String>,
    reference: Option<PathBuf>,
    pub(super) fingerprint: Option<PathBuf>,
    pub(super) profile: Option<PathBuf>,
}

/// `<folder> [--recipe FILE]... [--key ROLE=PATH | --key PATH]... [--scripts] [--key-writes] [--json]`, and `extra`
/// flags with a value (`--out`, `--edit`, `--reference`).
pub(super) fn args(raw: &[String], extra: &[&str]) -> Result<Args, String> {
    let has = |f: &str| raw.iter().any(|a| a == f);
    let (scripts, key_writes, json) = (has("--scripts"), has("--key-writes"), has("--json"));
    let raw: Vec<String> = raw
        .iter()
        .filter(|a| !["--scripts", "--key-writes", "--json"].contains(&a.as_str()))
        .cloned()
        .collect();
    let mut flags = vec!["--recipe", "--key"];
    flags.extend_from_slice(extra);
    let (values, rest) = split_any(&raw, &flags)?;
    let [folder] = &rest[..] else {
        return Err(super::USAGE.into());
    };
    let value = |flag: &str| {
        flags
            .iter()
            .position(|f| *f == flag)
            .map_or_else(Vec::new, |i| values[i].clone())
    };
    let keys = keys(&values[0], &values[1], scripts, key_writes)?;
    Ok(Args {
        folder: PathBuf::from(folder),
        keys,
        json,
        out: value("--out").pop().map(PathBuf::from),
        edits: value("--edit"),
        reference: value("--reference").pop().map(PathBuf::from),
        fingerprint: value("--fingerprint").pop().map(PathBuf::from),
        profile: value("--profile").pop().map(PathBuf::from),
    })
}

/// A key for each recipe, bound to the `ROLE=PATH` files of the roles it names, then a key for each bare key file
/// (for the search).
fn keys(
    recipes: &[String],
    keys: &[String],
    scripts: bool,
    key_writes: bool,
) -> Result<Vec<SahKey>, String> {
    let mut roles: Vec<(String, Zeroizing<Vec<u8>>)> = Vec::new();
    let mut bare = Vec::new();
    for k in keys {
        match k.split_once('=') {
            Some((role, path)) if !role.is_empty() => {
                roles.push((role.to_string(), Zeroizing::new(read(Path::new(path))?)));
            }
            _ => bare.push(envelope::read_key_file(Path::new(k)).map_err(|e| e.to_string())?),
        }
    }
    let mut out = Vec::new();
    for path in recipes {
        let doc = recipe(Path::new(path))?;
        let files = doc
            .role_names()
            .iter()
            .filter_map(|name| roles.iter().find(|(r, _)| r == name))
            .map(|(r, b)| (r.clone(), b.to_vec()))
            .collect();
        let key = SahKey::with_recipe(doc, files)
            .map_err(|e| format!("{path}: {e}"))?
            .with_scripts(scripts)
            .with_key_writes(key_writes);
        out.push(key);
    }
    out.extend(bare);
    Ok(out)
}

/// The flag Ctrl-C sets: reads through a recipe stop at the next one, and a save is cut back.
fn cancel_on_ctrl_c() -> Result<Arc<AtomicBool>, String> {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed))
        .map_err(|e| format!("Ctrl-C cannot be caught: {e}"))?;
    Ok(cancel)
}

/// An open client: its index as read, the SHA-256 of the `data.sah` bytes read, and its `data.saf` read through its
/// recipes.
struct Client {
    index: Sah,
    opened: [u8; 32],
    saf: Saf,
}

/// A save stopped while it put its files in place in `folder`, finished before either file is read: the two are then of
/// one save.
fn finish_stopped_save(folder: &Path) -> Result<(), String> {
    studio_formats::sah::saf_store::finish_reseal(&folder.join("data.saf"))
        .map_err(|e| e.to_string())
}

/// `folder`'s `data.sah` opened with `keys`, its `data.saf` (or numbered parts) read through their recipes, as the
/// app's open does: every file must lie within the plain `data.saf`.
fn open_client(folder: &Path, keys: &[SahKey], cancel: &Arc<AtomicBool>) -> Result<Client, String> {
    let sah_path = folder.join("data.sah");
    finish_stopped_save(folder)?;
    let bytes = read(&sah_path)?;
    let mut saf = Saf::open(&folder.join("data.saf")).map_err(|e| e.to_string())?;
    let mut index = Sah::parse_for_saf(&bytes, keys, saf.len(), cancel)
        .map_err(|e| format!("{}: {e}", sah_path.display()))?;
    saf.attach_with_index(&index, &bytes, keys)
        .map_err(|e| e.to_string())?;
    saf.set_cancel(Arc::clone(cancel));
    index.check_within(saf.len()).map_err(|e| e.to_string())?;
    index.confirm_places(&bytes, saf.crypt(), saf.raw());
    Ok(Client {
        index,
        opened: Sha256::digest(&bytes).into(),
        saf,
    })
}

/// Gives `sink` the plain bytes of `file`: in pieces through a whole-file recipe or none, whole through a per-entry one
/// (an entry's stored bytes open only together).
fn stream(
    saf: &Saf,
    file: &SahFile,
    cancel: &AtomicBool,
    sink: &mut dyn FnMut(&[u8]) -> Result<(), String>,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("stopped (Ctrl-C)".into());
    }
    if saf.crypt().is_some_and(|c| c.per_entry()) {
        let plain = saf
            .read(file.offset, file.size)
            .map_err(|e| e.to_string())?;
        return sink(&plain);
    }
    let mut failed = None;
    let result = pieces_of_saf(saf, file.offset, file.size, &mut |piece| {
        sink(piece).map_err(|why| {
            failed = Some(why.clone());
            studio_formats::FormatError::Key(why)
        })
    });
    match (result, failed) {
        (Ok(()), _) => Ok(()),
        (Err(_), Some(why)) => Err(why),
        (Err(e), None) => Err(e.to_string()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EntryReport {
    index: usize,
    path: String,
    path_hex: String,
    offset: u64,
    size: u32,
    sha256: String,
    /// Why its plain size is not confirmed ("plain size not confirmed: …"): it reads so, and no save rewrites it.
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedReport {
    kept: String,
    appended: u64,
    warnings: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    folder: String,
    /// How the index was protected, in words, with how its open was known to be right; none for a plain one.
    label: Option<String>,
    /// How data.saf is read: through which recipe kind, and how its bytes are known to be right.
    saf_label: Option<String>,
    read_only: Option<String>,
    warnings: Vec<String>,
    files: usize,
    /// The SHA-256 of the index written plain (none for the game's keyed EP8 form, which is not written).
    sah_plain_sha256: Option<String>,
    saf_plain_len: u64,
    entries: Vec<EntryReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved: Option<SavedReport>,
}

/// The index written plain, when it can be.
fn plain_index(index: &Sah) -> Option<Vec<u8>> {
    Sah {
        protection: None,
        ..index.clone()
    }
    .to_bytes()
    .ok()
}

fn report(folder: &Path, client: &Client, cancel: &AtomicBool) -> Result<Report, String> {
    let (index, saf) = (&client.index, &client.saf);
    let crypt = saf.crypt();
    let saf_label = crypt.map(|c| {
        let how = if c.per_entry() {
            "each entry opened by its recipe"
        } else {
            "read through a whole-file recipe"
        };
        let verified = c.verification().map_or("not verified", |v| v.words());
        format!("data.saf {how}; {verified}")
    });
    let mut warnings = Vec::new();
    if index.reuses_nonce() {
        warnings.push(
            "it writes the same nonce or IV with every save, which weakens its encryption".into(),
        );
    }
    let mut entries = Vec::new();
    for (i, (name, file)) in index.files().into_iter().enumerate() {
        let mut hash = Sha256::new();
        let read = stream(saf, file, cancel, &mut |piece| {
            hash.update(piece);
            Ok(())
        });
        let label = saf
            .unconfirmed(file.offset, file.size)
            .map_err(|e| e.to_string());
        let sha256 = match (read, label.clone()) {
            (Ok(()), _) => hex::encode(hash.finalize()),
            // An entry that does not open is reported with its label, not hashed: the rest still read.
            (Err(_), Ok(Some(_))) => String::new(),
            (Err(why), _) => return Err(format!("entry {i} ({}): {why}", decode_ansi(&name))),
        };
        entries.push(EntryReport {
            index: i,
            path: decode_ansi(&name),
            path_hex: hex::encode(&name),
            offset: file.offset,
            size: file.size,
            sha256,
            label: label?,
        });
    }
    Ok(Report {
        folder: folder.display().to_string(),
        label: index.protection_words(),
        saf_label,
        read_only: index
            .read_only_reason()
            .or_else(|| crypt.and_then(|c| c.read_only_reason())),
        warnings,
        files: entries.len(),
        sah_plain_sha256: plain_index(index).map(|b| hex::encode(Sha256::digest(&b))),
        saf_plain_len: saf.len(),
        entries,
        saved: None,
    })
}

fn print(report: &Report, json: bool) -> Result<(), String> {
    if json {
        let text = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
        println!("{}", clean(&text));
        return Ok(());
    }
    let mut out = String::new();
    let none = "none".to_string();
    out.push_str(&format!("folder: {}\n", report.folder));
    out.push_str(&format!(
        "label: {}\n",
        report.label.as_ref().unwrap_or(&none)
    ));
    out.push_str(&format!(
        "data.saf: {} ({} plain bytes)\n",
        report.saf_label.as_deref().unwrap_or("plain"),
        report.saf_plain_len
    ));
    match &report.read_only {
        Some(why) => out.push_str(&format!("read only: {why}\n")),
        None => out.push_str("writable\n"),
    }
    for w in &report.warnings {
        out.push_str(&format!("note: {w}\n"));
    }
    if let Some(s) = &report.saved {
        out.push_str(&format!(
            "saved: {} bytes appended; the index before kept as {}\n",
            s.appended, s.kept
        ));
        for w in &s.warnings {
            out.push_str(&format!("note: {w}\n"));
        }
    }
    out.push_str(&format!(
        "data.sah plain sha256: {}\n{} files\n",
        report.sah_plain_sha256.as_ref().unwrap_or(&none),
        report.files
    ));
    for e in &report.entries {
        out.push_str(&format!(
            "{:>6} {} {:>10} {:>10} {}\n",
            e.index, e.sha256, e.offset, e.size, e.path
        ));
    }
    print!("{}", clean(&out));
    Ok(())
}

pub(super) fn open(raw: &[String]) -> Result<(), String> {
    let a = args(raw, &[])?;
    let cancel = cancel_on_ctrl_c()?;
    let client = open_client(&a.folder, &a.keys, &cancel)?;
    print(&report(&a.folder, &client, &cancel)?, a.json)
}

/// `dir`, made, when it is not there or empty; refused otherwise (nothing in it is written over).
fn fresh_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        let mut items = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        if items.next().is_some() {
            return Err(format!(
                "{}: not empty; give a new or empty folder",
                dir.display()
            ));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// The relative path an entry is written to: each of its folders and its name, refused when one could leave the
/// folder or name something else on Windows (empty, `.` or `..`, a drive, a reserved character or device name, an end
/// of `.` or space, which Windows drops).
fn safe_relative(name: &[u8]) -> Result<PathBuf, String> {
    let text = decode_ansi(name);
    let refused = || {
        format!(
            "{:?}: not a path that stays inside --out; not written",
            text
        )
    };
    let mut path = PathBuf::new();
    for part in text.split(['\\', '/']) {
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let bad = part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || "<>:\"|?*".contains(c))
            || DEVICES.contains(&stem.trim_end());
        if bad {
            return Err(refused());
        }
        path.push(part);
    }
    if !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(refused());
    }
    Ok(path)
}

pub(super) fn extract(raw: &[String]) -> Result<(), String> {
    let a = args(raw, &["--out"])?;
    let out = a.out.clone().ok_or("extract needs --out DIR")?;
    let cancel = cancel_on_ctrl_c()?;
    let client = open_client(&a.folder, &a.keys, &cancel)?;
    let files = client.index.files();
    // The game reads the later of two files with one path: an earlier copy is skipped.
    let last: HashMap<Vec<u8>, usize> = files
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (fold(name), i))
        .collect();
    // Every path checked before anything is written.
    let mut planned = Vec::new();
    let mut skipped = Vec::new();
    for (i, (name, file)) in files.iter().enumerate() {
        if last[&fold(name)] != i {
            skipped.push(i);
            continue;
        }
        planned.push((i, safe_relative(name)?, *file));
    }
    fresh_dir(&out)?;
    let mut bytes = 0u64;
    for (i, rel, file) in &planned {
        let path = out.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        // A new file only: a folder made in the meantime by another program is never written through.
        let mut f =
            std::fs::File::create_new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        stream(&client.saf, file, &cancel, &mut |piece| {
            f.write_all(piece)
                .map_err(|e| format!("{}: {e}", path.display()))
        })
        .map_err(|why| format!("entry {i}: {why}"))?;
        bytes += u64::from(file.size);
    }
    let summary = serde_json::json!({
        "out": out.display().to_string(),
        "written": planned.len(),
        "bytes": bytes,
        "skippedEarlierCopies": skipped,
    });
    if a.json {
        println!("{}", clean(&summary.to_string()));
    } else {
        println!(
            "{} files written under {} ({} earlier copies of a repeated path skipped)",
            planned.len(),
            clean(&out.display().to_string()),
            skipped.len()
        );
    }
    Ok(())
}

/// The entry `which` names: its number, or its path (letter case aside; the later of two copies).
fn entry_of(index: &Sah, which: &str) -> Result<usize, String> {
    let files = index.files();
    if let Ok(i) = which.parse::<usize>() {
        return (i < files.len())
            .then_some(i)
            .ok_or(format!("--edit {which}: there are {} entries", files.len()));
    }
    let want = fold(
        &studio_formats::file_name::encode_ansi(which)
            .ok_or(format!("--edit {which}: not a Windows-1252 path"))?,
    );
    files
        .iter()
        .rposition(|(name, _)| fold(name) == want)
        .ok_or(format!("--edit {which}: no entry has that path"))
}

/// `data.sah` and `data.saf` (or its numbered parts, however the store names them) of `from`, copied into `to`.
fn copy_client(from: &Path, to: &Path) -> Result<(), String> {
    let sah = from.join("data.sah");
    finish_stopped_save(from)?;
    let saf = studio_formats::sah::saf_store::saf_files(&from.join("data.saf"))
        .map_err(|e| format!("{}: {e}", from.display()))?;
    if !sah.is_file() || saf.is_empty() {
        return Err(format!(
            "{}: no data.sah and data.saf to copy",
            from.display()
        ));
    }
    for path in std::iter::once(&sah).chain(&saf) {
        let name = path.file_name().unwrap_or_default();
        std::fs::copy(path, to.join(name)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The time now (UTC) as a save names the index it keeps: `2026-12-15 09.30.00`.
pub(super) fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Howard Hinnant's days-to-civil, for days since 1970-01-01 (never negative here).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}.{:02}.{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub(super) fn save(raw: &[String]) -> Result<(), String> {
    let a = args(raw, &["--out", "--edit"])?;
    let out = a
        .out
        .clone()
        .ok_or("save needs --out DIR (it never saves in place)")?;
    let cancel = cancel_on_ctrl_c()?;
    fresh_dir(&out)?;
    copy_client(&a.folder, &out)?;
    let client = open_client(&out, &a.keys, &cancel)?;
    let mut edits = Vec::new();
    for e in &a.edits {
        let (which, path) = e.split_once('=').ok_or("--edit takes ENTRY=FILE")?;
        let entry = entry_of(&client.index, which)?;
        let len = std::fs::metadata(path)
            .map_err(|e| format!("{path}: {e}"))?
            .len();
        if len > MAX_EDIT {
            return Err(format!("{path}: over 1 GiB"));
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        edits.push(Edit::Replace { entry, bytes });
    }
    // With no edit, entry 0 is written again with its own bytes, so a real save runs through every recipe.
    if edits.is_empty() {
        let files = client.index.files();
        let (_, file) = files
            .first()
            .ok_or("the client has no entry to write again")?;
        let mut bytes = Vec::with_capacity((file.size as usize).min(PIECE));
        stream(&client.saf, file, &cancel, &mut |piece| {
            bytes.extend_from_slice(piece);
            Ok(())
        })?;
        edits.push(Edit::Replace { entry: 0, bytes });
    }
    let opened = client.opened;
    // The save holds both files alone: this open lets go of them first.
    drop(client);
    let sah = out.join("data.sah");
    let saved = apply_cancellable(&sah, None, &opened, &now_stamp(), &edits, &a.keys, &cancel)
        .map_err(|e| format!("not saved: {e}"))?;
    let client = open_client(&out, &a.keys, &cancel)
        .map_err(|why| format!("saved, but the copy did not open again: {why}"))?;
    let mut r = report(&out, &client, &cancel)?;
    r.saved = Some(SavedReport {
        kept: saved.kept.display().to_string(),
        appended: saved.appended,
        warnings: saved.warnings,
    });
    print(&r, a.json)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Difference {
    index: usize,
    path: String,
    reference_path: Option<String>,
    why: &'static str,
}

pub(super) fn compare(raw: &[String]) -> Result<(), String> {
    let a = args(raw, &["--reference"])?;
    let reference = a.reference.clone().ok_or("compare needs --reference DIR")?;
    let cancel = cancel_on_ctrl_c()?;
    let client = open_client(&a.folder, &a.keys, &cancel)?;
    let plain =
        open_client(&reference, &[], &cancel).map_err(|why| format!("the reference: {why}"))?;
    let ours = report(&a.folder, &client, &cancel)?;
    let theirs = report(&reference, &plain, &cancel)?;
    let mut differences = Vec::new();
    let mut count = 0usize;
    for (i, e) in ours.entries.iter().enumerate() {
        let other = theirs.entries.get(i);
        let why = match other {
            None => "no such entry in the reference",
            Some(o) if o.path_hex != e.path_hex => "another path",
            Some(o) if o.sha256 != e.sha256 => "other bytes",
            Some(_) => continue,
        };
        count += 1;
        if differences.len() < MAX_LISTED {
            differences.push(Difference {
                index: i,
                path: e.path.clone(),
                reference_path: other.map(|o| o.path.clone()),
                why,
            });
        }
    }
    let extra = theirs.entries.len().saturating_sub(ours.entries.len());
    let same_index =
        ours.sah_plain_sha256.is_some() && ours.sah_plain_sha256 == theirs.sah_plain_sha256;
    let summary = serde_json::json!({
        "files": ours.files,
        "referenceFiles": theirs.files,
        "differing": count + extra,
        "differences": differences,
        "sahPlainSame": same_index,
        "label": ours.label,
        "safLabel": ours.saf_label,
    });
    if a.json {
        let text = serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?;
        println!("{}", clean(&text));
    } else {
        println!(
            "{} files, the reference {}; {} differ; plain data.sah {}",
            ours.files,
            theirs.files,
            count + extra,
            if same_index { "the same" } else { "differs" }
        );
        for d in &differences {
            println!("{:>6} {}: {}", d.index, clean(&d.path), d.why);
        }
    }
    // The plain index may differ only in offsets and sizes (a per-entry recipe stores more bytes): told, not failed.
    if count + extra > 0 {
        return Err("entries of the client and the reference differ".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn paths_that_leave_the_folder_are_refused() {
        for bad in [
            &b"..\\x"[..],
            b"a\\..\\..\\x",
            b"C:\\x",
            b"\\x",
            b"a\\\\b",
            b"a\\CON.txt",
            b"a\\b. ",
            b"a/../b",
            b"a\\b:stream",
        ] {
            assert!(safe_relative(bad).is_err(), "{}", decode_ansi(bad));
        }
        assert_eq!(
            safe_relative(b"data\\a\\b.dds").unwrap(),
            Path::new("data").join("a").join("b.dds")
        );
    }

    /// L1 for the save's copy: parts named before the extension (`data.0.saf` …) are copied, as the store opens them.
    #[test]
    fn a_client_with_parts_named_before_the_extension_is_copied() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        std::fs::write(from.path().join("data.sah"), b"index").unwrap();
        for n in 0..4 {
            std::fs::write(from.path().join(format!("data.{n}.saf")), [n as u8]).unwrap();
        }
        std::fs::write(from.path().join("other.txt"), b"not copied").unwrap();
        copy_client(from.path(), to.path()).unwrap();
        for n in 0..4 {
            assert_eq!(
                std::fs::read(to.path().join(format!("data.{n}.saf"))).unwrap(),
                [n as u8]
            );
        }
        assert!(to.path().join("data.sah").is_file());
        assert!(!to.path().join("other.txt").exists());
        std::fs::remove_file(from.path().join("data.2.saf")).unwrap();
        assert!(copy_client(from.path(), tempfile::tempdir().unwrap().path()).is_err());
    }

    #[test]
    fn the_stamp_reads_as_a_save_time() {
        let s = now_stamp();
        assert_eq!(s.len(), 19, "{s}");
        assert!(s.starts_with("20"), "{s}");
    }
}
