//! The owner's tools from a console: `inspect` (a recipe's open, layer by layer, with near-miss hints), `convert` (an
//! old layout file to a recipe file), `export` (the recipe a search found, to a recipe file), `import` (a recipe file
//! checked as the app's library takes it), `confirm` and `label` (a fingerprint of a client that opened right, and the
//! label it gives), and `profile` (key profiles: key files by path only). No key byte is ever printed or written.

use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::sah::encryption::Recipe;
use studio_formats::sah::encryption::detect::Outcome;
use studio_formats::sah::encryption::doc::RecipeDoc;
use studio_formats::sah::encryption::owner::{OwnerFingerprint, client_digests};
use studio_formats::sah::encryption::profile::{KeyProfile, KeyRef, RecipeRef};
use zeroize::Zeroizing;

use super::{USAGE, clean, read, recipe, split_any};

/// Prints `value` as JSON, or `words` line by line.
fn say<T: Serialize>(json: bool, value: &T, words: &[String]) -> Result<(), String> {
    if json {
        let j = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        println!("{}", clean(&j));
    } else {
        words.iter().for_each(|w| println!("{}", clean(w)));
    }
    Ok(())
}

/// `args` less the switches in `switches`, and which of them were given.
fn switches(args: &[String], switches: &[&str]) -> (Vec<String>, Vec<bool>) {
    let on = switches
        .iter()
        .map(|s| args.iter().any(|a| a == s))
        .collect();
    let rest = args
        .iter()
        .filter(|a| !switches.contains(&a.as_str()))
        .cloned()
        .collect();
    (rest, on)
}

/// Writes `text` to `out` (refused when it exists: nothing is written over), or prints it.
fn write_or_print(text: &str, out: Option<&String>) -> Result<(), String> {
    let Some(out) = out else {
        println!("{}", clean(text));
        return Ok(());
    };
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|e| format!("{out}: {e} (an existing file is never written over)"))?;
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(|e| format!("{out}: {e}"))?;
    println!("written: {out}");
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    kind_words: String,
    in_len: usize,
    out_len: usize,
    entropy: f64,
    head: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Inspection {
    layers: Vec<Step>,
    near_miss: studio_formats::sah::encryption::near_miss::NearMiss,
}

/// `inspect <recipe.json> <file> [--role NAME=PATH]... [--scripts] [--json]`.
pub(super) fn inspect(args: &[String]) -> Result<(), String> {
    let (args, on) = switches(args, &["--scripts", "--json"]);
    let (values, rest) = split_any(&args, &["--role"])?;
    let [recipe_path, file] = &rest[..] else {
        return Err(USAGE.into());
    };
    let doc = recipe(Path::new(recipe_path))?;
    let mut roles: Vec<(String, Vec<u8>)> = Vec::new();
    for r in &values[0] {
        let (name, path) = r.split_once('=').ok_or("--role takes NAME=PATH")?;
        if !doc.role_names().iter().any(|n| n == name) {
            return Err(format!("the recipe has no role {}", clean(name)));
        }
        roles.push((name.to_string(), read(Path::new(path))?));
    }
    let key = studio_formats::sah::SahKey::with_recipe(doc, roles)
        .map_err(|e| e.to_string())?
        .with_scripts(on[0]);
    let path = Path::new(file);
    let bytes = Zeroizing::new(read(path)?);
    // A data.saf recipe may read the client's data.sah, beside it.
    let index = read(&path.with_file_name("data.sah")).ok();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.sah");
    let nm = key
        .near_miss(
            &bytes,
            name,
            index.as_deref().filter(|_| name != "data.sah"),
        )
        .ok_or("the key has no recipe")?;
    let layers: Vec<Step> = nm
        .layers
        .iter()
        .map(|l| Step {
            kind_words: l.kind_words.clone(),
            in_len: l.in_len,
            out_len: l.out_len,
            entropy: l.entropy,
            head: l.plain_head.map(hex::encode),
        })
        .collect();
    let mut words = Vec::new();
    for (i, l) in layers.iter().enumerate() {
        words.push(format!(
            "layer {}: {} — {} bytes in, {} out, entropy {:.2}{}",
            i + 1,
            l.kind_words,
            l.in_len,
            l.out_len,
            l.entropy,
            l.head
                .as_ref()
                .map_or(String::new(), |h| format!(", starts {h}"))
        ));
    }
    words.push(if nm.opened {
        "opened".into()
    } else {
        "did not open".into()
    });
    if let Some(f) = &nm.failing {
        words.push(format!(
            "fails at layer {} ({}): {}",
            f.layer, f.kind_words, f.reason
        ));
    }
    if let Some(s) = &nm.last_structured {
        words.push(format!(
            "last structured bytes after layer {}: {}",
            s.layer, s.why
        ));
    }
    for h in &nm.hints {
        let patch = h
            .suggested_patch
            .as_ref()
            .map_or(String::new(), |p| format!(" (patch: {p})"));
        words.push(format!("hint {}: {}{patch}", h.kind, h.message));
    }
    say(
        on[1],
        &Inspection {
            layers,
            near_miss: nm,
        },
        &words,
    )
}

