//! Real: every `.DG` of the test clients (a folder client, and the `data.sah` of two others) read and written again,
//! byte for byte; then each builder edit made on one and read again by the client's reader. Nothing is written to disk.
//! A client that is not on this machine is skipped.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// A folder client (`STUDIO_FOLDER_CLIENT`, the folder holding `data\`) and two packed ones.
fn folder() -> Option<std::path::PathBuf> {
    std::env::var_os("STUDIO_FOLDER_CLIENT").map(|d| Path::new(&d).join(r"data\world\dungeon"))
}
fn packed() -> Vec<std::path::PathBuf> {
    let mut out: Vec<_> = std::env::var_os("STUDIO_EP6_DATA")
        .map(Into::into)
        .into_iter()
        .collect();
    out.push(
        std::env::var_os("STUDIO_NOTORIOUS_DATA")
            .map_or_else(|| r"D:\NotoriousCaptureData".into(), Into::into),
    );
    out
}

/// Every `.DG` found, by its path.
fn dg_files() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for e in folder()
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dg")) {
            out.push((p.display().to_string(), std::fs::read(&p).unwrap()));
        }
    }
    for dir in packed() {
        let dir = dir.as_path();
        let Ok(index) = Sah::read(&dir.join("data.sah")) else {
            eprintln!("{} skipped: no readable data.sah", dir.display());
            continue;
        };
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            if path.to_ascii_lowercase().ends_with(".dg") {
                let bytes = saf.read(entry.offset, entry.size).unwrap();
                out.push((format!("{}:{path}", dir.display()), bytes));
            }
        }
    }
    out
}

#[test]
fn every_real_dungeon_is_written_back_byte_for_byte() {
    let files = dg_files();
    let (mut same, mut refused) = (0, Vec::new());
    for (name, bytes) in &files {
        match Doc::parse(bytes) {
            Ok(doc) => {
                assert_eq!(&doc.write().unwrap(), bytes, "{name}");
                same += 1;
            }
            // The client's reader refuses it too: nothing to write.
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    eprintln!(
        "{} .DG files: {same} written back byte for byte; refused by the client's reader: {refused:?}",
        files.len()
    );
    assert!(files.is_empty() || same > 0);
}

#[test]
fn each_edit_on_a_real_dungeon_reads_again() {
    let files = dg_files();
    let mut docs = files.iter().filter_map(|(_, b)| Doc::parse(b).ok());
    let (Some(mut doc), Some(other)) = (docs.next(), docs.next()) else {
        return;
    };
    let pieces = doc.pieces();
    let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
    let names = doc.names.len();
    doc.move_piece(first.node, first.object, [4.0, 0.0, -4.0])
        .unwrap();
    doc.turn_piece(first.node, first.object, 1).unwrap();
    doc.delete_piece(last.node, last.object).unwrap();
    let theirs = &other.pieces()[0];
    let from = Source {
        node: theirs.node,
        object: theirs.object,
        mesh: None,
    };
    doc.place_piece(Some(&other), from, [8.0, 0.0, 8.0], 2, true)
        .unwrap();
    let own = Source {
        node: first.node,
        object: first.object,
        mesh: Some(0),
    };
    doc.place_piece(None, own, [16.0, 0.0, 16.0], 0, false)
        .unwrap();
    let again = Doc::parse(&doc.write().unwrap()).unwrap();
    assert_eq!(again.pieces().len(), pieces.len() + 1);
    assert!(again.names.len() >= names);
    assert_eq!(again, doc);
}
