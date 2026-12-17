#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::archive::ClientArchive;
use crate::sah::name_text;

fn file(name: &[u8], offset: u64, size: u32, kept: u32) -> SahFile {
    SahFile {
        name: [name, b"\0"].concat(),
        offset,
        size,
        kept,
    }
}

fn folder(name: &[u8], files: Vec<SahFile>, folders: Vec<Folder>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    }
}

/// `data.saf` of [`scattered`]: a gap, `Item\a?.sdata`, a gap a free record names, `readme.txt`.
const SCATTERED_SAF: &[u8] = b"--ITEM-A##hello";

/// EP8's shape with its files out of the tree's order in `data.saf`, gaps between them, a free list naming one, a name
/// with a byte above 127, an empty file and an empty folder; `tail` after the tree.
fn scattered(tail: Vec<u8>) -> Sah {
    Sah {
        version: 1,
        reserved: [7; 40],
        root: folder(
            b"data",
            vec![file(b"readme.txt", 10, 5, 0x11)],
            vec![
                folder(
                    b"Item",
                    vec![file(b"a\xe9.sdata", 2, 6, 0x22), file(b"b.dds", 15, 0, 0)],
                    vec![],
                ),
                folder(b"Empty", vec![], vec![]),
            ],
        ),
        tail,
        keyed: None,
        protection: None,
    }
}

/// A free list of one record (`old.txt`, the two bytes after `Item\a?.sdata`) and its last dword.
fn one_free_record() -> Vec<u8> {
    let mut out = 1u32.to_le_bytes().to_vec();
    out.extend(8u32.to_le_bytes());
    out.extend(b"old.txt\0");
    out.extend(8u64.to_le_bytes());
    out.extend(2u32.to_le_bytes());
    out.extend(7u32.to_le_bytes());
    out.extend(4u32.to_le_bytes());
    out
}

