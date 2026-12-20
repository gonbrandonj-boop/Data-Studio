//! `--benchmark <file.wld | data.sah | folder> [ep6 | ep8]`: how long the editor's own reading and editing of a map
//! takes as the map grows, printed as JSON. The map (of a client or a folder: the one with the most places) is timed
//! as it is, and then filled with buildings of a new file to 10,000, 50,000 and 100,000 places, the most a client
//! reads. At each size: the client's reader, the editor's lists, one place moved, one added and one taken out through
//! the editor's own edits (with the proof a save runs), and a save to a scratch file read back. Each time is the middle
//! of three runs on this machine. Every size is checked as well as timed: it reads with the places it was given, a
//! map that is full refuses one more, and with the buildings taken out again it is the file byte for byte. No file of
//! the client is written. The exit code is 1 when a check fails.

use std::path::Path;
use std::time::Instant;

use serde_json::{Map, Value, json};
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Form, ground::add_places};

use super::map_check::{Scratch, guarded};
use super::map_cli::MOST_MAP_BYTES;
use super::source::Files;
use crate::legacy::map_edit::{Op, applied};

pub const ARG: &str = "--benchmark";
pub const USAGE: &str = "data-studio.exe --benchmark <file.wld | data.sah | folder> [ep6 | ep8]";

/// The sizes a map is filled to. The last is the client's limit on all placements of a map.
const SIZES: [usize; 3] = [10_000, 50_000, 100_000];
const MOST_PLACES: usize = 100_000;
/// A file name no known client has: the buildings a size is filled with are of it, and go with it.
const TRIAL_FILE: &[u8] = b"studio-benchmark.smod";
const RUNS: usize = 3;

/// What a start with `args` prints, and whether a check failed; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    let episode8 = match args.get(2).and_then(|a| a.to_str()) {
        None if args.len() == 2 => None,
        Some("ep6") if args.len() == 3 => Some(false),
        Some("ep8") if args.len() == 3 => Some(true),
        _ => return Some(Err(format!("usage: {USAGE}"))),
    };
    Some(
        report(Path::new(&args[1]), episode8, &std::env::temp_dir(), &SIZES).and_then(
            |(out, failed)| {
                let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
                Ok((text, failed))
            },
        ),
    )
}

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// What `run` gives, and the middle of the milliseconds three runs of it took.
fn timed<T>(mut run: impl FnMut() -> Result<T, String>) -> Result<(T, f64), String> {
    let mut times = Vec::with_capacity(RUNS);
    let mut last = None;
    for _ in 0..RUNS {
        let began = Instant::now();
        let out = run()?;
        times.push(began.elapsed().as_secs_f64() * 1000.0);
        last = Some(out);
    }
    times.sort_by(f64::total_cmp);
    let out = last.ok_or("nothing was run")?;
    Ok((out, (times[RUNS / 2] * 1000.0).round() / 1000.0))
}

/// A map to time: its name, its bytes, its client's rule and the places it holds.
struct Pick {
    name: String,
    bytes: Vec<u8>,
    episode8: bool,
    places: usize,
}

