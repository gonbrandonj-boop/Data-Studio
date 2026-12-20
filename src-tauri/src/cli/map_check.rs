//! `--map-check <data.sah | data.spk | folder | file.wld> [ep6 | ep8]`: every `.wld` there, read by the client's own
//! rules and tried, printed as JSON. Each map that reads gets three trials on a copy of its bytes: saved as it is and
//! read again by the client's reader; its first place moved and moved back; and 400 buildings of a new file added
//! and taken out. Every step of a trial is saved to a scratch file, flushed, and read again before it is checked, and
//! each trial must end byte for byte as the file. No file of the client is written: the scratch folder is the trials'
//! own, new under the system's temporary files, and is removed (one that could not be is named in the report). The
//! exit code is 1 when a map is refused or a trial fails.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Cell, Form, ground::add_places};

use super::map_cli::{MOST_MAP_BYTES, open, read_bounded};
use super::map_trials::{self, Client, water_users};
use super::source::{Source, client_of};

pub const CHECK_ARG: &str = "--map-check";
pub const USAGE: &str = "data-studio.exe --map-check | --inspect | --validate | --roundtrip | --test-structural | \
                         --test-edits | --test-terrain | --test-dungeon | --test-water <data.sah | data.spk | folder \
                         | file.wld> [ep6 | ep8]";

/// The trials of `--map-check`, by their names in the report.
const ALL: &[&str] = &["save", "move", "add"];
/// Every trial a map has, which `--test-all` runs (test_all.rs): those three, then the longer ones (map_trials.rs),
/// which run the editor's own edits and read the map's other files from its client.
pub(super) const EVERY: &[&str] = &["save", "move", "add", "edit", "terrain", "dungeon", "water"];
/// The trials that read other files of the map's client than the map.
const OF_THE_CLIENT: &[&str] = &["terrain", "dungeon", "water"];
/// The starts, each with the trials it runs on a map that reads. `--inspect` and `--validate` read and try nothing:
/// the report says what each map holds, and the exit code is 1 when one is refused.
const STARTS: &[(&str, &[&str])] = &[
    (CHECK_ARG, ALL),
    ("--inspect", &[]),
    ("--validate", &[]),
    ("--roundtrip", &["save"]),
    ("--test-structural", &["add"]),
    ("--test-edits", &["edit"]),
    ("--test-terrain", &["terrain"]),
    ("--test-dungeon", &["dungeon"]),
    ("--test-water", &["water"]),
];

/// The buildings the structural trial adds.
const ADDED: usize = 400;
/// The client's limit on all placements of a map (`world_write::add_place`).
const MOST_PLACES: usize = 100_000;
/// A file name no known client has, so the trial's name is a new one, after the list's last. A map that does hold it
/// fails the trial rather than passing it.
const TRIAL_FILE: &[u8] = b"studio-map-check.smod";
/// Folders are walked this deep: deeper ones are refused by name, so a hostile tree cannot use up the stack.
const MOST_DEPTH: usize = 64;
const OK: &str = "ok";

/// The trials' own folder, new and of this run alone: a save goes to a file there, is flushed, and is read again.
/// Removed by [`Scratch::finish`], or when dropped on an early return. With it, the trials this run makes.
pub(super) struct Scratch(PathBuf, &'static [&'static str]);

