//! Regressions from the engine's sixth review: no cipher shields a key-exposing layer, a role followed through its
//! steps by data flow, the save check's cost and its reasons, an exposed key's last value, and a key check that is a
//! derived key however short it is cut.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::Recipe;
use super::doc::{Context, KEY_WRITES, KEY_WRITES_SAVED, Kept, RecipeDoc};
use super::leak::ADDS;
use super::steps::{KeyStep, tainted};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn doc(layers: &str) -> RecipeDoc {
    let j = format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layers}]}}"#);
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

fn kept0() -> Kept {
    Kept::Cipher {
        head: vec![],
        tail: vec![],
    }
}

fn adds() -> usize {
    ADDS.with(std::cell::Cell::get)
}

fn role16() -> Vec<u8> {
    (0..16u8).map(|i| 0xA0 ^ (i * 7)).collect()
}

const ROLE: &str = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;
const LIT: &str =
    r#"{"step":"bytes","bytes":{"from":"hex","hex":"000102030405060708090a0b0c0d0e0f"}}"#;
const XOR: &str = r#"{"kind":"bytewise","scheme":{"kind":"xor"}}"#;

fn ecb(key: &str, kdf: &str) -> String {
    format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"ecb","kdf":{kdf},"header":0,"iv":{{"kind":"zero"}}}},"key":{key}}}"#
    )
}