/// A client pair in `dir`.
fn pair(dir: &Path, index: &Sah, saf: &[u8]) {
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// The names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// A source for [`write_pair`] from one that gives each file whole.
fn whole(
    mut read: impl FnMut(usize) -> Result<Vec<u8>>,
) -> impl FnMut(usize, &mut Sink<'_>) -> Result<()> {
    move |i, sink: &mut Sink<'_>| sink(&read(i)?)
}

/// Each file's bytes as `read` gives them to [`write_pair`]: from the client's `data.saf`.
fn from_saf<'a>(saf: &'a Saf, index: &Sah) -> impl FnMut(usize, &mut Sink<'_>) -> Result<()> + 'a {
    let files: Vec<(u64, u32)> = index
        .files()
        .iter()
        .map(|(_, f)| (f.offset, f.size))
        .collect();
    move |i, sink: &mut Sink<'_>| pieces_of_saf(saf, files[i].0, files[i].1, sink)
}

/// A rebuild packs every file of the tree in the tree's order from offset 0, keeps every folder (the empty one too),
/// every name's bytes, every last dword, the version and the reserved bytes, and writes the free list as count 0, last
/// 0; the pair it read is left as it was. Both new files are read back: each step is reported.
#[test]
fn a_rebuild_keeps_every_name_and_byte_packs_the_files_and_empties_the_free_list() {
    let client = tempfile::tempdir().unwrap();
    let index = scattered(one_free_record());
    pair(client.path(), &index, SCATTERED_SAF);
    let before = (
        std::fs::read(client.path().join("data.sah")).unwrap(),
        std::fs::read(client.path().join("data.saf")).unwrap(),
    );
    let out = tempfile::tempdir().unwrap();

    let new = rebuilt(&index).unwrap();
    let saf = Saf::open(&client.path().join("data.saf")).unwrap();
    let mut steps = Vec::new();
    let written = write_pair(
        &new,
        out.path(),
        "studio-00000000000000a1",
        from_saf(&saf, &index),
        &never(),
        |step, done, total| steps.push((step, done, total)),
    )
    .unwrap();

    let expected = Sah {
        root: folder(
            b"data",
            vec![file(b"readme.txt", 0, 5, 0x11)],
            vec![
                folder(
                    b"Item",
                    vec![file(b"a\xe9.sdata", 5, 6, 0x22), file(b"b.dds", 11, 0, 0)],
                    vec![],
                ),
                folder(b"Empty", vec![], vec![]),
            ],
        ),
        tail: vec![0; 8],
        ..index.clone()
    };
    assert_eq!(new, expected);
    assert_eq!(names(out.path()), ["data.saf", "data.sah"]);
    let sah = std::fs::read(out.path().join("data.sah")).unwrap();
    assert_eq!(Sah::parse(&sah).unwrap(), expected);
    assert_eq!(
        std::fs::read(out.path().join("data.saf")).unwrap(),
        b"helloITEM-A"
    );
    assert_eq!(
        (written.files, written.bytes, written.cancelled),
        (3, 11, false)
    );
    use Step::{ReadingBack, Writing};
    assert_eq!(
        steps,
        [
            (Writing, 1, 3),
            (Writing, 2, 3),
            (Writing, 3, 3),
            (ReadingBack, 1, 3),
            (ReadingBack, 2, 3),
            (ReadingBack, 3, 3)
        ]
    );
    drop(saf);
    assert_eq!(
        (
            std::fs::read(client.path().join("data.sah")).unwrap(),
            std::fs::read(client.path().join("data.saf")).unwrap()
        ),
        before,
        "the client a rebuild reads stays as it was"
    );
}

/// Bytes after the tree that are not a free list are kept as read, none too; EP6's compact tail stays.
#[test]
fn a_tail_that_is_not_a_free_list_is_kept_by_a_rebuild() {
    for tail in [b"ODD".to_vec(), Vec::new(), vec![0; 8]] {
        assert_eq!(rebuilt(&scattered(tail.clone())).unwrap().tail, tail);
    }
}

/// An index read through the game's EP8 keying is never written: it is not rebuilt.
#[test]
fn a_keyed_client_is_not_rebuilt() {
    let keyed = Sah {
        keyed: Some(2),
        protection: None,
        ..scattered(vec![0; 8])
    };
    let refused = rebuilt(&keyed).unwrap_err().to_string();
    assert!(refused.contains("keyed"), "{refused}");
}

/// A folder's files build into a tree of their folders, in the order given, laid out from offset 0, each last dword
/// 0, an empty free list: EP4-EP6's layout (version 0, an empty root) or EP8's (version 1, root `data`).
#[test]
fn a_folder_s_files_build_in_either_layout() {
    let files: Vec<(Vec<u8>, u64)> = vec![
        (b"readme.txt".to_vec(), 5),
        (b"Item\\b.dds".to_vec(), 0),
        (b"Item\\a\xe9.sdata".to_vec(), 6),
        (b"world\\x\\y.wld".to_vec(), 3),
    ];
    let bytes: HashMap<Vec<u8>, &[u8]> = HashMap::from([
        (b"readme.txt".to_vec(), &b"hello"[..]),
        (b"Item\\b.dds".to_vec(), &b""[..]),
        (b"Item\\a\xe9.sdata".to_vec(), &b"ITEM-A"[..]),
        (b"world\\x\\y.wld".to_vec(), &b"WLD"[..]),
    ]);
    for ep8 in [false, true] {
        let index = of_files(&files, ep8).unwrap();
        let expected = Sah {
            version: u32::from(ep8),
            reserved: [0; 40],
            root: folder(
                if ep8 { b"data" } else { b"" },
                vec![file(b"readme.txt", 0, 5, 0)],
                vec![
                    folder(
                        b"Item",
                        vec![file(b"b.dds", 5, 0, 0), file(b"a\xe9.sdata", 5, 6, 0)],
                        vec![],
                    ),
                    folder(
                        b"world",
                        vec![],
                        vec![folder(b"x", vec![file(b"y.wld", 11, 3, 0)], vec![])],
                    ),
                ],
            ),
            tail: vec![0; 8],
            keyed: None,
            protection: None,
        };
        assert_eq!(index, expected, "ep8 {ep8}");
        let out = tempfile::tempdir().unwrap();
        let order: Vec<Vec<u8>> = files_below_root(&index);
        write_pair(
            &index,
            out.path(),
            "studio-00000000000000a1",
            whole(|i| Ok(bytes[&order[i]].to_vec())),
            &never(),
            |_, _, _| {},
        )
        .unwrap();
        let pack =
            ClientArchive::from_sah_with_keys(&out.path().join("data.sah"), |_, _| Ok(true), &[])
                .unwrap();
        let root = if ep8 { "data\\" } else { "" };
        let read: Vec<(String, Vec<u8>)> = (0..pack.entries().len())
            .map(|i| (pack.display_name(i), pack.read_entry(i).unwrap()))
            .collect();
        assert_eq!(
            read,
            [
                (format!("{root}readme.txt"), b"hello".to_vec()),
                (format!("{root}Item\\b.dds"), Vec::new()),
                (format!("{root}Item\\a\u{e9}.sdata"), b"ITEM-A".to_vec()),
                (format!("{root}world\\x\\y.wld"), b"WLD".to_vec()),
            ],
            "ep8 {ep8}"
        );
    }
}

/// The names of `index`'s files below its root, in the tree's order.
fn files_below_root(index: &Sah) -> Vec<Vec<u8>> {
    let root = name_text(&index.root.name).len();
    let skip = if root == 0 { 0 } else { root + 1 };
    index
        .files()
        .into_iter()
        .map(|(name, _)| name[skip..].to_vec())
        .collect()
}

/// A new empty client, in either layout, is the header, a root with no files and no folders, and an empty free list;
/// its `data.saf` is empty, and it opens.
#[test]
fn an_empty_client_is_a_pair_that_opens() {
    for ep8 in [false, true] {
        let root: &[u8] = if ep8 { b"data\0" } else { b"\0" };
        let mut expected = b"SAH".to_vec();
        expected.extend(u32::from(ep8).to_le_bytes());
        expected.extend(0u32.to_le_bytes());
        expected.extend([0u8; 40]);
        expected.extend(u32::try_from(root.len()).unwrap().to_le_bytes());
        expected.extend(root);
        expected.extend([0u8; 16]);
        assert_eq!(empty(ep8).to_bytes().unwrap(), expected, "ep8 {ep8}");

        let out = tempfile::tempdir().unwrap();
        let written = write_pair(
            &empty(ep8),
            out.path(),
            "studio-00000000000000a1",
            |_, _| unreachable!(),
            &never(),
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!((written.files, written.bytes), (0, 0));
        assert_eq!(
            std::fs::read(out.path().join("data.sah")).unwrap(),
            expected
        );
        assert_eq!(std::fs::read(out.path().join("data.saf")).unwrap(), b"");
        let pack =
            ClientArchive::from_sah_with_keys(&out.path().join("data.sah"), |_, _| Ok(true), &[])
                .unwrap();
        assert_eq!(pack.entries().len(), 0);
    }
}

/// A folder that holds a `data.sah` or a `data.saf`, in any letter case, is refused before anything is written: a
/// new pair is never written over one.
#[test]
fn a_pair_there_is_never_written_over() {
    for there in ["data.sah", "DATA.SAF"] {
        let out = tempfile::tempdir().unwrap();
        std::fs::write(out.path().join(there), b"KEEP").unwrap();
        let refused = write_pair(
            &empty(false),
            out.path(),
            "studio-00000000000000a1",
            |_, _| unreachable!(),
            &never(),
            |_, _, _| {},
        )
        .unwrap_err()
        .to_string();
        assert!(refused.contains("never written over"), "{refused}");
        assert_eq!(names(out.path()), [there]);
        assert_eq!(std::fs::read(out.path().join(there)).unwrap(), b"KEEP");
        assert!(refuse_pair_in(out.path()).is_err());
    }
}

/// A Cancel (between files), a file that cannot be read, and a file whose size changed since it was listed each leave
/// the folder as it was: nothing of the new pair stays.
#[test]
fn a_cancel_or_a_failure_leaves_the_folder_as_it_was() {
    let index = rebuilt(&scattered(vec![0; 8])).unwrap();
    let bytes: [&[u8]; 3] = [b"hello", b"ITEM-A", b""];

    let out = tempfile::tempdir().unwrap();
    let stop = AtomicBool::new(false);
    let written = write_pair(
        &index,
        out.path(),
        "studio-00000000000000a1",
        whole(|i| {
            stop.store(true, Ordering::Relaxed);
            Ok(bytes[i].to_vec())
        }),
        &stop,
        |_, _, _| {},
    )
    .unwrap();
    assert!(written.cancelled);
    assert_eq!(written.files, 1);
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));

    let failed = write_pair(
        &index,
        out.path(),
        "studio-00000000000000a1",
        whole(|i| match i {
            1 => Err(FormatError::invalid("unreadable")),
            _ => Ok(bytes[i].to_vec()),
        }),
        &never(),
        |_, _, _| {},
    );
    assert!(failed.unwrap_err().to_string().contains("unreadable"));
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));

    let changed = write_pair(
        &index,
        out.path(),
        "studio-00000000000000a1",
        whole(|i| Ok([bytes[i], b"+"].concat())),
        &never(),
        |_, _, _| {},
    )
    .unwrap_err()
    .to_string();
    assert!(changed.contains("changed"), "{changed}");
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));
}

