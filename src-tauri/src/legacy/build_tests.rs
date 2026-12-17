//! Rebuild, Build from a folder and New client, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::archive::extract::extract_entries_with;
use studio_formats::sah::Sah;
use studio_formats::sah::build::Written;

use super::build::{Plan, from_folder, message, new_client, rebuild, run};
use super::tests::{client, state};
use crate::commands::legacy_open::{open, tree_of};
use crate::error::CommandResult;
use crate::state::AppState;

pub(super) fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// What a folder holds, all the way down, with sizes, and with times for its files (NTFS updates a folder's own time
/// lazily).
pub(super) fn listing(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    super::tests::listing(dir)
        .into_iter()
        .map(|(path, len, time)| {
            let time = time.filter(|_| path.is_file());
            (path, len, time)
        })
        .collect()
}

/// The words of a refused plan.
pub(super) fn refusal(plan: CommandResult<Plan>) -> String {
    match plan {
        Err(e) => e.message,
        Ok(plan) => panic!("not refused: into {}", plan.out.chosen.display()),
    }
}

/// A build from `input`, planned with no Cancel.
pub(super) fn folder_plan(
    state: &AppState,
    input: &Path,
    episode: u8,
    out: &Path,
) -> CommandResult<Plan> {
    from_folder(state, input, episode, out, &never()).map(|plan| plan.expect("not cancelled"))
}

pub(super) fn ran(plan: &Plan) -> Written {
    run(plan, &never(), |_, _, _| {}).unwrap().written
}

/// Every entry of the client whose index is `sah`, opened as the app opens it: its name bytes and its bytes, in the
/// index's order.
pub(super) fn entries(state: &AppState, sah: &Path) -> Vec<(Vec<u8>, Vec<u8>)> {
    let id = open(state, sah).unwrap().id;
    let opened = state.archive(id).unwrap();
    let pack = &opened.pack;
    (0..pack.entries().len())
        .map(|i| {
            (
                pack.entry_name_bytes(i).unwrap().to_vec(),
                pack.read_entry(i).unwrap(),
            )
        })
        .collect()
}

/// The files below `root`, by their path below it (`\` between folders), with their bytes.
pub(super) fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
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

