//! A named box taken out from the middle: the save stages the map and its label files as one change, each label line
//! re-pointed to its box's new row and the box's own lines gone; Undo takes all of them back. A label file in any
//! encoding is re-pointed and written back in it; a line naming no row is kept as it was.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::add_named_box;

use super::super::changes::Change;
use super::super::changes_tests::kept;
use super::super::map_edit_tests::field;
use super::super::route::bytes_now;
use super::super::route::tests::{client_of, entry, state};
use super::{Op, edit_view, save};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const WLD: &str = r"world\0.wld";

fn utf16(text: &str) -> Vec<u8> {
    let mut b = vec![0xFF, 0xFE];
    b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    b
}

/// A field with three named boxes, `Gate`, `Hill` and `Lake`, and the label files given.
fn opened(dir: &Path, labels: Vec<(&'static str, Vec<u8>)>) -> (AppState, u64, usize) {
    let mut wld = field(false);
    for name in [&b"Gate"[..], b"Hill", b"Lake"] {
        add_named_box(false, &mut wld, [0.0; 3], [1.0; 3], name, 0).unwrap();
    }
    let mut files = vec![("0.wld", wld)];
    files.extend(labels);
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP4"), &[("world", files)]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    (state, id, at)
}

fn out(row: usize) -> Op {
    Op::RemoveRow {
        list: "areas".into(),
        row,
        held: None,
        with_server: None,
    }
}

#[test]
fn a_named_box_out_of_the_middle_re_points_its_label_files_in_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n")),
        ("0_USA.txt", utf16("2\tLake\r\n1\tHill")),
        ("1.txt", utf16("1\tOther map")),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let saved = save(&state, id, at, &view.seen, &view.base, vec![out(1)], None).unwrap();
    assert!(saved.message.contains("0.txt"), "{}", saved.message);
    let now = |path: &str| bytes_now(&state, id, entry(&state, id, path)).unwrap();
    let boxes = read_wld(&now(WLD), false).unwrap().named_boxes;
    assert_eq!(
        boxes.iter().map(|b| b.name.as_slice()).collect::<Vec<_>>(),
        [&b"Gate"[..], b"Lake"]
    );
    assert_eq!(now(r"world\0.txt"), utf16("0\tGate\r\n1\tLake\r\n"));
    assert_eq!(now(r"world\0_USA.txt"), utf16("1\tLake\r\n"));
    assert_eq!(
        now(r"world\1.txt"),
        utf16("1\tOther map"),
        "another map's labels stay"
    );
    // One change: the map and both label files, staged together.
    let list = kept(&state, id);
    let replaced: Vec<_> = (list.changes.iter())
        .filter(|s| matches!(s.change, Change::Replace { .. }))
        .collect();
    assert_eq!(replaced.len(), 3);
    let first = replaced[0].id;
    assert!(
        replaced
            .iter()
            .all(|s| s.id == first || s.with == Some(first))
    );
}

#[test]
fn a_label_file_in_another_encoding_or_with_stray_characters_is_re_pointed_as_it_came() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("w0\tGate\r\nnotes\r\nw2\tLake")),
        ("0_GER.txt", b"0\tGate\r\n2\tL\xe4ke\r\n".to_vec()),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    save(&state, id, at, &view.seen, &view.base, vec![out(0)], None).unwrap();
    let now = |path: &str| bytes_now(&state, id, entry(&state, id, path)).unwrap();
    assert_eq!(now(r"world\0.txt"), utf16("notes\r\nw1\tLake"));
    assert_eq!(now(r"world\0_GER.txt"), b"1\tL\xe4ke\r\n");
}

#[test]
fn label_lines_past_the_last_box_are_on_the_problems_list_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n7\tPast\r\n")),
        ("0_GER.txt", b"2\tLake\r\n3\tAlso past".to_vec()),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let found = super::rows_past_problems(&state, id, at).unwrap();
    let words: Vec<&str> = found.iter().map(|p| p.words.as_str()).collect();
    assert_eq!(found.len(), 2, "{words:?}");
    assert!(
        words[0].contains(r"world\0.txt, line 2, names row 7"),
        "{}",
        words[0]
    );
    assert!(
        words[1].contains(r"world\0_GER.txt, line 2, names row 3"),
        "{}",
        words[1]
    );
    assert!(found.iter().all(|p| !p.error && p.list.is_empty()));
    // A box taken out keeps the line past the last as it was.
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    save(&state, id, at, &view.seen, &view.base, vec![out(0)], None).unwrap();
    let now = bytes_now(&state, id, entry(&state, id, r"world\0.txt")).unwrap();
    assert_eq!(now, utf16("7\tPast\r\n"));
}

