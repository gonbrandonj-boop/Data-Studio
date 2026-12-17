//! A whole data.saf in AEAD chunks (GCM with its tags after or before each chunk, ChaCha20-Poly1305) or in OFB: read
//! from any byte, appended to, reopened; a changed chunk refused alone; a killed save's partial chunk read past.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::super::doc::{RecipeDoc, Verification};
use super::*;
use crate::sah::saf_store::MemSaf;

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

fn unchecked(target: &str, layers: &str) -> RecipeDoc {
    serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap_or_else(|e| panic!("{e}: {layers}"))
}

fn role() -> Vec<u8> {
    (0..32u8).map(|i| b'a' + i % 26).collect()
}

fn key_of(layers: &str) -> SahKey {
    let d = unchecked("saf", layers);
    d.check().unwrap_or_else(|e| panic!("{e}: {layers}"));
    // Key writes allowed: the keyed bytewise layers combine the key with the data.
    SahKey::with_recipe(d, vec![("key".into(), role())])
        .unwrap()
        .with_key_writes(true)
}

fn plain(n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (i * 131 % 251) as u8 ^ (i >> 9) as u8)
        .collect()
}

fn cipher(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#)
}

/// GCM in chunks of 4096: the file's nonce in its header, each chunk's stepped from it, each tag after its chunk.
fn gcm_after() -> String {
    cipher(
        r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"chunk":{"size":4096,"nonce":"xorBe"}}"#,
    )
}

/// The layers of a whole data.saf that are not one byte for one, or need kept keystream states.
fn layer_sets() -> Vec<String> {
    vec![
        gcm_after(),
        // Each chunk's own nonce, then its tag, then its data.
        cipher(
            r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"chunk":{"size":1000,"nonce":"stored","tags":"afterNonce"}}"#,
        ),
        cipher(
            r#"{"mode":"stream","stream":{"kind":"chaCha20Poly1305"},"kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"chunk":{"size":3000,"nonce":"addBe","first":7}}"#,
        ),
        cipher(
            r#"{"mode":"ofb","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#,
        ),
        // CTR over the whole file, GCM chunks inside it.
        format!(
            "{},{}",
            cipher(
                r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#
            ),
            gcm_after()
        ),
        // Chained bytewise ciphers, each byte from the stored one before it; random-number ones from kept states.
        format!(r#"{{"kind":"bytewise","scheme":{{"kind":"xorChain","seed":7}},"key":[{ROLE}]}}"#),
        format!(
            "{},{}",
            cipher(
                r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#
            ),
            format!(r#"{{"kind":"bytewise","scheme":{{"kind":"addChain","seed":200}},"key":[{ROLE}]}}"#)
        ),
        r#"{"kind":"bytewise","scheme":{"kind":"lcg","mul":214013,"inc":2531011,"seed":9,"shift":2}}"#.into(),
        r#"{"kind":"bytewise","scheme":{"kind":"xorshift32","seed":12345}}"#.into(),
        r#"{"kind":"bytewise","scheme":{"kind":"mt19937","seed":5}}"#.into(),
        // A generator seeded from the key, its bytes added.
        format!(
            r#"{{"kind":"bytewise","scheme":{{"kind":"prng","generator":{{"kind":"mt19937"}},"combine":"add"}},"key":[{ROLE}]}}"#
        ),
    ]
}

/// The whole file opened in memory by the same layers as a data.sah recipe.
fn in_memory(layers: &str, file: &[u8]) -> Vec<u8> {
    let roles = vec![("key".to_string(), Zeroizing::new(role()))];
    unchecked("sah", layers)
        .decrypt(file, &Context::new(&roles, "data.saf"))
        .unwrap_or_else(|e| panic!("{e}: {layers}"))
        .plain
        .to_vec()
}

/// Written in pieces of odd sizes over two saves, each sealed at its end, a whole data.saf reads back from any byte
/// after a new open, and opens in memory to the same bytes.
#[test]
fn chunked_aead_and_ofb_read_and_append_in_pieces() {
    let data = plain(70_001);
    let index = crate::sah::build::empty(false);
    for layers in layer_sets() {
        let keys = [key_of(&layers)];
        let raw = MemSaf::default();
        let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
        let mut at = 0;
        for n in [1usize, 15, 17, 4096, 33_000] {
            crypt.write(&raw, at as u64, &data[at..n]).unwrap();
            at = n;
        }
        crypt.flush(&raw).unwrap();
        // A second save from a new open: after the first's last (zero-filled) chunk.
        let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
        let start = again.len(&raw);
        assert!(start >= at as u64 && start < at as u64 + 4096, "{layers}");
        again.write(&raw, start, &data[at..]).unwrap();
        // Held, not yet sealed: the last bytes do not read before the flush.
        let chunked = layers.contains("chunk");
        let last = start + (data.len() - at) as u64 - 1;
        assert_eq!(
            again.read_stored(&raw, last, 1).is_err(),
            chunked,
            "{layers}"
        );
        again.flush(&raw).unwrap();
        let third = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
        let first = &data[..at];
        let second = &data[at..];
        assert_eq!(third.read_stored(&raw, 0, at as u64).unwrap(), first);
        for (pos, n) in [(0u64, 1u64), (5, 40), (4090, 20), (999, 1002)] {
            let got = third.read_stored(&raw, start + pos, n).unwrap();
            assert_eq!(
                got,
                second[pos as usize..(pos + n) as usize],
                "{layers} at {pos}"
            );
        }
        let whole = in_memory(&layers, &raw.0.read().unwrap());
        assert_eq!(whole[..at], *first, "{layers}");
        assert_eq!(
            whole[start as usize..start as usize + second.len()],
            *second,
            "{layers}"
        );
        assert_eq!(
            third.verification(),
            chunked.then_some(Verification::VerifiedChunks),
            "{layers}"
        );
    }
}

/// Bytes held for a chunk are not read before they are sealed, and a write before the end of what is sealed is
/// refused: a chunk is sealed once (its stepped nonce never used again).
#[test]
fn a_chunk_is_sealed_once_and_read_only_once_sealed() {
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&gcm_after())];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, &plain(5000)).unwrap();
    assert_eq!(crypt.len(&raw), 4096);
    assert!(crypt.read_stored(&raw, 4000, 200).is_err());
    let why = crypt.write(&raw, 100, b"again").unwrap_err();
    assert!(why.contains("sealed once"), "{why}");
    assert!(crypt.write(&raw, 6000, b"gap").unwrap_err().contains("gap"));
    crypt.flush(&raw).unwrap();
    assert_eq!(crypt.len(&raw), 8192);
    assert_eq!(
        crypt.read_stored(&raw, 4000, 1000).unwrap(),
        plain(5000)[4000..]
    );
    // Each full chunk: 4096 plain bytes and a tag, after the file's 12-byte nonce.
    assert_eq!(raw.len(), 12 + 2 * (4096 + 16));
}