impl Scratch {
    /// A new folder in `base`, named by this process and the time: one that is there already is not taken.
    pub(super) fn under(base: &Path) -> Result<Self, String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let nanos = now.map_or(0, |d| d.as_nanos());
        let dir = base.join(format!(
            "data-studio-map-check-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir(&dir)
            .map_err(|e| format!("no scratch folder could be made in {}: {e}", base.display()))?;
        Ok(Self(dir, ALL))
    }

    /// `bytes` as a save leaves them: written, flushed, and read again from the file.
    pub(super) fn saved(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        use std::io::Write;
        let path = self.0.join("trial.wld");
        let save = || -> std::io::Result<Vec<u8>> {
            let mut file = std::fs::File::create(&path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::read(&path)
        };
        save().map_err(|e| format!("the scratch save failed: {e}"))
    }

    /// Where a file named `name` lies in the folder.
    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The folder removed; why not, with its place, when it could not be.
    pub(super) fn finish(mut self) -> Result<(), String> {
        let dir = std::mem::take(&mut self.0);
        std::fs::remove_dir_all(&dir).map_err(|e| {
            format!(
                "The scratch folder {} could not be removed: {e}.",
                dir.display()
            )
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // An early return: the report it would be said in is not made. Its own folder, made by `under`.
        if !self.0.as_os_str().is_empty() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// What a start with `args` prints, and whether a map was refused or failed a trial; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    let start = args.first()?.to_str()?;
    let trials = STARTS.iter().find(|(name, _)| *name == start)?.1;
    let episode8 = match args.get(2).and_then(|a| a.to_str()) {
        None if args.len() == 2 => None,
        Some("ep6") if args.len() == 3 => Some(false),
        Some("ep8") if args.len() == 3 => Some(true),
        _ => return Some(Err(format!("usage: {USAGE}"))),
    };
    Some(check_in(
        Path::new(&args[1]),
        episode8,
        &std::env::temp_dir(),
        trials,
    ))
}

/// The `.wld` files below `folder`, in name order, each with why it is not read (`None`: it is). A folder below it that
/// cannot be listed, or lies too deep, and a map that is a link are refused by name, and the walk goes on.
fn wld_files(
    folder: &Path,
    depth: usize,
    out: &mut Vec<(PathBuf, Option<String>)>,
) -> Result<(), String> {
    let cannot = |e| format!("{} cannot be read: {e}", folder.display());
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .map_err(cannot)?
        .collect::<Result<_, _>>()
        .map_err(cannot)?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let wld = is_wld(&path.to_string_lossy());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() && depth >= MOST_DEPTH => {
                out.push((path, Some("a folder this deep is not walked".to_owned())));
            }
            Ok(kind) if kind.is_dir() => {
                if let Err(why) = wld_files(&path, depth + 1, out) {
                    out.push((path, Some(why)));
                }
            }
            Ok(kind) if kind.is_file() && wld => out.push((path, None)),
            Ok(kind) if kind.is_file() => {}
            // A link is not followed, whatever its name: a folder linked into itself would never end.
            Ok(kind) if kind.is_symlink() => {
                out.push((path, Some("a link is not followed".to_owned())));
            }
            Ok(_) if wld => out.push((path, Some("not a file".to_owned()))),
            Ok(_) => {}
            Err(e) => out.push((path, Some(e.to_string()))),
        }
    }
    Ok(())
}

fn is_wld(name: &str) -> bool {
    let name = name.as_bytes();
    name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".wld")
}

/// The report of the map file `path`; one that cannot be read is refused in those words, and the others still run.
fn file(
    path: &Path,
    episode8: Option<bool>,
    scratch: &Scratch,
    client: Option<&Client<'_>>,
) -> Map<String, Value> {
    match read_bounded(path) {
        Ok(bytes) => one(&bytes, episode8, scratch, client),
        Err(why) => refused(0, &why),
    }
}

/// The client the maps at `path` are files of, opened once for the trials that read its other files, with its maps
/// by the water layout each names when the water trial runs. `None` when no trial of this start reads them, or, with
/// why, when a loose map's folder cannot be listed (its trials then say what they could not read, and the report's
/// note says why).
///
/// The number is how many of the client's maps could not be asked which water layout they name ([`water_users`]).
type Around = Option<(Source, HashMap<String, Vec<String>>, usize)>;

/// One map's client: the client, its water layouts' users and the map's name in it with the client's own slashes.
type Named<'a> = (&'a Source, &'a HashMap<String, Vec<String>>, String);

fn around(path: &Path, trials: &[&str]) -> Result<(Around, Option<String>), String> {
    if !trials.iter().any(|t| OF_THE_CLIENT.contains(t)) {
        return Ok((None, None));
    }
    let (source, why) = match !path.is_dir() && is_wld(&path.to_string_lossy()) {
        true => match client_of(path).map(|(root, _)| Source::folder(&root)) {
            Some(Ok(source)) => (Some(source), None),
            Some(Err(why)) => (None, Some(why)),
            None => (None, Some("the map lies in no folder".to_owned())),
        },
        false => (Some(Source::open(path)?), None),
    };
    let around = source.map(|source| {
        let (water, unasked) = match trials.contains(&"water") {
            true => water_users(&source),
            false => (HashMap::new(), 0),
        };
        (source, water, unasked)
    });
    Ok((around, why))
}

/// The path of the file `file` below the folder `root`, as a client names it.
fn below(root: &Path, file: &Path) -> String {
    let parts = file.strip_prefix(root).unwrap_or(file).components();
    let parts: Vec<_> = parts.map(|c| c.as_os_str().to_string_lossy()).collect();
    parts.join("\\")
}

/// [`report`], as the text a start prints.
fn check_in(
    path: &Path,
    episode8: Option<bool>,
    base: &Path,
    trials: &'static [&'static str],
) -> Result<(String, bool), String> {
    let (out, failed) = report(path, episode8, base, trials)?;
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    Ok((text, failed))
}

/// Every map at `path` read, and each that reads tried by `trials`, with the trials' scratch folder made in `base`.
pub(super) fn report(
    path: &Path,
    episode8: Option<bool>,
    base: &Path,
    trials: &'static [&'static str],
) -> Result<(Value, bool), String> {
    // A map file that is not there is a place that cannot be read, not a map that failed its trials.
    if !path.is_dir() && is_wld(&path.to_string_lossy()) {
        std::fs::metadata(path).map_err(|e| format!("{} cannot be read: {e}", path.display()))?;
    }
    let mut owned = Scratch::under(base)?;
    owned.1 = trials;
    let scratch = &owned;
    let (around, no_client) = around(path, trials)?;
    let client = |name: &'_ str| -> Option<Named<'_>> {
        (around.as_ref()).map(|(source, water, _)| (source, water, name.replace('/', "\\")))
    };
    // The client's own episode when the trials opened its archive, unless the start names one.
    let episode8 = episode8.or_else(|| around.as_ref().and_then(|(s, ..)| s.episode8()));
    let mut files = Vec::new();
    if path.is_dir() {
        let mut paths = Vec::new();
        wld_files(path, 0, &mut paths)?;
        for (p, why) in paths {
            let of = client(&below(path, &p));
            let of = of.as_ref().map(|(source, water, name)| Client {
                source,
                name,
                water,
            });
            let report = why.map_or_else(
                || file(&p, episode8, scratch, of.as_ref()),
                |why| refused(0, &why),
            );
            files.push((p.to_string_lossy().into_owned(), report));
        }
    } else if is_wld(&path.to_string_lossy()) {
        let of = client_of(path).and_then(|(_, name)| client(&name));
        let of = of.as_ref().map(|(source, water, name)| Client {
            source,
            name,
            water,
        });
        let report = file(path, episode8, scratch, of.as_ref());
        files.push((path.to_string_lossy().into_owned(), report));
    } else {
        let sah = crate::legacy::places::sah_of(path).map_err(|e| e.to_string())?;
        let pack = open(&sah)?;
        // The client's own episode, unless the start names one.
        let episode8 = episode8.unwrap_or(pack.client().index().version == 1);
        for i in 0..pack.entries().len() {
            let name = pack.display_name(i);
            if !is_wld(&name) || pack.is_shadowed(i) {
                continue;
            }
            let report = match pack.read_entry_prefix(i, MOST_MAP_BYTES as usize + 1) {
                Ok(b) if b.len() as u64 > MOST_MAP_BYTES => {
                    refused(b.len(), "larger than the studio reads")
                }
                Ok(b) => {
                    let of = client(&name);
                    let of = of.as_ref().map(|(source, water, name)| Client {
                        source,
                        name,
                        water,
                    });
                    one(&b, Some(episode8), scratch, of.as_ref())
                }
                Err(e) => refused(0, &e.to_string()),
            };
            files.push((name, report));
        }
    }
    if files.is_empty() {
        return Err(format!("{} holds no .wld", path.display()));
    }
    let count = |key: &str, want: &str| {
        (files.iter())
            .filter(|(_, r)| r.get(key).is_some_and(|v| v == want))
            .count()
    };
    // A scratch folder that stays is said in the report, with its place.
    let mut note = match trials.is_empty() {
        true => "The maps were read by the client's own rules; no trial was asked for, and no file was written.",
        false => {
            "Every map a trial saved was saved to a scratch file and read again; no file of the client was written."
        }
    }
    .to_owned();
    if let Err(left) = owned.finish() {
        note = format!("{note} {left}");
    }
    // How each trial ended, over all the maps: a trial that was skipped everywhere is seen here, not only map by map.
    let ended = |trial: &str, how: &str| {
        (files.iter())
            .filter_map(|(_, r)| r.get("trials")?.get(trial)?.as_str())
            .filter(|words| words.starts_with(how))
            .count()
    };
    let tally: Map<String, Value> = (trials.iter())
        .map(|t| {
            let (ok, skipped, failed) = (ended(t, "ok"), ended(t, "skipped"), ended(t, "failed"));
            let counts = json!({ "ok": ok, "skipped": skipped, "failed": failed });
            ((*t).to_owned(), counts)
        })
        .collect();
    // A start that asks for one trial and runs it on no map has tried nothing: it fails, in words.
    let idle = match trials {
        [only] if ended(only, "ok") + ended(only, "failed") == 0 => {
            note = format!(
                "{note} The {only} trial this start asks for ran on no map: each map says why it was skipped."
            );
            true
        }
        _ => false,
    };
    // What the trials read the maps' other files from, and what of it they could not list.
    if let Some((source, _, unasked)) = &around {
        if *unasked > 0 {
            note = format!(
                "{note} {unasked} of the client's maps could not be asked which water layout they name: the count of \
                 the other maps that name a layout leaves them out."
            );
        }
        note = format!(
            "{note} The maps' other files were read from {}.",
            source.shown()
        );
        if !source.skipped.is_empty() {
            let n = source.skipped.len();
            let first: Vec<&str> = source.skipped.iter().take(5).map(String::as_str).collect();
            note = format!(
                "{note} {n} of its folders or files were not listed: {}{}.",
                first.join("; "),
                if n > first.len() { "; ..." } else { "" }
            );
        }
    }
    if let Some(why) = &no_client {
        note = format!(
            "{note} The map's other files were not read: {why}. The trials that need them say so."
        );
    }
    let refused_n = files
        .iter()
        .filter(|(_, r)| r.contains_key("refused"))
        .count();
    let failed = files.iter().filter(|(_, r)| failed_trial(r)).count();
    let places: u64 = (files.iter())
        .filter_map(|(_, r)| r.get("places").and_then(Value::as_u64))
        .sum();
    let out = json!({
        "maps": files.len(),
        "fields": count("kind", "field"),
        "dungeons": count("kind", "dungeon"),
        "refused": refused_n,
        "failed": failed,
        "places": places,
        "trials": tally,
        "note": note,
        "files": files.into_iter().map(|(name, mut r)| {
            r.insert("file".to_owned(), name.into());
            Value::Object(r)
        }).collect::<Vec<_>>(),
    });
    Ok((out, idle || refused_n + failed > 0))
}

