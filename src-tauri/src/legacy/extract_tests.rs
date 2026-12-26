//! Extracting an old client's files and opening a folder of them, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use studio_formats::archive::extract::{ExtractReport, extract_entries_with};
use studio_formats::sah::{Sah, SahFile};
use studio_formats::sdata::envelope;

use super::changes::delete;
use super::changes_tests::{AT, seen};
use super::extract::{named, open_folder, plan};
use super::import::replace;
use super::places::{self, PlaceKind};
use super::save::save;
use super::tests::{Saf, client, folder, listing, state};
use crate::commands::extract_words::extract_message;
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// A local time as the page sends it, and the folder an extraction at it makes.
fn at(seconds: u64) -> (String, String) {
    let at = format!("2026-12-11 14.05.{seconds:02}");
    (at.clone(), format!("Extracted at {at}"))
}

/// The files below `root`, by their path below it (`\` between folders), with their bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().unwrap().is_dir() {
            for (below, bytes) in files(&entry.path()) {
                out.insert(format!("{name}\\{below}"), bytes);
            }
        } else {
            out.insert(name, std::fs::read(entry.path()).unwrap());
        }
    }
    out
}

/// Every file and folder below `root`.
fn paths(root: &Path) -> Vec<PathBuf> {
    listing(root).into_iter().map(|(path, ..)| path).collect()
}

/// Runs the extraction `plan` gives, to its end.
fn extract(
    state: &AppState,
    id: u64,
    files: &[usize],
    folders: &[usize],
    chosen: &Path,
    decrypt: bool,
    at: &str,
) -> (PathBuf, ExtractReport, Vec<String>) {
    let (archive, plan) = plan(state, id, files, folders, chosen, decrypt, at).unwrap();
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &never(),
        |_, _| {},
    )
    .unwrap();
    (plan.data, report, plan.left_out)
}

/// The tree's folder named `name`.
fn node(state: &AppState, id: u64, name: &str) -> usize {
    let nodes = tree_of(state, id).unwrap();
    nodes.iter().position(|n| n.name == name).unwrap()
}

/// A folder extracts with all it holds, below `<chosen>\Extracted at <time>\Data`, beside the files picked with it;
/// EP8's root folder (`data`) is that `Data`. The earlier copy of a path held twice is left out and named.
#[test]
fn a_folder_extracts_with_its_subtree() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &client(&dir.path().join("EP"), ep8))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let chosen = dir.path().join("out");
        std::fs::create_dir(&chosen).unwrap();

        let (now, made) = at(0);
        let effect = node(&state, id, "Effect");
        let (data, report, left_out) = extract(&state, id, &[0], &[effect], &chosen, false, &now);
        assert_eq!(data, chosen.join(&made).join("Data"));
        let written = files(&data);
        let names: Vec<&str> = written.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "Effect\\DDS\\FireA02.dds",
                "Effect\\DDS\\b.dds",
                "Effect\\DDS\\fire_r2.dds",
                "readme.txt"
            ],
            "ep8 {ep8}"
        );
        for i in 0..4 {
            let name = archive.pack.display_name(i);
            let shown = name.strip_prefix("data\\").unwrap_or(&name);
            assert_eq!(
                written[shown],
                archive.pack.read_entry(i).unwrap(),
                "{name}"
            );
        }
        assert_eq!((report.written, report.shadowed), (4, 0));
        assert!(left_out.is_empty());

        let (now, _) = at(1);
        let world = node(&state, id, "world");
        let (data, report, left_out) = extract(&state, id, &[], &[world], &chosen, false, &now);
        let written = files(&data);
        assert_eq!(written.keys().collect::<Vec<_>>(), ["world\\dungeon\\a.dg"]);
        assert_eq!(written["world\\dungeon\\a.dg"], b"NEW");
        assert_eq!((report.written, report.shadowed), (1, 1));
        let root = if ep8 { "data\\" } else { "" };
        assert_eq!(left_out, [format!("{root}world\\dungeon\\A.dg")]);

        let (now, _) = at(2);
        let (data, report, left_out) = extract(&state, id, &[], &[], &chosen, false, &now);
        let entries = archive.pack.entries().len();
        // EP8's `????01.dds` cannot be a Windows file name: it is counted and named.
        let failed = usize::from(ep8);
        assert_eq!(
            files(&data).len(),
            entries - 1 - failed,
            "all but the earlier A.dg"
        );
        assert_eq!(
            (report.written, report.shadowed, report.failed),
            (entries - 1 - failed, 1, failed)
        );
        if ep8 {
            let why = report.first_failure.unwrap();
            assert!(why.contains("????01.dds"), "{why}");
        }
        assert_eq!(left_out.len(), 1);
    }
}