#[test]
fn save_as_writes_the_re_pointed_label_files_beside_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n")),
        ("0_USA.txt", utf16("2\tLake\r\n1\tHill")),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let into = dir.path().join("out");
    std::fs::create_dir(&into).unwrap();
    // A file of that name that is not a label file is never replaced: nothing is written.
    std::fs::write(into.join("copy.txt"), b"my notes").unwrap();
    let target = into.join("copy.wld");
    let ops = || vec![out(1)];
    let e = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap_err();
    assert!(e.message.contains("not a label file"), "{}", e.message);
    assert!(!target.exists());
    assert_eq!(std::fs::read(into.join("copy.txt")).unwrap(), b"my notes");
    std::fs::remove_file(into.join("copy.txt")).unwrap();
    let saved = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap();
    assert!(saved.message.contains("copy_USA.txt"), "{}", saved.message);
    let boxes = read_wld(&std::fs::read(&target).unwrap(), false)
        .unwrap()
        .named_boxes;
    assert_eq!(boxes.len(), 2);
    let read = |n: &str| std::fs::read(into.join(n)).unwrap();
    assert_eq!(read("copy.txt"), utf16("0\tGate\r\n1\tLake\r\n"));
    assert_eq!(read("copy_USA.txt"), utf16("1\tLake\r\n"));
    // The client's own files stay as they were: a Save As stages nothing.
    assert!(kept(&state, id).changes.is_empty());
    // Saved again over its own label files: they are label files, so they are replaced.
    save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap();
}

#[test]
fn a_copy_into_a_chosen_folder_is_refused_when_a_label_file_of_its_name_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n"))];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let into = dir.path().join("out");
    std::fs::create_dir(&into).unwrap();
    let target = into.join("copy.wld");
    let free = |ops: Vec<Op>| super::target_free(&state, id, (at, WLD), &view.base, ops, &target);
    free(vec![out(1)]).unwrap();
    // A label file an earlier copy left: a save would take its place, so the copy is refused before any write.
    let old = utf16("0\tGate\r\n");
    std::fs::write(into.join("copy.txt"), &old).unwrap();
    let e = free(vec![out(1)]).unwrap_err();
    assert!(
        e.message.contains("copy.txt") && e.message.contains("is there already"),
        "{}",
        e.message
    );
    // With no edit that moves a label nothing is written beside the map, and the old file is in no one's way.
    free(Vec::new()).unwrap();
    std::fs::write(&target, b"an older map").unwrap();
    assert!(free(Vec::new()).unwrap_err().message.contains("copy.wld"));
    assert_eq!(std::fs::read(into.join("copy.txt")).unwrap(), old);
}

/// Windows refuses a rename over a file another program has open.
#[cfg(windows)]
#[test]
fn save_as_with_a_label_file_that_cannot_be_written_leaves_every_file_as_it_was() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n")),
        ("0_USA.txt", utf16("2\tLake\r\n1\tHill")),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let into = dir.path().join("out");
    std::fs::create_dir(&into).unwrap();
    let target = into.join("copy.wld");
    // A map and both its label files are there already.
    let there = [
        ("copy.txt", utf16("0\tOld\r\n")),
        ("copy.wld", b"what was there".to_vec()),
        ("copy_USA.txt", utf16("0\tOlder\r\n")),
    ];
    for (name, bytes) in &there {
        std::fs::write(into.join(name), bytes).unwrap();
    }
    let now = || {
        let mut all: Vec<(String, Vec<u8>)> = (std::fs::read_dir(&into).unwrap())
            .map(|e| e.unwrap())
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                (name, std::fs::read(e.path()).unwrap())
            })
            .collect();
        all.sort();
        all
    };
    let before = now();
    let go = || {
        save(
            &state,
            id,
            at,
            &view.seen,
            &view.base,
            vec![out(1)],
            Some(&target),
        )
    };
    // Whichever label file is held, the one written before it is put back and the map is never touched.
    for held in ["copy.txt", "copy_USA.txt"] {
        let hold = (std::fs::OpenOptions::new().read(true).share_mode(1))
            .open(into.join(held))
            .unwrap();
        let why = go().unwrap_err();
        for words in [
            "was not saved to",
            "its label file",
            held,
            "5 tries were made",
            "is as it was, and the edits are still here",
        ] {
            assert!(why.message.contains(words), "{words}: {}", why.message);
        }
        drop(hold);
        assert_eq!(now(), before, "{held}");
    }
    // Let go, the save goes through, and each file it replaced is kept.
    go().unwrap();
    let names: Vec<String> = now().into_iter().map(|(name, _)| name).collect();
    for kept in [
        "copy.txt.bak",
        "copy.txt.orig",
        "copy.wld.bak",
        "copy_USA.txt.orig",
    ] {
        assert!(names.iter().any(|n| n == kept), "{kept}: {names:?}");
    }
    let read = |n: &str| std::fs::read(into.join(n)).unwrap();
    assert_eq!(read("copy.txt.bak"), there[0].1);
    assert_eq!(read("copy.txt"), utf16("0\tGate\r\n1\tLake\r\n"));
}

/// A client's files by name: (name, bytes).
type Files = Vec<(String, Vec<u8>)>;

