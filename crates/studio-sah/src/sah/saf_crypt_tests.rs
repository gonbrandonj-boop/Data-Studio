//! A client whose data.saf is encrypted (over the whole file, per entry, or both) or split in parts: opened, its
//! entries read through the recipes; saved, new files written through them and read back by a new open; a failed
//! save cut back.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use super::edit::{self, Edit};
use super::edit_tests::{AT, add, client, state};
use super::encryption::doc::RecipeDoc;
use super::encryption::saf::SafCrypt;
use super::saf_store::RawSaf;
use super::{Sah, SahKey};
use crate::archive::ClientArchive;
use crate::crypto::sha256;

pub(crate) const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

pub(crate) fn key(target: &str, layers: &str) -> SahKey {
    let doc: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap();
    let role: Vec<u8> = (0..32u8).map(|i| b'a' + i % 26).collect();
    SahKey::with_recipe(doc, vec![("key".into(), role)]).unwrap()
}

/// CTR inside CBC over the whole file, each with its IV in its header.
fn whole() -> SahKey {
    let c = |mode: &str| {
        format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"{mode}","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE}]}}"#
        )
    };
    key("saf", &format!("{},{}", c("cbc"), c("ctr")))
}

/// GCM per entry, its key the role's hashed with the entry's path.
fn per_entry() -> SahKey {
    key(
        "entry",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"trailer":16}},"key":[{ROLE},{{"step":"append","bytes":{{"from":"entryPath"}}}},{{"step":"hash","hash":"sha256"}}]}}"#
        ),
    )
}

/// An empty client in `dir` whose data.saf holds only its recipes' headers.
pub(crate) fn empty_client(dir: &Path, keys: &[SahKey]) -> (PathBuf, [u8; 32]) {
    let index = super::build::empty(false);
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.join("data.sah"), &bytes).unwrap();
    let saf = dir.join("data.saf");
    std::fs::write(&saf, b"").unwrap();
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&saf)
        .unwrap();
    let raw = RawSaf::one(file, &saf).unwrap();
    let crypt = SafCrypt::create(&index, keys, &raw).unwrap();
    // An outermost layer run in memory holds the headers until it is sealed.
    if let Some(c) = crypt.filter(|_| std::fs::metadata(&saf).unwrap().len() == 0) {
        c.flush(&raw).unwrap();
    }
    (dir.join("data.sah"), sha256(&bytes))
}

/// A file that shows its client's key is right, under a recipe with no tag too: a second save asks for that.
const READABLE: &[u8] =
    b"a file of readable text, long enough that bytes opened with a wrong key could not look like it";

fn big() -> Vec<u8> {
    (0..70_000u32).map(|i| (i * 7 % 253) as u8).collect()
}

pub(crate) fn entry(pack: &ClientArchive, name: &[u8]) -> Vec<u8> {
    let i = pack
        .entries()
        .iter()
        .position(|e| e.name == name)
        .unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(name)));
    pack.read_entry(i).unwrap()
}

/// Saved at a time of its own (each save keeps the index from before it under that time).
pub(crate) fn save(sah: &Path, edits: &[Edit], keys: &[SahKey]) -> edit::Saved {
    let opened = sha256(&std::fs::read(sah).unwrap());
    let n = std::fs::read_dir(sah.parent().unwrap()).unwrap().count();
    let at = format!("{AT}{n}");
    edit::apply_with_keys(sah, None, &opened, &at, edits, keys).unwrap()
}

/// Files added and replaced through each kind of recipe read back through it, from a new open; the data.saf bytes
/// before a save stay as they were.
#[test]
fn saves_write_through_the_data_saf_recipes_and_open_again() {
    for keys in [vec![whole()], vec![per_entry()], vec![whole(), per_entry()]] {
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(
            &sah,
            &[add(b"a.txt", b"hello"), add(b"b\\c.dat", &big())],
            &keys,
        );
        let raw = std::fs::read(dir.path().join("data.saf")).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"hello"), "stored encrypted");
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        assert_eq!(entry(&pack, b"a.txt"), b"hello");
        assert_eq!(entry(&pack, b"b\\c.dat"), big());
        let a = pack
            .entries()
            .iter()
            .position(|e| e.name == b"a.txt")
            .unwrap();
        assert_eq!(pack.read_entry_prefix(a, 3).unwrap(), b"hel");
        drop(pack);
        // Replaced: appended after the last byte, the bytes before it as they were.
        let before = std::fs::read(dir.path().join("data.saf")).unwrap();
        save(
            &sah,
            &[Edit::Replace {
                entry: 0,
                bytes: b"HELLO again".to_vec(),
            }],
            &keys,
        );
        let after = std::fs::read(dir.path().join("data.saf")).unwrap();
        assert_eq!(after[..before.len()], before[..]);
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        assert_eq!(entry(&pack, b"a.txt"), b"HELLO again");
        assert_eq!(entry(&pack, b"b\\c.dat"), big());
        drop(pack);
        // A per-entry recipe stores each entry with its IV and tag: the index gives the stored size.
        let index = Sah::parse(&std::fs::read(&sah).unwrap()).unwrap();
        let sizes: Vec<u32> = index.files().iter().map(|(_, f)| f.size).collect();
        let sealed = keys
            .iter()
            .any(|k| k.recipe().unwrap().target == super::encryption::doc::Target::Entry);
        assert_eq!(sizes, if sealed { [39, 70_028] } else { [11, 70_000] });
    }
}

