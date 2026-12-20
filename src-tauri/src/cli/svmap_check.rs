//! `--test-svmap <file.svmap | folder | data.sah>`: every server map there, read by the server's own reader and tried,
//! printed as JSON. Each map that reads gets three trials on a copy of its bytes, with the table the studio edits it
//! in ([`studio_formats::tables::server_map`]) and that table's own Undo and Redo: saved as it is; a row moved and
//! copied, each step saved to a scratch file and opened again, then undone, redone and undone down to the file; and
//! the file damaged three ways, each of which must be refused. No file there is written. The exit code is 1 when a
//! map is refused or a trial fails.

use std::path::Path;

use serde_json::{Map, Value, json};
use studio_formats::tables::server_map;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Session, Step};
use studio_formats::world::svmap::{self, ServerMap};

use super::map_check::{Scratch, guarded};
use super::map_cli::MOST_MAP_BYTES;
use super::source::Files;

pub const ARG: &str = "--test-svmap";
pub const USAGE: &str = "data-studio.exe --test-svmap <file.svmap | folder | data.sah>";

/// The lists a row is moved and copied in, the first that has a row, each with the column that is moved. An NPC's is
/// the x of its first point (`npcs/0/points/0/x`).
const LISTS: [(&str, &str); 5] = [
    ("monster_areas", "x0"),
    ("portals", "x"),
    ("ladders", "x"),
    ("named_areas", "x0"),
    (NPCS, "x"),
];
const NPCS: &str = "npcs";

/// What a start with `args` prints, and whether a map was refused or failed a trial; `None` when it is not this one.
pub fn run(args: &[std::ffi::OsString]) -> Option<Result<(String, bool), String>> {
    if args.first()?.to_str()? != ARG {
        return None;
    }
    if args.len() != 2 {
        return Some(Err(format!("usage: {USAGE}")));
    }
    Some(
        report(Path::new(&args[1]), &std::env::temp_dir()).and_then(|(out, failed)| {
            let text = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
            Ok((text, failed))
        }),
    )
}

/// Every server map at `path` read and tried, with the trials' scratch folder made in `base`.
pub(super) fn report(path: &Path, base: &Path) -> Result<(Value, bool), String> {
    let files = Files::at(path, ".svmap")?;
    if files.len() == 0 {
        return Err(format!("{} holds no .svmap", path.display()));
    }
    let scratch = Scratch::under(base)?;
    let mut out = Vec::new();
    for k in 0..files.len() {
        let (name, bytes) = files.read(k, MOST_MAP_BYTES);
        let mut r = match bytes {
            Ok(bytes) => one(&bytes, &scratch),
            Err(why) => refused(0, &why),
        };
        r.insert("file".to_owned(), name.into());
        out.push(r);
    }
    let mut note = format!(
        "Every step of a trial was saved to a scratch file and read again; no file there was written.{}",
        files.note()
    );
    if let Err(left) = scratch.finish() {
        note = format!("{note} {left}");
    }
    let refused_n = out.iter().filter(|r| r.contains_key("refused")).count();
    let failed = out.iter().filter(|r| failed_trial(r)).count();
    let report = json!({
        "server maps": out.len(),
        "refused": refused_n,
        "failed": failed,
        "note": note,
        "files": out,
    });
    Ok((report, refused_n + failed > 0))
}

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

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// One map's report: what it holds, and its trials. A map the program stops on is refused in those words, and the
/// others still run.
fn one(bytes: &[u8], scratch: &Scratch) -> Map<String, Value> {
    guarded(|| tried(bytes, scratch)).unwrap_or_else(|why| refused(bytes.len(), &why))
}

fn tried(bytes: &[u8], scratch: &Scratch) -> Map<String, Value> {
    let map = match svmap::read(bytes) {
        Ok(map) => map,
        Err(e) => return refused(bytes.len(), &e.to_string()),
    };
    let trial = |r: Result<String, String>| match r {
        Ok(words) => words,
        Err(why) => format!("failed: {why}"),
    };
    let Value::Object(m) = json!({
        "bytes": bytes.len(),
        "size": map.size,
        "rows": {
            "monster_areas": map.areas.len(),
            "npcs": map.npcs.len(),
            "portals": map.portals.len(),
            "respawn_areas": map.respawns.len(),
            "ladders": map.ladders.len(),
            "named_areas": map.named.len(),
            "objects": map.objects.len(),
        },
        "trials": {
            "save": trial(unedited(bytes, scratch)),
            "edit": trial(edited(bytes, &map, scratch)),
            "damaged": trial(damaged(bytes)),
        },
    }) else {
        unreachable!()
    };
    m
}