/// The client open as `id` extracted whole into a new folder in `into`: its `Data` folder.
pub(super) fn extracted(state: &AppState, id: u64, into: &Path) -> PathBuf {
    let (opened, plan) =
        super::extract::plan(state, id, &[], &[], into, false, "2026-12-11 14.05.33").unwrap();
    let report = extract_entries_with(
        &opened.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &never(),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(report.failed, 0, "{:?}", report.first_failure);
    plan.data
}

/// A rebuild writes a new pair with every entry of the client, its name bytes and its bytes in the index's order (the
/// earlier copy of a path held twice, the colliding names, the odd bytes and the empty folder too), its files packed
/// from offset 0; the client it read is left as it was, in both layouts.
#[test]
fn a_rebuild_reads_the_client_and_leaves_it_as_it_was() {
    for ep8 in [false, true] {
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let dir = tempfile::tempdir().unwrap();
        let sah = client(&dir.path().join("Client"), ep8);
        let before = listing(dir.path());
        let id = open(&state, &sah).unwrap().id;
        let out = tempfile::tempdir().unwrap();

        let plan = rebuild(&state, id, out.path()).unwrap();
        let written = ran(&plan);

        let new = out.path().join("data.sah");
        let old = entries(&state, &sah);
        assert_eq!(entries(&state, &new), old, "ep8 {ep8}");
        assert_eq!(
            (written.files, written.cancelled),
            (old.len(), false),
            "ep8 {ep8}"
        );
        let (was, now) = (Sah::read(&sah).unwrap(), Sah::read(&new).unwrap());
        assert_eq!(
            now.folder_count(),
            was.folder_count(),
            "the empty folder stays"
        );
        let mut at = 0;
        for ((name, file), (old_name, old_file)) in now.files().iter().zip(was.files()) {
            assert_eq!(
                (name, file.size, file.kept, file.offset),
                (&old_name, old_file.size, old_file.kept, at)
            );
            at += u64::from(file.size);
        }
        assert_eq!(
            listing(dir.path()),
            before,
            "ep8 {ep8}: the client is as it was"
        );
    }
}

/// The output folder is refused before anything is written when it holds a pair (either file, any letter case), lies
/// in or under the client a rebuild reads or the folder a build reads, or in another client's folder.
#[test]
fn over_a_pair_or_inside_the_input_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let sah = client(&dir.path().join("Client"), false);
    let other = client(&dir.path().join("Other"), true);
    let id = open(&state, &sah).unwrap().id;
    let input = dir.path().join("Data");
    std::fs::create_dir_all(input.join("Item")).unwrap();
    std::fs::write(input.join("Item").join("a.txt"), b"A").unwrap();
    let only_saf = dir.path().join("Saf");
    std::fs::create_dir(&only_saf).unwrap();
    std::fs::write(only_saf.join("DATA.SAF"), b"KEEP").unwrap();
    let only_sah = dir.path().join("Sah");
    std::fs::create_dir(&only_sah).unwrap();
    std::fs::write(only_sah.join("data.sah"), b"KEEP").unwrap();
    let client_folder = sah.parent().unwrap().to_path_buf();
    let other_folder = other.parent().unwrap().join("Sub");
    std::fs::create_dir(client_folder.join("Sub")).unwrap();
    std::fs::create_dir(&other_folder).unwrap();
    let before = listing(dir.path());

    let refused = [
        refusal(rebuild(&state, id, &client_folder)),
        refusal(rebuild(&state, id, &client_folder.join("Sub"))),
        refusal(rebuild(&state, id, &only_saf)),
        refusal(folder_plan(&state, &input, 4, &input)),
        refusal(folder_plan(&state, &input, 8, &input.join("Item"))),
        refusal(folder_plan(&state, &input, 5, &only_sah)),
        refusal(folder_plan(&state, &input, 6, &other_folder)),
        refusal(new_client(&state, 4, &only_sah)),
        refusal(new_client(&state, 8, &only_saf)),
        refusal(new_client(&state, 6, &client_folder)),
    ];
    for (i, words) in refused.iter().enumerate() {
        assert!(!words.is_empty(), "{i}");
    }
    assert!(refused[1].contains("inside"), "{}", refused[1]);
    assert!(
        refused[3].contains("folder it builds from"),
        "{}",
        refused[3]
    );
    assert!(
        refused[4].contains("folder it builds from"),
        "{}",
        refused[4]
    );
    assert!(refused[2].contains("never written over"), "{}", refused[2]);
    assert!(refused[6].contains("old client"), "{}", refused[6]);
    assert_eq!(listing(dir.path()), before, "nothing was written");
}

/// A new empty client, in either layout, is written, read back, and opens with its Data root and no file.
#[test]
fn an_empty_client_opens() {
    for episode in [4, 5, 6, 8] {
        let ep8 = episode == 8;
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let out = tempfile::tempdir().unwrap();
        let other = refusal(new_client(&state, 7, out.path()));
        assert!(other.contains("Episode 7"), "{other}");
        let written = ran(&new_client(&state, episode, out.path()).unwrap());
        assert_eq!((written.files, written.bytes), (0, 0));
        let view = open(&state, &out.path().join("data.sah")).unwrap();
        let nodes = tree_of(&state, view.id).unwrap();
        assert_eq!(nodes.len(), 1, "ep8 {ep8}");
        assert_eq!((nodes[0].files, nodes[0].folders), (0, 0), "ep8 {ep8}");
        assert_eq!(
            Sah::read(&out.path().join("data.sah")).unwrap().version,
            u32::from(ep8)
        );
    }
}

