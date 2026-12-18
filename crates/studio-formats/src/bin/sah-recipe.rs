//! `sah-recipe`: recipes for encrypted data.sah files, from a console. It names keys by path only and never prints
//! their bytes.
//!
//! ```text
//! sah-recipe test <recipe.json> <data.sah> [--role NAME=PATH]... [--scripts] [--key-writes]
//!                                                                  open with a recipe file, write back, reopen;
//!                                                                  --scripts runs its script layers (off unless given);
//!                                                                  --key-writes lets a recipe that combines its key
//!                                                                  with the data save (a weak format)
//! sah-recipe detect <data.sah> --key PATH...                       find the recipe by itself; print it as a recipe file
//! sah-recipe search <data.sah> --key PATH... [--saf PATH]         the quick structured search alone; JSON: the recipe
//!                                                                  found, its label and key role, or the near misses
//! sah-recipe deep <data.sah> --key PATH... [--saf PATH] [--checkpoint PATH]
//!                                                                  the deep search, resumable from its checkpoint
//! sah-recipe hints <data.sah> [--plain <plain data.sah>]           what its bytes say; with its plain form, the keystream
//! sah-recipe check <recipe.json>                                   whether a recipe file reads
//! sah-recipe open <folder> [--recipe FILE]... [--key ROLE=PATH | --key PATH]... [--scripts] [--key-writes] [--json]
//!                                                                  a whole client through its recipes: label, entries
//! sah-recipe extract <folder> ... --out DIR                        each entry's plain bytes under a new folder
//! sah-recipe save <folder> ... --out DIR [--edit ENTRY=FILE]...    saved into a copy, never in place; reopened
//! sah-recipe compare <folder> ... --reference DIR                  entries and plain index against a plain client
//! sah-recipe inspect <recipe.json> <file> [--role NAME=PATH]... [--scripts] [--json]
//!                                                                  its open layer by layer, why it fails, hints
//! sah-recipe convert <layout.json | recipe.json> [--out FILE]      an old layout as a recipe file
//! sah-recipe export <search-outcome.json> [--out FILE]             the recipe a search found, as a recipe file
//! sah-recipe import <recipe.json> [--json]                         checked as the app's library takes it
//! sah-recipe confirm <folder> --recipe FILE --key ROLE=PATH... --out FILE [--profile FILE]
//!                                                                  a fingerprint of a client that opened right
//! sah-recipe label <folder> --recipe FILE --key ROLE=PATH... --fingerprint FILE
//!                                                                  the label that fingerprint gives it
//! sah-recipe profile new <name> --out FILE [--key ROLE=PATH]... [--recipe PATH]... | profile check <file> [--json]
//!                                                                  key profiles: key files by path only
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

#[path = "sah_recipe/client.rs"]
mod client;
#[path = "sah_recipe/owner.rs"]
mod owner;

use studio_formats::sah::encryption::doc::RecipeDoc;
use studio_formats::sah::encryption::help;
use studio_formats::sah::{Protection, Sah, SahKey, envelope};

