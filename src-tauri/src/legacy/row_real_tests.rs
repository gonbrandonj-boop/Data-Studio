//! On four real old clients (`STUDIO_LEGACY_SAMPLES`): every record of each client's `.MON`
//! catalogs finds its parts and clips in that client, or names what is missing; a record whose clip has fewer bones
//! than one of its parts is refused when its row opens, as the client refuses it; in Episode 4 every record of
//! `Monster\Monster.MON` that draws is posed by its idle clip, read as the client reads it. No project; the clients are
//! read in place and never written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;

use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::real_tests::{listing, samples};
use crate::commands::legacy_open::open;
use crate::commands::legacy_stage::{open_parts, pose_parts, target};
use crate::commands::tables::{open_table, with_doc};
use crate::state::AppState;

/// The client's words for an entity whose clip has fewer bones than a part.
const FEWER_BONES: &str = "Entity animation has fewer bones than its mesh.";

/// A reason with its file names and numbers taken out, so records refused alike count together.
fn kind_of(reason: &str) -> String {
    let words = reason.split(' ').map(|w| {
        if w.contains('\\') {
            "<file>"
        } else if w.chars().any(|c| c.is_ascii_digit()) {
            "#"
        } else {
            w
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// One client's catalogs: their records, those that draw, those posed by their idle clip, the records refused for a
/// clip with fewer bones than a part, and per reason how many records do not draw and one of them.
#[derive(Debug, Default)]
struct Counts {
    records: usize,
    drawn: usize,
    posed: usize,
    clips: usize,
    fewer_bones: Vec<String>,
    refused: BTreeMap<String, (usize, String)>,
}

/// Every record of the catalog `entry` of the client `id`; posed by its first clip when `pose`.
fn run(state: &AppState, id: u64, entry: usize, pose: bool, out: &mut Counts) {
    let name = state.archive(id).unwrap().pack.display_name(entry);
    let table = block_on(open_table(state, id, entry)).unwrap().table_id;
    let list = vec![Step::Field("records".to_owned())];
    let records = with_doc(state, table, |d| {
        Ok((0..)
            .take_while(|&i| d.session.row(&list, i).is_some())
            .count())
    })
    .unwrap();
    out.records += records;
    for row in 0..records {
        let t = match target(state, table, &list, row, &[], None) {
            Ok(t) => t,
            Err(e) => {
                // Never a silent stand-in: the words say what is missing.
                assert!(
                    e.message.starts_with("Not drawn: "),
                    "{name} row {row}: {}",
                    e.message
                );
                if e.message.ends_with(FEWER_BONES) {
                    out.fewer_bones.push(format!("{name} #{row}"));
                }
                let seen = out
                    .refused
                    .entry(kind_of(&e.message))
                    .or_insert_with(|| (0, format!("{name} #{row}: {}", e.message)));
                seen.0 += 1;
                continue;
            }
        };
        out.drawn += 1;
        out.clips += t.clips.len();
        assert!(
            !t.parts.is_empty() && !t.clips.is_empty(),
            "{name} row {row}: {t:?}"
        );
        if !pose {
            continue;
        }
        // A record that opens is one the client loads: its idle clip poses every part.
        let info = open_parts(state, id, &t.parts).unwrap();
        pose_parts(state, info.model_id, id, &t.parts, &t.clips[0], 0.0, t.worn)
            .unwrap_or_else(|e| panic!("{name} row {row}: {}", e.message));
        out.posed += 1;
        state.models().remove(&info.model_id);
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_mon_record_of_each_sample_finds_its_parts_and_clips_or_names_why_the_game_draws_nothing() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    // Records the game refuses for a clip with fewer bones than a part: EP4 Monster #491 and Npc #82; EP5 adds Monster
    // #519 and #550 and Npc #150, #152 and #153; EP6 adds Monster #934, Npc #195 and record 148 of its four vehicle
    // catalogs; EP8 adds Monster #868 and Npc #195 to EP5's.
    for (name, fewer) in [("EP4", 2), ("EP5", 7), ("EP6", 13), ("EP8", 9)] {
        let id = open(&state, &samples.join(name).join("data.sah"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let catalogs: Vec<(usize, bool)> = (0..archive.pack.entries().len())
            .filter_map(|i| {
                let path = archive.pack.display_name(i).to_ascii_lowercase();
                // Episode 4's monster catalog is posed record by record.
                let posed = name == "EP4" && path.ends_with(r"monster\monster.mon");
                path.ends_with(".mon").then_some((i, posed))
            })
            .collect();
        let mut all = Counts::default();
        for (entry, pose) in catalogs.iter().copied() {
            let mut c = Counts::default();
            run(&state, id, entry, pose, &mut c);
            if pose {
                // 4 records name a mesh the client lacks; record 491's clips have fewer bones than its mesh.
                assert_eq!((c.records, c.drawn, c.posed), (496, 491, 491), "{name}");
            }
            all.records += c.records;
            all.drawn += c.drawn;
            all.posed += c.posed;
            all.clips += c.clips;
            all.fewer_bones.extend(c.fewer_bones);
            for (kind, (n, example)) in c.refused {
                all.refused.entry(kind).or_insert((0, example)).0 += n;
            }
        }
        eprintln!(
            "{name}: {} catalogs, {} records, {} drawn ({} clips found), {} not drawn, {} posed by their idle clip",
            catalogs.len(),
            all.records,
            all.drawn,
            all.clips,
            all.records - all.drawn,
            all.posed
        );
        eprintln!(
            "  {} refused for fewer bones: {}",
            all.fewer_bones.len(),
            all.fewer_bones.join(", ")
        );
        for (kind, (n, example)) in &all.refused {
            eprintln!("  {n} x {kind}\n      e.g. {example}");
        }
        assert!(all.drawn > 0, "{name}: no record draws");
        assert_eq!(
            all.fewer_bones.len(),
            fewer,
            "{name}: {:?}",
            all.fewer_bones
        );
    }
    assert_eq!(listing(&samples), before);
}
