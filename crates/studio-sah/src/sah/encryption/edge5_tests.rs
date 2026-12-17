//! Regressions from the engine's fifth review: the save check built only by a save and bounded, what a cipher must be
//! to shield a key-exposing layer, a size field zeroed in the additional data, salted keys, short key checks, and
//! what a save with key writes allowed says.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::Recipe;
use super::doc::{Context, KEY_WRITES, KEY_WRITES_SAVED, Kept, RecipeDoc, Verification};
use super::leak::ADDS;

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn doc(layers: &str) -> RecipeDoc {
    let j = format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layers}]}}"#);
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

fn cipher_kept(head: usize) -> Kept {
    Kept::Cipher {
        head: vec![0; head],
        tail: vec![],
    }
}

fn adds() -> usize {
    ADDS.with(std::cell::Cell::get)
}

/// The probe's shape: a cipher keyed per 8 KiB range from 4000 file bytes and 30 xors of 3900 more.
fn per_range_keys() -> RecipeDoc {
    let mut steps = vec![
        r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#.to_string(),
        r#"{"step":"append","bytes":{"from":"file","pos":{"at":0},"len":4000}}"#.to_string(),
    ];
    for i in 0..30 {
        steps.push(format!(
            r#"{{"step":"xor","with":{{"from":"file","pos":{{"at":{}}},"len":3900}}}}"#,
            i + 1
        ));
    }
    doc(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"every","block":8192,"len":8192}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ecb","kdf":{{"kind":"sha256","len":32}},"header":0,"iv":{{"kind":"zero"}}}},"key":[{}]}}]}}"#,
        steps.join(",")
    ))
}

#[test]
fn an_open_keeps_no_key_values_however_many_it_makes() {
    let d = per_range_keys();
    let mut x = 0x1234_5678u32;
    let file: Vec<u8> = (0..8192 * 16)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    let roles: Roles = vec![("key".into(), Zeroizing::new(vec![9u8; 32]))];
    let ctx = Context::new(&roles, "data.sah");
    let before = adds();
    d.decrypt(&file, &ctx).unwrap();
    assert_eq!(adds(), before, "an open kept key values");
    // A save keeps them (its own check): the role and the cipher's key; the open that checks it again keeps none.
    let d = doc(&ecb(ROLE_HASHED, r#"{"kind":"raw"}"#));
    d.encrypt(&[1u8; 64], &ctx, &[cipher_kept(0)]).unwrap();
    assert_eq!(adds(), before + 3);
}

const LIT: &str =
    r#"[{"step":"bytes","bytes":{"from":"hex","hex":"000102030405060708090a0b0c0d0e0f"}}]"#;
const ROLE_HASHED: &str =
    r#"[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hash","hash":"sha256"}]"#;

fn ecb(key: &str, kdf: &str) -> String {
    format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"ecb","kdf":{kdf},"header":0,"iv":{{"kind":"zero"}}}},"key":{key}}}"#
    )
}

#[test]
fn a_cipher_under_a_literal_key_shields_nothing() {
    const XOR: &str = r#"{"kind":"bytewise","scheme":{"kind":"xor"}}"#;
    let raw = r#"{"kind":"raw"}"#;
    let d = doc(&format!("{XOR},{}", ecb(LIT, raw)));
    assert!(d.exposes_keys());
    let role: Vec<u8> = (0..16u8).map(|i| 0xA0 ^ (i * 7)).collect();
    let roles: Roles = vec![("key".into(), Zeroizing::new(role))];
    let ctx = Context::new(&roles, "data.sah");
    let plain: Vec<u8> = (0..64u8).collect();
    let kept = vec![Kept::None, cipher_kept(0)];
    assert_eq!(d.encrypt(&plain, &ctx, &kept).unwrap_err(), KEY_WRITES);
    // The sixth review: no cipher shields, however its key is made.
    for (key, kdf) in [
        (ROLE_HASHED, raw),
        ("[]", r#"{"kind":"sha256","len":16}"#),
        ("[]", raw),
    ] {
        assert!(doc(&format!("{XOR},{}", ecb(key, kdf))).exposes_keys());
    }
}

fn chunked_gcm(zero_size: bool) -> RecipeDoc {
    doc(&format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}},"aadHeader":true,"aadZeroSize":{zero_size},"size":{{"pos":{{"at":12}},"width":4}},"chunk":{{"size":32,"nonce":"xorBe"}}}}}}"#
    ))
}

