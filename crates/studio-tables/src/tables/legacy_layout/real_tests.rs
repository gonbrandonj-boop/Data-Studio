//! Real (`STUDIO_LEGACY_SAMPLES`): with no layouts folder, every legacy table of the real four clients that the
//! studio's readers open, opens through the built-in layout and saves unchanged, byte for byte; one field edited
//! changes only its bytes. Every file is read only from its client's `data.saf`, into memory; nothing is written. Ignored
//! unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{LAYOUT, store};
use crate::error::Result;
use crate::fb::Table;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::sdata::ep8_file::Ep8Format;
use crate::sdata::fields::{int_of, list_of, structs_of, tables_of};
use crate::sdata::{envelope, file};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, Session, Step, TableDocument, page_fit, raw_file};

const CLIENTS: [&str; 4] = ["EP4", "EP5", "EP6", "EP8"];

/// What one client gives: by kind, the files saved back byte for byte and the files edited (one opening of each); the
/// files refused, by path.
struct Expected {
    identical: &'static [(&'static str, usize)],
    edited: &'static [(&'static str, usize)],
    refused: &'static [&'static str],
}

/// The counts: `.MON` 16/16/17/17, `.ITM` 17 each, `.MLT`
/// 112/112/112/134, `.ALT` 16/16/16/19; EP8's `BinarySData` quests with 5 of 6 languages (456 text rows against 459)
/// refused. `PriestTalk` opens in all four through the studio's own table, and EP8's
/// `Monster\Monster.SData` (36-byte records) opens. EP4's and EP5's `Skill`, `NpcSkill` and `NpcQuest`
/// (3 or 9 levels a skill, 3 results a quest) and EP6's `Skill4` and `Skill5` open in their own forms, so EP4 to EP6
/// refuse nothing.
const OLD: &[(&str, usize)] = &[
    ("ALT", 16),
    ("Cash", 1),
    ("ITM", 17),
    ("Item", 1),
    ("KillStatus", 1),
    ("MLT", 112),
    ("MON", 16),
    ("Monster", 1),
    ("NpcQuest", 1),
    ("NpcSkill", 1),
    ("PriestTalk", 1),
    ("Skill", 1),
];
const EP5: &[(&str, usize)] = &[
    ("ALT", 16),
    ("Cash", 1),
    ("GuildHouse", 1),
    ("ITM", 17),
    ("Item", 1),
    ("KillStatus", 1),
    ("MLT", 112),
    ("MON", 16),
    ("Monster", 1),
    ("NpcQuest", 1),
    ("NpcSkill", 1),
    ("PriestTalk", 1),
    ("Skill", 1),
];
const EP6: &[(&str, usize)] = &[
    ("ALT", 16),
    ("Cash", 1),
    ("DualLayerClothes", 1),
    ("GuildHouse", 1),
    ("ITM", 17),
    ("Item", 1),
    ("KillStatus", 1),
    ("MLT", 112),
    ("MON", 17),
    ("Monster", 1),
    ("NpcQuest", 1),
    ("NpcSkill", 1),
    ("PriestTalk", 1),
    ("SetItem", 1),
    ("Skill", 1),
    ("Skill4", 1),
    ("Skill5", 1),
];
const EXPECTED: [Expected; 4] = [
    Expected {
        identical: OLD,
        edited: OLD,
        refused: &[],
    },
    Expected {
        identical: EP5,
        edited: EP5,
        refused: &[],
    },
    Expected {
        identical: EP6,
        edited: EP6,
        refused: &[],
    },
    Expected {
        identical: &[
            ("ALT", 19),
            ("Cash", 1),
            ("DBDualLayerClothesData", 1),
            ("DBItemData", 6),
            ("DBItemSellData", 6),
            ("DBMonsterData", 12),
            ("DBNpcSkillData", 6),
            ("DBSetItemData", 6),
            ("DBSkillData", 6),
            ("DBTransformModelData", 1),
            ("DBTransformWeaponModelData", 1),
            ("DualLayerClothes", 1),
            ("GuildHouse", 1),
            ("ITM", 17),
            ("Item", 1),
            ("KillStatus", 2),
            ("MLT", 134),
            ("MON", 17),
            ("Monster", 1),
            ("NpcQuest", 7),
            ("NpcSkill", 1),
            ("PriestTalk", 1),
            ("SetItem", 1),
            ("Skill", 1),
        ],
        // One opening of each data file: `DBMonsterData_.SData` is the second monster file.
        edited: &[
            ("ALT", 19),
            ("Cash", 1),
            ("DBDualLayerClothesData", 1),
            ("DBItemData", 1),
            ("DBItemSellData", 1),
            ("DBMonsterData", 2),
            ("DBNpcSkillData", 1),
            ("DBSetItemData", 1),
            ("DBSkillData", 1),
            ("DBTransformModelData", 1),
            ("DBTransformWeaponModelData", 1),
            ("DualLayerClothes", 1),
            ("GuildHouse", 1),
            ("ITM", 17),
            ("Item", 1),
            ("KillStatus", 2),
            ("MLT", 134),
            ("MON", 17),
            ("Monster", 1),
            ("NpcQuest", 1),
            ("NpcSkill", 1),
            ("PriestTalk", 1),
            ("SetItem", 1),
            ("Skill", 1),
        ],
        refused: &[
            r"data\BinarySData\NpcQuest.SData with NpcQuestTrans_BRAZIL.SData",
            r"data\BinarySData\NpcQuest.SData with NpcQuestTrans_GERMANY.SData",
            r"data\BinarySData\NpcQuest.SData with NpcQuestTrans_ITALY.SData",
            r"data\BinarySData\NpcQuest.SData with NpcQuestTrans_SPAIN.SData",
            r"data\BinarySData\NpcQuest.SData with NpcQuestTrans_USA.SData",
        ],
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

/// Every `.SData`, `.MON`, `.ITM`, `.MLT` and `.ALT` of the client in `dir`, by its path in the archive, read from data.saf.
fn tables(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let wanted = [".sdata", ".mon", ".itm", ".mlt", ".alt"];
    let mut out = Vec::new();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let lower = path.to_ascii_lowercase();
        if wanted.iter().any(|w| lower.ends_with(w)) {
            out.push((path, saf.read(entry.offset, entry.size).unwrap()));
        }
    }
    out
}

fn name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn folder(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(folder, _)| folder)
}

