//! Entries of a per-entry recipe read whole and empty ones as empty, whole-file
//! CFB and XTS read their last partial unit, and a save checks the files it kept against the open before it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::OpenOptions;

use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::sah::edit::{self, Edit};
use crate::sah::edit_tests::{AT, add};
use crate::sah::saf_crypt_tests::{ROLE, empty_client, entry, key, save};
use crate::sah::{Saf, Sah, SahKey};

/// Deflate inside AES-CTR per entry, its IV in its header: an entry's plain bytes are longer than it is stored.
fn deflate_entries() -> SahKey {
    key(
        "entry",
        &format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE}]}},{{"kind":"codec","codec":"deflate"}}"#
        ),
    )
}

fn text(n: usize) -> Vec<u8> {
    b"a line of an entry that compresses well; "
        .iter()
        .copied()
        .cycle()
        .take(n)
        .collect()
}

/// Each read path gives an entry's plain bytes whole (not cut to its stored size); a save of another entry keeps
/// it, and the save's own check passes.
#[test]
fn a_per_entry_codec_entry_reads_whole_and_saves() {
    let keys = vec![deflate_entries()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    let long = text(5000);
    save(
        &sah,
        &[add(b"a.txt", &long), add(b"b.txt", b"short")],
        &keys,
    );
    let index = Sah::parse_with_keys(&std::fs::read(&sah).unwrap(), &keys).unwrap();
    let files = index.files();
    let (_, a) = &files[0];
    assert!(u64::from(a.size) < 1000, "stored compressed: {}", a.size);
    let mut saf = Saf::open(&dir.path().join("data.saf")).unwrap();
    saf.attach(&index, &keys).unwrap();
    assert_eq!(saf.read(a.offset, a.size).unwrap(), long, "Saf::read");
    let mut piecewise = Vec::new();
    crate::sah::build::pieces_of_saf(&saf, a.offset, a.size, &mut |p| {
        piecewise.extend_from_slice(p);
        Ok(())
    })
    .unwrap();
    assert_eq!(piecewise, long, "pieces_of_saf");
    // A prefix asked for is a prefix.
    assert_eq!(saf.read(a.offset, 4).unwrap(), &long[..4]);
    drop(saf);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), long, "the store");
    drop(pack);
    save(
        &sah,
        &[Edit::Replace {
            entry: 1,
            bytes: text(3000),
        }],
        &keys,
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), long);
    assert_eq!(entry(&pack, b"b.txt"), text(3000));
}

/// An entry the index gives 0 bytes reads as empty, and an empty file is stored as nothing.
#[test]
fn an_empty_entry_of_a_per_entry_recipe_is_stored_as_nothing_and_reads_empty() {
    let keys = vec![deflate_entries()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(
        &sah,
        &[add(b"empty", b""), add(b"next", b"after it")],
        &keys,
    );
    let index = Sah::parse_with_keys(&std::fs::read(&sah).unwrap(), &keys).unwrap();
    assert_eq!(index.files()[0].1.size, 0);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"empty"), b"");
    assert_eq!(entry(&pack, b"next"), b"after it");
}

/// A hole: a save whose new index gives a kept file a wrong size is refused by its check against the open
/// before it, and the client stays as it was.
#[test]
fn a_kept_file_sized_wrongly_refuses_the_save_and_leaves_the_client() {
    let keys = vec![deflate_entries()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"a.txt", &text(5000))], &keys);
    let saf = dir.path().join("data.saf");
    let (index_before, saf_before) = (std::fs::read(&sah).unwrap(), std::fs::read(&saf).unwrap());
    super::SKEW_KEPT_SIZE.with(|s| s.set(true));
    let refused = edit::apply_with_keys(
        &sah,
        None,
        &sha256(&index_before),
        &format!("{AT}9"),
        &[add(b"b.txt", b"new")],
        &keys,
    );
    super::SKEW_KEPT_SIZE.with(|s| s.set(false));
    let why = refused.unwrap_err().to_string();
    // Read at its wrong size it differs, or no longer opens: either refuses.
    assert!(
        why.contains("does not read back as it was before the save")
            || why.contains("does not read back after the save"),
        "{why}"
    );
    assert!(why.contains("Nothing was saved"), "{why}");
    assert_eq!(std::fs::read(&sah).unwrap(), index_before);
    assert_eq!(std::fs::read(&saf).unwrap(), saf_before);
}