/// What `run` gives, or the words of the error it stopped with: one map the program stops on does not end the run
/// without a report.
pub(super) fn guarded<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).map_err(|stopped| {
        let said = (stopped.downcast_ref::<&str>().copied())
            .or_else(|| stopped.downcast_ref::<String>().map(String::as_str));
        format!(
            "the program stopped on it ({})",
            said.unwrap_or("with no words")
        )
    })
}

/// Whether a trial of the report `r` failed (`one` writes each as `ok`, `skipped: ...` or `failed: ...`).
fn failed_trial(r: &Map<String, Value>) -> bool {
    (r.get("trials").and_then(Value::as_object)).is_some_and(|t| {
        t.values()
            .any(|v| v.as_str().is_some_and(|s| s.starts_with("failed")))
    })
}

fn refused(bytes: usize, why: &str) -> Map<String, Value> {
    let Value::Object(m) = json!({ "bytes": bytes, "refused": why }) else {
        unreachable!()
    };
    m
}

/// One map's report: what it holds, and its trials. A map the program stops on is refused in those words.
fn one(
    bytes: &[u8],
    episode8: Option<bool>,
    scratch: &Scratch,
    client: Option<&Client<'_>>,
) -> Map<String, Value> {
    guarded(|| tried(bytes, episode8, scratch, client))
        .unwrap_or_else(|why| refused(bytes.len(), &why))
}