/// A file's body without its envelope, either kind (`envelope::open`, Episode 8's `open_db`).
fn plain(bytes: &[u8]) -> Vec<u8> {
    if !envelope::is_enveloped(bytes) {
        return bytes.to_vec();
    }
    envelope::open(bytes)
        .or_else(|_| envelope::open_db(bytes))
        .unwrap()
}

/// How a file is opened and saved again: by its name, as the studio's readers know it.
#[derive(Clone, Copy)]
enum How {
    SData(file::SDataFormat),
    Ep8(Ep8Format),
    Raw,
}

/// One file opened: the table, how to save it, the text file it was opened with.
struct Opened<'a> {
    table: Vec<u8>,
    how: How,
    texts: Option<&'a [u8]>,
}

/// `bytes` saved again from `doc`: the data file, and the text file when there is one.
fn save(
    how: How,
    doc: &TableDocument,
    bytes: &[u8],
    texts: Option<&[u8]>,
    store: &LayoutStore,
) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
    let mut notes = Vec::new();
    match how {
        How::SData(format) => Ok((format.write(doc, bytes, store, &mut notes)?, None)),
        How::Ep8(format) => format.write(doc, bytes, texts, store, &mut notes),
        How::Raw => Ok((raw_file::write(doc, bytes)?, None)),
    }
}

