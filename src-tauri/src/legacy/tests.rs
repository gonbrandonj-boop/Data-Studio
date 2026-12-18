//! Opening an old client without a project, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::file_name::decode_ansi;
use studio_formats::sah::{Folder, Sah, SahFile, name_text};

use super::places;
use crate::commands::legacy_open::{folder_rows, open, tree_of};
use crate::state::AppState;

/// A `data.saf` being filled, file by file.
#[derive(Default)]
pub(super) struct Saf(pub(super) Vec<u8>);

impl Saf {
    pub(super) fn file(&mut self, name: &[u8], bytes: &[u8]) -> SahFile {
        let offset = self.0.len() as u64;
        self.0.extend(bytes);
        SahFile {
            name: [name, b"\0"].concat(),
            offset,
            size: u32::try_from(bytes.len()).unwrap(),
            kept: 0,
        }
    }
}

pub(super) fn folder(name: &[u8], files: Vec<SahFile>, folders: Vec<Folder>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    }
}

/// A client in `dir` as the samples have them: EP4's (`ep8` false: version 0, an empty root) or EP8's (version 1, root
/// `data`, a folder named `????`, the colliding pair the other way round). A name with bytes above 127, a path held
/// twice, two names whose hashes collide, an empty folder.
pub(crate) fn client(dir: &Path, ep8: bool) -> PathBuf {
    client_made(dir, ep8, false)
}

/// The client [`client`] makes, its `world\dungeon` holding `B.dg` twice as well, spelled exactly alike (`DEAD`, then
/// `LIVE`, the copy the game reads), as EP4 and EP5 hold four such pairs.
pub(crate) fn client_with_copies(dir: &Path, ep8: bool) -> PathBuf {
    client_made(dir, ep8, true)
}

fn client_made(dir: &Path, ep8: bool, copies: bool) -> PathBuf {
    let mut saf = Saf::default();
    let readme = saf.file(b"readme.txt", b"hello");
    let fire = |saf: &mut Saf| {
        let r2 = (b"fire_r2.dds".as_slice(), b"FIRE-R2".as_slice());
        let a02 = (b"FireA02.dds".as_slice(), b"FIREA02".as_slice());
        let (first, last) = if ep8 { (a02, r2) } else { (r2, a02) };
        vec![
            saf.file(first.0, first.1),
            saf.file(b"b.dds", b"B"),
            saf.file(last.0, last.1),
        ]
    };
    let effect = folder(
        b"Effect",
        vec![],
        vec![folder(b"DDS", fire(&mut saf), vec![])],
    );
    let item = folder(
        b"Item",
        vec![],
        vec![folder(
            b"3DO",
            vec![saf.file(b"10051\xbf\xf8.3do", b"MESH")],
            vec![],
        )],
    );
    let mut dg = vec![saf.file(b"A.dg", b"OLD"), saf.file(b"a.dg", b"NEW")];
    if copies {
        dg.extend([saf.file(b"B.dg", b"DEAD"), saf.file(b"B.dg", b"LIVE")]);
    }
    let dungeon = folder(b"dungeon", dg, vec![]);
    let mut top = vec![
        effect,
        item,
        folder(b"world", vec![], vec![dungeon]),
        folder(b"Empty", vec![], vec![]),
    ];
    if ep8 {
        let option = folder(b"????", vec![saf.file(b"????01.dds", b"Q")], vec![]);
        top.push(folder(b"interface", vec![], vec![option]));
    }
    let index = Sah {
        version: u32::from(ep8),
        reserved: [0; 40],
        root: folder(if ep8 { b"data" } else { b"" }, vec![readme], top),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// An app state whose local profile is `profile`, no project open.
pub(super) fn state(profile: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(profile.to_path_buf());
    state
}

/// What a folder holds, all the way down, with sizes and times.
pub(super) fn listing(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let meta = entry.metadata().unwrap();
        out.push((entry.path(), meta.len(), meta.modified().ok()));
        if meta.is_dir() {
            out.extend(listing(&entry.path()));
        }
    }
    out.sort();
    out
}

pub(super) fn refusal<T: std::fmt::Debug>(result: crate::error::CommandResult<T>) -> String {
    result.unwrap_err().message
}

/// Every entry is listed once, in its folder, with its name bytes, its offset and size, and the bytes of `data.saf` at
/// them; picking `data.saf` opens its `data.sah`.
#[test]
fn every_entry_is_listed_once_with_its_name_bytes_and_the_safs_bytes() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let sah = client(&dir.path().join("EP"), ep8);
        let index = Sah::read(&sah).unwrap();
        let saf = std::fs::read(sah.with_extension("saf")).unwrap();
        let state = state(&dir.path().join("profile"));

        let view = open(&state, &sah.with_extension("saf")).unwrap();
        assert_eq!(view.path, sah, "data.saf opens its data.sah");
        let facts = view.client.as_ref().expect("an old client");
        assert_eq!(
            (facts.version, facts.files, facts.folders),
            (u32::from(ep8), index.files().len(), index.folder_count())
        );
        let archive = state.archive(view.id).unwrap();

        let mut listed = Vec::new();
        for (at, node) in tree_of(&state, view.id).unwrap().iter().enumerate() {
            let rows = folder_rows(&state, view.id, at).unwrap();
            assert_eq!(rows.len(), node.files, "{}", node.name);
            for row in rows {
                let (full, file) = &index.files()[row.index];
                assert_eq!(
                    archive.pack.entry_name_bytes(row.index),
                    Some(full.as_slice())
                );
                let name = name_text(&file.name);
                assert!(full.ends_with(name));
                assert_eq!(row.name, decode_ansi(name));
                assert_eq!((row.offset, row.size), (file.offset, u64::from(file.size)));
                let start = usize::try_from(file.offset).unwrap();
                let bytes = &saf[start..start + file.size as usize];
                assert_eq!(
                    archive.pack.read_entry(row.index).unwrap(),
                    bytes,
                    "{}",
                    row.name
                );
                listed.push(row.index);
            }
        }
        listed.sort_unstable();
        assert_eq!(listed, (0..index.files().len()).collect::<Vec<_>>());

        let odd = |name: &str| {
            let nodes = tree_of(&state, view.id).unwrap();
            (0..nodes.len())
                .flat_map(|at| folder_rows(&state, view.id, at).unwrap())
                .find(|r| r.name == name)
                .unwrap()
        };
        let mesh = odd("10051\u{bf}\u{f8}.3do");
        assert_eq!(
            mesh.name_bytes.as_deref(),
            Some("31 30 30 35 31 BF F8 2E 33 64 6F")
        );
        assert_eq!(archive.pack.read_entry(mesh.index).unwrap(), b"MESH");
        assert_eq!(odd("readme.txt").name_bytes, None);
        if ep8 {
            assert_eq!(
                odd("????01.dds").name_bytes.as_deref(),
                Some("3F 3F 3F 3F 30 31 2E 64 64 73")
            );
        }
    }
}

