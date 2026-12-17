//! Regressions: each proof, now closed, and each shape now opened.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use zeroize::Zeroizing;

use super::doc::{Context, Kept, RecipeDoc, Verification, Verify};
use super::recipe::{Chunk, SizeField, Step};
use super::testing::recipe;
use super::{Iv, Mode, Pos, Recipe, SahKey, open_layered};

type Roles = Vec<(String, Zeroizing<Vec<u8>>)>;

fn json(layers: &str) -> String {
    format!(r#"{{"format":"sah-recipe","version":1,"layers":[{layers}]}}"#)
}

fn doc(layers: &str) -> RecipeDoc {
    RecipeDoc::from_json(json(layers).as_bytes()).unwrap()
}

fn key32() -> Roles {
    vec![("key".into(), Zeroizing::new(vec![7u8; 32]))]
}

fn fresh(doc: &RecipeDoc) -> Vec<Kept> {
    doc.layers.iter().map(super::layers::fresh).collect()
}

/// `doc` opened from `file` the way the app opens data.sah: by the key's recipe, the index read as `Some`.
fn opened_as_the_app_does(doc: RecipeDoc, file: &[u8]) -> super::Layered {
    let key = SahKey::with_recipe(doc, vec![("key".into(), vec![7u8; 32])]).unwrap();
    open_layered(file, &[key], |b| Some(b.len())).unwrap().1
}

#[test]
fn a_recipe_verified_by_a_tag_that_checked_none_is_not_called_verified() {
    let ctr = RecipeDoc::single(Recipe {
        mode: Mode::Ctr,
        ..Recipe::default()
    });
    let roles = key32();
    let file = ctr
        .encrypt(&[1u8; 64], &Context::new(&roles, "data.sah"), &fresh(&ctr))
        .unwrap();
    let mut tag = ctr.clone();
    tag.verify = Verify::Tag;
    let l = opened_as_the_app_does(tag, &file);
    assert_eq!(l.verification, Verification::Unverified);
    assert!(!l.verification.verified());
    assert!(l.read_only_reason().is_some());
    // A recipe verified by its index reading whole still says so.
    let l = opened_as_the_app_does(ctr, &file);
    assert_eq!(l.verification, Verification::VerifiedStructure);
}

#[test]
fn a_save_that_would_write_a_key_in_clear_is_refused_and_still_opens() {
    let roles = key32();
    let ctx = Context::new(&roles, "data.sah");
    // A bytewise xor by the role's key over zero bytes writes the key itself: it exposes its key, so it saves
    // only when its owner allows key writes.
    let d = doc(r#"{"kind":"bytewise","scheme":{"kind":"xor"}}"#);
    let why = d.encrypt(&[0u8; 64], &ctx, &fresh(&d)).unwrap_err();
    assert_eq!(why, super::doc::KEY_WRITES);
    // Allowed, it saves, and opens again.
    let allowed = Context::new(&roles, "data.sah").with_key_writes(true);
    let plain: Vec<u8> = (0..64u8).collect();
    let file = d.encrypt(&plain, &allowed, &fresh(&d)).unwrap();
    assert_eq!(&d.decrypt(&file, &ctx).unwrap().plain[..], &plain[..]);
    // A file made so opens: the layer is never refused.
    let mut leaked = vec![0u8; 64];
    for (b, k) in leaked.iter_mut().zip([7u8; 32].iter().cycle()) {
        *b ^= k;
    }
    assert_eq!(&d.decrypt(&leaked, &ctx).unwrap().plain[..], &[0u8; 64][..]);
}

#[test]
fn a_script_given_a_role_cannot_save_it_into_the_file() {
    let d = doc(
        r#"{"kind":"script","lang":"rhai","roles":["key"],"source":"fn decode(level) { output(archive_bytes(0, archive_len() - 32)); }\nfn encode(level) { let b = input_bytes(0, input_len()); output(b + key(0)); }"}"#,
    );
    let roles = key32();
    let ctx = Context {
        scripts: true,
        ..Context::new(&roles, "data.sah")
    };
    let opened = d.decrypt(&[9u8; 64], &ctx).unwrap();
    let why = d.encrypt(&opened.plain, &ctx, &opened.kept).unwrap_err();
    assert_eq!(why, super::doc::KEY_WRITES);
}

#[test]
fn a_script_given_a_role_never_shows_its_failure_text() {
    let d = doc(
        r#"{"kind":"script","lang":"rhai","roles":["key"],"source":"fn decode(level) { fail(\"the key is 0707\"); }"}"#,
    );
    let roles = key32();
    let ctx = Context {
        scripts: true,
        ..Context::new(&roles, "data.sah")
    };
    let why = d.decrypt(&[9u8; 64], &ctx).unwrap_err();
    assert!(!why.contains("0707"), "{why}");
    assert!(why.contains("reported a failure"), "{why}");
}

const CTR32: &str = r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":32,"iv":{"kind":"at","pos":{"at":0}}}}"#;

fn fingerprinted(key: &str, at: usize) -> RecipeDoc {
    RecipeDoc::from_json(
        format!(
            r#"{{"format":"sah-recipe","version":1,"fingerprint":{{"role":"key","message":{{"from":"text","text":"sah"}},"len":8,"at":{{"at":{at}}},"key":[{key}]}},"layers":[{CTR32}]}}"#
        )
        .as_bytes(),
    )
    .unwrap()
}

const GUESSABLE: &str = "makes passwords quicker to guess";

#[test]
fn a_key_check_with_no_slow_derivation_is_noted_whatever_the_key_form() {
    let role = r#"{"step":"bytes","bytes":{"from":"role","role":"key"}}"#;
    let hashed = fingerprinted(&format!(r#"{role},{{"step":"hash","hash":"sha256"}}"#), 16);
    assert!(hashed.notes().iter().any(|n| n.contains(GUESSABLE)));
    let slow = fingerprinted(
        &format!(
            r#"{role},{{"step":"pbkdf2","prf":"sha256","salt":{{"from":"text","text":"s"}},"rounds":1000,"len":16}}"#
        ),
        16,
    );
    assert!(!slow.notes().iter().any(|n| n.contains(GUESSABLE)));
}

#[test]
fn a_key_check_a_save_could_not_write_where_it_lies_opens_read_only() {
    assert_eq!(fingerprinted("", 16).read_only_reason(), None);
    // In the data the cipher writes, and over its IV.
    for (at, why) in [(40, "outside the header"), (0, "over its IV")] {
        let reason = fingerprinted("", at).read_only_reason().unwrap();
        assert!(
            reason.contains(why) && reason.contains("read only"),
            "{reason}"
        );
    }
    // Under an S-box read from the trailer.
    let sbox = doc(
        r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}},"sbox":[{"step":"bytes","bytes":{"from":"file","pos":{"at":256,"fromEnd":true},"len":256}}]}"#,
    );
    assert!(sbox.read_only_reason().unwrap().contains("S-box"));
}

/// How many times `f` keyed an RC4 state and how many key-step lists it ran.
fn counted(f: impl FnOnce()) -> (usize, usize) {
    let rc4 = || super::budget::RC4_SETUPS.with(std::cell::Cell::get);
    let steps = || super::steps::RUNS.with(std::cell::Cell::get);
    let (a, b) = (rc4(), steps());
    f();
    (rc4() - a, steps() - b)
}

#[test]
fn a_saves_reopen_is_an_open_of_its_own_and_its_key_check_is_made_once_each() {
    let d = RecipeDoc::from_json(
        json(r#"{"kind":"cipher","recipe":{"mode":"stream","stream":{"kind":"rc4","drop":3072},"kdf":{"kind":"raw"},"header":16,"iv":{"kind":"zero"}}}"#)
            .replace(
                r#""layers""#,
                r#""fingerprint":{"role":"key","message":{"from":"text","text":"sah"},"len":8,"at":{"at":0},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hash","hash":"sha256"}]},"layers""#,
            )
            .as_bytes(),
    )
    .unwrap();
    let roles = key32();
    let ctx = Context::new(&roles, "data.sah");
    // The save keys RC4 once, its reopen once more (its own open: nothing carried over); the key check is made once
    // in each.
    let mut file = Vec::new();
    assert_eq!(
        counted(|| file = d.encrypt(&[1u8; 64], &ctx, &fresh(&d)).unwrap()),
        (2, 2)
    );
    assert_eq!(
        counted(|| {
            d.decrypt(&file, &ctx).unwrap();
        }),
        (1, 1)
    );
}

#[test]
fn key_steps_whose_cost_cannot_be_told_do_not_run() {
    let mut d = RecipeDoc::from_json(
        r#"{"format":"sah-recipe","version":1,"params":[{"name":"p","value":"abc"}],"layers":[{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"param","name":"p"}}]}]}"#
            .as_bytes(),
    )
    .unwrap();
    d.params.clear();
    let (_, ran) = counted(|| {
        assert!(
            d.decrypt(&[1u8; 16], &Context::new(&[], "data.sah"))
                .is_err()
        );
    });
    assert_eq!(ran, 0);
}

#[test]
fn chunk_tags_with_nothing_to_count_the_chunks_are_said_so() {
    let gcm = |size| Recipe {
        mode: Mode::Gcm,
        header: 16,
        iv: Iv::At { pos: Pos::start(4) },
        size,
        chunk: Some(Chunk::new(100, Step::XorBe)),
        ..Recipe::default()
    };
    let roles = key32();
    let ctx = Context::new(&roles, "data.sah");
    let field = SizeField {
        pos: Pos::start(0),
        width: 4,
        big_endian: false,
        counts: Default::default(),
    };
    for (r, want) in [
        (gcm(None), Verification::VerifiedChunks),
        // A size field no tag covers could be cut with the chunks.
        (gcm(Some(field)), Verification::VerifiedChunks),
        (
            Recipe {
                aad_header: true,
                ..gcm(Some(field))
            },
            Verification::VerifiedTag,
        ),
    ] {
        let d = RecipeDoc::single(r);
        d.check().unwrap();
        let file = d.encrypt(&[3u8; 450], &ctx, &fresh(&d)).unwrap();
        assert_eq!(d.decrypt(&file, &ctx).unwrap().verification, want);
    }
}

#[test]
fn an_rc4_layout_stated_with_a_key_is_keyed_once_while_it_opens() {
    let n = || super::budget::RC4_SETUPS.with(std::cell::Cell::get);
    let before = n();
    {
        let _open = super::budget::Open::begin();
        for _ in 0..3 {
            super::budget::rc4(&[7; 16], 4096).unwrap();
        }
    }
    assert_eq!(n() - before, 1);
}

#[test]
fn only_the_layer_that_opens_last_may_leave_zero_fill() {
    let zero = recipe(Mode::Cbc, |r| {
        r.header = 16;
        r.iv = Iv::At { pos: Pos::start(0) };
    });
    assert_eq!(zero.pad(), Some(super::recipe::Pad::ZeroFill));
    let cipher = serde_json::to_string(&RecipeDoc::single(zero).layers[0]).unwrap();
    let last = doc(&format!(r#"{{"kind":"reverse"}},{cipher}"#));
    let before = doc(&format!(r#"{cipher},{{"kind":"reverse"}}"#));
    assert!(super::layers::zero_fills(&last.layers));
    assert!(!super::layers::zero_fills(&before.layers));
}

#[test]
fn a_fixed_range_a_layer_changes_the_length_of_opens_read_only_by_splicing() {
    let zlib = doc(r#"{"kind":"codec","codec":"zlib"}"#);
    let ctx = Context::new(&[], "data.sah");
    let plain: Vec<u8> = b"SAH ".repeat(64);
    let packed = zlib.encrypt(&plain, &ctx, &fresh(&zlib)).unwrap();
    let mut file = packed.clone();
    file.extend_from_slice(b"TAIL");
    for ranges in [
        format!(r#"{{"kind":"first","len":{}}}"#, packed.len()),
        format!(
            r#"{{"kind":"list","ranges":[{{"from":{{"at":0}},"to":{{"at":{}}}}}]}}"#,
            packed.len()
        ),
    ] {
        let d = doc(&format!(
            r#"{{"kind":"partial","ranges":{ranges},"layers":[{{"kind":"codec","codec":"zlib"}}]}}"#
        ));
        assert!(d.read_only_reason().unwrap().contains("read only"));
        let opened = d.decrypt(&file, &ctx).unwrap();
        let mut want = plain.clone();
        want.extend_from_slice(b"TAIL");
        assert_eq!(&opened.plain[..], &want[..]);
    }
}

#[test]
fn a_layered_open_a_save_could_not_write_is_refused_by_its_own_seal() {
    // A xor key read from the bytes it changes: the recipe writes back, this file cannot.
    let d = doc(r#"{"kind":"xor","with":{"from":"file","pos":{"at":0},"len":4}}"#);
    assert_eq!(d.read_only_reason(), None);
    let file: Vec<u8> = (0..64u8).collect();
    let l = opened_as_the_app_does(d, &file);
    let why = l.seal(&[1u8; 64]).unwrap_err().to_string();
    assert!(why.contains("read only"), "{why}");
}