/// A whole-file recipe of one cipher `recipe` (its key the role's).
fn whole(recipe: &str) -> SahKey {
    key(
        "saf",
        &format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#),
    )
}

/// Saves one file of `n` bytes through `keys`, cuts data.saf back to `head + n` bytes (as a writer that does not fill
/// the last unit leaves it), and reads the file back.
fn last_unit_kept(keys: &[SahKey], head: u64, n: usize) {
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), keys);
    let plain: Vec<u8> = (0..n).map(|i| (i * 31 % 251) as u8).collect();
    save(&sah, &[add(b"f.bin", &plain)], keys);
    let saf = dir.path().join("data.saf");
    let file = OpenOptions::new().write(true).open(&saf).unwrap();
    file.set_len(head + n as u64).unwrap();
    drop(file);
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), keys).unwrap();
    assert_eq!(entry(&pack, b"f.bin"), plain);
}

/// Full-block CFB over a whole data.saf reads its last partial block.
#[test]
fn whole_file_cfb_reads_a_last_partial_block() {
    let keys = vec![whole(
        r#"{"mode":"cfb","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#,
    )];
    last_unit_kept(&keys, 16, 10662);
}

/// XTS over a whole data.saf reads its last data unit when it is shorter than a sector.
#[test]
fn whole_file_xts_reads_a_last_short_sector() {
    let keys = vec![whole(
        r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"xts":{"sector":4096}}"#,
    )];
    last_unit_kept(&keys, 0, 7696);
}

/// A split data.saf whose recipe writes it anew (a padded cipher) is written anew in as many parts, each but the
/// last as long as before, read back, and put in place of the old parts; nothing is left beside them.
#[test]
fn a_split_data_saf_is_written_anew_part_by_part() {
    let keys = vec![crate::sah::saf_crypt_tests::padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"a.txt", &text(150))], &keys);
    let whole = std::fs::read(dir.path().join("data.saf")).unwrap();
    std::fs::remove_file(dir.path().join("data.saf")).unwrap();
    let parts: Vec<_> = (1..=3)
        .map(|n| dir.path().join(format!("data.saf.{n:03}")))
        .collect();
    std::fs::write(&parts[0], &whole[..48]).unwrap();
    std::fs::write(&parts[1], &whole[48..96]).unwrap();
    std::fs::write(&parts[2], &whole[96..]).unwrap();
    save(&sah, &[add(b"b.txt", &text(400))], &keys);
    assert!(!dir.path().join("data.saf").exists());
    assert_eq!(std::fs::metadata(&parts[0]).unwrap().len(), 48);
    assert_eq!(std::fs::metadata(&parts[1]).unwrap().len(), 48);
    assert!(std::fs::metadata(&parts[2]).unwrap().len() > 400);
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".new"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), text(150));
    assert_eq!(entry(&pack, b"b.txt"), text(400));
}

static RENAMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static FAIL_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// One stopped-save test at a time: they share the counters above.
static STOPPING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Renames as the disk does, but fails (as a crash would stop it) at the `FAIL_AT`th.
fn stopping_rename(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    use std::sync::atomic::Ordering;
    if RENAMES.fetch_add(1, Ordering::SeqCst) + 1 == FAIL_AT.load(Ordering::SeqCst) {
        return Err(std::io::Error::other("stopped here"));
    }
    std::fs::rename(from, to)
}

