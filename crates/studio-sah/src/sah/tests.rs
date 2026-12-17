#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::*;
use crate::archive::ClientArchive;

/// Builds index bytes by hand, keyed as the game's EP8 mode `mode` keys them (0: plain), so a reader is never checked
/// against its own writer.
struct Bytes {
    out: Vec<u8>,
    mode: u32,
}

const DIRECTORY_NAME: usize = 0;
const FILE_COUNT: usize = 1;
const FILE_NAME: usize = 2;
const FOLDER_COUNT: usize = 3;

impl Bytes {
    /// A header of `version`; the tree that follows is keyed by that mode when `keyed`.
    fn header(version: u32, count: u32, keyed: bool) -> Self {
        let mut out = b"SAH".to_vec();
        out.extend(version.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend([0u8; 40]);
        let mode = if keyed { version } else { 0 };
        Self { out, mode }
    }

    fn raw(mut self, bytes: &[u8]) -> Self {
        self.out.extend(bytes);
        self
    }

    fn count(self, field: usize, value: u32) -> Self {
        let key = match self.mode {
            1 => u32::from(b'U'),
            2 => u32::from(b"-JaN"[field]),
            _ => 0,
        };
        self.raw(&(value ^ key).to_le_bytes())
    }

    fn name(self, field: usize, text: &[u8]) -> Self {
        let mut stored = [text, b"\0"].concat();
        let key: &[u8] = match self.mode {
            1 => b"UZCS",
            2 => b"t6w9z$C&F)J@NcRf",
            _ => b"",
        };
        for i in (0..stored.len()).step_by(2).filter(|_| !key.is_empty()) {
            stored[i] ^= key[i % key.len()];
        }
        let len = u32::try_from(stored.len()).unwrap();
        self.count(field, len).raw(&stored)
    }

    fn folder(self, text: &[u8], files: u32) -> Self {
        self.name(DIRECTORY_NAME, text).count(FILE_COUNT, files)
    }

    fn file(self, text: &[u8], offset: u64, size: u32, kept: u32) -> Self {
        self.name(FILE_NAME, text)
            .raw(&offset.to_le_bytes())
            .raw(&size.to_le_bytes())
            .raw(&kept.to_le_bytes())
    }

    fn folders(self, count: u32) -> Self {
        self.count(FOLDER_COUNT, count)
    }
}

/// Root: `a.txt`; `Item`: `Item.SData`, `x.dds` (empty); an empty folder `Empty`.
fn tree(version: u32, keyed: bool, root: &[u8]) -> Bytes {
    Bytes::header(version, 3, keyed)
        .folder(root, 1)
        .file(b"a.txt", 0, 5, 0x4000_0000)
        .folders(2)
        .folder(b"Item", 2)
        .file(b"Item.SData", 5, 3, 7)
        .file(b"x.dds", 8, 0, 0)
        .folders(0)
        .folder(b"Empty", 0)
        .folders(0)
}

/// A free list: a count, file records, one more dword.
fn free_list(records: &[(&[u8], u64, u32)], last: u32) -> Vec<u8> {
    let mut b = Bytes {
        out: Vec::new(),
        mode: 0,
    }
    .raw(&u32::try_from(records.len()).unwrap().to_le_bytes());
    for &(name, offset, size) in records {
        b = b.file(name, offset, size, 0);
    }
    b.raw(&last.to_le_bytes()).out
}

fn names(sah: &Sah) -> Vec<String> {
    let text = |(name, _): (Vec<u8>, &SahFile)| String::from_utf8(name).unwrap();
    sah.files().into_iter().map(text).collect()
}

fn refusal(bytes: &[u8]) -> String {
    match Sah::parse(bytes) {
        Ok(sah) => panic!("parsed: {sah:?}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_v0_index_reads_its_tree_and_writes_back_the_same_bytes() {
    let bytes = tree(0, false, b"").raw(&[0; 8]).out;
    let sah = Sah::parse(&bytes).unwrap();
    assert_eq!((sah.version, sah.keyed), (0, None));
    assert_eq!(names(&sah), ["a.txt", "Item\\Item.SData", "Item\\x.dds"]);
    assert_eq!(sah.folder_count(), 3);
    let files = sah.files();
    assert_eq!(
        (files[1].1.offset, files[1].1.size, files[1].1.kept),
        (5, 3, 7)
    );
    assert_eq!(files[0].1.kept, 0x4000_0000);
    assert_eq!(sah.root.folders[1].name, b"Empty\0");
    assert_eq!(sah.tail, [0; 8]);
    assert_eq!(sah.free_list().map(|f| f.records.len()), Some(0));
    assert_eq!(sah.to_bytes().unwrap(), bytes);
}

#[test]
fn a_v1_index_keeps_its_root_name_and_free_list() {
    let tail = free_list(
        &[(b"Space left", 1 << 33, 5), (b"47.wld", 9, 0x0036_92a7)],
        0x0440_6a93,
    );
    let bytes = tree(1, false, b"data").raw(&tail).out;
    let sah = Sah::parse(&bytes).unwrap();
    assert_eq!((sah.version, sah.keyed), (1, None));
    assert_eq!(names(&sah)[1], "data\\Item\\Item.SData");
    let free = sah.free_list().unwrap();
    assert_eq!(free.records.len(), 2);
    assert_eq!(free.records[0].offset, 1 << 33);
    assert_eq!(free.records[1].name, b"47.wld\0");
    assert_eq!(free.last, 0x0440_6a93);
    assert_eq!(sah.to_bytes().unwrap(), bytes);
}

#[test]
fn an_odd_tail_is_kept_as_its_bytes() {
    for tail in [
        &b""[..],
        &[1, 2, 3, 4, 5],
        &free_list(&[(b"a", 1, 1)], 0)[..9],
    ] {
        let bytes = tree(0, false, b"").raw(tail).out;
        let sah = Sah::parse(&bytes).unwrap();
        assert_eq!(sah.tail, tail);
        assert_eq!(sah.free_list(), None);
        assert_eq!(sah.to_bytes().unwrap(), bytes);
    }
    // A count larger than the tail can hold is no free list either, and nothing is allocated for it.
    let huge = tree(0, false, b"")
        .raw(&u32::MAX.to_le_bytes())
        .raw(&[0; 4])
        .out;
    assert_eq!(Sah::parse(&huge).unwrap().free_list(), None);
}

#[test]
fn a_keyed_index_is_read_by_content_and_never_written() {
    for mode in [1, 2] {
        let bytes = tree(mode, true, b"data").raw(&[0; 8]).out;
        let sah = Sah::parse(&bytes).unwrap();
        assert_eq!(sah.keyed, Some(mode), "mode {mode}");
        assert_eq!(names(&sah)[2], "data\\Item\\x.dds");
        assert_eq!(sah.files()[1].1.offset, 5);
        let refused = sah.to_bytes().unwrap_err().to_string();
        assert!(refused.contains("read only"), "{refused}");
    }
}

#[test]
fn a_mode_1_index_stored_plain_reads_plain_as_the_ep8_sample() {
    let bytes = tree(1, false, b"data").raw(&[0; 8]).out;
    let sah = Sah::parse(&bytes).unwrap();
    assert_eq!((sah.version, sah.keyed), (1, None));
    assert_eq!(sah.to_bytes().unwrap(), bytes);
}

#[test]
fn a_walk_short_of_the_header_count_is_refused() {
    let mut bytes = tree(0, false, b"").raw(&[0; 8]).out;
    bytes[7] = 4;
    let refused = refusal(&bytes);
    assert!(refused.contains("says it holds 4 files"), "{refused}");
    assert!(refused.ends_with("its tree holds 3"), "{refused}");
    // A keyed walk must reach the count too.
    let mut keyed = tree(2, true, b"").raw(&[0; 8]).out;
    keyed[7] = 2;
    let refused = refusal(&keyed);
    assert!(refused.contains("says it holds 2 files"), "{refused}");
    assert!(refused.ends_with("(mode 2), holds 3"), "{refused}");
}

/// The game's rule for modes above 2 keys names and not counts, so a plain walk and a keyed one both reach the count
/// and the bytes cannot tell which names are right.
#[test]
fn a_mode_above_2_is_refused_in_words() {
    for mode in [3, 7, u32::MAX] {
        let refused = refusal(&tree(mode, false, b"").raw(&[0; 8]).out);
        assert!(refused.contains(&format!("mode {mode}")), "{refused}");
        assert!(refused.contains("data.sah"), "{refused}");
    }
}

/// Folders that each claim as many child folders as the bytes left can hold, nested 34 deep, in an index of the
/// largest size the reader takes.
fn nested_bomb(len: usize) -> Vec<u8> {
    let mut b = Bytes::header(0, 0, false);
    for _ in 0..34 {
        b = b.raw(&0u32.to_le_bytes()).raw(&0u32.to_le_bytes());
        let children = (len - b.out.len() - 4) / 12;
        b = b.folders(u32::try_from(children).unwrap());
    }
    let mut out = b.out;
    out.resize(len, 0);
    out
}

/// A damaged folder's name is quoted cut short: a name of 1,000 characters does not fill the refusal.
#[test]
fn a_long_folder_name_is_cut_in_the_refusal() {
    let long = [b'x'; 1000];
    let bytes = Bytes::header(0, 0, false)
        .folder(b"", 0)
        .folders(1)
        .folder(&long, 0x0FFF_FFFF)
        .out;
    let refused = refusal(&bytes);
    assert!(refused.contains("…\" at offset"), "{refused}");
    assert!(refused.len() < 400, "{} bytes: {refused}", refused.len());
    assert!(refused.contains(&"x".repeat(120)), "{refused}");
}

/// Each level's count fits the bytes left, but the levels together promise six times the index: the walk must stop
/// at the first child, before any level reserves room for what was promised.
#[test]
fn a_nested_folder_bomb_is_refused_at_its_first_child() {
    let len = usize::try_from(MAX_INDEX_BYTES).unwrap();
    let refused = refusal(&nested_bomb(len));
    assert!(
        refused.contains("the folder \"\" at offset 63 says it holds"),
        "{refused}"
    );
    assert!(
        refused.ends_with("folders, more than the index has room for"),
        "{refused}"
    );
}

#[test]
fn a_crafted_index_is_refused_in_words() {
    let header = || Bytes::header(0, 1, false);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("empty", Vec::new(), "data.sah"),
        ("not an index", b"PK\x03\x04 and more bytes".to_vec(), "SAH"),
        ("header cut", b"SAH\0\0\0\0".to_vec(), "truncated"),
        (
            "a name longer than the index",
            header().raw(&u32::MAX.to_le_bytes()).out,
            "name of 4294967295 bytes",
        ),
        (
            "a huge file count",
            header().folder(b"", u32::MAX).out,
            "4294967295 files",
        ),
        (
            "a huge folder count",
            header().folder(b"", 0).folders(u32::MAX).out,
            "4294967295 folders",
        ),
        (
            "a file record cut short",
            header()
                .folder(b"", 1)
                .name(FILE_NAME, b"a")
                .raw(&[0; 15])
                .out,
            "truncated",
        ),
        (
            "a huge header count",
            Bytes::header(0, u32::MAX, false)
                .folder(b"", 0)
                .folders(0)
                .out,
            "says it holds 4294967295 files",
        ),
    ];
    for (what, bytes, words) in cases {
        let refused = refusal(&bytes);
        assert!(refused.contains(words), "{what}: {refused}");
        assert!(refused.contains("data.sah"), "{what}: {refused}");
    }
}

/// A tree cannot point back at itself; what it can do is nest without end, which would run the walk out of stack.
#[test]
fn folders_nested_past_the_games_depth_are_refused() {
    let nested = |depth: usize| {
        let mut b = Bytes::header(0, 0, false).folder(b"", 0);
        for _ in 0..depth {
            b = b.folders(1).folder(b"d", 0);
        }
        b.folders(0).out
    };
    assert!(Sah::parse(&nested(32)).is_ok());
    for depth in [33, 100_000] {
        let refused = refusal(&nested(depth));
        assert!(refused.contains("deeper than 32"), "{refused}");
    }
}

#[test]
fn an_index_above_32_mib_is_refused_before_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.sah");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_INDEX_BYTES + 1).unwrap();
    drop(file);
    let refused = Sah::read(&path).unwrap_err().to_string();
    assert!(refused.contains("32 MiB"), "{refused}");
}

/// Writes a pair: the index and a `data.saf` of `saf` bytes.
fn pair(dir: &Path, index: &[u8], saf: &[u8]) -> std::path::PathBuf {
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    let sah = dir.join("data.sah");
    std::fs::write(&sah, index).unwrap();
    sah
}

#[test]
fn a_file_outside_the_saf_or_no_saf_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let past = |offset: u64, size: u32| {
        Bytes::header(0, 1, false)
            .folder(b"", 0)
            .folders(1)
            .folder(b"Item", 1)
            .file(b"Item.SData", offset, size, 0)
            .folders(0)
            .out
    };
    for (offset, size) in [(8, 3), (11, 0), (u64::MAX, 2), (0, u32::MAX)] {
        let sah = pair(dir.path(), &past(offset, size), b"10 bytes!!");
        let refused = match ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]) {
            Ok(_) => panic!("{offset} {size} opened"),
            Err(e) => e.to_string(),
        };
        assert!(
            refused.contains("Item\\Item.SData lies past the end of data.saf"),
            "{refused}"
        );
    }
    std::fs::remove_file(dir.path().join("data.saf")).unwrap();
    let refused =
        match ClientArchive::from_sah_with_keys(&dir.path().join("data.sah"), |_, _| Ok(true), &[])
        {
            Ok(_) => panic!("opened without data.saf"),
            Err(e) => e.to_string(),
        };
    assert!(
        refused.contains("There is no data.saf beside data.sah"),
        "{refused}"
    );
}

