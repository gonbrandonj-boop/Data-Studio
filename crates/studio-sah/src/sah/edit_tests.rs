#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::edit::{self, Edit};
use super::edit_guard_tests::apply;
use super::{Folder, Sah, SahFile, name_text, testing::mini_client};
use crate::archive::ClientArchive;
use crate::crypto::sha256;

pub(super) const AT: &str = "2026-12-11 14.05.33";

pub(super) fn file(name: &[u8], offset: u64, size: u32) -> SahFile {
    SahFile {
        name: [name, b"\0"].concat(),
        offset,
        size,
        kept: 7,
    }
}

pub(super) fn folder(name: &[u8], files: Vec<SahFile>, folders: Vec<Folder>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    }
}

/// A free list of one record (`gone.dds`, the last 3 bytes of the client's `data.saf`) and its last dword.
fn free_list() -> Vec<u8> {
    let mut out = 1u32.to_le_bytes().to_vec();
    out.extend(9u32.to_le_bytes());
    out.extend(b"gone.dds\0");
    out.extend(17u64.to_le_bytes());
    out.extend(3u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(3u32.to_le_bytes());
    out
}

/// A client in `dir`, its root named `root`. Entries: 0 `a.txt` "hello", 1 `\xbf\xf8.3do` "OLD", 2 `Item\Item.SData`
/// "SDATA", 3 `Item\next.dds` "NEXT"; an empty folder `Empty`; 3 free bytes after them. Returns `data.sah` and the
/// SHA-256 it was opened with.
pub(super) fn client(dir: &Path, root: &[u8], version: u32) -> (PathBuf, [u8; 32]) {
    let index = Sah {
        version,
        reserved: [3; 40],
        root: folder(
            root,
            vec![file(b"a.txt", 0, 5), file(b"\xbf\xf8.3do", 5, 3)],
            vec![
                folder(
                    b"Item",
                    vec![file(b"Item.SData", 8, 5), file(b"next.dds", 13, 4)],
                    vec![],
                ),
                folder(b"Empty", vec![], vec![]),
            ],
        ),
        tail: free_list(),
        keyed: None,
        protection: None,
    };
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.join("data.saf"), b"helloOLDSDATANEXTxyz").unwrap();
    std::fs::write(dir.join("data.sah"), &bytes).unwrap();
    (dir.join("data.sah"), sha256(&bytes))
}

/// Every file in `dir`, with its bytes.
pub(super) fn state(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect();
    out.sort();
    out
}

/// The words of a refused save at `at`, which must leave the client's folder exactly as it was.
pub(super) fn refusal_at(sah: &Path, opened: &[u8; 32], at: &str, edits: &[Edit]) -> String {
    let dir = sah.parent().unwrap();
    let before = state(dir);
    let words = match apply(sah, opened, at, edits) {
        Ok(saved) => panic!("saved: {saved:?}"),
        Err(e) => e.to_string(),
    };
    assert_eq!(state(dir), before, "{words}");
    words
}

pub(super) fn refusal(sah: &Path, opened: &[u8; 32], edits: &[Edit]) -> String {
    refusal_at(sah, opened, AT, edits)
}

pub(super) fn add(path: &[u8], bytes: &[u8]) -> Edit {
    Edit::Add {
        path: path.to_vec(),
        bytes: bytes.to_vec(),
    }
}

/// A path of `n` folders or files, each `d`.
pub(super) fn deep(n: usize) -> Vec<u8> {
    vec![&b"d"[..]; n].join(&b'\\')
}

/// Each file's name, offset, size and last dword, in the order of the tree.
fn places(index: &Sah) -> Vec<(Vec<u8>, u64, u32, u32)> {
    let place = |(name, f): (Vec<u8>, &SahFile)| (name, f.offset, f.size, f.kept);
    index.files().into_iter().map(place).collect()
}