/// A folder of files built in either layout, opened and extracted again, gives the same files and bytes (a name with a
/// byte above 127 and an empty file too); the folder it read is left as it was.
#[test]
fn a_folder_builds_and_extracts_back_the_same() {
    for ep8 in [false, true] {
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("Data");
        std::fs::create_dir_all(input.join("Item").join("3DO")).unwrap();
        std::fs::create_dir_all(input.join("world")).unwrap();
        std::fs::write(input.join("readme.txt"), b"hello").unwrap();
        std::fs::write(
            input.join("Item").join("3DO").join("10051\u{e9}.3do"),
            b"MESH",
        )
        .unwrap();
        std::fs::write(input.join("Item").join("empty.dds"), b"").unwrap();
        std::fs::write(input.join("world").join("0.wld"), b"WLD").unwrap();
        let before = listing(dir.path());
        let out = tempfile::tempdir().unwrap();

        let plan = folder_plan(&state, &input, if ep8 { 8 } else { 5 }, out.path()).unwrap();
        assert_eq!((plan.left_out_count, plan.left_out.len()), (0, 0));
        let written = ran(&plan);
        assert_eq!((written.files, written.bytes), (4, 12), "ep8 {ep8}");

        let new = out.path().join("data.sah");
        assert_eq!(Sah::read(&new).unwrap().version, u32::from(ep8));
        let id = open(&state, &new).unwrap().id;
        let back = tempfile::tempdir().unwrap();
        let data = extracted(&state, id, back.path());
        assert_eq!(files(&data), files(&input), "ep8 {ep8}");
        assert_eq!(
            listing(dir.path()),
            before,
            "ep8 {ep8}: the folder is as it was"
        );
    }
}

/// A folder holding a key file, or a client's data.sah or data.saf, is not built from; the refusal names no key.
#[test]
fn a_folder_holding_a_key_or_a_client_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (folder, name, words) in [
        ("Keyed", "Item\\secret.key", "key material"),
        ("Paired", "Item\\data.saf", "data.saf"),
    ] {
        let input = dir.path().join(folder);
        std::fs::create_dir_all(input.join("Item")).unwrap();
        std::fs::write(input.join("a.txt"), b"A").unwrap();
        std::fs::write(input.join(name.replace('\\', "/")), b"X").unwrap();
        let refused = refusal(folder_plan(&state, &input, 4, out.path()));
        assert!(refused.contains(words), "{refused}");
        assert!(!refused.contains("secret"), "{refused}");
    }
    assert!(listing(out.path()).is_empty());
}

/// A file the game cannot ask for by its name (here a character Windows-1252 lacks) is left out and named.
#[test]
fn files_left_out_are_named() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    std::fs::write(input.join("\u{65e5}.txt"), b"B").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &input, 6, out.path()).unwrap();
    assert_eq!(plan.left_out, ["\u{65e5}.txt"]);
    assert_eq!(plan.left_out_count, 1);
    let ran = run(&plan, &never(), |_, _, _| {}).unwrap();
    assert_eq!(ran.written.files, 1);
    let words = message(&plan, &ran);
    assert!(words.contains("read back whole"), "{words}");
    assert!(
        words.contains("1 left out") && words.contains("\u{65e5}.txt"),
        "{words}"
    );
    assert!(words.contains("letter case"), "{words}");
}

/// A Cancel leaves the output folder as it was.
#[test]
fn a_cancel_leaves_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let out = tempfile::tempdir().unwrap();
    let plan = rebuild(&state, id, out.path()).unwrap();
    let ran = run(&plan, &AtomicBool::new(true), |_, _, _| {}).unwrap();
    assert!(ran.written.cancelled);
    assert!(listing(out.path()).is_empty());
    assert!(message(&plan, &ran).starts_with("Cancelled: nothing was kept"));
}