/// `convert <layout.json | recipe.json> [--out FILE]`: an old layout (the Keys dialog's) as a recipe file; a recipe
/// file as the engine writes it.
pub(super) fn convert(args: &[String]) -> Result<(), String> {
    let (values, rest) = split_any(args, &["--out"])?;
    let [path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let bytes = read(Path::new(path))?;
    let doc = match RecipeDoc::from_json(&bytes) {
        Ok(doc) => doc,
        Err(as_recipe) => {
            let layout: Recipe = serde_json::from_slice(&bytes).map_err(|e| {
                format!("{path}: neither a recipe file ({as_recipe}) nor a layout ({e})")
            })?;
            layout
                .check()
                .map_err(|why| format!("{path}: the layout cannot be used: {why}"))?;
            RecipeDoc::single(layout)
        }
    };
    for note in doc.export_notes() {
        eprintln!("note: {}", clean(&note));
    }
    write_or_print(&doc.to_json()?, values[0].first())
}

/// `export <search-outcome.json> [--out FILE]`: the recipe `search` or `deep` found (their JSON output), as a recipe
/// file, with the role its key file fills.
pub(super) fn export(args: &[String]) -> Result<(), String> {
    let (values, rest) = split_any(args, &["--out"])?;
    let [path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let outcome: Outcome = serde_json::from_slice(&read(Path::new(path))?)
        .map_err(|e| format!("{path}: not a search's output: {e}"))?;
    let found = outcome
        .found
        .ok_or_else(|| format!("{path}: the search found no recipe"))?;
    eprintln!(
        "key file {} fills the role {}; label: {}",
        found.key_file + 1,
        clean(&found.role),
        found.label.words()
    );
    // A literal the search recovered (a repeating xor's pattern) is keystream, however short: said before it is written.
    for note in found.recipe.export_notes() {
        eprintln!("note: {}", clean(&note));
    }
    write_or_print(&found.recipe.to_json()?, values[0].first())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Imported {
    words: String,
    roles: Vec<String>,
    read_only: Option<String>,
    exposes_keys: bool,
    script_roles: Vec<(String, Vec<String>)>,
    reuses_nonce: bool,
    notes: Vec<String>,
    recipe: RecipeDoc,
}

/// `import <recipe.json> [--json]`: the recipe checked as the app's library takes it, and what its user should know
/// before using it (scripts, writes that combine a key with the data, notes).
pub(super) fn import(args: &[String]) -> Result<(), String> {
    let (args, on) = switches(args, &["--json"]);
    let [path] = &args[..] else {
        return Err(USAGE.into());
    };
    let doc = recipe(Path::new(path))?;
    let i = Imported {
        words: doc.words(),
        roles: doc.role_names(),
        read_only: doc.read_only_reason(),
        exposes_keys: doc.exposes_keys(),
        script_roles: doc.script_roles(),
        reuses_nonce: doc.reuses_nonce(),
        notes: doc.notes(),
        recipe: doc.clone(),
    };
    let mut words = vec![
        format!("reads: {}", i.words),
        format!("roles: {}", i.roles.join(", ")),
    ];
    words.push(match &i.read_only {
        None => "writable".into(),
        Some(why) => format!("read only: {why}"),
    });
    if i.exposes_keys {
        words.push("it combines a key with the data: it saves only with key writes allowed".into());
    }
    for (role, why) in &i.script_roles {
        words.push(format!(
            "scripts read role {role}: {} (off unless turned on)",
            why.join("; ")
        ));
    }
    if i.reuses_nonce {
        words.push(
            "it writes the same nonce or IV with every save, which weakens its encryption".into(),
        );
    }
    words.extend(i.notes.iter().map(|n| format!("note: {n}")));
    say(on[0], &i, &words)
}

/// The client of `args` (`<folder> --recipe ... --key ROLE=PATH ...`) opened with its keys, and its digests.
fn digests(
    args: &super::client::Args,
) -> Result<studio_formats::sah::encryption::owner::ClientDigests, String> {
    let sah = args.folder.join("data.sah");
    client_digests(&sah, &read(&sah)?, &args.keys)
}

/// `confirm <folder> --recipe FILE --key ROLE=PATH... --out FINGERPRINT [--profile FILE] [--scripts] [--key-writes]`:
/// the client opened with the recipe, hashed (its plain index and every entry), the fingerprint written to a new file,
/// and kept in the profile when one is given.
pub(super) fn confirm(raw: &[String]) -> Result<(), String> {
    let a = super::client::args(raw, &["--out", "--profile"])?;
    let out = a.out.clone().ok_or("confirm takes --out FILE")?;
    // The profile is read first, so one that does not read writes nothing.
    let held = match &a.profile {
        Some(p) => {
            Some(KeyProfile::from_json(&read(p)?).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        None => None,
    };
    let (index, entries, complete) = digests(&a)?;
    let fp = OwnerFingerprint {
        confirmed_at: super::client::now_stamp(),
        ..OwnerFingerprint::of(index, &entries, complete)
    };
    // The profile's new text is made before the fingerprint is written, so one that cannot take it writes nothing.
    let kept = match (&a.profile, held) {
        (Some(path), Some(held)) => {
            let kept = KeyProfile {
                owner_fingerprint: Some(fp.clone()),
                ..held
            };
            Some((path, kept.to_json()?))
        }
        _ => None,
    };
    write_or_print(&fp.to_json()?, Some(&out.display().to_string()))?;
    if let Some((path, text)) = kept {
        // A new temporary file of its own beside it, synced, then renamed over it: the profile is never left cut
        // short, and no other file is written over.
        studio_formats::archive::extract::write_atomically(path, text.as_bytes())
            .map_err(|e| e.to_string())?;
        println!("kept in the profile: {}", path.display());
    }
    println!(
        "{} entries hashed{}; label: {}",
        entries.len(),
        if complete { "" } else { " (the index only)" },
        fp.label(index, &entries).map_or("none", |v| v.words())
    );
    Ok(())
}

/// `label <folder> --recipe FILE --key ROLE=PATH... --fingerprint FILE`: the label a fingerprint (or a profile holding
/// one) gives the client opened with the recipe.
pub(super) fn label(raw: &[String]) -> Result<(), String> {
    let a = super::client::args(raw, &["--fingerprint"])?;
    let path = a
        .fingerprint
        .clone()
        .ok_or("label takes --fingerprint FILE")?;
    let bytes = read(&path)?;
    let fp = match OwnerFingerprint::from_json(&bytes) {
        Ok(fp) => fp,
        Err(why) => KeyProfile::from_json(&bytes)
            .ok()
            .and_then(|p| p.owner_fingerprint)
            .ok_or_else(|| format!("{}: {why}", path.display()))?,
    };
    let (index, entries, _) = digests(&a)?;
    let words = fp.label(index, &entries).map_or(
        "no label: the client is not the one confirmed (an index, an entry, a size or a hash differs)",
        |v| v.words(),
    );
    say(a.json, &words, &[words.to_string()])
}

/// `profile new <name> --out FILE [--key ROLE=PATH]... [--recipe PATH]...` | `profile check <file> [--json]`.
pub(super) fn profile(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("new") => {
            let (values, rest) = split_any(&args[1..], &["--out", "--key", "--recipe"])?;
            let [name] = &rest[..] else {
                return Err(USAGE.into());
            };
            let out = values[0].first().ok_or("profile new takes --out FILE")?;
            let mut p = KeyProfile::new(name);
            for k in &values[1] {
                let (role, path) = k.split_once('=').ok_or("--key takes ROLE=PATH")?;
                p.keys.push(KeyRef {
                    role: role.into(),
                    path: path.into(),
                });
            }
            p.recipes = values[2]
                .iter()
                .map(|path| RecipeRef { path: path.clone() })
                .collect();
            p.check()?;
            write_or_print(&p.to_json()?, Some(out))
        }
        Some("check") => {
            let (args, on) = switches(&args[1..], &["--json"]);
            let [path] = &args[..] else {
                return Err(USAGE.into());
            };
            let path = PathBuf::from(path);
            let p = KeyProfile::from_json(&read(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let base = path.parent().unwrap_or(Path::new("."));
            let mut words = vec![format!("profile {}", p.name)];
            for k in &p.keys {
                let at = base.join(&k.path);
                let state = if at.is_file() { "found" } else { "missing" };
                words.push(format!("key {}: {} ({state})", k.role, k.path));
            }
            for r in &p.recipes {
                let at = base.join(&r.path);
                let state = match read(&at).map(|b| RecipeDoc::from_json(&b)) {
                    Ok(Ok(_)) => "reads".to_string(),
                    Ok(Err(why)) => format!("does not read: {why}"),
                    Err(why) => why,
                };
                words.push(format!("recipe {}: {state}", r.path));
            }
            if p.owner_fingerprint.is_some() {
                words.push("holds a confirmed fingerprint".into());
            }
            say(on[0], &p, &words)
        }
        _ => Err(USAGE.into()),
    }
}