/// "Decrypt SData" writes an enveloped `.SData` decrypted, and leaves a plain one, and any other file, as stored; off,
/// every file is written as stored.
#[test]
fn the_decrypt_box_decrypts_only_enveloped_sdata() {
    let dir = tempfile::tempdir().unwrap();
    let body = b"rows of the item table".repeat(7);
    let sealed = envelope::seal(&body).unwrap();
    let signed = [envelope::SIGNATURE.as_slice(), b"not a table"].concat();
    let mut saf = Saf::default();
    let item = saf.file(b"Item.SData", &sealed);
    let plain = saf.file(b"Plain.SData", b"plain rows");
    let lower = saf.file(b"NpcQuest.sdata", &sealed);
    let other = saf.file(b"Signed.bin", &signed);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![],
            vec![folder(b"Item", vec![item, plain, lower, other], vec![])],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let client = dir.path().join("EP5");
    std::fs::create_dir(&client).unwrap();
    std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(client.join("data.saf"), &saf.0).unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client.join("data.sah")).unwrap().id;

    let (now, _) = at(0);
    let (data, report, _) = extract(&state, id, &[], &[], dir.path(), false, &now);
    let stored = files(&data.join("Item"));
    assert_eq!(stored["Item.SData"], sealed);
    assert_eq!(stored["NpcQuest.sdata"], sealed);
    assert_eq!(stored["Plain.SData"], b"plain rows");
    assert_eq!(stored["Signed.bin"], signed);
    assert_eq!(report.written, 4);

    let (now, _) = at(1);
    let (data, report, _) = extract(&state, id, &[], &[], dir.path(), true, &now);
    let decrypted = files(&data.join("Item"));
    assert_eq!(decrypted["Item.SData"], body);
    assert_eq!(decrypted["NpcQuest.sdata"], body);
    assert_eq!(decrypted["Plain.SData"], b"plain rows");
    assert_eq!(decrypted["Signed.bin"], signed);
    assert_eq!((report.written, report.failed), (4, 0));
}