/// What the game cannot read is refused before a byte is written: more than 100,000 files,
/// folders deeper than 32, a file above 4 GiB.
#[test]
fn a_tree_the_game_cannot_read_is_refused_before_it_is_built() {
    let many: Vec<(Vec<u8>, u64)> = (0..100_001)
        .map(|i| (format!("f{i}").into_bytes(), 0))
        .collect();
    let refused = of_files(&many, false).unwrap_err().to_string();
    assert!(
        refused.contains("100000") || refused.contains("100,000"),
        "{refused}"
    );
    assert!(of_files(&many[..100_000], false).is_ok());

    let deep = [vec!["d"; 33], vec!["f.txt"]].concat().join("\\");
    assert!(of_files(&[(deep.into_bytes(), 1)], false).is_err());

    let big = of_files(&[(b"big.bin".to_vec(), 1 << 32)], false)
        .unwrap_err()
        .to_string();
    assert!(big.contains("big.bin"), "{big}");
}

/// EP6's `fire_r2.dds` and `FireA02.dds` share the game's name hash (0x6a7f3237), and the game keeps the later
/// file for both names; a build is refused before a byte is written, naming both paths and the one the game would
/// read. Twins in different folders are no twins; folders that differ only in letter case are one folder to the
/// game, so they are one.
#[test]
fn name_hash_twins_in_a_folder_are_refused_naming_both() {
    assert_eq!(name_hash(b"fire_r2.dds"), name_hash(b"FireA02.dds"));
    assert_eq!(name_hash(b"xa"), name_hash(b"y@"));
    let probe: Vec<(Vec<u8>, u64)> = ["Effect\\FireA02.dds", "Effect\\fire_r2.dds", "xa", "y@"]
        .iter()
        .map(|n| (n.as_bytes().to_vec(), 11))
        .collect();
    for ep8 in [false, true] {
        let refused = of_files(&probe, ep8).unwrap_err().to_string();
        assert!(
            refused.contains("Effect\\FireA02.dds") && refused.contains("Effect\\fire_r2.dds"),
            "{refused}"
        );
        assert!(refused.contains("one file to the game"), "{refused}");
        // Which of the two the game reads.
        assert!(
            refused.contains("the game would read Effect\\fire_r2.dds for both"),
            "{refused}"
        );
        assert!(
            refused.contains("marks the one the game does not read"),
            "{refused}"
        );
    }
    let apart: Vec<(Vec<u8>, u64)> = [("A\\xa", 1), ("B\\y@", 2), ("a\\c", 3)]
        .iter()
        .map(|&(n, s)| (n.as_bytes().to_vec(), s))
        .collect();
    let index = of_files(&apart, false).unwrap();
    assert_eq!(index.root.folders.len(), 2, "A and a are one folder");
    assert_eq!(
        files_below_root(&index),
        [b"A\\xa".to_vec(), b"A\\c".to_vec(), b"B\\y@".to_vec()]
    );
    let refused = of_files(&[(b"A\\xa".to_vec(), 1), (b"a\\y@".to_vec(), 1)], false)
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("A\\xa") && refused.contains("a\\y@"),
        "{refused}"
    );
}