#[test]
fn a_bigger_replace_is_appended_and_never_writes_over_the_next_file() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let old = std::fs::read(&sah).unwrap();
    let edits = [Edit::Replace {
        entry: 2,
        bytes: b"SDATA, now longer".to_vec(),
    }];
    let saved = apply(&sah, &opened, AT, &edits).unwrap();
    assert_eq!(saved.appended, 17);
    assert_eq!(
        saved.kept,
        dir.path().join("data.sah.before-2026-12-11 14.05.33")
    );
    assert_eq!(std::fs::read(&saved.kept).unwrap(), old);
    let saf = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_eq!(&saf[..20], b"helloOLDSDATANEXTxyz");
    assert_eq!(&saf[20..], b"SDATA, now longer");

    let bytes = std::fs::read(&sah).unwrap();
    let index = Sah::parse(&bytes).unwrap();
    assert_eq!(index.to_bytes().unwrap(), bytes);
    let got: Vec<_> = places(&index)
        .into_iter()
        .map(|p| (p.1, p.2, p.3))
        .collect();
    assert_eq!(got, [(0, 5, 7), (5, 3, 7), (20, 17, 7), (13, 4, 7)]);
    assert_eq!(
        (index.version, index.reserved, index.tail.as_slice()),
        (0, [3; 40], free_list().as_slice())
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    assert_eq!(pack.read_entry(2).unwrap(), b"SDATA, now longer");
    assert_eq!(pack.read_entry(3).unwrap(), b"NEXT");
    drop(pack);
    let names: Vec<_> = state(dir.path()).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "data.saf",
            "data.sah",
            "data.sah.before-2026-12-11 14.05.33"
        ]
    );
}

/// A new empty file of `len` bytes that takes no room on the disk: marked sparse by Windows' own `fsutil`, which Linux
/// needs no mark for.
pub(super) fn sparse(path: &Path, len: u64) {
    File::create(path).unwrap();
    if cfg!(windows) {
        let marked = std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(path)
            .output()
            .unwrap();
        assert!(marked.status.success(), "{marked:?}");
    }
    let file = OpenOptions::new().write(true).open(path).unwrap();
    file.set_len(len).unwrap();
}

/// `data.saf` passes 4 GiB without taking the disk: a sparse file holding only `far.dds`'s bytes at 4 GiB.
#[test]
fn a_file_appended_past_4_gib_is_recorded_at_its_64_bit_offset() {
    let dir = tempfile::tempdir().unwrap();
    let saf = dir.path().join("data.saf");
    let far = 1u64 << 32;
    sparse(&saf, far);
    let mut out = OpenOptions::new().write(true).open(&saf).unwrap();
    out.seek(SeekFrom::Start(far)).unwrap();
    out.write_all(b"far").unwrap();
    drop(out);
    // EP6's kind of index: no file carries a time, so its data.saf may pass 4 GiB.
    let far_file = SahFile {
        kept: 0,
        ..file(b"far.dds", far, 3)
    };
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", vec![far_file], vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let bytes = index.to_bytes().unwrap();
    let sah = dir.path().join("data.sah");
    std::fs::write(&sah, &bytes).unwrap();

    let edits = [
        Edit::Replace {
            entry: 0,
            bytes: b"farther".to_vec(),
        },
        add(b"near.dds", b"n"),
    ];
    apply(&sah, &sha256(&bytes), AT, &edits).unwrap();
    let written = std::fs::read(&sah).unwrap();
    let index = Sah::parse(&written).unwrap();
    let offsets: Vec<u64> = places(&index).into_iter().map(|p| p.1).collect();
    assert_eq!(offsets, [far + 3, far + 10]);
    // Eight bytes each in data.sah, never cut to 32 bits.
    let stored = (far + 3).to_le_bytes();
    assert!(written.windows(8).any(|w| w == stored));
    assert_eq!(std::fs::metadata(&saf).unwrap().len(), far + 11);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    assert_eq!(pack.read_entry(0).unwrap(), b"farther");
    assert_eq!(pack.read_entry(1).unwrap(), b"n");
}

