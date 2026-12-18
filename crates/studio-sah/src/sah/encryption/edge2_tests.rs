//! Regressions: each proof of a fault, now bounded, and each
//! shape a stricter check refused, now opened (read only where a save could not be exact).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, Kept, RecipeDoc, Verification};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn json(layers: &str) -> String {
    format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layers}]}}"#)
}

fn doc(layers: &str) -> RecipeDoc {
    RecipeDoc::from_json(json(layers).as_bytes()).unwrap()
}

fn key16() -> Roles {
    vec![("key".into(), Zeroizing::new(vec![7u8; 16]))]
}

fn fresh(doc: &RecipeDoc) -> Vec<Kept> {
    doc.layers.iter().map(super::layers::fresh).collect()
}

/// How many RC4 states `f` keyed and dropped.
fn rc4_setups(f: impl FnOnce()) -> usize {
    let n = || super::budget::RC4_SETUPS.with(std::cell::Cell::get);
    let before = n();
    f();
    n() - before
}

const RC4_4MIB: &str = r#"{"mode":"stream","stream":{"kind":"rc4","drop":4194304},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}"#;

#[test]
fn rc4_chunks_with_one_key_drop_once_and_clone_the_state() {
    // 2048 chunks of 32 bytes: each would key RC4 and drop 4 MiB again (8 GiB of keystream); now once.
    let d = doc(&format!(
        r#"{{"kind":"cipher","recipe":{RC4_4MIB},"chunk":{{"size":32,"nonce":"xorBe"}}}}}}"#
    ));
    let roles = key16();
    let ctx = Context::new(&roles, "data.sah");
    let plain: Vec<u8> = (0..32 * 2048u32).map(|i| i as u8).collect();
    let file = d.encrypt(&plain, &ctx, &fresh(&d)).unwrap();
    let mut opened = None;
    assert_eq!(
        rc4_setups(|| opened = Some(d.decrypt(&file, &ctx).unwrap())),
        1
    );
    assert_eq!(&opened.unwrap().plain[..], &plain[..]);
}

#[test]
fn rc4_runs_of_a_partial_layer_with_one_key_drop_once() {
    let d = doc(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"every","block":1,"len":1}},"layers":[{{"kind":"cipher","recipe":{RC4_4MIB}}}}}]}}"#
    ));
    let roles = key16();
    let file = vec![1u8; 4096];
    assert_eq!(
        rc4_setups(|| {
            d.decrypt(&file, &Context::new(&roles, "data.sah")).unwrap();
        }),
        1
    );
}

#[test]
fn rc4_keyed_anew_by_each_run_counts_its_drop_each_time_and_is_refused() {
    // A key read from each one-byte run: a new state, and a 4 MiB drop, every run.
    let j = json(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"every","block":1,"len":1}},"layers":[{{"kind":"cipher","recipe":{RC4_4MIB}}},"key":[{{"step":"bytes","bytes":{{"from":"file","pos":{{"at":0}},"len":1}}}}]}}]}}"#
    ));
    let why = RecipeDoc::from_json(j.as_bytes()).unwrap_err();
    assert!(why.contains("work"), "{why}");
}

#[test]
fn rc4_drops_past_the_sanity_bound_are_refused_with_why() {
    let j = json(
        r#"{"kind":"cipher","recipe":{"mode":"stream","stream":{"kind":"rc4","drop":67108865},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}}"#,
    );
    let why = RecipeDoc::from_json(j.as_bytes()).unwrap_err();
    assert!(why.contains("RC4 drops at most"), "{why}");
}

/// A script that appends `key(0)` to what it writes, its roles as given.
fn key_script(roles: &str) -> RecipeDoc {
    doc(&format!(
        r#"{{"kind":"script","lang":"rhai","roles":{roles},"source":"fn decode(level) {{ output(archive_bytes(0, archive_len() - 16)); }}\nfn encode(level) {{ let b = input_bytes(0, input_len()); output(b + key(0)); }}"}}"#
    ))
}

