//! Real data, timed (`--ignored --nocapture`, a release build): an extracted Episode 8 folder (`STUDIO_SPEED_FOLDER`,
//! the folder holding `data\` or `data\` itself) and an old client's `data.sah` (`STUDIO_SPEED_SAH`). Each prints its
//! timings and checks what it read; with neither set it does nothing. The clients are only read: the profile is a
//! temporary folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::time::Instant;

use studio_formats::tables::TableDocument;
use studio_formats::tables::legacy_layout;
use studio_formats::tables::text::CodePage;

use super::tests::state;
use crate::state::AppState;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// The clients at hand, each opened in `state`: its name and archive id.
fn opened(state: &AppState) -> Vec<(&'static str, u64)> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os("STUDIO_SPEED_FOLDER") {
        let t = Instant::now();
        let view = crate::legacy::extract::open_folder(state, Path::new(&dir), Some(true)).unwrap();
        eprintln!("folder: open {:.0} ms, {} entries", ms(t), view.entry_count);
        out.push(("folder", view.id));
    }
    if let Some(sah) = std::env::var_os("STUDIO_SPEED_SAH") {
        let t = Instant::now();
        let view = crate::commands::legacy_open::open(state, Path::new(&sah)).unwrap();
        eprintln!("sah: open {:.0} ms, {} entries", ms(t), view.entry_count);
        out.push(("sah", view.id));
    }
    out
}

/// The tables list, three times: the first and the repeats.
#[test]
#[ignore]
fn real_tables_list_timed() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    for (name, id) in opened(&state) {
        for round in 0..3 {
            let t = Instant::now();
            let list = crate::legacy::tables::list(&state, id).unwrap();
            eprintln!(
                "{name}: tables list #{round} {:.1} ms ({} tables)",
                ms(t),
                list.tables.len()
            );
        }
    }
}

/// The big tables opened: each step of `route::open` timed, and the document it gives written and read again unchanged.
#[test]
#[ignore]
fn real_big_tables_open_timed() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let store = legacy_layout::store().unwrap();
    let wanted = [
        "dbitemdata.sdata",
        "dbmonsterdata.sdata",
        "dbskilldata.sdata",
        "\\item.sdata",
        "\\monster.sdata",
        "\\skill.sdata",
    ];
    for (name, id) in opened(&state) {
        let archive = state.archive(id).unwrap();
        let pack = &archive.pack;
        for want in wanted {
            let Some(entry) = (0..pack.entries().len())
                .find(|&i| pack.display_name(i).to_ascii_lowercase().ends_with(want))
            else {
                continue;
            };
            let bytes = pack.read_entry(entry).unwrap();
            let read = |at: usize| Ok(pack.read_entry(at)?);
            let page = CodePage::default();
            let t = Instant::now();
            let (table, form) =
                super::open_table(pack, entry, &bytes, &store, page, &read).unwrap();
            let to_table = ms(t);
            let t = Instant::now();
            let doc = TableDocument::decode(&table, &store).unwrap();
            let decode = ms(t);
            let t = Instant::now();
            let session =
                super::session_of(&table, &store, page, form, &pack.display_name(entry)).unwrap();
            let whole = ms(t);
            assert!(
                session.doc.root == doc.root,
                "{want}: read twice, two tables"
            );
            let sha = hex::encode(studio_formats::crypto::sha256(&table));
            eprintln!(
                "{name} {want}: {} kB; open_table {to_table:.0} ms (table {} kB, sha256 {sha}), decode \
                 {decode:.0} ms, session_of {whole:.0} ms",
                bytes.len() / 1024,
                table.len() / 1024
            );
        }
    }
}

/// An extracted folder opened the first time (a new profile) and again once closed (the profile kept).
#[test]
#[ignore]
fn real_folder_opened_first_and_again() {
    let Some(dir) = std::env::var_os("STUDIO_SPEED_FOLDER") else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let t = Instant::now();
    let view = crate::legacy::extract::open_folder(&state, Path::new(&dir), Some(true)).unwrap();
    eprintln!("folder: first open {:.0} ms", ms(t));
    state.archives.write().unwrap().remove(&view.id);
    let t = Instant::now();
    crate::legacy::extract::open_folder(&state, Path::new(&dir), Some(true)).unwrap();
    eprintln!("folder: open again, profile kept {:.0} ms", ms(t));
}
