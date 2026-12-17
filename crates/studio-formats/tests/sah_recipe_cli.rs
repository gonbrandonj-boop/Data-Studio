//! `sah-recipe open`, `extract`, `save` and `compare` on clients made here, with throwaway keys: a data.sah behind a
//! recipe, a data.saf encrypted whole and per entry. Also: no script host is started for a recipe with no script, and
//! several CLI processes open at once.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use sha2::{Digest as _, Sha256};
use studio_formats::sah::encryption::doc::RecipeDoc;
use studio_formats::sah::encryption::saf::SafCrypt;
use studio_formats::sah::saf_store::RawSaf;
use studio_formats::sah::{Edit, Sah, SahKey, apply_with_keys, build};

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_sah-recipe")
}

fn recipe(target: &str, layers: &str) -> String {
    format!(r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#)
}

/// The index read backwards: no key, no script.
fn sah_recipe() -> String {
    recipe("sah", r#"{"kind":"reverse"}"#)
}

/// CTR inside CBC over the whole data.saf, each with its IV in its header.
fn saf_recipe() -> String {
    let c = |mode: &str| {
        format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"{mode}","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE}]}}"#
        )
    };
    recipe("saf", &format!("{},{}", c("cbc"), c("ctr")))
}

/// GCM per entry, its key the role's hashed with the entry's path.
fn entry_recipe() -> String {
    recipe(
        "entry",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"trailer":16}},"key":[{ROLE},{{"step":"append","bytes":{{"from":"entryPath"}}}},{{"step":"hash","hash":"sha256"}}]}}"#
        ),
    )
}

fn throwaway_key() -> Vec<u8> {
    (0..32u8).map(|i| b'a' + i % 26).collect()
}

fn big() -> Vec<u8> {
    (0..3_000_000u32).map(|i| (i * 7 % 253) as u8).collect()
}

fn files() -> Vec<(&'static [u8], Vec<u8>)> {
    vec![(b"a.txt", b"hello".to_vec()), (b"b\\c.dat", big())]
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// A folder holding the recipe files and the key file, and the CLI arguments that name them.
struct Setup {
    dir: tempfile::TempDir,
    args: Vec<String>,
    keys: Vec<SahKey>,
}

fn setup(recipes: &[String]) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("throwaway.key");
    std::fs::write(&key, throwaway_key()).unwrap();
    let mut args = vec!["--key".to_string(), format!("key={}", key.display())];
    let mut keys = Vec::new();
    for (i, r) in recipes.iter().enumerate() {
        let path = dir.path().join(format!("recipe{i}.json"));
        std::fs::write(&path, r).unwrap();
        args.extend(["--recipe".to_string(), path.display().to_string()]);
        let doc = RecipeDoc::from_json(r.as_bytes()).unwrap();
        keys.push(SahKey::with_recipe(doc, vec![("key".into(), throwaway_key())]).unwrap());
    }
    Setup { dir, args, keys }
}

/// A client in a new folder `name` of `s` holding [`files`], written through `s`'s data.saf recipes; its data.sah
/// reversed when `reversed`. The SHA-256 of its plain index.
fn client(s: &Setup, name: &str, reversed: bool) -> (PathBuf, Vec<u8>) {
    let folder = s.dir.path().join(name);
    std::fs::create_dir(&folder).unwrap();
    let index = build::empty(false);
    let bytes = index.to_bytes().unwrap();
    let sah = folder.join("data.sah");
    std::fs::write(&sah, &bytes).unwrap();
    let saf = folder.join("data.saf");
    std::fs::write(&saf, b"").unwrap();
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&saf)
        .unwrap();
    let saf_keys: Vec<SahKey> = s.keys.iter().skip(usize::from(reversed)).cloned().collect();
    SafCrypt::create(&index, &saf_keys, &RawSaf::one(file, &saf).unwrap()).unwrap();
    let edits: Vec<Edit> = files()
        .into_iter()
        .map(|(path, bytes)| Edit::Add {
            path: path.to_vec(),
            bytes,
        })
        .collect();
    let opened: [u8; 32] = Sha256::digest(&bytes).into();
    apply_with_keys(
        &sah,
        None,
        &opened,
        "2026-01-01 00.00.00",
        &edits,
        &saf_keys,
    )
    .unwrap();
    let plain = std::fs::read(&sah).unwrap();
    if reversed {
        let mut back = plain.clone();
        back.reverse();
        std::fs::write(&sah, back).unwrap();
    }
    // Only the pair stays: the save kept the index from before beside it.
    for item in std::fs::read_dir(&folder).unwrap() {
        let p = item.unwrap().path();
        if !p.ends_with("data.sah") && !p.ends_with("data.saf") {
            std::fs::remove_file(p).unwrap();
        }
    }
    (folder, plain)
}

