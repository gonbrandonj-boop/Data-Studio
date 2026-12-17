//! Regressions from the engine's fourth review: keys written through the data, the taint the save checks, and the
//! bytes a partial layer may open to.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, KEY_WRITES, Kept, RecipeDoc, Verification, Verify};
use super::steps::Run;
use super::{SahKey, open_layered};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn json(layers: &str) -> String {
    format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layers}]}}"#)
}

fn doc(layers: &str) -> RecipeDoc {
    RecipeDoc::from_json(json(layers).as_bytes()).unwrap()
}

fn fresh(doc: &RecipeDoc) -> Vec<Kept> {
    doc.layers.iter().map(super::layers::fresh).collect()
}

const XOR_BY_KEY: &str = r#"{"kind":"bytewise","scheme":{"kind":"xor"}}"#;
const CTR: &str = r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}}"#;

#[test]
fn a_layer_combining_a_role_with_the_plain_bytes_exposes_its_keys() {
    let exposes = |layers: &str| doc(layers).exposes_keys();
    assert!(exposes(XOR_BY_KEY));
    // Whatever cipher lies between it and them (the sixth review: no cipher is counted as a shield).
    let hashed = CTR.replace(r#""kind":"raw""#, r#""kind":"sha256","len":32"#);
    assert!(exposes(&format!("{XOR_BY_KEY},{hashed}")));
    assert!(exposes(&format!("{XOR_BY_KEY},{CTR}")));
    assert!(exposes(&format!("{CTR},{XOR_BY_KEY}")));
    // A literal key is a fixed format value, no secret.
    assert!(!exposes(
        r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"hex","hex":"0102030405060708"}}]}"#
    ));
    // In a partial layer, too; a script given roles always.
    assert!(exposes(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"first","len":16}},"layers":[{XOR_BY_KEY}]}}"#
    )));
    assert!(exposes(
        r#"{"kind":"script","lang":"rhai","roles":["key"],"source":"fn decode(level) { output(archive_bytes(0, archive_len())); }"}"#
    ));
    assert!(!exposes(
        r#"{"kind":"script","lang":"rhai","source":"fn decode(level) { output(archive_bytes(0, archive_len())); }"}"#
    ));
}

#[test]
fn a_key_exposing_recipe_opens_and_saves_only_when_its_owner_allows() {
    let d = doc(XOR_BY_KEY);
    assert!(d.notes().iter().any(|n| n.contains(KEY_WRITES)));
    let plain: Vec<u8> = (0..64u8).collect();
    let roles: Roles = vec![("key".into(), Zeroizing::new(vec![7u8; 16]))];
    let allowed = Context::new(&roles, "data.sah").with_key_writes(true);
    let file = d.encrypt(&plain, &allowed, &fresh(&d)).unwrap();
    // The app's open: read, read only with the plain warning, until the key allows key writes.
    let key = || SahKey::with_recipe(d.clone(), vec![("key".into(), vec![7u8; 16])]).unwrap();
    let (_, l) = open_layered(&file, &[key()], |b| Some(b.len())).unwrap();
    assert_eq!(l.read_only_reason().unwrap(), KEY_WRITES);
    assert!(l.seal(&plain).unwrap_err().to_string().contains(KEY_WRITES));
    let (_, l) = open_layered(&file, &[key().with_key_writes(true)], |b| Some(b.len())).unwrap();
    assert_eq!(l.read_only_reason(), None);
    assert_eq!(l.seal(&plain).unwrap(), file);
}

#[test]
fn a_literal_key_saves_freely_even_over_zeros() {
    let d = doc(
        r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"hex","hex":"0102030405060708"}}]}"#,
    );
    let ctx = Context::new(&[], "data.sah");
    let file = d.encrypt(&[0u8; 64], &ctx, &fresh(&d)).unwrap();
    assert_eq!(&file[..8], &[1, 2, 3, 4, 5, 6, 7, 8]);
}

