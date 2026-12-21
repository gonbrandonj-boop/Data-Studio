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

/// The median and the 95th percentile of `samples`, in the unit they are in.
fn median_p95(samples: &mut [f64]) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    let at = |part: f64| samples[((samples.len() - 1) as f64 * part).round() as usize];
    (at(0.5), at(0.95))
}

/// How many times a step is run unmeasured before it is timed, and how many times it is timed.
const WARM: usize = 3;
const SAMPLES: usize = 30;

/// `what` run [`WARM`] times unmeasured, then [`SAMPLES`] times timed, each with its turn's number (never one twice): the
/// median and the 95th percentile in ms.
fn timed(mut what: impl FnMut(usize)) -> (f64, f64) {
    (0..WARM).for_each(&mut what);
    let mut samples: Vec<f64> = (WARM..WARM + SAMPLES)
        .map(|turn| {
            let at = Instant::now();
            what(turn);
            ms(at)
        })
        .collect();
    median_p95(&mut samples)
}

/// The names the made-up products get, in the languages an Episode 8 client has text files for, each followed by the
/// product's number: as long as the client shows a product's name (50 bytes, `cash.rs`).
const LONG_NAMES: [&str; 8] = [
    "Uralter Wolfswächter der Waldschatten",
    "Ancient Wolf Guardian of Forest Shadows",
    "Chevalier dragon maudit du lac gelé",
    "Caballero dragón maldito del lago helado",
    "Espírito errante da tempestade de areia",
    "Spirito errante della tempesta di sabbia",
    "Wächtergeist der gefallenen Königsburg",
    "Wraith Sentinel of the Fallen Kingdom",
];
/// The bytes of a product's name the client shows.
const NAME_SHOWN: usize = 50;

/// An Episode 8 table's head: 0x80 bytes never looked at, then the column names.
fn ep8_head(columns: &[String]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out
}

/// The most records an SData holds: its readers use the low word of the count (`sdata/fields.rs`, `word_count`).
const MOST_ROWS: usize = 65_535;
/// The files the made-up client holds beside its tables, so its file list is past 100,000 entries.
const FILES: usize = 150_000;
const FILES_IN_A_FOLDER: usize = 300;

/// Writes a made-up Episode 8 client for the speed runs into the folder `STUDIO_SPEED_OUT` names: a `data.sah` and
/// `data.saf` holding the item mall's two files, `DBItemSellData.SData` and `DBItemSellText_USA.SData`, of
/// [`MOST_ROWS`] products, each with a long name and its own numbers, and [`FILES`] small files with long names in
/// folders of [`FILES_IN_A_FOLDER`]. No table of the game holds 100,000 rows, so the file list is what goes past
/// that. Nothing of a real client is in it.
#[test]
#[ignore = "needs STUDIO_SPEED_OUT, a folder to write the made-up client into"]
fn write_a_big_made_up_client() {
    use studio_formats::sah::{Folder, Sah, SahFile};
    use studio_formats::tables::text::CodePage;

    const ITEMS: usize = 24;
    let Some(out) = std::env::var_os("STUDIO_SPEED_OUT") else {
        return;
    };
    let rows = MOST_ROWS;
    let mut columns: Vec<String> = [
        "goods_id",
        "type",
        "icon",
        "Multi_BuyCost1",
        "Multi_BuyCost2",
    ]
    .map(str::to_owned)
    .to_vec();
    columns.extend((1..=ITEMS).flat_map(|k| [format!("ItemID{k}"), format!("ItemCount{k}")]));
    columns.push("ProductCode".to_owned());
    let page = CodePage::default();
    let mut data = ep8_head(&columns);
    data.extend_from_slice(&(rows as u32).to_le_bytes());
    let mut text = ep8_head(&["ProductName".to_owned(), "text".to_owned()]);
    text.extend_from_slice(&(rows as u32).to_le_bytes());
    for n in 0..rows {
        // Each number varies with the row (xorshift), so a sort and a filter have work to do.
        let mut seed = (n as u32).wrapping_mul(2_654_435_761) | 1;
        let mut next = |below: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            i64::from(seed % below)
        };
        let id = n as i64 + 1;
        let mut cells = vec![id, next(6), next(900), next(50_000), next(50_000)];
        for _ in 0..ITEMS {
            cells.extend([next(255) * 1000 + next(255), next(100)]);
        }
        data.extend(cells.iter().flat_map(|c| c.to_le_bytes()));
        let code = format!("PC{n:06}");
        data.push(code.len() as u8);
        data.extend_from_slice(code.as_bytes());
        let name = format!("{} {n:06}", LONG_NAMES[n % LONG_NAMES.len()]);
        text.extend_from_slice(&id.to_le_bytes());
        for words in [name, format!("Bundle {n} of the made-up mall")] {
            let bytes = page.encode_exact(&words).unwrap();
            assert!(bytes.len() <= NAME_SHOWN, "{words}");
            text.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            text.extend_from_slice(&bytes);
        }
    }
    let file = |name: &str, offset: usize, bytes: &[u8]| SahFile {
        name: [name.as_bytes(), b"\0"].concat(),
        offset: offset as u64,
        size: u32::try_from(bytes.len()).unwrap(),
        kept: 0,
    };
    let mut saf = [data.as_slice(), &text].concat();
    let tables = vec![
        file("DBItemSellData.SData", 0, &data),
        file("DBItemSellText_USA.SData", data.len(), &text),
    ];
    let folders = (0..FILES.div_ceil(FILES_IN_A_FOLDER))
        .map(|f| {
            let files = (f * FILES_IN_A_FOLDER..FILES.min((f + 1) * FILES_IN_A_FOLDER))
                .map(|n| {
                    let name = LONG_NAMES[n % LONG_NAMES.len()].replace([' ', ','], "_");
                    let name = page.encode_exact(&format!("{name}_{n:06}.dds")).unwrap();
                    let bytes = (n as u128).to_le_bytes();
                    let at = saf.len();
                    saf.extend_from_slice(&bytes);
                    SahFile {
                        name: [name.as_slice(), b"\0"].concat(),
                        offset: at as u64,
                        size: bytes.len() as u32,
                        kept: 0,
                    }
                })
                .collect();
            Folder {
                name: format!("made_up_folder_{f:03}\0").into_bytes(),
                files,
                folders: Vec::new(),
            }
        })
        .collect();
    let index = Sah {
        version: 1,
        reserved: [0; 40],
        root: Folder {
            name: b"data\0".to_vec(),
            files: tables,
            folders,
        },
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let dir = std::path::Path::new(&out);
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    eprintln!(
        "wrote {rows} products (numbers {} kB, names {} kB) and {FILES} files",
        data.len() / 1024,
        text.len() / 1024
    );
}