/// The map's table written with nothing changed, saved and opened again: byte for byte the file.
fn unedited(bytes: &[u8], scratch: &Scratch) -> Result<String, String> {
    let doc = server_map::open(bytes).map_err(words)?;
    let written = server_map::write(&doc, bytes).map_err(words)?;
    let saved = scratch.saved(&written)?;
    server_map::open(&saved).map_err(|e| format!("saved, it does not open again: {e}"))?;
    match saved == bytes {
        true => Ok("ok".to_owned()),
        false => Err("saved with nothing changed, the map is not as it was".to_owned()),
    }
}

/// How many rows `list` has, and its first row's x.
fn first_of(map: &ServerMap, list: &str) -> (usize, Option<f32>) {
    match list {
        "monster_areas" => (map.areas.len(), map.areas.first().map(|a| a.corners[0])),
        "portals" => (map.portals.len(), map.portals.first().map(|p| p.at[0])),
        "ladders" => (map.ladders.len(), map.ladders.first().map(|l| l[0])),
        // An NPC that stands nowhere has no x to move.
        NPCS => (
            map.npcs.len(),
            (map.npcs.first()).and_then(|n| n.points.first().map(|p| p[0])),
        ),
        _ => (map.named.len(), map.named.first().map(|n| n.corners[0])),
    }
}

/// `map` with the first row of `list` at `x`, and, when `copied` names a row, a copy of the first row there.
fn expected(map: &ServerMap, list: &str, x: f32, copied: Option<usize>) -> ServerMap {
    let mut map = map.clone();
    fn with<T: Clone>(rows: &mut Vec<T>, copied: Option<usize>, set: impl FnOnce(&mut T)) {
        if let Some(first) = rows.first_mut() {
            set(first);
            if let Some(at) = copied.filter(|at| *at <= rows.len()) {
                let copy = rows[0].clone();
                rows.insert(at, copy);
            }
        }
    }
    match list {
        "monster_areas" => with(&mut map.areas, copied, |a| a.corners[0] = x),
        "portals" => with(&mut map.portals, copied, |p| p.at[0] = x),
        "ladders" => with(&mut map.ladders, copied, |l| l[0] = x),
        NPCS => with(&mut map.npcs, copied, |n| {
            if let Some(point) = n.points.first_mut() {
                point[0] = x;
            }
        }),
        _ => with(&mut map.named, copied, |n| n.corners[0] = x),
    }
    map
}

/// The file of the table as it stands: written by the table's writer, saved to the scratch file and read again, and
/// let through by the save's last look ([`server_map::verify`]).
fn saved(s: &Session, opened: &[u8], scratch: &Scratch) -> Result<Vec<u8>, String> {
    let written = server_map::write(&s.doc, opened).map_err(words)?;
    let saved = scratch.saved(&written)?;
    server_map::verify(&s.doc, opened, &saved).map_err(words)?;
    Ok(saved)
}

