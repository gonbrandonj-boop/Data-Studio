//! Real: every map of the real clients at hand that has label files (`D:\NotoriousCaptureData` or
//! `STUDIO_NOTORIOUS_DATA`, the EP6-era client `STUDIO_EP6_DATA`, the folder client `STUDIO_FOLDER_CLIENT`; a variable
//! not set is passed over), read into
//! memory, edited in memory only. Every line of every label file names a row the studio reads, and for a labelled box
//! taken out from the middle, the re-pointed files give every other box the name it had. A client not there is passed
//! over.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::super::world::{kind_of, read_wld};
use super::box_labels::{is_label_of, moved_rows, relabel};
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

/// The name each box shows: the last line naming it wins, on a type-0 box only.
fn shown(label: &[u8], boxes: &[NamedBox]) -> Vec<Option<String>> {
    let text = String::from_utf16_lossy(
        &label[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect::<Vec<_>>(),
    );
    let mut out = vec![None; boxes.len()];
    for line in text.split('\n') {
        let Some((row, name)) = line.trim_start().split_once('\t') else {
            continue;
        };
        if let Ok(row) = row.parse::<usize>()
            && boxes.get(row).is_some_and(|b| b.kind == 0)
        {
            out[row] = Some(name.to_owned());
        }
    }
    out
}

/// How many lines of `label` name a row past the last box, and how many a box not of type 0.
fn rows_named(label: &[u8], boxes: &[NamedBox]) -> (usize, usize) {
    let text = String::from_utf16_lossy(
        &label[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect::<Vec<_>>(),
    );
    let rows = text
        .split('\n')
        .filter_map(|l| l.trim_start().split_once('\t')?.0.parse::<usize>().ok());
    rows.fold((0, 0), |(past, other), r| match boxes.get(r) {
        None => (past + 1, other),
        Some(b) if b.kind != 0 => (past, other + 1),
        Some(_) => (past, other),
    })
}

/// Maps with labels in `files`, and the rows checked.
fn run(name: &str, files: &Files, episode8: Option<bool>) -> (usize, usize) {
    let (mut maps, mut lines, mut refused, mut refs) = (0, 0, 0, (0, 0));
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
        maps += 1;
        let count = was.named_boxes.len();
        // Every line reads, and nothing moves when nothing is taken out; a file with a line that names no row is
        // refused whole (its box is not known), and with it any box taken out of its map.
        let unread: Vec<&String> = (labels.iter())
            .filter(|(_, l)| relabel(l, &moved_rows(count, [])).is_err())
            .map(|(p, _)| *p)
            .collect();
        for (p, l) in &labels {
            if let Ok(same) = relabel(l, &moved_rows(count, [])) {
                assert_eq!(same, None, "{name} {p}");
            }
            let (past, other) = rows_named(l, &was.named_boxes);
            refs.0 += past;
            refs.1 += other;
        }
        if !unread.is_empty() {
            for (_, l) in labels.iter().filter(|(p, _)| unread.contains(p)) {
                assert!(relabel(l, &moved_rows(count, [(false, 0)])).is_err());
            }
            println!(
                "{name}: {} not re-pointed, a line names no row",
                unread
                    .iter()
                    .map(|p| p.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            refused += 1;
            continue;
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
            let relabelled = relabel(l, &moved).unwrap().unwrap_or_else(|| (*l).clone());
            let mut before = shown(l, &was.named_boxes);
            before.remove(out);
            assert_eq!(shown(&relabelled, &now.named_boxes), before, "{name} {p}");
            lines += before.iter().flatten().count();
        }
    }
    println!(
        "{name}: {maps} maps with labels, {lines} labels kept, {refused} maps refused; lines naming a row past the last: \
         {}, a box not of type 0: {}",
        refs.0, refs.1
    );
    (maps, lines)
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
            run(name, &files, e8);
        }
    }
}