/// EP8's game reads every path with its root, `data\`, in front: a path of 238 bytes, or of 32 parts, is one
/// EP4 to EP6 read and EP8's skips, so an EP8 build refuses it.
#[test]
fn ep8_paths_count_their_data_prefix() {
    let long = [vec![b'a'; 234], b".dds".to_vec()].concat();
    let deep = vec![&b"d"[..]; 32].join(&b'\\');
    for path in [long, deep] {
        let files = [(path.clone(), 1)];
        assert!(of_files(&files, false).is_ok());
        let refused = of_files(&files, true).unwrap_err().to_string();
        assert!(refused.contains("data\\"), "{refused}");
    }
}

/// A build's two `.part` files carry its token, and nothing else in the folder is touched: names of someone else's files
/// and a `.part` file of another build stay as they were.
#[test]
fn a_build_s_part_files_carry_its_token_and_nothing_else_is_touched() {
    let out = tempfile::tempdir().unwrap();
    let owners = [
        "data.saf.backup.part",
        "Data.Saf.My Old Copy.part",
        "data.saf..part",
        "data.sah.Attr12.part",
        "data.saf.studio-0000000000000001.part",
    ];
    for name in owners {
        std::fs::write(out.path().join(name), b"MINE").unwrap();
    }
    let index = of_files(&[(b"a.txt".to_vec(), 5)], false).unwrap();
    let mut seen = Vec::new();

    let written = write_pair(
        &index,
        out.path(),
        "studio-00c0ffee00c0ffee",
        |_, sink| {
            seen = names(out.path());
            sink(b"hello")
        },
        &never(),
        |_, _, _| {},
    )
    .unwrap();

    assert_eq!(written.files, 1);
    assert!(
        seen.contains(&"data.saf.studio-00c0ffee00c0ffee.part".to_owned()),
        "{seen:?}"
    );
    let mut after: Vec<String> = owners.iter().map(|n| (*n).to_owned()).collect();
    after.extend(["data.saf".to_owned(), "data.sah".to_owned()]);
    after.sort();
    assert_eq!(names(out.path()), after);
    for name in owners {
        assert_eq!(std::fs::read(out.path().join(name)).unwrap(), b"MINE");
    }
    let lone = tempfile::tempdir().unwrap();
    std::fs::write(lone.path().join("data.saf"), b"WHOLE").unwrap();
    std::fs::write(lone.path().join("data.sah.studio-9.part"), b"HALF").unwrap();
    let refused = write_pair(
        &empty(true),
        lone.path(),
        "studio-00000000000000a2",
        |_, _| unreachable!(),
        &never(),
        |_, _, _| {},
    )
    .unwrap_err()
    .to_string();
    assert!(
        refused.contains("stopped") && refused.contains("data.sah.studio-9.part"),
        "{refused}"
    );
    assert_eq!(names(lone.path()), ["data.saf", "data.sah.studio-9.part"]);
    for token in ["", "a/b", "..", "x.part", &"t".repeat(65)] {
        let refused = write_pair(
            &index,
            out.path(),
            token,
            |_, _| unreachable!(),
            &never(),
            |_, _, _| {},
        );
        assert!(refused.is_err(), "{token:?}");
    }
}