#[test]
fn a_name_byte_above_127_is_kept_as_its_byte() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let edits = [
        add(b"Item\\\xe9t\xe9.txt", b"summer"),
        Edit::RenameFile {
            entry: 0,
            name: b"r\xe9sum\xe9.txt".to_vec(),
        },
    ];
    apply(&sah, &opened, AT, &edits).unwrap();
    let bytes = std::fs::read(&sah).unwrap();
    for name in [
        &b"\xe9t\xe9.txt\0"[..],
        b"r\xe9sum\xe9.txt\0",
        b"\xbf\xf8.3do\0",
    ] {
        assert!(bytes.windows(name.len()).any(|w| w == name), "{name:?}");
    }
    let names: Vec<_> = places(&Sah::parse(&bytes).unwrap())
        .into_iter()
        .map(|p| p.0)
        .collect();
    let expected: [&[u8]; 5] = [
        b"r\xe9sum\xe9.txt",
        b"\xbf\xf8.3do",
        b"Item\\Item.SData",
        b"Item\\next.dds",
        b"Item\\\xe9t\xe9.txt",
    ];
    assert_eq!(names, expected);
}

/// Reads as the save does, then changes the first byte: the check after the append must catch it.
fn misread(file: &File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    crate::fileio::read_exact_at(file, offset, buf)?;
    if let Some(first) = buf.first_mut() {
        *first ^= 1;
    }
    Ok(())
}

#[test]
fn a_forced_read_back_failure_leaves_saf_and_index_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let before = state(dir.path());
    let edits = [
        Edit::Replace {
            entry: 3,
            bytes: b"a bigger NEXT".to_vec(),
        },
        add(b"new.txt", b"new"),
    ];
    let io = edit::Io {
        read_at: misread,
        ..edit::DISK
    };
    let words = edit::save(&sah, None, &opened, AT, &edits, io)
        .unwrap_err()
        .to_string();
    // The moved files are read back in the index's order: new.txt (at the top) first.
    assert!(
        words.contains("new.txt does not read back from data.saf as it was written"),
        "{words}"
    );
    assert!(
        words.contains("Nothing was saved: data.saf is back to 20 bytes and data.sah is as it was"),
        "{words}"
    );
    assert_eq!(state(dir.path()), before);
}

#[test]
fn a_held_saf_is_refused_first_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let edits = [add(b"new.txt", b"new")];
    let held = studio_base::share::open(
        OpenOptions::new().read(true),
        &dir.path().join("data.saf"),
        studio_base::share::Hold::Reader,
    )
    .unwrap();
    // Refused for the hold, though the index differs too: the hold is checked first.
    let words = refusal(&sah, &[0; 32], &edits);
    assert!(
        words.contains("data.saf is open in another program: close it there, then save again"),
        "{words}"
    );
    drop(held);
    let held = studio_base::share::open(
        OpenOptions::new().read(true),
        &sah,
        studio_base::share::Hold::Reader,
    )
    .unwrap();
    let words = refusal(&sah, &opened, &edits);
    assert!(
        words.contains("data.sah is open in another program"),
        "{words}"
    );
    drop(held);
    let words = refusal(&sah, &[0; 32], &edits);
    assert!(
        words.contains("data.sah was changed by another program since the client was opened"),
        "{words}"
    );
    // The studio's own open client holds both: it lets go of them before a save.
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    let words = refusal(&sah, &opened, &edits);
    assert!(
        words.contains("data.saf is open in another program"),
        "{words}"
    );
    drop(pack);
    apply(&sah, &opened, AT, &edits).unwrap();
}