/// A folder of extracted files opens without a project of the user's, in the client view: a replace and a
/// remove wait for Save, which writes them into the folder and keeps the old files in the place's work folder, never
/// beside the folder. Recent lists the place, and names it when it is gone.
#[test]
fn old_files_are_kept_in_the_work_folder() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let data = dir
        .path()
        .join("EP5")
        .join("Extracted at 12.10.2026 9.15.44 PM")
        .join("Data");
    std::fs::create_dir_all(data.join("Item")).unwrap();
    std::fs::write(data.join("Item").join("Item.SData"), b"OLD").unwrap();
    std::fs::write(data.join("readme.txt"), b"hello").unwrap();
    let state = state(&profile);

    let view = open_folder(&state, &data, Some(false)).unwrap();
    let work = places::folder(
        &profile,
        &places::id_of(&crate::commands::archive::canonical(&data)),
    );
    assert!(work.starts_with(profile.join(crate::edition::NAME).join("places")));
    assert!(view.client.as_ref().is_some_and(|c| c.folder));
    assert!(state.project().is_err());

    let id = view.id;
    let archive = state.archive(id).unwrap();
    let entry = |name: &[u8]| {
        (0..archive.pack.entries().len())
            .find(|&i| archive.pack.entry_name_bytes(i) == Some(name))
            .unwrap()
    };
    let (item, readme) = (entry(b"Item\\Item.SData"), entry(b"readme.txt"));
    drop(archive);
    let new = dir.path().join("Item.SData");
    std::fs::write(&new, b"NEW").unwrap();
    replace(&state, id, &seen(&state, id), item, &new).unwrap();
    delete(&state, id, &seen(&state, id), &[readme], &[]).unwrap();
    assert_eq!(
        std::fs::read(data.join("Item").join("Item.SData")).unwrap(),
        b"OLD",
        "it waits for Save"
    );
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(
        std::fs::read(data.join("Item").join("Item.SData")).unwrap(),
        b"NEW"
    );
    assert!(!data.join("readme.txt").exists());
    let kept = |kind: &str| {
        let times: Vec<_> = std::fs::read_dir(work.join(kind)).unwrap().collect();
        assert_eq!(times.len(), 1, "{kind}");
        files(&times[0].as_ref().unwrap().path())
    };
    assert_eq!(kept("backup")["Item\\Item.SData"], b"OLD");
    assert_eq!(kept("deleted")["readme.txt"], b"hello");
    assert_eq!(
        paths(&dir.path().join("EP5")),
        [
            data.parent().unwrap().to_path_buf(),
            data.clone(),
            data.join("Item"),
            data.join("Item").join("Item.SData")
        ],
        "nothing is kept beside the folder"
    );

    let recent = places::recent(&profile);
    assert_eq!(recent.len(), 1);
    assert_eq!(
        (recent[0].place.kind, &recent[0].place.path, &recent[0].gone),
        (PlaceKind::Folder, &data, &None)
    );
    assert_eq!(
        open_folder(&state, &data, Some(false)).unwrap().id,
        id,
        "it opens again as the tab open now"
    );
    crate::commands::archive::close(&state, id).unwrap();
    std::fs::remove_dir_all(dir.path().join("EP5")).unwrap();
    let gone = places::recent(&profile)[0].gone.clone().unwrap();
    assert!(gone.contains("is not there any more"), "{gone}");
}

/// The chosen folder is refused when it is the client's folder or lies in it, or is or lies in another client's folder,
/// open or not, before anything is written.
#[test]
fn never_into_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client_dir = dir.path().join("EP4");
    let id = open(&state, &client(&client_dir, false)).unwrap().id;
    let other = dir.path().join("EP8");
    client(&other, true);
    for folder in [&client_dir, &other] {
        std::fs::create_dir(folder.join("sub")).unwrap();
    }
    let what = || [&client_dir, &other].map(|d| (paths(d), files(d)));
    let before = what();
    let (now, _) = at(0);
    let tries = [
        client_dir.clone(),
        client_dir.join("sub"),
        other.clone(),
        other.join("sub"),
    ];
    for chosen in &tries {
        let refused = plan(&state, id, &[], &[], chosen, false, &now)
            .err()
            .unwrap()
            .message;
        assert!(refused.contains("the studio never writes"), "{refused}");
    }
    open(&state, &other.join("data.sah")).unwrap();
    for chosen in &tries[2..] {
        assert!(plan(&state, id, &[], &[], chosen, false, &now).is_err());
    }
    assert_eq!(what(), before);
}

/// A folder chosen through a junction that leads into a client's folder, open or not, is refused
/// as the client's folder itself is, before anything is written.
#[test]
fn never_into_a_client_through_a_junction() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client_dir = dir.path().join("EP4");
    let id = open(&state, &client(&client_dir, false)).unwrap().id;
    let other = dir.path().join("EP8");
    client(&other, true);
    let mut links = Vec::new();
    for (folder, link) in [(&client_dir, "J4"), (&other, "J8")] {
        std::fs::create_dir(folder.join("sub")).unwrap();
        links.push(dir.path().join(link));
        super::build_guard_tests::junction(&dir.path().join(link), &folder.join("sub"));
    }
    let what = || [&client_dir, &other].map(|d| (paths(d), files(d)));
    let before = what();
    let (now, _) = at(0);
    for chosen in &links {
        let refused = plan(&state, id, &[], &[], chosen, false, &now)
            .err()
            .unwrap()
            .message;
        assert!(refused.contains("the studio never writes"), "{refused}");
    }
    assert_eq!(what(), before);
    for link in links {
        crate::legacy::build_guard_tests::remove_junction(&link);
    }
}

