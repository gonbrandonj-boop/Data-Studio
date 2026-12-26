//! The same check on real clients' own tables (`STUDIO_LEGACY_SAMPLES`, a folder with the clients `EP4`, `EP5`, `EP6`
//! and `EP8`; ignored unless asked for with `--ignored`; unset, it fails). Every `.SData` of each client is read only
//! from its `data.saf` into memory, opened the way the window opens it, and each value the second row of each list
//! shows is typed into by itself and saved: the file changes in no more bytes than the value has, in one run, and
//! reads again as typed. Nothing is written anywhere. What is printed names clients, files and fields, and no text
//! of a client.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::*;
use super::cases::{Case, Io};
use super::{ITEM_RECORD, bytes_wrong, differing, leaves, values};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::sdata::ep8_file::Ep8Format;

const CLIENTS: [&str; 4] = ["EP4", "EP5", "EP6", "EP8"];
/// The values tried in a field before it counts as not taken.
const TRIES: usize = 4;
/// The language whose texts are read beside an Episode 8 table.
const LANGUAGE: &str = "_USA";

/// The tables of the client in `dir`, each as the window opens it, and the `.SData` files that are no table the
/// studio reads, with why.
fn tables(client: &str, dir: &Path) -> (Vec<Case>, Vec<String>) {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let files: Vec<(String, Vec<u8>)> = (index.files().into_iter())
        .map(|(path, entry)| (decode_ansi(&path), entry))
        .filter(|(path, _)| path.to_ascii_lowercase().ends_with(".sdata"))
        .map(|(path, entry)| (path, saf.read(entry.offset, entry.size).unwrap()))
        .collect();
    let split = |path: &str| -> (String, String) {
        let (folder, name) = path.rsplit_once('\\').unwrap_or(("", path));
        (folder.to_ascii_lowercase(), name.to_owned())
    };
    let page = CodePage::default();
    let (mut cases, mut none) = (Vec::new(), Vec::new());
    for (path, bytes) in &files {
        let (folder, name) = split(path);
        let case = |names: Vec<String>, files: Vec<Vec<u8>>, io: Io, cell| Case {
            family: "a client's own table",
            format: format!("{client} {path}"),
            names,
            path: path.clone(),
            files,
            io,
            cell,
        };
        let one = case(vec![name.clone()], vec![bytes.clone()], Io::SData, None);
        let why = match one.open(&one.files) {
            Ok(_) => {
                cases.push(one);
                continue;
            }
            Err(e) => e.to_string(),
        };
        let Some((format, is_text)) = Ep8Format::of_name(&name, page) else {
            none.push(format!("{client} {path}: {why}"));
            continue;
        };
        if is_text {
            continue;
        }
        // Its texts lie beside it, a file for each language.
        let texts = files.iter().find(|(other, _)| {
            let (dir, other) = split(other);
            let of = Ep8Format::of_name(&other, page);
            let its = of.is_some_and(|(of, is_text)| is_text && of.data == format.data);
            dir == folder && its && other.contains(LANGUAGE)
        });
        let names = std::iter::once(name.clone()).chain(texts.map(|t| split(&t.0).1));
        let bodies = std::iter::once(bytes.clone()).chain(texts.map(|t| t.1.clone()));
        // A number of a `DB*` file is a cell of 8 bytes; the quests' numbers have their own widths.
        let cell = (format.data != "NpcQuest").then_some(8);
        let pair = case(names.collect(), bodies.collect(), Io::Ep8(format), cell);
        match pair.open(&pair.files) {
            Ok(_) => cases.push(pair),
            Err(e) => none.push(format!("{client} {path}: {why}; as Episode 8's: {e}")),
        }
    }
    (cases, none)
}

/// What one table gave: the fields typed into, those the file took, and what was not as promised.
struct Seen {
    table: String,
    tried: usize,
    stored: usize,
    wrong: Vec<String>,
}

