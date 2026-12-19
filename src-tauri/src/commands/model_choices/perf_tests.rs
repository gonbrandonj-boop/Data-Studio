//! How long a model pick takes on a real Episode 8 client (`STUDIO_EP8_DATA`: its extracted `data` folder, read only):
//! for each kind of item, the picker's list, then each model looked at as the stage draws it (its target, its parts
//! read and put together, its textures). Prints the times; ignored, run by hand with `--ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use studio_formats::tables::Step;
use studio_formats::tables::models::{int, tables};
use studio_formats::tables::session::FieldEdit;
use tauri::async_runtime::block_on;

use super::client_choices;
use crate::commands::legacy_stage::{client_table, looked_at, open_parts};
use crate::commands::models::texture_level;
use crate::commands::tables::{open_table, with_doc};
use crate::state::AppState;
use studio_formats::tables::model_choices::{Records, records};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

#[test]
#[ignore]
fn model_picks_on_a_real_episode8_client() {
    let Some(folder) = std::env::var_os("STUDIO_EP8_DATA") else {
        eprintln!("skipped: set STUDIO_EP8_DATA");
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    let opened =
        crate::legacy::extract::open_folder(&state, std::path::Path::new(&folder), Some(true))
            .unwrap();
    let id = opened.id;
    let archive = state.archive(id).unwrap();
    let entry = (0..archive.pack.entries().len())
        .find(|&i| {
            archive
                .pack
                .display_name(i)
                .eq_ignore_ascii_case(r"BinarySData\DBItemData.SData")
        })
        .unwrap();
    let table = block_on(open_table(&state, id, entry)).unwrap().table_id;
    let items: Vec<(usize, u8, i64)> = with_doc(&state, table, |d| {
        let doc = &d.session.doc;
        let rows = tables(&doc.schema, &doc.root, "items").unwrap();
        Ok(rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let key = int(&doc.schema, r, "key").unwrap();
                (i, (key >> 8) as u8, int(&doc.schema, r, "model").unwrap())
            })
            .collect())
    })
    .unwrap();
    let list = vec![Step::Field("items".to_owned())];
    // Every body's cloak profile lists its cloaks (an old client's keeps them as capes).
    for (folder, stems) in [
        ("Human", ["humf", "humm", "huwf", "huwm"]),
        ("Elf", ["elmm", "elmr", "elwm", "elwr"]),
        ("Vile", ["vimm", "vimr", "viwm", "viwr"]),
        ("DeathEater", ["demf", "demr", "dewf", "dewr"]),
    ] {
        for stem in stems {
            let path = format!(r"cloak\Character\{folder}\1_{stem}.pc");
            let doc = client_table(&state, &archive, id, &path).unwrap().unwrap();
            let cloaks = records(Records::Cloaks, &doc.schema, &doc.root).unwrap();
            eprintln!("{path}: {} cloaks", cloaks.len());
            assert!(!cloaks.is_empty(), "{path}");
        }
    }
    for (kind, types) in [
        ("costume", &[150u8][..]),
        ("pet", &[120]),
        ("mount", &[42]),
        ("cloak", &[24]),
        ("wing", &[121]),
        ("weapon", &[1]),
        ("armour", &[17]),
        ("skin", &[201]),
    ] {
        let Some(&(row, _, _)) = items.iter().find(|(_, t, _)| types.contains(t)) else {
            eprintln!("{kind}: no row");
            continue;
        };
        let t = Instant::now();
        let choices = client_choices(&state, table, &list, row, &[]);
        let list_ms = ms(t);
        let models: Vec<usize> = match &choices {
            Ok(c) => c.models.iter().take(6).map(|m| m.model).collect(),
            Err(e) => {
                eprintln!("{kind} row {row}: no list: {}", e.message);
                vec![0, 1, 2]
            }
        };
        let n = choices.as_ref().map_or(0, |c| c.models.len());
        let mut picks = Vec::new();
        for model in models {
            let draft = [FieldEdit {
                path: vec![Step::Field("model".to_owned())],
                text: model.to_string(),
            }];
            let t = Instant::now();
            let target = looked_at(&state, table, &list, row, &draft, None, Default::default());
            let target_ms = ms(t);
            let Ok(target) = target else {
                picks.push(format!("{model}: refused {target_ms:.0}"));
                continue;
            };
            let t = Instant::now();
            let info = open_parts(&state, target.archive_id, &target.parts);
            let open_ms = ms(t);
            let t = Instant::now();
            if let Ok(info) = &info {
                for slot in 0..info.textures.len() {
                    let _ = block_on(texture_level(&state, info.model_id, slot));
                }
            }
            let tex_ms = ms(t);
            picks.push(format!(
                "{model}: target {target_ms:.0} open {open_ms:.0} tex {tex_ms:.0}"
            ));
        }
        eprintln!(
            "{kind} row {row}: list {list_ms:.0} ms ({n} models); {}",
            picks.join(" | ")
        );
    }
}