#[test]
fn names_the_client_cannot_hold_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    for &ch in b"/:*?\"<>|" {
        let path = [&b"Item\\a"[..], &[ch], b"b"].concat();
        let words = refusal(&sah, &opened, &[add(&path, b"x")]);
        let expected = format!("a name cannot hold {}", ch as char);
        assert!(words.contains(&expected), "{words}");
    }
    let rename = |entry, name: &[u8]| Edit::RenameFile {
        entry,
        name: name.to_vec(),
    };
    let cases: Vec<(Vec<Edit>, &str)> = vec![
        (
            vec![rename(0, b"a\\b.txt")],
            "a\\b.txt: a name cannot hold \\",
        ),
        (
            vec![add(b"a\0b", b"x")],
            "a name cannot hold the control byte 0x00",
        ),
        (vec![add(b"a\tb", b"x")], "the control byte 0x09"),
        (
            vec![add(b"Item\\a.", b"x")],
            "a.: a name cannot end with a dot or a space",
        ),
        (vec![add(b"a ", b"x")], "cannot end with a dot or a space"),
        (
            vec![add(b"Item\\\\x.txt", b"x")],
            "A file or folder needs a name",
        ),
        (vec![add(b"", b"x")], "A file or folder needs a name"),
        (
            vec![add(&[b'n'; 241], b"x")],
            "is 241 bytes long: the game reads paths of at most 240 bytes",
        ),
        // A name there, as the game folds it.
        (
            vec![add(b"ITEM\\item.sdata", b"x")],
            "ITEM\\item.sdata is there already",
        ),
        (
            vec![Edit::CreateFolder {
                path: b"empty".to_vec(),
            }],
            "empty is there already",
        ),
        (vec![rename(0, b"ITEM")], "ITEM is there already"),
        (
            vec![Edit::RenameFolder {
                path: b"Item".to_vec(),
                name: b"A.TXT".to_vec(),
            }],
            "A.TXT is there already",
        ),
        (
            vec![add(b"A.TXT\\x.txt", b"x")],
            "A.TXT is a file in data.sah, not a folder",
        ),
        // What is not there.
        (
            vec![Edit::Replace {
                entry: 4,
                bytes: vec![],
            }],
            "There is no entry 4 in data.sah",
        ),
        (
            vec![Edit::DeleteFile { entry: 0 }, rename(0, b"b.txt")],
            "There is no entry 0 in data.sah",
        ),
        (
            vec![Edit::DeleteFolder {
                path: b"Item\\Nowhere".to_vec(),
            }],
            "There is no folder Item\\Nowhere in data.sah",
        ),
        (
            vec![Edit::DeleteFolder { path: Vec::new() }],
            "The client's top folder is not renamed or deleted",
        ),
        (Vec::new(), "There are no changes to save"),
        // The game reads paths of at most 32 parts; refused before anything is written.
        (vec![add(&deep(33), b"x")], "reads folders at most 32 deep"),
        (
            vec![Edit::CreateFolder { path: deep(33) }],
            "at most 32 deep",
        ),
    ];
    for (edits, words) in cases {
        let refused = refusal(&sah, &opened, &edits);
        assert!(refused.contains(words), "{edits:?}: {refused}");
    }
    let words = refusal_at(&sah, &opened, "14:05", &[add(b"x", b"x")]);
    assert!(
        words.contains("\"14:05\" is not a date and time"),
        "{words}"
    );
    // The longest path the game reads, and the deepest, are kept.
    let edits = [add(&[b'n'; 240], b"x"), add(&deep(32), b"x")];
    apply(&sah, &opened, AT, &edits).unwrap();
}