/// The cell one edit changes, per table: an integer field of the first row of its list.
fn cell(doc: &TableDocument) -> Option<Vec<Step>> {
    let f = |name: &str| Step::Field(name.to_owned());
    let (s, r) = (&doc.schema, &doc.root);
    let first = |list: &str| tables_of(s, r, list).is_ok_and(|rows| !rows.is_empty());
    let path = match &doc.schema_id {
        b"ITEM" => vec![f("items"), Step::Index(0), f("icon")],
        b"MONS" => vec![f("monsters"), Step::Index(0), f("level")],
        b"SKIL" => {
            let list = if first("skills") {
                "skills"
            } else {
                "npc_skills"
            };
            vec![
                f(list),
                Step::Index(0),
                f("levels"),
                Step::Index(0),
                f("sp_cost"),
            ]
        }
        b"NPCQ" => vec![f("quests"), Step::Index(0), f("minimum_level")],
        b"CASH" => vec![f("products"), Step::Index(0), f("price")],
        // A set's id is in its text file too: one of its members is in the data file only.
        b"SETI" => vec![
            f("sets"),
            Step::Index(0),
            f("members"),
            Step::Index(0),
            f("second"),
        ],
        b"KILL" => vec![
            f("countries"),
            Step::Index(0),
            f("levels"),
            Step::Index(0),
            f("bless_value"),
        ],
        b"DLCL" => vec![f("records"), Step::Index(0), f("index")],
        b"TRMD" => vec![f("records"), Step::Index(0), f("id")],
        b"TRWP" => vec![f("records"), Step::Index(0), f("weapon")],
        b"MON_" => vec![f("records"), Step::Index(0), f("raw_render_byte")],
        b"ITM_" | b"MLT_" => vec![f("entries"), Step::Index(0), f("alpha")],
        b"ALT_" => vec![f("actions"), Step::Index(0), f("end_mode")],
        b"GILD" => vec![f("services"), Step::Index(1), f("upgrade_price")],
        b"PRST" => vec![f("entries"), Step::Index(0), f("value")],
        _ => return None,
    };
    Some(path)
}

/// The integer at `path` of `doc`: a field of a row of nested lists, the last list maybe of structs (its member) or of
/// scalars (the element); `None` past a list's end.
fn value_at(doc: &TableDocument, path: &[Step]) -> Option<u64> {
    let schema = &doc.schema;
    let mut row: &Table = &doc.root;
    let mut steps = path;
    loop {
        match steps {
            [Step::Field(name)] => return Some(int_of(schema, row, name).unwrap()),
            [Step::Field(list), Step::Index(at)] => {
                return list_of(schema, row, list).unwrap().get(*at).copied();
            }
            [Step::Field(list), Step::Index(at), rest @ ..] => {
                let Ok(rows) = tables_of(schema, row, list) else {
                    let [Step::Field(member)] = rest else {
                        panic!("{path:?}")
                    };
                    let structs = structs_of(schema, row, list, [member.as_str()]).unwrap();
                    return Some(structs.get(*at)?[0]);
                };
                row = rows.get(*at)?;
                steps = rest;
            }
            _ => panic!("{path:?}"),
        }
    }
}

/// Every `.SData` of the four clients by its path, with the role the studio gives it: a table it opens (by its kind), a
/// text file opened with its data file, or a gap (a file it does not open, with why). Nothing is left uncounted, and
/// the gaps are named here, so a new one fails this test instead of going unseen.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_sdata_of_the_four_clients_has_a_role_or_is_a_named_gap() {
    let Some(samples) = samples() else { return };
    let store = store().unwrap();
    let before = listing(&samples);
    let mut counts = Vec::new();
    let mut gaps = Vec::new();
    for client in CLIENTS {
        let all = tables(&samples.join(client));
        let (mut files, mut opened, mut texts) = (0, 0, 0);
        let mut kinds = BTreeMap::<String, usize>::new();
        for (path, bytes) in &all {
            if !path.to_ascii_lowercase().ends_with(".sdata") {
                continue;
            }
            files += 1;
            match open(path, bytes, &all, &store) {
                // A text file: read with its data file, never alone.
                None => texts += 1,
                Some(openings) if openings.iter().all(|(_, o)| o.is_ok()) => {
                    opened += 1;
                    *kinds.entry(kind(path)).or_default() += 1;
                }
                Some(openings) => {
                    let why = (openings.iter())
                        .find_map(|(_, o)| o.as_ref().err().map(ToString::to_string))
                        .unwrap_or_default();
                    gaps.push(format!("{client}: {path}: {why}"));
                }
            }
        }
        println!(
            "{client}: {files} .SData files: {opened} opened as tables {kinds:?}, {texts} text files"
        );
        counts.push((files, opened, texts));
    }
    println!("gaps: {gaps:#?}");
    let total: usize = counts.iter().map(|c| c.0).sum();
    println!("total: {total}");
    for (files, opened, texts) in &counts {
        assert!(*files > 0 && opened + texts <= *files);
    }
    assert_eq!(
        counts.iter().map(|c| c.1 + c.2).sum::<usize>() + gaps.len(),
        total,
        "every file is a table, a text file or a named gap"
    );
    assert_eq!((total, counts, gaps), EVERY_SDATA.clone());
    assert!(
        listing(&samples) == before,
        "a sample client was written to"
    );
}

