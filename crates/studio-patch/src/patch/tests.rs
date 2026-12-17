//! Patches: made Stored and read back with their CRC-32s and central directory; old Deflate ones
//! read; never over a file; every name and entry a patch must not hold refused in words.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::zip::dos_time;
use super::{Crc, Patch, file_name, number_of, write_new};
use crate::crypto::sha256;
use crate::sah::build::{Sink, of_files};
use crate::sah::{Folder, Sah, SahFile};
use studio_base::sdata::envelope::crc32;

const AT: &str = "2026-12-11 14.05.33";

/// Three files in three folders, as a patch holds them: their paths and bytes.
fn three() -> Vec<(Vec<u8>, Vec<u8>)> {
    vec![
        (b"Effect\\a.dds".to_vec(), b"AAAA".to_vec()),
        (b"readme.txt".to_vec(), b"hello".to_vec()),
        (b"Item\\3DO\\m.3do".to_vec(), b"MESH".to_vec()),
    ]
}

/// The patch index of `files`, and the bytes of each in its order.
fn index_of(files: &[(Vec<u8>, Vec<u8>)]) -> (Sah, Vec<Vec<u8>>) {
    let sized: Vec<(Vec<u8>, u64)> = files
        .iter()
        .map(|(p, b)| (p.clone(), b.len() as u64))
        .collect();
    let index = of_files(&sized, false).unwrap();
    let bytes = (index.files().iter())
        .map(|(name, _)| files.iter().find(|(p, _)| p == name).unwrap().1.clone())
        .collect();
    (index, bytes)
}

/// Writes the patch of `files` as `target`.
fn made(files: &[(Vec<u8>, Vec<u8>)], target: &Path) -> crate::Result<super::Written> {
    let (index, bytes) = index_of(files);
    write_new(
        &index,
        target,
        AT,
        |i, sink: &mut Sink<'_>| sink(&bytes[i]),
        &AtomicBool::new(false),
        |_, _, _| {},
    )
}

