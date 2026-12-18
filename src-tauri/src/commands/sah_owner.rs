//! The owner's tools over a data.sah recipe, for the Keys dialog: a recipe's text checked, its open traced layer by
//! layer with hints, key profiles read and written, and an owner fingerprint kept when the owner confirms a client
//! opened right. Key files are named by path and read here; no key byte goes back to the window, only traces, hints,
//! labels and hashes.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::sah::encryption::doc::{RecipeDoc, Target};
use studio_formats::sah::encryption::near_miss::NearMiss;
use studio_formats::sah::encryption::owner::{
    ClientDigests, EntryDigest, OwnerFingerprint, client_digests,
};
use studio_formats::sah::encryption::profile::{KeyProfile, MAX_PROFILE_FILE};

use studio_formats::sah::SahKey;
use zeroize::Zeroizing;

use crate::commands::project::blocking;
use crate::error::{CommandError, CommandResult};

/// The largest data.sah (or file of a client) read here.
const MAX_FILE: u64 = 64 << 20;
/// The largest key file read for a role (as the library's bindings read them).
const MAX_KEY_FILE: u64 = 1 << 20;
/// The largest recipe or fingerprint file read.
const MAX_TEXT: u64 = 1 << 20;

fn bad(why: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", why)
}

/// Whether `path` is a plain full path: not relative, not a network or device path (`\\..`, `//..`), and no `:` but
/// the drive's (which would name a file's alternate data stream).
fn plain_path(path: &Path, what: &str) -> CommandResult<()> {
    let text = path.to_string_lossy();
    let device = text.starts_with("\\\\") || text.starts_with("//");
    let stream = text.char_indices().any(|(i, c)| c == ':' && i != 1);
    if !path.is_absolute() || device || stream {
        return Err(bad(format!(
            "{what} is named by its full path on a drive (no network or device path, no `:` but the drive's)"
        )));
    }
    Ok(())
}

/// `path`'s bytes, up to `max`; a path that is not plain ([`plain_path`]), a missing file or a bigger one is refused.
/// Wiped when dropped, on every path: it may be a key file.
fn read_capped(path: &Path, max: u64, what: &str) -> CommandResult<Zeroizing<Vec<u8>>> {
    plain_path(path, what)?;
    let mut raw = Zeroizing::new(Vec::new());
    std::fs::File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut raw))
        .map_err(|e| bad(format!("{what} did not read: {e}")))?;
    if raw.len() as u64 > max {
        return Err(bad(format!("{what} is over {} MiB", max >> 20)));
    }
    Ok(raw)
}

/// The key for `doc`, each of its roles bound to the key file `roles` names (read here, wiped when dropped).
fn recipe_key(
    doc: &RecipeDoc,
    roles: &BTreeMap<String, PathBuf>,
    scripts: bool,
    key_writes: bool,
) -> CommandResult<SahKey> {
    doc.check().map_err(bad)?;
    let names = doc.role_names();
    let mut files = Vec::new();
    for (role, path) in roles {
        if !names.contains(role) {
            return Err(bad(format!(
                "the recipe has no role {:?}",
                role.chars().take(40).collect::<String>()
            )));
        }
        let bytes = Zeroizing::new(read_capped(path, MAX_KEY_FILE, "a key file")?);
        files.push((role.clone(), bytes.to_vec()));
    }
    SahKey::with_recipe(doc.clone(), files)
        .map(|k| k.with_scripts(scripts).with_key_writes(key_writes))
        .map_err(|e| bad(e.to_string()))
}

/// A recipe's text checked: the recipe, or why it is not one (its schema and the engine's check), and its notes.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeChecked {
    pub doc: Option<RecipeDoc>,
    pub problem: Option<String>,
    pub notes: Vec<String>,
}

fn check_text(text: &str) -> RecipeChecked {
    match RecipeDoc::from_json(text.as_bytes()) {
        Ok(doc) => RecipeChecked {
            notes: doc.notes(),
            doc: Some(doc),
            problem: None,
        },
        Err(why) => RecipeChecked {
            doc: None,
            problem: Some(why),
            notes: Vec::new(),
        },
    }
}

/// `text` read as a recipe and checked ([`RecipeDoc::from_json`]), for the recipe editor.
#[tauri::command]
pub async fn sah_recipe_check(text: String) -> CommandResult<RecipeChecked> {
    blocking(move || Ok(check_text(&text))).await
}