/// Each value of the row that is typed into, typed by itself into the table opened afresh, saved and read again.
fn typed_through(case: &Case) -> Seen {
    let mut seen = Seen {
        table: case.format.clone(),
        tried: 0,
        stored: 0,
        wrong: Vec::new(),
    };
    let session = case.open(&case.files).unwrap();
    match case.save(&session) {
        Ok(same) if same == case.files => {}
        Ok(_) => (seen.wrong).push("saved as it opened, a file is not what it was".to_owned()),
        Err(e) => seen.wrong.push(format!("not saved as it opened: {e}")),
    }
    let bodies = case.bodies(&case.files);
    let shown = |session: &Session, path: &[Step]| {
        let all = leaves(session, false, &mut Vec::new()).into_iter();
        all.into_iter().find(|l| l.path == path).map(|l| l.text)
    };
    for leaf in leaves(&session, false, &mut seen.wrong) {
        if leaf.shown_only.is_some() || leaf.name == ITEM_RECORD {
            continue;
        }
        seen.tried += 1;
        for (value, _) in values(&leaf).into_iter().take(TRIES) {
            let mut session = case.open(&case.files).unwrap();
            if session.set(&leaf.path, &value).is_err() {
                continue;
            }
            let Ok(files) = case.save(&session) else {
                continue;
            };
            seen.stored += 1;
            // A row found by the value may stand elsewhere once saved: its bytes are not looked for.
            if leaf.identity {
                break;
            }
            let said = |what: String| format!("{}: {value}: {what}", leaf.name);
            let at = differing(&bodies, &case.bodies(&files));
            (seen.wrong).extend(bytes_wrong(&leaf, &value, case.cell, at).map(said));
            match case.open(&files) {
                Err(e) => {
                    (seen.wrong).push(said(format!("saved, and the file does not open: {e}")))
                }
                Ok(again) if shown(&again, &leaf.path) != shown(&session, &leaf.path) => {
                    (seen.wrong).push(said("read again, it is not what the table held".to_owned()));
                }
                Ok(_) => {}
            }
            break;
        }
    }
    seen
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn in_a_real_clients_tables_a_value_typed_changes_only_its_own_bytes() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let (mut cases, mut none) = (Vec::new(), Vec::new());
    for client in CLIENTS {
        let dir = samples.join(client);
        if !dir.join("data.saf").is_file() {
            println!("SKIPPED {client}: its sample has no data.saf");
            continue;
        }
        let (tables, fewer) = tables(client, &dir);
        cases.extend(tables);
        none.extend(fewer);
    }
    let seen: Vec<Seen> = std::thread::scope(|scope| {
        let running: Vec<_> = (cases.iter())
            .map(|case| scope.spawn(|| typed_through(case)))
            .collect();
        (running.into_iter().map(|r| r.join().unwrap())).collect()
    });
    for table in &seen {
        let (tried, stored, wrong) = (table.tried, table.stored, table.wrong.len());
        println!(
            "{}: {stored} of {tried} fields taken, {wrong} wrong",
            table.table
        );
    }
    for file in &none {
        println!("NOT A TABLE {file}");
    }
    let wrong: Vec<String> = (seen.iter())
        .flat_map(|t| t.wrong.iter().map(move |w| format!("{}: {w}", t.table)))
        .collect();
    let first: Vec<&str> = wrong.iter().map(String::as_str).take(40).collect();
    assert!(!seen.is_empty(), "no table was read");
    assert!(
        wrong.is_empty(),
        "{} in all:\n{}",
        wrong.len(),
        first.join("\n")
    );
}

/// The translator's sheet of every real table: how many texts, how many of them doubled or locked, and how long the
/// reading took. A sheet is read once when it opens, so the time is what a translator waits.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_real_clients_tables_as_translators_sheets() {
    use crate::tables::text_sheet;
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let mut sheets = 0;
    for client in CLIENTS {
        let dir = samples.join(client);
        if !dir.join("data.saf").is_file() {
            println!("SKIPPED {client}: its sample has no data.saf");
            continue;
        }
        for case in tables(client, &dir).0 {
            let session = case.open(&case.files).unwrap();
            let started = std::time::Instant::now();
            let cells = text_sheet::cells(&session).unwrap();
            let took = started.elapsed().as_millis();
            let doubled = cells.iter().filter(|c| c.doubled).count();
            let locked = cells.iter().filter(|c| c.locked.is_some()).count();
            let texts = cells.len();
            println!(
                "{}: {texts} texts, {doubled} doubled, {locked} locked, {took} ms",
                case.format
            );
            // Every text of a table with rows is found by a name; a name that two share is said, never hidden.
            let mut ids: Vec<&str> = cells.iter().map(|c| c.id.as_str()).collect();
            ids.sort_unstable();
            ids.dedup();
            assert!(ids.len() + doubled >= texts, "{}", case.format);
            sheets += 1;
        }
    }
    assert!(sheets > 0, "no table was read");
}
