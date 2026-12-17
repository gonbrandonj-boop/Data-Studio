//! A data.saf read and written through its recipes: every layer that runs from any byte gives, piece by piece, what
//! the same layers give over the whole file in memory; the rest run over all of it in memory (`saf_layers_tests.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::*;
use crate::sah::saf_store::MemSaf;

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

fn doc(target: &str, layers: &str) -> RecipeDoc {
    let d = unchecked(target, layers);
    d.check().unwrap_or_else(|e| panic!("{e}: {layers}"));
    d
}

fn unchecked(target: &str, layers: &str) -> RecipeDoc {
    serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap_or_else(|e| panic!("{e}: {layers}"))
}

use super::super::doc::RecipeDoc;

/// A key file of 32 letters (as text, it reads as they are).
fn role() -> Vec<u8> {
    (0..32u8).map(|i| b'a' + i % 26).collect()
}

fn key_of(target: &str, layers: &str) -> SahKey {
    SahKey::with_recipe(doc(target, layers), vec![("key".into(), role())]).unwrap()
}

fn plain(n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (i * 131 % 251) as u8 ^ (i >> 9) as u8)
        .collect()
}

/// The whole file opened in memory by the same layers as a data.sah recipe.
fn in_memory(layers: &str, file: &[u8]) -> Vec<u8> {
    let roles = vec![("key".to_string(), Zeroizing::new(role()))];
    doc("sah", layers)
        .decrypt(file, &Context::new(&roles, "data.saf"))
        .unwrap_or_else(|e| panic!("{e}: {layers}"))
        .plain
        .to_vec()
}

fn cipher(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#)
}