fn tried(
    bytes: &[u8],
    episode8: Option<bool>,
    scratch: &Scratch,
    client: Option<&Client<'_>>,
) -> Map<String, Value> {
    let episode8 = match ww::rule_for(bytes, episode8) {
        Ok(rule) => rule,
        // A loose file that both rules read: the start says which client it is of.
        Err(e) if episode8.is_none() && e.to_string().contains("is not known") => {
            let why = format!("{e} Name its episode after the path: ep6 or ep8.");
            return refused(bytes.len(), &why);
        }
        Err(e) => return refused(bytes.len(), &e.to_string()),
    };
    let form = Form::World { episode8 };
    let (world, map) = match (read_wld(bytes, episode8), ww::map(form, bytes)) {
        (Ok(w), Ok(m)) => (w, m),
        (Err(e), _) | (_, Err(e)) => return refused(bytes.len(), &e.to_string()),
    };
    let rows: Map<String, Value> = (map.lists.iter())
        .map(|l| (l.label.to_owned(), l.rows.len().into()))
        .collect();
    let places: usize = world.placements.iter().map(|l| l.rows.len()).sum();
    let trial = |r: Result<String, String>| match r {
        Ok(words) => words,
        Err(why) => format!("failed: {why}"),
    };
    let mut trials = Map::new();
    let mut tried = |name: &str, run: &dyn Fn() -> Result<String, String>| {
        if scratch.1.contains(&name) {
            trials.insert(name.to_owned(), trial(run()).into());
        }
    };
    tried("save", &|| {
        unedited(form, bytes, scratch).map(str::to_owned)
    });
    tried("move", &|| {
        moved(form, bytes, &map, scratch).map(str::to_owned)
    });
    tried("add", &|| {
        added(episode8, bytes, &map, scratch).map(str::to_owned)
    });
    tried("edit", &|| map_trials::edits(form, bytes, &map, scratch));
    tried("terrain", &|| {
        map_trials::terrain(form, bytes, client, scratch)
    });
    tried("dungeon", &|| map_trials::dungeon(form, bytes, client));
    tried("water", &|| map_trials::water(form, bytes, client, scratch));
    let Value::Object(m) = json!({
        "bytes": bytes.len(),
        "kind": if world.field { "field" } else { "dungeon" },
        "rule": if episode8 { "Episode 8" } else { "Episodes 4 to 6" },
        "extent": world.extent,
        // A field's water layout, a dungeon's own .dg.
        "layout": decode_ansi(if world.field { &world.water } else { &world.layout }),
        "places": places,
        "rows": rows,
        "trials": trials,
    }) else {
        unreachable!()
    };
    m
}

