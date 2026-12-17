//! Regressions from the engine's code and security reviews: each proof of a fault, now refused or bounded.

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::doc::{Context, Kept, RecipeDoc, Verification, Verify};
use super::mac::{MacField, MacKey};
use super::recipe::{Chunk, Recipe, Step, Xts};
use super::testing::recipe;
use super::{Iv, Mode, Pos, help};

const HEAD: &str = r#"{"format":"sah-recipe","version":1,"layers":["#;

fn json(layers: &str) -> String {
    format!("{HEAD}{layers}]}}")
}

fn key16() -> Vec<(String, Zeroizing<Vec<u8>>)> {
    vec![("key".into(), Zeroizing::new(vec![7u8; 16]))]
}

/// A CTR layer under PBKDF2 of `rounds` from a literal passphrase and salt, over every `block` bytes on their own.
fn partial(block: usize, rounds: u32, salt: &str) -> String {
    json(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"every","block":{block},"len":{block}}},"layers":[{{"kind":"cipher","recipe":{{"mode":"ctr","kdf":{{"kind":"raw"}},"header":0,"iv":{{"kind":"zero"}}}},"key":[{{"step":"bytes","bytes":{{"from":"text","text":"k"}}}},{{"step":"pbkdf2","prf":"sha256","salt":{salt},"rounds":{rounds},"len":16}}]}}]}}"#
    ))
}

const TEXT_SALT: &str = r#"{"from":"text","text":"s"}"#;
const FILE_SALT: &str = r#"{"from":"file","pos":{"at":0},"len":1}"#;

/// How many times key steps ran while `doc` opened `file`.
fn derivations(doc: &RecipeDoc, file: &[u8]) -> usize {
    let runs = || super::steps::RUNS.with(std::cell::Cell::get);
    let before = runs();
    doc.decrypt(file, &Context::new(&[], "data.sah")).unwrap();
    runs() - before
}

#[test]
fn a_key_a_partial_layer_derives_is_derived_once_for_all_its_runs() {
    let file = vec![7u8; 2000];
    let each = RecipeDoc::from_json(partial(1, 20_000, TEXT_SALT).as_bytes()).unwrap();
    // 2000 runs, a key each before: now one.
    assert_eq!(derivations(&each, &file), 1);
    // The runs open as the one does.
    let ctx = Context::new(&[], "data.sah");
    let plain = each.decrypt(&file, &ctx).unwrap();
    let back = each.encrypt(&plain.plain, &ctx, &plain.kept).unwrap();
    assert_eq!(back, file);
}

#[test]
fn a_key_made_from_each_range_counts_its_work_for_every_range() {
    // A salt from each range's own bytes: a key a range, so the work counts that many times and is refused.
    let why = RecipeDoc::from_json(partial(1, 100_000, FILE_SALT).as_bytes()).unwrap_err();
    assert!(why.contains("work"), "{why}");
    // Once is within bounds.
    RecipeDoc::from_json(partial(1, 10, FILE_SALT).as_bytes()).unwrap();
}

#[test]
fn recipe_numbers_near_usize_max_are_refused_not_overflowed() {
    let pbkdf2 = json(
        r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"pbkdf2","salt":null,"iterations":1,"len":18446744073709551615},"header":0,"iv":{"kind":"kdfTail"}}}"#,
    );
    let size_at = json(
        r#"{"kind":"cipher","recipe":{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"zero"},"chunk":{"nonce":"xorBe","sizeAt":{"pos":{"at":18446744073709551615},"width":2}}}}"#,
    );
    for j in [pbkdf2, size_at] {
        let r = std::panic::catch_unwind(|| RecipeDoc::from_json(j.as_bytes()).map(|_| ()));
        assert!(matches!(r, Ok(Err(_))), "{j}");
    }
}