/// One `Data` root for every episode: EP8's root folder, `data`, is that root; folders keep their counts and names,
/// an empty one too.
#[test]
fn the_tree_has_one_data_root_and_counts_each_folders_folders_and_files() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let sah = client(&dir.path().join("EP"), ep8);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        let nodes = tree_of(&state, id).unwrap();
        let root = &nodes[0];
        assert_eq!(
            (root.name.as_str(), root.parent, root.files),
            ("Data", None, 1)
        );
        assert_eq!(root.folders, if ep8 { 5 } else { 4 });
        let named: Vec<_> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(!named.contains(&"data"), "{named:?}");
        let dds = nodes.iter().position(|n| n.name == "DDS").unwrap();
        let effect = nodes[dds].parent.unwrap();
        assert_eq!(
            (nodes[effect].name.as_str(), nodes[effect].parent),
            ("Effect", Some(0))
        );
        assert_eq!((nodes[dds].folders, nodes[dds].files), (0, 3));
        let empty = nodes.iter().find(|n| n.name == "Empty").unwrap();
        assert_eq!((empty.folders, empty.files), (0, 0));
        if ep8 {
            let question = nodes.iter().find(|n| n.name == "????").unwrap();
            assert_eq!(question.name_bytes.as_deref(), Some("3F 3F 3F 3F"));
        }
    }
}

/// A missing `data.saf` or `data.sah` is named; anything else is refused in words, and nothing is kept for it.
#[test]
fn a_missing_saf_or_sah_is_named_and_nothing_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let sah = client(&dir.path().join("EP"), false);
    std::fs::remove_file(sah.with_extension("saf")).unwrap();
    assert!(refusal(open(&state, &sah)).contains("There is no data.saf beside data.sah"));

    let saf = client(&dir.path().join("EP5"), false).with_extension("saf");
    std::fs::remove_file(saf.with_extension("sah")).unwrap();
    assert!(refusal(open(&state, &saf)).contains("There is no data.sah beside data.saf"));

    let other = dir.path().join("game.exe");
    std::fs::write(&other, b"MZ").unwrap();
    assert!(
        refusal(open(&state, &other)).contains("Choose a client's data.sah, data.saf or data.spk")
    );
    assert!(!profile.exists());
    assert!(places::recent(&profile).is_empty());
}