/// A full disk ends the extraction at the file it could not write: that file is counted and named as
/// failed with the disk's words, the files before it are written, and no file after it is tried.
#[test]
fn a_full_disk_stops_the_extraction_at_the_file_it_could_not_write() {
    use crate::archive::extract::{ExtractOptions, ROOM_FOR, extract_entries_with};
    let dir = tempfile::tempdir().unwrap();
    let index = Bytes::header(0, 3, false)
        .folder(b"", 3)
        .file(b"a.dg", 0, 1, 0)
        .file(b"b.dg", 1, 1, 0)
        .file(b"c.dg", 2, 1, 0)
        .folders(0)
        .raw(&[0; 8])
        .out;
    let pack =
        ClientArchive::from_sah_with_keys(&pair(dir.path(), &index, b"abc"), |_, _| Ok(true), &[])
            .unwrap();
    let out = dir.path().join("out");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut done = Vec::new();
    ROOM_FOR.set(Some(1));
    let report = extract_entries_with(
        &pack,
        &[0, 1, 2],
        &out,
        &ExtractOptions::default(),
        &cancel,
        |d, _| {
            done.push(d);
        },
    );
    ROOM_FOR.set(None);
    let report = report.unwrap();
    let full = std::io::Error::from(std::io::ErrorKind::StorageFull).to_string();
    assert_eq!((report.written, report.failed), (1, 1), "{report:?}");
    assert_eq!(report.failed_names, ["b.dg"]);
    let stopped = report.stopped.unwrap();
    assert!(
        stopped.contains(&full) && stopped.contains("b.dg"),
        "{stopped}"
    );
    assert_eq!(report.first_failure.as_deref(), Some(stopped.as_str()));
    assert_eq!(done, [1]);
    let names: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["a.dg"]);
}

