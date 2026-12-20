//! Real (`STUDIO_LEGACY_SAMPLES`): every `.pc`, `.CTL`, `.dat`, `.MLX` and `.cur` of the real four clients, read
//! from its client's `data.saf` into memory. Each cloak list and cursor is read or refused (with
//! why); each read one saves unchanged, byte for byte, and one edit changes only its bytes. No client reads an `.MLX`
//! (client `docs/EP64_FORMAT_COMPATIBILITY.md:211-213`): they are counted, and Episode 8's ten empty ones named. Nothing
//! is written to the samples. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::file_name::decode_ansi;
use crate::legacy::cursor;
use crate::sah::{Saf, Sah};
use crate::sdata::fields::{set_bytes, set_int, tables_mut};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::{LayoutStore, TableDocument, raw_file};

const CLIENTS: [&str; 4] = ["EP4", "EP5", "EP6", "EP8"];
const KINDS: [&str; 5] = ["pc", "ctl", "dat", "mlx", "cur"];

/// One client's files by kind; the names its `.CTL` files hold, each; its empty `.MLX` files. The counts:
/// `.pc` 128, `.ctl` 4, `.dat` 3, `.cur` 7 in each; `.mlx` 0, 0, 16,
/// 16, ten of Episode 8's empty.
struct Expected {
    files: [usize; 5],
    names: usize,
    empty: &'static [&'static str],
}

const EP8_EMPTY: &[&str] = &[
    r"data\Character\Elf\elmm.MLX",
    r"data\Character\Elf\elwr.MLX",
    r"data\Character\Human\humf.MLX",
    r"data\Character\Human\humm.MLX",
    r"data\Character\Human\huwf.MLX",
    r"data\Character\Human\huwm.MLX",
    r"data\Character\Vile\vimm.MLX",
    r"data\Character\Vile\vimr.MLX",
    r"data\Character\Vile\viwm.MLX",
    r"data\Character\Vile\viwr.MLX",
];

const EXPECTED: [Expected; 4] = [
    Expected {
        files: [128, 4, 3, 0, 7],
        names: 24,
        empty: &[],
    },
    Expected {
        files: [128, 4, 3, 0, 7],
        names: 24,
        empty: &[],
    },
    Expected {
        files: [128, 4, 3, 16, 7],
        names: 24,
        empty: &[],
    },
    Expected {
        files: [128, 4, 3, 16, 7],
        names: 28,
        empty: EP8_EMPTY,
    },
];

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Each client folder's top level, with sizes and times: equal before and after, so nothing was written there.
fn listing(samples: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    let mut out = Vec::new();
    for name in CLIENTS {
        for entry in std::fs::read_dir(samples.join(name)).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            let file = entry.file_name().to_string_lossy().into_owned();
            out.push((format!("{name}/{file}"), meta.len(), meta.modified().ok()));
        }
    }
    out.sort();
    out
}

/// Every file of [`KINDS`] of the client in `dir`: its path in the archive, its kind, its bytes.
fn files(dir: &Path) -> Vec<(String, &'static str, Vec<u8>)> {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Vec::new();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let extension = path
            .rsplit_once('.')
            .map_or("", |(_, e)| e)
            .to_ascii_lowercase();
        if let Some(kind) = KINDS.iter().find(|k| **k == extension) {
            out.push((path, *kind, saf.read(entry.offset, entry.size).unwrap()));
        }
    }
    out
}

fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

/// A cloak list: opened, saved unchanged, one edit (a cape's texture, a name) changing only its bytes. Its number of
/// names, for a `.CTL`.
fn list(path: &str, kind: &str, bytes: &[u8], store: &LayoutStore) -> crate::Result<usize> {
    // Each `.dat` of the four clients is under `cloak\Emblem\`: the emblem lists.
    let schema_id = raw_file::schema_of_path(path).unwrap();
    let doc = TableDocument::decode(&raw_file::open(schema_id, bytes, LAYOUT, store)?, store)?;
    assert_eq!(raw_file::write(&doc, bytes)?, bytes, "saved unchanged");
    raw_file::form_of(schema_id, bytes)?;
    let mut edited = doc.clone();
    let schema = doc.schema.clone();
    let (list, range) = match kind {
        "pc" => ("capes", None),
        _ => ("names", Some(4..4 + 11)),
    };
    let rows = tables_mut(&schema, &mut edited.root, list)?;
    let count = rows.len();
    match range {
        None => set_int(&schema, &mut rows[0], "texture", 7)?,
        Some(_) => set_bytes(&schema, &mut rows[0], "bytes", b"edited.dds")?,
    }
    let out = raw_file::write(&edited, bytes)?;
    let diff = changed(bytes, &out);
    let first_cape = 4 + 0x84 * u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize + 4;
    let allowed = range.unwrap_or(first_cape + 4..first_cape + 8);
    assert!(
        !diff.is_empty() && diff.iter().all(|i| allowed.contains(i)),
        "{diff:?}"
    );
    Ok(count)
}

/// A cursor: read, written back unchanged, its hotspot set changing only its 4 bytes.
fn cur(bytes: &[u8]) -> crate::Result<String> {
    let c = cursor::read(bytes)?;
    cursor::writable(bytes)?;
    let (same, _) = cursor::write(bytes, c.width, c.height, &c.rgba, None)?;
    assert_eq!(same, bytes, "written back unchanged");
    let (moved, _) = cursor::write(bytes, c.width, c.height, &c.rgba, Some((1, 2)))?;
    assert!(changed(bytes, &moved).iter().all(|i| (10..14).contains(i)));
    assert_eq!(cursor::read(&moved)?.hotspot, (1, 2));
    Ok(cursor::words(&c))
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_cloak_list_and_cursor_of_the_four_clients_reads_saves_unchanged_and_takes_one_edit() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let store = store().unwrap();
    for (client, expected) in CLIENTS.iter().zip(&EXPECTED) {
        let mut counts = [0; 5];
        let (mut refused, mut empty, mut names, mut cursors) =
            (Vec::new(), Vec::new(), Vec::new(), BTreeMap::new());
        for (path, kind, bytes) in files(&samples.join(client)) {
            counts[KINDS.iter().position(|k| *k == kind).unwrap()] += 1;
            let read = match kind {
                "mlx" => {
                    if bytes.is_empty() {
                        empty.push(path.clone());
                    }
                    Ok(())
                }
                "cur" => cur(&bytes).map(|words| *cursors.entry(words).or_insert(0) += 1),
                "ctl" => list(&path, kind, &bytes, &store).map(|n| names.push(n)),
                _ => list(&path, kind, &bytes, &store).map(drop),
            };
            if let Err(e) = read {
                refused.push(format!("{path}: {e}"));
            }
        }
        empty.sort();
        println!(
            "{client}: pc ctl dat mlx cur {counts:?}; .CTL names {names:?}; cursors {cursors:?}; empty .MLX {}",
            empty.len()
        );
        assert_eq!(counts, expected.files, "{client}");
        assert!(refused.is_empty(), "{client}: {refused:#?}");
        assert!(
            names.iter().all(|n| *n == expected.names),
            "{client}: {names:?}"
        );
        assert_eq!(empty, expected.empty, "{client}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written to the samples"
    );
}