/// A chunk changed on the disk fails its tag: the bytes in it are refused, every other chunk still reads.
#[test]
fn a_tampered_chunk_is_refused_and_the_others_read() {
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&gcm_after())];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    let data = plain(3 * 4096);
    crypt.write(&raw, 0, &data).unwrap();
    crypt.flush(&raw).unwrap();
    raw.0.write().unwrap()[12 + 4112 + 50] ^= 1;
    let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    let why = again.read_stored(&raw, 4096 + 10, 10).unwrap_err();
    assert!(why.contains("chunk 1") && why.contains("tag"), "{why}");
    assert!(again.read_stored(&raw, 4090, 10).is_err());
    assert_eq!(again.read_stored(&raw, 0, 4096).unwrap(), data[..4096]);
    assert_eq!(again.read_stored(&raw, 8192, 4096).unwrap(), data[8192..]);
}

/// M1 for chunks: a save killed part way through a chunk leaves a partial one, which fails its tag and is not read;
/// the next save, cut back to the last whole chunk, writes over it.
#[test]
fn a_partial_chunk_a_killed_save_left_is_read_past_and_written_over() {
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&gcm_after())];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, &plain(4096)).unwrap();
    let whole = raw.len();
    // The killed save's chunk: its first 3000 bytes of 4112.
    raw.write_at(whole, &[0x5A; 3000]).unwrap();
    let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    assert_eq!(again.len(&raw), 4096);
    assert_eq!(again.used_len(&raw), whole);
    raw.0.write().unwrap().truncate(whole as usize);
    again.write(&raw, 4096, b"after").unwrap();
    again.flush(&raw).unwrap();
    let third = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    assert_eq!(third.read_stored(&raw, 4096, 5).unwrap(), b"after");
    assert_eq!(third.read_stored(&raw, 0, 4096).unwrap(), plain(4096));
}

/// A file another program wrote, its last chunk short: it all reads, but nothing is appended (its last chunk would
/// be sealed again).
#[test]
fn a_short_last_chunk_reads_and_refuses_a_save() {
    let layers = gcm_after();
    let roles = vec![("key".to_string(), Zeroizing::new(role()))];
    let data = plain(10_000);
    let d = unchecked("sah", &layers);
    let kept: Vec<_> = d.layers.iter().map(super::super::layers::fresh).collect();
    let file = d
        .encrypt(&data, &Context::new(&roles, "data.saf"), &kept)
        .unwrap();
    let raw = MemSaf::default();
    raw.write_at(0, &file).unwrap();
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&layers)];
    let crypt = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    assert_eq!(crypt.len(&raw), 10_000);
    assert_eq!(crypt.read_stored(&raw, 9000, 1000).unwrap(), data[9000..]);
    let why = crypt.write(&raw, 10_000, b"more").unwrap_err();
    assert!(why.contains("shorter"), "{why}");
}