/// Layers that run from any byte of a whole data.saf.
fn seekable() -> Vec<String> {
    let at0 = r#""iv":{"kind":"at","pos":{"at":0}}"#;
    vec![
        cipher(&format!(
            r#"{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
        )),
        cipher(&format!(
            r#"{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":24,{at0},"nonceLen":8,"counter":{{"offset":8,"width":8,"bigEndian":true}}}}"#
        )),
        cipher(&format!(
            r#"{{"mode":"stream","stream":{{"kind":"chaCha","rounds":"r20","counter":0}},"kdf":{{"kind":"raw"}},"header":12,{at0}}}"#
        )),
        cipher(r#"{"mode":"ecb","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#),
        // XTS by sectors of 512 bytes, numbered from 5.
        cipher(
            r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"xts":{"sector":512,"first":5}}"#,
        ),
        cipher(&format!(
            r#"{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
        )),
        cipher(&format!(
            r#"{{"mode":"cfb","kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
        )),
        cipher(&format!(
            r#"{{"mode":"cfb","segment":1,"kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
        )),
        // A salt in the header and a slow key derivation, made once.
        format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":32,"iv":{{"kind":"at","pos":{{"at":16}}}}}},"key":[{ROLE},{{"step":"pbkdf2","prf":"sha256","salt":{{"from":"file","pos":{{"at":0}},"len":16}},"rounds":10,"len":32}}]}}"#
        ),
        r#"{"kind":"xor","with":{"from":"hex","hex":"0102030405"}}"#.into(),
        format!(r#"{{"kind":"bytewise","scheme":{{"kind":"add"}},"key":[{ROLE}]}}"#),
        format!(
            r#"{{"kind":"bytewise","scheme":{{"kind":"positionXor"}},"key":[{ROLE},{{"step":"take","from":0,"to":7}}]}}"#
        ),
        r#"{"kind":"bytewise","scheme":{"kind":"rotateLeft","bits":3}}"#.into(),
        // Every 4096 bytes, the first 512 run on their own; then all of them joined.
        format!(
            r#"{{"kind":"partial","ranges":{{"kind":"every","block":4096,"len":512,"start":100}},"layers":[{}]}}"#,
            cipher(r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#)
        ),
        format!(
            r#"{{"kind":"partial","joined":true,"ranges":{{"kind":"every","block":1000,"len":100}},"layers":[{}]}}"#,
            cipher(r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#)
        ),
        r#"{"kind":"partial","ranges":{"kind":"first","len":300},"layers":[{"kind":"xor","with":{"from":"text","text":"abc"}}]}"#
            .to_string(),
        // Two layers: a cipher inside a cipher, each with its own header.
        format!(
            "{},{}",
            cipher(&format!(
                r#"{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
            )),
            cipher(&format!(
                r#"{{"mode":"cbc","kdf":{{"kind":"raw"}},"header":16,{at0}}}"#
            )),
        ),
    ]
}

/// Written in pieces of odd sizes, each at the end, a whole data.saf reads back as written from any byte, and opens in
/// memory, through the same layers, to the same bytes.
#[test]
fn every_seekable_layer_reads_and_appends_in_pieces() {
    let data = plain(70_001);
    let index = crate::sah::build::empty(false);
    for layers in seekable() {
        // Its bytewise layers combine the key with the data: their owner allows it.
        let keys = [key_of("saf", &layers).with_key_writes(true)];
        let raw = MemSaf::default();
        let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
        assert!(!crypt.per_entry());
        let mut at = 0;
        for n in [1usize, 15, 17, 4096, 33_000, 70_001] {
            let end = n.min(data.len());
            if at < end {
                crypt.write(&raw, at as u64, &data[at..end]).unwrap();
                at = end;
            }
        }
        let len = crypt.len(&raw) as usize;
        // Whole units: up to a block, or an XTS sector, of zeros past the last byte written.
        assert!(len >= data.len() && len < data.len() + 512, "{layers}");
        // Reopened from its bytes alone.
        let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
        for (pos, n) in [(0, 1), (5, 40), (4090, 20), (31, 70_001 - 31), (69_990, 11)] {
            let got = again.read_stored(&raw, pos, n).unwrap();
            assert_eq!(
                got,
                data[pos as usize..(pos + n) as usize],
                "{layers} at {pos}"
            );
        }
        let file = raw.0.read().unwrap().clone();
        let whole = in_memory(&layers, &file);
        assert_eq!(whole[..data.len()], data[..], "{layers}");
        assert!(whole[data.len()..].iter().all(|&b| b == 0), "{layers}");
    }
}

/// A write within a chained mode's bytes encrypts every block after it again; everything still reads, from memory too.
#[test]
fn a_write_inside_a_chained_mode_encrypts_the_rest_again() {
    let index = crate::sah::build::empty(false);
    for mode in ["cbc", "cfb"] {
        let layers = cipher(&format!(
            r#"{{"mode":"{mode}","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}}}}"#
        ));
        let keys = [key_of("saf", &layers)];
        let raw = MemSaf::default();
        let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
        let mut data = plain(3 * PIECE + 100);
        crypt.write(&raw, 0, &data).unwrap();
        let new = vec![0xA5u8; 50];
        crypt.write(&raw, 1_000_003, &new).unwrap();
        data[1_000_003..1_000_053].copy_from_slice(&new);
        let got = crypt.read_stored(&raw, 0, data.len() as u64).unwrap();
        assert!(got == data, "{mode}");
        let whole = in_memory(&layers, &raw.0.read().unwrap());
        assert!(whole[..data.len()] == data[..], "{mode}");
    }
}

/// Layers that run only from the start, or need the whole file, run over a whole data.saf in memory: a client saves
/// through them and opens again. One that keys itself from the bytes it changes reads, and no save goes through it.
#[test]
fn layers_that_need_the_whole_file_run_over_it_in_memory() {
    let layers = [
        // XTS with no sector size (the whole data one unit), or a sector that does not divide a piece.
        cipher(r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#),
        cipher(
            r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"xts":{"sector":48}}"#,
        ),
    ];
    for l in &layers {
        super::layers_tests::saves_and_reopens(l);
    }
    let by_itself = r#"{"kind":"xor","with":{"from":"file","pos":{"at":0},"len":4}}"#;
    let raw = MemSaf::default();
    raw.write_at(0, b"keyed by its own first bytes").unwrap();
    let keys = [key_of("saf", by_itself)];
    let crypt = SafCrypt::attach(&crate::sah::build::empty(false), &keys, &raw)
        .unwrap()
        .unwrap();
    assert_eq!(
        crypt.read_stored(&raw, 0, 28).unwrap(),
        in_memory(by_itself, b"keyed by its own first bytes")
    );
    assert!(crypt.read_only_reason().is_some());
}

/// A whole data.saf's recipe opens nothing in memory, and is never tried on an index; an entry's bytes are read only
/// by a recipe for entries.
#[test]
fn a_recipe_opens_only_its_own_target() {
    let d = doc("saf", &seekable()[0]);
    let roles = vec![("key".to_string(), Zeroizing::new(role()))];
    assert!(
        d.decrypt(&[0; 64], &Context::new(&roles, "data.sah"))
            .is_err()
    );
    let by_path = format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"fromKey"}}}},"key":[{ROLE}],"iv":[{{"step":"bytes","bytes":{{"from":"entryPath"}}}},{{"step":"hash","hash":"md5"}}]}}"#
    );
    assert!(unchecked("sah", &by_path).check().is_err());
    doc("entry", &by_path).check().unwrap();
}