/// Where data.saf ended before the save: [`misread`] misreads what the save wrote after it.
static OLD_END: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn misread(file: &std::fs::File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    crate::fileio::read_exact_at(file, offset, buf)?;
    let new = offset + buf.len() as u64 > OLD_END.load(std::sync::atomic::Ordering::SeqCst);
    if let Some(b) = buf.last_mut().filter(|_| new) {
        *b ^= 1;
    }
    Ok(())
}

/// A save whose files do not read back through the recipes is taken back: data.saf cut to its old bytes, nothing
/// left.
#[test]
fn a_save_that_does_not_read_back_is_cut_back() {
    for keys in [vec![whole()], vec![per_entry()]] {
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(&sah, &[add(b"a.txt", READABLE)], &keys);
        let before = state(dir.path());
        OLD_END.store(
            std::fs::metadata(dir.path().join("data.saf"))
                .unwrap()
                .len(),
            std::sync::atomic::Ordering::SeqCst,
        );
        let opened = sha256(&std::fs::read(&sah).unwrap());
        let io = edit::Io {
            read_at: misread,
            rename: |from, to| std::fs::rename(from, to),
        };
        let err = edit::save_keyed(&sah, None, &opened, AT, &[add(b"b.txt", &big())], io, &keys)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Nothing was saved"), "{err}");
        assert!(!err.contains("not confirmed"), "refused too early: {err}");
        assert_eq!(state(dir.path()), before, "{err}");
    }
}

/// A recipe that cannot write (its key combined with the data, key writes off) refuses the save before anything is
/// written; the client still opens.
#[test]
fn a_read_only_data_saf_recipe_refuses_the_save() {
    let layers = format!(r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}"#);
    let on = [key("saf", &layers).with_key_writes(true)];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &on);
    save(&sah, &[add(b"a.txt", b"hello")], &on);
    let off = [key("saf", &layers)];
    let before = state(dir.path());
    let opened = sha256(&std::fs::read(&sah).unwrap());
    let err = edit::apply_with_keys(&sah, None, &opened, AT, &[add(b"b.txt", b"x")], &off)
        .unwrap_err()
        .to_string();
    assert!(err.contains("key writes"), "{err}");
    assert_eq!(state(dir.path()), before);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &off).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), b"hello");
}

/// A data.saf split in parts reads as one; a save appends to the last part only, and a new open reads it.
#[test]
fn a_split_data_saf_reads_as_one_and_a_save_grows_its_last_part() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = client(dir.path(), b"", 0);
    std::fs::remove_file(dir.path().join("data.saf")).unwrap();
    let (first, second) = (
        dir.path().join("data.saf.001"),
        dir.path().join("data.saf.002"),
    );
    std::fs::write(&first, b"helloOLDSD").unwrap();
    std::fs::write(&second, b"ATANEXTxyz").unwrap();
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    assert_eq!(pack.read_entry(2).unwrap(), b"SDATA");
    assert_eq!(pack.read_entry(3).unwrap(), b"NEXT");
    drop(pack);
    let saved = save(&sah, &[add(b"new.txt", b"NEW BYTES")], &[]);
    assert_eq!(saved.appended, 9);
    assert_eq!(std::fs::read(&first).unwrap(), b"helloOLDSD");
    assert_eq!(std::fs::read(&second).unwrap(), b"ATANEXTxyzNEW BYTES");
    assert!(!dir.path().join("data.saf").exists());
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    assert_eq!(entry(&pack, b"new.txt"), b"NEW BYTES");
    assert_eq!(pack.read_entry(0).unwrap(), b"hello");
}

static READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CANCEL_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CANCEL: std::sync::LazyLock<std::sync::Arc<std::sync::atomic::AtomicBool>> =
    std::sync::LazyLock::new(Default::default);

/// Reads as the disk does, and cancels the save at the `CANCEL_AT`th read.
fn cancelling_read(file: &std::fs::File, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
    use std::sync::atomic::Ordering;
    if READS.fetch_add(1, Ordering::SeqCst) + 1 == CANCEL_AT.load(Ordering::SeqCst) {
        CANCEL.store(true, Ordering::SeqCst);
    }
    crate::fileio::read_exact_at(file, offset, buf)
}

/// A save cancelled part way (after its bytes are appended, while they are read back or between files) leaves the
/// client exactly as it was; one cancelled before it starts writes nothing.
#[test]
fn a_cancelled_save_leaves_the_client_as_it_was() {
    use std::sync::atomic::Ordering;
    let cases: [(Vec<SahKey>, usize); 4] = [
        (vec![], 1),
        (vec![whole()], 4),
        (vec![per_entry()], 2),
        (vec![whole(), per_entry()], 6),
    ];
    for (keys, at) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(&sah, &[add(b"a.txt", READABLE)], &keys);
        let before = state(dir.path());
        let opened = sha256(&std::fs::read(&sah).unwrap());
        READS.store(0, Ordering::SeqCst);
        CANCEL_AT.store(at, Ordering::SeqCst);
        CANCEL.store(false, Ordering::SeqCst);
        let io = edit::Io {
            read_at: cancelling_read,
            rename: |from, to| std::fs::rename(from, to),
        };
        let edits = [add(b"b.txt", &big()), add(b"c.txt", b"more")];
        let err = {
            let _cancel = super::encryption::cancel_scope(&CANCEL);
            edit::save_keyed(
                &sah,
                None,
                &opened,
                "2026-12-11 14.05.40",
                &edits,
                io,
                &keys,
            )
        }
        .unwrap_err()
        .to_string();
        assert!(
            CANCEL.load(Ordering::SeqCst),
            "{} keys: never cancelled",
            keys.len()
        );
        assert!(err.contains(super::encryption::CANCELLED), "{err}");
        assert_eq!(state(dir.path()), before, "{err}");
        // The client still opens as it was.
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        assert_eq!(entry(&pack, b"a.txt"), READABLE);
    }
    // Cancelled before it starts: refused, nothing written.
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let before = state(dir.path());
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let err = edit::apply_cancellable(&sah, None, &opened, AT, &[add(b"x.txt", b"x")], &[], &flag)
        .unwrap_err()
        .to_string();
    assert!(err.contains(super::encryption::CANCELLED), "{err}");
    assert_eq!(state(dir.path()), before);
}

/// M1: a save killed part way through a block leaves a partial last block; the client still opens, and the next
/// save writes over it.
#[test]
fn a_partial_block_a_killed_save_left_is_read_past_and_written_over() {
    use std::io::Write as _;
    let keys = [whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"a.txt", READABLE)], &keys);
    let saf = dir.path().join("data.saf");
    let whole_len = std::fs::metadata(&saf).unwrap().len();
    // What a save killed after 7 bytes of its next block leaves.
    std::fs::OpenOptions::new()
        .append(true)
        .open(&saf)
        .unwrap()
        .write_all(b"partial")
        .unwrap();
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), READABLE);
    drop(pack);
    save(&sah, &[add(b"b.txt", &big())], &keys);
    let now = std::fs::metadata(&saf).unwrap().len();
    // Two headers of 16 bytes, then whole CBC blocks: the partial bytes are gone.
    assert_eq!((now - 32) % 16, 0, "{now}");
    assert!(now > whole_len);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), READABLE);
    assert_eq!(entry(&pack, b"b.txt"), big());
}

/// GCM in chunks of 4096 over the whole data.saf, each tag after its chunk (`tags` "afterNonce" puts it before).
fn gcm_chunks(tags: &str) -> SahKey {
    key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"chunk":{{"size":4096,"nonce":"xorBe","tags":"{tags}"}}}},"key":[{ROLE}]}}"#
        ),
    )
}