#[test]
fn a_script_reads_only_the_roles_its_layer_lists() {
    let roles = key16();
    let ctx = Context {
        scripts: true,
        ..Context::new(&roles, "data.sah")
    };
    let file = vec![9u8; 48];
    // Not listed: the key is not there to read, so nothing is written.
    let unlisted = key_script("[]");
    let opened = unlisted.decrypt(&file, &ctx).unwrap();
    assert!(unlisted.encrypt(&opened.plain, &ctx, &opened.kept).is_err());
    assert_eq!(unlisted.script_roles(), vec![("1".into(), Vec::new())]);
    // Listed, and so shown to the owner: it is, and a save that would write it out is refused.
    let listed = key_script(r#"["key"]"#);
    let opened = listed.decrypt(&file, &ctx).unwrap();
    let why = listed
        .encrypt(&opened.plain, &ctx, &opened.kept)
        .unwrap_err();
    assert_eq!(why, super::doc::KEY_WRITES);
    assert_eq!(
        listed.script_roles(),
        vec![("1".into(), vec!["key".into()])]
    );
    // A role the recipe does not have is refused.
    let j = json(r#"{"kind":"script","lang":"rhai","roles":["other"],"source":""}"#);
    assert!(RecipeDoc::from_json(j.as_bytes()).is_err());
}

#[test]
fn an_rsa_unwrap_costs_by_its_modulus() {
    use super::steps::rsa_work;
    assert!(rsa_work(1024) > 0);
    assert_eq!(rsa_work(4096), rsa_work(1024) * 64);
}

#[test]
fn runs_across_nested_partial_layers_are_bounded_together() {
    // Each partial layer keeps within its own runs; nested, they would multiply.
    let d = doc(
        r#"{"kind":"partial","ranges":{"kind":"every","block":2,"len":2},"layers":[{"kind":"partial","ranges":{"kind":"every","block":1,"len":1},"layers":[{"kind":"reverse"}]}]}"#,
    );
    let why = d
        .decrypt(&vec![0u8; 200_000], &Context::new(&[], "data.sah"))
        .unwrap_err();
    assert!(why.contains("runs"), "{why}");
}

#[test]
fn literals_of_eight_bytes_or_more_are_noted() {
    let xor = |hex: &str| {
        doc(&format!(
            r#"{{"kind":"xor","with":{{"from":"hex","hex":"{hex}"}}}}"#
        ))
    };
    assert!(xor("00112233445566").notes().is_empty());
    assert!(!xor("0011223344556677").notes().is_empty());
    // On export any literal is named, however short: a recovered pattern may be keystream.
    let short = xor("01020304").export_notes();
    assert!(short.iter().any(|n| n.contains("xor pattern")), "{short:?}");
    assert!(xor("01020304").notes().is_empty());
}

#[test]
fn a_xor_key_in_the_header_opens_and_saves_byte_exact() {
    let d = doc(
        r#"{"kind":"partial","ranges":{"kind":"from","pos":{"at":16}},"layers":[{"kind":"xor","with":{"from":"file","pos":{"at":0},"len":16}}]}"#,
    );
    let ctx = Context::new(&[], "data.sah");
    let file: Vec<u8> = (0..96u32).map(|i| (i * 37 + 5) as u8).collect();
    let opened = d.decrypt(&file, &ctx).unwrap();
    assert_eq!(opened.read_only, None);
    assert_eq!(opened.plain[16] ^ file[0], file[16]);
    assert_eq!(d.encrypt(&opened.plain, &ctx, &opened.kept).unwrap(), file);
}

#[test]
fn a_xor_or_bytewise_key_read_from_the_bytes_it_changes_opens_read_only() {
    let ctx = Context::new(&[], "data.sah");
    let file: Vec<u8> = (0..64u32).map(|i| (i * 11 + 3) as u8).collect();
    for layer in [
        r#"{"kind":"xor","with":{"from":"file","pos":{"at":0},"len":4}}"#,
        r#"{"kind":"bytewise","scheme":{"kind":"add"},"key":[{"step":"bytes","bytes":{"from":"file","pos":{"at":0},"len":4}}]}"#,
    ] {
        let d = doc(layer);
        let opened = d.decrypt(&file, &ctx).unwrap();
        let why = opened.read_only.clone().unwrap();
        assert!(why.contains("read only"), "{why}");
        let refused = d.encrypt(&opened.plain, &ctx, &opened.kept).unwrap_err();
        assert!(refused.contains("read only"), "{refused}");
    }
}

#[test]
fn a_tag_after_a_layer_that_changes_the_length_does_not_say_the_file_is_right() {
    let gcm = super::testing::recipe(super::Mode::Gcm, |r| {
        r.header = 12;
        r.iv = super::Iv::At {
            pos: super::Pos::start(0),
        };
        r.trailer = 16;
        r.tag = Some(super::Pos::end(16));
    });
    let cipher = serde_json::to_string(&RecipeDoc::single(gcm).layers[0]).unwrap();
    let roles = vec![("key".into(), Zeroizing::new(vec![7u8; 32]))];
    let ctx = Context::new(&roles, "data.sah");
    for (layers, tagged) in [
        (cipher.clone(), true),
        (format!(r#"{{"kind":"reverse"}},{cipher}"#), true),
        (
            format!(r#"{{"kind":"codec","codec":"zlib"}},{cipher}"#),
            false,
        ),
    ] {
        let d = doc(&layers);
        let file = d.encrypt(&[1u8; 100], &ctx, &fresh(&d)).unwrap();
        let v = d.decrypt(&file, &ctx).unwrap().verification;
        assert_eq!(v == Verification::VerifiedTag, tagged, "{layers}: {v:?}");
    }
}

/// Blocker 1 of the red team: a data.sah whose `SAH` header is left plain over encrypted names does not read as a
/// plain index; its stated recipe opens it. With no recipe, the plain error is the one given.
#[test]
fn a_plain_header_over_encrypted_names_opens_with_its_recipe() {
    use crate::sah::edit_tests::{file, folder};
    use crate::sah::{Sah, SahKey};
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![file(b"a.txt", 0, 5), file(b"b.dat", 5, 9)],
            vec![],
        ),
        tail: Vec::new(),
        keyed: None,
        protection: None,
    };
    let plain = index.to_bytes().unwrap();
    let json = r#"{"format":"sah-recipe","version":1,"target":"sah","layers":[{"kind":"partial","ranges":{"kind":"from","pos":{"at":51}},"layers":[{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}}]}]}]}"#;
    let doc = RecipeDoc::from_json(json.as_bytes()).unwrap();
    let role: Vec<u8> = (0..32u8).collect();
    let roles = vec![("key".to_string(), Zeroizing::new(role.clone()))];
    let kept: Vec<_> = fresh(&doc);
    let sealed = doc
        .encrypt(&plain, &Context::new(&roles, "data.sah"), &kept)
        .unwrap();
    assert_eq!(&sealed[..51], &plain[..51]);
    let plain_error = Sah::parse(&sealed).unwrap_err().to_string();
    let key = SahKey::with_recipe(doc, vec![("key".into(), role)]).unwrap();
    let opened = Sah::parse_with_keys(&sealed, &[key]).unwrap();
    let names: Vec<Vec<u8>> = opened.files().into_iter().map(|(p, _)| p).collect();
    assert_eq!(names, [b"a.txt".to_vec(), b"b.dat".to_vec()]);
    assert!(opened.protection.is_some());
    // A key with no recipe for the index: the plain error.
    assert_eq!(
        Sah::parse_with_keys(&sealed, &[]).unwrap_err().to_string(),
        plain_error
    );
}
