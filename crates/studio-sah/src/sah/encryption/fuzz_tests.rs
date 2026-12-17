//! Fuzzing what an encrypted data.sah takes from outside: recipe files, files opened with a recipe or a key, and the
//! help. None of it may panic, whatever the bytes.

use proptest::prelude::*;

use super::doc::{Context, RecipeDoc};
use super::help;
use super::testing::recipe;
use super::{Iv, Mode, Pos, SahKey};
use crate::sah::Sah;

const LAYERED: &str = r#"{"format":"sah-recipe","version":1,"roles":[{"name":"key","form":"hex"}],"layers":[
  {"kind":"aes","recipe":{"mode":"cbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}},"padded":true}},
  {"kind":"xor","with":{"from":"hex","hex":"5a"}},{"kind":"inflate","codec":"zlib"},{"kind":"reverse"},
  {"kind":"script","source":"fn decode(level) { output(archive_bytes(0, archive_len())); } fn encode(level) { output(input_bytes(0, input_len())); }"}]}"#;

/// A recipe with every newer layer kind and key step, to mutate.
const RICH: &str = r#"{"format":"sah-recipe","version":1,"roles":[{"name":"key","form":{"kind":"hex"}}],
  "params":[{"name":"p","value":"v"}],"layers":[
  {"kind":"cipher","recipe":{"mode":"gcm","kdf":{"kind":"raw"},"header":12,"trailer":8,"iv":{"kind":"at","pos":{"at":0}},
    "tag":{"at":8,"fromEnd":true},"tagLen":8,"cipher":{"cipher":"camellia"}},
   "key":[{"step":"bytes","bytes":{"from":"role","role":"key"}},{"step":"hkdf","hash":"sha384","salt":{"from":"file","pos":{"at":0},"len":12},"len":16}]},
  {"kind":"partial","ranges":{"kind":"every","block":64,"len":16,"start":2},"layers":[
    {"kind":"bytewise","scheme":{"kind":"xorChain","seed":3},"key":[{"step":"bytes","bytes":{"from":"param","name":"p"}}]},
    {"kind":"shuffle","block":4,"order":{"kind":"stride","step":3}}]},
  {"kind":"group","layers":[{"kind":"reverse","bits":true},{"kind":"armor","text":{"kind":"base64"}}]},
  {"kind":"shuffle","block":8,"order":{"kind":"table","count":{"width":2},"entry":{"width":1}}},
  {"kind":"codec","codec":{"codec":"lz4Block","sizePrefix":"u32le"}}]}"#;

/// `json` with `n` bytes changed at places `at`.
fn mutated(json: &[u8], at: &[(usize, u8)]) -> Vec<u8> {
    let mut out = json.to_vec();
    for &(i, b) in at {
        let i = i % out.len();
        out[i] = b;
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn any_bytes_as_a_recipe_file_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = RecipeDoc::from_json(&bytes);
    }

    #[test]
    fn a_changed_recipe_file_never_panics(at in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..6)) {
        if let Ok(doc) = RecipeDoc::from_json(&mutated(LAYERED.as_bytes(), &at)) {
            let roles = [("key".to_string(), zeroize::Zeroizing::new(vec![7u8; 16]))];
            let _ = doc.decrypt(&[0u8; 96], &Context { scripts: true, ..Context::new(&roles, "data.sah") });
        }
    }

    #[test]
    fn a_changed_rich_recipe_file_never_panics(
        at in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..6),
        file in proptest::collection::vec(any::<u8>(), 0..600),
    ) {
        prop_assert!(RecipeDoc::from_json(RICH.as_bytes()).is_ok());
        if let Ok(doc) = RecipeDoc::from_json(&mutated(RICH.as_bytes(), &at)) {
            let roles = [("key".to_string(), zeroize::Zeroizing::new(vec![7u8; 16]))];
            let ctx = Context { scripts: true, ..Context::new(&roles, "data.sah") };
            if let Ok(opened) = doc.decrypt(&file, &ctx) {
                let _ = doc.encrypt(&opened.plain, &ctx, &opened.kept);
            }
        }
    }

    #[test]
    fn any_file_opened_with_a_rich_recipe_never_panics(file in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let doc = RecipeDoc::from_json(RICH.as_bytes()).unwrap();
        let roles = [("key".to_string(), zeroize::Zeroizing::new(vec![7u8; 16]))];
        let _ = doc.decrypt(&file, &Context::new(&roles, "data.sah"));
    }

    #[test]
    fn any_file_opened_with_a_recipe_never_panics(file in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let doc = RecipeDoc::from_json(LAYERED.as_bytes()).unwrap();
        let key = SahKey::with_recipe(doc, vec![("key".into(), b"00112233445566778899aabbccddeeff".to_vec())]).unwrap().with_scripts(true);
        let _ = Sah::parse_with_keys(&file, &[key]);
    }

    #[test]
    fn any_file_opened_with_a_stated_layout_never_panics(
        file in proptest::collection::vec(any::<u8>(), 0..4096),
        mode in 0..6usize,
    ) {
        let modes = [Mode::Gcm, Mode::Ecb, Mode::Cbc, Mode::Ctr, Mode::Cfb, Mode::Ofb];
        let layout = recipe(modes[mode], |r| {
            r.header = 12;
            if modes[mode] != Mode::Ecb {
                r.iv = Iv::At { pos: Pos::start(0) };
            }
            if modes[mode] == Mode::Gcm {
                r.tag = Some(Pos::end(16));
                r.trailer = 16;
            }
            r.padded = matches!(modes[mode], Mode::Ecb | Mode::Cbc);
        });
        let key = SahKey::from_bytes(vec![3; 32]).unwrap().with_layout(layout).unwrap();
        let _ = Sah::parse_with_keys(&file, &[key]);
    }

    #[test]
    fn the_help_never_panics(
        file in proptest::collection::vec(any::<u8>(), 0..3000),
        plain in proptest::collection::vec(any::<u8>(), 0..3000),
    ) {
        let h = help::hints(&file);
        prop_assert!(h.random_from <= h.random_to && h.random_to <= file.len());
        if let Some(c) = help::compare(&file, &plain) {
            let _ = help::open_with(&file, c.offset, &c.keystream, c.period);
        }
    }
}

proptest! {
    // The search runs on these: few cases, small files (each is given up on within the search's budget). The long
    // run is `any_file_searched_with_a_key_never_panics_long`.
    #![proptest_config(ProptestConfig { cases: 3, ..ProptestConfig::default() })]

    #[test]
    fn any_file_searched_with_a_key_never_panics(
        file in proptest::collection::vec(any::<u8>(), 0..700),
    ) {
        let _ = Sah::parse_with_keys(&file, &[SahKey::from_bytes(vec![9; 24]).unwrap()]);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Minutes in a debug build: run with `--ignored`.
    #[test]
    #[ignore]
    fn any_file_searched_with_a_key_never_panics_long(
        file in proptest::collection::vec(any::<u8>(), 0..2048),
    ) {
        let _ = Sah::parse_with_keys(&file, &[SahKey::from_bytes(vec![9; 24]).unwrap()]);
    }
}