/// A layer that combines its key with the data reads, and writes only when its owner allows key writes.
#[test]
fn a_key_exposing_layer_writes_only_with_key_writes() {
    let index = crate::sah::build::empty(false);
    let layers = format!(r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}"#);
    let raw = MemSaf::default();
    let on = [key_of("saf", &layers).with_key_writes(true)];
    let crypt = SafCrypt::create(&index, &on, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, b"hello").unwrap();
    let off = SafCrypt::attach(&index, &[key_of("saf", &layers)], &raw)
        .unwrap()
        .unwrap();
    assert_eq!(off.read_stored(&raw, 0, 5).unwrap(), b"hello");
    assert_eq!(
        off.read_only_reason().as_deref(),
        Some(super::super::doc::KEY_WRITES)
    );
    assert!(off.write(&raw, 5, b"!").is_err());
}

/// A cancelled read or write stops at its next piece.
#[test]
fn a_cancelled_read_stops() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let index = crate::sah::build::empty(false);
    let keys = [key_of("saf", &seekable()[0])];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, &plain(1000)).unwrap();
    let flag = Arc::new(AtomicBool::new(true));
    let _scope = super::super::budget::cancel_scope(&flag);
    let why = crypt.read_stored(&raw, 0, 10).unwrap_err();
    assert!(why.contains(super::super::budget::CANCELLED), "{why}");
    assert!(crypt.write(&raw, 1000, b"x").is_err());
    flag.store(false, Ordering::Relaxed);
    assert_eq!(crypt.read_stored(&raw, 0, 10).unwrap(), plain(10));
}

/// A per-entry recipe keyed by each entry's path and number: each entry opens only as itself.
#[test]
fn an_entry_recipe_opens_each_entry_as_itself() {
    let layers = format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"trailer":16}},"key":[{ROLE},{{"step":"append","bytes":{{"from":"entryPath"}}}},{{"step":"append","bytes":{{"from":"entryIndex","form":"u32be"}}}},{{"step":"hash","hash":"sha256"}}]}},{{"kind":"partial","ranges":{{"kind":"first","len":8}},"layers":[{{"kind":"xor","with":{{"from":"entryOffset","form":"text"}}}}]}}"#
    );
    let keys = [key_of("entry", &layers)];
    let index = crate::sah::build::of_files(&[(b"a\\one.dat".to_vec(), 40)], false).unwrap();
    let raw = MemSaf::default();
    let crypt = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    assert!(crypt.per_entry());
    let at = EntryAt {
        path: b"a\\one.dat",
        offset: 7,
        size: 68,
        index: 3,
        time: None,
    };
    let body = plain(40);
    let sealed = crypt.seal_entry(&body, at).unwrap().bytes;
    assert_eq!(sealed.len(), 68);
    assert_eq!(crypt.open_entry(&sealed, at).unwrap().0, body);
    for other in [
        EntryAt {
            path: b"a\\two.dat",
            ..at
        },
        EntryAt { index: 4, ..at },
    ] {
        assert!(crypt.open_entry(&sealed, other).is_err(), "{other:?}");
    }
    // The offset keys the xor of its first bytes, after the tag checked.
    let (moved, _) = crypt
        .open_entry(&sealed, EntryAt { offset: 8, ..at })
        .unwrap();
    assert_ne!(moved[..8], body[..8]);
    assert_eq!(moved[8..], body[8..]);
}

/// GCM per entry, keyed by the role through PBKDF2 (nothing of the entry), or with its path appended.
fn gcm_entry(by_path: bool) -> String {
    let path = match by_path {
        true => r#",{"step":"append","bytes":{"from":"entryPath"}}"#,
        false => "",
    };
    format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"trailer":16}},"key":[{ROLE}{path},{{"step":"pbkdf2","prf":"sha256","salt":{{"from":"text","text":"salt"}},"rounds":2000,"len":32}}]}}"#
    )
}

fn runs() -> usize {
    super::super::steps::RUNS.with(std::cell::Cell::get)
}