/// A client whose whole data.saf is in GCM chunks saves, twice, and opens again; a chunk changed on the disk refuses
/// the entries stored in it, and only those.
#[test]
fn a_chunked_data_saf_saves_and_a_tampered_chunk_refuses_only_its_entries() {
    for tags in ["afterChunk", "afterNonce"] {
        let keys = [gcm_chunks(tags)];
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(
            &sah,
            &[add(b"a.txt", b"hello"), add(b"b.dat", &big())],
            &keys,
        );
        save(&sah, &[add(b"c.txt", b"third")], &keys);
        let saf = dir.path().join("data.saf");
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        assert_eq!(entry(&pack, b"a.txt"), b"hello");
        assert_eq!(entry(&pack, b"b.dat"), big());
        assert_eq!(entry(&pack, b"c.txt"), b"third");
        drop(pack);
        // c.txt starts a chunk of its own (the first save's last was filled with zeros): change a byte in it.
        let mut raw = std::fs::read(&saf).unwrap();
        let at = raw.len() - 4096;
        raw[at] ^= 1;
        std::fs::write(&saf, &raw).unwrap();
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        assert_eq!(entry(&pack, b"a.txt"), b"hello", "{tags}");
        assert_eq!(entry(&pack, b"b.dat"), big(), "{tags}");
        let c = pack
            .entries()
            .iter()
            .position(|e| e.name == b"c.txt")
            .unwrap();
        let why = pack.read_entry(c).unwrap_err().to_string();
        assert!(why.contains("tag"), "{tags}: {why}");
    }
}

/// CBC with PKCS#7 padding over the whole data.saf, its IV in its header: each save writes it anew.
pub(crate) fn padded_whole() -> SahKey {
    key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}},"padded":true}},"key":[{ROLE}]}}"#
        ),
    )
}

/// A client whose whole data.saf is padded saves twice: each save writes data.saf anew beside the old one, reads it
/// back and puts it in place; every file reads, and nothing is left beside it.
#[test]
fn a_padded_data_saf_is_written_anew_by_each_save() {
    let keys = [padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(
        &sah,
        &[add(b"a.txt", b"hello"), add(b"b.dat", &big())],
        &keys,
    );
    let first = std::fs::read(dir.path().join("data.saf")).unwrap();
    save(&sah, &[add(b"c.txt", b"third")], &keys);
    let second = std::fs::read(dir.path().join("data.saf")).unwrap();
    // A new IV: no byte of the old file is kept as it was.
    assert_ne!(first[..16], second[..16]);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), b"hello");
    assert_eq!(entry(&pack, b"b.dat"), big());
    assert_eq!(entry(&pack, b"c.txt"), b"third");
    assert!(!dir.path().join("data.saf.new").exists());
}

/// A save's progress, held around it: each stage in order from 0 to its total, the old bytes copied and read back
/// when data.saf is written anew.
#[test]
fn a_save_reports_its_progress_stage_by_stage() {
    use crate::sah::{SaveStage, progress_scope};
    use std::cell::RefCell;
    use std::rc::Rc;
    let keys = [padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"b.dat", &big())], &keys);
    let old = big().len() as u64;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let got = Rc::clone(&seen);
    let scope = progress_scope(move |p| got.borrow_mut().push(p));
    save(&sah, &[add(b"c.txt", b"third")], &keys);
    drop(scope);
    // Not reported once the scope is let go.
    save(&sah, &[add(b"d.txt", b"fourth")], &keys);
    let seen = seen.borrow();
    let last = |stage| seen.iter().rfind(|p| p.stage == stage).copied().unwrap();
    assert_eq!(last(SaveStage::Hashing).total, old);
    assert_eq!(last(SaveStage::Writing).total, old + 5);
    assert_eq!(last(SaveStage::CheckingCopy).total, old);
    assert_eq!(last(SaveStage::CheckingFiles).total, old);
    for stage in [
        SaveStage::Hashing,
        SaveStage::Writing,
        SaveStage::CheckingCopy,
        SaveStage::CheckingFiles,
    ] {
        assert_eq!(last(stage).done, last(stage).total, "{stage:?}");
    }
    // In order, and counting up within a stage.
    assert!(
        seen.windows(2).all(
            |w| w[0].stage < w[1].stage || (w[0].stage == w[1].stage && w[0].done <= w[1].done)
        )
    );
    assert!(
        seen.iter()
            .filter(|p| p.stage == SaveStage::Writing)
            .count()
            > 2
    );
}