#[test]
fn renames_deletes_and_new_folders_keep_every_other_file_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let edits = [
        Edit::CreateFolder {
            path: b"New\\Deep".to_vec(),
        },
        Edit::RenameFolder {
            path: b"Item".to_vec(),
            name: b"Things".to_vec(),
        },
        Edit::DeleteFile { entry: 0 },
        Edit::DeleteFolder {
            path: b"Empty".to_vec(),
        },
        Edit::RenameFile {
            entry: 3,
            name: b"Next.DDS".to_vec(),
        },
        add(b"things\\added.txt", b"added"),
    ];
    let saved = apply(&sah, &opened, AT, &edits).unwrap();
    assert_eq!(saved.appended, 5);
    let saf = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_eq!(saf, b"helloOLDSDATANEXTxyzadded");
    let first = std::fs::read(&sah).unwrap();
    let index = Sah::parse(&first).unwrap();
    let expected: [(&[u8], u64, u32, u32); 4] = [
        (b"\xbf\xf8.3do", 5, 3, 7),
        (b"Things\\Item.SData", 8, 5, 7),
        (b"Things\\Next.DDS", 13, 4, 7),
        (b"Things\\added.txt", 20, 5, 0),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|&(n, o, s, k)| (n.to_vec(), o, s, k))
        .collect();
    assert_eq!(places(&index), expected);
    // Empty folders are kept: New and New\Deep.
    assert_eq!(index.folder_count(), 4);
    let new = &index.root.folders[1];
    assert_eq!((new.name.as_slice(), new.files.len()), (&b"New\0"[..], 0));
    assert_eq!(new.folders[0].name, b"Deep\0");
    assert_eq!(index.tail, free_list());

    // A second save starts from the first's index, and keeps it.
    let second = apply(
        &sah,
        &sha256(&first),
        "2026-12-11 14.05.34",
        &[Edit::DeleteFolder {
            path: b"New".to_vec(),
        }],
    )
    .unwrap();
    assert_eq!(std::fs::read(&second.kept).unwrap(), first);
    assert_eq!(second.appended, 0);
    assert_eq!(Sah::read(&sah).unwrap().folder_count(), 2);
    // A kept index is never written over: the same time again is refused.
    let now = sha256(&std::fs::read(&sah).unwrap());
    let words = refusal(&sah, &now, &[add(b"x.txt", b"x")]);
    assert!(
        words.contains("data.sah.before-2026-12-11 14.05.33 is there already"),
        "{words}"
    );
}

#[test]
fn an_ep8_index_names_its_paths_from_its_data_root() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"data", 1);
    let words = refusal(&sah, &opened, &[add(b"Item\\x.dds", b"x")]);
    assert!(
        words.contains("Item\\x.dds is not in the client's data folder"),
        "{words}"
    );
    let edits = [
        add(b"DATA\\Item\\x.dds", b"x"),
        Edit::CreateFolder {
            path: b"data\\Fresh".to_vec(),
        },
    ];
    apply(&sah, &opened, AT, &edits).unwrap();
    let index = Sah::read(&sah).unwrap();
    assert_eq!(
        (index.version, index.root.name.as_slice()),
        (1, &b"data\0"[..])
    );
    assert_eq!(places(&index)[4].0, b"data\\Item\\x.dds");
    assert_eq!(index.root.folders[2].name, b"Fresh\0");
}

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// What a client folder holds at its top, with sizes and times: the same after a test, so nothing was written there.
fn listing(dir: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let meta = e.metadata().unwrap();
            let name = e.file_name().to_string_lossy().into_owned();
            (name, meta.len(), meta.modified().ok())
        })
        .collect();
    out.sort();
    out
}

/// The folder part of a full name: empty for a file of a root with no name.
fn folder_part(name: &[u8]) -> &[u8] {
    &name[..name.iter().rposition(|&b| b == b'\\').unwrap_or(0)]
}

/// `name` in `folder`, a full name.
fn in_folder(folder: &[u8], name: &[u8]) -> Vec<u8> {
    if folder.is_empty() {
        name.to_vec()
    } else {
        [folder, b"\\", name].concat()
    }
}