/// A key that does not depend on the entry is made once for all of a data.saf's entries; one that does, for each.
#[test]
fn an_entry_independent_key_is_derived_once_per_open() {
    for by_path in [false, true] {
        let keys = [key_of("entry", &gcm_entry(by_path))];
        let index = crate::sah::build::of_files(&[(b"a.dat".to_vec(), 60)], false).unwrap();
        let crypt = SafCrypt::attach(&index, &keys, &MemSaf::default())
            .unwrap()
            .unwrap();
        let before = runs();
        for i in 0..5u64 {
            let path = format!("e{i}.dat").into_bytes();
            let at = EntryAt {
                path: &path,
                offset: i * 100,
                size: 60,
                index: i,
                time: None,
            };
            let sealed = crypt.seal_entry(&plain(32), at).unwrap().bytes;
            assert_eq!(crypt.open_entry(&sealed, at).unwrap().0, plain(32));
        }
        let made = runs() - before;
        // By path: at least once for each seal and each open.
        match by_path {
            true => assert!(made >= 10, "{made}"),
            false => assert_eq!(made, 1),
        }
    }
}

/// The entry at an offset is found by one search, however many files a crafted index puts there; the shortest of
/// those at least as long as asked.
#[test]
fn the_entry_at_an_offset_is_found_by_one_search() {
    use crate::sah::edit_tests::{file, folder};
    const N: u32 = 50_000;
    let files = (1..=N)
        .rev()
        .map(|n| file(format!("f{n}").as_bytes(), 0, n))
        .collect();
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", files, vec![]),
        tail: Vec::new(),
        keyed: None,
        protection: None,
    };
    let keys = [key_of("entry", &gcm_entry(false))];
    let crypt = SafCrypt::attach(&index, &keys, &MemSaf::default())
        .unwrap()
        .unwrap();
    let e = crypt.entries.as_ref().unwrap();
    let started = std::time::Instant::now();
    for n in 1..=u64::from(N) {
        assert_eq!(e.at(0, n).map(|f| f.size), Some(n));
    }
    assert_eq!(e.at(0, 0).map(|f| f.size), Some(1));
    assert!(e.at(0, u64::from(N) + 1).is_none());
    assert!(e.at(1, 1).is_none());
    // A scan of each offset's files took minutes here.
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

/// An entry past what a recipe for entries opens, or bytes past the end, are refused in words before any
/// memory is taken for them.
#[test]
fn oversized_entries_and_reads_past_the_end_are_refused_before_allotting() {
    let keys = [key_of("entry", &gcm_entry(false))];
    let index = crate::sah::build::of_files(&[(b"huge.dat".to_vec(), 3 << 30)], false).unwrap();
    let raw = MemSaf::default();
    let crypt = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    let why = crypt.read(&raw, 0, 3 << 30).unwrap_err();
    assert!(why.contains("larger than"), "{why}");
    let why = crypt.read_stored(&raw, 0, u64::MAX / 2).unwrap_err();
    assert!(why.contains("past the end"), "{why}");
    let at = EntryAt {
        path: b"huge.dat",
        offset: 0,
        size: 0,
        index: 0,
        time: None,
    };
    let why = crypt
        .seal_entry(&vec![0u8; MAX_OUTPUT + 1], at)
        .err()
        .unwrap_or_default();
    assert!(why.contains("larger than"), "{why}");
}

/// XTS over a whole data.saf runs by its sectors, numbered from `first`: a sector reads alone, and is the XTS of its
/// number.
#[test]
fn xts_runs_by_its_sectors() {
    let layers = cipher(
        r#"{"mode":"xts","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"xts":{"sector":512,"first":5}}"#,
    );
    let keys = [key_of("saf", &layers)];
    let index = crate::sah::build::empty(false);
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    let body = plain(4096);
    crypt.write(&raw, 0, &body).unwrap();
    // Sector 3 alone (number 8): its bytes are the whole file's XTS of them.
    assert_eq!(
        crypt.read_stored(&raw, 1536 + 7, 100).unwrap(),
        body[1543..1643]
    );
    let whole = doc("sah", &layers);
    let roles = vec![("key".to_string(), Zeroizing::new(role()))];
    let stored = raw.0.read().unwrap().clone();
    let opened = whole
        .decrypt(&stored, &Context::new(&roles, "data.sah"))
        .unwrap();
    assert_eq!(&opened.plain[..], &body[..]);
}