/// OFB's keystream is read from the state kept nearest before: a far read first, then a near one, both as the whole
/// file's.
#[test]
fn ofb_reads_from_its_kept_states() {
    // OFB, then each random-number bytewise cipher.
    for layers in [3, 7, 8, 9, 10].map(|i| layer_sets()[i].clone()) {
        keyed_states_read(&layers);
    }
}

fn keyed_states_read(layers: &str) {
    let index = crate::sah::build::empty(false);
    let keys = [key_of(layers)];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    let data = plain(3 * PIECE + 77);
    crypt.write(&raw, 0, &data).unwrap();
    let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
    for pos in [2 * PIECE + 5, PIECE - 3, 17, 3 * PIECE] {
        assert_eq!(
            again.read_stored(&raw, pos as u64, 77).unwrap(),
            data[pos..pos + 77],
            "{layers}"
        );
    }
    let whole = in_memory(layers, &raw.0.read().unwrap());
    assert!(whole == data, "{layers}");
}

/// A chained bytewise cipher is written to its end only: a write before it would change every byte after.
#[test]
fn a_chained_bytewise_cipher_is_written_only_to_its_end() {
    let layers = layer_sets()[5].clone();
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&layers)];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, &plain(100)).unwrap();
    assert!(
        crypt
            .write(&raw, 10, b"abc")
            .unwrap_err()
            .contains("only to its end")
    );
    // Over the last bytes and past them: the bytes after are written too.
    crypt.write(&raw, 90, &plain(200)[90..]).unwrap();
    assert_eq!(crypt.read_stored(&raw, 0, 200).unwrap(), plain(200));
}

/// Chunks whose place does not follow from their number alone (their tags at the end, a length before each), chunks
/// that are not the innermost layer and chunks without a tag run over a whole data.saf in memory: a client saves through them and opens again, and a changed byte under a tag refuses the open.
#[test]
fn chunk_layouts_that_cannot_be_appended_run_in_memory() {
    let gcm = |chunk: &str| {
        cipher(&format!(
            r#"{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"chunk":{chunk}}}"#
        ))
    };
    let ctr = cipher(r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#);
    let layouts = [
        gcm(r#"{"size":4096,"nonce":"xorBe","tags":"end"}"#),
        gcm(r#"{"size":4096,"nonce":"xorBe","prefix":{"width":4}}"#),
        format!("{},{ctr}", gcm_after()),
        cipher(
            r#"{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"chunk":{"size":4096,"nonce":"xorBe"}}"#,
        ),
    ];
    for (i, layers) in layouts.iter().enumerate() {
        super::layers_tests::saves_and_reopens(layers);
        let keys = [key_of(layers)];
        let index = crate::sah::build::empty(false);
        let raw = MemSaf::default();
        let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
        let data = plain(10_000);
        crypt.write(&raw, 0, &data).unwrap();
        crypt.flush(&raw).unwrap();
        let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
        assert_eq!(again.read_stored(&raw, 0, 10_000).unwrap(), data);
        assert_eq!(again.read_stored(&raw, 4090, 20).unwrap(), data[4090..4110]);
        assert_eq!(in_memory(layers, &raw.0.read().unwrap())[..10_000], data);
        // Every layout but CBC's chunks has a tag over these bytes.
        raw.0.write().unwrap()[200] ^= 1;
        match SafCrypt::attach(&index, &keys, &raw) {
            Err(why) => assert!(i != 3, "{layers}: {why}"),
            Ok(c) => {
                let c = c.unwrap();
                assert!(i == 3 && c.verification().is_none(), "{layers}");
                assert_ne!(c.read_stored(&raw, 0, 10_000).unwrap(), data);
            }
        }
    }
}

/// A nonce rule numbers as many chunks as its field holds: the next is refused, never sealed under a nonce used before.
#[test]
fn chunks_past_what_their_nonce_rule_numbers_are_refused() {
    let layers = cipher(
        r#"{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"chunk":{"size":16,"nonce":"xorBe","rule":{"op":"xor","at":11,"width":1}}}"#,
    );
    let index = crate::sah::build::empty(false);
    let keys = [key_of(&layers)];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    crypt.write(&raw, 0, &plain(256 * 16)).unwrap();
    let why = crypt.write(&raw, 256 * 16, &[1; 16]).unwrap_err();
    assert!(why.contains("256 chunks"), "{why}");
}