/// The first row of the first list that has one, moved one unit east and then copied, each step
/// saved and opened again; both undone, the map is the file; both redone, it is the map as it was saved; undone
/// again, the file.
fn edited(bytes: &[u8], map: &ServerMap, scratch: &Scratch) -> Result<String, String> {
    let found = LISTS.iter().find_map(|&(list, column)| {
        let (count, x) = first_of(map, list);
        x.map(|x| (list, column, count, x))
    });
    let Some((list, column, count, was)) = found else {
        return Ok("skipped: the map has no area, portal, ladder or NPC to move".to_owned());
    };
    let Some(east) = Some(was + 1.0).filter(|v| v.is_finite() && *v != was) else {
        return Ok(format!(
            "skipped: the first row of {list} takes no step of one unit"
        ));
    };
    let mut s = Session::of(server_map::open(bytes).map_err(words)?, CodePage::default());
    let rows = [Step::Field(list.to_owned())];
    let mut cell = vec![rows[0].clone(), Step::Index(0)];
    if list == NPCS {
        cell.extend([Step::Field("points".to_owned()), Step::Index(0)]);
    }
    cell.push(Step::Field(column.to_owned()));
    s.set(&cell, &east.to_string()).map_err(words)?;
    let moved = saved(&s, bytes, scratch)?;
    if moved != svmap::write(&expected(map, list, east, None)) {
        return Err(format!(
            "moved, the map is not the file with the first row of {list} one unit east"
        ));
    }
    // Every byte of the layout is a value: one number changed is four bytes at most, and the file as long.
    let other: Vec<usize> = (0..bytes.len().min(moved.len()))
        .filter(|&i| bytes[i] != moved[i])
        .collect();
    let apart = other.last().zip(other.first()).map_or(0, |(l, f)| l - f);
    if moved.len() != bytes.len() || other.is_empty() || apart >= 4 {
        return Err("the move changed other bytes than the row's x".to_owned());
    }
    let at = s.insert_row(&rows, None, Some(0)).map_err(words)?;
    let copied = saved(&s, bytes, scratch)?;
    // The table puts a copy after the row it is of, or, in a list the game reads by row number, after the last.
    let want = svmap::write(&expected(map, list, east, Some(at)));
    if at == 0 || at > count || copied != want {
        return Err(format!(
            "copied, the map is not the moved one with the first row of {list} again as row {} (the file is {} bytes \
             where that map is {})",
            at + 1,
            copied.len(),
            want.len()
        ));
    }
    if first_of(&svmap::read(&copied).map_err(words)?, list).0 != count + 1 {
        return Err(format!("opened again, {list} is not one row longer"));
    }
    let back = |s: &mut Session, redo: bool| -> Result<(), String> {
        let done = match redo {
            true => s.redo(),
            false => s.undo(),
        };
        match done.map_err(words)? {
            true => Ok(()),
            false => Err(format!(
                "there is nothing to {}",
                if redo { "redo" } else { "undo" }
            )),
        }
    };
    back(&mut s, false)?;
    if saved(&s, bytes, scratch)? != moved {
        return Err("with the copy undone, the map is not the moved one".to_owned());
    }
    back(&mut s, false)?;
    if saved(&s, bytes, scratch)? != bytes || s.can_undo() {
        return Err("with both edits undone, the map is not the file".to_owned());
    }
    back(&mut s, true)?;
    back(&mut s, true)?;
    if saved(&s, bytes, scratch)? != copied || s.can_redo() {
        return Err("with both edits redone, the map is not as it was saved".to_owned());
    }
    back(&mut s, false)?;
    back(&mut s, false)?;
    if saved(&s, bytes, scratch)? != bytes {
        return Err("undone again, the map is not the file".to_owned());
    }
    Ok(format!(
        "ok: the first row of {list} moved one unit and copied as row {} of {}, each saved and opened again; undone, \
         redone and undone again, the map is the file",
        at + 1,
        count + 1
    ))
}