/// A save that writes data.saf anew (a padded cipher over it), stopped at each rename in turn: data.saf (or each of
/// its `parts`) and data.sah are put in place under the save journal, and the next open finishes it. The client opens
/// wholly old or wholly new, every entry as that version holds it, and nothing of the swap is left.
fn stopped_anew_saves_open_old_or_new(parts: usize) {
    use std::sync::atomic::Ordering;
    let _one = STOPPING.lock().unwrap_or_else(|e| e.into_inner());
    let keys = vec![crate::sah::saf_crypt_tests::padded_whole()];
    // Each file moved aside, then its new copy into place: data.saf's parts and data.sah.
    let renames = 2 * (parts.max(1) + 1);
    for fail_at in 1..=renames {
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(&sah, &[add(b"a.txt", &text(150))], &keys);
        let whole = std::fs::read(dir.path().join("data.saf")).unwrap();
        if let Some(cut) = whole.len().checked_div(parts) {
            std::fs::remove_file(dir.path().join("data.saf")).unwrap();
            for n in 0..parts {
                let end = if n + 1 == parts {
                    whole.len()
                } else {
                    (n + 1) * cut
                };
                let name = format!("data.saf.{:03}", n + 1);
                std::fs::write(dir.path().join(name), &whole[n * cut..end]).unwrap();
            }
        }
        RENAMES.store(0, Ordering::SeqCst);
        FAIL_AT.store(fail_at, Ordering::SeqCst);
        let io = edit::Io {
            read_at: crate::fileio::read_exact_at,
            rename: stopping_rename,
        };
        let opened = sha256(&std::fs::read(&sah).unwrap());
        let at = format!("{AT}9{fail_at}");
        let done = edit::save_keyed(
            &sah,
            None,
            &opened,
            &at,
            &[add(b"b.txt", b"new")],
            io,
            &keys,
        );
        assert!(done.is_err(), "stopped at rename {fail_at}");
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys)
            .unwrap_or_else(|e| panic!("rename {fail_at}: {e}"));
        let new = pack.entries().iter().any(|e| e.name == b"b.txt");
        assert_eq!(entry(&pack, b"a.txt"), text(150), "rename {fail_at}");
        if new {
            assert_eq!(entry(&pack, b"b.txt"), b"new", "rename {fail_at}");
        }
        // Once the journal is written the swap goes forward: wholly new.
        assert!(new, "rename {fail_at}: the journal finishes the save");
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".reseal") || n.ends_with(".old") || n.ends_with(".new"))
            .collect();
        assert!(left.is_empty(), "rename {fail_at}: {left:?}");
    }
}

/// A split data.saf's parts and data.sah, swapped together.
#[test]
fn a_split_swap_stopped_after_any_rename_opens_old_or_new() {
    stopped_anew_saves_open_old_or_new(3);
}

/// A whole data.saf re-encrypted by a save, and data.sah, swapped together (never a new data.saf with the old index).
#[test]
fn a_whole_file_anew_save_stopped_after_any_rename_opens_old_or_new() {
    stopped_anew_saves_open_old_or_new(0);
}

