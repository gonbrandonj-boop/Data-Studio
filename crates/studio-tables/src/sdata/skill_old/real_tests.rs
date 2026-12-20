//! Real (`STUDIO_LEGACY_SAMPLES`): Episode 4's and 5's skills, NPC skills and quests and Episode 6's `Skill4` and
//! `Skill5` open through the built-in layout with no problem in the grid, save unchanged byte for byte, and one value
//! edited (a level-2 skill's SP cost, a third result's experience) changes one byte, saved through the table's session
//! as the studio saves. Every file is read only from its client's `data.saf`, into memory; nothing is written. Ignored
//! unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::fb::Table;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::sdata::envelope;
use crate::sdata::fields::{int_of, tables_of};
use crate::sdata::file;
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, Session, Step, TableDocument};

/// Client, path in its archive, the list, its rows (skills or quests) and each row's levels or results.
const FILES: [(&str, &str, &str, usize, usize); 8] = [
    ("EP4", r"Character\Skill.SData", "skills", 326, 3),
    ("EP4", r"Monster\NpcSkill.SData", "npc_skills", 324, 3),
    ("EP4", r"Npc\NpcQuest.SData", "quests", 1531, 3),
    ("EP5", r"Character\Skill.SData", "skills", 374, 9),
    ("EP5", r"Monster\NpcSkill.SData", "npc_skills", 463, 9),
    ("EP5", r"Npc\NpcQuest.SData", "quests", 2244, 3),
    ("EP6", r"Character\Skill4.SData", "skills", 326, 15),
    ("EP6", r"Character\Skill5.SData", "skills", 374, 15),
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
    for name in ["EP4", "EP5", "EP6"] {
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

/// The file at `path` in the archive of the client in `dir`, read from data.saf.
fn read(dir: &Path, path: &str) -> Vec<u8> {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let (_, entry) = index
        .files()
        .into_iter()
        .find(|(p, _)| decode_ansi(p).eq_ignore_ascii_case(path))
        .unwrap_or_else(|| panic!("{path} is not in {}", dir.display()));
    saf.read(entry.offset, entry.size).unwrap()
}

fn plain(bytes: &[u8]) -> Vec<u8> {
    if envelope::is_enveloped(bytes) {
        envelope::open(bytes).unwrap()
    } else {
        bytes.to_vec()
    }
}

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

/// The cell edited and its value: a level-2 skill's SP cost, or a third result's experience; the first row where it is
/// not 0.
fn cell(doc: &TableDocument, list: &str) -> (Vec<Step>, u64) {
    let (s, rows) = (
        &doc.schema,
        tables_of(&doc.schema, &doc.root, list).unwrap(),
    );
    let (inner, at, field) = if list == "quests" {
        ("results", 2, "experience")
    } else {
        ("levels", 1, "sp_cost")
    };
    let value = |row: &Table| int_of(s, &tables_of(s, row, inner).unwrap()[at], field).unwrap();
    let row = rows.iter().position(|r| value(r) != 0).unwrap_or(0);
    let path = vec![
        f(list),
        Step::Index(row),
        f(inner),
        Step::Index(at),
        f(field),
    ];
    (path, value(&rows[row]))
}

fn check(
    client: &str,
    path: &str,
    list: &str,
    rows: usize,
    each: usize,
    bytes: &[u8],
    layouts: &LayoutStore,
) {
    let page = CodePage::default();
    let shown = format!("{client} {path}");
    let name = path.rsplit('\\').next().unwrap();
    let (table, format) = file::open(name, bytes, LAYOUT, layouts, page).unwrap();
    let doc = TableDocument::decode(&table, layouts).unwrap();
    let s = &doc.schema;
    let listed = tables_of(s, &doc.root, list).unwrap();
    assert_eq!(listed.len(), rows, "{shown}");
    let inner = if list == "quests" {
        "results"
    } else {
        "levels"
    };
    assert!(
        listed
            .iter()
            .all(|r| tables_of(s, r, inner).unwrap().len() == each),
        "{shown}"
    );
    if list == "quests" {
        // A stored 60 or 70 shows as stored, where the studio's own reading would show 80.
        let maximum = |r: &&Table| int_of(s, r, "maximum_level").unwrap();
        let capped = listed.iter().filter(|r| matches!(maximum(r), 60 | 70));
        assert!(capped.count() > 0, "{shown}");
    }
    // The studio's opener gives the table its old form's rules (Episode 6's files keep the studio's rules).
    let mut session = Session::open(&table, layouts, page).unwrap();
    session.rules = format.old_rules(&session.doc).or(session.rules);
    assert_eq!(format.old_rules(&doc).is_some(), each != 15, "{shown}");
    let errors = session
        .validate()
        .into_iter()
        .filter(|i| i.severity == "error");
    assert_eq!(errors.count(), 0, "{shown}: problems in the grid");
    let saved = |session: &Session| {
        let table = session.save_bytes(layouts).unwrap();
        let doc = TableDocument::decode(&table, layouts).unwrap();
        format.write(&doc, bytes, layouts, &mut Vec::new()).unwrap()
    };
    assert!(
        saved(&session) == bytes,
        "{shown}: saved unchanged, the bytes differ"
    );
    let (cell, was) = cell(&session.doc, list);
    session.set(&cell, &(was ^ 1).to_string()).unwrap();
    let saved = saved(&session);
    let (before, after) = (plain(bytes), plain(&saved));
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    assert_eq!(
        (before.len(), changed),
        (after.len(), 1),
        "{shown}: {cell:?}"
    );
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn old_skills_and_quests_save_unchanged_and_edited_byte_for_byte() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let layouts = store().unwrap();
    std::thread::scope(|scope| {
        for (client, path, list, rows, each) in FILES {
            let (samples, layouts) = (&samples, &layouts);
            scope.spawn(move || {
                let bytes = read(&samples.join(client), path);
                check(client, path, list, rows, each, &bytes, layouts);
            });
        }
    });
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