/// A save writing data.saf anew, cancelled while it copies the old bytes (told by its progress), leaves the client as
/// it was and no new data.saf beside it.
#[test]
fn a_cancelled_save_writing_data_saf_anew_leaves_the_client_as_it_was() {
    use crate::sah::{SaveStage, progress_scope};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let keys = [padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"b.dat", &big())], &keys);
    let before = state(dir.path());
    let opened = sha256(&std::fs::read(&sah).unwrap());
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let _progress = progress_scope(move |p| {
        if p.stage == SaveStage::Writing && p.done > 0 && p.done < p.total {
            flag.store(true, Ordering::SeqCst);
        }
    });
    let err = edit::apply_cancellable(
        &sah,
        None,
        &opened,
        "2026-12-11 14.05.41",
        &[add(b"c.txt", b"more")],
        &keys,
        &cancel,
    )
    .unwrap_err()
    .to_string();
    assert!(cancel.load(Ordering::SeqCst), "never cancelled: {err}");
    assert!(err.contains("Nothing was saved"), "{err}");
    assert_eq!(state(dir.path()), before);
}

/// A save that seals a chunk number again under its stepped nonce (a killed save left part of that chunk) keeps the
/// format's nonce and says so; a save after a whole last chunk, or a layout that stores each chunk's nonce, does not.
#[test]
fn a_chunk_sealed_again_under_its_nonce_is_warned_of() {
    use super::encryption::saf::NONCE_REUSE;
    let keys = [gcm_chunks("afterChunk")];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    let first = save(&sah, &[add(b"a.txt", b"hello")], &keys);
    assert!(!first.warnings.iter().any(|w| w == NONCE_REUSE));
    let second = save(&sah, &[add(b"b.txt", b"again")], &keys);
    assert!(!second.warnings.iter().any(|w| w == NONCE_REUSE));
    // A killed save's first bytes of the next chunk.
    let saf = dir.path().join("data.saf");
    let mut raw = std::fs::read(&saf).unwrap();
    raw.extend([0x77u8; 100]);
    std::fs::write(&saf, &raw).unwrap();
    let third = save(&sah, &[add(b"c.txt", b"third")], &keys);
    assert!(
        third.warnings.iter().any(|w| w == NONCE_REUSE),
        "{:?}",
        third.warnings
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"c.txt"), b"third");
    drop(pack);
    // Each chunk's own nonce: nothing is sealed under one used before.
    let stored = [key(
        "saf",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}},"chunk":{{"size":4096,"nonce":"stored"}}}},"key":[{ROLE}]}}"#
        ),
    )];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &stored);
    save(&sah, &[add(b"a.txt", b"hello")], &stored);
    let saf = dir.path().join("data.saf");
    let mut raw = std::fs::read(&saf).unwrap();
    raw.extend([0x77u8; 100]);
    std::fs::write(&saf, &raw).unwrap();
    let again = save(&sah, &[add(b"b.txt", b"x")], &stored);
    assert!(!again.warnings.iter().any(|w| w == NONCE_REUSE));
}

/// sah-mask-fields: an index whose records' numbers alone are masked reads as a plain one, its files past the end of
/// data.saf. The stated recipe puts them back; saves mask the new numbers, and the next open reads them.
#[test]
fn an_index_with_only_its_numbers_masked_opens_through_its_recipe() {
    // A file whose first bytes show the recipe puts it right: without one no save goes through (`masked_tests.rs`).
    const SOUND: &[u8] = b"RIFF\x28\0\0\0WAVEfmt the bytes of a sound, short as it is";
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &[]);
    save(&sah, &[add(b"a.wav", SOUND)], &[]);
    let plain = std::fs::read(&sah).unwrap();
    let at = 51
        + plain[51..]
            .windows(6)
            .position(|w| w == b"a.wav\0")
            .unwrap()
        + 6;
    let keys = [key(
        "sah",
        &format!(
            r#"{{"kind":"partial","ranges":{{"kind":"list","ranges":[{{"from":{{"at":{at}}},"to":{{"at":{}}}}}]}},"layers":[{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}]}}"#,
            at + 12
        ),
    )
    .with_key_writes(true)];
    let mut masked = plain.clone();
    (0..12).for_each(|i| masked[at + i] ^= b'a' + i as u8);
    std::fs::write(&sah, &masked).unwrap();

    let read = |name: &[u8]| {
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
        entry(&pack, name)
    };
    assert_eq!(read(b"a.wav"), SOUND);
    let edits = [Edit::Replace {
        entry: 0,
        bytes: b"its new bytes".to_vec(),
    }];
    save(&sah, &edits, &keys);
    assert_eq!(read(b"a.wav"), b"its new bytes");
    // Without the recipe it is refused, as before.
    let why = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[])
        .err()
        .unwrap()
        .to_string();
    assert!(why.contains("past the end of data.saf"), "{why}");
}