/// zlib per entry, nothing around it: the stored bytes are the stream.
fn zlib_entries() -> SahKey {
    key("entry", r#"{"kind":"codec","codec":"zlib"}"#)
}

fn zlib(b: &[u8]) -> Vec<u8> {
    studio_crypt::codec::encode(&studio_crypt::codec::Codec::Zlib { level: None }, b).unwrap()
}

/// A client stored plain whose entries are zlib streams: `a.txt` with bytes after its end, `b.txt` whole, `c.txt` cut
/// short; read through [`zlib_entries`].
fn labelled_client(dir: &std::path::Path) -> std::path::PathBuf {
    let (sah, _) = empty_client(dir, &[]);
    let junk = [zlib(&text(900)), b"junk".to_vec()].concat();
    let whole = zlib(b"another entry");
    let cut = zlib(&text(2000));
    let cut = cut[..cut.len() - 3].to_vec();
    save(
        &sah,
        &[
            add(b"a.txt", &junk),
            add(b"b.txt", &whole),
            add(b"c.txt", &cut),
        ],
        &[],
    );
    sah
}

fn files_of(dir: &std::path::Path) -> (Vec<u8>, Vec<u8>) {
    (
        std::fs::read(dir.join("data.sah")).unwrap(),
        std::fs::read(dir.join("data.saf")).unwrap(),
    )
}

/// Bytes after a codec stream's end, or a stream cut short, label their entry "plain size not confirmed": the archive
/// opens, the first reads as its stream decodes, the second as far as its stream goes, and the whole one has no
/// label.
#[test]
fn an_entry_whose_size_is_not_confirmed_opens_with_its_label() {
    let dir = tempfile::tempdir().unwrap();
    let sah = labelled_client(dir.path());
    let keys = vec![zlib_entries()];
    let index = Sah::parse_with_keys(&std::fs::read(&sah).unwrap(), &keys).unwrap();
    let files = index.files();
    let mut saf = Saf::open(&dir.path().join("data.saf")).unwrap();
    saf.attach(&index, &keys).unwrap();
    let (a, b, c) = (files[0].1, files[1].1, files[2].1);
    assert_eq!(saf.read(a.offset, a.size).unwrap(), text(900));
    let label = saf.unconfirmed(a.offset, a.size).unwrap().unwrap();
    assert!(
        label.contains(crate::sah::encryption::PLAIN_SIZE_UNCONFIRMED),
        "{label}"
    );
    assert_eq!(saf.read(b.offset, b.size).unwrap(), b"another entry");
    assert_eq!(saf.unconfirmed(b.offset, b.size).unwrap(), None);
    // Cut short: read as far as its stream goes, a prefix of its plain bytes, and labelled so.
    let part = saf.read(c.offset, c.size).unwrap();
    // Cut inside its checksum, the stream gives every plain byte before the check fails.
    assert!(!part.is_empty() && part.len() <= 2000, "{}", part.len());
    assert_eq!(part, text(2000)[..part.len()]);
    let label = saf.unconfirmed(c.offset, c.size).unwrap().unwrap();
    assert!(
        label.contains("plain size not confirmed (cut short)"),
        "{label}"
    );
    // A repack would rely on its length: refused.
    assert!(crate::sah::build::pieces_of_saf(&saf, a.offset, a.size, &mut |_| Ok(())).is_err());
}

/// A save that keeps the unconfirmed entries' stored bytes at their place goes ahead; one that would write one again
/// is refused, and the client stays byte for byte as it was.
#[test]
fn a_save_keeps_unconfirmed_entries_in_place_or_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let sah = labelled_client(dir.path());
    let keys = vec![zlib_entries()];
    save(
        &sah,
        &[Edit::Replace {
            entry: 1,
            bytes: text(700),
        }],
        &keys,
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), text(900));
    assert_eq!(entry(&pack, b"b.txt"), text(700));
    drop(pack);
    for edited in [0, 2] {
        let before = files_of(dir.path());
        let opened = sha256(&before.0);
        let at = format!("{AT}9{edited}");
        let edits = [Edit::Replace {
            entry: edited,
            bytes: b"new".to_vec(),
        }];
        let e = edit::apply_with_keys(&sah, None, &opened, &at, &edits, &keys)
            .unwrap_err()
            .to_string();
        assert!(
            e.contains(crate::sah::encryption::PLAIN_SIZE_UNCONFIRMED),
            "{e}"
        );
        assert!(e.contains("nothing was saved"), "{e}");
        assert_eq!(files_of(dir.path()), before, "entry {edited}");
    }
}

/// A whole-file recipe's index size is the plain size: a read past its plain bytes is refused, never short.
#[test]
fn a_whole_file_read_of_the_wrong_length_is_refused() {
    let keys = vec![crate::sah::saf_crypt_tests::padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(&sah, &[add(b"a.txt", &text(100))], &keys);
    let index = Sah::parse_with_keys(&std::fs::read(&sah).unwrap(), &keys).unwrap();
    let (_, a) = index.files()[0];
    let mut saf = Saf::open(&dir.path().join("data.saf")).unwrap();
    saf.attach(&index, &keys).unwrap();
    assert_eq!(saf.read(a.offset, a.size).unwrap(), text(100));
    let past = u32::try_from(saf.len() - a.offset + 1).unwrap();
    assert!(saf.read(a.offset, past).is_err());
}

/// A Rhai example of `script-abi.md` (studio-script), as written there.
fn doc_example(name: &str) -> &'static str {
    let doc = include_str!("../../../studio-script/docs/script-abi.md");
    let at = doc
        .find(&format!("<!-- example: {name} -->"))
        .expect("the example marker");
    let body = &doc[at..];
    let fence = body.find("```rhai").expect("a rhai block");
    let start = fence + body[fence..].find('\n').expect("a line after the fence") + 1;
    let end = body[start..].find("```").expect("the end of the block");
    &body[start..start + end]
}

/// A script that keeps a 4-byte header before its bytes and xors them with it: its `encode` writes back the header
/// it read (the archive is the stored bytes), or a random one for a new file. Its length changes by the header.
fn header_script() -> &'static str {
    doc_example("header-script")
}

fn script_layer(source: &str) -> String {
    format!(
        r#"{{"kind":"script","lang":"rhai","source":{}}}"#,
        serde_json::to_string(source).unwrap()
    )
}

fn script_doc(target: &str, source: &str) -> crate::sah::encryption::doc::RecipeDoc {
    crate::sah::encryption::doc::RecipeDoc::from_json(
        format!(
            r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{}]}}"#,
            script_layer(source)
        )
        .as_bytes(),
    )
    .unwrap()
}