#[test]
fn the_saf_refuses_a_read_past_its_end() {
    let dir = tempfile::tempdir().unwrap();
    pair(dir.path(), b"", b"0123456789");
    let saf = Saf::open(&dir.path().join("data.saf")).unwrap();
    assert_eq!(saf.len(), 10);
    assert_eq!(saf.read(8, 2).unwrap(), b"89");
    for (offset, size) in [(8, 3), (11, 0), (u64::MAX, 1)] {
        let refused = saf.read(offset, size).unwrap_err().to_string();
        assert!(refused.contains("past the end of data.saf"), "{refused}");
    }
}

/// `tree(0, false, b"")` as some servers ship it: other bytes in place of `SAH`, every file count stored as
/// `rotl(count, 5) ^ key`. Built by hand, so the reader is not checked against itself.
fn scrambled_tree(key: u32, rotation: u32, root_files: u32) -> Vec<u8> {
    let files = |n: u32| (n.rotate_left(rotation) ^ key).to_le_bytes();
    let mut b = Bytes::header(0, root_files + 2, false);
    b.out[..3].copy_from_slice(&[0xA9, 0x4F, 0xDD]);
    let mut b = b.name(DIRECTORY_NAME, b"").raw(&files(root_files));
    for i in 0..root_files {
        b = b.file(format!("r{i}.txt").as_bytes(), 0, 1, 0);
    }
    b.folders(2)
        .name(DIRECTORY_NAME, b"Item")
        .raw(&files(2))
        .file(b"Item.SData", 5, 3, 7)
        .file(b"x.dds", 8, 0, 0)
        .folders(0)
        .name(DIRECTORY_NAME, b"Empty")
        .raw(&files(0))
        .folders(0)
        .raw(&[0; 8])
        .out
}

