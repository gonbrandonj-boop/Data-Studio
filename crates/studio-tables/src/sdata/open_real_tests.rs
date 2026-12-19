//! Real data, timed (`--ignored --nocapture`, a release build): the big tables of an extracted Episode 8 folder
//! (`STUDIO_SPEED_FOLDER`, the folder holding `BinarySData`) opened as the studio opens them, each
//! table read back and written again byte for byte. Prints each table's SHA-256, so two builds can be compared. The
//! files are only read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::ep8_file::Ep8Format;
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;

/// The folder's file `name` (any case): in `BinarySData`, at its top, or in a folder named after the table (`Item`).
fn find(root: &Path, name: &str) -> Option<PathBuf> {
    let stem = name.split('.').next().unwrap_or_default();
    let roots = [
        root.join("BinarySData"),
        root.to_path_buf(),
        root.join(stem),
    ];
    roots.iter().find_map(|dir| {
        std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
            let found = e.file_name().to_string_lossy().eq_ignore_ascii_case(name);
            found.then(|| e.path())
        })
    })
}

#[test]
#[ignore]
fn real_big_tables_open_and_write_again_the_same() {
    let Some(root) = std::env::var_os("STUDIO_SPEED_FOLDER").map(PathBuf::from) else {
        return;
    };
    let store = legacy_layout::store().unwrap();
    let page = CodePage::default();
    let tables = [
        ("DBItemData.SData", Some("DBItemText_USA.SData")),
        ("DBMonsterData.SData", Some("DBMonsterText_USA.SData")),
        ("DBSkillData.SData", Some("DBSkillText_USA.SData")),
        ("Item.SData", None),
        ("Monster.SData", None),
        ("Skill.SData", None),
    ];
    for (data, texts) in tables {
        let Some(path) = find(&root, data) else {
            continue;
        };
        let bytes = std::fs::read(&path).unwrap();
        let texts = texts
            .and_then(|t| find(&root, t))
            .map(|t| std::fs::read(t).unwrap());
        // The fastest of three runs: other work on the machine slows any one.
        let timed = |run: &dyn Fn() -> Vec<u8>| {
            let runs = (0..3).map(|_| {
                let t = Instant::now();
                let out = run();
                (t.elapsed().as_secs_f64() * 1000.0, out)
            });
            runs.reduce(|a, b| if b.0 < a.0 { b } else { a }).unwrap()
        };
        let (open, table) = timed(&|| match Ep8Format::of_name(data, page) {
            Some((format, _)) => format
                .open(&bytes, texts.as_deref(), LAYOUT, &store)
                .unwrap(),
            None => {
                super::file::open(data, &bytes, LAYOUT, &store, page)
                    .unwrap()
                    .0
            }
        });
        let doc = TableDocument::decode(&table, &store).unwrap();
        let (decode, _) = timed(&|| {
            TableDocument::decode(&table, &store).unwrap();
            Vec::new()
        });
        let (encode, again) = timed(&|| doc.encode().unwrap());
        assert!(
            again == table,
            "{data}: written again, the table is not the same"
        );
        let sha: String = (studio_base::crypto::sha256(&table).iter())
            .map(|b| format!("{b:02x}"))
            .collect();
        eprintln!(
            "{data}: {} kB; open {open:.0} ms (table {} kB, sha256 {sha}), decode {decode:.0} ms, encode \
             {encode:.0} ms",
            bytes.len() / 1024,
            table.len() / 1024
        );
    }
}
