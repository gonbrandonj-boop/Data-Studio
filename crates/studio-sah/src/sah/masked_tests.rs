//! An index whose records' numbers are masked is saved only once a file shows its recipe puts them right; a plain
//! index over a data.saf cut short, which looks the same, never is.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::sah::SahKey;
use crate::sah::edit::{self, Edit};
use crate::sah::edit_tests::{AT, add, state};
use crate::sah::encryption::doc::RecipeDoc;
use crate::sah::saf_crypt_tests::{ROLE, empty_client, entry, key, save};

/// A recipe that takes `mask` (12 bytes: an offset's 8, a size's 4) from the record of `name` in `plain`.
fn unmask(plain: &[u8], name: &[u8], mask: &[u8; 12]) -> (usize, SahKey) {
    let stored = [name, b"\0"].concat();
    let found = plain.windows(stored.len()).position(|w| w == stored);
    let at = found.unwrap() + stored.len();
    let doc: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"sah","layers":[{{"kind":"partial","ranges":{{"kind":"list","ranges":[{{"from":{{"at":{at}}},"to":{{"at":{}}}}}]}},"layers":[{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}]}}]}}"#,
        at + 12
    ))
    .unwrap();
    let key = SahKey::with_recipe(doc, vec![("key".into(), mask.to_vec())]).unwrap();
    (at, key.with_key_writes(true))
}

fn wav(n: usize) -> Vec<u8> {
    let body = vec![7u8; n - 12];
    [b"RIFF", &(n as u32 - 8).to_le_bytes()[..], b"WAVE", &body].concat()
}

fn open(sah: &Path, keys: &[SahKey]) -> Result<ClientArchive, String> {
    ClientArchive::from_sah_with_keys(sah, |_, _| Ok(true), keys).map_err(|e| e.to_string())
}

fn try_save(sah: &Path, keys: &[SahKey]) -> Result<(), String> {
    let opened = sha256(&std::fs::read(sah).unwrap());
    let edits = [add(b"new.txt", b"a new file")];
    edit::apply_with_keys(sah, None, &opened, &format!("{AT}77"), &edits, keys)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn refused_untouched(dir: &Path, sah: &Path, keys: &[SahKey]) {
    let before = state(dir);
    let why = try_save(sah, keys).unwrap_err();
    assert!(why.contains("data.saf may be cut short"), "{why}");
    assert_eq!(state(dir), before);
}

/// A client of `files` (in data.saf through `keys`), the numbers of the one named `name` masked, and its index's key.
fn masked(dir: &Path, files: &[Edit], name: &[u8], keys: &[SahKey]) -> (PathBuf, SahKey) {
    const MASK: &[u8; 12] = b"abcdefghijkl";
    let (sah, _) = empty_client(dir, keys);
    save(&sah, files, keys);
    let mut bytes = std::fs::read(&sah).unwrap();
    let (at, key) = unmask(&bytes, name, MASK);
    (0..12).for_each(|i| bytes[at + i] ^= MASK[i]);
    std::fs::write(&sah, &bytes).unwrap();
    (sah, key)
}

#[test]
fn a_masked_media_file_found_at_its_place_lets_the_index_be_saved() {
    let dir = tempfile::tempdir().unwrap();
    let files = [add(b"a.txt", &[b'x'; 100]), add(b"b.wav", &wav(100))];
    let (sah, key) = masked(dir.path(), &files, b"b.wav", &[]);
    try_save(&sah, std::slice::from_ref(&key)).unwrap();
    let pack = open(&sah, &[key]).unwrap();
    assert_eq!(entry(&pack, b"b.wav"), wav(100));
    assert_eq!(entry(&pack, b"new.txt"), b"a new file");
}

/// A recipe right for one record and wrong for another would have a save write the other's wrong place.
#[test]
fn a_recipe_right_for_some_records_only_is_not_saved_through() {
    for (wrong, saves) in [(false, true), (true, false)] {
        let dir = tempfile::tempdir().unwrap();
        let (sah, _) = empty_client(dir.path(), &[]);
        let files = [
            add(b"b.wav", &wav(100)),
            add(b"c.wav", &wav(100)),
            add(b"d.txt", &[b'y'; 100]),
        ];
        save(&sah, &files, &[]);
        let mut bytes = std::fs::read(&sah).unwrap();
        let at = |bytes: &[u8], name: &[u8]| {
            bytes.windows(name.len()).position(|w| w == name).unwrap() + name.len()
        };
        let (b, c, d) = (
            at(&bytes, b"b.wav\0"),
            at(&bytes, b"c.wav\0"),
            at(&bytes, b"d.txt\0"),
        );
        if wrong {
            bytes.copy_within(d..d + 12, c);
        }
        for i in 0..12 {
            bytes[b + i] ^= b"abcdefghijkl"[i];
            bytes[c + i] ^= b"abcdefghijkl"[i];
        }
        std::fs::write(&sah, &bytes).unwrap();
        let doc: RecipeDoc = serde_json::from_str(&format!(
            r#"{{"format":"sah-recipe","version":1,"target":"sah","layers":[{{"kind":"partial","ranges":{{"kind":"list","ranges":[{{"from":{{"at":{b}}},"to":{{"at":{}}}}},{{"from":{{"at":{c}}},"to":{{"at":{}}}}}]}},"layers":[{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}]}}]}}"#,
            b + 12,
            c + 12
        ))
        .unwrap();
        let key = SahKey::with_recipe(doc, vec![("key".into(), b"abcdefghijkl".to_vec())])
            .unwrap()
            .with_key_writes(true);
        let keys = [key];
        assert_eq!(entry(&open(&sah, &keys).unwrap(), b"b.wav"), wav(100));
        match saves {
            true => try_save(&sah, &keys).unwrap(),
            false => refused_untouched(dir.path(), &sah, &keys),
        }
    }
}

/// Text shows nothing of its place, and neither does a media file the recipe did not move.
#[test]
fn a_masked_index_no_file_proves_opens_to_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let files = [add(b"a.txt", &[b'x'; 100]), add(b"b.wav", &wav(100))];
    let (sah, key) = masked(dir.path(), &files, b"a.txt", &[]);
    let keys = [key];
    assert_eq!(entry(&open(&sah, &keys).unwrap(), b"a.txt"), [b'x'; 100]);
    refused_untouched(dir.path(), &sah, &keys);
}