/// A save with nothing changed: the map's bytes saved and opened again. The client's reader takes the saved file, and
/// it is the file byte for byte. (The writer is tried by the other two trials: one that sets a value it already
/// holds returns before it writes.)
fn unedited(form: Form, bytes: &[u8], scratch: &Scratch) -> Result<&'static str, String> {
    let saved = scratch.saved(bytes)?;
    if let Form::World { episode8 } = form {
        read_wld(&saved, episode8).map_err(|e| e.to_string())?;
    }
    if saved != bytes {
        return Err("saved with nothing changed, the map is not as it was".to_owned());
    }
    Ok(OK)
}

/// The first place of the first placement list that has one, moved one unit east, saved and opened again: only its `x`
/// changed, and it reads as it was set. Moved back and saved, the map is the file.
fn moved(
    form: Form,
    bytes: &[u8],
    map: &ww::Map,
    scratch: &Scratch,
) -> Result<&'static str, String> {
    let Some(list) = (map.lists.iter()).find(|l| l.key.starts_with("place") && !l.rows.is_empty())
    else {
        return Ok("skipped: the map has no place");
    };
    let x = (list.columns.iter().find(|c| c.key == "x")).ok_or("the list has no x")?;
    let at = list.rows[0] + x.at;
    let Cell::Number(was) = ww::cell(bytes, list.rows[0], x) else {
        return Err("x is not a number".to_owned());
    };
    // So far out that one unit more is the same f32, a move would change nothing and prove nothing.
    let was_x: f32 = (was.parse()).map_err(|_| format!("the first place's x reads as {was}"))?;
    let Some(east) = Some(was_x + 1.0).filter(|v| v.is_finite() && *v != was_x) else {
        return Ok("skipped: the first place's x takes no step of one unit");
    };
    let mut copy = bytes.to_vec();
    let set = |copy: &mut Vec<u8>, text: &str| {
        ww::set_cells(form, copy, list.key, 0, &[("x", ww::Value::Number(text))])
            .map_err(|e| e.to_string())
    };
    set(&mut copy, &east.to_string())?;
    let mut copy = scratch.saved(&copy)?;
    let mut there = bytes.to_vec();
    there[at..at + 4].copy_from_slice(&east.to_le_bytes());
    if copy != there {
        return Err("the move changed bytes outside the place's x".to_owned());
    }
    // Opened again by the reader, the place is where it was put.
    let again = ww::map(form, &copy).map_err(|e| e.to_string())?;
    let row = (again.lists.iter().find(|l| l.key == list.key)).and_then(|l| l.rows.first());
    if row.map(|&r| ww::cell(&copy, r, x)) != Some(Cell::Number(east.to_string())) {
        return Err("opened again, the place is not where it was put".to_owned());
    }
    set(&mut copy, &was)?;
    let copy = scratch.saved(&copy)?;
    if copy != bytes {
        return Err("moved back, the map is not as it was".to_owned());
    }
    Ok(OK)
}