fn half(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// An entry of a ZIP made here, by hand, apart from the writer under test.
struct Raw {
    name: Vec<u8>,
    method: u16,
    flags: u16,
    packed: Vec<u8>,
    size: u32,
    crc: u32,
}

fn stored(name: &[u8], plain: &[u8]) -> Raw {
    Raw {
        name: name.to_vec(),
        method: 0,
        flags: 0,
        packed: plain.to_vec(),
        size: plain.len() as u32,
        crc: crc32(plain),
    }
}

fn deflated(name: &[u8], plain: &[u8]) -> Raw {
    Raw {
        method: 8,
        packed: miniz_oxide::deflate::compress_to_vec(plain, 6),
        ..stored(name, plain)
    }
}

/// The bytes of a ZIP of `entries`: local headers and data, the central directory, its end.
fn zip_bytes(entries: &[Raw]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for e in entries {
        let local = out.len() as u32;
        let fixed = |sig: u32, out: &mut Vec<u8>| {
            out.extend(sig.to_le_bytes());
            out.extend(
                [20u16, e.flags, e.method, 0, 0x21]
                    .iter()
                    .flat_map(|h| h.to_le_bytes()),
            );
            out.extend(
                [e.crc, e.packed.len() as u32, e.size]
                    .iter()
                    .flat_map(|w| w.to_le_bytes()),
            );
        };
        fixed(0x0403_4b50, &mut out);
        out.extend((e.name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(&e.name);
        out.extend(&e.packed);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        let mut rest = Vec::new();
        fixed(0, &mut rest);
        central.extend(&rest[4..]);
        central.extend(
            [e.name.len() as u16, 0, 0, 0, 0]
                .iter()
                .flat_map(|h| h.to_le_bytes()),
        );
        central.extend(0u32.to_le_bytes());
        central.extend(local.to_le_bytes());
        central.extend(&e.name);
    }
    let at = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    let n = entries.len() as u16;
    out.extend([0u16, 0, n, n].iter().flat_map(|h| h.to_le_bytes()));
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// The `update.sah` and `update.saf` of [`three`].
fn pair() -> (Vec<u8>, Vec<u8>) {
    let (index, bytes) = index_of(&three());
    (index.to_bytes().unwrap(), bytes.concat())
}

/// Why the patch of `bytes` does not open.
fn refusal(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ps0001.patch");
    std::fs::write(&path, bytes).unwrap();
    match Patch::open(&path) {
        Ok(_) => panic!("opened"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_made_patch_reads_back_with_its_crcs_and_central_directory() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ps0056.patch");
    let written = made(&three(), &target).unwrap();
    assert_eq!(
        (written.files, written.bytes, written.cancelled),
        (3, 13, false)
    );
    assert_eq!(
        names_in(dir.path()),
        ["ps0056.patch"],
        "no .part file stays"
    );

    let bytes = std::fs::read(&target).unwrap();
    let (sah, saf) = pair();
    let end = bytes.len() - 22;
    assert_eq!(word(&bytes, end), 0x0605_4b50);
    assert_eq!(
        (half(&bytes, end + 8), half(&bytes, end + 10)),
        (2, 2),
        "two entries"
    );
    let mut at = word(&bytes, end + 16) as usize;
    let (date, time) = dos_time(AT);
    for (name, plain) in [
        (b"update.sah".as_slice(), &sah),
        (b"update.saf".as_slice(), &saf),
    ] {
        assert_eq!(word(&bytes, at), 0x0201_4b50);
        assert_eq!(half(&bytes, at + 10), 0, "Stored");
        assert_eq!((half(&bytes, at + 12), half(&bytes, at + 14)), (time, date));
        assert_eq!(
            word(&bytes, at + 16),
            crc32(plain),
            "the central directory's CRC-32"
        );
        assert_eq!(
            (word(&bytes, at + 20), word(&bytes, at + 24)),
            (plain.len() as u32, plain.len() as u32)
        );
        let n = half(&bytes, at + 28) as usize;
        assert_eq!(&bytes[at + 46..at + 46 + n], name);
        let local = word(&bytes, at + 42) as usize;
        assert_eq!(word(&bytes, local), 0x0403_4b50);
        assert_eq!(
            word(&bytes, local + 14),
            crc32(plain),
            "the local header's CRC-32"
        );
        assert_eq!(&bytes[local + 30..local + 30 + n], name);
        assert_eq!(
            &bytes[local + 30 + n..local + 30 + n + plain.len()],
            plain.as_slice()
        );
        at += 46 + n;
    }
    assert_eq!(at, end, "the directory holds the two entries only");

    let patch = Patch::open(&target).unwrap();
    assert!(!patch.deflated);
    assert_eq!(patch.sha256, sha256(&bytes));
    assert_eq!(patch.index.to_bytes().unwrap(), sah);
    assert_eq!(
        (patch.index.version, patch.index.root.name.as_slice()),
        (0, b"\0".as_slice())
    );
    for (name, file) in patch.index.files() {
        let mut got = Vec::new();
        patch
            .pieces(file, &mut |p| {
                got.extend_from_slice(p);
                Ok(())
            })
            .unwrap();
        let want = &three().into_iter().find(|(p, _)| *p == name).unwrap().1;
        assert_eq!(&got, want);
    }
}

#[test]
fn a_patch_is_never_written_over_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ps0056.patch");
    std::fs::write(&target, b"KEEP").unwrap();
    let e = made(&three(), &target).unwrap_err().to_string();
    assert!(
        e.contains("is there already") && e.contains("never written over"),
        "{e}"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"KEEP");
    assert_eq!(names_in(dir.path()), ["ps0056.patch"]);
}

#[test]
fn a_cancel_or_a_file_that_changed_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("ps0056.patch");
    let (index, bytes) = index_of(&three());
    let cancel = AtomicBool::new(false);
    let stop = |i: usize, sink: &mut Sink<'_>| {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        sink(&bytes[i])
    };
    let written = write_new(&index, &target, AT, stop, &cancel, |_, _, _| {}).unwrap();
    assert!(written.cancelled);
    assert!(
        names_in(dir.path()).is_empty(),
        "{:?}",
        names_in(dir.path())
    );

    let short = |_: usize, sink: &mut Sink<'_>| sink(b"X");
    let e = write_new(
        &index,
        &target,
        AT,
        short,
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    assert!(
        e.unwrap_err()
            .to_string()
            .contains("changed while the patch was written")
    );
    assert!(names_in(dir.path()).is_empty());
}

#[test]
fn a_patch_past_4_gib_is_refused_before_a_byte_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let big = [
        (b"a.saf".to_vec(), 3u64 << 30),
        (b"b.saf".to_vec(), 2u64 << 30),
    ];
    let index = of_files(&big, false).unwrap();
    let never = |_: usize, _: &mut Sink<'_>| -> crate::Result<()> { panic!("read") };
    let target = dir.path().join("ps0056.patch");
    let e = write_new(
        &index,
        &target,
        AT,
        never,
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    assert!(e.unwrap_err().to_string().contains("ZIP64"));
    assert!(names_in(dir.path()).is_empty());
}

#[test]
fn only_eps4s_form_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let sized = [(b"a.txt".to_vec(), 1u64)];
    let ep8 = of_files(&sized, true).unwrap();
    let e = write_new(
        &ep8,
        &dir.path().join("ps0001.patch"),
        AT,
        |_, s| s(b"A"),
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    assert!(e.unwrap_err().to_string().contains("EP4's form"));
    assert!(names_in(dir.path()).is_empty());
}

/// An old tool's Deflate patch is read (miniz_oxide); any other method, and an
/// encrypted entry, are refused in words.
#[test]
fn deflate_is_read_and_other_methods_and_encryption_are_refused_in_words() {
    let (sah, saf) = pair();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ps0010.patch");
    std::fs::write(
        &path,
        zip_bytes(&[deflated(b"update.sah", &sah), deflated(b"update.saf", &saf)]),
    )
    .unwrap();
    let patch = Patch::open(&path).unwrap();
    assert!(patch.deflated);
    assert_eq!(patch.index.to_bytes().unwrap(), sah);
    let mut got = Vec::new();
    for (_, file) in patch.index.files() {
        patch
            .pieces(file, &mut |p| {
                got.extend_from_slice(p);
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(got, saf, "every file inflated as it was");

    let mut lzma = stored(b"update.saf", &saf);
    lzma.method = 14;
    let e = refusal(&zip_bytes(&[stored(b"update.sah", &sah), lzma]));
    assert!(
        e.contains("ZIP method 14") && e.contains("Stored and Deflate only"),
        "{e}"
    );
    let mut secret = stored(b"update.sah", &sah);
    secret.flags = 1;
    let e = refusal(&zip_bytes(&[secret, stored(b"update.saf", &saf)]));
    assert!(e.contains("update.sah is encrypted"), "{e}");
    let mut cut = deflated(b"update.saf", &saf);
    cut.packed.truncate(cut.packed.len() / 2);
    let e = refusal(&zip_bytes(&[stored(b"update.sah", &sah), cut]));
    assert!(
        e.contains("does not inflate") || e.contains("CRC-32"),
        "{e}"
    );
}

#[test]
fn extra_entries_and_names_with_dots_a_drive_a_root_or_key_material_are_refused() {
    let (sah, saf) = pair();
    // Two entries, as the end-record check lets through to the names: update.sah and `extra` in update.saf's place.
    let with = |extra: Raw| refusal(&zip_bytes(&[stored(b"update.sah", &sah), extra]));
    let e = with(stored(b"readme.txt", b"hi"));
    assert!(
        e.contains("1 entries besides update.sah and update.saf (readme.txt)"),
        "{e}"
    );
    let e = with(stored(b"Data/", b""));
    assert!(
        e.contains("besides update.sah and update.saf (Data/)"),
        "{e}"
    );
    for name in [
        b"../update.sah".as_slice(),
        b"Data\\..\\x.dds",
        b"./update.saf",
    ] {
        let e = with(stored(name, b"x"));
        assert!(e.contains("a name with .. or . in it"), "{e}");
    }
    for name in [
        b"C:/update.sah".as_slice(),
        b"/update.sah",
        b"\\Windows\\x.dll",
        b"D:x",
    ] {
        let e = with(stored(name, b"x"));
        assert!(e.contains("a drive or root name"), "{e}");
    }
    for name in [
        b"archive.key".as_slice(),
        b"Keys/Signing.P8",
        b"Keys/list.key",
        b"x.dpapi",
    ] {
        let e = with(stored(name, b"x"));
        assert!(e.contains("key material"), "{e}");
        assert!(
            !e.contains(&String::from_utf8_lossy(name).into_owned()),
            "no key name in the words: {e}"
        );
    }
    let e = with(stored(b"UPDATE.SAH", &sah));
    assert!(
        e.contains("update.sah 2 times and update.saf 0 times"),
        "{e}"
    );
    // A count other than 2 is refused from the end record, before the directory is read.
    let e = refusal(&zip_bytes(&[
        stored(b"update.sah", &sah),
        stored(b"update.saf", &saf),
        stored(b"readme.txt", b"hi"),
    ]));
    assert!(e.contains("it holds 3 ZIP entries: a patch holds 2"), "{e}");
    let e = refusal(&zip_bytes(&[stored(b"update.sah", &sah)]));
    assert!(e.contains("it holds 1 ZIP entries: a patch holds 2"), "{e}");
}

/// An end record claiming a 64 MiB central directory, in a file large enough to hold one, is refused from the
/// end record alone: a directory of 2 entries is at most 2 x (46 + 3 x 65,535) bytes, so nothing near 64 MiB is read.
#[test]
fn a_central_directory_claimed_larger_than_two_entries_is_refused_before_it_is_read() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ps0001.patch");
    let claim: u32 = 64 << 20;
    let mut file = std::fs::File::create(&path).unwrap();
    file.set_len(u64::from(claim)).unwrap();
    let mut end = 0x0605_4b50u32.to_le_bytes().to_vec();
    end.extend([0u16, 0, 2, 2].iter().flat_map(|h| h.to_le_bytes()));
    end.extend(claim.to_le_bytes());
    end.extend(0u32.to_le_bytes());
    end.extend(0u16.to_le_bytes());
    std::io::Seek::seek(&mut file, std::io::SeekFrom::End(0)).unwrap();
    file.write_all(&end).unwrap();
    drop(file);
    let e = Patch::open(&path).err().unwrap().to_string();
    assert!(
        e.contains("its central directory says it is 67108864 bytes, more than 2 entries can be"),
        "{e}"
    );
}

/// Key material in the spellings Windows reads alike (trailing dots and spaces, a stream)
/// is refused at open, as a ZIP entry or inside update.sah, in words that never show the name.
#[test]
fn key_names_in_spellings_windows_reads_alike_are_refused_without_the_name() {
    let (sah, _) = pair();
    for (name, leaf) in [
        (b"x.key.".as_slice(), "x.key"),
        (b"x.key ", "x.key"),
        (b"x.KEY. . ", "x.KEY"),
        (b"x.key::$DATA", "x.key"),
        (b"Keys/a.key.", "a.key"),
        (b"Keys/A.KEY /", "A.KEY"),
        (b"Keys\\a.p8::$DATA", "a.p8"),
        (b"x.p8.", "x.p8"),
        (b"a.dpapi ", "a.dpapi"),
    ] {
        let e = refusal(&zip_bytes(&[
            stored(b"update.sah", &sah),
            stored(name, b"x"),
        ]));
        assert!(
            e.contains("it holds an entry with a name of key material"),
            "{e}"
        );
        assert!(!e.contains(leaf), "no key name in the words: {e}");
    }
    let (data, _) = index_holding(b"Data");
    for (folder, file, leaf) in [
        (b"Data".as_slice(), b"x.key.".as_slice(), "x.key"),
        (b"Data", b"y.KEY ", "y.KEY"),
        (b"Data", b"z.p8. ", "z.p8"),
    ] {
        let mut index = Sah::parse(&data).unwrap();
        index.root.folders[0].name = [folder, b"\0"].concat();
        index.root.folders[0].files[0].name = [file, b"\0"].concat();
        let e = refusal(&zip_bytes(&[
            stored(b"update.sah", &index.to_bytes().unwrap()),
            stored(b"update.saf", b"X"),
        ]));
        assert!(
            e.contains("its update.sah holds a name of key material"),
            "{e}"
        );
        assert!(!e.contains(leaf), "no key name in the words: {e}");
    }
}

/// t10-fix1-review n1: a key name followed by an empty part, a `.` part or one of dots and spaces (`x.key\`, `x.key\.`,
/// `a\x.p8 \`), which Windows reads as the key name itself, is refused as key material, as a ZIP entry or inside
/// update.sah, in words that never show the name.
#[test]
fn key_names_followed_by_an_empty_or_dot_part_are_refused_without_the_name() {
    let (sah, _) = pair();
    for name in [
        b"x.key\\".as_slice(),
        b"x.key/",
        b"x.key\\ ",
        b"x.key/...",
        b"x.key\\\\",
        b"a\\x.p8 \\",
        b"x.key\\.",
        b"x.key.\\.",
    ] {
        let e = refusal(&zip_bytes(&[
            stored(b"update.sah", &sah),
            stored(name, b"x"),
        ]));
        assert!(
            e.contains("it holds an entry with a name of key material"),
            "{e}"
        );
        assert!(
            !e.contains("x.key") && !e.contains("x.p8"),
            "no key name in the words: {e}"
        );
    }
    let (data, _) = index_holding(b"Data");
    for file in [b"x.key\\".as_slice(), b"x.key\\ "] {
        let mut index = Sah::parse(&data).unwrap();
        index.root.folders[0].files[0].name = [file, b"\0"].concat();
        let e = refusal(&zip_bytes(&[
            stored(b"update.sah", &index.to_bytes().unwrap()),
            stored(b"update.saf", b"X"),
        ]));
        assert!(
            e.contains("its update.sah holds a name of key material"),
            "{e}"
        );
        assert!(!e.contains("x.key"), "no key name in the words: {e}");
    }
}

/// A hand-made `update.sah` holding `folder` (with one file) at its top, and its `update.saf`.
fn index_holding(folder: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let file = SahFile {
        name: b"x.dds\0".to_vec(),
        offset: 0,
        size: 1,
        kept: 0,
    };
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: Folder {
            name: vec![0],
            files: vec![],
            folders: vec![Folder {
                name: [folder, b"\0"].concat(),
                files: vec![file],
                folders: vec![],
            }],
        },
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    (index.to_bytes().unwrap(), b"X".to_vec())
}

#[test]
fn an_update_sah_naming_dots_a_drive_or_a_top_folder_is_refused() {
    for (folder, class, shown) in [
        (b"..".as_slice(), "a name with .. or . in it", ": ..\\x.dds"),
        (b"C:", "a drive or root name", ": C:\\x.dds"),
    ] {
        let (sah, saf) = index_holding(folder);
        let e = refusal(&zip_bytes(&[
            stored(b"update.sah", &sah),
            stored(b"update.saf", &saf),
        ]));
        assert!(
            e.contains("its update.sah holds") && e.contains(class) && e.contains(shown),
            "{e}"
        );
    }
    let (_, saf) = pair();
    let mut ep8 = index_of(&three()).0;
    ep8.root.name = b"data\0".to_vec();
    let e = refusal(&zip_bytes(&[
        stored(b"update.sah", &ep8.to_bytes().unwrap()),
        stored(b"update.saf", &saf),
    ]));
    assert!(e.contains("names its top folder data"), "{e}");
    let short = &saf[..saf.len() - 1];
    let e = refusal(&zip_bytes(&[
        stored(b"update.sah", &pair().0),
        stored(b"update.saf", short),
    ]));
    assert!(e.contains("past its update.saf"), "{e}");
}

#[test]
fn an_update_sah_holding_names_the_game_reads_as_one_is_refused() {
    let (sah, _) = index_holding(b"Effect");
    let mut index = Sah::parse(&sah).unwrap();
    let twin = SahFile {
        name: b"X.DDS\0".to_vec(),
        offset: 1,
        size: 1,
        kept: 0,
    };
    index.root.folders[0].files.push(twin);
    let e = refusal(&zip_bytes(&[
        stored(b"update.sah", &index.to_bytes().unwrap()),
        stored(b"update.saf", b"XY"),
    ]));
    assert!(
        e.contains("Effect\\x.dds and Effect\\X.DDS") && e.contains("as one file"),
        "{e}"
    );
}

#[test]
fn a_damaged_patch_is_refused() {
    let (sah, saf) = pair();
    let good = zip_bytes(&[stored(b"update.sah", &sah), stored(b"update.saf", &saf)]);
    let mut flipped = good.clone();
    let at = flipped.windows(4).position(|w| w == b"AAAA").unwrap();
    flipped[at] ^= 1;
    assert!(refusal(&flipped).contains("CRC-32"));
    let mut renamed = good.clone();
    renamed[30] = b'U';
    assert!(refusal(&renamed).contains("local header does not match"));
    let mut zip64 = good.clone();
    let end = zip64.len() - 22;
    zip64[end + 16..end + 20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(refusal(&zip64).contains("ZIP64"));
    assert!(refusal(&good[..good.len() - 30]).contains("not a ZIP file"));
    assert!(refusal(b"PK").contains("not a ZIP file"));
}

#[test]
fn a_patch_is_named_ps_and_four_digits_and_read_by_its_number() {
    assert_eq!(file_name(56), "ps0056.patch");
    assert_eq!(file_name(187), "ps0187.patch");
    assert_eq!(file_name(12345), "ps12345.patch");
    assert_eq!(number_of("ps0056.patch"), Some(56));
    assert_eq!(number_of("PS0056.PATCH"), Some(56));
    assert_eq!(
        number_of("ps56.patch"),
        Some(56),
        "the 2011 tool writes no leading zeros"
    );
    for name in [
        "ps.patch",
        "update.patch",
        "ps0056.zip",
        "ps-1.patch",
        "ps00 56.patch",
    ] {
        assert_eq!(number_of(name), None, "{name}");
    }
}

#[test]
fn the_zip_time_is_the_moment_given() {
    let (date, time) = dos_time(AT);
    assert_eq!(date, ((2026 - 1980) << 9) | (12 << 5) | 11);
    assert_eq!(time, (14 << 11) | (5 << 5) | (33 / 2));
    assert_eq!(dos_time("not a time"), ((1 << 5) | 1, 0));
    assert_eq!(dos_time("1979-12-31 23.59.59"), ((1 << 5) | 1, 0));
}

#[test]
fn the_crc_fed_in_pieces_is_zlibs() {
    let mut crc = Crc::default();
    crc.update(b"1234");
    crc.update(b"56789");
    assert_eq!(crc.value(), 0xCBF4_3926);
    let bytes: Vec<u8> = (0..100_000u32).map(|n| (n * 7 % 251) as u8).collect();
    let mut crc = Crc::default();
    bytes.chunks(4096).for_each(|c| crc.update(c));
    assert_eq!(crc.value(), crc32(&bytes));
}

/// A patch whose entries its server seals each by itself opens with that server's key: each entry's plain bytes;
/// without it, as stored.
#[test]
fn a_patch_with_a_per_entry_recipe_opens_with_its_own_key() {
    use crate::sah::SahKey;
    use crate::sah::encryption::doc::RecipeDoc;
    use crate::sah::encryption::saf::{EntryAt, SafCrypt};
    use crate::sah::saf_store::MemSaf;
    let doc: RecipeDoc = serde_json::from_str(
        r#"{"format":"sah-recipe","version":1,"target":"entry","layers":[{"kind":"cipher","recipe":{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":16,"fromEnd":true},"trailer":16},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"append","bytes":{"from":"entryPath"}},{"step":"hash","hash":"sha256"}]}]}"#,
    )
    .unwrap();
    let keys = [SahKey::with_recipe(
        doc,
        vec![("key".into(), b"a patch server's own key".to_vec())],
    )
    .unwrap()];
    // Laid out at the sizes the recipe stores: its nonce and tag besides each.
    let files = three();
    let sized: Vec<(Vec<u8>, u64)> = files
        .iter()
        .map(|(p, b)| (p.clone(), b.len() as u64 + 28))
        .collect();
    let index = of_files(&sized, false).unwrap();
    let crypt = SafCrypt::attach(&index, &keys, &MemSaf::default())
        .unwrap()
        .unwrap();
    let listed = index.files();
    let sealed: Vec<Vec<u8>> = listed
        .iter()
        .enumerate()
        .map(|(i, (path, f))| {
            let plain = &files.iter().find(|(p, _)| p == path).unwrap().1;
            let at = EntryAt {
                path,
                offset: f.offset,
                size: u64::from(f.size),
                index: i as u64,
                time: None,
            };
            crypt.seal_entry(plain, at).unwrap().bytes
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join(file_name(7));
    write_new(
        &index,
        &target,
        AT,
        |i, sink: &mut Sink<'_>| sink(&sealed[i]),
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    let read = |patch: &Patch, file: &SahFile| {
        let mut got = Vec::new();
        patch
            .pieces(file, &mut |p| {
                got.extend_from_slice(p);
                Ok(())
            })
            .unwrap();
        got
    };
    let keyed = Patch::open_with_keys(&target, &keys).unwrap();
    let bare = Patch::open(&target).unwrap();
    for (i, (name, file)) in keyed.index.files().iter().enumerate() {
        let want = &files.iter().find(|(p, _)| p == name).unwrap().1;
        assert_eq!(&read(&keyed, file), want);
        assert_eq!(read(&bare, file), sealed[i]);
    }
}

/// A key whose recipe targets `target` ("entry" or "saf"), its role a server's own key.
fn server_key(target: &str, layers: &str) -> crate::sah::SahKey {
    use crate::sah::encryption::doc::RecipeDoc;
    let doc: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap();
    crate::sah::SahKey::with_recipe(
        doc,
        vec![("key".into(), b"a patch server's own key".to_vec())],
    )
    .unwrap()
}

const ROLE_HASHED: &str =
    r#"{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hash","hash":"sha256"}"#;

fn gcm_by_path() -> crate::sah::SahKey {
    server_key(
        "entry",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"trailer":16}},"key":[{ROLE_HASHED},{{"step":"append","bytes":{{"from":"entryPath"}}}},{{"step":"hash","hash":"sha256"}}]}}"#
        ),
    )
}

fn cbc_whole() -> crate::sah::SahKey {
    server_key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE_HASHED}]}}"#
        ),
    )
}