/// An entry whose own tag checks is at its place; one of a cipher that checks nothing shows nothing.
#[test]
fn a_masked_entrys_own_tag_lets_the_index_be_saved() {
    let entries = |recipe: &str| {
        key(
            "entry",
            &format!(
                r#"{{"kind":"cipher","recipe":{{{recipe},"kdf":{{"kind":"raw"}},"iv":{{"kind":"at","pos":{{"at":0}}}}}},"key":[{ROLE}]}}"#
            ),
        )
    };
    let gcm = r#""mode":"gcm","header":12,"tag":{"at":16,"fromEnd":true},"trailer":16"#;
    for (recipe, proves) in [(gcm, true), (r#""mode":"ctr","header":16"#, false)] {
        let dir = tempfile::tempdir().unwrap();
        let files = [add(b"a.txt", &[b'x'; 100]), add(b"b.txt", &[b'y'; 90])];
        let stored = entries(recipe);
        let (sah, index) = masked(dir.path(), &files, b"b.txt", std::slice::from_ref(&stored));
        let keys = [index, stored];
        assert_eq!(entry(&open(&sah, &keys).unwrap(), b"b.txt"), [b'y'; 90]);
        match proves {
            true => try_save(&sah, &keys).unwrap(),
            false => refused_untouched(dir.path(), &sah, &keys),
        }
    }
}

/// A plain index whose data.saf lost its last file: a recipe that happens to put that file inside what is left is no
/// proof, and one that lays it over part of another, or past the end still, does not open the client.
#[test]
fn a_data_saf_cut_short_is_never_saved_through_a_masking_recipe() {
    let dir = tempfile::tempdir().unwrap();
    let files = [
        add(b"a.txt", &[b'x'; 100]),
        add(b"b.txt", &[b'y'; 100]),
        add(b"c.wav", &wav(100)),
    ];
    let (sah, _) = empty_client(dir.path(), &[]);
    save(&sah, &files, &[]);
    let saf = sah.with_extension("saf");
    let cut = std::fs::read(&saf).unwrap()[..200].to_vec();
    std::fs::write(&saf, cut).unwrap();
    let plain = std::fs::read(&sah).unwrap();
    let to = |offset: u64, size: u32| {
        let mask = [
            &(200 ^ offset).to_le_bytes()[..],
            &(100 ^ size).to_le_bytes(),
        ]
        .concat();
        [unmask(&plain, b"c.wav", &mask.try_into().unwrap()).1]
    };
    // Laid whole over another file, or of no bytes: no file shares part of another's.
    for keys in [to(100, 100), to(0, 0)] {
        open(&sah, &keys).unwrap();
        refused_untouched(dir.path(), &sah, &keys);
    }
    for keys in [to(50, 100), to(150, 50), to(190, 100)] {
        let before = state(dir.path());
        for why in [
            open(&sah, &keys).err().unwrap(),
            try_save(&sah, &keys).unwrap_err(),
        ] {
            assert!(why.contains("past the end of data.saf"), "{why}");
        }
        assert_eq!(state(dir.path()), before);
    }
}
