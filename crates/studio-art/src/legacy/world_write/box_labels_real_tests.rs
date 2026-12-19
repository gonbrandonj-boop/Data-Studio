//! Real: every map of the real clients at hand that has label files (`D:\NotoriousCaptureData` or
//! `STUDIO_NOTORIOUS_DATA`, the EP6-era client `STUDIO_EP6_DATA`, the folder client `STUDIO_FOLDER_CLIENT`; a variable
//! not set is passed over), read into
//! memory, edited in memory only. For a labelled box taken out from the middle of every map, whatever its label files'
//! encoding, the re-pointed files keep every other line in its place and encoding and give every other box the name it
//! had. A client not there is passed over.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::world::{kind_of, read_wld};
use super::box_labels::{decode, is_label_of, moved_rows, relabel, row_of, rows_past};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::{NamedBox, WorldKind};

/// Each client's files by path: `.wld` and `.txt` only.
type Files = BTreeMap<String, Vec<u8>>;

fn env_or(key: &str, or: &str) -> PathBuf {
    std::env::var_os(key).map_or_else(|| PathBuf::from(or), PathBuf::from)
}

/// The folder variable `key` names, when it is set.
fn env_only(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

fn wanted(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".wld") || p.ends_with(".txt")
}

fn from_index(dir: &Path) -> Option<(Files, Option<bool>)> {
    let sah = ["data.sah", "Data.sah"]
        .map(|n| dir.join(n))
        .into_iter()
        .find(|p| p.is_file())?;
    let saf = ["data.saf", "Data.saf"]
        .map(|n| dir.join(n))
        .into_iter()
        .find(|p| p.is_file())?;
    let index = Sah::read(&sah).unwrap();
    let saf = Saf::open(&saf).unwrap();
    let files = (index.files().into_iter())
        .map(|(path, e)| (decode_ansi(&path), e))
        .filter(|(p, _)| wanted(p))
        .map(|(p, e)| (p, saf.read(e.offset, e.size).unwrap()))
        .collect();
    Some((files, Some(index.version == 1)))
}

fn from_folder(dir: &Path) -> Option<(Files, Option<bool>)> {
    let world = dir.join("data").join("world");
    let files = (std::fs::read_dir(&world).ok()?)
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| wanted(n))
        .map(|n| (format!("world/{n}"), std::fs::read(world.join(&n)).unwrap()))
        .collect();
    Some((files, None))
}

/// Each line of `label` with its row cut out, and the row (`None`: no row read).
fn lines(label: &[u8]) -> Vec<(Vec<u16>, Option<usize>)> {
    (decode(label).units.split_inclusive(|&u| u == 0x0A))
        .map(|l| match row_of(l) {
            Some((start, len, row)) => ([&l[..start], &l[start + len..]].concat(), Some(row)),
            None => (l.to_vec(), None),
        })
        .collect()
}

/// The name each box shows: the last line naming it wins, on a type-0 box only.
fn shown(label: &[u8], boxes: &[NamedBox]) -> Vec<Option<Vec<u16>>> {
    let mut out = vec![None; boxes.len()];
    for (rest, row) in lines(label) {
        if let Some(row) = row
            && boxes.get(row).is_some_and(|b| b.kind == 0)
        {
            out[row] = Some(rest);
        }
    }
    out
}

/// How many lines of `label` name a row past the last box, and how many a box not of type 0.
fn rows_named(label: &[u8], boxes: &[NamedBox]) -> (usize, usize) {
    let past = rows_past(label, boxes.len()).len();
    let other = (lines(label).iter())
        .filter_map(|(_, r)| boxes.get((*r)?))
        .filter(|b| b.kind != 0)
        .count();
    (past, other)
}

/// Maps with labels in `files` whose middle labelled box was taken out, by path, and the labels kept.
fn run(name: &str, files: &Files, episode8: Option<bool>) -> (Vec<String>, usize) {
    let (mut maps, mut lines_kept, mut refs) = (Vec::new(), 0, (0, 0));
    for (path, bytes) in files {
        if kind_of(path) != Some(WorldKind::World) {
            continue;
        }
        // A folder client's episode is not known: both rules read its maps, so Episodes 4 to 6's is taken.
        let Ok(e8) = rule_for(bytes, episode8).or_else(|_| rule_for(bytes, Some(false))) else {
            continue;
        };
        let Ok(was) = read_wld(bytes, e8) else {
            continue;
        };
        let labels: Vec<(&String, &Vec<u8>)> =
            files.iter().filter(|(p, _)| is_label_of(path, p)).collect();
        if labels.is_empty() || was.named_boxes.is_empty() {
            continue;
        }
        let count = was.named_boxes.len();
        // Nothing moves when nothing is taken out, whatever the file's encoding.
        for (p, l) in &labels {
            assert_eq!(relabel(l, &moved_rows(count, [])), None, "{name} {p}");
            let (past, other) = rows_named(l, &was.named_boxes);
            refs.0 += past;
            refs.1 += other;
        }
        // A labelled box in the middle, else the first.
        let named: Vec<usize> = (0..count)
            .filter(|&k| {
                labels
                    .iter()
                    .any(|(_, l)| shown(l, &was.named_boxes)[k].is_some())
            })
            .collect();
        let out = named.get(named.len() / 2).copied().unwrap_or(0);
        let mut wld = bytes.clone();
        remove_box(e8, &mut wld, "areas", out).unwrap();
        let now = read_wld(&wld, e8).unwrap();
        let moved = moved_rows(count, [(false, out)]);
        for (p, l) in &labels {
            let relabelled = relabel(l, &moved).unwrap_or_else(|| (*l).clone());
            assert_eq!(
                decode(&relabelled).encoding,
                decode(l).encoding,
                "{name} {p}"
            );
            // Every other line is kept, in its place: the box's own lines go, a row names the box's new row.
            let want: Vec<(Vec<u16>, Option<usize>)> = (lines(l).into_iter())
                .filter_map(|(rest, row)| match row.map(|r| moved.get(r).copied()) {
                    Some(Some(None)) => None,
                    Some(Some(Some(at))) => Some((rest, Some(at))),
                    _ => Some((rest, row)),
                })
                .collect();
            assert_eq!(lines(&relabelled), want, "{name} {p}");
            let mut before = shown(l, &was.named_boxes);
            before.remove(out);
            assert_eq!(shown(&relabelled, &now.named_boxes), before, "{name} {p}");
            lines_kept += want.len();
        }
        maps.push(path.clone());
    }
    println!(
        "{name}: {} maps with labels, {lines_kept} lines kept; lines naming a row past the last: {}, a box not of \
         type 0: {}",
        maps.len(),
        refs.0,
        refs.1
    );
    (maps, lines_kept)
}

#[test]
fn every_real_label_file_is_re_pointed_when_a_named_box_goes() {
    let clients = [
        (
            "notorious",
            from_index(&env_or("STUDIO_NOTORIOUS_DATA", r"D:\NotoriousCaptureData")),
        ),
        (
            "ep6",
            env_only("STUDIO_EP6_DATA").and_then(|d| from_index(&d)),
        ),
        (
            "folder",
            env_only("STUDIO_FOLDER_CLIENT").and_then(|d| from_folder(&d)),
        ),
    ];
    for (name, client) in clients {
        if let Some((files, e8)) = client {
            let (maps, _) = run(name, &files, e8);
            if name == "folder" {
                // Its label files in ANSI or with a stray character before the row: re-pointed like the others.
                for n in [48, 49, 71, 72, 102, 105] {
                    assert!(maps.contains(&format!("world/{n}.wld")), "folder map {n}");
                }
            }
        }
    }
}