/// GCM in chunks of 1000 over the whole update.saf, each chunk's nonce stepped from the file's.
fn gcm_chunked_whole() -> crate::sah::SahKey {
    server_key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"chunk":{{"size":1000,"nonce":"xorBe"}}}},"key":[{ROLE_HASHED}]}}"#
        ),
    )
}

/// CBC with PKCS#7 padding over the whole update.saf, written anew from its start.
fn cbc_padded_whole() -> crate::sah::SahKey {
    server_key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}},"padded":true}},"key":[{ROLE_HASHED}]}}"#
        ),
    )
}

/// Each file's bytes `patch` gives.
fn read_all(patch: &Patch) -> Vec<(Vec<u8>, Vec<u8>)> {
    patch
        .index
        .files()
        .iter()
        .map(|(name, file)| {
            let mut got = Vec::new();
            patch
                .pieces(file, &mut |p| {
                    got.extend_from_slice(p);
                    Ok(())
                })
                .unwrap();
            (name.clone(), got)
        })
        .collect()
}

/// A patch written through its server's recipes (per entry, over the whole update.saf, or both) opens with its keys to
/// the bytes given, and is stored sealed: no file's bytes in it.
#[test]
fn a_patch_is_written_sealed_through_its_servers_recipes() {
    let big: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let mut files = three();
    files.push((b"Item\\big.bin".to_vec(), big));
    let (index, bytes) = index_of(&files);
    for keys in [
        vec![gcm_by_path()],
        vec![cbc_whole()],
        vec![cbc_whole(), gcm_by_path()],
        vec![gcm_chunked_whole()],
        vec![cbc_padded_whole()],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(file_name(3));
        let written = super::write_new_with_keys(
            &index,
            &keys,
            &target,
            AT,
            |i, sink: &mut Sink<'_>| sink(&bytes[i]),
            &AtomicBool::new(false),
            |_, _, _| {},
        )
        .unwrap();
        assert!(!written.cancelled);
        let leftover: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftover.len(), 1, "only the patch is left");
        let stored = std::fs::read(&target).unwrap();
        assert!(!stored.windows(5).any(|w| w == b"hello"), "stored sealed");
        let keyed = Patch::open_with_keys(&target, &keys).unwrap();
        let mut got = read_all(&keyed);
        got.sort();
        let mut want = files.clone();
        want.sort();
        assert_eq!(got, want);
        // A per-entry recipe lists each file at its stored size: its nonce and tag besides.
        let sealed_each = keys.len() == 2
            || keys[0].recipe().unwrap().target == crate::sah::encryption::doc::Target::Entry;
        let sizes: Vec<u32> = keyed.index.files().iter().map(|(_, f)| f.size).collect();
        let plain: Vec<u32> = index.files().iter().map(|(_, f)| f.size).collect();
        let extra: Vec<u32> = sizes.iter().zip(&plain).map(|(s, p)| s - p).collect();
        assert!(
            extra.iter().all(|&e| e == if sealed_each { 28 } else { 0 }),
            "{extra:?}"
        );
    }
}

/// A sealed patch that is cancelled, or whose recipe cannot write, leaves nothing; the target is never written over.
#[test]
fn a_cancelled_or_refused_sealed_patch_leaves_nothing() {
    let (index, bytes) = index_of(&three());
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join(file_name(4));
    for keys in [vec![gcm_by_path()], vec![cbc_whole()]] {
        let written = super::write_new_with_keys(
            &index,
            &keys,
            &target,
            AT,
            |i, sink: &mut Sink<'_>| sink(&bytes[i]),
            &AtomicBool::new(true),
            |_, _, _| {},
        )
        .unwrap();
        assert!(written.cancelled);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
    // A bytewise layer combines its key with the data: not written unless key writes are allowed.
    let xor = server_key(
        "saf",
        r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}}]}"#,
    );
    let e = super::write_new_with_keys(
        &index,
        &[xor],
        &target,
        AT,
        |i, sink: &mut Sink<'_>| sink(&bytes[i]),
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .err()
    .unwrap()
    .to_string();
    assert!(e.contains("nothing was written"), "{e}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