/// Each file goes to the new data.saf, and is read back, a piece at a time: a source that gives a file in
/// pieces builds the same pair as one that gives it whole.
#[test]
fn files_go_in_and_are_read_back_a_piece_at_a_time() {
    // Patterned, so a piece lost, doubled or out of its place shows.
    let big: Vec<u8> = (0..3 * PIECE + 5)
        .map(|i| (i % 251) as u8 ^ (i / PIECE) as u8)
        .collect();
    let index = of_files(
        &[
            (b"big.bin".to_vec(), big.len() as u64),
            (b"s.txt".to_vec(), 2),
        ],
        true,
    )
    .unwrap();
    let pieces = tempfile::tempdir().unwrap();
    let mut given = Vec::new();
    write_pair(
        &index,
        pieces.path(),
        "studio-00000000000000b1",
        |i, sink| match i {
            0 => big.chunks(PIECE).try_for_each(|piece| {
                given.push(piece.len());
                sink(piece)
            }),
            _ => sink(b"ok"),
        },
        &never(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(given, [PIECE, PIECE, PIECE, 5]);
    let whole_dir = tempfile::tempdir().unwrap();
    let source = [big.clone(), b"ok".to_vec()];
    write_pair(
        &index,
        whole_dir.path(),
        "studio-00000000000000b2",
        whole(|i| Ok(source[i].clone())),
        &never(),
        |_, _, _| {},
    )
    .unwrap();
    for name in ["data.sah", "data.saf"] {
        assert_eq!(
            std::fs::read(pieces.path().join(name)).unwrap(),
            std::fs::read(whole_dir.path().join(name)).unwrap()
        );
    }
    assert_eq!(
        std::fs::read(pieces.path().join("data.saf")).unwrap(),
        [big.as_slice(), b"ok"].concat()
    );
    let saf = Saf::open(&pieces.path().join("data.saf")).unwrap();
    let (mut read, mut back) = (Vec::new(), Vec::new());
    pieces_of_saf(&saf, 0, u32::try_from(big.len()).unwrap(), &mut |p| {
        read.push(p.len());
        back.extend_from_slice(p);
        Ok(())
    })
    .unwrap();
    assert_eq!(read, [PIECE, PIECE, PIECE, 5]);
    assert!(
        back == big,
        "the pieces read back are not the file's bytes in order"
    );
}

/// Only a token of the studio's own form ([`new_token`]: `studio-` and 16 lowercase hexadecimal digits)
/// names a build's `.part` files; a build given another writes nothing.
#[test]
fn only_a_token_of_the_studio_s_own_form_names_part_files() {
    let token = new_token().unwrap();
    assert!(is_token(&token), "{token}");
    assert!(is_token("studio-0123456789abcdef"));
    for other in [
        "studio-t",
        "backup",
        "studio-0123456789ABCDEF",
        "studio-0123456789abcdef0",
        "studio-0123456789abcde",
        "",
        "a/b",
    ] {
        assert!(!is_token(other), "{other:?}");
        let out = tempfile::tempdir().unwrap();
        let refused = write_pair(
            &empty(false),
            out.path(),
            other,
            |_, _| unreachable!(),
            &never(),
            |_, _, _| {},
        );
        assert!(refused.is_err(), "{other:?}");
        assert!(names(out.path()).is_empty(), "{other:?}");
    }
}