#[test]
fn a_size_zeroed_in_the_additional_data_does_not_bind_the_chunks() {
    let roles: Roles = vec![("key".into(), Zeroizing::new(vec![5u8; 32]))];
    let ctx = Context::new(&roles, "data.sah");
    let plain: Vec<u8> = (0..100u8).collect();
    for zero in [true, false] {
        let d = chunked_gcm(zero);
        let out = d.encrypt(&plain, &ctx, &[cipher_kept(16)]).unwrap();
        let full = d.decrypt(&out, &ctx).unwrap();
        let label = match zero {
            true => Verification::VerifiedChunks,
            false => Verification::VerifiedTag,
        };
        assert_eq!(full.verification, label);
        // The last chunk cut off (4 plain bytes and a 16-byte tag), the size set to match.
        let mut cut = out[..out.len() - 20].to_vec();
        cut[12..16].copy_from_slice(&96u32.to_le_bytes());
        match d.decrypt(&cut, &ctx) {
            Ok(o) => {
                assert!(zero, "a bound size let a cut file open");
                assert_eq!(o.verification, Verification::VerifiedChunks);
            }
            Err(_) => assert!(!zero),
        }
    }
}

fn recipe(json: &str) -> Recipe {
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_zero_range_over_the_size_field_or_mixed_ends_bind_nothing_unless_resolved() {
    let with_aad = |aad: &str| {
        recipe(&format!(
            r#"{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":16,"iv":{{"kind":"at","pos":{{"at":0}}}},"aad":{aad},"size":{{"pos":{{"at":12}},"width":4}},"chunk":{{"size":32,"nonce":"xorBe"}}}}"#
        ))
    };
    let r = with_aad(r#"{"ranges":[{"from":{"at":0},"to":{"at":16}}]}"#);
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedTag));
    // A zero range over any byte of the field: the tag does not cover it.
    let r = with_aad(
        r#"{"ranges":[{"from":{"at":0},"to":{"at":16}}],"zero":[{"from":{"at":14},"to":{"at":15}}]}"#,
    );
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedChunks));
    let r = with_aad(
        r#"{"ranges":[{"from":{"at":0},"to":{"at":16}}],"zero":[{"from":{"at":0},"to":{"at":12}}]}"#,
    );
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedTag));
    // A range to a place counted from the end: covered only once the file's length is known.
    let r = with_aad(r#"{"ranges":[{"from":{"at":0},"to":{"at":16,"fromEnd":true}}]}"#);
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedChunks));
    assert_eq!(r.tag_label(Some(200)), Some(Verification::VerifiedTag));
    assert_eq!(r.tag_label(Some(20)), Some(Verification::VerifiedChunks));
    // A zero range from the end: said to overlap unless resolved.
    let r = with_aad(
        r#"{"ranges":[{"from":{"at":0},"to":{"at":16}}],"zero":[{"from":{"at":8,"fromEnd":true},"to":{"at":0,"fromEnd":true}}]}"#,
    );
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedChunks));
    assert_eq!(r.tag_label(Some(200)), Some(Verification::VerifiedTag));
}