/// The maps at `path` to time: the file itself; or, of the client or folder there, the map with the most places, to
/// be timed as it is, and the field with the fewest (a dungeon when it has no field), to be filled. The second is
/// `None` when both are one map. With each map there that was not read, and why: those could not be chosen.
fn chosen(
    path: &Path,
    episode8: Option<bool>,
) -> Result<(Pick, Option<Pick>, Vec<String>), String> {
    let files = Files::at(path, ".wld")?;
    if files.len() == 0 {
        return Err(format!("{} holds no .wld", path.display()));
    }
    let episode8 = episode8.or(files.episode8());
    let read = |k: usize| -> (String, Result<(Pick, bool), String>) {
        let (name, bytes) = files.read(k, MOST_MAP_BYTES);
        let pick = bytes.and_then(|bytes| {
            let rule = ww::rule_for(&bytes, episode8).map_err(|e| {
                match episode8.is_none() && e.to_string().contains("is not known") {
                    true => format!("{e} Name its episode after the path: ep6 or ep8."),
                    false => e.to_string(),
                }
            })?;
            let world = read_wld(&bytes, rule).map_err(words)?;
            let places: usize = world.placements.iter().map(|l| l.rows.len()).sum();
            let pick = Pick {
                name: name.clone(),
                bytes,
                episode8: rule,
                places,
            };
            Ok((pick, world.field))
        });
        (name, pick)
    };
    // Every map is read once for its count; the two that are timed are read again, so one map is held at a time.
    let mut most: Option<(usize, usize)> = None;
    let mut fewest: Option<(usize, (bool, usize))> = None;
    let mut why = Vec::new();
    for k in 0..files.len() {
        match read(k) {
            (_, Ok((pick, field))) => {
                if most.is_none_or(|(_, n)| pick.places > n) {
                    most = Some((k, pick.places));
                }
                // A field before a dungeon, then the fewer places.
                let rank = (!field, pick.places);
                if fewest.is_none_or(|(_, r)| rank < r) {
                    fewest = Some((k, rank));
                }
            }
            (name, Err(e)) => why.push(format!("{name}: {e}")),
        }
    }
    let (Some((most, _)), Some((fewest, _))) = (most, fewest) else {
        return Err(format!("no map there reads ({})", why.join("; ")));
    };
    let again = |k: usize| read(k).1.map(|(pick, _)| pick);
    Ok((
        again(most)?,
        match fewest == most {
            true => None,
            false => Some(again(fewest)?),
        },
        why,
    ))
}

/// The maps at `path` timed ([`chosen`]) and filled to each of `sizes`, with the scratch folder made in `base`.
pub(super) fn report(
    path: &Path,
    episode8: Option<bool>,
    base: &Path,
    sizes: &[usize],
) -> Result<(Value, bool), String> {
    let (large, small, unread) = chosen(path, episode8)?;
    let scratch = Scratch::under(base)?;
    let as_it_is = |p: &Pick| level(&p.bytes, &p.bytes, p.episode8, p.places, None, &scratch);
    let mut levels = vec![as_it_is(&large)];
    let mut filled = Vec::new();
    match &small {
        None => levels.extend(fills(&large, sizes, &scratch)),
        Some(small) => {
            filled.push(as_it_is(small));
            filled.extend(fills(small, sizes, &scratch));
        }
    }
    let mut note = "Each time is the middle of three runs, in milliseconds, on this machine: the client's reader, the \
                    editor's lists, one place moved, added and taken out by the editor's own edits with the proof a \
                    save runs, and a save to a scratch file read back. The 3D views' frame times are not measured \
                    here: the Game picture shows its own counters in the editor. No file of the client was written."
        .to_owned();
    if small.is_some() {
        note.push_str(
            " Of the maps there, the one with the most places is timed as it is, and the field with the fewest is the \
             one that is filled.",
        );
    }
    // The maps that were not read are in no time: said, with the first of them. (Whether a client's maps read is what
    // --validate and --test-all fail on; this start times the ones that do.)
    if !unread.is_empty() {
        let first: Vec<&str> = unread.iter().take(3).map(String::as_str).collect();
        note = format!(
            "{note} {} of the maps there were not read and could not be chosen: {}{}",
            unread.len(),
            first.join("; "),
            if unread.len() > first.len() {
                "; ..."
            } else {
                ""
            }
        );
    }
    if let Err(left) = scratch.finish() {
        note = format!("{note} {left}");
    }
    let failed = levels.iter().chain(&filled).any(|l| {
        (l.get("checks").and_then(Value::as_str)).is_some_and(|c| c.starts_with("failed"))
    });
    let mut out = json!({
        "map": large.name,
        "rule": if large.episode8 { "Episode 8" } else { "Episodes 4 to 6" },
        "bytes": large.bytes.len(),
        "places": large.places,
        "sizes": levels,
        "maps not read": unread.len(),
        "note": note,
    });
    if let Some(small) = &small {
        out["filled"] = json!({
            "map": small.name,
            "bytes": small.bytes.len(),
            "places": small.places,
            "sizes": filled,
        });
    }
    Ok((out, failed))
}