fn run(command: &str, folder: &Path, s: &Setup, extra: &[&str]) -> Output {
    Command::new(exe())
        .arg(command)
        .arg(folder)
        .args(&s.args)
        .args(extra)
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn all_recipes() -> Setup {
    setup(&[sah_recipe(), saf_recipe(), entry_recipe()])
}

#[test]
fn open_reads_every_entry_through_all_three_recipes() {
    let s = all_recipes();
    let (folder, plain) = client(&s, "client", true);
    let r = json(&run("open", &folder, &s, &["--json"]));
    assert_eq!(r["files"], 2);
    assert_eq!(r["sahPlainSha256"], sha(&plain));
    assert!(r["label"].as_str().unwrap().contains("reversed"), "{r}");
    assert!(
        r["safLabel"].as_str().unwrap().contains("each entry"),
        "{r}"
    );
    assert_eq!(r["readOnly"], Value::Null);
    for (e, (path, bytes)) in r["entries"].as_array().unwrap().iter().zip(files()) {
        assert_eq!(e["pathHex"], hex::encode(path));
        assert_eq!(e["sha256"], sha(&bytes));
    }
    // Without the keys it is refused, naming no key bytes.
    let out = Command::new(exe())
        .args(["open", folder.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out.status.success());
    // Plain text says the same.
    let out = run("open", &folder, &s, &[]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains(&sha(&big())) && text.contains("2 files"),
        "{text}"
    );
}

#[test]
fn extract_writes_plain_entries_only_into_a_new_folder() {
    let s = all_recipes();
    let (folder, _) = client(&s, "client", true);
    let out_dir = s.dir.path().join("out");
    let out = out_dir.to_str().unwrap();
    json(&run("extract", &folder, &s, &["--out", out, "--json"]));
    assert_eq!(std::fs::read(out_dir.join("a.txt")).unwrap(), b"hello");
    assert_eq!(
        std::fs::read(out_dir.join("b").join("c.dat")).unwrap(),
        big()
    );
    // A folder that is not empty is refused: nothing is written over.
    let again = run("extract", &folder, &s, &["--out", out]);
    assert!(!again.status.success());
}

#[test]
fn save_writes_a_copy_through_the_recipes_and_reopens_it() {
    let s = all_recipes();
    let (folder, _) = client(&s, "client", true);
    let before = (
        std::fs::read(folder.join("data.sah")).unwrap(),
        std::fs::read(folder.join("data.saf")).unwrap(),
    );
    let new = s.dir.path().join("new.txt");
    std::fs::write(&new, b"HELLO again").unwrap();
    let copy = s.dir.path().join("copy");
    let edit = format!("a.txt={}", new.display());
    let r = json(&run(
        "save",
        &folder,
        &s,
        &["--out", copy.to_str().unwrap(), "--edit", &edit, "--json"],
    ));
    assert!(r["saved"]["appended"].as_u64().unwrap() > 11, "{r}");
    assert_eq!(r["entries"][0]["sha256"], sha(b"HELLO again"));
    assert_eq!(r["entries"][1]["sha256"], sha(&big()));
    // The copy's index is still behind its recipe; the original was not touched.
    let written = std::fs::read(copy.join("data.sah")).unwrap();
    assert!(!written.starts_with(b"SAH"));
    assert_eq!(std::fs::read(folder.join("data.sah")).unwrap(), before.0);
    assert_eq!(std::fs::read(folder.join("data.saf")).unwrap(), before.1);
    // With no edit, entry 0 is written again with its own bytes.
    let copy2 = s.dir.path().join("copy2");
    let r = json(&run(
        "save",
        &folder,
        &s,
        &["--out", copy2.to_str().unwrap(), "--json"],
    ));
    assert_eq!(r["entries"][0]["sha256"], sha(b"hello"));
}

#[test]
fn compare_matches_a_plain_reference() {
    let s = setup(&[sah_recipe()]);
    let (folder, _) = client(&s, "client", true);
    let plain = setup(&[]);
    let (reference, _) = client(&plain, "plain", false);
    let r = json(&run(
        "compare",
        &folder,
        &s,
        &["--reference", reference.to_str().unwrap(), "--json"],
    ));
    assert_eq!(r["differing"], 0);
    assert_eq!(r["sahPlainSame"], true);
    // Another entry's bytes are found.
    let other = s.dir.path().join("other.txt");
    std::fs::write(&other, b"changed").unwrap();
    let changed = s.dir.path().join("changed");
    let edit = format!("0={}", other.display());
    json(&run(
        "save",
        &folder,
        &s,
        &[
            "--out",
            changed.to_str().unwrap(),
            "--edit",
            &edit,
            "--json",
        ],
    ));
    let out = run(
        "compare",
        &changed,
        &s,
        &["--reference", reference.to_str().unwrap(), "--json"],
    );
    assert!(!out.status.success());
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["differing"], 1);
}

/// Several CLI processes open at once (each one isolating its scripts, as the app does at start): none fails.
#[test]
fn parallel_opens_all_succeed() {
    let s = all_recipes();
    let (folder, _) = client(&s, "client", true);
    for _ in 0..3 {
        let children: Vec<_> = (0..6)
            .map(|_| {
                Command::new(exe())
                    .arg("open")
                    .arg(&folder)
                    .args(&s.args)
                    .arg("--json")
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in children {
            let out = child.wait_with_output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{stderr}");
            assert!(!stderr.contains("AppContainer"), "{stderr}");
        }
    }
}

/// With scripts set to run in a child that cannot start, a recipe with no script layer opens all the same: no host
/// is started for it.
#[test]
fn no_script_host_starts_for_a_recipe_without_a_script() {
    studio_script::set_isolation(studio_script::Isolation::Child(
        studio_script::HostOptions::new("Z:\\no such folder\\no-such.exe"),
    ));
    let s = all_recipes();
    let (folder, plain) = client(&s, "client", true);
    let index =
        Sah::parse_with_keys(&std::fs::read(folder.join("data.sah")).unwrap(), &s.keys).unwrap();
    assert_eq!(index.files().len(), 2);
    assert!(index.protection.is_some());
    assert_eq!(
        Sah {
            protection: None,
            ..index
        }
        .to_bytes()
        .unwrap(),
        plain
    );
}