#[test]
fn a_scrambled_index_finds_its_key_and_is_written_back_scrambled() {
    for (key, rotation, root_files) in [
        (0x1D4A_253E, 5, 3),
        (0x0BAD_F00D, 5, 0),
        (0, 5, 1),
        (0x58, 0, 10),
        (0x7B, 0, 0),
    ] {
        let bytes = scrambled_tree(key, rotation, root_files);
        let sah = Sah::parse(&bytes).unwrap();
        let scramble = Scramble {
            key,
            rotation,
            magic: [0xA9, 0x4F, 0xDD],
        };
        assert_eq!(
            (sah.keyed, sah.protection.clone()),
            (None, Some(Protection::Scrambled(scramble))),
            "{scramble:?}"
        );
        assert_eq!(sah.files().len(), root_files as usize + 2);
        assert_eq!(names(&sah).last().map(String::as_str), Some("Item\\x.dds"));
        // Written back exactly as read: the same magic, every count scrambled again.
        assert_eq!(sah.to_bytes().unwrap(), bytes, "{scramble:?}");
        let rebuilt = build::rebuilt(&sah).unwrap();
        assert_eq!(rebuilt.protection, sah.protection);
    }
}

#[test]
fn an_index_that_is_neither_plain_nor_scrambled_is_refused() {
    let mut bytes = scrambled_tree(0x1D4A_253E, 5, 3);
    // The header's count no longer matches the tree under any key.
    bytes[7] ^= 1;
    assert!(refusal(&bytes).contains("does not start with SAH"));
}

#[test]
fn a_crafted_scrambled_index_with_many_root_records_is_refused_quickly() {
    // 100,000 root records under a header count that no key reaches: at most a few walks are tried, not one per record.
    let mut bytes = scrambled_tree(0x1D4A_253E, 5, 100_000);
    bytes[7] ^= 1;
    let started = std::time::Instant::now();
    assert!(Sah::parse(&bytes).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

use super::encryption::testing::{encrypt, encrypt_with, envelope, recipe};
use super::encryption::{Chunk, Iv, Kdf, Mode, Pos, Recipe, SahKey, Span, Step};

const SERVER_KEY: [u8; 32] = [7; 32];

fn key(bytes: &[u8]) -> SahKey {
    SahKey::from_bytes(bytes.to_vec()).unwrap()
}

fn plain_tree() -> Vec<u8> {
    tree(0, false, b"").raw(&[0; 8]).out
}

/// A v0 index sealed as a server's encrypted data.sah in the ESAH tool's layout (`BENO`, as one server signs it).
fn encrypted_tree() -> (Vec<u8>, Vec<u8>) {
    let plain = plain_tree();
    let (r, head) = envelope(b"BENO");
    (encrypt_with(&plain, &SERVER_KEY, &r, Some(&head)), plain)
}

fn key_error(bytes: &[u8], keys: &[SahKey]) -> String {
    match Sah::parse_with_keys(bytes, keys) {
        Err(crate::FormatError::Key(message)) => message,
        other => panic!("not a key refusal: {other:?}"),
    }
}

#[test]
fn an_encrypted_index_opens_with_its_key_and_is_written_back_sealed_with_it() {
    let (bytes, plain) = encrypted_tree();
    let keys = [key(&[9; 32]), key(&SERVER_KEY)];
    let sah = Sah::parse_with_keys(&bytes, &keys).unwrap();
    // The same index the plain bytes give, only marked encrypted.
    assert_eq!(
        Sah {
            protection: None,
            ..sah.clone()
        },
        Sah::parse(&plain).unwrap()
    );
    assert_eq!(names(&sah), ["a.txt", "Item\\Item.SData", "Item\\x.dds"]);
    let Some(Protection::Encrypted(e)) = &sah.protection else {
        panic!("{:?}", sah.protection)
    };
    // Found with nothing told: the header, the nonce, the tag and the size field.
    assert_eq!(e.recipe, envelope(b"BENO").0);
    assert_eq!(
        e.words(),
        "AES-256-GCM, a 64-byte header, its nonce at byte 16, its tag at byte 28, its size at byte 8"
    );
    assert_eq!(e.key, keys[1], "the key that opened it is kept");
    // Written back with the same key and header, under a new nonce; without the key it does not open.
    let written = sah.to_bytes().unwrap();
    assert_eq!(written[..8], bytes[..8]);
    assert_eq!(written[44..64], bytes[44..64]);
    assert_ne!(written[16..28], bytes[16..28], "a new nonce");
    assert_eq!(sah.reparse(&written).unwrap(), sah);
    assert_eq!(Sah::parse_with_keys(&written, &keys[1..]).unwrap(), sah);
    assert!(matches!(
        Sah::parse(&written),
        Err(crate::FormatError::Key(_))
    ));
    assert!(
        written.windows(3).all(|w| w != b"SAH"),
        "nothing of it is plain"
    );
    assert_eq!(build::rebuilt(&sah).unwrap().protection, sah.protection);
}

/// The recipes each key size is tried in: every mode, the IV or nonce first, after a header, in the key file, zero
/// or at the end, GCM's tag before or after the data, the header authenticated, and GCM in chunks.
fn every_recipe() -> Vec<Recipe> {
    let at = |n| Iv::At { pos: Pos::start(n) };
    let mut out = vec![
        envelope(b"ESAH").0,
        recipe(Mode::Gcm, |r| {
            r.header = 12;
            r.iv = at(0);
            r.trailer = 16;
            r.tag = Some(Pos::end(16));
        }),
        recipe(Mode::Gcm, |r| {
            r.header = 28;
            r.iv = at(0);
            r.tag = Some(Pos::start(12));
        }),
        recipe(Mode::Gcm, |r| {
            r.header = 20;
            r.iv = at(8);
            r.trailer = 16;
            r.tag = Some(Pos::end(16));
            r.aad_header = true;
        }),
        recipe(Mode::Gcm, |r| {
            r.iv = Iv::At { pos: Pos::end(28) };
            r.trailer = 28;
            r.tag = Some(Pos::end(16));
        }),
        recipe(Mode::Ecb, |r| r.padded = true),
        recipe(Mode::Ecb, |_| {}),
    ];
    for mode in [Mode::Cbc, Mode::Ctr, Mode::Cfb, Mode::Ofb] {
        let padded = mode == Mode::Cbc;
        for (header, trailer, iv) in [
            (16, 0, at(0)),
            (32, 0, at(8)),
            (0, 16, Iv::At { pos: Pos::end(16) }),
            (0, 0, Iv::FromKey),
            (0, 0, Iv::Zero),
        ] {
            out.push(recipe(mode, |r| {
                r.header = header;
                r.trailer = trailer;
                r.iv = iv;
                r.padded = padded;
            }));
        }
    }
    out.push(recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = at(0);
    }));
    out
}

