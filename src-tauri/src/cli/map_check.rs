//! `--map-check <data.sah | data.spk | folder | file.wld> [ep6 | ep8]`: every `.wld` there, read by the client's own
//! rules and tried in memory, printed as JSON. Each map that reads gets two trials on a copy of its bytes: its first
//! place moved and moved back, and 400 buildings of a new file added, read again, and taken out. Both must leave the
//! copy byte for byte as the file. Nothing is written anywhere; the exit code is 1 when a map is refused or a trial fails.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Cell, Form, ground::add_places};

use super::map_cli::{MOST_MAP_BYTES, open, read_bounded};

pub const CHECK_ARG: &str = "--map-check";
pub const USAGE: &str =
    "data-studio.exe --map-check <data.sah | data.spk | folder | file.wld> [ep6 | ep8]";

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

/// What a start with `args` prints, and whether a map was refused or failed a trial; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != CHECK_ARG {
        return None;
    }
    let episode8 = match args.get(2).and_then(|a| a.to_str()) {
        None if args.len() == 2 => None,
        Some("ep6") if args.len() == 3 => Some(false),
        Some("ep8") if args.len() == 3 => Some(true),
        _ => return Some(Err(format!("usage: {USAGE}"))),
    };
    Some(check(Path::new(&args[1]), episode8))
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
fn file(path: &Path, episode8: Option<bool>) -> Map<String, Value> {
    match read_bounded(path) {
        Ok(bytes) => one(&bytes, episode8),
        Err(why) => refused(0, &why),
    }
}

fn check(path: &Path, episode8: Option<bool>) -> Result<(String, bool), String> {
    let mut files = Vec::new();
    if path.is_dir() {
        let mut paths = Vec::new();
        wld_files(path, 0, &mut paths)?;
        for (p, why) in paths {
            let report = why.map_or_else(|| file(&p, episode8), |why| refused(0, &why));
            files.push((p.to_string_lossy().into_owned(), report));
        }
    } else if is_wld(&path.to_string_lossy()) {
        files.push((path.to_string_lossy().into_owned(), file(path, episode8)));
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
                Ok(b) => one(&b, Some(episode8)),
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
        "note": "Every trial ran on a copy in memory; no file was written.",
        "files": files.into_iter().map(|(name, mut r)| {
            r.insert("file".to_owned(), name.into());
            Value::Object(r)
        }).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    Ok((text, refused_n + failed > 0))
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

/// One map's report: what it holds, and its trials.
fn one(bytes: &[u8], episode8: Option<bool>) -> Map<String, Value> {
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
    let trial = |r: Result<&'static str, String>| match r {
        Ok(words) => words.to_owned(),
        Err(why) => format!("failed: {why}"),
    };
    let Value::Object(m) = json!({
        "bytes": bytes.len(),
        "kind": if world.field { "field" } else { "dungeon" },
        "rule": if episode8 { "Episode 8" } else { "Episodes 4 to 6" },
        "extent": world.extent,
        // A field's water layout, a dungeon's own .dg.
        "layout": decode_ansi(if world.field { &world.water } else { &world.layout }),
        "places": places,
        "rows": rows,
        "trials": {
            "move": trial(moved(form, bytes, &map)),
            "add": trial(added(episode8, bytes, &map)),
        },
    }) else {
        unreachable!()
    };
    m
}

/// The first place of the first placement list that has one, moved one unit east: only its `x` changes. Moved back, the
/// copy is the file.
fn moved(form: Form, bytes: &[u8], map: &ww::Map) -> Result<&'static str, String> {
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
    let mut there = bytes.to_vec();
    there[at..at + 4].copy_from_slice(&east.to_le_bytes());
    if copy != there {
        return Err("the move changed bytes outside the place's x".to_owned());
    }
    set(&mut copy, &was)?;
    if copy != bytes {
        return Err("moved back, the map is not as it was".to_owned());
    }
    Ok(OK)
}

/// [`ADDED`] buildings of a new file added, read by the client's reader as they were given with every other list as
/// long as before; the file taken out, the copy is the map.
fn added(episode8: bool, bytes: &[u8], map: &ww::Map) -> Result<&'static str, String> {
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
    if copy != bytes {
        return Err("with the buildings taken out, the map is not as it was".to_owned());
    }
    Ok(OK)
}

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
        assert_eq!(map["trials"], json!({ "move": "ok", "add": "ok" }));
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
        assert_eq!(code(&dir.path().join("none.wld")), Some(1));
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