/// A recipe file's text as it is, for the recipe editor to open: a `.json` file of at most 1 MiB that says it is a recipe,
/// checked or not, so a broken one can be fixed by hand (no other file's text comes back to the window).
fn recipe_text(path: &Path) -> CommandResult<String> {
    let json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !json {
        return Err(bad("A recipe file ends in .json"));
    }
    let bytes = read_capped(path, MAX_TEXT, "The recipe file")?;
    let text =
        String::from_utf8(bytes.to_vec()).map_err(|_| bad("The recipe file is not UTF-8 text"))?;
    // A recipe that fails its checks still opens, to be fixed by hand; a .json that does not say it is a recipe does not.
    if !text.contains("\"sah-recipe\"") {
        return Err(bad(
            "The file is not a recipe: it does not say \"format\": \"sah-recipe\"",
        ));
    }
    Ok(text)
}

#[tauri::command]
pub async fn sah_recipe_text(path: PathBuf) -> CommandResult<String> {
    blocking(move || recipe_text(&path)).await
}

/// One layer of an open, as the inspector shows it: no key byte (a head that shows one is left out by the engine).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerStep {
    pub kind_words: String,
    pub in_len: usize,
    pub out_len: usize,
    pub entropy: f64,
    /// The first 16 bytes it made, in hex.
    pub head: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub layers: Vec<LayerStep>,
    pub near_miss: NearMiss,
}

fn inspect(
    file: &Path,
    doc: &RecipeDoc,
    roles: &BTreeMap<String, PathBuf>,
    scripts: bool,
) -> CommandResult<Inspection> {
    if doc.target == Target::Entry {
        // shortcut: a per-entry recipe needs an entry's name, offset and number; inspect it through its data.sah.
        return Err(bad(
            "A per-entry recipe is not inspected here: open its client to try it",
        ));
    }
    let key = recipe_key(doc, roles, scripts, false)?;
    let bytes = read_capped(file, MAX_FILE, "The file")?;
    // A data.saf recipe may read the client's data.sah, beside it.
    let index = match doc.target {
        Target::Saf => std::fs::metadata(file.with_file_name("data.sah"))
            .ok()
            .filter(|m| m.len() <= MAX_FILE)
            .and_then(|_| std::fs::read(file.with_file_name("data.sah")).ok()),
        _ => None,
    };
    let name = file
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.sah");
    let near_miss = key
        .near_miss(&bytes, name, index.as_deref())
        .ok_or_else(|| CommandError::new("internal", "the key has no recipe"))?;
    let layers = near_miss
        .layers
        .iter()
        .map(|l| LayerStep {
            kind_words: l.kind_words.clone(),
            in_len: l.in_len,
            out_len: l.out_len,
            entropy: l.entropy,
            head: l.plain_head.map(hex::encode),
        })
        .collect();
    Ok(Inspection { layers, near_miss })
}

/// `file` (a data.sah, or a data.saf up to 64 MiB) opened with `doc` one layer at a time, its role key files named by
/// path: each layer's step, the first that fails and why, and hints with a JSON Patch of the recipe.
#[tauri::command]
pub async fn sah_inspect(
    file: PathBuf,
    doc: RecipeDoc,
    roles: BTreeMap<String, PathBuf>,
    scripts: bool,
) -> CommandResult<Inspection> {
    blocking(move || inspect(&file, &doc, &roles, scripts)).await
}

/// A key profile file, read and checked ([`KeyProfile::from_json`]).
#[tauri::command]
pub async fn sah_profile_read(path: PathBuf) -> CommandResult<KeyProfile> {
    blocking(move || {
        KeyProfile::from_json(&read_capped(&path, MAX_PROFILE_FILE, "The profile file")?)
            .map_err(bad)
    })
    .await
}

/// Whether `path` may be written as a `what` file: a plain full path ([`plain_path`]) ending `.json` in a folder that
/// is there (none is made), and any file already there one that `reads_as` takes (so no other file, a data.sah or a
/// key file, is ever replaced).
pub(crate) fn json_target(
    path: &Path,
    what: &str,
    reads_as: impl Fn(&[u8]) -> bool,
) -> CommandResult<()> {
    plain_path(path, &format!("A {what} file"))?;
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(bad(format!("The {what} file's folder is missing")));
    }
    let json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !json {
        return Err(bad(format!("A {what} file ends in .json")));
    }
    if path.exists() {
        let held = read_capped(path, MAX_PROFILE_FILE, &format!("The {what} file"))?;
        if !reads_as(&held) {
            return Err(bad(format!(
                "That file is no {what} file, so it is not written over"
            )));
        }
    }
    Ok(())
}