/// At data.sah: the script's `encode` reads the stored bytes it opened (their header written back as it was), and
/// for a new file draws its header from the seeded random source (so it is not zeros, and a fixed seed repeats it).
#[test]
fn a_data_sah_script_writes_back_its_header_or_draws_one() {
    use crate::sah::encryption::doc::{Context, Kept};
    let doc = script_doc("sah", header_script());
    let ctx = Context {
        scripts: true,
        ..Context::new(&[], "data.sah")
    };
    let stored = [9u8, 8, 7, 6, 9 ^ 1, 8 ^ 2, 7 ^ 3];
    let opened = doc.decrypt(&stored, &ctx).unwrap();
    assert_eq!(opened.plain.as_slice(), [1, 2, 3]);
    let back = doc.encrypt(&opened.plain, &ctx, &opened.kept).unwrap();
    assert_eq!(back, stored, "its header written back as read");
    let fresh: Vec<Kept> = doc
        .layers
        .iter()
        .map(crate::sah::encryption::layers::fresh)
        .collect();
    crate::sah::encryption::script_layer::SEED.with(|s| s.set(Some([3; 32])));
    let new = doc.encrypt(b"abc", &ctx, &fresh).unwrap();
    let again = doc.encrypt(b"abc", &ctx, &fresh).unwrap();
    crate::sah::encryption::script_layer::SEED.with(|s| s.set(None));
    assert_eq!(new.len(), 7);
    assert_ne!(&new[..4], [0; 4], "a drawn header");
    assert_eq!(new, again, "a fixed seed draws the same");
    assert_eq!(doc.decrypt(&new, &ctx).unwrap().plain.as_slice(), b"abc");
}

/// At an entry: the script reads the entry's numbers and its extra fields (its time, its path without the root).
#[test]
fn an_entry_script_reads_its_entry_metadata() {
    use crate::sah::encryption::doc::{Context, EntryInfo};
    let source = doc_example("entry-metadata");
    let doc = script_doc("entry", source);
    let path = b"data\\a\\b.txt";
    let ctx = Context {
        scripts: true,
        ..Context::new(&[], "b.txt")
    }
    .with_entry(EntryInfo {
        name: b"b.txt",
        path,
        offset: 64,
        size: 2,
        index: 3,
        time: Some(7),
        root: 5,
    });
    let out = doc.decrypt(b"xy", &ctx).unwrap().plain;
    assert_eq!(out.as_slice(), b"a\\b.txt\x07\x03\x02xy");
}

/// Over a whole data.saf: a script that changes its length (a header before the bytes) reads every entry, a save
/// writes data.saf anew through it with a newly drawn header, and the client opens again to every file.
#[test]
fn a_whole_data_saf_script_reads_and_saves_through_its_length_change() {
    let keys = vec![key("saf", &script_layer(header_script())).with_scripts(true)];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(
        &sah,
        &[add(b"a.txt", &text(3000)), add(b"b.txt", b"short")],
        &keys,
    );
    let raw = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_eq!(raw.len(), 3000 + 5 + 4, "the plain bytes and the header");
    assert!(
        !raw.windows(5).any(|w| w == b"short"),
        "stored through the script"
    );
    save(
        &sah,
        &[Edit::Replace {
            entry: 0,
            bytes: text(100),
        }],
        &keys,
    );
    let again = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_ne!(&raw[..4], &again[..4], "each save draws its header");
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), text(100));
    assert_eq!(entry(&pack, b"b.txt"), b"short");
}

/// A script over a whole data.saf that writes without end stops at its limit, on open and on save, and says the limit;
/// the save leaves the client as it was.
#[test]
fn a_whole_data_saf_script_that_writes_without_end_is_stopped() {
    let endless = "let b = bytes(1000000); loop { output(b); }";
    let dir = tempfile::tempdir().unwrap();
    for (decode, encode) in [(endless, ""), ("", endless)] {
        let source = format!("fn decode(level) {{ {decode} }}\nfn encode(level) {{ {encode} }}");
        let keys = vec![key("saf", &script_layer(&source)).with_scripts(true)];
        let (sah, opened) = empty_client(dir.path(), &[]);
        if encode.is_empty() {
            std::fs::write(dir.path().join("data.saf"), b"stored").unwrap();
        }
        let before = files_of(dir.path());
        let edits = [add(b"a.txt", b"hello")];
        let why = edit::apply_with_keys(&sah, None, &opened, AT, &edits, &keys)
            .unwrap_err()
            .to_string();
        assert!(
            why.contains("output is too large: at most 32 MiB here"),
            "{why}"
        );
        assert_eq!(files_of(dir.path()), before);
    }
}

