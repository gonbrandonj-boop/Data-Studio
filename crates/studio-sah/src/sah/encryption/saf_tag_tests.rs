//! An AEAD with one tag over a whole data.saf ([`super::tag`]): what a save writes is what the per-file framing seals
//! the same plain bytes to (another implementation), a client opens again to every file, and a changed byte or a
//! wrong key refuses the open.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::archive::ClientArchive;
use crate::sah::edit::Edit;
use crate::sah::edit_tests::add;
use crate::sah::encryption::doc::{Context, RecipeDoc};
use crate::sah::saf_crypt_tests::{ROLE, empty_client, entry, key, save};

/// The cipher recipes run over a whole data.saf: the nonce in the header, the tag in the trailer.
fn recipes() -> Vec<String> {
    let at = |header: usize, tag: usize, rest: &str| {
        format!(
            r#""kdf":{{"kind":"raw"}},"header":{header},"iv":{{"kind":"at","pos":{{"at":0}}}},"tag":{{"at":{tag},"fromEnd":true}},"trailer":{tag}{rest}"#
        )
    };
    vec![
        format!(r#"{{"mode":"gcm",{}}}"#, at(12, 16, "")),
        format!(r#"{{"mode":"gcm",{}}}"#, at(16, 16, r#","nonceLen":16"#)),
        format!(
            r#"{{"mode":"gcm",{}}}"#,
            at(12, 12, r#","tagLen":12,"aadHeader":true"#)
        ),
        format!(r#"{{"mode":"ccm",{}}}"#, at(13, 16, "")),
        format!(
            r#"{{"mode":"ccm",{}}}"#,
            at(11, 8, r#","tagLen":8,"nonceLen":11"#)
        ),
        format!(
            r#"{{"mode":"stream","stream":{{"kind":"chaCha20Poly1305"}},{}}}"#,
            at(12, 16, "")
        ),
        format!(
            r#"{{"mode":"stream","stream":{{"kind":"xChaCha20Poly1305"}},{}}}"#,
            at(24, 16, "")
        ),
    ]
}

fn layer(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#)
}

fn text(n: usize) -> Vec<u8> {
    (0..n).map(|i| b"tagged whole file "[i % 18]).collect()
}

/// Each recipe: a save writes the file anew, a reopen reads every file, and the per-file framing opens data.saf to
/// the same plain bytes (the tag over all of them checks there too).
#[test]
fn a_whole_data_saf_under_one_tag_is_sealed_as_the_per_file_framing_seals_it() {
    let role: Vec<u8> = (0..32u8).map(|i| b'a' + i % 26).collect();
    for recipe in recipes() {
        let keys = vec![key("saf", &layer(&recipe))];
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        let big = text(3 * super::PIECE / 2 + 5);
        save(&sah, &[add(b"a.txt", &big), add(b"b.txt", b"bee")], &keys);
        save(
            &sah,
            &[Edit::Replace {
                entry: 1,
                bytes: b"second".to_vec(),
            }],
            &keys,
        );
        let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys)
            .unwrap_or_else(|e| panic!("{recipe}: {e}"));
        assert_eq!(entry(&pack, b"a.txt"), big, "{recipe}");
        assert_eq!(entry(&pack, b"b.txt"), b"second", "{recipe}");
        drop(pack);
        // The per-file framing over the same bytes: its tag checks and its plain bytes are data.saf's.
        let stored = std::fs::read(dir.path().join("data.saf")).unwrap();
        let doc = RecipeDoc::from_json(
            format!(
                r#"{{"format":"sah-recipe","version":1,"target":"sah","layers":[{}]}}"#,
                layer(&recipe)
            )
            .as_bytes(),
        )
        .unwrap();
        let roles = [("key".to_string(), zeroize::Zeroizing::new(role.clone()))];
        let plain = doc
            .decrypt(&stored, &Context::new(&roles, "data.sah"))
            .unwrap_or_else(|e| panic!("{recipe}: {e}"))
            .plain;
        assert_eq!(&plain[..big.len()], big.as_slice(), "{recipe}");
        // A byte changed anywhere, its tag no longer checks: the client does not open.
        let mut changed = stored.clone();
        changed[stored.len() / 2] ^= 1;
        std::fs::write(dir.path().join("data.saf"), &changed).unwrap();
        let refused = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys);
        assert!(refused.is_err(), "{recipe}: a changed byte opened");
    }
}

/// An AEAD with one tag inside another layer runs over a whole data.saf in memory: a client saves through it and opens
/// again, and a byte changed on the disk refuses the open.
#[test]
fn a_tagged_layer_inside_another_opens_and_saves() {
    let ctr = layer(
        r#"{"mode":"ctr","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#,
    );
    for recipe in recipes() {
        let layers = format!("{ctr},{}", layer(&recipe));
        super::layers_tests::saves_and_reopens(&layers);
        let keys = vec![key("saf", &layers)];
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &keys);
        save(&sah, &[add(b"a.txt", &text(5000))], &keys);
        let saf = dir.path().join("data.saf");
        let mut stored = std::fs::read(&saf).unwrap();
        stored[2500] ^= 1;
        std::fs::write(&saf, &stored).unwrap();
        let refused = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys);
        assert!(refused.is_err(), "{recipe}: a changed byte opened");
    }
}