/// The top `world` folder's maps and text files of a real client: the folder client `STUDIO_FOLDER_CLIENT` (the folder
/// holding `data\`), the EP6-era `STUDIO_EP6_DATA` and `STUDIO_NOTORIOUS_DATA` (default `D:\NotoriousCaptureData`),
/// each holding `data.sah`. A client not there is passed over.
fn real_worlds() -> Vec<(&'static str, Files)> {
    use studio_formats::file_name::decode_ansi;
    use studio_formats::sah::{Saf, Sah};
    let wanted = |n: &str| {
        let n = n.to_ascii_lowercase();
        n.ends_with(".wld") || n.ends_with(".txt")
    };
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os("STUDIO_FOLDER_CLIENT") {
        let world = Path::new(&dir).join("data").join("world");
        let files = (std::fs::read_dir(&world).into_iter().flatten().flatten())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| wanted(n))
            .map(|n| (n.clone(), std::fs::read(world.join(&n)).unwrap()))
            .collect();
        out.push(("folder", files));
    }
    let indexed = [
        (
            "ep6",
            std::env::var_os("STUDIO_EP6_DATA").map(PathBuf::from),
        ),
        (
            "notorious",
            Some(
                std::env::var_os("STUDIO_NOTORIOUS_DATA")
                    .map_or_else(|| PathBuf::from(r"D:\NotoriousCaptureData"), PathBuf::from),
            ),
        ),
    ];
    for (name, dir) in indexed {
        let Some(dir) =
            dir.filter(|d| d.join("data.sah").is_file() && d.join("data.saf").is_file())
        else {
            continue;
        };
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let files = (index.files().into_iter())
            .map(|(path, e)| (decode_ansi(&path).replace('\\', "/"), e))
            .filter_map(|(p, e)| {
                let file = p.to_ascii_lowercase().strip_prefix("world/")?.to_owned();
                (!file.contains('/') && wanted(&file))
                    .then(|| (file, saf.read(e.offset, e.size).unwrap()))
            })
            .collect();
        out.push((name, files));
    }
    out
}

/// On the real clients, every map with label files and two named boxes or more, in a client of its own: its middle
/// named box taken out and the map saved as a copy writes each label file that changes beside the copy, re-pointed in
/// its own encoding with every other line kept; one that does not change is not written. The folder client's six maps
/// whose label files are ANSI or have a stray character before a row are among them.
#[test]
fn save_as_on_the_real_clients_writes_the_copys_label_files_re_pointed() {
    use studio_formats::legacy::world_write::box_labels::{is_label_of, moved_rows, relabel};
    let clients = real_worlds();
    if clients.is_empty() {
        eprintln!("skipped: no real client at hand");
        return;
    }
    for (client, files) in clients {
        let mut saved = Vec::new();
        for (map, wld) in files
            .iter()
            .filter(|(n, _)| n.to_ascii_lowercase().ends_with(".wld"))
        {
            let labels: Vec<&(String, Vec<u8>)> =
                files.iter().filter(|(n, _)| is_label_of(map, n)).collect();
            let Ok(was) = read_wld(wld, false).or_else(|_| read_wld(wld, true)) else {
                continue;
            };
            let count = was.named_boxes.len();
            if labels.is_empty() || count < 2 {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let state = state(&dir.path().join("profile"));
            let mut folder = vec![(map.as_str(), wld.clone())];
            folder.extend(labels.iter().map(|(n, b)| (n.as_str(), b.clone())));
            let sah = client_of(&dir.path().join("EP"), &[("world", folder)]);
            let id = open(&state, &sah).unwrap().id;
            let at = entry(&state, id, &format!(r"world\{map}"));
            let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
            let into = dir.path().join("out");
            std::fs::create_dir(&into).unwrap();
            let target = into.join("copy.wld");
            let middle = count / 2;
            save(
                &state,
                id,
                at,
                &view.seen,
                &view.base,
                vec![out(middle)],
                Some(&target),
            )
            .unwrap_or_else(|e| panic!("{client} {map}: {}", e.message));
            let moved = moved_rows(count, [(false, middle)]);
            let stem = map.len() - ".wld".len();
            for (name, bytes) in &labels {
                let copy = into.join(format!("copy{}", &name[stem..]));
                match relabel(bytes, &moved) {
                    Some(want) => {
                        assert_eq!(std::fs::read(&copy).unwrap(), want, "{client} {name}")
                    }
                    None => assert!(!copy.exists(), "{client} {name}"),
                }
            }
            assert_eq!(
                read_wld(&std::fs::read(&target).unwrap(), false)
                    .or_else(|_| read_wld(&std::fs::read(&target).unwrap(), true))
                    .unwrap()
                    .named_boxes
                    .len(),
                count - 1,
                "{client} {map}"
            );
            saved.push(map.to_ascii_lowercase());
        }
        println!(
            "{client}: {} maps saved as a copy with their label files",
            saved.len()
        );
        assert!(!saved.is_empty(), "{client}");
        if client == "folder" {
            for n in [48, 49, 71, 72, 102, 105] {
                assert!(saved.contains(&format!("{n}.wld")), "folder map {n}");
            }
        }
    }
}
