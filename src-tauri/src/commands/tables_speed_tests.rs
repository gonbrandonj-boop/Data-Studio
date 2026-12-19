//! Timings of a table's save and word filter on real clients, printed (`--nocapture`, release build). Ignored: they need
//! `STUDIO_SPEED_SAH` (an old client's data.sah) and/or `STUDIO_SPEED_FOLDER` (an Episode 8 folder of extracted files).
//! The clients are only read: the change list lives in a temporary profile.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use studio_formats::tables::Step;
use studio_formats::tables::session::FieldEdit;
use tauri::async_runtime::block_on;

use super::{TableInfo, open_table, positions_labelled, set_fields, stage, view_labelled};
use crate::state::AppState;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn state() -> (AppState, tempfile::TempDir) {
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    (state, profile)
}

fn open(state: &AppState, id: u64, suffix: &str) -> TableInfo {
    let archive = state.archive(id).unwrap();
    let entry = (0..archive.pack.entries().len())
        .find(|&i| {
            archive
                .pack
                .display_name(i)
                .to_ascii_lowercase()
                .ends_with(suffix)
        })
        .unwrap();
    block_on(open_table(state, id, entry)).unwrap()
}

/// Row 5's first editable whole-number column that is not protected, and its value.
fn number_cell(state: &AppState, id: u64, list: &[Step]) -> (String, i64) {
    let v = view_labelled(state, id, list, 0, 10, "", &[]).unwrap();
    let (ci, c) = (v.columns.iter().enumerate().skip(3))
        .find(|(i, c)| {
            c.editable
                && !v.protected_fields.contains(&c.key.as_str())
                && v.rows[5].cells[*i].text.parse::<i64>().is_ok()
        })
        .unwrap();
    (c.key.clone(), v.rows[5].cells[ci].text.parse().unwrap())
}

fn edit(state: &AppState, id: u64, list: &[Step], key: &str, value: i64) {
    let mut row = list.to_vec();
    row.push(Step::Index(5));
    let edits = [FieldEdit {
        path: vec![Step::Field(key.to_owned())],
        text: value.to_string(),
    }];
    set_fields(state, id, &row, &edits, None).unwrap();
}

fn save_flow(state: &AppState, t: &TableInfo, name: &str) {
    let (key, n) = number_cell(state, t.table_id, &t.main_path);
    edit(state, t.table_id, &t.main_path, &key, n + 1);
    let at = Instant::now();
    super::with_doc(state, t.table_id, |doc| Ok(doc.session.for_save())).unwrap();
    eprintln!(
        "{name}: the copy a save takes under the lock {:.1} ms",
        ms(at)
    );
    let at = Instant::now();
    let r = stage(state, t.table_id);
    let why = r.as_ref().err().map(|e| e.message.clone());
    eprintln!("{name}: stage (edited) {:.0} ms refused: {why:?}", ms(at));
    let at = Instant::now();
    let r = stage(state, t.table_id);
    eprintln!(
        "{name}: stage (no edits) {:.1} ms refused={}",
        ms(at),
        r.is_err()
    );
}

fn filter_flow(state: &AppState, t: &TableInfo, name: &str) {
    let (id, list) = (t.table_id, &t.main_path);
    let view = |filter: &str, sort: &[(&str, bool)]| {
        let at = Instant::now();
        let v = view_labelled(state, id, list, 0, 300, filter, sort).unwrap();
        (ms(at), v.matched)
    };
    view("", &[]);
    let typed: Vec<String> = (1..="dragon".len())
        .map(|n| "dragon"[..n].to_owned())
        .collect();
    let times: Vec<String> = typed
        .iter()
        .map(|w| {
            let (t, n) = view(w, &[]);
            format!("{w} {t:.1} ({n})")
        })
        .collect();
    eprintln!("{name}: typing: {}", times.join(" | "));
    let (sword, _) = view("sword", &[]);
    eprintln!("{name}: 'sword' {sword:.1} ms");
    let (key, n) = number_cell(state, id, list);
    edit(state, id, list, &key, n + 1);
    let (after, _) = view("sword", &[]);
    let at = Instant::now();
    positions_labelled(state, id, list, "", &[(&key, true)], &[5]).unwrap();
    let pos = ms(at);
    let (sorted, _) = view("", &[(&key, true)]);
    let (back, _) = view("sword", &[]);
    eprintln!(
        "{name}: after an edit 'sword' {after:.1} ms | positions (sorted) {pos:.1} | sort {sorted:.1} | 'sword' after the sort {back:.1}"
    );
}

fn contention(state: &AppState, big: &TableInfo, other: &TableInfo, name: &str) {
    let (key, n) = number_cell(state, big.table_id, &big.main_path);
    edit(state, big.table_id, &big.main_path, &key, n + 2);
    let (okey, on) = number_cell(state, other.table_id, &other.main_path);
    std::thread::scope(|s| {
        s.spawn(|| stage(state, big.table_id).map(|_| ()));
        std::thread::sleep(std::time::Duration::from_millis(800));
        let at = Instant::now();
        edit(state, other.table_id, &other.main_path, &okey, on + 1);
        eprintln!(
            "{name}: an edit of another table while this one saves: {:.1} ms",
            ms(at)
        );
    });
    std::thread::scope(|s| {
        s.spawn(|| view_labelled(state, big.table_id, &big.main_path, 0, 300, "ogre", &[]));
        std::thread::sleep(std::time::Duration::from_millis(20));
        let at = Instant::now();
        edit(state, other.table_id, &other.main_path, &okey, on + 2);
        eprintln!(
            "{name}: an edit of another table while this one filters: {:.1} ms",
            ms(at)
        );
    });
}

#[test]
#[ignore = "needs STUDIO_SPEED_SAH and/or STUDIO_SPEED_FOLDER; run in release with --nocapture"]
fn speed_of_save_and_filter() {
    let (state, _profile) = state();
    if let Some(sah) = std::env::var_os("STUDIO_SPEED_SAH") {
        let id = crate::commands::legacy_open::open(&state, std::path::Path::new(&sah))
            .unwrap()
            .id;
        let item = open(&state, id, "\\item.sdata");
        filter_flow(&state, &item, "Item.SData");
        save_flow(&state, &item, "Item.SData");
        let monster = open(&state, id, "\\monster.sdata");
        contention(&state, &item, &monster, "Item.SData");
    }
    if let Some(dir) = std::env::var_os("STUDIO_SPEED_FOLDER") {
        let folder = std::path::Path::new(&dir);
        let id = crate::legacy::extract::open_folder(&state, folder, Some(true))
            .unwrap()
            .id;
        let items = open(&state, id, "dbitemdata.sdata");
        filter_flow(&state, &items, "DBItemData");
        save_flow(&state, &items, "DBItemData");
        let monsters = open(&state, id, "dbmonsterdata.sdata");
        contention(&state, &items, &monsters, "DBItemData");
    }
}