/// `profile`'s text, once `path` is checked to take it ([`json_target`]).
fn profile_json(path: &Path, profile: &KeyProfile) -> CommandResult<String> {
    json_target(path, "profile", |b| KeyProfile::from_json(b).is_ok())?;
    profile.to_json().map_err(bad)
}

fn write_profile_json(path: &Path, json: &str) -> CommandResult<()> {
    crate::commands::working::write_atomic(path, json.as_bytes())
        .map_err(|e| CommandError::new("io", format!("The profile was not written: {}", e.message)))
}

fn write_profile(path: &Path, profile: &KeyProfile) -> CommandResult<()> {
    write_profile_json(path, &profile_json(path, profile)?)
}

/// `profile` written to the file the user chose: key files by path and role only (a field that could hold key bytes
/// is refused when read, and none is written).
#[tauri::command]
pub async fn sah_profile_write(path: PathBuf, profile: KeyProfile) -> CommandResult<()> {
    blocking(move || write_profile(&path, &profile)).await
}

/// [`client_digests`] of the data.sah at `sah`, read here.
fn digests_of(sah: &Path, key: SahKey) -> CommandResult<ClientDigests> {
    let stored = read_capped(sah, MAX_FILE, "The data.sah")?;
    client_digests(sah, &stored, &[key]).map_err(bad)
}

/// The label in words, or why there is none.
fn label_words(fp: &OwnerFingerprint, index: Option<[u8; 32]>, entries: &[EntryDigest]) -> String {
    fp.label(index, entries).map_or_else(
        || "no label: the client is not the one confirmed (an index, an entry, a size or a hash differs)".into(),
        |v| v.words().to_string(),
    )
}

/// What the owner confirmed is opened with a recipe, and where it is kept.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerOpen {
    /// The client's data.sah; its data.saf is beside it.
    pub sah: PathBuf,
    pub doc: RecipeDoc,
    pub roles: BTreeMap<String, PathBuf>,
    #[serde(default)]
    pub scripts: bool,
    #[serde(default)]
    pub key_writes: bool,
}

impl OwnerOpen {
    fn digests(&self) -> CommandResult<ClientDigests> {
        let key = recipe_key(&self.doc, &self.roles, self.scripts, self.key_writes)?;
        digests_of(&self.sah, key)
    }
}

fn confirm(
    open: &OwnerOpen,
    out: &Path,
    profile: Option<&Path>,
    confirmed_at: &str,
) -> CommandResult<String> {
    json_target(out, "fingerprint", |b| {
        OwnerFingerprint::from_json(b).is_ok()
    })?;
    if profile == Some(out) || out == open.sah {
        return Err(bad("The fingerprint is written to a file of its own"));
    }
    if confirmed_at.len() > 40 || confirmed_at.chars().any(char::is_control) {
        return Err(bad("The date is at most 40 characters"));
    }
    // The profile is read first, so a profile that does not read writes nothing.
    let held = profile
        .map(|p| {
            KeyProfile::from_json(&read_capped(p, MAX_PROFILE_FILE, "The profile file")?)
                .map_err(bad)
        })
        .transpose()?;
    let (index, entries, complete) = open.digests()?;
    let fp = OwnerFingerprint {
        confirmed_at: confirmed_at.into(),
        ..OwnerFingerprint::of(index, &entries, complete)
    };
    // The profile's place and new text are checked before the fingerprint is written, so a profile that cannot take
    // it writes nothing.
    let kept = match (profile, held) {
        (Some(path), Some(held)) => {
            let kept = KeyProfile {
                owner_fingerprint: Some(fp.clone()),
                ..held
            };
            Some((path, profile_json(path, &kept)?))
        }
        _ => None,
    };
    let json = fp.to_json().map_err(bad)?;
    crate::commands::working::write_atomic(out, json.as_bytes()).map_err(|e| {
        CommandError::new(
            "io",
            format!("The fingerprint was not written: {}", e.message),
        )
    })?;
    if let Some((path, json)) = kept {
        write_profile_json(path, &json)?;
    }
    Ok(label_words(&fp, index, &entries))
}