/// Every recipe, with each key size (and an IV in the key file where the recipe takes one): it opens with its key
/// into the same index, is found in that recipe with nothing told, and is written back in it so that it opens again.
#[test]
fn every_aes_layout_and_key_size_opens_and_is_written_back_in_its_layout() {
    let plain = plain_tree();
    let index = Sah::parse(&plain).unwrap();
    for stated in every_recipe() {
        for bits in [128, 192, 256] {
            let mut raw: Vec<u8> = (1..=bits / 8).map(|b| b as u8).collect();
            if stated.iv == Iv::FromKey {
                raw.extend([0xA5; 16]);
            }
            let head = (stated.header == 64).then(|| envelope(b"ESAH").1);
            let bytes = encrypt_with(&plain, &raw, &stated, head.as_deref());
            let what = format!("{stated:?}, AES-{bits}");
            let sah = Sah::parse_with_keys(&bytes, &[key(&[9; 32]), key(&raw)])
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_same_tree(&sah, &index, &what);
            let Some(Protection::Encrypted(e)) = &sah.protection else {
                panic!("{what}: {:?}", sah.protection)
            };
            assert_eq!(e.recipe, stated, "{what}");
            assert!(
                e.words().starts_with(&format!("AES-{bits}-")),
                "{what}: {}",
                e.words()
            );
            let written = sah.to_bytes().unwrap();
            assert_eq!(sah.reparse(&written).unwrap(), sah, "{what}");
            assert!(
                Sah::parse(&written).is_err(),
                "{what}: not readable without its key"
            );
        }
    }
}

/// The same tree; not padded, the zeros that fill the last block read as more of the tail.
fn assert_same_tree(sah: &Sah, index: &Sah, what: &str) {
    assert!(
        sah.tail.starts_with(&index.tail) && sah.tail[index.tail.len()..].iter().all(|&b| b == 0),
        "{what}"
    );
    assert_eq!(
        Sah {
            protection: None,
            tail: index.tail.clone(),
            ..sah.clone()
        },
        *index,
        "{what}"
    );
}

/// GCM in chunks (each chunk's nonce stepped from the first, or stored before it) and keys derived from the key file
/// (SHA-256, HKDF with no salt or a salt from the header): found with nothing told too.
#[test]
fn chunked_gcm_and_derived_keys_are_found_and_written_back() {
    let mut plain = plain_tree();
    plain.resize(plain.len() + 3000, 0);
    let index = Sah::parse(&plain).unwrap();
    let chunked = |size, nonce, header, iv| {
        recipe(Mode::Gcm, |r| {
            r.header = header;
            r.iv = iv;
            r.chunk = Some(Chunk::new(size, nonce));
        })
    };
    let at = |n| Iv::At { pos: Pos::start(n) };
    let hkdf = |salt| Kdf::Hkdf {
        salt,
        info: String::new(),
        info_by: None,
        len: 32,
    };
    let cases = [
        chunked(512, Step::XorBe, 24, at(12)),
        chunked(1024 - 16, Step::AddBe, 12, at(0)),
        chunked(1024, Step::XorLe, 12, at(0)),
        chunked(512 - 28, Step::Stored, 4, Iv::Zero),
        recipe(Mode::Cbc, |r| {
            r.header = 16;
            r.iv = at(0);
            r.padded = true;
            r.kdf = Kdf::Sha256 { len: 32 };
        }),
        recipe(Mode::Ctr, |r| {
            r.kdf = Kdf::Hkdf {
                salt: None,
                info: String::new(),
                info_by: None,
                len: 16,
            };
        }),
        recipe(Mode::Gcm, |r| {
            r.kdf = hkdf(Some(Span {
                pos: Pos::start(8),
                len: 16,
            }));
            r.header = 40;
            r.iv = at(24);
            r.trailer = 16;
            r.tag = Some(Pos::end(16));
        }),
    ];
    for stated in cases {
        let bytes = encrypt(&plain, &SERVER_KEY, &stated);
        let what = format!("{stated:?}");
        let sah = Sah::parse_with_keys(&bytes, &[key(&SERVER_KEY)])
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_same_tree(&sah, &index, &what);
        let Some(Protection::Encrypted(e)) = &sah.protection else {
            panic!("{what}")
        };
        // A few chunks may not tell adding the chunk's number from xoring it in (`agree` writes either alike).
        let alike = |r: &Recipe| Recipe {
            chunk: r.chunk.map(|c| Chunk {
                nonce: if c.nonce == Step::AddBe {
                    Step::XorBe
                } else {
                    c.nonce
                },
                ..c
            }),
            ..r.clone()
        };
        assert_eq!(alike(&e.recipe), alike(&stated), "{what}");
        let written = sah.to_bytes().unwrap();
        assert_eq!(sah.reparse(&written).unwrap(), sah, "{what}");
    }
}

