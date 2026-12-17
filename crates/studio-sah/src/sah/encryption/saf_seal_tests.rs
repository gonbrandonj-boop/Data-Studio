//! A whole data.saf under a padded cipher or one with a trailer: written anew from its start in pieces, its last block
//! padded and its trailer written at the end; read from any byte; opened in memory to the same bytes.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::super::doc::RecipeDoc;
use super::*;
use crate::sah::saf_store::MemSaf;

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

fn unchecked(target: &str, layers: &str) -> RecipeDoc {
    serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap_or_else(|e| panic!("{e}: {layers}"))
}

fn role(seed: u8) -> Vec<u8> {
    (0..32u8).map(|i| b'a' + (i + seed) % 26).collect()
}

fn key_of(layers: &str, seed: u8) -> SahKey {
    let d = unchecked("saf", layers);
    d.check().unwrap_or_else(|e| panic!("{e}: {layers}"));
    SahKey::with_recipe(d, vec![("key".into(), role(seed))]).unwrap()
}

fn cipher(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#)
}

fn plain(n: usize) -> Vec<u8> {
    (0..n)
        .map(|i| (i * 7 % 251) as u8 ^ (i >> 8) as u8)
        .collect()
}

/// Padded and trailer ciphers over a whole data.saf.
fn layer_sets() -> Vec<String> {
    vec![
        cipher(
            r#"{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}"#,
        ),
        cipher(
            r#"{"mode":"ecb","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"padding":"ansiX923"}"#,
        ),
        cipher(
            r#"{"mode":"cbc","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"at","pos":{"at":16,"fromEnd":true}},"trailer":16,"padding":"iso7816"}"#,
        ),
        // CTR with its IV in a trailer, unpadded.
        cipher(
            r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"at","pos":{"at":16,"fromEnd":true}},"trailer":16}"#,
        ),
        // A xor outside a padded CBC.
        format!(
            r#"{{"kind":"xor","with":{{"from":"hex","hex":"a5c3"}}}},{}"#,
            cipher(
                r#"{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}"#
            )
        ),
    ]
}

fn in_memory(layers: &str, file: &[u8]) -> Vec<u8> {
    let roles = vec![("key".to_string(), Zeroizing::new(role(0)))];
    unchecked("sah", layers)
        .decrypt(file, &Context::new(&roles, "data.saf"))
        .unwrap_or_else(|e| panic!("{e}: {layers}"))
        .plain
        .to_vec()
}

#[test]
fn padded_and_trailer_ciphers_are_written_anew_and_read_from_any_byte() {
    let index = crate::sah::build::empty(false);
    for n in [0usize, 1, 16, 4095, 70_001] {
        let data = plain(n);
        for layers in layer_sets() {
            let keys = [key_of(&layers, 0)];
            let raw = MemSaf::default();
            let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
            assert!(crypt.writes_anew(), "{layers}");
            let mut at = 0;
            for cut in [3usize, 17, 4096, n] {
                let cut = cut.min(n).max(at);
                crypt.write(&raw, at as u64, &data[at..cut]).unwrap();
                at = cut;
            }
            crypt.flush(&raw).unwrap();
            let again = SafCrypt::attach(&index, &keys, &raw).unwrap().unwrap();
            // Padding states the length exactly; an unpadded block mode would round it up.
            assert_eq!(again.len(&raw), n as u64, "{layers} {n}");
            if n > 0 {
                assert_eq!(
                    again.read_stored(&raw, 0, n as u64).unwrap(),
                    data,
                    "{layers}"
                );
                let mid = n / 3;
                let len = (n - mid).min(33);
                assert_eq!(
                    again.read_stored(&raw, mid as u64, len as u64).unwrap(),
                    data[mid..mid + len]
                );
            }
            // The in-memory reader takes no empty data (its padding aside).
            if n > 0 || layers.contains("padd") {
                assert_eq!(in_memory(&layers, &raw.0.read().unwrap()), data, "{layers}");
            }
            // Not in place: a save writes it anew.
            let why = again.write(&raw, n as u64, b"more").unwrap_err();
            assert!(why.contains("anew"), "{why}");
        }
    }
}

/// Another key's padding does not check: the data.saf is refused when it is opened, not read as garbage.
#[test]
fn a_padded_data_saf_under_another_key_is_refused_when_opened() {
    let index = crate::sah::build::empty(false);
    let layers = &layer_sets()[0];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &[key_of(layers, 0)], &raw)
        .unwrap()
        .unwrap();
    crypt.write(&raw, 0, &plain(1000)).unwrap();
    crypt.flush(&raw).unwrap();
    let mut refused = 0;
    for seed in 1..=8 {
        if let Err(why) = SafCrypt::attach(&index, &[key_of(layers, seed)], &raw) {
            assert!(why.contains("padding"), "{why}");
            refused += 1;
        }
    }
    // PKCS#7 passes by chance about once in 256.
    assert!(refused >= 7);
}