const USAGE: &str = "usage: sah-recipe test <recipe.json> <data.sah> [--role NAME=PATH]... [--scripts] (runs its script layers) [--key-writes] (lets a recipe that combines its key with the data save) | detect <data.sah> --key PATH... | search <data.sah> --key PATH... [--saf PATH] [--budget SECS] [--threads N] [--profile] | deep <data.sah> --key PATH... [--saf PATH] [--checkpoint PATH] [--budget SECS] [--threads N] [--max-units N] [--profile] (Ctrl-C stops either; deep saves its place) | hints <data.sah> [--plain PATH] | check <recipe.json> | open <folder> [--recipe FILE]... [--key ROLE=PATH | --key PATH]... [--scripts] [--key-writes] [--json] | extract <folder> ... --out DIR | save <folder> ... --out DIR [--edit ENTRY=FILE]... | compare <folder> ... --reference DIR (Ctrl-C stops these at the next read) | inspect <recipe.json> <file> [--role NAME=PATH]... [--scripts] [--json] | convert <layout.json|recipe.json> [--out FILE] | export <search-outcome.json> [--out FILE] | import <recipe.json> [--json] | confirm <folder> --recipe FILE --key ROLE=PATH... --out FILE [--profile FILE] | label <folder> --recipe FILE --key ROLE=PATH... --fingerprint FILE [--json] | profile new <name> --out FILE [--key ROLE=PATH]... [--recipe PATH]... | profile check <file> [--json]";
/// The largest file read: an index is far smaller.
const MAX_READ: u64 = 64 << 20;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The jailed script host child (this exe again) and the profile cleanup, before anything else.
    match args.as_slice() {
        [arg] if arg == studio_script::HOST_ARG => std::process::exit(studio_script::host_main()),
        [arg] if arg == studio_script::CLEANUP_ARG => {
            if let Err(e) = studio_script::cleanup() {
                eprintln!(
                    "sah-recipe: the script host's AppContainer profile was not removed: {e}"
                );
            }
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    // Scripts run only in the jailed child; if it cannot be prepared, each script fails with the reason.
    match std::env::current_exe() {
        Ok(exe) => {
            if let Err(e) = studio_script::isolate_with(exe) {
                eprintln!(
                    "sah-recipe: scripts will not run: {}",
                    clean(&e.to_string())
                );
            }
        }
        Err(e) => {
            studio_script::set_isolation(studio_script::Isolation::Child(
                studio_script::HostOptions::new(""),
            ));
            eprintln!("sah-recipe: scripts will not run: {e}");
        }
    }
    let result = match args.first().map(String::as_str) {
        Some("test") => test(&args[1..]),
        Some("detect") => detect(&args[1..]),
        Some("search") => search(&args[1..], false),
        Some("deep") => search(&args[1..], true),
        Some("hints") => hints(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("open") => client::open(&args[1..]),
        Some("extract") => client::extract(&args[1..]),
        Some("save") => client::save(&args[1..]),
        Some("compare") => client::compare(&args[1..]),
        Some("inspect") => owner::inspect(&args[1..]),
        Some("convert") => owner::convert(&args[1..]),
        Some("export") => owner::export(&args[1..]),
        Some("import") => owner::import(&args[1..]),
        Some("confirm") => owner::confirm(&args[1..]),
        Some("label") => owner::label(&args[1..]),
        Some("profile") => owner::profile(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("sah-recipe: {}", clean(&why));
            ExitCode::from(2)
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    if len > MAX_READ {
        return Err(format!("{}: over 64 MiB", path.display()));
    }
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The values after each `flag`, and the arguments that are no flag's.
fn split(args: &[String], flag: &str) -> Result<(Vec<String>, Vec<String>), String> {
    split_any(args, &[flag]).map(|(mut v, rest)| (v.remove(0), rest))
}

/// The values after each of `flags` (one list per flag), and the arguments that are no flag's.
fn split_any(args: &[String], flags: &[&str]) -> Result<(Vec<Vec<String>>, Vec<String>), String> {
    let (mut values, mut rest) = (vec![Vec::new(); flags.len()], Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(i) = flags.iter().position(|f| f == a) {
            values[i].push(it.next().ok_or(format!("{a} takes a value"))?.clone());
        } else if a.starts_with("--") {
            return Err(format!("unknown option {a}\n{USAGE}"));
        } else {
            rest.push(a.clone());
        }
    }
    Ok((values, rest))
}

/// `text` with no control character: a recipe's names and words are printed, never let move the cursor or recolour
/// the console.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() && c != '\n' { '?' } else { c })
        .collect()
}

fn recipe(path: &Path) -> Result<RecipeDoc, String> {
    RecipeDoc::from_json(&read(path)?).map_err(|why| format!("{}: {why}", path.display()))
}

fn check(args: &[String]) -> Result<(), String> {
    let [path] = args else {
        return Err(USAGE.into());
    };
    let doc = recipe(Path::new(path))?;
    println!("reads: {}", clean(&doc.words()));
    println!("roles: {}", clean(&doc.role_names().join(", ")));
    match doc.read_only_reason() {
        None => println!("writable"),
        Some(why) => println!("read only: {}", clean(&why)),
    }
    if doc.reuses_nonce() {
        println!(
            "note: it writes the same nonce or IV with every save, which weakens its encryption"
        );
    }
    for note in doc.notes() {
        println!("note: {}", clean(&note));
    }
    Ok(())
}

/// The index opened with `keys`, written back and reopened: its words, how long each took.
fn open_and_write_back(bytes: &[u8], keys: &[SahKey]) -> Result<(), String> {
    let t = Instant::now();
    let sah = Sah::parse_with_keys(bytes, keys).map_err(|e| e.to_string())?;
    let opened = t.elapsed();
    let how = match &sah.protection {
        Some(Protection::Layered(l)) => format!("a recipe file ({})", clean(&l.words())),
        Some(Protection::Encrypted(e)) => format!("encrypted ({})", e.words()),
        Some(Protection::Scrambled(_)) => "scrambled counts".into(),
        None => "plain".into(),
    };
    println!(
        "opened in {:.1} ms: {how}, {} files",
        opened.as_secs_f64() * 1000.0,
        sah.files().len()
    );
    if sah.reuses_nonce() {
        println!(
            "note: it writes the same nonce or IV with every save, which weakens its encryption"
        );
    }
    match sah.to_bytes_noting() {
        Ok((written, warnings)) => {
            for w in warnings {
                println!("note: {w}");
            }
            let again = sah
                .reparse(&written)
                .map_err(|e| format!("written back, it did not reopen: {e}"))?;
            if again != sah {
                return Err("written back, it reopened as another index".into());
            }
            println!("written back and reopened: the same index");
        }
        // Read only is an answer; any other failure to write back is the test failing.
        Err(e) if sah.read_only_reason().is_some() => {
            println!("read only, not written back: {}", clean(&e.to_string()));
        }
        Err(e) => return Err(format!("not written back: {}", clean(&e.to_string()))),
    }
    if let Some(Protection::Encrypted(e)) = &sah.protection {
        println!(
            "as a recipe file:\n{}",
            RecipeDoc::single(e.recipe.clone()).to_json()?
        );
    }
    Ok(())
}

fn test(args: &[String]) -> Result<(), String> {
    // Scripts stay off unless the owner says so here.
    let scripts = args.iter().any(|a| a == "--scripts");
    let key_writes = args.iter().any(|a| a == "--key-writes");
    let args: Vec<String> = args
        .iter()
        .filter(|a| *a != "--scripts" && *a != "--key-writes")
        .cloned()
        .collect();
    let (roles, rest) = split(&args, "--role")?;
    let [recipe_path, sah_path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let doc = recipe(Path::new(recipe_path))?;
    // Key files are wiped when dropped, however this ends.
    let mut files: Vec<(String, zeroize::Zeroizing<Vec<u8>>)> = Vec::new();
    for r in &roles {
        let (name, path) = r.split_once('=').ok_or("--role takes NAME=PATH")?;
        files.push((
            name.to_string(),
            zeroize::Zeroizing::new(read(Path::new(path))?),
        ));
    }
    let copies = files.iter().map(|(n, b)| (n.clone(), b.to_vec())).collect();
    let key = SahKey::with_recipe(doc, copies)
        .map_err(|e| e.to_string())?
        .with_scripts(scripts)
        .with_key_writes(key_writes);
    open_and_write_back(&read(Path::new(sah_path))?, &[key])
}

fn detect(args: &[String]) -> Result<(), String> {
    let (paths, rest) = split(args, "--key")?;
    let [sah_path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let keys = paths
        .iter()
        .map(|p| envelope::read_key_file(&PathBuf::from(p)).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    open_and_write_back(&read(Path::new(sah_path))?, &keys)
}

/// The structured search alone (quick, or deep and resumable), its outcome as JSON: never a key's bytes, only its
/// role and the key file's place among those given.
fn search(args: &[String], deep: bool) -> Result<(), String> {
    use studio_formats::sah::encryption::detect::{
        DEEP_BUDGET, Options, QUICK_BUDGET, detect_index,
    };
    // --profile: where the search's time went, in its stats.
    let profile = args.iter().any(|a| a == "--profile");
    let args: Vec<String> = args.iter().filter(|a| *a != "--profile").cloned().collect();
    let (values, rest) = split_any(
        &args,
        &[
            "--key",
            "--saf",
            "--checkpoint",
            "--budget",
            "--threads",
            "--max-units",
        ],
    )?;
    let [sah_path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let mut keys = Vec::new();
    for p in &values[0] {
        let bytes = zeroize::Zeroizing::new(read(Path::new(p))?);
        if bytes.is_empty() || bytes.len() > 4096 {
            return Err(format!("{p}: a key file holds 1 to 4096 bytes"));
        }
        keys.push(bytes);
    }
    if keys.is_empty() {
        return Err(USAGE.into());
    }
    let saf_len = match values[1].first() {
        Some(p) => Some(std::fs::metadata(p).map_err(|e| format!("{p}: {e}"))?.len()),
        None => None,
    };
    let budget = match values[3].first() {
        Some(v) => std::time::Duration::from_secs(
            v.parse()
                .map_err(|_| format!("--budget {v}: a whole number of seconds"))?,
        ),
        None if deep => DEEP_BUDGET,
        None => QUICK_BUDGET,
    };
    let threads = match values[4].first() {
        Some(v) => v
            .parse()
            .map_err(|_| format!("--threads {v}: a whole number"))?,
        None => 0,
    };
    // --max-units: a fixed slice of the work, to time it.
    let max_units = match values[5].first() {
        Some(v) => Some(
            v.parse()
                .map_err(|_| format!("--max-units {v}: a whole number"))?,
        ),
        None => None,
    };
    let options = Options {
        deep,
        max_units,
        budget,
        threads,
        profile,
        checkpoint: values[2].first().map(PathBuf::from),
        ..Options::default()
    };
    // Ctrl-C ends the search at its next step (a deep one saves its place) and prints what it has.
    let cancel = std::sync::Arc::clone(&options.cancel);
    ctrlc::set_handler(move || cancel.store(true, std::sync::atomic::Ordering::Relaxed))
        .map_err(|e| format!("Ctrl-C cannot be caught: {e}"))?;
    let outcome = detect_index(&read(Path::new(sah_path))?, &keys, saf_len, &options)?;
    let json = serde_json::to_string_pretty(&outcome).map_err(|e| e.to_string())?;
    println!("{}", clean(&json));
    Ok(())
}

fn hints(args: &[String]) -> Result<(), String> {
    let (plain, rest) = split(args, "--plain")?;
    let [sah_path] = &rest[..] else {
        return Err(USAGE.into());
    };
    let file = read(Path::new(sah_path))?;
    for w in help::hints(&file).words {
        println!("{w}");
    }
    if let Some(p) = plain.first() {
        match help::compare(&file, &read(Path::new(p))?) {
            Some(c) => c.words.iter().for_each(|w| println!("{w}")),
            None => println!("its plain form is too short to compare"),
        }
    }
    Ok(())
}