/// A layout nothing finds by itself (PBKDF2, an HKDF info) opens once its owner states it, and only then.
#[test]
fn a_stated_layout_opens_what_is_not_found_by_itself() {
    let plain = plain_tree();
    let stated = recipe(Mode::Gcm, |r| {
        r.kdf = Kdf::Pbkdf2 {
            salt: Some(Span {
                pos: Pos::start(4),
                len: 16,
            }),
            iterations: 2000, // not a count the search tries
            len: 32,
            prf: crate::sah::encryption::Hash::Sha256,
        };
        r.header = 32;
        r.iv = Iv::At {
            pos: Pos::start(20),
        };
        r.trailer = 16;
        r.tag = Some(Pos::end(16));
        r.aad_header = true;
    });
    let bytes = encrypt(&plain, &SERVER_KEY, &stated);
    assert!(key_error(&bytes, &[key(&SERVER_KEY)]).contains("none of the 1 data.sah keys"));
    let told = key(&SERVER_KEY).with_layout(stated.clone()).unwrap();
    let sah = Sah::parse_with_keys(&bytes, std::slice::from_ref(&told)).unwrap();
    let Some(Protection::Encrypted(e)) = &sah.protection else {
        panic!()
    };
    assert_eq!(e.recipe, stated);
    let written = sah.to_bytes().unwrap();
    assert_eq!(written[..20], bytes[..20], "the salt and header kept");
    assert_eq!(Sah::parse_with_keys(&written, &[told]).unwrap(), sah);
    // A stated layout that cannot be is refused when it is given.
    let wrong = recipe(Mode::Cbc, |r| r.tag = Some(Pos::end(16)));
    assert!(key(&SERVER_KEY).with_layout(wrong).is_err());
}

#[test]
fn an_encrypted_index_without_its_key_is_refused_for_the_key() {
    let (bytes, _) = encrypted_tree();
    assert!(key_error(&bytes, &[]).contains("add that server's key file under Keys"));
    assert!(key_error(&bytes, &[key(&[9; 32])]).contains("none of the 1 data.sah keys"));
    assert!(matches!(
        Sah::parse(&bytes),
        Err(crate::FormatError::Key(_))
    ));
    // Another layout, with no key or a wrong one.
    let cbc = encrypt(
        &plain_tree(),
        &SERVER_KEY,
        &recipe(Mode::Cbc, |r| {
            r.header = 16;
            r.iv = Iv::At { pos: Pos::start(0) };
            r.padded = true;
        }),
    );
    assert!(refusal(&cbc).contains("If its server encrypted it with AES"));
    assert!(key_error(&cbc, &[key(&[9; 16])]).contains("none of the 1 data.sah keys opens it"));
}

#[test]
fn a_changed_byte_of_an_encrypted_index_fails_its_tag() {
    let (mut bytes, _) = encrypted_tree();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    assert!(key_error(&bytes, &[key(&SERVER_KEY)]).contains("none of the 1"));
}

#[test]
fn an_index_whose_last_byte_looks_like_padding_is_taken_as_padded_and_its_tree_kept() {
    // A whole number of blocks, its last byte 0x01, not padded: the bytes cannot tell it from a padded one. It is taken
    // as padded (the safer wrong guess): the same tree, and written back the same length, as the one byte taken off
    // as padding is padding again.
    let mut plain = plain_tree();
    plain.resize(plain.len().next_multiple_of(16), 0);
    *plain.last_mut().unwrap() = 1;
    let index = Sah::parse(&plain).unwrap();
    let stated = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
    });
    let bytes = encrypt(&plain, &SERVER_KEY, &stated);
    let sah = Sah::parse_with_keys(&bytes, &[key(&SERVER_KEY)]).unwrap();
    assert_eq!(sah.root, index.root);
    assert_eq!(sah.tail, index.tail[..index.tail.len() - 1]);
    let written = sah.to_bytes().unwrap();
    assert_eq!(written.len(), bytes.len());
    assert_eq!(sah.reparse(&written).unwrap(), sah);
}