/// The made-up client [`write_a_big_made_up_client`] wrote (`STUDIO_SPEED_BIG`, its data.sah), timed: the table
/// opened, a page of rows, words never asked before, a sort, a row found in the sorted order, an edit, and the save
/// into the change list of a temporary profile. Each step is run [`WARM`] times unmeasured, then [`SAMPLES`] times.
#[test]
#[ignore = "needs STUDIO_SPEED_BIG, the data.sah write_a_big_made_up_client wrote; run in release with --nocapture"]
fn speed_of_a_big_made_up_table() {
    let Some(sah) = std::env::var_os("STUDIO_SPEED_BIG") else {
        return;
    };
    let (state, _profile) = state();
    let at = Instant::now();
    let id = crate::commands::legacy_open::open(&state, std::path::Path::new(&sah))
        .unwrap()
        .id;
    let opened = ms(at);
    let at = Instant::now();
    let t = open(&state, id, "dbitemselldata.sdata");
    let table = ms(at);
    let (tid, list) = (t.table_id, &t.main_path);
    let view = |offset: usize, filter: &str, sort: &[(&str, bool)]| {
        view_labelled(&state, tid, list, offset, 300, filter, sort).unwrap()
    };
    let at = Instant::now();
    let first = view(0, "", &[]);
    let (rows, first_page) = (first.matched, ms(at));
    let keys: Vec<&str> = first.columns.iter().map(|c| c.key.as_str()).collect();
    eprintln!(
        "client opened {opened:.0} ms; table of {rows} rows opened {table:.0} ms; its first page {first_page:.1} ms \
         (once each); columns: {}",
        keys[..keys.len().min(8)].join(" ")
    );
    assert_eq!(rows, MOST_ROWS);
    let say = |what: &str, (median, p95): (f64, f64)| {
        eprintln!("{what}: median {median:.3} ms, p95 {p95:.3} ms");
    };
    say(
        "a page of 300 rows, each from another place",
        timed(|turn| drop(view(turn * 3001 % rows, "", &[]))),
    );
    // A word asked a second time may be answered from what the first left: each turn asks another.
    for (what, word) in [
        (
            "two digits",
            (|turn| format!("{:02}", turn + 10)) as fn(usize) -> String,
        ),
        ("a word and digits", |turn| {
            format!("shadows 0{:02}", turn + 10)
        }),
        ("a word with an accent", |turn| {
            format!("königsburg 0{:02}", turn + 10)
        }),
        ("a column rule", |turn| format!("icon>={}", turn * 20)),
        ("a word nothing has", |turn| format!("zzz{turn}")),
    ] {
        let matched = view(0, &word(SAMPLES + WARM), &[]).matched;
        say(
            &format!("filter, {what}, never asked before (such as {matched} rows)"),
            timed(|turn| drop(view(0, &word(turn), &[]))),
        );
    }
    say(
        "filter, the same word again",
        timed(|_| drop(view(0, "guardian", &[]))),
    );
    // The price: a number two products may share (their id may not be shared).
    let key = "price".to_owned();
    let at = keys.iter().position(|k| *k == key).unwrap();
    let n: i64 = first.rows[5].cells[at].text.parse().unwrap();
    let name = keys
        .iter()
        .find(|k| k.to_ascii_lowercase().contains("name"));
    let sorts = [Some(key.as_str()), name.copied()];
    for by in sorts.into_iter().flatten() {
        // An edit between two turns makes each sort start over.
        let mut value = n;
        say(
            &format!("an edit, then the first page sorted by {by}"),
            timed(|_| {
                value = if value == n { n ^ 1 } else { n };
                edit(&state, tid, list, &key, value);
                drop(view(0, "", &[(by, true)]));
            }),
        );
        say(
            &format!("sorted by {by} again, another page"),
            timed(|turn| drop(view(turn * 3001 % rows, "", &[(by, turn % 2 == 0)]))),
        );
    }
    say(
        "where a row stands in the sorted order",
        timed(|turn| {
            let row = [turn * 3001 % rows];
            positions_labelled(&state, tid, list, "", &[(&key, true)], &row).unwrap();
        }),
    );
    let mut value = n;
    say(
        "an edit of one cell",
        timed(|_| {
            value = if value == n { n ^ 1 } else { n };
            edit(&state, tid, list, &key, value);
        }),
    );
    edit(&state, tid, list, &key, n ^ 1);
    let at = Instant::now();
    let staged = stage(&state, tid);
    eprintln!(
        "saved into the change list {:.0} ms (once) refused: {:?}",
        ms(at),
        staged.err().map(|e| e.message)
    );
}
