//! The entries of every kind named here are named by
//! their reader on four real old clients, and every file beside data.sah. The entries of every kind named here are named by
//! their reader, and every file beside data.sah. The counts by name and the files left not recognised, with their
//! reasons, are printed; nothing is written beside a client. Skipped unless `STUDIO_LEGACY_SAMPLES` is set (see
//! [`super::real_tests`]). The full checks name a sample (every table and every wave, up to [`EACH`] of each other
//! extension); every entry is named on demand, with `--ignored`: about 18 minutes in a debug build.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::collections::BTreeMap;

use super::exact::{Exact, exact};
use super::real_tests::{listing, samples};
use super::text::{TextAt, root_files};
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// The kinds named here, by extension, and the group each counts in.
const KINDS: &[(&str, &[&str])] = &[
    ("table", &["sdata"]),
    ("character list", &["itm", "mon", "mlt", "alt"]),
    ("mesh", &["3dc", "3do", "smod", "vani", "dg"]),
    ("effect", &["eft", "3de", "seff"]),
    ("picture", &["dds", "tga", "bmp", "jpg", "png"]),
    ("sound", &["wav"]),
    ("text", &["txt", "ini", "cfg", "xml", "fx", "lua"]),
];

fn extension(path: &str) -> String {
    path.rsplit_once('.')
        .map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

fn group(path: &str) -> Option<&'static str> {
    let ext = extension(path);
    KINDS
        .iter()
        .find(|(_, exts)| exts.contains(&ext.as_str()))
        .map(|(g, _)| *g)
}

/// What a name counts as: its words before the first " · " (a size or a count follows it), with a part that names an
/// effect's format or says the game does not take the file.
fn counted(exact: &Exact) -> String {
    let mut parts = exact.name.split(" · ");
    let first = parts.next().unwrap_or_default().to_owned();
    parts
        .filter(|p| p.starts_with("format ") || p.starts_with("EF") || p.contains("does not"))
        .fold(first, |words, p| format!("{words} · {p}"))
}

/// The most files of one extension named in a sample, other than tables and waves (each client's one IMA ADPCM wave is
/// named every time).
const EACH: usize = 150;

/// The entries of the open client `id` of a kind named here: every one, or a sample spread over the client.
fn entries(state: &AppState, id: u64, every: bool) -> Vec<(usize, String)> {
    let archive = state.archive(id).unwrap();
    let mut by_extension: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
    for i in 0..archive.pack.entries().len() {
        let path = archive.pack.display_name(i);
        if group(&path).is_some() {
            by_extension
                .entry(extension(&path))
                .or_default()
                .push((i, path));
        }
    }
    by_extension
        .into_iter()
        .flat_map(|(ext, all)| {
            let step = match every || ext == "sdata" || ext == "wav" {
                true => 1,
                false => all.len().div_ceil(EACH).max(1),
            };
            all.into_iter().step_by(step)
        })
        .collect()
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_sample_of_every_kind_in_each_client_is_named_by_its_reader() {
    name_each_client(false);
}

#[test]
#[ignore = "names every entry of the four clients: about 18 minutes in a debug build"]
fn every_file_of_every_kind_in_each_client_is_named_by_its_reader() {
    name_each_client(true);
}

fn name_each_client(every: bool) {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let id = open(&state, &samples.join(name).join("data.saf"))
            .unwrap()
            .id;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut named_kinds: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        let mut refused = Vec::new();
        let sampled = entries(&state, id, every);
        for (i, path) in &sampled {
            let kind = group(path).unwrap();
            let seen = named_kinds.entry(kind).or_default();
            seen.0 += 1;
            let Some(found) = exact(&state, id, &TextAt::Entry(*i)).unwrap() else {
                *counts.entry("(no exact name)".to_owned()).or_default() += 1;
                continue;
            };
            if found.name == "Not recognised" {
                refused.push(format!("{path}: {}", found.why.clone().unwrap_or_default()));
            } else {
                seen.1 += 1;
            }
            *counts.entry(counted(&found)).or_default() += 1;
        }
        let mut beside = Vec::new();
        for file in root_files(&state, id).unwrap() {
            if let Some(found) = exact(&state, id, &TextAt::Root(file.name.clone())).unwrap() {
                beside.push(format!("{}: {}", file.name, found.name));
            }
        }
        println!("== {name}: {} files named", sampled.len());
        for (kind, (asked, named)) in &named_kinds {
            println!("  kind {kind}: {named} of {asked} named");
        }
        for (words, n) in &counts {
            println!("  {n:>5}  {words}");
        }
        println!("  beside data.sah:");
        beside.iter().for_each(|b| println!("    {b}"));
        println!("  not recognised ({}):", refused.len());
        refused.iter().for_each(|r| println!("    {r}"));
        for (kind, (asked, named)) in &named_kinds {
            assert!(
                *named > 0,
                "{name}: none of its {asked} {kind} files was named"
            );
        }
        assert!(
            beside
                .iter()
                .any(|b| b.starts_with("data.sah: Index version")),
            "{name}"
        );
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