/// Each sample's mini client: so many first files that the last folder holds one (EP4 `Character\DeathEater\3DC`,
/// EP8 `data\Character`), so deleting it leaves nearly every entry to check.
const MINIS: [(&str, usize); 4] = [("EP4", 45), ("EP5", 46), ("EP6", 56), ("EP8", 72)];

/// Ten edits on a mini client of each sample, given the sample's own tail (EP4's, EP5's and EP8's free lists).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn ten_edits_on_each_mini_client_keep_every_untouched_entry() {
    let Some(samples) = samples() else { return };
    for (client, n) in MINIS {
        let dir = samples.join(client);
        let before = listing(&dir);
        let sample = Sah::read(&dir.join("data.sah")).unwrap();
        let mini = mini_client(&dir, n).unwrap();
        let sah = mini.path().join("data.sah");
        let index = Sah {
            tail: sample.tail.clone(),
            ..Sah::read(&sah).unwrap()
        };
        let old_bytes = index.to_bytes().unwrap();
        std::fs::write(&sah, &old_bytes).unwrap();
        let saf_path = mini.path().join("data.saf");
        let old_saf = std::fs::read(&saf_path).unwrap();
        let old = places(&index);
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
        let old_bytes_of: Vec<Vec<u8>> = (0..old.len())
            .map(|i| pack.read_entry(i).unwrap())
            .collect();
        drop(pack);

        let root = name_text(&index.root.name).to_vec();
        let under = |folder: &[u8], name: &[u8]| {
            name.len() > folder.len() && name.starts_with(folder) && name[folder.len()] == b'\\'
        };
        // The folder of the last entry goes; another, not inside it, is renamed.
        let deleted = folder_part(&old[n - 1].0).to_vec();
        let in_deleted = old.iter().filter(|p| under(&deleted, &p.0)).count();
        assert_eq!(in_deleted, 1, "{client}");
        let renamed = (5..n - 1)
            .map(|i| folder_part(&old[i].0).to_vec())
            .find(|f| *f != root && *f != deleted && !under(&deleted, f))
            .unwrap_or_else(|| panic!("{client}: no folder to rename"));
        let renamed_to = in_folder(folder_part(&renamed), b"Renamed folder");
        let moved = |name: &[u8]| -> Vec<u8> {
            if under(&renamed, name) {
                [&renamed_to[..], &name[renamed.len()..]].concat()
            } else {
                name.to_vec()
            }
        };

        let bigger = [&old_bytes_of[0][..], &[0xab; 1000]].concat();
        let smaller = old_bytes_of[1][..old_bytes_of[1].len() / 2].to_vec();
        let new_file = in_folder(&root, b"New \xe9 folder\\new.txt");
        let added = in_folder(&renamed, b"added.bin");
        let edits = vec![
            Edit::Replace {
                entry: 0,
                bytes: bigger.clone(),
            },
            Edit::Replace {
                entry: 1,
                bytes: smaller.clone(),
            },
            Edit::RenameFile {
                entry: 2,
                name: b"renamed \xbf\xf8.bin".to_vec(),
            },
            Edit::DeleteFile { entry: 3 },
            add(&new_file, b"a new file"),
            add(&added, b"added to a folder"),
            Edit::CreateFolder {
                path: in_folder(&root, b"Empty kept"),
            },
            Edit::Replace {
                entry: 4,
                bytes: Vec::new(),
            },
            Edit::DeleteFolder {
                path: deleted.clone(),
            },
            Edit::RenameFolder {
                path: renamed.clone(),
                name: b"Renamed folder".to_vec(),
            },
        ];
        let saved = apply(&sah, &sha256(&old_bytes), AT, &edits).unwrap();
        let appended = bigger.len() + smaller.len() + 10 + 17;
        assert_eq!(saved.appended, appended as u64, "{client}");
        assert_eq!(std::fs::read(&saved.kept).unwrap(), old_bytes, "{client}");

        // The saf's old part keeps its bytes; the new index and its tail write back the same.
        let saf = std::fs::read(&saf_path).unwrap();
        assert_eq!(saf.len(), old_saf.len() + appended, "{client}");
        assert_eq!(sha256(&saf[..old_saf.len()]), sha256(&old_saf), "{client}");
        let new_bytes = std::fs::read(&sah).unwrap();
        let new = Sah::parse(&new_bytes).unwrap();
        assert_eq!(new.to_bytes().unwrap(), new_bytes, "{client}");
        assert_eq!(new.tail, sample.tail, "{client}");
        assert_eq!((new.version, new.reserved), (index.version, index.reserved));

        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
        let now: HashMap<Vec<u8>, (usize, u64, u32, u32)> = places(&new)
            .into_iter()
            .enumerate()
            .map(|(i, (n, o, s, k))| (n, (i, o, s, k)))
            .collect();
        assert_eq!(now.len(), new.files().len(), "{client}: a name twice");
        let gone = old.iter().filter(|p| under(&deleted, &p.0)).count();
        assert_eq!(now.len(), old.len() - 1 - gone + 2, "{client}");
        let old_len = old_saf.len() as u64;
        for (i, (name, offset, size, kept)) in old.iter().enumerate() {
            let shown = crate::file_name::decode_ansi(name);
            if i == 3 || under(&deleted, name) {
                assert!(!now.contains_key(&moved(name)), "{client}: {shown}");
                continue;
            }
            let name = match i {
                2 => in_folder(folder_part(name), b"renamed \xbf\xf8.bin"),
                _ => name.clone(),
            };
            let &(at, o, s, k) = now
                .get(&moved(&name))
                .unwrap_or_else(|| panic!("{client}: {shown} is gone"));
            let bytes = pack.read_entry(at).unwrap();
            let replaced = match i {
                0 => Some(&bigger[..]),
                1 => Some(&smaller[..]),
                4 => Some(&[][..]),
                _ => None,
            };
            match replaced {
                Some(expected) => {
                    assert!(o >= old_len, "{client}: {shown}");
                    assert!(bytes == expected, "{client}: {shown}");
                }
                None => {
                    assert_eq!((o, s, k), (*offset, *size, *kept), "{client}: {shown}");
                    assert!(bytes == old_bytes_of[i], "{client}: {shown}");
                }
            }
        }
        for (path, bytes) in [
            (&new_file, &b"a new file"[..]),
            (&added, &b"added to a folder"[..]),
        ] {
            let &(at, o, _, _) = &now[&moved(path)];
            assert!(o >= old_len, "{client}");
            assert_eq!(pack.read_entry(at).unwrap(), bytes, "{client}");
        }
        drop(pack);
        assert_eq!(listing(&dir), before, "{client}: the sample was written");
        println!(
            "{client}: 10 edits, {} entries kept in place, {appended} bytes appended",
            old.len() - 4 - gone
        );
    }
}