/// A recipe that encrypts only its first 16 bytes, by a key made from `key` hashed: the rest is written as it is.
fn first_block_only() -> RecipeDoc {
    RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"roles":[{"name":"key"},{"name":"other"}],"layers":[{"kind":"partial","ranges":{"kind":"first","len":16},"layers":[{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hash","hash":"sha256"}]}]}]}"#,
    )
    .unwrap()
}

#[test]
fn a_save_never_shows_a_value_made_from_a_role_however_it_was_made() {
    let d = first_block_only();
    assert!(!d.exposes_keys());
    let role = vec![0xde, 0xad, 0xbe, 0xef];
    let roles: Roles = vec![
        ("key".into(), Zeroizing::new(role.clone())),
        ("other".into(), Zeroizing::new((100u8..132).collect())),
    ];
    let ctx = Context::new(&roles, "data.sah");
    let save = |tail: &[u8]| {
        let mut plain = vec![5u8; 16];
        plain.extend_from_slice(tail);
        d.encrypt(&plain, &ctx, &fresh(&d))
    };
    // The hashed key (a step's result), and the 4-byte role cycled to 8, are refused...
    let derived = studio_crypt::hash::digest(studio_crypt::hash::HashId::Sha256, &[&role[..]]);
    for tail in [
        &derived[3..11],
        &[0xbe, 0xef, 0xde, 0xad, 0xbe, 0xef, 0xde, 0xad][..],
    ] {
        let why = save(tail).unwrap_err();
        assert!(
            why.contains("where no layer of its recipe states them"),
            "{why}"
        );
    }
    // ...but a role the recipe never used, or a run of one byte, is data like any other.
    save(&(100u8..132).collect::<Vec<u8>>()).unwrap();
    save(&[0xde; 32]).unwrap();
}

#[test]
fn ranges_that_each_open_small_cannot_open_past_the_bound_in_all() {
    // Nine ranges of a few KiB, each opening to 4 MiB: 36 MiB in all, past MAX_OUTPUT.
    let bomb = studio_crypt::codec::encode(
        &studio_crypt::codec::Codec::Zlib { level: Some(9) },
        &vec![0u8; 4 << 20],
    )
    .unwrap();
    let file = bomb.repeat(9);
    let d = doc(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"every","block":{0},"len":{0}}},"layers":[{{"kind":"codec","codec":"zlib"}}]}}"#,
        bomb.len()
    ));
    let why = d
        .decrypt(&file, &Context::new(&[], "data.sah"))
        .unwrap_err();
    assert!(why.contains("in all"), "{why}");
}

#[test]
fn a_spliced_range_is_never_written_back_silently() {
    let d = doc(
        r#"{"kind":"partial","ranges":{"kind":"first","len":64},"layers":[{"kind":"codec","codec":"zlib"}]}"#,
    );
    let ctx = Context::new(&[], "data.sah");
    let run = Run::new(&ctx, &[]);
    let why = super::layers::seal(
        &d.layers,
        Zeroizing::new(vec![3u8; 200]),
        &run,
        &fresh(&d),
        "",
    )
    .unwrap_err();
    assert!(why.contains("not written back"), "{why}");
}

#[test]
fn chunk_tags_are_said_alike_in_a_stated_layout_and_never_raised_further() {
    let r = super::Recipe {
        mode: super::Mode::Gcm,
        header: 16,
        iv: super::Iv::At {
            pos: super::Pos::start(4),
        },
        chunk: Some(super::Chunk::new(100, super::Step::XorBe)),
        ..super::Recipe::default()
    };
    assert_eq!(r.tag_label(None), Some(Verification::VerifiedChunks));
    for verify in [Verify::None, Verify::Parse, Verify::Tag] {
        assert_eq!(
            Verification::VerifiedChunks.with_structure(true, verify),
            Verification::VerifiedChunks
        );
    }
}