/// An entry's script reads the client's data.sah as stored (the companion) and the entry's time from the index, on
/// open and on save alike: it stores its bytes after the low bytes of data.sah's length and its time, and a save and reopen of the
/// client read every file back.
#[test]
fn an_entry_script_reads_the_stored_data_sah_and_its_time() {
    let source = "fn decode(level) { if companion_len() < 1 { fail(\"no data.sah\"); } output(archive_bytes(2, archive_len() - 2)); }\nfn encode(level) { if companion_len() < 1 { fail(\"no data.sah\"); } let p = bytes(0); append(p, companion_len() % 256); append(p, entry_field(\"time\") % 256); output(p + input_bytes(0, input_len())); }";
    let keys = vec![key("entry", &script_layer(source)).with_scripts(true)];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    // Sealed while the save runs: the data.sah it reads is the one stored when the save began.
    let index = std::fs::read(&sah).unwrap();
    save(
        &sah,
        &[add(b"a.txt", b"alpha"), add(b"b.txt", b"beta")],
        &keys,
    );
    let raw = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_eq!(
        raw.len(),
        2 + 5 + 2 + 4,
        "each entry after the length and time"
    );
    assert_eq!(
        raw[0],
        (index.len() % 256) as u8,
        "the stored data.sah's length"
    );
    assert_eq!(raw[1], 0, "an added file's time is 0");
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), b"alpha");
    assert_eq!(entry(&pack, b"b.txt"), b"beta");
}

/// A re-laid data.saf (its files out of index order, at multiples of 512, with gaps between): it opens, a save keeps
/// every file it did not edit where it was, and the edited one, grown, is appended at the next multiple of 512.
#[test]
fn a_re_laid_data_saf_keeps_its_layout_through_a_save() {
    use crate::sah::edit_tests::{file, folder};
    let dir = tempfile::tempdir().unwrap();
    let mut saf = vec![0xEEu8; 3 * 512 + 7];
    let bodies: [(&[u8], u64); 3] = [(b"alpha", 1024), (b"beta", 0), (b"gamma!", 1536)];
    for (body, at) in bodies {
        saf[at as usize..at as usize + body.len()].copy_from_slice(body);
    }
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![
                file(b"a.txt", 1024, 5),
                file(b"b.txt", 0, 4),
                file(b"c.txt", 1536, 6),
            ],
            vec![folder(b"d", vec![file(b"e.txt", 512, 3)], vec![])],
        ),
        tail: Vec::new(),
        keyed: None,
        protection: None,
    };
    saf[512..515].copy_from_slice(b"eee");
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.path().join("data.saf"), &saf).unwrap();
    let sah = dir.path().join("data.sah");
    std::fs::write(&sah, &bytes).unwrap();
    let longer = text(700);
    save(
        &sah,
        &[Edit::Replace {
            entry: 0,
            bytes: longer.clone(),
        }],
        &[],
    );
    let now = Sah::parse(&std::fs::read(&sah).unwrap()).unwrap();
    let at: Vec<(Vec<u8>, u64)> = now
        .files()
        .into_iter()
        .map(|(n, f)| (n, f.offset))
        .collect();
    let end = (3 * 512 + 7u64).div_ceil(512) * 512;
    assert_eq!(
        at,
        [
            (b"a.txt".to_vec(), end),
            (b"b.txt".to_vec(), 0),
            (b"c.txt".to_vec(), 1536),
            (b"d\\e.txt".to_vec(), 512),
        ]
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[]).unwrap();
    assert_eq!(entry(&pack, b"a.txt"), longer);
    assert_eq!(entry(&pack, b"b.txt"), b"beta");
    assert_eq!(entry(&pack, b"c.txt"), b"gamma!");
    assert_eq!(entry(&pack, b"d\\e.txt"), b"eee");
    let raw = std::fs::read(dir.path().join("data.saf")).unwrap();
    assert_eq!(
        &raw[..saf.len()],
        saf.as_slice(),
        "every old byte where it was"
    );
}