/// All files, then per client (files, opened as tables, text files), then the gaps.
type EverySdata = (usize, Vec<(usize, usize, usize)>, Vec<String>);

/// What [`every_sdata_of_the_four_clients_has_a_role_or_is_a_named_gap`] counts: all files, then per client (files,
/// opened as tables, text files), then the gaps.
/// Observed on 2026-12-20: 101 files. Episode 8's quests are the one gap: its text file is three rows short of its data
/// file, so the pair is not opened as one table (the studio shows it damaged, to read only). The client of 2026
/// would refuse that pair too (0x1400C9F40) and does not read it: it takes its quests from `data/NPC` (0x14011B0C6).
static EVERY_SDATA: std::sync::LazyLock<EverySdata> = std::sync::LazyLock::new(|| {
    (
            101,
            vec![(8, 8, 0), (9, 9, 0), (13, 13, 0), (71, 22, 48)],
            vec![
                "EP8: data\\BinarySData\\NpcQuest.SData: NpcQuestTrans has 456 rows where NpcQuest has 459"
                    .to_owned(),
            ],
        )
});

/// What one client gave: per table kind, files saved back byte for byte; the files refused, with why; the edits that
/// changed one byte of a file's body, by kind.
#[derive(Default, Debug)]
struct Outcome {
    identical: BTreeMap<String, usize>,
    refused: Vec<String>,
    edited: BTreeMap<String, usize>,
    wrong: Vec<String>,
}

/// The kind a file is counted under: its extension, or for an `.SData` its table's word.
fn kind(path: &str) -> String {
    let file = name(path);
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".sdata") {
        let word = file
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or(file);
        return word.to_owned();
    }
    lower
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