/// The page's time names the folder; anything but a date and a time is refused before anything is written.
#[test]
fn the_folder_is_named_by_the_local_time_the_page_sends() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), false))
        .unwrap()
        .id;
    let chosen = dir.path().join("out");
    std::fs::create_dir(&chosen).unwrap();
    let (_, plan) = plan(&state, id, &[], &[], &chosen, false, "2026-12-11 14.05.33").unwrap();
    assert_eq!(
        plan.data,
        chosen.join("Extracted at 2026-12-11 14.05.33").join("Data")
    );
    for bad in ["2026-12-11 14:05:33", "..\\..\\x", "2026-12-11 14.05.3", ""] {
        assert!(plan_refused(&state, id, &chosen, bad), "{bad}");
    }
    assert_eq!(paths(&chosen).len(), 1);
}

fn plan_refused(state: &AppState, id: u64, chosen: &Path, at: &str) -> bool {
    plan(state, id, &[], &[], chosen, false, at).is_err()
}

/// Nothing is extracted over a file: a folder of that name and time already there is refused and left as it is, and
/// a file in the way of an extraction is left and counted.
#[test]
fn never_over_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), false))
        .unwrap()
        .id;
    let chosen = dir.path().join("out");
    let (now, made) = at(0);
    let mine = chosen.join(&made).join("Data").join("readme.txt");
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, b"mine").unwrap();
    // Paths and bytes: NTFS updates a folder's time in its parent's listing late, so times are not compared.
    let what = || (paths(&chosen), files(&chosen));
    let before = what();
    let refused = plan(&state, id, &[], &[], &chosen, false, &now)
        .err()
        .unwrap()
        .message;
    assert!(refused.contains("is there already"), "{refused}");
    assert_eq!(what(), before);
    assert_eq!(std::fs::read(&mine).unwrap(), b"mine");

    let (now, _) = at(1);
    let (archive, plan) = plan(&state, id, &[], &[], &chosen, false, &now).unwrap();
    assert!(!plan.options.overwrite);
    std::fs::create_dir_all(&plan.data).unwrap();
    std::fs::write(plan.data.join("readme.txt"), b"mine").unwrap();
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &never(),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read(plan.data.join("readme.txt")).unwrap(),
        b"mine"
    );
    assert_eq!(report.skipped_existing, 1);
}

/// A Cancel stops between files: each file written is whole, nothing else is left, and the words say how many were
/// written.
#[test]
fn a_cancel_leaves_whole_files() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), false))
        .unwrap()
        .id;
    let (now, _) = at(0);
    let (archive, plan) = plan(&state, id, &[], &[], dir.path(), false, &now).unwrap();
    let cancel = AtomicBool::new(false);
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &cancel,
        |done, _| {
            if done == 2 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(report.cancelled);
    assert_eq!(report.written, 2);
    let written = files(&plan.data);
    assert_eq!(written.len(), 2, "{:?}", written.keys());
    for i in 0..2 {
        assert_eq!(
            written[&archive.pack.display_name(i)],
            archive.pack.read_entry(i).unwrap()
        );
    }
    let words = extract_message(&report);
    assert!(
        words.starts_with("2 written") && words.ends_with(", cancelled"),
        "{words}"
    );
}

/// A client in `dir` whose root holds `entries` (made with `saf`).
fn flat_client(dir: &Path, entries: Vec<SahFile>, saf: &Saf) -> PathBuf {
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", entries, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), &saf.0).unwrap();
    dir.join("data.sah")
}

