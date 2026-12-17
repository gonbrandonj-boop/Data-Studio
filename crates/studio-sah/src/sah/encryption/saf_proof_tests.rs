//! A save writes only under a key its client's files prove: a wrong key under a recipe with no tag is refused before a
//! byte is written, while the client still opens to read; the right key saves.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::sah::edit::{self, Edit};
use crate::sah::edit_tests::{AT, add, state};
use crate::sah::saf_crypt_tests::{ROLE, empty_client, entry, save};
use crate::sah::saf_store::MemSaf;

const RIGHT: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyzabcdef";
const WRONG: &[u8; 32] = b"another made-up key of 32 bytes!";

fn key(target: &str, layers: &str, role: &[u8]) -> SahKey {
    let d: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"{target}","layers":[{layers}]}}"#
    ))
    .unwrap();
    SahKey::with_recipe(d, vec![("key".into(), role.to_vec())])
        .unwrap()
        .with_key_writes(true)
        .with_scripts(true)
}

fn cipher(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{{{recipe},"kdf":{{"kind":"raw"}}}},"key":[{ROLE}]}}"#)
}

fn ctr() -> String {
    cipher(r#""mode":"ctr","header":16,"iv":{"kind":"at","pos":{"at":0}}"#)
}

fn gcm() -> String {
    cipher(
        r#""mode":"gcm","header":12,"iv":{"kind":"at","pos":{"at":0}},"tag":{"at":16,"fromEnd":true},"trailer":16"#,
    )
}

fn text(n: usize) -> Vec<u8> {
    b"an item's name, its price and its weight\r\n"
        .iter()
        .copied()
        .cycle()
        .take(n)
        .collect()
}

/// Bytes spread evenly, as packed data's are.
fn even(n: usize) -> Vec<u8> {
    let mut x = 0x9e37_79b9u32;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 11) as u8
        })
        .collect()
}

fn try_save(sah: &std::path::Path, keys: &[SahKey]) -> Result<(), String> {
    let opened = sha256(&std::fs::read(sah).unwrap());
    let edits = [add(b"new.txt", b"a new file")];
    edit::apply_with_keys(sah, None, &opened, &format!("{AT}77"), &edits, keys)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A client of `files` under `layers`: a save with the wrong key is refused with the client as it was, and one with
/// the right key goes through when `right` says so.
fn case(target: &str, layers: &str, files: &[Edit], right: bool) {
    let (good, bad) = ([key(target, layers, RIGHT)], [key(target, layers, WRONG)]);
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &good);
    save(&sah, files, &good);
    let before = state(dir.path());
    let why = try_save(&sah, &bad).unwrap_err();
    assert!(
        ["not confirmed", "padding", "tag", "decode"]
            .iter()
            .any(|w| why.contains(w)),
        "{layers}: {why}"
    );
    assert_eq!(state(dir.path()), before, "{layers}");
    match try_save(&sah, &good) {
        Ok(()) => assert!(right, "{layers}: saved unproven"),
        Err(why) => {
            assert!(
                !right && why.contains("the key is not confirmed"),
                "{layers}: {why}"
            );
            assert_eq!(state(dir.path()), before, "{layers}");
        }
    }
}