fn salted(steps: &str) -> Result<Vec<u8>, String> {
    let d = doc(&format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":32,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":{steps}}}"#
    ));
    let roles: Roles = vec![("key".into(), Zeroizing::new((1..=24u8).collect()))];
    let ctx = Context::new(&roles, "data.sah");
    // A real file's header: its 16-byte nonce, then a 16-byte salt it keeps.
    let head: Vec<u8> = (0..32u8)
        .map(|i| i.wrapping_mul(37).wrapping_add(11))
        .collect();
    let plain: Vec<u8> = (0..64u8).collect();
    d.encrypt(&plain, &ctx, &[Kept::Cipher { head, tail: vec![] }])
}

#[test]
fn a_key_joined_with_a_salt_the_file_keeps_saves() {
    for steps in [
        r#"[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"append","bytes":{"from":"file","pos":{"at":16},"len":16}},{"step":"hash","hash":"sha256"}]"#,
        r#"[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"append","bytes":{"from":"text","text":"a public constant salt string"}},{"step":"hash","hash":"sha256"}]"#,
        r#"[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hash","hash":"sha256","after":{"from":"file","pos":{"at":16},"len":16}}]"#,
    ] {
        salted(steps).unwrap();
    }
}

/// A key check that is the cipher's key itself (sha256 of sha256 of the role), `len` bytes of it.
fn check_is_the_key(len: usize) -> RecipeDoc {
    let j = format!(
        r#"{{"format":"sah-recipe","version":1,"fingerprint":{{"hash":"sha256","role":"key","key":{ROLE_HASHED},"message":{{"from":"hex","hex":""}},"len":{len},"at":{{"at":16}}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":48,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{{"step":"bytes","bytes":{{"from":"role","role":"key"}}}},{{"step":"hash","hash":"sha256"}},{{"step":"hash","hash":"sha256"}}]}}]}}"#
    );
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

#[test]
fn a_key_check_showing_even_a_few_bytes_of_a_derived_key_is_refused() {
    let roles: Roles = vec![("key".into(), Zeroizing::new((1..=24u8).collect()))];
    let plain: Vec<u8> = (0..64u8).collect();
    for writes in [false, true] {
        let ctx = Context::new(&roles, "data.sah").with_key_writes(writes);
        for len in [32, 8, 7, 4] {
            // The seventh review: the recipe's own key check publishes the key by its statement, so it is
            // key-exposing: refused without key writes, saved and said with them.
            let saved = check_is_the_key(len).encrypt_noting(&plain, &ctx, &[cipher_kept(48)]);
            match writes {
                false => assert_eq!(saved.err().as_deref(), Some(KEY_WRITES), "{len}"),
                true => assert_eq!(saved.unwrap().warnings, vec![KEY_WRITES_SAVED.to_string()]),
            }
        }
    }
    // A key check that is not the key saves.
    let mut other = check_is_the_key(7);
    other.fingerprint.as_mut().unwrap().message =
        serde_json::from_str(r#"{"from":"text","text":"check"}"#).unwrap();
    let ctx = Context::new(&roles, "data.sah");
    other.encrypt(&plain, &ctx, &[cipher_kept(48)]).unwrap();
}

#[test]
fn a_save_with_key_writes_allowed_says_so() {
    let d = doc(r#"{"kind":"bytewise","scheme":{"kind":"xor"}}"#);
    let roles: Roles = vec![("key".into(), Zeroizing::new((1..=16u8).collect()))];
    let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
    let saved = d.encrypt_noting(&[0u8; 64], &ctx, &[Kept::None]).unwrap();
    // The role shows, verbatim, over the zeros: saved, and said.
    assert_eq!(&saved.bytes[..16], &(1..=16u8).collect::<Vec<_>>()[..]);
    assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
    // A recipe that writes no key with the data says nothing.
    let d = doc(&ecb(ROLE_HASHED, r#"{"kind":"raw"}"#));
    let saved = d
        .encrypt_noting(&[0u8; 64], &ctx, &[cipher_kept(0)])
        .unwrap();
    assert!(saved.warnings.is_empty());
}