/// Each original index saved with three edits over a sparse stand-in for its `data.saf` of the sample's length (no byte
/// of the sample's `data.saf` is copied): every other entry keeps its name and place, the tail is kept byte for byte,
/// and the index kept beside it is the original.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_original_index_keeps_every_other_entry_and_its_tail_through_a_save() {
    let Some(samples) = samples() else { return };
    for (client, _) in MINIS {
        let dir = samples.join(client);
        let before = listing(&dir);
        let old_bytes = std::fs::read(dir.join("data.sah")).unwrap();
        let saf_len = std::fs::metadata(dir.join("data.saf")).unwrap().len();
        let work = tempfile::tempdir().unwrap();
        let sah = work.path().join("data.sah");
        std::fs::write(&sah, &old_bytes).unwrap();
        sparse(&work.path().join("data.saf"), saf_len);
        let old = Sah::parse(&old_bytes).unwrap();
        let root = name_text(&old.root.name).to_vec();
        let added = in_folder(&root, b"Studio check\\added.txt");
        let edits = [
            Edit::Replace {
                entry: 0,
                bytes: b"replaced".to_vec(),
            },
            Edit::RenameFile {
                entry: 1,
                name: b"renamed by the studio.txt".to_vec(),
            },
            add(&added, b"added"),
        ];
        let saved = apply(&sah, &sha256(&old_bytes), AT, &edits).unwrap();
        assert_eq!(std::fs::read(&saved.kept).unwrap(), old_bytes, "{client}");
        let new_bytes = std::fs::read(&sah).unwrap();
        let new = Sah::parse(&new_bytes).unwrap();
        assert_eq!(new.to_bytes().unwrap(), new_bytes, "{client}");
        assert_eq!(
            (new.version, new.reserved, &new.tail),
            (old.version, old.reserved, &old.tail),
            "{client}"
        );
        let (was, now) = (places(&old), places(&new));
        assert_eq!(now.len(), was.len() + 1, "{client}");
        // The new folder is the root's last, so its file comes last and every other keeps its place in the list.
        for (i, (was, now)) in was.iter().zip(&now).enumerate().skip(2) {
            assert!(was == now, "{client}: entry {i}");
        }
        assert_eq!(
            (&now[0].0, now[0].1, now[0].2, now[0].3),
            (&was[0].0, saf_len, 8, was[0].3),
            "{client}"
        );
        let renamed = in_folder(folder_part(&was[1].0), b"renamed by the studio.txt");
        assert_eq!(now[1], (renamed, was[1].1, was[1].2, was[1].3), "{client}");
        assert_eq!(
            now[was.len()],
            (added.clone(), saf_len + 8, 5, 0),
            "{client}"
        );
        assert_eq!(listing(&dir), before, "{client}: the sample was written");
        println!(
            "{client}: {} entries kept in place, tail of {} bytes kept",
            was.len() - 1,
            old.tail.len()
        );
    }
}