/// The file damaged three ways: cut by its last byte and with a byte after its last list, the reader refuses it; with
/// one byte changed so that it may still read, the save's last look refuses it as the file of this map.
fn damaged(bytes: &[u8]) -> Result<String, String> {
    let doc = server_map::open(bytes).map_err(words)?;
    server_map::verify(&doc, bytes, bytes)
        .map_err(|e| format!("the file itself is refused as its own map: {e}"))?;
    let Some(last) = bytes.len().checked_sub(1) else {
        return Err("an empty file was read".to_owned());
    };
    if server_map::open(&bytes[..last]).is_ok() {
        return Err("the file cut by its last byte is read".to_owned());
    }
    let mut more = bytes.to_vec();
    more.push(0);
    if server_map::open(&more).is_ok() {
        return Err("the file with a byte after its last list is read".to_owned());
    }
    let mut other = bytes.to_vec();
    other[last] ^= 1;
    if server_map::verify(&doc, bytes, &other).is_ok() {
        return Err("the file with a byte changed is let through as this map".to_owned());
    }
    Ok("ok: cut by a byte, with a byte more and with a byte changed, it is refused".to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use studio_formats::world::svmap::{MonsterArea, Portal};

    /// A map of 16 by 16 cells with `areas` monster areas and one portal.
    fn sample(areas: usize) -> Vec<u8> {
        let map = ServerMap {
            size: 16,
            walls: vec![0; 32],
            objects: Vec::new(),
            ladders: Vec::new(),
            areas: (0..areas)
                .map(|i| MonsterArea {
                    corners: [i as f32, 0.0, 2.0, 5.0, 1.0, 6.0],
                    monsters: vec![(12, 3)],
                })
                .collect(),
            npcs: Vec::new(),
            portals: vec![Portal {
                at: [3.0, 0.0, 4.0],
                faction: 0,
                min_level: 1,
                max_level: 80,
                map: 5,
                to: [10.0, 0.0, 10.0],
            }],
            respawns: Vec::new(),
            named: Vec::new(),
        };
        svmap::write(&map)
    }

    fn start(args: &[&str]) -> Option<Result<(String, bool), String>> {
        run(&args.iter().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn a_folders_server_maps_are_tried_and_a_cut_one_fails_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (dir.path().join("1.svmap"), dir.path().join("2.SVMAP"));
        std::fs::write(&one, sample(2)).unwrap();
        // No monster area: the portal is the row that is moved and copied.
        std::fs::write(&two, sample(0)).unwrap();
        std::fs::write(dir.path().join("3.wld"), b"no map of the server").unwrap();
        let (text, failed) = start(&[ARG, dir.path().to_str().unwrap()])
            .unwrap()
            .unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(!failed, "{text}");
        assert_eq!(
            (&v["server maps"], &v["refused"], &v["failed"]),
            (&json!(2), &json!(0), &json!(0))
        );
        let first = &v["files"][0];
        assert_eq!(first["rows"]["monster_areas"], 2);
        assert_eq!(first["trials"]["save"], "ok");
        let edit = first["trials"]["edit"].as_str().unwrap();
        assert!(
            edit.starts_with(
                "ok: the first row of monster_areas moved one unit and copied as row 2 of 3"
            ),
            "{edit}"
        );
        assert!(
            first["trials"]["damaged"]
                .as_str()
                .unwrap()
                .starts_with("ok: ")
        );
        let edit = v["files"][1]["trials"]["edit"].as_str().unwrap();
        assert!(edit.starts_with("ok: the first row of portals"), "{edit}");
        // The trials wrote no file of the folder.
        assert_eq!(std::fs::read(&one).unwrap(), sample(2));
        assert_eq!(std::fs::read(&two).unwrap(), sample(0));

        // One file, cut: refused in the reader's words, and the start fails.
        let cut = &sample(2)[..40];
        std::fs::write(&one, cut).unwrap();
        let (text, failed) = start(&[ARG, one.to_str().unwrap()]).unwrap().unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(failed && v["refused"] == 1, "{text}");
        assert!(
            v["files"][0]["refused"]
                .as_str()
                .is_some_and(|w| !w.is_empty())
        );
    }

    #[test]
    fn a_map_with_nothing_to_move_says_so_and_wrong_arguments_are_refused() {
        let mut empty = Vec::new();
        empty.extend(8u32.to_le_bytes());
        empty.extend([0u8; 8]);
        empty.extend([0u8; 7 * 4]);
        let base = tempfile::tempdir().unwrap();
        let scratch = Scratch::under(base.path()).unwrap();
        let r = one(&empty, &scratch);
        assert_eq!(r["trials"]["save"], "ok", "{r:?}");
        assert_eq!(
            r["trials"]["edit"],
            "skipped: the map has no area, portal, ladder or NPC to move"
        );
        // A map of NPCs alone: the first one's first point is moved, and the NPC copied with its points. One that
        // stands nowhere has nothing to move.
        let npcs = |points: Vec<[f32; 4]>| {
            let npc = svmap::Npc {
                kind: 2,
                id: 7,
                points,
            };
            svmap::write(&ServerMap {
                npcs: vec![npc.clone(), npc],
                ..svmap::read(&empty).unwrap()
            })
        };
        let r = one(
            &npcs(vec![[5.0, 1.0, 9.0, 0.5], [6.0, 1.0, 9.0, 0.0]]),
            &scratch,
        );
        let edit = r["trials"]["edit"].as_str().unwrap();
        assert!(
            edit.starts_with("ok: the first row of npcs moved one unit and copied as row "),
            "{r:?}"
        );
        assert!(edit.contains(" of 3, "), "{edit}");
        let r = one(&npcs(Vec::new()), &scratch);
        assert_eq!(
            r["trials"]["edit"],
            "skipped: the map has no area, portal, ladder or NPC to move"
        );
        // A first row so far out that one unit more is the same number is not moved, and that is said.
        let far = ServerMap {
            ladders: vec![[1e30, 0.0, 0.0]],
            ..svmap::read(&empty).unwrap()
        };
        let far = svmap::write(&far);
        let r = one(&far, &scratch);
        assert!(
            r["trials"]["edit"]
                .as_str()
                .unwrap()
                .starts_with("skipped: the first row of ladders"),
            "{r:?}"
        );
        scratch.finish().unwrap();
        assert!(start(&[ARG]).unwrap().is_err());
        assert!(start(&[ARG, "a", "b"]).unwrap().is_err());
        assert!(start(&["--map-check", "a"]).is_none());
        let none = tempfile::tempdir().unwrap();
        let why = start(&[ARG, none.path().to_str().unwrap()])
            .unwrap()
            .unwrap_err();
        assert!(why.contains("holds no .svmap"), "{why}");
    }
}
