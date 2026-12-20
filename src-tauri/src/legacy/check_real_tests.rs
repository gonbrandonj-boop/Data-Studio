//! Check client on four real old clients finds the audit's counts (
//! 9 EP6 wing `.dds` with a zeroed first byte, 54 `.dds` that are not DDS, 4 EP8 `.tga` no reader takes, 1 IMA ADPCM and 1
//! truncated `.wav` per client, 2 `ANI_V8`, 10 empty `.mlx`, 5 NpcQuestTrans, and the 2 cube maps), each printed with
//! its files; nothing is written beside a client. Skipped unless `STUDIO_LEGACY_SAMPLES` is set
//! ([`super::real_tests`]). The full checks ask the names of every file and the bytes of the kinds the audit counts;
//! every file is checked on demand, with `--ignored`.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use super::check::{ClientCheck, Flag, check_some};
use super::real_tests::{listing, samples};
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// The kinds the audit counts, by extension.
const COUNTED: [&str; 5] = ["dds", "tga", "wav", "ani", "mlx"];

fn extension(path: &str) -> String {
    path.rsplit_once('.')
        .map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

/// The paths flagged `flag` whose extension is `ext` (any, when empty).
fn of(check: &ClientCheck, flag: Flag, ext: &str) -> Vec<String> {
    (check.flagged.iter())
        .filter(|g| g.title == flag.title())
        .flat_map(|g| &g.files)
        .filter(|f| ext.is_empty() || extension(&f.path) == ext)
        .map(|f| f.path.clone())
        .collect()
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_check_of_each_sample_finds_the_audits_counts() {
    each_sample(&|path| COUNTED.contains(&extension(path).as_str()));
}

#[test]
#[ignore = "checks every file of the four clients: many minutes in a debug build"]
fn every_file_of_each_sample_is_checked() {
    each_sample(&|_| true);
}

fn each_sample(wanted: &dyn Fn(&str) -> bool) {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    let mut not_dds = 0;
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let id = open(&state, &samples.join(name).join("data.saf"))
            .unwrap()
            .id;
        let started = std::time::Instant::now();
        let check = check_some(&state, id, wanted, &AtomicBool::new(false), &mut |_, _| {})
            .unwrap()
            .unwrap();
        println!(
            "== {name}: {} files, {} fine, checked in {:?}",
            check.files,
            check.fine,
            started.elapsed()
        );
        for group in &check.flagged {
            println!("  flagged: {} ({})", group.title, group.files.len());
            for f in group.files.iter().take(60) {
                println!("    {}: {}", f.path, f.why.as_deref().unwrap_or_default());
            }
        }
        for group in &check.not_checked {
            println!(
                "  not checked: {} ({}): {}",
                group.title,
                group.files.len(),
                group.why.as_deref().unwrap_or("each says why")
            );
            for f in group.files.iter().filter(|f| f.why.is_some()).take(20) {
                println!("    {}: {}", f.path, f.why.as_deref().unwrap_or_default());
            }
        }
        let dds_refused = of(&check, Flag::NoReader, "dds").len();
        let zeroed = of(&check, Flag::ZeroedDds, "dds").len();
        let other = of(&check, Flag::NotDds, "dds").len();
        println!(
            "  .dds not DDS: {zeroed} zeroed + {other} BMP or TGA + {dds_refused} no reader takes"
        );
        not_dds += zeroed + other + dds_refused;
        for (flag, ext) in [
            (Flag::PathsAlike, ""),
            (Flag::ZeroedDds, "dds"),
            (Flag::CubeMap, "dds"),
            (Flag::NoReader, "tga"),
            (Flag::ImaAdpcm, "wav"),
            (Flag::Truncated, "wav"),
            (Flag::AniV8, "ani"),
            (Flag::EmptyMlx, "mlx"),
            (Flag::QuestTexts, ""),
        ] {
            counts.insert((name, flag.title()), of(&check, flag, ext).len());
        }
        assert!(
            of(&check, Flag::PastTheSaf, "").is_empty(),
            "{name}: the open refuses a file past data.saf"
        );
    }
    println!("== .dds not DDS in all four: {not_dds}");
    for ((client, title), n) in &counts {
        println!("  {client} {title}: {n}");
    }
    let want = |flag: Flag, each: [usize; 4]| {
        let got: Vec<usize> = ["EP4", "EP5", "EP6", "EP8"]
            .iter()
            .map(|c| counts[&(*c, flag.title())])
            .collect();
        assert_eq!(got, each, "{}", flag.title());
    };
    // The audit first said six; nine distinct files start 00 44 53 20.
    want(Flag::ZeroedDds, [0, 0, 9, 0]);
    // Arthelstan_handbn.dds and NPC_strip_l_03_idle.ANI.
    want(Flag::PathsAlike, [0, 0, 0, 1]);
    want(Flag::CubeMap, [0, 0, 1, 1]);
    want(Flag::NoReader, [0, 0, 0, 4]);
    want(Flag::ImaAdpcm, [1, 1, 1, 1]);
    want(Flag::Truncated, [1, 1, 1, 1]);
    want(Flag::AniV8, [0, 0, 2, 0]);
    want(Flag::EmptyMlx, [0, 0, 0, 10]);
    want(Flag::QuestTexts, [0, 0, 0, 5]);
    assert_eq!(not_dds, 54, ".dds files that are not DDS");
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