/// [`ADDED`] buildings of a new file added, saved and opened again: the client's reader gives them as they were given,
/// with every other list as long as before. The file taken out and the map saved again, it is the file.
fn added(
    episode8: bool,
    bytes: &[u8],
    map: &ww::Map,
    scratch: &Scratch,
) -> Result<&'static str, String> {
    // Counted as the writer counts them (`add_place`): every row of the placement lists.
    let places = |m: &ww::Map| -> usize {
        (m.lists.iter().filter(|l| l.key.starts_with("place")))
            .map(|l| l.rows.len())
            .sum()
    };
    if places(map) + ADDED > MOST_PLACES {
        return Ok("skipped: the map has no room for 400 more places");
    }
    let form = Form::World { episode8 };
    let given: Vec<[f32; 9]> = (0..ADDED)
        .map(|i| [i as f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0])
        .collect();
    let mut copy = bytes.to_vec();
    add_places(episode8, &mut copy, "place0", TRIAL_FILE, &given).map_err(|e| e.to_string())?;
    let mut copy = scratch.saved(&copy)?;
    let world = read_wld(&copy, episode8).map_err(|e| e.to_string())?;
    let buildings = world.placements.first().ok_or("no building list")?;
    let index = (buildings.names.len().checked_sub(1)).ok_or("no building file")?;
    if buildings.names[index] != TRIAL_FILE {
        return Err("the new file is not the list's last name".to_owned());
    }
    let new = (buildings.rows.len().checked_sub(ADDED)).ok_or("fewer buildings than were added")?;
    for (i, (row, want)) in buildings.rows[new..].iter().zip(&given).enumerate() {
        let p = &row.placement;
        let got = [
            p.position.x,
            p.position.y,
            p.position.z,
            p.forward.x,
            p.forward.y,
            p.forward.z,
            p.up.x,
            p.up.y,
            p.up.z,
        ];
        if row.index as usize != index || got != *want {
            return Err(format!("added building {} reads back changed", i + 1));
        }
    }
    let after = ww::map(form, &copy).map_err(|e| e.to_string())?;
    if after.lists.len() != map.lists.len() {
        return Err("the map has other lists than before".to_owned());
    }
    for (was, now) in map.lists.iter().zip(&after.lists) {
        let grown = if was.key == "place0" { ADDED } else { 0 };
        if now.rows.len() != was.rows.len() + grown {
            return Err(format!("{} changed length", was.label));
        }
    }
    ww::delete_file(episode8, &mut copy, "place0", index).map_err(|e| e.to_string())?;
    let copy = scratch.saved(&copy)?;
    if copy != bytes {
        return Err("with the buildings taken out, the map is not as it was".to_owned());
    }
    Ok(OK)
}