#[test]
fn a_save_that_would_not_open_again_is_never_written() {
    // A script whose encode is no inverse of its decode: the save opens its output again and refuses it.
    let doc = RecipeDoc::from_json(json(r#"{"kind":"script","lang":"rhai","source":"fn decode(level) { output(archive_bytes(0, archive_len())); }\nfn encode(level) { let b = input_bytes(0, input_len()); xor(b, 51); output(b); }"}"#).as_bytes()).unwrap();
    let ctx = Context {
        scripts: true,
        ..Context::new(&[], "data.sah")
    };
    let opened = doc.decrypt(&[5, 6, 7, 8], &ctx).unwrap();
    let why = doc.encrypt(&opened.plain, &ctx, &opened.kept).unwrap_err();
    assert!(why.contains("nothing was written"), "{why}");
}

#[test]
fn additional_data_is_bounded_before_it_is_built() {
    let ranges = vec![r#"{"from":{"at":0},"to":{"at":0,"fromEnd":true}}"#; 15].join(",");
    let j = json(&format!(
        r#"{{"kind":"cipher","recipe":{{"mode":"gcm","kdf":{{"kind":"raw"}},"header":12,"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":16,"fromEnd":true}},"aad":{{"ranges":[{ranges}]}}}}}}"#
    ));
    // Its size is the file's, so the recipe reads; the open refuses it before it builds 480 MiB.
    let doc = RecipeDoc::from_json(j.as_bytes()).unwrap();
    let roles = key16();
    let file = vec![0x5au8; 32 << 20];
    let t = Instant::now();
    assert!(
        doc.decrypt(&file, &Context::new(&roles, "data.sah"))
            .is_err()
    );
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
}

#[test]
fn comparing_with_a_plain_form_is_linear() {
    let n = 32 << 10;
    let plain = vec![0u8; n];
    let mut file = vec![0u8; n + 512];
    file[n - 1] = 1;
    let t = Instant::now();
    let _ = help::compare(&file, &plain);
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    // A repeating xor is still found, and its keystream never shown.
    let key = b"0123456789abcdef0123";
    let plain: Vec<u8> = (0..4096u32).map(|i| (i * 31 % 251) as u8).collect();
    let mut file = vec![9u8; 24];
    file.extend(plain.iter().zip(key.iter().cycle()).map(|(a, b)| a ^ b));
    let c = help::compare(&file, &plain).unwrap();
    assert_eq!((c.offset, c.period), (24, Some(20)));
    assert!(!format!("{c:?}").contains("48, 49"), "{c:?}");
    assert!(format!("{c:?}").contains("bytes]"));
    // A period past its keystream reads as none, never a panic.
    let opened = help::open_with(&file, 24, &c.keystream[..4], Some(20));
    assert_eq!(opened.len(), 4);
}

fn mac(at: Pos, from: Pos, to: Pos) -> Option<MacField> {
    Some(MacField {
        at,
        key: MacKey::Input,
        from,
        to,
    })
}

#[test]
fn an_hmac_lies_in_the_header_or_trailer_and_covers_all_the_data() {
    let with = |m| {
        recipe(Mode::Cbc, |r| {
            r.header = 48;
            r.iv = Iv::At { pos: Pos::start(0) };
            r.padded = true;
            r.mac = m;
        })
    };
    // In the header after the IV, over all that follows: it writes back.
    let fine = with(mac(Pos::start(16), Pos::start(48), Pos::end(0)));
    fine.check().unwrap();
    assert_eq!(fine.write_reason(), None);
    assert!(fine.mac_covers_all());
    // Anywhere else it still opens (the HMAC is checked where it lies), but read only, and only one over all the
    // data says the whole file is right.
    for (m, why) in [
        (
            mac(Pos::start(64), Pos::start(48), Pos::end(0)),
            "outside the header",
        ),
        (
            mac(Pos::start(0), Pos::start(48), Pos::end(0)),
            "over its IV",
        ),
        (
            mac(Pos::start(16), Pos::start(48), Pos::start(48)),
            "less than all",
        ),
        (
            mac(Pos::start(16), Pos::start(0), Pos::end(0)),
            "covers itself",
        ),
    ] {
        let r = with(m);
        r.check().unwrap();
        let reason = r.write_reason().unwrap();
        assert!(
            reason.contains(why) && reason.contains("read only"),
            "{reason}"
        );
    }
    // Over a salt the key is made from.
    let salted = recipe(Mode::Cbc, |r| {
        r.header = 48;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.padded = true;
        r.kdf = super::recipe::Kdf::Hkdf {
            salt: Some(super::recipe::Span {
                pos: Pos::start(16),
                len: 16,
            }),
            info: String::new(),
            info_by: None,
            len: 32,
        };
        r.mac = mac(Pos::start(16), Pos::start(48), Pos::end(0));
    });
    salted.check().unwrap();
    assert!(salted.write_reason().unwrap().contains("salt"));
}

#[test]
fn small_chunks_open_and_their_count_is_bounded_by_the_file() {
    let tiny = Recipe {
        chunk: Some(Chunk::new(16, Step::AddBe)),
        ..recipe(Mode::Ctr, |r| {
            r.header = 16;
            r.iv = Iv::At { pos: Pos::start(0) };
        })
    };
    tiny.check().unwrap();
    round_trip(tiny, &[3u8; 4096]);
}

/// `recipe` read and written back through a one-layer recipe file.
fn round_trip(recipe: Recipe, plain: &[u8]) {
    let doc = RecipeDoc::single(recipe);
    doc.check().unwrap();
    let roles = vec![("key".into(), Zeroizing::new(vec![7u8; 32]))];
    let ctx = Context::new(&roles, "data.sah");
    let kept: Vec<Kept> = doc.layers.iter().map(super::layers::fresh).collect();
    let file = doc.encrypt(plain, &ctx, &kept).unwrap();
    assert_eq!(&doc.decrypt(&file, &ctx).unwrap().plain[..], plain);
}

#[test]
fn chunked_modes_with_no_iv_round_trip() {
    let plain: Vec<u8> = (0..1024u32).map(|i| i as u8).collect();
    round_trip(
        Recipe {
            chunk: Some(Chunk::new(256, Step::AddBe)),
            ..recipe(Mode::Ecb, |_| {})
        },
        &plain,
    );
    round_trip(
        Recipe {
            chunk: Some(Chunk::new(256, Step::AddBe)),
            xts: Some(Xts {
                sector: 256,
                first: 0,
            }),
            ..recipe(Mode::Xts, |_| {})
        },
        &plain,
    );
}

#[test]
fn a_stated_tag_must_check_and_a_tag_inside_a_part_labels_no_whole_file() {
    let gcm = recipe(Mode::Gcm, |r| {
        r.header = 12;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.trailer = 16;
        r.tag = Some(Pos::end(16));
    });
    let roles = vec![("key".into(), Zeroizing::new(vec![7u8; 32]))];
    let ctx = Context::new(&roles, "data.sah");
    // A tag stated where none is checked: it opens, unverified and read only.
    let ctr = RecipeDoc::single(recipe(Mode::Ctr, |_| {}));
    let kept: Vec<Kept> = ctr.layers.iter().map(super::layers::fresh).collect();
    let file = ctr.encrypt(b"SAH and more", &ctx, &kept).unwrap();
    let mut stated = ctr.clone();
    stated.verify = Verify::Tag;
    stated.check().unwrap();
    assert!(stated.read_only_reason().unwrap().contains("read only"));
    let opened = stated.decrypt(&file, &ctx).unwrap();
    assert_eq!(&opened.plain[..], b"SAH and more");
    assert!(!opened.verification.verified());
    let why = opened.read_only.unwrap();
    assert!(why.contains("none checked"), "{why}");
    // The whole file's tag checks: VerifiedTag.
    let doc = RecipeDoc::single(gcm);
    let kept: Vec<Kept> = doc.layers.iter().map(super::layers::fresh).collect();
    let file = doc.encrypt(&[1u8; 100], &ctx, &kept).unwrap();
    assert_eq!(
        doc.decrypt(&file, &ctx).unwrap().verification,
        Verification::VerifiedTag
    );
    // The same tag over a part of the file says nothing of the rest.
    let part: RecipeDoc = serde_json::from_str(&json(&format!(
        r#"{{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":4}}}},"layers":[{}]}}"#,
        serde_json::to_string(&doc.layers[0]).unwrap()
    )))
    .unwrap();
    part.check().unwrap();
    let kept: Vec<Kept> = part.layers.iter().map(super::layers::fresh).collect();
    let file = part.encrypt(&[1u8; 100], &ctx, &kept).unwrap();
    assert_ne!(
        part.decrypt(&file, &ctx).unwrap().verification,
        Verification::VerifiedTag
    );
}

#[test]
fn a_part_counted_from_the_end_takes_only_length_keeping_layers() {
    let j = json(
        r#"{"kind":"partial","ranges":{"kind":"from","pos":{"at":64,"fromEnd":true}},"layers":[{"kind":"codec","codec":"zlib"}]}"#,
    );
    // It opens, but a save could not find the range again: read only.
    let doc = RecipeDoc::from_json(j.as_bytes()).unwrap();
    let why = doc.read_only_reason().unwrap();
    assert!(why.contains("counted from the end"), "{why}");
    let j = json(
        r#"{"kind":"partial","ranges":{"kind":"from","pos":{"at":64}},"layers":[{"kind":"codec","codec":"zlib"}]}"#,
    );
    assert_eq!(
        RecipeDoc::from_json(j.as_bytes())
            .unwrap()
            .read_only_reason(),
        None
    );
    // Over fixed ranges a length-changing layer means nothing: refused.
    let j = json(
        r#"{"kind":"partial","ranges":{"kind":"list","ranges":[{"from":{"at":0},"to":{"at":64}}]},"layers":[{"kind":"codec","codec":"zlib"}]}"#,
    );
    // Over fixed ranges it opens too, by splicing, and read only.
    let why = RecipeDoc::from_json(j.as_bytes())
        .unwrap()
        .read_only_reason()
        .unwrap();
    assert!(why.contains("its ranges"), "{why}");
}

fn zero_again() -> Recipe {
    recipe(Mode::Gcm, |r| {
        r.iv = Iv::Zero;
        r.trailer = 16;
        r.tag = Some(Pos::end(16));
    })
}

#[test]
fn a_fixed_nonce_is_said_and_kept() {
    let zero = recipe(Mode::Gcm, |r| {
        r.iv = Iv::Zero;
        r.tag = Some(Pos::end(16));
    });
    assert!(zero.reuses_nonce());
    assert!(RecipeDoc::single(zero).reuses_nonce());
    let fresh = recipe(Mode::Gcm, |r| {
        r.header = 12;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.tag = Some(Pos::end(16));
    });
    assert!(!fresh.reuses_nonce());
    assert!(!RecipeDoc::single(fresh).reuses_nonce());
    assert!(!RecipeDoc::single(recipe(Mode::Ecb, |_| {})).reuses_nonce());
    // Inside a part or a group too.
    let deep: RecipeDoc = serde_json::from_str(&json(&format!(
        r#"{{"kind":"group","layers":[{{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":0}}}},"layers":[{}]}}]}}"#,
        serde_json::to_string(&RecipeDoc::single(zero_again()).layers[0]).unwrap()
    )))
    .unwrap();
    assert!(deep.reuses_nonce());
}

#[test]
fn a_literal_key_in_a_recipe_is_noted() {
    let j = json(
        r#"{"kind":"cipher","recipe":{"mode":"ctr","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}},"key":[{"step":"bytes","bytes":{"from":"hex","hex":"000102030405060708090a0b0c0d0e0f"}}]}"#,
    );
    let doc = RecipeDoc::from_json(j.as_bytes()).unwrap();
    let notes = doc.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(!notes[0].contains("0001"), "never the bytes: {notes:?}");
    assert!(
        RecipeDoc::single(recipe(Mode::Ctr, |_| {}))
            .notes()
            .is_empty()
    );
}