#[test]
fn no_cipher_shields_a_layer_combining_a_role_with_the_data() {
    let raw = r#"{"kind":"raw"}"#;
    let k32 = r#"{"kind":"sha256","len":32}"#;
    let shapes = [
        // A decrypt over literals only, the role nowhere in the cipher's key.
        (
            format!(
                r#"[{{"step":"bytes","bytes":{{"from":"hex","hex":"00112233445566778899aabbccddeeff"}}}},{{"step":"decrypt","mode":"ecb","padding":"none","key":[{LIT}]}}]"#
            ),
            raw,
        ),
        // The role replaced by a literal, a hash cut to a byte, a CRC, the role hashed.
        (
            format!(
                r#"[{ROLE},{{"step":"bytes","bytes":{{"from":"hex","hex":"00112233445566778899aabbccddeeff"}}}},{{"step":"hash","hash":"sha256"}}]"#
            ),
            raw,
        ),
        (
            format!(
                r#"[{ROLE},{{"step":"hash","hash":"sha256"}},{{"step":"take","from":0,"to":1}}]"#
            ),
            k32,
        ),
        (format!(r#"[{ROLE},{{"step":"hash","hash":"crc32"}}]"#), k32),
        (
            format!(r#"[{ROLE},{{"step":"hash","hash":"sha256"}}]"#),
            raw,
        ),
    ];
    let roles: Roles = vec![("key".into(), Zeroizing::new(role16()))];
    let plain: Vec<u8> = (0..64u8).collect();
    for (key, kdf) in shapes {
        let d = doc(&format!("{XOR},{}", ecb(&key, kdf)));
        assert!(d.exposes_keys(), "{key}");
        let kept = [Kept::None, kept0()];
        let ctx = Context::new(&roles, "data.sah");
        assert_eq!(d.encrypt(&plain, &ctx, &kept).unwrap_err(), KEY_WRITES);
        // It still saves with key writes allowed, and says so.
        let ctx = ctx.with_key_writes(true);
        let saved = d.encrypt_noting(&plain, &ctx, &kept).unwrap();
        assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
    }
}

fn steps(json: &str) -> Vec<KeyStep> {
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_role_is_followed_through_the_steps_by_data_flow() {
    let carries = |json: &str| tainted(&steps(json), false);
    assert!(tainted(&[], true));
    assert!(!tainted(&[], false));
    // A bytes step puts its own in place of the role's.
    assert!(!carries(&format!(
        r#"[{ROLE},{LIT},{{"step":"hash","hash":"sha256"}}]"#
    )));
    assert!(carries(&format!(
        r#"[{LIT},{{"step":"append","bytes":{{"from":"role","role":"key"}}}}]"#
    )));
    assert!(carries(&format!(
        r#"[{ROLE},{{"step":"take","from":0,"to":1}},{{"step":"reverse"}}]"#
    )));
    assert!(carries(&format!(
        r#"[{LIT},{{"step":"hash","hash":"sha256","after":{{"from":"role","role":"key"}}}}]"#
    )));
    // A decrypt carries what it decrypts with, and what it decrypts.
    assert!(carries(&format!(
        r#"[{LIT},{{"step":"decrypt","mode":"ecb","padding":"none","key":[{ROLE}]}}]"#
    )));
    assert!(!carries(&format!(
        r#"[{LIT},{{"step":"decrypt","mode":"ecb","padding":"none","key":[{LIT}]}}]"#
    )));
    assert!(carries(&format!(
        r#"[{ROLE},{{"step":"decrypt","mode":"ecb","padding":"none","key":[{LIT}]}}]"#
    )));
    assert!(carries(r#"[{"step":"concat","roles":["key"]}]"#));
    // A bytewise layer whose key steps drop the role writes no key.
    assert!(
        !doc(&format!(
            r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE},{LIT}]}}"#
        ))
        .exposes_keys()
    );
    // At run time too: a hash of a literal the role was dropped for is no key kept (the role is, once).
    let roles: Roles = vec![("key".into(), Zeroizing::new(role16()))];
    let ctx = Context::new(&roles, "data.sah");
    let count = |key: &str| {
        let before = adds();
        doc(&ecb(key, r#"{"kind":"raw"}"#))
            .encrypt(&[1u8; 64], &ctx, &[kept0()])
            .unwrap();
        adds() - before
    };
    assert_eq!(
        count(&format!(
            r#"[{ROLE},{LIT},{{"step":"hash","hash":"sha256"}}]"#
        )),
        1
    );
    assert_eq!(
        count(&format!(r#"[{ROLE},{{"step":"hash","hash":"sha256"}}]"#)),
        3
    );
}

#[test]
fn an_exposed_key_made_by_a_hash_saves_with_key_writes_allowed() {
    let d = doc(&format!(
        r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE},{{"step":"hash","hash":"sha256"}}]}}"#
    ));
    let roles: Roles = vec![("key".into(), Zeroizing::new(role16()))];
    let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
    // Over zeros it writes the hash as it is: that is its nature, allowed and said.
    let saved = d.encrypt_noting(&[0u8; 64], &ctx, &[Kept::None]).unwrap();
    let hash = studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[&role16()[..]]);
    assert_eq!(&saved.bytes[..32], &hash[..]);
    assert_eq!(saved.warnings, vec![KEY_WRITES_SAVED.to_string()]);
}

/// The review's shape: a key made by 31 hashes, each taking the role before and after.
fn role_heavy() -> RecipeDoc {
    let role_b = r#"{"from":"role","role":"key"}"#;
    let mut steps = vec![LIT.to_string()];
    for _ in 0..31 {
        steps.push(format!(
            r#"{{"step":"hash","hash":"sha256","before":{role_b},"after":{role_b}}}"#
        ));
    }
    doc(&ecb(
        &format!("[{}]", steps.join(",")),
        r#"{"kind":"sha256","len":32}"#,
    ))
}

#[test]
fn a_role_used_in_every_step_is_kept_once() {
    let roles: Roles = vec![("key".into(), Zeroizing::new(vec![0x5a; 4096]))];
    let ctx = Context::new(&roles, "data.sah");
    let before = adds();
    role_heavy().encrypt(&[1u8; 64], &ctx, &[kept0()]).unwrap();
    // The role once (not 62 times); the 31 hashes and the cipher's key.
    assert_eq!(adds() - before, 1 + 31 + 1);
}

#[test]
fn a_save_past_its_budget_says_so() {
    // As long as a key file may be: a longer one is refused for its length first.
    let roles: Roles = vec![(
        "key".into(),
        Zeroizing::new(vec![0x5a; super::doc::MAX_KEY_BYTES]),
    )];
    let ctx = Context::new(&roles, "data.sah");
    // Inside a run that has all but spent its budget: the role's check, or the key it makes, is past it, and the save
    // says that, not that the cipher failed.
    for left in [0, 1000] {
        super::budget::enter();
        super::budget::charge(super::budget::OPEN_BUDGET - left).unwrap();
        let why = role_heavy()
            .encrypt(&[1u8; 64], &ctx, &[kept0()])
            .unwrap_err();
        super::budget::leave();
        assert!(why.contains("more work"), "{left}: {why}");
    }
}

/// A key check that is sha256 of the role, `len` bytes of it, the cipher's key that same hash.
fn check_published(len: usize) -> RecipeDoc {
    let j = format!(
        r#"{{"format":"sah-recipe","version":1,"fingerprint":{{"hash":"sha256","role":"key","message":{{"from":"hex","hex":""}},"len":{len},"at":{{"at":16}}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":64,"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE},{{"step":"hash","hash":"sha256"}}]}}]}}"#
    );
    RecipeDoc::from_json(j.as_bytes()).unwrap()
}

#[test]
fn a_key_check_that_is_the_cipher_key_is_refused_however_short() {
    let roles: Roles = vec![("key".into(), Zeroizing::new(role16()))];
    let plain: Vec<u8> = (0..64u8).collect();
    for writes in [false, true] {
        let ctx = Context::new(&roles, "data.sah").with_key_writes(writes);
        for len in [32, 8, 7, 4, 3, 1] {
            let kept = [Kept::Cipher {
                head: vec![0; 64],
                tail: vec![],
            }];
            // The seventh review: stated by the recipe, so key-exposing.
            let saved = check_published(len).encrypt_noting(&plain, &ctx, &kept);
            match writes {
                false => assert_eq!(saved.err().as_deref(), Some(KEY_WRITES), "{len}"),
                true => assert_eq!(saved.unwrap().warnings, vec![KEY_WRITES_SAVED.to_string()]),
            }
        }
    }
}

/// `plain` sealed by `layer` and opened again, then opened by `at`, the same cipher reading its IV from a header, the
/// file prefixed with `iv`: both give `plain` back, and a flip of the IV's last byte does not.
fn iv_is_used_whole(layer: &str, at: &str, iv: &[u8]) {
    let roles: Roles = vec![("key".into(), Zeroizing::new(role16()))];
    let ctx = Context::new(&roles, "data.sah");
    let plain: Vec<u8> = (0..64u8).collect();
    let d = doc(layer);
    let file = d.encrypt(&plain, &ctx, &[kept0()]).unwrap();
    assert_eq!(&d.decrypt(&file, &ctx).unwrap().plain[..], &plain[..]);
    let at = doc(at);
    let mut prefixed = iv.to_vec();
    prefixed.extend_from_slice(&file);
    assert_eq!(&at.decrypt(&prefixed, &ctx).unwrap().plain[..], &plain[..]);
    *prefixed.get_mut(iv.len() - 1).unwrap() ^= 1;
    assert!(
        at.decrypt(&prefixed, &ctx)
            .map_or(true, |o| o.plain[..] != plain[..])
    );
}

#[test]
fn xchacha_takes_its_24_byte_nonce_from_key_steps() {
    let key = format!(r#"[{ROLE},{{"step":"hash","hash":"sha256"}}]"#);
    let cipher = |iv: &str, header: usize, steps: &str| {
        format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"stream","stream":{{"kind":"xChaCha20"}},"kdf":{{"kind":"raw"}},"header":{header},"iv":{iv}}},"key":{key},"iv":{steps}}}"#
        )
    };
    let nonce = studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha512, &[&role16()[..]]);
    iv_is_used_whole(
        &cipher(
            r#"{"kind":"fromKey"}"#,
            0,
            &format!(r#"[{ROLE},{{"step":"hash","hash":"sha512"}}]"#),
        ),
        &cipher(r#"{"kind":"at","pos":{"at":0}}"#, 24, "[]"),
        &nonce[..24],
    );
}

#[test]
fn ige_takes_its_32_byte_iv_from_a_kdf_tail() {
    let cipher = |iv: &str, header: usize| {
        format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"ige","kdf":{{"kind":"evp","hash":"sha256","salt":null,"len":16}},"header":{header},"iv":{iv}}}}}"#
        )
    };
    let r: Recipe = serde_json::from_str(
        r#"{"mode":"ige","kdf":{"kind":"evp","hash":"sha256","salt":null,"len":16},"header":0,"iv":{"kind":"kdfTail"}}"#,
    )
    .unwrap();
    r.check().unwrap();
    let aes = r.key(&role16(), &[]).unwrap();
    let iv = r.key_iv(&role16(), &[], &aes, None).unwrap();
    assert_eq!(iv.len(), 32);
    iv_is_used_whole(
        &cipher(r#"{"kind":"kdfTail"}"#, 0),
        &cipher(r#"{"kind":"at","pos":{"at":0}}"#, 32),
        &iv,
    );
}

#[test]
fn an_iv_made_by_md5_is_refused_for_a_cipher_whose_iv_is_longer() {
    let r = |json: &str| serde_json::from_str::<Recipe>(json).unwrap().check();
    assert!(r(r#"{"mode":"ige","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"keyMd5"}}"#).is_err());
    assert!(r(r#"{"mode":"ige","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"keyHead"}}"#).is_ok());
}