/// The work folder is in the local profile, never in or under the client's folder: a client whose folder holds the
/// profile is refused before anything is written, and the client's folder is never written.
#[test]
fn the_work_folder_is_never_under_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let sah = client(&dir.path().join("EP"), false);
    let before = listing(&dir.path().join("EP"));
    let state = state(&profile);
    let view = open(&state, &sah).unwrap();
    let place = &view.client.as_ref().unwrap().place;
    let work = places::folder(&profile, place);
    assert!(work.starts_with(profile.join(crate::edition::NAME).join("places")));
    assert!(work.join("place.json").is_file());
    assert_eq!(
        crate::project::depth_below(&work, &dir.path().join("EP")),
        None
    );
    assert_eq!(
        listing(&dir.path().join("EP")),
        before,
        "nothing is written beside the client"
    );

    let home = dir.path().join("home");
    let inside = client(&home, false);
    let before = listing(&home);
    let elsewhere = super::tests::state(&home.join("AppData").join("Local"));
    let refused = refusal(open(&elsewhere, &inside));
    assert!(refused.contains("inside the client's folder"), "{refused}");
    assert_eq!(
        listing(&home),
        before,
        "nothing is written into the client's folder"
    );
    let place = places::Place {
        id: places::id_of(&inside),
        kind: places::PlaceKind::Client,
        path: inside.clone(),
        name: "home".into(),
        opened_ms: 1,
        index_sha256: String::new(),
        saf_bytes: 0,
    };
    assert!(places::record(&home.join("AppData").join("Local"), &place).is_err());
    assert_eq!(listing(&home), before);
}

/// Recent lists every place, the latest first, and names one that is gone and why.
#[test]
fn a_gone_place_is_named_in_recent() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let ep4 = client(&dir.path().join("EP4"), false);
    let ep8 = client(&dir.path().join("EP8"), true);
    let ep4_id = open(&state, &ep4).unwrap().id;
    std::thread::sleep(std::time::Duration::from_millis(5));
    let ep8_id = open(&state, &ep8).unwrap().id;
    let names = |list: &[places::RecentPlace]| {
        list.iter()
            .map(|p| (p.place.name.clone(), p.gone.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&places::recent(&profile)),
        [("EP8".into(), None), ("EP4".into(), None)]
    );

    // An open client's files are held: each client closes before its files go.
    crate::commands::archive::close(&state, ep8_id).unwrap();
    std::fs::remove_file(ep8.with_extension("saf")).unwrap();
    crate::commands::archive::close(&state, ep4_id).unwrap();
    std::fs::remove_dir_all(dir.path().join("EP4")).unwrap();
    let recent = places::recent(&profile);
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].place.path, ep8);
    assert_eq!(
        recent[0].gone.as_deref(),
        Some("There is no data.saf beside data.sah")
    );
    assert_eq!(recent[1].place.name, "EP4");
    let gone = recent[1].gone.as_deref().unwrap();
    assert!(
        gone.contains("is not there any more") && gone.contains("data.sah"),
        "{gone}"
    );
}

/// The earlier of a path held twice is listed, marked as not read by the game. Of two names whose hashes
/// collide in one folder, the earlier is marked with the name the game reads for it. Each shows its own bytes.
#[test]
fn shadowed_and_colliding_names_are_marked() {
    for ep8 in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &client(&dir.path().join("EP"), ep8))
            .unwrap()
            .id;
        let nodes = tree_of(&state, id).unwrap();
        let rows = |name: &str| {
            folder_rows(
                &state,
                id,
                nodes.iter().position(|n| n.name == name).unwrap(),
            )
            .unwrap()
        };
        let marks = |name: &str| {
            rows(name)
                .into_iter()
                .map(|r| (r.name, r.mark))
                .collect::<Vec<_>>()
        };
        let shadowed = marks("dungeon");
        assert!(
            shadowed[0]
                .1
                .as_deref()
                .is_some_and(|m| m.starts_with("Not read by the game")),
            "{shadowed:?}"
        );
        assert_eq!(shadowed[1], ("a.dg".into(), None));
        let reads = |name: &str| Some(format!("the game reads {name} for this name"));
        let expected = if ep8 {
            [
                ("FireA02.dds", reads("fire_r2.dds")),
                ("b.dds", None),
                ("fire_r2.dds", None),
            ]
        } else {
            [
                ("fire_r2.dds", reads("FireA02.dds")),
                ("b.dds", None),
                ("FireA02.dds", None),
            ]
        };
        let expected: Vec<_> = expected
            .into_iter()
            .map(|(n, m)| (n.to_owned(), m))
            .collect();
        assert_eq!(marks("DDS"), expected);
        let archive = state.archive(id).unwrap();
        let own: Vec<_> = rows("DDS")
            .iter()
            .map(|r| archive.pack.read_entry(r.index).unwrap())
            .collect();
        let fire = if ep8 {
            [&b"FIREA02"[..], b"B", b"FIRE-R2"]
        } else {
            [&b"FIRE-R2"[..], b"B", b"FIREA02"]
        };
        assert_eq!(own, fire);
    }
}

/// A client opens once, whichever of its two files is picked.
#[test]
fn a_client_opens_once() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(&dir.path().join("EP"), true);
    let first = open(&state, &sah).unwrap();
    let again = open(&state, &sah.with_extension("saf")).unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(state.archives.read().unwrap().len(), 1);
}
