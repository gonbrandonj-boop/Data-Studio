//! Regressions: a recipe whose own key check publishes a key it derives still opens,
//! read only until its owner allows key writes; then it saves and says so, and any key shown where the recipe does
//! not state it is still refused, a cipher's key above all, though a key-exposing layer writes the same bytes; and a
//! key-exposing layer met once per range of a partial layer keeps the save's work bounded.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, KEY_WRITES, KEY_WRITES_SAVED, Kept, RecipeDoc};
use super::{SahKey, open_layered};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;

fn role() -> Vec<u8> {
    (1..=24u8).collect()
}

fn roles() -> Roles {
    vec![("key".into(), Zeroizing::new(role()))]
}

fn sha256(b: &[u8]) -> [u8; 32] {
    studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[b])
        .try_into()
        .unwrap()
}

/// A key check of `len` bytes at 16 that is SHA-256 of the role, the CTR cipher's key that same hash (`then`: its
/// key steps after it, a no-op the recipe's shape does not show).
fn check_is_the_key(len: usize, then: &str) -> RecipeDoc {
    let j = format!(
        r#"{{"format":"sah-recipe","version":1,"fingerprint":{{"hash":"sha256","role":"key","message":{{"from":"hex","hex":""}},"len":{len},"at":{{"at":16}}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":48,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE},{{"step":"hash","hash":"sha256"}}{then}]}}]}}"#
    );
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

fn kept() -> Vec<Kept> {
    vec![Kept::Cipher {
        head: vec![0; 48],
        tail: vec![],
    }]
}

#[test]
fn a_key_check_that_is_the_key_opens_read_only_until_key_writes_are_allowed() {
    let plain: Vec<u8> = (0..64u8).collect();
    let roles = roles();
    // Stated by the shape, and told only at open.
    for then in ["", r#",{"step":"rotate","bits":0}"#] {
        for len in [32, 4, 1] {
            let d = check_is_the_key(len, then);
            assert_eq!(d.exposes_keys(), then.is_empty(), "{len} {then}");
            let on = Context::new(&roles, "data.sah").with_key_writes(true);
            let off = Context::new(&roles, "data.sah");
            // The owner's format: saved with key writes allowed, and said.
            let saved = d.encrypt_noting(&plain, &on, &kept()).unwrap();
            assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
            let file = saved.bytes;
            assert_eq!(&file[16..16 + len], &sha256(&role())[..len]);
            // It opens and reads, read only with the plain reason, until key writes are allowed.
            let o = d.decrypt(&file, &off).unwrap();
            assert_eq!(&o.plain[..], &plain[..]);
            assert!(o.publishes_key);
            assert_eq!(o.read_only.as_deref(), Some(KEY_WRITES));
            assert_eq!(d.encrypt(&plain, &off, &o.kept).unwrap_err(), KEY_WRITES);
            let o = d.decrypt(&file, &on).unwrap();
            assert_eq!(o.read_only, None);
            // The app's path too.
            let key = || SahKey::with_recipe(d.clone(), vec![("key".into(), role())]).unwrap();
            let (_, l) = open_layered(&file, &[key()], |b| Some(b.len())).unwrap();
            assert!(l.read_only_reason().unwrap().contains(KEY_WRITES));
            let (_, l) =
                open_layered(&file, &[key().with_key_writes(true)], |b| Some(b.len())).unwrap();
            assert_eq!(l.read_only_reason(), None);
            assert_eq!(
                l.seal_noting(&plain).unwrap().warnings,
                vec![KEY_WRITES_SAVED.to_string()]
            );
        }
    }
}

/// From byte 48 on encrypted by SHA-256 of the role, the bytes before in clear; bytes 16 to 24 the key check, that
/// hash.
fn clear_tail() -> RecipeDoc {
    let j = format!(
        r#"{{"format":"sah-recipe","version":1,"fingerprint":{{"hash":"sha256","role":"key","message":{{"from":"hex","hex":""}},"len":8,"at":{{"at":16}}}},"layers":[{{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":48}}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}}}},"key":[{ROLE},{{"step":"hash","hash":"sha256"}}]}}]}}]}}"#
    );
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

#[test]
fn a_key_shown_where_the_recipe_does_not_state_it_is_still_refused() {
    let d = clear_tail();
    assert!(d.exposes_keys());
    let roles = roles();
    let on = Context::new(&roles, "data.sah").with_key_writes(true);
    let aes = sha256(&role());
    let mut plain = vec![5u8; 128];
    plain[16..24].copy_from_slice(&aes[..8]);
    let fresh: Vec<Kept> = d.layers.iter().map(super::layers::fresh).collect();
    // The stated check: saved, and said.
    let saved = d.encrypt_noting(&plain, &on, &fresh).unwrap();
    assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
    // The same key in the clear part, where nothing states it: refused, key writes or not.
    plain[28..44].copy_from_slice(&aes[8..24]);
    let why = d.encrypt(&plain, &on, &fresh).unwrap_err();
    assert!(why.contains("key bytes into data.sah"), "{why}");
}

const HASH: &str = r#"{"step":"hash","hash":"sha256"}"#;

/// The first 32 bytes xored by SHA-256 of the role, the rest AES-256 in ECB under that same hash: zeros in the head
/// would write the AES key in clear.
fn xor_head_shares_the_cipher_key() -> RecipeDoc {
    let j = format!(
        r#"{{"format":"sah-recipe","version":1,"layers":[
        {{"kind":"partial","ranges":{{"kind":"first","len":32}},"layers":[{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE},{HASH}]}}]}},
        {{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":32}}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ecb","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}}}},"key":[{ROLE},{HASH}]}}]}}]}}"#
    );
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

#[test]
fn a_cipher_key_a_key_exposing_layer_would_write_is_refused_even_with_key_writes() {
    let doc = xor_head_shares_the_cipher_key();
    assert!(doc.exposes_keys());
    let mut plain = vec![0u8; 32];
    plain.extend(0..64u8);
    let kept = [Kept::Runs(vec![]), Kept::Runs(vec![])];
    let roles = roles();
    for writes in [false, true] {
        let ctx = Context::new(&roles, "data.sah").with_key_writes(writes);
        let saved = doc.encrypt_noting(&plain, &ctx, &kept);
        let why = saved.err().unwrap_or_default();
        // Off, key writes refuse it first; on, the AES key in the head still does.
        let expected = match writes {
            false => KEY_WRITES,
            true => "key bytes into data.sah",
        };
        assert!(why.contains(expected), "{writes}: {why}");
    }
    // Data in the head that hides the key saves, with key writes on, and says so.
    plain[..32].copy_from_slice(&[0x5A; 32]);
    let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
    let saved = doc.encrypt_noting(&plain, &ctx, &kept).unwrap();
    assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
}

#[test]
fn a_key_exposing_layer_in_many_ranges_saves_within_its_budget() {
    let big: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    let roles: Roles = vec![("key".into(), Zeroizing::new(big))];
    let j = r#"{"format":"sah-recipe","version":1,"layers":[{"kind":"partial","ranges":{"kind":"every","block":131072,"len":131072},"layers":[{"kind":"partial","ranges":{"kind":"every","block":2,"len":1},"layers":[{"kind":"bytewise","scheme":{"kind":"xor"}}]}]}]}"#;
    let doc = RecipeDoc::from_json(j.as_bytes()).unwrap();
    let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
    let kept = [Kept::Runs(vec![])];
    // 512 KiB is past the cap on ranges, refused at once; 384 KiB is just under it, the role's key in each range.
    let started = std::time::Instant::now();
    let why = doc
        .encrypt_noting(&vec![0u8; 512 << 10], &ctx, &kept)
        .err()
        .unwrap_or_default();
    assert!(why.contains("ranges"), "{why}");
    let plain = vec![0u8; 384 << 10];
    let saved = doc.encrypt_noting(&plain, &ctx, &kept);
    // Debug builds are slow; the shape took minutes in release before.
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    match saved {
        Ok(s) => assert_eq!(s.bytes.len(), plain.len()),
        Err(e) => assert!(e.contains("more work"), "{e}"),
    }
}
