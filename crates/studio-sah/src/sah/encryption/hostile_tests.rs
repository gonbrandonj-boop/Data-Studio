//! The red team's recipes for 386 formats: regressions for what the engine refused or got wrong (each test names the
//! finding or gap it closes).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::SahKey;
use super::doc::RecipeDoc;

fn doc(roles: &str, layers: &str) -> RecipeDoc {
    RecipeDoc::from_json(
        format!(r#"{{"format":"sah-recipe","version":1,{roles}"layers":[{layers}]}}"#).as_bytes(),
    )
    .unwrap_or_else(|e| panic!("{e}: {layers}"))
}

/// Opened by `key`'s recipe, every byte taken.
fn open(file: &[u8], key: SahKey) -> Result<Vec<u8>, Option<String>> {
    super::open_layered(file, &[key], |p| Some(p.to_vec())).map(|(p, _)| p)
}

/// Finding 4: a recipe that names no role and reads no key needs no key file.
#[test]
fn a_keyless_recipe_needs_no_key_file() {
    let xor = r#"{"kind":"xor","with":{"from":"hex","hex":"5a"}}"#;
    let key = SahKey::with_recipe(doc("", xor), vec![]).unwrap();
    assert_eq!(open(&[0x5a ^ b'S', 0x5a ^ b'A'], key).unwrap(), b"SA");
    // One that reads the key with none bound says which role has no file.
    let keyed = r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"role","role":"key"}}]}"#;
    let key = SahKey::with_recipe(doc("", keyed), vec![]).unwrap();
    let why = open(b"abc", key).unwrap_err().unwrap_or_default();
    assert!(why.contains(r#"role "key""#), "{why}");
}

/// Finding 8: a stream cipher's and GCM-SIV's nonce length may be stated, as the one length each takes.
#[test]
fn a_fixed_nonce_length_may_be_stated() {
    let cipher = |recipe: &str| {
        format!(
            r#"{{"kind":"cipher","recipe":{recipe},"key":[{{"step":"bytes","bytes":{{"from":"role","role":"key"}}}}]}}"#
        )
    };
    let ok = [
        r#"{"mode":"stream","stream":{"kind":"chaCha","rounds":"r20"},"kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"nonceLen":12}"#,
        r#"{"mode":"stream","stream":{"kind":"xChaCha20"},"kdf":{"kind":"raw"},"header":24,"iv":{"kind":"at","pos":{"at":0}},"nonceLen":24}"#,
        r#"{"mode":"gcmSiv","kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":16,"fromEnd":true},"trailer":16,"nonceLen":12}"#,
    ];
    for r in ok {
        doc("", &cipher(r))
            .check()
            .unwrap_or_else(|e| panic!("{e}: {r}"));
    }
    let wrong = r#"{"mode":"stream","stream":{"kind":"chaCha","rounds":"r20"},"kdf":{"kind":"raw"},"header":12,"iv":{"kind":"at","pos":{"at":0}},"nonceLen":8}"#;
    let json = format!(
        r#"{{"format":"sah-recipe","version":1,"layers":[{}]}}"#,
        cipher(wrong)
    );
    let why = RecipeDoc::from_json(json.as_bytes())
        .unwrap_err()
        .to_string();
    assert!(why.contains("nonce"), "{why}");
}

/// Finding 9: a password file written in the code page its program hashes (CP949 here) reads in that code page;
/// `cp949` and `utf8` name code pages too, and `password` alone is a UTF-8 password.
#[test]
fn a_password_file_reads_in_its_code_page() {
    let layers = r#"{"kind":"bytewise","scheme":{"kind":"xor"},"key":[{"step":"bytes","bytes":{"from":"role","role":"pw"}}]}"#;
    let (cp949, _, _) = encoding_rs::EUC_KR.encode("비밀번호");
    let file: Vec<u8> = b"0123456789".to_vec();
    for (form, bytes, key) in [
        (
            r#"{"kind":"password","encoding":{"codePage":"cp949"}}"#,
            cp949.to_vec(),
            cp949.to_vec(),
        ),
        (
            r#"{"kind":"password","encoding":{"codePage":"utf8"}}"#,
            "비밀".as_bytes().to_vec(),
            "비밀".as_bytes().to_vec(),
        ),
        (r#""password""#, b"pass\r\n".to_vec(), b"pass".to_vec()),
    ] {
        let roles = format!(r#""roles":[{{"name":"pw","form":{form}}}],"#);
        let d = doc(&roles, layers);
        let k = SahKey::with_recipe(d, vec![("pw".into(), bytes)])
            .unwrap_or_else(|e| panic!("{e}: {form}"));
        let sealed: Vec<u8> = file
            .iter()
            .zip(key.iter().cycle())
            .map(|(a, b)| a ^ b)
            .collect();
        assert_eq!(open(&sealed, k).unwrap(), file, "{form}");
    }
}

/// Finding 7: a cipher's words name its key's real size: none for DES, the one size a raw key of the cipher takes,
/// the derived key's; none when a raw key may be of several sizes.
#[test]
fn a_ciphers_words_name_its_real_key_size() {
    let words = |cipher: &str, kdf: &str| {
        let layer = format!(
            r#"{{"kind":"cipher","recipe":{{"mode":"cbc","cipher":{{"cipher":"{cipher}"}},"kdf":{kdf},"header":0,"iv":{{"kind":"zero"}}}},"key":[{{"step":"bytes","bytes":{{"from":"role","role":"key"}}}}]}}"#
        );
        doc("", &layer).words()
    };
    let raw = r#"{"kind":"raw"}"#;
    assert!(
        words("des", raw).starts_with("DES-CBC"),
        "{}",
        words("des", raw)
    );
    assert!(words("idea", raw).starts_with("IDEA-128-CBC"));
    assert!(words("blowfish", raw).starts_with("Blowfish-CBC"));
    assert!(words("aes", raw).starts_with("AES-CBC"));
    let sha = r#"{"kind":"sha256","len":24}"#;
    assert!(
        words("tripleDes", sha).starts_with("3DES-192-CBC"),
        "{}",
        words("tripleDes", sha)
    );
    assert!(words("camellia", sha).starts_with("Camellia-192-CBC"));
}

/// CLI finding 3: a script in an entry recipe is told it runs over an entry, and which one.
#[test]
fn an_entry_script_sees_its_level_and_entry() {
    use super::doc::{Context, EntryInfo};
    let d = RecipeDoc::from_json(
        br#"{"format":"sah-recipe","version":1,"target":"entry","layers":[{"kind":"script","lang":"rhai","roles":[],"source":"fn decode(level) { if level != \"entry\" || entry_index() != 3 || entry_name() != \"b.txt\" || entry_offset() != 100 { fail(\"told \" + level); } output(archive_bytes(0, archive_len())); }"}]}"#,
    )
    .unwrap();
    let roles = Vec::new();
    let ctx = Context {
        scripts: true,
        ..Context::new(&roles, "b.txt")
    }
    .with_entry(EntryInfo {
        name: b"b.txt",
        path: b"a\\b.txt",
        offset: 100,
        size: 5,
        index: 3,
        time: None,
        root: 0,
    });
    assert_eq!(&d.decrypt(b"hello", &ctx).unwrap().plain[..], b"hello");
}

/// A key kept far inside a larger file (another program's), and a key table of more rows than a
/// key has bytes, are read in their part; such a file is still no key by itself.
#[test]
fn a_part_of_a_large_key_file_is_a_key() {
    let file: Vec<u8> = (0..70_000u32).map(|i| (i % 251) as u8).collect();
    let roles = r#""roles":[{"name":"k","form":"raw"}],"#;
    let of = |target: &str, source: &str| {
        let layers = format!(
            r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{{"step":"bytes","bytes":{source}}}]}}"#
        );
        SahKey::with_recipe(
            doc(&format!("{roles}{target}"), &layers),
            vec![("k".into(), file.clone())],
        )
        .unwrap()
    };
    let part = r#"{"from":"rolePart","role":"k","at":65530,"len":4}"#;
    assert_eq!(open(&file[65530..65534], of("", part)).unwrap(), [0; 4]);
    let why = open(b"abcd", of("", r#"{"from":"role","role":"k"}"#))
        .unwrap_err()
        .unwrap_or_default();
    assert!(why.contains("state the part"), "{why}");

    let row = r#"{"from":"roleRow","role":"k","len":16}"#;
    let key = of(r#""target":"entry","#, row);
    let bound = key.recipe.as_ref().unwrap();
    let at = |index: u64| super::doc::EntryInfo {
        name: b"b.txt",
        path: b"b.txt",
        offset: 0,
        size: 4,
        index,
        time: None,
        root: 0,
    };
    let ctx = |i| bound.context().with_entry(at(i));
    let opened = bound
        .doc
        .decrypt(&file[64_000..64_004], &ctx(4000))
        .unwrap();
    assert_eq!(&opened.plain[..], [0; 4]);
    assert!(
        bound.doc.decrypt(b"abcd", &ctx(4375)).is_err(),
        "past its end"
    );
}