/// A tag inside an authenticated header is zero there for the authentication; a stated layout whose fields overlap
/// opens, but is refused on save rather than written over itself.
#[test]
fn a_tag_in_an_authenticated_header_and_overlapping_fields() {
    let plain = plain_tree();
    let stated = recipe(Mode::Gcm, |r| {
        r.header = 48;
        r.iv = Iv::At { pos: Pos::start(4) };
        r.tag = Some(Pos::start(16));
        r.aad_header = true;
    });
    let bytes = encrypt(&plain, &SERVER_KEY, &stated);
    let told = key(&SERVER_KEY).with_layout(stated.clone()).unwrap();
    let sah = Sah::parse_with_keys(&bytes, std::slice::from_ref(&told)).unwrap();
    assert_eq!(
        Sah::parse_with_keys(&sah.to_bytes().unwrap(), &[told]).unwrap(),
        sah
    );

    let overlapping = recipe(Mode::Gcm, |r| {
        r.header = 48;
        r.iv = Iv::At { pos: Pos::start(4) };
        r.tag = Some(Pos::start(10));
    });
    let opened = recipe(Mode::Gcm, |r| {
        r.header = 48;
        r.iv = Iv::At { pos: Pos::start(4) };
        r.tag = Some(Pos::start(20));
    });
    let ok = encrypt(&plain, &SERVER_KEY, &opened);
    let sah = Sah::parse_with_keys(&ok, &[key(&SERVER_KEY).with_layout(opened).unwrap()]).unwrap();
    let Some(Protection::Encrypted(e)) = &sah.protection else {
        panic!()
    };
    let mut clash = e.clone();
    clash.recipe = overlapping;
    let err = clash.seal(&plain).unwrap_err().to_string();
    assert!(err.contains("overlap"), "{err}");
}

#[test]
fn a_recipe_file_opens_an_index_and_writes_it_back_through_its_layers() {
    use super::encryption::doc::{Bytes, CodecName, CodecSpec, KeyStep, Layer, RecipeDoc, Role};
    let index = Sah::parse(&plain_tree()).unwrap();
    let ctr = recipe(super::encryption::Mode::Ctr, |r| {
        r.header = 16;
        r.iv = super::encryption::Iv::At {
            pos: super::encryption::Pos::start(0),
        };
    });
    let doc = RecipeDoc {
        roles: vec![Role {
            name: "pass".into(),
            about: String::new(),
            form: studio_crypt::keytext::KeyForm::Text,
        }],
        layers: vec![
            Layer::Cipher {
                recipe: ctr,
                key: vec![
                    KeyStep::Bytes {
                        bytes: Bytes::Role {
                            role: "pass".into(),
                        },
                    },
                    KeyStep::Hash {
                        hash: studio_crypt::hash::HashId::Sha256,
                        before: None,
                        after: None,
                    },
                ],
                iv: Vec::new(),
                sbox: Vec::new(),
            },
            Layer::Codec {
                size: None,
                codec: CodecSpec::Name(CodecName::Zstd),
            },
        ],
        ..RecipeDoc::single(recipe(super::encryption::Mode::Ecb, |_| {}))
    };
    let key = SahKey::with_recipe(
        doc.clone(),
        vec![("pass".into(), b"a server's passphrase".to_vec())],
    )
    .unwrap();
    let file = doc
        .encrypt(
            &index.to_bytes().unwrap(),
            &super::encryption::doc::Context::new(
                &[(
                    "pass".into(),
                    zeroize::Zeroizing::new(b"a server's passphrase".to_vec()),
                )],
                "data.sah",
            ),
            &[
                super::encryption::doc::Kept::Cipher {
                    head: vec![1; 16],
                    tail: Vec::new(),
                },
                super::encryption::doc::Kept::None,
            ],
        )
        .unwrap();
    assert!(Sah::parse(&file).is_err());
    let sah = Sah::parse_with_keys(&file, std::slice::from_ref(&key)).unwrap();
    assert!(
        matches!(sah.protection, Some(Protection::Layered(_))),
        "{:?}",
        sah.protection
    );
    assert_eq!(sah.root, index.root);
    let written = sah.to_bytes().unwrap();
    assert_ne!(written, file, "a new IV");
    assert_eq!(sah.reparse(&written).unwrap(), sah);
    // Another passphrase does not open it, and nothing is named in the error but counts.
    let wrong =
        SahKey::with_recipe(doc.clone(), vec![("pass".into(), b"another".to_vec())]).unwrap();
    let why = Sah::parse_with_keys(&file, &[wrong])
        .unwrap_err()
        .to_string();
    assert!(!why.contains("passphrase"), "{why}");
    // A role with no key file is refused up front.
    assert!(SahKey::with_recipe(doc.clone(), Vec::new()).is_err());
    // A script with no encode opens it but refuses to write.
    let mut read_only = doc;
    read_only.layers.push(Layer::Script {
        source: "fn decode(level) { output(archive_bytes(0, archive_len())); }".into(),
        lang: Default::default(),
        roles: Vec::new(),
    });
    let inner = read_only.layers.pop().unwrap();
    read_only.layers.insert(1, inner);
    let key = SahKey::with_recipe(
        read_only,
        vec![("pass".into(), b"a server's passphrase".to_vec())],
    )
    .unwrap()
    .with_scripts(true);
    let sah = Sah::parse_with_keys(&file, &[key]).unwrap();
    assert!(
        sah.to_bytes()
            .unwrap_err()
            .to_string()
            .contains("read only")
    );
}