#[cfg(test)]
#[path = "map_trials_tests.rs"]
mod trials_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::legacy::map_edit_tests::field;

    fn start(args: &[&str]) -> Option<Result<(String, bool), String>> {
        run(&args.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn a_folders_maps_are_read_and_tried_and_a_broken_one_fails_the_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("world")).unwrap();
        let good = dir.path().join("world").join("0.WLD");
        std::fs::write(&good, field(false)).unwrap();
        let at = dir.path().to_str().unwrap();
        // Both rules read this small field, so with no episode named it is refused, and the refusal says what to name.
        let (text, failed) = start(&["--map-check", at]).unwrap().unwrap();
        assert!(failed && text.contains("ep6 or ep8"), "{text}");
        let (text, failed) = start(&["--map-check", at, "ep6"]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed, "{text}");
        assert_eq!(
            (&v["maps"], &v["fields"], &v["dungeons"]),
            (&json!(1), &json!(1), &json!(0))
        );
        let map = &v["files"][0];
        assert_eq!(map["rule"], "Episodes 4 to 6");
        assert_eq!(map["places"], 1);
        assert_eq!(
            map["trials"],
            json!({ "save": "ok", "move": "ok", "add": "ok" })
        );
        // The trials wrote nothing.
        assert_eq!(std::fs::read(&good).unwrap(), field(false));

        // A map cut short is refused in the reader's words, and the start fails.
        let short = &field(false)[..40];
        std::fs::write(dir.path().join("1.wld"), short).unwrap();
        let (text, failed) = start(&["--map-check", at, "ep6"]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed, "{text}");
        assert_eq!((&v["maps"], &v["refused"]), (&json!(2), &json!(1)));
    }

    #[test]
    fn one_file_is_read_by_the_rule_the_start_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("7.wld");
        std::fs::write(&path, field(true)).unwrap();
        let at = path.to_str().unwrap();
        let (text, failed) = start(&["--map-check", at, "ep8"]).unwrap().unwrap();
        assert!(!failed && text.contains("Episode 8"), "{text}");
        // Episodes 4 to 6's rule does not read an Episode 8 map: refused, never read by the other rule.
        let (text, failed) = start(&["--map-check", at, "ep6"]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let why = v["files"][0]["refused"].as_str().unwrap();
        assert!(
            failed && v["refused"] == 1 && why.contains("Episodes 4 to 6's rule"),
            "{text}"
        );
    }

    #[test]
    fn a_folder_too_deep_is_refused_by_name_and_not_walked() {
        let dir = tempfile::tempdir().unwrap();
        let deep = (0..MOST_DEPTH + 2).fold(dir.path().to_owned(), |at, _| at.join("d"));
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("0.wld"), field(false)).unwrap();
        let (text, failed) = start(&["--map-check", dir.path().to_str().unwrap(), "ep6"])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed, "{text}");
        assert_eq!(
            (&v["maps"], &v["refused"], &v["places"]),
            (&json!(1), &json!(1), &json!(0))
        );
        assert_eq!(v["files"][0]["refused"], "a folder this deep is not walked");
    }

    #[test]
    fn a_name_of_wide_characters_is_no_map_and_a_broken_map_is_refused_alone() {
        assert!(is_wld("7.WLD") && is_wld("\u{20ac}.wld"));
        assert!(!is_wld("\u{20ac}\u{20ac}") && !is_wld("wld") && !is_wld("\u{d55c}\u{ae00}"));
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("\u{20ac}\u{20ac}"), b"x").unwrap();
        std::fs::write(dir.path().join("0.wld"), field(false)).unwrap();
        // A folder named as a map is walked, not read; a map that is no map is refused, and the good one still runs.
        std::fs::create_dir(dir.path().join("in.wld")).unwrap();
        std::fs::write(dir.path().join("in.wld").join("1.wld"), b"FLD").unwrap();
        let (text, failed) = start(&["--map-check", dir.path().to_str().unwrap(), "ep6"])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed, "{text}");
        assert_eq!(
            (&v["maps"], &v["fields"], &v["refused"]),
            (&json!(2), &json!(1), &json!(1))
        );
    }

    #[test]
    fn a_failed_trial_is_counted_and_a_refused_map_is_exit_code_one() {
        let report = |trials: Value| {
            let Value::Object(m) = json!({ "trials": trials }) else {
                unreachable!()
            };
            m
        };
        assert!(failed_trial(&report(
            json!({ "move": "ok", "add": "failed: changed" })
        )));
        assert!(!failed_trial(&report(
            json!({ "move": "skipped: the map has no place", "add": "ok" })
        )));
        assert!(!failed_trial(&refused(3, "failed to read")));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("0.wld");
        std::fs::write(&path, field(false)).unwrap();
        let code =
            |file: &Path| super::super::command(vec![CHECK_ARG.into(), file.into(), "ep6".into()]);
        assert_eq!(code(&path), Some(0));
        std::fs::write(&path, b"FLD").unwrap();
        assert_eq!(code(&path), Some(1));
        // A map that is not there is a place that cannot be read: the code of wrong arguments, not of a failed trial.
        assert_eq!(code(&dir.path().join("none.wld")), Some(2));
    }

    #[test]
    fn the_trials_are_counted_over_all_maps_and_a_start_whose_one_trial_ran_on_no_map_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("0.wld");
        std::fs::write(&path, field(false)).unwrap();
        let run = |arg: &str| {
            let (text, failed) = start(&[arg, path.to_str().unwrap(), "ep6"])
                .unwrap()
                .unwrap();
            (serde_json::from_str::<Value>(&text).unwrap(), failed)
        };
        let (v, failed) = run("--map-check");
        assert!(!failed, "{v}");
        let once = json!({ "ok": 1, "skipped": 0, "failed": 0 });
        assert_eq!(
            v["trials"],
            json!({ "save": once, "move": once, "add": once })
        );
        // A field has no dungeon layout: the one trial asked for is skipped on the one map, and that is no pass.
        let (v, failed) = run("--test-dungeon");
        assert!(failed, "{v}");
        assert_eq!(
            v["trials"],
            json!({ "dungeon": { "ok": 0, "skipped": 1, "failed": 0 } })
        );
        let note = v["note"].as_str().unwrap();
        assert!(
            note.contains("The dungeon trial this start asks for ran on no map"),
            "{note}"
        );
        // No trial asked for: the note claims none.
        let (v, failed) = run("--validate");
        assert!(!failed, "{v}");
        assert_eq!(v["trials"], json!({}));
        assert!(
            v["note"]
                .as_str()
                .unwrap()
                .contains("no trial was asked for"),
            "{v}"
        );
    }

    #[test]
    fn a_map_the_program_stops_on_is_refused_in_words_and_the_run_goes_on() {
        assert_eq!(guarded(|| 3), Ok(3));
        let why = guarded(|| -> u8 { panic!("index 9 of 2") }).unwrap_err();
        assert_eq!(why, "the program stopped on it (index 9 of 2)");
        let n = 4;
        let why = guarded(|| -> u8 { panic!("index {n}") }).unwrap_err();
        assert_eq!(why, "the program stopped on it (index 4)");
    }

    #[test]
    fn a_map_that_reads_and_fails_a_trial_is_counted_failed_and_fails_the_start() {
        // A map whose own building is the trial's file: taking the trial's file out takes that building too.
        let mut map = field(false);
        let at = map.windows(10).position(|w| w == b"house.smod").unwrap();
        map[at..at + TRIAL_FILE.len()].copy_from_slice(TRIAL_FILE);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("0.wld");
        std::fs::write(&path, &map).unwrap();
        let (text, failed) = start(&["--map-check", path.to_str().unwrap(), "ep6"])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed, "{text}");
        assert_eq!(
            (&v["refused"], &v["failed"]),
            (&json!(0), &json!(1)),
            "{text}"
        );
        assert_eq!(v["files"][0]["trials"]["move"], "ok");
        let why = "failed: with the buildings taken out, the map is not as it was";
        assert_eq!(v["files"][0]["trials"]["add"], why, "{text}");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            map,
            "a failed trial wrote nothing"
        );
    }

    #[test]
    fn a_trials_save_is_on_the_disk_in_a_folder_of_its_own_that_goes_with_it() {
        let base = tempfile::tempdir().unwrap();
        let left = || std::fs::read_dir(base.path()).unwrap().count();
        let scratch = Scratch::under(base.path()).unwrap();
        let dir = scratch.0.clone();
        assert!(dir.starts_with(base.path()) && dir.is_dir());
        assert_eq!(scratch.saved(b"FLD\0map").unwrap(), b"FLD\0map");
        assert_eq!(std::fs::read(dir.join("trial.wld")).unwrap(), b"FLD\0map");
        // The next save takes the file's place: nothing of the one before is left.
        assert_eq!(scratch.saved(b"x").unwrap(), b"x");
        scratch.finish().unwrap();
        assert!(
            !dir.exists() && left() == 0,
            "the scratch folder goes with the run"
        );
        // A whole check in a folder that is watched: its three trials run, and it leaves nothing there.
        let maps = tempfile::tempdir().unwrap();
        let map = maps.path().join("0.wld");
        std::fs::write(&map, field(false)).unwrap();
        let (text, failed) = check_in(&map, Some(false), base.path(), ALL).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed, "{text}");
        assert_eq!(
            v["files"][0]["trials"],
            json!({ "save": "ok", "move": "ok", "add": "ok" })
        );
        assert!(!v["note"].as_str().unwrap().contains("could not be removed"));
        assert_eq!(left(), 0, "nothing is left in the scratch folder's place");
        // The named starts run their own trials: none, the unchanged save alone, the added buildings alone.
        for (start, ran) in [
            ("--inspect", json!({})),
            ("--validate", json!({})),
            ("--roundtrip", json!({ "save": "ok" })),
            ("--test-structural", json!({ "add": "ok" })),
        ] {
            let trials = STARTS.iter().find(|(name, _)| *name == start).unwrap().1;
            let (text, failed) = check_in(&map, Some(false), base.path(), trials).unwrap();
            let v: Value = serde_json::from_str(&text).unwrap();
            assert_eq!((&v["files"][0]["trials"], failed), (&ran, false), "{start}");
            assert_eq!(v["files"][0]["kind"], "field");
        }
        assert_eq!(left(), 0);
        assert_eq!(
            std::fs::read(&map).unwrap(),
            field(false),
            "the map itself is never written"
        );
        // No folder to save in: the check says so and tries nothing in memory instead.
        let none = base.path().join("not there");
        let why = check_in(&map, Some(false), &none, ALL).unwrap_err();
        assert!(why.contains("no scratch folder could be made"), "{why}");
        // A save that cannot be made fails the trial in words.
        let gone = Scratch::under(base.path()).unwrap();
        std::fs::remove_dir_all(&gone.0).unwrap();
        let why = gone.saved(b"x").unwrap_err();
        assert!(why.starts_with("the scratch save failed"), "{why}");
    }

    #[test]
    fn wrong_arguments_are_refused_and_other_starts_pass() {
        assert!(start(&["--map-check"]).unwrap().is_err());
        assert!(start(&["--map-check", "a", "ep7"]).unwrap().is_err());
        assert!(start(&["--map-check", "a", "ep8", "x"]).unwrap().is_err());
        assert!(start(&["--map-read", "a", "b"]).is_none());
        let empty = tempfile::tempdir().unwrap();
        let why = start(&["--map-check", empty.path().to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("holds no .wld"), "{why}");
    }
}