/// Opens `path` as the studio does, through the built-in layout: a character list by its extension, Episode 8's data
/// file with each of its text files (`texts`), any other `.SData` by its name. `None`: a text file, opened with its data.
fn open<'a>(
    path: &str,
    bytes: &[u8],
    all: &'a [(String, Vec<u8>)],
    store: &LayoutStore,
) -> Option<Vec<(String, Result<Opened<'a>>)>> {
    let page = CodePage::default();
    let extension = path.rsplit('.').next().unwrap_or_default();
    // The cloak lists (`.pc`, `.CTL`, `.dat`) are counted, saved and edited by `legacy_lists::real_tests`.
    if ["pc", "ctl", "dat"]
        .iter()
        .any(|e| extension.eq_ignore_ascii_case(e))
    {
        return None;
    }
    if let Some(schema_id) = raw_file::schema_of(extension) {
        let table = raw_file::open(schema_id, bytes, LAYOUT, store);
        let opened = table.map(|table| Opened {
            table,
            how: How::Raw,
            texts: None,
        });
        return Some(vec![(path.to_owned(), opened)]);
    }
    if let Some((format, is_text)) = Ep8Format::of_name(name(path), page) {
        if is_text {
            return None;
        }
        let texts: Vec<(&str, &'a [u8])> = all
            .iter()
            .filter(|(p, _)| folder(p).eq_ignore_ascii_case(folder(path)))
            .filter(|(p, _)| {
                Ep8Format::of_name(name(p), page)
                    .is_some_and(|(f, text)| text && f.data == format.data)
            })
            .map(|(p, b)| (p.as_str(), &b[..]))
            .collect();
        // The one the studio opens a data file with first (`table_files.rs` `ep8_files`): English, else no language, else
        // by name. Only the first opening is edited.
        let rank = |p: &str| {
            let stem = name(p)
                .rsplit_once('.')
                .map_or(name(p), |(s, _)| s)
                .to_ascii_lowercase();
            let texts = format.texts.unwrap_or_default().to_ascii_lowercase();
            (
                [format!("{texts}_usa"), texts]
                    .iter()
                    .position(|t| *t == stem)
                    .unwrap_or(2),
                stem,
            )
        };
        let mut texts = texts;
        texts.sort_by_key(|(p, _)| rank(p));
        // As the studio opens it: NpcQuest.SData without its texts is the older file (`table_files.rs` `open_sdata`).
        if format.data != "NpcQuest" || !texts.is_empty() {
            let with: Vec<(String, Option<&'a [u8]>)> = if texts.is_empty() {
                vec![(path.to_owned(), None)]
            } else {
                texts
                    .iter()
                    .map(|(p, t)| (format!("{path} with {}", name(p)), Some(*t)))
                    .collect()
            };
            return Some(
                with.into_iter()
                    .map(|(shown, texts)| {
                        let table = format.open(bytes, texts, LAYOUT, store);
                        (
                            shown,
                            table.map(|table| Opened {
                                table,
                                how: How::Ep8(format),
                                texts,
                            }),
                        )
                    })
                    .collect(),
            );
        }
    }
    let opened = file::open(name(path), bytes, LAYOUT, store, page).map(|(table, format)| Opened {
        table,
        how: How::SData(format),
        texts: None,
    });
    Some(vec![(path.to_owned(), opened)])
}

/// Every legacy table of the client in `dir`, opened, saved unchanged and edited, all in memory.
fn run(dir: &Path) -> Outcome {
    let store = store().unwrap();
    let all = tables(dir);
    let mut out = Outcome::default();
    for (path, bytes) in &all {
        let Some(each) = open(path, bytes, &all, &store) else {
            continue;
        };
        for (edit_this, (shown, opened)) in each.into_iter().enumerate().map(|(i, o)| (i == 0, o)) {
            let opened = match opened {
                Ok(opened) => opened,
                Err(e) => {
                    out.refused.push(format!("{shown}: {e}"));
                    continue;
                }
            };
            let doc = TableDocument::decode(&opened.table, &store).unwrap();
            assert_eq!(doc.layout_id, LAYOUT, "{shown}");
            match save(opened.how, &doc, bytes, opened.texts, &store) {
                Ok((data, texts)) if data == *bytes && texts.as_deref() == opened.texts => {
                    *out.identical.entry(kind(path)).or_default() += 1;
                }
                Ok(_) => out
                    .wrong
                    .push(format!("{shown}: saved unchanged, the bytes differ")),
                Err(e) => out
                    .wrong
                    .push(format!("{shown}: saved unchanged, refused: {e}")),
            }
            if edit_this {
                edit(&shown, path, bytes, &opened, &store, &mut out);
            }
        }
    }
    out
}

/// One field edited (its lowest bit flipped) through the grid's session, saved: the body differs in that one byte and the
/// text file not at all.
fn edit(
    shown: &str,
    path: &str,
    bytes: &[u8],
    opened: &Opened,
    store: &LayoutStore,
    out: &mut Outcome,
) {
    let page = CodePage::default();
    let mut session = Session::open(&opened.table, store, page).unwrap();
    let Some(first) = cell(&session.doc) else {
        return;
    };
    // The first row (of the innermost list) whose value is set: an empty row can be a gap that Episode 8's file does not
    // hold, and filling it adds a row (`ep8.rs` `Db::write`).
    let last = first
        .iter()
        .rposition(|s| matches!(s, Step::Index(_)))
        .unwrap();
    let at = |i: usize| {
        let mut cell = first.clone();
        cell[last] = Step::Index(i);
        cell
    };
    let doc = &session.doc;
    let rows = (0..)
        .take_while(|&i| value_at(doc, &at(i)).is_some())
        .count();
    if rows == 0 {
        return;
    }
    let cell = at((0..rows)
        .find(|&i| value_at(doc, &at(i)) != Some(0))
        .unwrap_or(0));
    let was = value_at(doc, &cell).unwrap();
    if let Err(e) = session.set(&cell, &(was ^ 1).to_string()) {
        out.wrong
            .push(format!("{shown}: the edit was refused: {e}"));
        return;
    }
    let saved = save(opened.how, &session.doc, bytes, opened.texts, store);
    let (data, texts) = match saved {
        Ok(saved) => saved,
        Err(e) => {
            return out
                .wrong
                .push(format!("{shown}: the edit did not save: {e}"));
        }
    };
    let (before, after) = (plain(bytes), plain(&data));
    let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
    if before.len() != after.len() || changed != 1 || texts.as_deref() != opened.texts {
        out.wrong.push(format!(
            "{shown}: the edit changed {changed} bytes (lengths {} and {})",
            before.len(),
            after.len()
        ));
        return;
    }
    *out.edited.entry(kind(path)).or_default() += 1;
}

/// About 11 minutes in a debug build: run it in release, `cargo test -p studio-formats --lib --release --
/// --ignored legacy_layout::real_tests`, with `STUDIO_LEGACY_SAMPLES` set.
#[test]
#[ignore = "real samples, about 11 minutes in debug: run in release with STUDIO_LEGACY_SAMPLES"]
fn every_legacy_table_opens_and_saves_unchanged_through_the_built_in_layout() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    // Each client on its own thread: SEED runs unoptimized in a test build.
    let outcomes: Vec<Outcome> = std::thread::scope(|s| {
        let runs: Vec<_> = CLIENTS
            .map(|name| samples.join(name))
            .into_iter()
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, outcome) in CLIENTS.iter().zip(&outcomes) {
        println!("{name}: {outcome:#?}");
    }
    for ((name, outcome), expected) in CLIENTS.iter().zip(&outcomes).zip(&EXPECTED) {
        assert!(outcome.wrong.is_empty(), "{name}");
        let counts = |map: &BTreeMap<String, usize>| -> Vec<(String, usize)> {
            map.iter().map(|(k, n)| (k.clone(), *n)).collect()
        };
        let owned = |list: &[(&str, usize)]| -> Vec<(String, usize)> {
            list.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
        };
        assert_eq!(
            counts(&outcome.identical),
            owned(expected.identical),
            "{name}"
        );
        assert_eq!(counts(&outcome.edited), owned(expected.edited), "{name}");
        let mut refused: Vec<&str> = outcome
            .refused
            .iter()
            .map(|r| r.split_once(": ").unwrap().0)
            .collect();
        refused.sort_unstable();
        assert_eq!(refused, expected.refused, "{name}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// The page suggested for every `.SData` of the four clients, against the language each was written in: the priests'
/// talk in Korean, every other file in Western European. The page the file was written in is among the answers for each;
/// how often there is more than one answer is printed, with the files.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_page_suggested_for_each_sdata_is_the_one_it_was_written_in() {
    let Some(samples) = samples() else { return };
    let store = store().unwrap();
    let before = listing(&samples);
    let run = |name: &str| {
        let all = tables(&samples.join(name));
        let (mut plain, mut sure, mut unsure, mut wrong) = (0, 0, Vec::new(), Vec::new());
        for (path, bytes) in &all {
            if !path.to_ascii_lowercase().ends_with(".sdata") {
                continue;
            }
            for (shown, opened) in open(path, bytes, &all, &store).into_iter().flatten() {
                let Ok(opened) = opened else { continue };
                let page = CodePage::default();
                let session = Session::open(&opened.table, &store, page).unwrap();
                let Some(texts) = session.page_texts(Some(page)) else {
                    continue;
                };
                let advice = page_fit::advise(texts.iter().map(Vec::as_slice));
                let written = if shown.contains("PriestTalk") {
                    "EUC-KR"
                } else {
                    "windows-1252"
                };
                let right = |f: &page_fit::Fit| f.pages.iter().any(|p| p.label() == written);
                match &advice.fits[..] {
                    _ if advice.texts == 0 => plain += 1,
                    fits if !fits.iter().any(right) => wrong.push(format!("{shown}: {advice:?}")),
                    [_] => sure += 1,
                    _ => unsure.push(format!("{shown} ({} texts)", advice.texts)),
                }
            }
        }
        (plain, sure, unsure, wrong)
    };
    let mut counts = Vec::new();
    for name in CLIENTS {
        let (plain, sure, unsure, wrong) = run(name);
        println!(
            "{name}: {plain} plain, {sure} one answer, {} unsure {unsure:#?}",
            unsure.len()
        );
        assert!(wrong.is_empty(), "{name}: {wrong:#?}");
        counts.push((sure, unsure.len()));
    }
    assert_eq!(counts, [(1, 0), (1, 0), (1, 0), (44, 9)]);
    assert!(
        listing(&samples) == before,
        "a sample client was written to"
    );
}