/// Encrypt-then-MAC kept as base64 text (Fernet's shape): a 64-byte key file (an HMAC key, then the AES key), the IV,
/// the data in CBC, and an HMAC-SHA256 of both. Found with nothing told, refused when the MAC is wrong, and written
/// back as text with a MAC computed anew; a MAC that does not check is kept as it is.
#[test]
fn encrypt_then_mac_kept_as_base64_opens_checks_its_mac_and_writes_a_new_one() {
    use base64::Engine as _;
    use hmac::{Hmac, KeyInit as _, Mac as _};
    let b64 = base64::engine::general_purpose::STANDARD;
    let mac_of = |key: &[u8], data: &[u8]| {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(key).unwrap();
        m.update(data);
        m.finalize().into_bytes().to_vec()
    };
    let plain = plain_tree();
    let index = Sah::parse(&plain).unwrap();
    let both: Vec<u8> = (0..64u8).map(|b| b.wrapping_mul(29) ^ 0x5A).collect();
    let cbc = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.padded = true;
    });
    let mut sealed = encrypt(&plain, &both[32..], &cbc);
    sealed.extend(mac_of(&both[..32], &sealed));
    let text = b64.encode(&sealed).into_bytes();
    let keys = [key(&both)];

    let sah = Sah::parse_with_keys(&text, &keys).unwrap();
    assert_same_tree(&sah, &index, "etm");
    let again = sah.to_bytes().unwrap();
    let raw = b64.decode(&again).unwrap();
    let (body, tag) = raw.split_at(raw.len() - 32);
    assert_eq!(tag, &mac_of(&both[..32], body)[..], "the MAC written back");

    // A MAC that does not check is no MAC the studio can tell: those bytes are kept as they are, never made right.
    let mut wrong = sealed.clone();
    let last = wrong.len() - 1;
    wrong[last] ^= 1;
    let kept = Sah::parse_with_keys(&b64.encode(&wrong).into_bytes(), &keys).unwrap();
    let raw = b64.decode(kept.to_bytes().unwrap()).unwrap();
    assert_eq!(raw[raw.len() - 32..], wrong[wrong.len() - 32..]);
}

/// CBC in chunks whose numbering two schemes read alike but for a letter of a name: which is right cannot be told, so
/// it opens read only and says why.
#[test]
fn cbc_chunks_numbered_in_a_way_its_bytes_cannot_tell_open_read_only() {
    let index = |len: usize| {
        let count = 40u32;
        let mut b = Bytes::header(0, count, false).folder(b"", count);
        for i in 0..count {
            let name: Vec<u8> = (0..len)
                .map(|j| b'a' + ((i as usize + j) % 26) as u8)
                .collect();
            b = b.file(&name, u64::from(i), 1, 0);
        }
        b.folders(0).raw(&[0; 8]).out
    };
    // The second chunk's first block starts and ends inside a name: the bits its IV's numbering changes are letters.
    let plain = (100..200)
        .map(index)
        .find(|p| p.len() > 4200 && p[4096].is_ascii_lowercase() && p[4111].is_ascii_lowercase())
        .unwrap();
    let r = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.padded = true;
        r.chunk = Some(Chunk::new(4096, Step::XorLe));
    });
    let bytes = encrypt(&plain, &SERVER_KEY, &r);
    let sah = Sah::parse_with_keys(&bytes, &[key(&SERVER_KEY)]).unwrap();
    let why = sah.read_only_reason().unwrap();
    assert!(why.contains("another recipe"), "{why}");
    let refused = sah.to_bytes().unwrap_err().to_string();
    assert!(refused.contains("read only"), "{refused}");
}

#[test]
fn a_recipe_whose_script_cannot_write_back_makes_the_index_read_only() {
    use super::encryption::doc::{Bytes, Layer, RecipeDoc, ScriptLang};
    let plain = plain_tree();
    let doc = RecipeDoc {
        layers: vec![
            Layer::Xor {
                with: Bytes::Text { text: "k".into() },
            },
            Layer::Script {
                source: "fn decode(level) { output(archive_bytes(0, archive_len())); }".into(),
                lang: ScriptLang::Rhai,
                roles: Vec::new(),
            },
        ],
        ..RecipeDoc::single(recipe(super::encryption::Mode::Ecb, |_| {}))
    };
    let key = SahKey::with_recipe(doc, vec![("key".into(), vec![7; 32])])
        .unwrap()
        .with_scripts(true);
    let file: Vec<u8> = plain.iter().map(|b| b ^ b'k').collect();
    let sah = Sah::parse_with_keys(&file, &[key]).unwrap();
    assert!(matches!(sah.protection, Some(Protection::Layered(_))));
    let why = sah.read_only_reason().unwrap();
    assert!(why.contains("script"), "{why}");
    assert!(sah.to_bytes().is_err());
}

/// The one pair of Episode 8's client (ps0032): two files of different folders whose whole paths give one number.
#[test]
fn files_of_two_folders_with_one_path_number_are_found_fast() {
    let lost = br"Monster\DDS\Arthelstan_handbn.dds";
    let read = br"Strip\ANI\NPC_strip_l_03_idle.ANI";
    assert_eq!(super::path_twins(&[lost, b"a.txt", read]), [(0, 2)]);
    // One path twice is told by its folder already.
    assert!(super::path_twins(&[lost, &lost.to_ascii_lowercase()]).is_empty());

    let mut many: Vec<Vec<u8>> = (0..60_000)
        .map(|i| format!(r"Folder{}\File{i}.dds", i % 100).into_bytes())
        .collect();
    many.extend([lost.to_vec(), read.to_vec()]);
    let many: Vec<&[u8]> = many.iter().map(Vec::as_slice).collect();
    let started = std::time::Instant::now();
    assert!(super::path_twins(&many).contains(&(60_000, 60_001)));
    assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
}