#[test]
fn a_save_into_an_encrypted_client_writes_its_new_index_encrypted_the_same_way() {
    use super::encryption::{Iv, Mode, Pos, testing::recipe};
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = client(dir.path(), b"", 0);
    // AES-128-CBC, its IV stored first: a layout other than the 64-byte header's.
    let key = [5u8; 16];
    let layout = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.padded = true;
    });
    let plain = std::fs::read(&sah).unwrap();
    let sealed = super::encryption::testing::encrypt(&plain, &key, &layout);
    std::fs::write(&sah, &sealed).unwrap();
    let keys = [super::SahKey::from_bytes(key.to_vec()).unwrap()];

    // Without the key nothing is read, so nothing is written.
    let refused = edit::apply(&sah, None, &sha256(&sealed), AT, &[add(b"new.txt", b"NEW")]);
    assert!(refused.is_err(), "{refused:?}");

    edit::apply_with_keys(
        &sah,
        None,
        &sha256(&sealed),
        AT,
        &[add(b"new.txt", b"NEW")],
        &keys,
    )
    .unwrap();
    let written = std::fs::read(&sah).unwrap();
    assert_ne!(written[..16], sealed[..16], "a new IV");
    assert!(
        Sah::parse(&written).is_err(),
        "not readable without its key"
    );
    let reread = Sah::parse_with_keys(&written, &keys).unwrap();
    let Some(super::Protection::Encrypted(e)) = &reread.protection else {
        panic!("{:?}", reread.protection)
    };
    assert_eq!(e.recipe, layout, "still the server's encrypted form");
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    let new = pack
        .entries()
        .iter()
        .position(|e| e.name == b"new.txt")
        .unwrap();
    assert_eq!(pack.read_entry(new).unwrap(), b"NEW");
    // The index from before is kept beside it as it was, encrypted.
    let kept = std::fs::read(sah.with_file_name(format!("data.sah.before-{AT}"))).unwrap();
    assert_eq!(kept, sealed);
}