/// With "Decrypt SData", a table whose envelope does not open is written as stored and named;
/// every failed file is named, not only the first, in plain words.
#[test]
fn an_envelope_that_does_not_open_is_written_as_stored_and_every_failure_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let mut damaged = envelope::seal(b"rows of the item table").unwrap();
    *damaged.last_mut().unwrap() ^= 0xFF;
    let mut saf = Saf::default();
    let entries = vec![
        saf.file(b"bad?name.dds", b"DDS"),
        saf.file(b"worse*name.dds", b"DDS"),
        saf.file(b"Item.SData", &damaged),
    ];
    let state = state(&dir.path().join("profile"));
    let sah = flat_client(&dir.path().join("EP5"), entries, &saf);
    let id = open(&state, &sah).unwrap().id;
    let (now, _) = at(0);
    let (data, report, _) = extract(&state, id, &[], &[], dir.path(), true, &now);
    assert_eq!(files(&data)["Item.SData"], damaged);
    assert_eq!((report.written, report.failed), (1, 2));
    assert_eq!(report.as_stored, ["Item.SData"]);
    let words = format!("{}{}", extract_message(&report), named(&report));
    for name in ["bad?name.dds", "worse*name.dds", "Item.SData"] {
        assert!(words.contains(name), "{words}");
    }
    assert!(
        words.contains("Windows cannot hold a ? in a file name"),
        "{words}"
    );
}

/// Two names the game holds apart but Windows takes for one (`é.dds`, `É.dds`): the second is not written,
/// and is named as failed, not counted as a file that was there already.
#[test]
fn names_windows_takes_for_one_are_named_not_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let mut saf = Saf::default();
    let entries = vec![
        saf.file(b"\xe9.dds", b"small"),
        saf.file(b"\xc9.dds", b"CAPITAL"),
    ];
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &flat_client(&dir.path().join("EP5"), entries, &saf))
        .unwrap()
        .id;
    let (now, _) = at(0);
    let (data, report, _) = extract(&state, id, &[], &[], dir.path(), false, &now);
    assert_eq!(
        (report.written, report.failed, report.skipped_existing),
        (1, 1, 0)
    );
    assert_eq!(files(&data).into_values().collect::<Vec<_>>(), [b"small"]);
    let words = format!("{}{}", extract_message(&report), named(&report));
    assert!(
        words.contains("\u{c9}.dds") && words.contains("same Windows name"),
        "{words}"
    );
}

/// A path longer than Windows' old 260 characters is written whole.
#[test]
fn a_path_longer_than_260_characters_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let name = format!("{}.txt", "n".repeat(190));
    let mut saf = Saf::default();
    let entries = vec![saf.file(name.as_bytes(), b"long")];
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &flat_client(&dir.path().join("EP5"), entries, &saf))
        .unwrap()
        .id;
    let chosen = dir.path().join("c".repeat(60)).join("d".repeat(60));
    std::fs::create_dir_all(&chosen).unwrap();
    let (now, _) = at(0);
    let (data, report, _) = extract(&state, id, &[], &[], &chosen, false, &now);
    assert!(data.join(&name).as_os_str().len() > 300);
    assert_eq!(
        (report.written, report.failed),
        (1, 0),
        "{:?}",
        report.first_failure
    );
    assert_eq!(std::fs::read(data.join(&name)).unwrap(), b"long");
}

/// A full disk stops the extraction, and its words still count what was written whole.
#[test]
fn a_full_disk_keeps_the_counts_in_the_words() {
    let full = "There is not enough space on the disk.";
    let report = ExtractReport {
        written: 3,
        bytes: 3 << 20,
        failed: 1,
        first_failure: Some(format!("x.dds: {full}")),
        failed_names: vec!["x.dds".into()],
        stopped: Some(full.into()),
        ..ExtractReport::default()
    };
    let words = format!("{}{}", extract_message(&report), named(&report));
    assert!(words.starts_with("3 written (3.0 MiB)"), "{words}");
    assert!(words.contains(&format!("then stopped: {full}")), "{words}");
}