/// "This opened right": the client opened with the recipe, hashed (its plain index and each entry), written as an
/// owner fingerprint to `out` (a file the user chose), and kept in `profile` when one is given. Gives the label the
/// fingerprint gives this client.
#[tauri::command]
pub async fn sah_owner_confirm(
    open: OwnerOpen,
    out: PathBuf,
    profile: Option<PathBuf>,
    confirmed_at: String,
) -> CommandResult<String> {
    blocking(move || confirm(&open, &out, profile.as_deref(), &confirmed_at)).await
}

fn label(open: &OwnerOpen, fingerprint: &Path) -> CommandResult<String> {
    let raw = read_capped(fingerprint, MAX_PROFILE_FILE, "The fingerprint file")?;
    // A fingerprint file, or a key profile that keeps one.
    let fp = match OwnerFingerprint::from_json(&raw) {
        Ok(fp) => fp,
        Err(why) => KeyProfile::from_json(&raw)
            .ok()
            .and_then(|p| p.owner_fingerprint)
            .ok_or_else(|| bad(why))?,
    };
    let (index, entries, _) = open.digests()?;
    Ok(label_words(&fp, index, &entries))
}

/// The label a fingerprint (a fingerprint file, or a profile keeping one) gives the client opened with the recipe.
#[tauri::command]
pub async fn sah_owner_label(open: OwnerOpen, fingerprint: PathBuf) -> CommandResult<String> {
    blocking(move || label(&open, &fingerprint)).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// A reversed index of two files, with its data.saf, in a new folder.
    fn client() -> (tempfile::TempDir, PathBuf) {
        let files = [(b"data\\a.txt".to_vec(), 3), (b"data\\b.txt".to_vec(), 4)];
        let index = studio_formats::sah::build::of_files(&files, false).unwrap();
        let mut saf = vec![0u8; 7];
        for (i, (_, f)) in index.files().iter().enumerate() {
            let at = f.offset as usize;
            saf[at..at + f.size as usize].fill(b'a' + i as u8);
        }
        let mut sah = index.to_bytes().unwrap();
        sah.reverse();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("data.sah"), sah).unwrap();
        std::fs::write(dir.path().join("data.saf"), saf).unwrap();
        let path = dir.path().join("data.sah");
        (dir, path)
    }

    fn reverse() -> RecipeDoc {
        RecipeDoc::from_json(
            br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse"}]}"#,
        )
        .unwrap()
    }

    #[test]
    fn a_recipe_text_is_checked_in_words() {
        let ok = check_text(r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse"}]}"#);
        assert!(ok.doc.is_some() && ok.problem.is_none());
        let wrong = check_text(r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"nope"}]}"#);
        assert!(wrong.doc.is_none() && wrong.problem.is_some());
        assert!(
            check_text("not json")
                .problem
                .unwrap()
                .contains("not a recipe")
        );
    }

    #[test]
    fn an_inspection_traces_each_layer_and_says_why_one_fails() {
        let (_dir, sah) = client();
        let opened = inspect(&sah, &reverse(), &BTreeMap::new(), false).unwrap();
        assert_eq!(opened.layers.len(), 1);
        assert!(opened.near_miss.opened, "{:?}", opened.near_miss);
        assert_eq!(
            opened.layers[0].head.as_deref().map(|h| &h[..6]),
            Some("534148")
        );
        // Two layers where one does: the second still reversed, it does not parse.
        let twice = RecipeDoc::from_json(
            br#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse"},{"kind":"reverse"}]}"#,
        )
        .unwrap();
        let missed = inspect(&sah, &twice, &BTreeMap::new(), false).unwrap();
        assert!(!missed.near_miss.opened);
        // A role it does not have, and a relative path, are refused.
        let roles = BTreeMap::from([("other".to_string(), sah.clone())]);
        assert!(inspect(&sah, &reverse(), &roles, false).is_err());
        assert!(inspect(Path::new("data.sah"), &reverse(), &BTreeMap::new(), false).is_err());
    }

    #[test]
    fn a_profile_is_written_and_read_with_paths_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p.json");
        let mut p = KeyProfile::new("server");
        p.keys
            .push(studio_formats::sah::encryption::profile::KeyRef {
                role: "key".into(),
                path: "keys/a.key".into(),
            });
        write_profile(&path, &p).unwrap();
        let back =
            KeyProfile::from_json(&read_capped(&path, MAX_PROFILE_FILE, "p").unwrap()).unwrap();
        assert_eq!(back, p);
        // Only a .json file, and never another kind of file already there.
        assert!(write_profile(&dir.path().join("p.txt"), &p).is_err());
        let other = dir.path().join("data.json");
        std::fs::write(&other, b"not a profile").unwrap();
        assert!(write_profile(&other, &p).is_err());
        assert_eq!(std::fs::read(&other).unwrap(), b"not a profile");
        assert!(write_profile(Path::new("p.json"), &p).is_err());
        let mut keyish = p.clone();
        keyish.notes = "00112233445566778899aabbccddeeff00112233".into();
        assert!(write_profile(&path, &keyish).is_err());
    }

    #[test]
    fn a_confirmed_client_is_verified_by_its_fingerprint_and_kept_in_its_profile() {
        let (dir, sah) = client();
        let open = OwnerOpen {
            sah: sah.clone(),
            doc: reverse(),
            roles: BTreeMap::new(),
            scripts: false,
            key_writes: false,
        };
        let profile = dir.path().join("profile.json");
        write_profile(&profile, &KeyProfile::new("server")).unwrap();
        let out = dir.path().join("fp.json");
        let words = confirm(&open, &out, Some(&profile), "2026-12-18").unwrap();
        assert_eq!(words, "verified by its fingerprint");
        let fp = OwnerFingerprint::from_json(&std::fs::read(&out).unwrap()).unwrap();
        assert!(fp.complete && fp.entries.len() == 2 && fp.index_sha256.is_some());
        let kept = KeyProfile::from_json(&std::fs::read(&profile).unwrap()).unwrap();
        assert_eq!(kept.owner_fingerprint, Some(fp));
        assert_eq!(label(&open, &profile).unwrap(), words);
        // An entry changed: no label.
        std::fs::write(dir.path().join("data.saf"), b"zzzzzzz").unwrap();
        assert!(label(&open, &out).unwrap().starts_with("no label"));
    }

    #[test]
    fn a_profile_that_cannot_be_written_stops_the_fingerprint_too() {
        let (dir, sah) = client();
        let open = OwnerOpen {
            sah,
            doc: reverse(),
            roles: BTreeMap::new(),
            scripts: false,
            key_writes: false,
        };
        let out = dir.path().join("fp.json");
        // Read as a profile, but in place of a .txt the profile is not written: nor is the fingerprint.
        let profile = dir.path().join("profile.txt");
        std::fs::write(&profile, KeyProfile::new("s").to_json().unwrap()).unwrap();
        assert!(confirm(&open, &out, Some(&profile), "2026-12-18").is_err());
        assert!(!out.exists());
    }

    #[test]
    fn only_a_recipe_file_s_text_is_given_and_paths_are_plain() {
        let dir = tempfile::tempdir().unwrap();
        let recipe = dir.path().join("r.json");
        let text = r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"reverse"}]}"#;
        std::fs::write(&recipe, text).unwrap();
        assert_eq!(recipe_text(&recipe).unwrap(), text);
        let other = dir.path().join("notes.json");
        std::fs::write(&other, r#"{"secret":"x"}"#).unwrap();
        assert!(recipe_text(&other).is_err());
        let txt = dir.path().join("r.txt");
        std::fs::write(&txt, text).unwrap();
        assert!(recipe_text(&txt).is_err());
        let broken = dir.path().join("broken.json");
        let half = r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"#;
        std::fs::write(&broken, half).unwrap();
        assert_eq!(recipe_text(&broken).unwrap(), half);
        for p in [
            r"\\server\share\r.json",
            "//server/share/r.json",
            r"\\?\C:\r.json",
        ] {
            assert!(plain_path(Path::new(p), "it").is_err(), "{p}");
        }
        let stream = format!("{}:hidden", recipe.display());
        assert!(plain_path(Path::new(&stream), "it").is_err());
        assert!(plain_path(&recipe, "it").is_ok());
        let p = KeyProfile::new("s");
        assert!(write_profile(&dir.path().join("gone").join("p.json"), &p).is_err());
        assert!(!dir.path().join("gone").exists());
    }
}