/// The map `pick` filled with buildings to each of `sizes` it does not hold already, each timed and checked.
fn fills(pick: &Pick, sizes: &[usize], scratch: &Scratch) -> Vec<Map<String, Value>> {
    let Pick {
        bytes,
        episode8,
        places,
        ..
    } = pick;
    let (episode8, places) = (*episode8, *places);
    let mut levels = Vec::new();
    for &size in sizes {
        let mut r = Map::new();
        r.insert("places".to_owned(), size.into());
        if size <= places {
            let said = format!("skipped: the map itself holds {places} places");
            r.insert("checks".to_owned(), said.into());
            levels.push(r);
            continue;
        }
        // Buildings in rows across the map, a unit apart.
        let given: Vec<[f32; 9]> = (0..size - places)
            .map(|i| {
                let (x, z) = ((i % 1000) as f32, (i / 1000) as f32);
                [x, 0.0, z, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
            })
            .collect();
        let filled = timed(|| {
            let mut copy = bytes.clone();
            add_places(episode8, &mut copy, "place0", TRIAL_FILE, &given).map_err(words)?;
            Ok(copy)
        });
        match filled {
            Ok((copy, ms)) => {
                levels.push(level(&copy, bytes, episode8, size, Some(ms), scratch));
            }
            Err(why) => {
                r.insert("checks".to_owned(), format!("failed: {why}").into());
                levels.push(r);
            }
        }
    }
    levels
}

/// One size's report: the map `now` of `places` places, made of the file `was` (itself when it is the file).
fn level(
    now: &[u8],
    was: &[u8],
    episode8: bool,
    places: usize,
    filled_ms: Option<f64>,
    scratch: &Scratch,
) -> Map<String, Value> {
    let mut ms = Map::new();
    if let Some(filled) = filled_ms {
        ms.insert("fill".to_owned(), filled.into());
    }
    let checks = match guarded(|| measured(now, was, episode8, places, scratch, &mut ms)) {
        Ok(Ok(words)) => words,
        Ok(Err(why)) | Err(why) => format!("failed: {why}"),
    };
    let Value::Object(m) = json!({
        "places": places,
        "bytes": now.len(),
        "ms": ms,
        "checks": checks,
    }) else {
        unreachable!()
    };
    m
}

fn measured(
    now: &[u8],
    was: &[u8],
    episode8: bool,
    places: usize,
    scratch: &Scratch,
    ms: &mut Map<String, Value>,
) -> Result<String, String> {
    let form = Form::World { episode8 };
    let mut put = |name: &str, t: f64| ms.insert(name.to_owned(), t.into());
    let (world, t) = timed(|| read_wld(now, episode8).map_err(words))?;
    put("read", t);
    let read: usize = world.placements.iter().map(|l| l.rows.len()).sum();
    if read != places {
        return Err(format!("it reads with {read} places, not {places}"));
    }
    let (map, t) = timed(|| ww::map(form, now).map_err(words))?;
    put("lists", t);
    let (saved, t) = timed(|| scratch.saved(now))?;
    put("save", t);
    if saved != now {
        return Err("saved, it is not the map".to_owned());
    }
    let mut said = vec![
        format!("reads with its {places} places"),
        "saved and read back".to_owned(),
    ];
    // The editor's edits, on the first list that has a place.
    let list = (map.lists.iter()).find(|l| l.key.starts_with("place") && !l.rows.is_empty());
    match list {
        None => said.push("no edit timed: the map has no place".to_owned()),
        Some(list) => {
            let n: usize =
                (list.key["place".len()..].parse()).map_err(|_| "a list of no number")?;
            let first = &world.placements[n];
            let name = (first.rows.first())
                .and_then(|r| first.names.get(r.index as usize))
                .ok_or("a place of no file")?;
            let x = (first.rows.first()).map_or(0.0, |r| r.placement.position.x);
            let east = match x + 1.0 {
                e if e.is_finite() && e != x => e,
                _ => 0.0,
            };
            let column = (list.columns.iter().find(|c| c.key == "x")).ok_or("the list has no x")?;
            let moves = [Op::Set {
                list: list.key.to_owned(),
                row: 0,
                column: column.key.to_owned(),
                value: east.to_string(),
                also: Vec::new(),
                held: None,
                was: Vec::new(),
            }];
            let (moved, t) = timed(|| applied(form, now, &moves).map_err(|e| e.message))?;
            put("move", t);
            let other = (0..now.len().min(moved.len())).filter(|&i| now[i] != moved[i]);
            let other: Vec<usize> = other.collect();
            let apart = other.last().zip(other.first()).map_or(0, |(l, f)| l - f);
            if moved.len() != now.len() || other.is_empty() || apart >= 4 {
                return Err("the move changed other bytes than the place's x".to_owned());
            }
            said.push("one place moved, four bytes changed".to_owned());
            let plain = !name.is_empty() && name.iter().all(|b| (0x20..0x7f).contains(b));
            if let Err(why) = ww::proof::accounted(form, now) {
                said.push(format!("no place added or taken out: {why}"));
            } else if !plain {
                said.push("no place added: the first place's file has a name of other than plain characters".to_owned());
            } else {
                let adds = [Op::Add {
                    list: list.key.to_owned(),
                    name: decode_ansi(name),
                    like: Some(0),
                    place: None,
                    held: None,
                }];
                // One more than the client reads is refused, and that is what a full map must do.
                if places >= MOST_PLACES {
                    match applied(form, now, &adds) {
                        Err(e) => said.push(format!("one more place is refused ({})", e.message)),
                        Ok(_) => return Err(format!("a map of {places} places took one more")),
                    }
                } else {
                    let (added, t) = timed(|| applied(form, now, &adds).map_err(|e| e.message))?;
                    put("add", t);
                    let again = read_wld(&added, episode8).map_err(words)?;
                    let count: usize = again.placements.iter().map(|l| l.rows.len()).sum();
                    if count != places + 1 {
                        return Err(format!("with one place added it reads with {count}"));
                    }
                    said.push("one place added".to_owned());
                }
                let removes = [Op::RemoveRow {
                    list: list.key.to_owned(),
                    row: 0,
                    held: None,
                    with_server: None,
                }];
                let (removed, t) = timed(|| applied(form, now, &removes).map_err(|e| e.message))?;
                put("remove", t);
                let again = read_wld(&removed, episode8).map_err(words)?;
                let count: usize = again.placements.iter().map(|l| l.rows.len()).sum();
                if count + 1 != places {
                    return Err(format!("with one place taken out it reads with {count}"));
                }
                said.push("one place taken out".to_owned());
            }
        }
    }
    // The buildings a size was filled with go with their file, and the map is the file again.
    if now.len() != was.len() || now != was {
        let buildings = world.placements.first().ok_or("no building list")?;
        let index = (buildings.names.iter().position(|n| n == TRIAL_FILE))
            .ok_or("the buildings it was filled with are of no file")?;
        let (emptied, t) = timed(|| {
            let mut copy = now.to_vec();
            ww::delete_file(episode8, &mut copy, "place0", index).map_err(words)?;
            Ok(copy)
        })?;
        put("empty", t);
        if emptied != was {
            return Err("with the buildings taken out, the map is not the file".to_owned());
        }
        said.push("emptied again, it is the file byte for byte".to_owned());
    }
    Ok(format!("ok: {}", said.join("; ")))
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
    fn a_map_is_timed_as_it_is_and_filled_and_a_full_one_refuses_one_more() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("world")).unwrap();
        let path = dir.path().join("world").join("0.wld");
        std::fs::write(&path, field(false)).unwrap();
        let base = tempfile::tempdir().unwrap();
        // Small sizes keep the test quick; the last is the client's limit, where one more must be refused.
        let (v, failed) = report(&path, Some(false), base.path(), &[1, 40, MOST_PLACES]).unwrap();
        assert!(!failed, "{v:#}");
        assert_eq!(
            (&v["places"], &v["rule"]),
            (&json!(1), &json!("Episodes 4 to 6"))
        );
        let sizes = v["sizes"].as_array().unwrap();
        assert_eq!(sizes.len(), 4);
        let said = |k: usize| sizes[k]["checks"].as_str().unwrap();
        // As it is: every time is there, and nothing was filled or emptied.
        for time in ["read", "lists", "save", "move", "add", "remove"] {
            assert!(sizes[0]["ms"][time].is_number(), "{time}: {v:#}");
        }
        assert!(sizes[0]["ms"]["fill"].is_null() && sizes[0]["ms"]["empty"].is_null());
        assert!(said(0).starts_with("ok: reads with its 1 places"), "{v:#}");
        assert_eq!(said(1), "skipped: the map itself holds 1 places");
        assert_eq!(sizes[2]["places"], 40);
        assert!(
            said(2).ends_with("emptied again, it is the file byte for byte"),
            "{v:#}"
        );
        assert!(sizes[2]["ms"]["fill"].is_number() && sizes[2]["ms"]["empty"].is_number());
        // Full: one more is refused in the editor's words, and no time is given for what was not done.
        assert!(said(3).contains("one more place is refused ("), "{v:#}");
        assert!(sizes[3]["ms"]["add"].is_null() && sizes[3]["ms"]["remove"].is_number());
        assert_eq!(std::fs::read(&path).unwrap(), field(false));
        assert_eq!(std::fs::read_dir(base.path()).unwrap().count(), 0);

        // A folder: the map with the most places is the one that is timed.
        let more = crate::legacy::map_edit_tests::field_with(
            false,
            &[b"house.smod"],
            &[(0, 1.0), (0, 2.0), (0, 3.0)],
        );
        std::fs::write(dir.path().join("world").join("1.wld"), more).unwrap();
        let (v, failed) = report(dir.path(), Some(false), base.path(), &[40]).unwrap();
        // It is timed as it is; the field with the fewest places is the one that is filled.
        assert!(
            !failed && v["sizes"].as_array().unwrap().len() == 1,
            "{v:#}"
        );
        let filled = &v["filled"];
        assert_eq!(
            (&filled["map"], &filled["places"]),
            (&json!(r"world\0.wld"), &json!(1))
        );
        assert_eq!(filled["sizes"][1]["places"], 40);
        assert!(
            filled["sizes"][1]["checks"]
                .as_str()
                .unwrap()
                .starts_with("ok: "),
            "{v:#}"
        );
        assert_eq!(
            (&v["map"], &v["places"]),
            (&json!(r"world\1.wld"), &json!(3))
        );
    }

    #[test]
    fn wrong_arguments_and_a_place_with_no_map_are_refused() {
        assert!(start(&[ARG]).unwrap().is_err());
        assert!(start(&[ARG, "a", "ep7"]).unwrap().is_err());
        assert!(start(&["--test-effects", "a"]).is_none());
        let dir = tempfile::tempdir().unwrap();
        let why = start(&[ARG, dir.path().to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("holds no .wld"), "{why}");
        let path = dir.path().join("0.wld");
        std::fs::write(&path, b"FLD").unwrap();
        let why = start(&[ARG, path.to_str().unwrap(), "ep6"])
            .unwrap()
            .unwrap_err();
        assert!(why.starts_with("no map there reads ("), "{why}");
        // Both rules read the small field: with no episode named, the refusal says what to name.
        std::fs::write(&path, field(false)).unwrap();
        let why = start(&[ARG, path.to_str().unwrap()]).unwrap().unwrap_err();
        assert!(why.contains("ep6 or ep8"), "{why}");
    }
}