/// A client in `dir` whose `data.saf` is `saf` bytes long (sized, never written) and whose files are `files`
/// (name, offset, size), in EP4's layout or EP8's.
fn sized_client(dir: &Path, ep8: bool, saf: u64, files: &[(&str, u64, u32)]) -> PathBuf {
    let files = files
        .iter()
        .map(|&(name, offset, size)| studio_formats::sah::SahFile {
            name: [name.as_bytes(), b"\0"].concat(),
            offset,
            size,
            kept: 0,
        })
        .collect();
    let index = Sah {
        version: u32::from(ep8),
        reserved: [0; 40],
        root: super::tests::folder(if ep8 { b"data" } else { b"" }, files, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::File::create(dir.join("data.saf"))
        .unwrap()
        .set_len(saf)
        .unwrap();
    dir.join("data.sah")
}

/// A version-0 client (EP4 to EP6's layout, no byte telling which) never comes out with a data.saf past
/// 4 GiB unless it is built for EP6, or rebuilt from a client whose own data.saf is past 4 GiB already, as EP6's is;
/// EP8's layout is outside the rule. Refused before a byte is written: the big files are only sized, never read.
#[test]
fn a_version_0_client_comes_out_past_4_gib_only_for_ep6() {
    const PART: u32 = 2_200_000_000;
    let profile = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    // declared after the folders so it drops first: an open client holds its data.saf, and Windows keeps a folder
    // with an open file, leaving 8.2 GB in the temp folder every run
    let state = state(profile.path());
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    for name in ["a.bin", "b.bin"] {
        std::fs::File::create(input.join(name))
            .unwrap()
            .set_len(u64::from(PART))
            .unwrap();
    }
    for episode in [4, 5] {
        let refused = refusal(folder_plan(&state, &input, episode, out.path()));
        assert!(refused.contains("past 4 GiB"), "{refused}");
    }
    for episode in [6, 8] {
        assert!(
            folder_plan(&state, &input, episode, out.path()).is_ok(),
            "EP{episode}"
        );
    }

    let both_at_0 = [("a.bin", 0, PART), ("b.bin", 0, PART)];
    for ep8 in [false, true] {
        let shared = sized_client(
            &dir.path().join(format!("Shared{ep8}")),
            ep8,
            u64::from(PART),
            &both_at_0,
        );
        let id = open(&state, &shared).unwrap().id;
        let plan = rebuild(&state, id, out.path());
        match ep8 {
            false => assert!(refusal(plan).contains("past 4 GiB")),
            true => assert!(plan.is_ok()),
        }
    }
    let past = sized_client(
        &dir.path().join("Past"),
        false,
        2 * u64::from(PART),
        &[("a.bin", 0, PART), ("b.bin", u64::from(PART), PART)],
    );
    let id = open(&state, &past).unwrap().id;
    assert!(rebuild(&state, id, out.path()).is_ok());
    assert!(listing(out.path()).is_empty());
}

/// A folder extracted from EP6 holds `fire_r2.dds` and `FireA02.dds`, whose names
/// have one hash; built as listed, the game would read fire_r2's bytes for both. Refused before a write, naming both.
#[test]
fn name_hash_twins_in_the_folder_are_refused_before_a_write() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir_all(input.join("Effect")).unwrap();
    std::fs::write(input.join("Effect").join("fire_r2.dds"), b"FIRE_R2").unwrap();
    std::fs::write(input.join("Effect").join("FireA02.dds"), b"FIREA02").unwrap();
    std::fs::write(input.join("xa"), b"X").unwrap();
    let out = tempfile::tempdir().unwrap();
    for episode in [4, 5, 6, 8] {
        let refused = refusal(folder_plan(&state, &input, episode, out.path()));
        assert!(
            refused.contains("Effect\\FireA02.dds") && refused.contains("Effect\\fire_r2.dds"),
            "{refused}"
        );
    }
    assert!(listing(out.path()).is_empty());
}

/// A file of 4 GiB or more (sized, never written) is refused in its own words, not left out as a bad name.
#[test]
fn a_file_of_4_gib_is_refused_in_its_own_words() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::File::create(input.join("huge.bin"))
        .unwrap()
        .set_len(1 << 32)
        .unwrap();
    let out = tempfile::tempdir().unwrap();
    let refused = refusal(folder_plan(&state, &input, 8, out.path()));
    assert!(
        refused.contains("huge.bin") && refused.contains("4 GiB"),
        "{refused}"
    );
    assert!(!refused.contains("ask for"), "{refused}");
}

/// A Cancel while the folder is read stops the build there; nothing is written.
#[test]
fn a_cancel_while_the_folder_is_read_leaves_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    let out = tempfile::tempdir().unwrap();
    let planned = from_folder(&state, &input, 4, out.path(), &AtomicBool::new(true)).unwrap();
    assert!(planned.is_none());
    assert!(listing(out.path()).is_empty());
}