#[test]
fn a_save_under_a_wrong_key_is_refused_and_under_the_right_one_goes_through() {
    let files = [add(b"a.txt", &text(900)), add(b"b.txt", &text(47))];
    let ecb = cipher(r#""mode":"ecb","header":0,"iv":{"kind":"zero"},"padded":true"#);
    let first = format!(
        r#"{{"kind":"partial","ranges":{{"kind":"first","len":64}},"layers":[{}]}}"#,
        cipher(r#""mode":"ctr","header":0,"iv":{"kind":"zero"}"#)
    );
    let armored = format!(r#"{{"kind":"armor","text":{{"kind":"hex"}}}},{}"#, ctr());
    let zlib = format!(r#"{},{{"kind":"codec","codec":"zlib"}}"#, ctr());
    for layers in [&ctr(), &ecb, &first, &armored, &zlib, &gcm()] {
        case("entry", layers, &files, true);
        case("saf", layers, &files, true);
    }
}

/// The finding itself: garbage under a wrong key read by a codec as no bytes at all is no empty file.
#[test]
fn garbage_a_codec_reads_no_byte_of_is_an_error_not_an_empty_file() {
    let zlib = format!(r#"{},{{"kind":"codec","codec":"zlib"}}"#, ctr());
    let dir = tempfile::tempdir().unwrap();
    let good = [key("entry", &zlib, RIGHT)];
    let (sah, _) = empty_client(dir.path(), &good);
    save(&sah, &[add(b"a.txt", &text(900))], &good);
    let pack =
        ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[key("entry", &zlib, WRONG)])
            .unwrap();
    let why = pack.read_entry(0).unwrap_err().to_string();
    assert!(!why.is_empty());
}

/// Reading asks for no proof: a wrong key under a recipe with no tag still opens, to bytes that are not the file's.
#[test]
fn an_open_to_read_needs_no_proof() {
    let dir = tempfile::tempdir().unwrap();
    let good = [key("entry", &ctr(), RIGHT)];
    let (sah, _) = empty_client(dir.path(), &good);
    save(&sah, &[add(b"a.txt", &text(900))], &good);
    let pack =
        ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &[key("entry", &ctr(), WRONG)])
            .unwrap();
    assert_ne!(entry(&pack, b"a.txt"), text(900));
}

/// Too little to tell: a client of evenly spread bytes, or of a few, under no tag, is refused even with its own key;
/// a tag settles it.
#[test]
fn files_that_show_nothing_refuse_a_save_unless_a_tag_checks() {
    for files in [[add(b"a.bin", &even(5000))], [add(b"a.txt", b"hello")]] {
        case("entry", &ctr(), &files, false);
        case("saf", &ctr(), &files, false);
        case("entry", &gcm(), &files, true);
    }
}

/// A keyed shuffle keeps every byte, so only media files' first bytes tell its key: of many sizes, not of a few.
#[test]
fn a_keyed_shuffle_is_proven_by_media_files_of_many_sizes() {
    let layers = format!(
        r#"{{"kind":"shuffle","block":64,"order":{{"kind":"keyed","hash":"sha256"}},"key":[{ROLE}]}}"#
    );
    let dds = |n: usize| -> Vec<Edit> {
        (0..n)
            .map(|i| {
                let bytes = [b"DDS ".to_vec(), text(4000 + 700 * i)].concat();
                add(format!("t{i}.dds").as_bytes(), &bytes)
            })
            .collect()
    };
    case("entry", &layers, &dds(12), true);
    case("entry", &layers, &dds(3), false);
}

/// Nothing to prove: a client with no files yet, and a recipe that takes no key file.
#[test]
fn a_new_client_and_a_recipe_without_a_key_need_no_proof() {
    let dir = tempfile::tempdir().unwrap();
    let wrong_or_right = [key("entry", &ctr(), WRONG)];
    let (sah, _) = empty_client(dir.path(), &wrong_or_right);
    try_save(&sah, &wrong_or_right).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let no_key = [key("entry", r#"{"kind":"reverse"}"#, RIGHT)];
    let (sah, _) = empty_client(dir.path(), &no_key);
    save(&sah, &[add(b"a.bin", &even(40))], &no_key);
    try_save(&sah, &no_key).unwrap();
}

fn script(source: &str) -> String {
    format!(
        r#"{{"kind":"script","source":{}}}"#,
        serde_json::to_string(source).unwrap()
    )
}

/// A script that takes no key, after the keyed layers, can write readable bytes whatever they opened to: what it
/// gives is no proof, nor is it of the right key. A tag under it still is.
#[test]
fn a_keyless_script_after_the_keyed_layers_proves_nothing() {
    let marked = script(
        "fn decode(level) { let m = archive_bytes(0, 2); if get(m, 0) == 77 && get(m, 1) == 75 { output(archive_bytes(2, archive_len() - 2)); } else { output(bytes(archive_len() - 2)); } }\nfn encode(level) { output(bytes(\"MK\") + input_bytes(0, input_len())); }",
    );
    let files = [add(b"a.txt", &text(900)), add(b"b.txt", &text(470))];
    for target in ["entry", "saf"] {
        case(target, &format!("{},{marked}", ctr()), &files, false);
        case(target, &format!("{},{marked}", gcm()), &files, true);
    }
}

/// A script before an entry's keyed layers is not run again for the proof, so only a tag proves such a recipe; over a
/// whole data.saf its bytes are at hand, and the files prove the key as they do without it.
#[test]
fn a_keyless_script_before_the_keyed_layers_is_not_run_again() {
    let same = script(
        "fn decode(level) { output(archive_bytes(0, archive_len())); }\nfn encode(level) { output(input_bytes(0, input_len())); }",
    );
    let files = [add(b"a.txt", &text(900)), add(b"b.txt", &text(470))];
    case("entry", &format!("{same},{}", ctr()), &files, false);
    case("entry", &format!("{same},{}", gcm()), &files, true);
    case("saf", &format!("{same},{}", ctr()), &files, true);
}

/// The proof reads again only where the opened bytes may show something: evenly spread ones cost nothing, so a
/// readable file after any number of them still proves the key. What it does read again is bounded.
#[test]
fn the_proofs_own_reading_is_spent_on_telling_files_only_and_bounded() {
    let index = crate::sah::build::empty(false);
    let keys = [key("saf", &ctr(), RIGHT)];
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    let (packed, told) = (even(9000), text(9000));
    crypt.write(&raw, 0, &packed).unwrap();
    crypt.write(&raw, 9000, &told).unwrap();
    let at = |path, offset| EntryAt {
        path,
        offset,
        size: 9000,
        index: 0,
        time: None,
    };
    let mut proof = crypt.proof();
    for _ in 0..50 {
        proof
            .saw(&raw, &at(b"a.bin", 0), 0, None, &packed, false)
            .unwrap();
    }
    assert_eq!(proof.left, READ_AGAIN, "nothing was read again");
    proof
        .saw(&raw, &at(b"b.txt", 9000), 0, None, &told, false)
        .unwrap();
    assert_eq!(proof.left, READ_AGAIN - 9000);
    proof.check().unwrap();

    let mut spent = crypt.proof();
    spent.left = 8999;
    spent
        .saw(&raw, &at(b"b.txt", 9000), 0, None, &told, false)
        .unwrap();
    assert!(spent.check().is_err(), "past the bound it reads no more");
}

/// `n` evenly spread bytes under a WAV header.
fn wav(n: usize) -> Edit {
    let body = even(n);
    let bytes = [b"RIFF", &(n as u32 + 4).to_le_bytes()[..], b"WAVE", &body].concat();
    add(format!("w{n}.wav").as_bytes(), &bytes)
}

/// A client of packed files alone: one media file's whole signature, 8 bytes of it, through a cipher proves the key.
/// Not where the recipe leaves those bytes plain, nor where most such files do not open to theirs.
#[test]
fn one_media_files_signature_through_a_cipher_proves_the_key() {
    let xor = format!(r#"{{"kind":"bytewise","scheme":{{"kind":"xor"}},"key":[{ROLE}]}}"#);
    let packed = [
        wav(3000),
        add(b"a.bin", &even(4096)),
        add(b"t.dds", &even(16)),
    ];
    for layers in [&ctr(), &xor] {
        case("entry", layers, &packed, true);
        case("saf", layers, &packed, true);
    }
    let past_it = format!(
        r#"{{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":8}}}},"layers":[{}]}}"#,
        cipher(r#""mode":"ctr","header":0,"iv":{"kind":"zero"}"#)
    );
    case("entry", &past_it, &[wav(3000)], false);
    let odd = |n: &[u8], at: usize| add(n, &even(9000)[at..at + 3000]);
    let files = [wav(3000), odd(b"x.wav", 3000), odd(b"y.wav", 6000)];
    case("entry", &ctr(), &files, false);
    // 3 of 4 right: a recipe right for some files only would seal the next under what is wrong for it.
    // Each with bytes of its own: the same ones over again would show as uneven.
    let packed = even(13_000);
    let sound = |i: usize| {
        let body = &packed[i * 3000..][..3000];
        let bytes = [b"RIFF", &3004u32.to_le_bytes()[..], b"WAVE", body].concat();
        add(format!("w{i}.wav").as_bytes(), &bytes)
    };
    let odd = add(b"x.wav", &packed[9000..12_000]);
    let files = [sound(0), sound(1), sound(2), odd];
    case("entry", &ctr(), &files, false);
    case("saf", &ctr(), &files, false);
    case("entry", &ctr(), &files[..3], true);
}

/// A codec that checks what it decodes, after ciphers over all the bytes, opens under their own keys only.
#[test]
fn a_codecs_own_check_after_the_ciphers_proves_the_key() {
    for codec in [r#""zlib""#, r#"{"codec":"gzip"}"#, r#"{"codec":"xz"}"#] {
        let layers = format!(r#"{},{{"kind":"codec","codec":{codec}}}"#, ctr());
        case("entry", &layers, &[add(b"a.bin", &even(5000))], true);
        case("saf", &layers, &[add(b"a.bin", &even(5000))], true);
    }
    // Raw deflate checks nothing, and a cipher over some of the bytes may miss them.
    let deflate = format!(r#"{},{{"kind":"codec","codec":"deflate"}}"#, ctr());
    let some = format!(
        r#"{{"kind":"partial","ranges":{{"kind":"from","pos":{{"at":8}}}},"layers":[{}]}},{{"kind":"codec","codec":"zlib"}}"#,
        cipher(r#""mode":"ctr","header":0,"iv":{"kind":"zero"}"#)
    );
    for layers in [deflate, some] {
        case("entry", &layers, &[add(b"a.bin", &even(5000))], false);
    }
}

/// A script between the cipher and the codec can hand the codec a good stream whatever the cipher gave it, so the
/// codec's check is then no proof of the key.
#[test]
fn a_codecs_check_after_a_keyless_script_proves_nothing() {
    // What is no zlib stream becomes an empty one of 5 stored bytes: every key opens every entry.
    let mend = script(
        "fn decode(level) { if get(archive_bytes(0, 1), 0) == 120 { output(archive_bytes(0, archive_len())); } else { output(from_hex(\"7801010500faff68656c6c6f062c0215\")); } }\nfn encode(level) { output(input_bytes(0, input_len())); }",
    );
    let layers = format!(r#"{},{mend},{{"kind":"codec","codec":"zlib"}}"#, ctr());
    let files = [add(b"a.txt", &text(900)), add(b"b.txt", &text(470))];
    case("entry", &layers, &files, false);
}

/// A codec's stated size of 0 stands with no stream after it: nothing was checked, so what a later script writes in
/// its place is no proof.
#[test]
fn a_stated_size_of_zero_proves_nothing() {
    let fill = script(
        "fn decode(level) { if archive_len() == 0 { output(bytes(\"readable text in place of nothing\")); } else { output(archive_bytes(0, archive_len())); } }\nfn encode(level) { output(input_bytes(0, input_len())); }",
    );
    let sized = format!(
        r#"{},{{"kind":"codec","codec":"zlib","size":{{"width":8}}}}"#,
        ctr()
    );
    let dir = tempfile::tempdir().unwrap();
    // Entries whose bytes open to a size of 0 alone.
    let zeros = [key("entry", &ctr(), RIGHT)];
    let (sah, _) = empty_client(dir.path(), &zeros);
    save(
        &sah,
        &[add(b"a.txt", &[0; 8]), add(b"b.txt", &[0; 8])],
        &zeros,
    );
    let before = state(dir.path());
    for layers in [sized.clone(), format!("{sized},{fill}")] {
        let why = try_save(&sah, &[key("entry", &layers, RIGHT)]).unwrap_err();
        assert!(why.contains("the key is not confirmed"), "{layers}: {why}");
        assert_eq!(state(dir.path()), before);
    }
    // A stream that was there to check still proves it.
    case("entry", &sized, &[add(b"a.bin", &even(5000))], true);
}
