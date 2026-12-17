//! Layers over a whole data.saf that do not run from any byte (RC4 and the chained PCBC and IGE read from kept states;
//! a codec, text armor, a frame, a reversal, a shuffle, stealing and the rest run in memory): each opens to the exact
//! bytes of a file made here without the engine, or of a published vector, saves through the client's own save and
//! opens again, and never calls a changed byte or a wrong key verified.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use aes::cipher::{BlockCipherEncrypt, KeyInit};
use base64::Engine as _;

use super::*;
use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::sah::edit::{self, Edit};
use crate::sah::edit_tests::{AT, add, state};
use crate::sah::encryption::doc::RecipeDoc;
use crate::sah::saf_crypt_tests::{ROLE, empty_client, entry, save};
use crate::sah::saf_store::MemSaf;

/// The made-up key file: 32 letters.
fn role() -> Vec<u8> {
    (0..32u8).map(|i| b'a' + i % 26).collect()
}

fn key_with(layers: &str, role: Vec<u8>) -> SahKey {
    let d: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"saf","layers":[{layers}]}}"#
    ))
    .unwrap_or_else(|e| panic!("{e}: {layers}"));
    SahKey::with_recipe(d, vec![("key".into(), role)]).unwrap_or_else(|e| panic!("{e}: {layers}"))
}

fn key_of(layers: &str) -> SahKey {
    key_with(layers, role())
}

pub(super) fn cipher(recipe: &str) -> String {
    format!(r#"{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}"#)
}

fn text(n: usize) -> Vec<u8> {
    b"the plain bytes of a whole data.saf, line after line; "
        .iter()
        .copied()
        .cycle()
        .take(n)
        .collect()
}

/// `stored` as a data.saf under `keys`.
fn attached(keys: &[SahKey], stored: &[u8]) -> (MemSaf, Result<SafCrypt, String>) {
    let raw = MemSaf::default();
    raw.write_at(0, stored).unwrap();
    let crypt = SafCrypt::attach(&crate::sah::build::empty(false), keys, &raw);
    (raw, crypt.map(Option::unwrap))
}

/// A client saved, saved again and opened through `layers`: every file reads back. A wrong key opens nothing it calls
/// verified, and its save is refused with the client left as it was.
pub(super) fn saves_and_reopens(layers: &str) {
    let keys = vec![key_of(layers)];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    save(
        &sah,
        &[add(b"a.txt", &text(30_001)), add(b"b.txt", &text(77))],
        &keys,
    );
    save(
        &sah,
        &[Edit::Replace {
            entry: 1,
            bytes: b"replaced".to_vec(),
        }],
        &keys,
    );
    let pack = ClientArchive::from_sah_with_keys(&sah, |_, _| Ok(true), &keys)
        .unwrap_or_else(|e| panic!("{layers}: {e}"));
    assert_eq!(entry(&pack, b"a.txt"), text(30_001), "{layers}");
    assert_eq!(entry(&pack, b"b.txt"), b"replaced", "{layers}");
    drop(pack);
    if !layers.contains(r#""role""#) {
        return;
    }
    let wrong = [key_with(layers, vec![b'z'; 32])];
    let before = state(dir.path());
    let opened = sha256(&std::fs::read(&sah).unwrap());
    let refused = edit::apply_with_keys(
        &sah,
        None,
        &opened,
        &format!("{AT}9"),
        &[add(b"c.txt", b"under a wrong key")],
        &wrong,
    );
    assert!(refused.is_err(), "{layers}: saved under a wrong key");
    assert_eq!(state(dir.path()), before, "{layers}");
}

/// What a layer list stores for plain bytes, made without the engine.
type ByHand = fn(&[u8]) -> Vec<u8>;

fn aes_block(block: &[u8]) -> [u8; 16] {
    let aes = aes::Aes256::new_from_slice(&role()).unwrap();
    let mut b = aes::Block::try_from(block).unwrap();
    aes.encrypt_block(&mut b);
    b.into()
}

fn xored(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| x ^ y).collect()
}

/// The IV in the header of the files made here.
const IV: [u8; 32] = *b"an iv of 32 bytes, made up here!";

/// PCBC (`ige` false: each block xored with the plain and the stored block before it) or IGE, after its IV.
fn chained(plain: &[u8], ige: bool) -> Vec<u8> {
    let iv = &IV[..if ige { 32 } else { 16 }];
    let (mut c, mut p) = match ige {
        true => (iv[..16].to_vec(), iv[16..].to_vec()),
        false => (iv.to_vec(), vec![0; 16]),
    };
    let mut out = iv.to_vec();
    for block in plain.chunks(16) {
        let sealed = match ige {
            true => xored(&aes_block(&xored(block, &c)), &p),
            false => aes_block(&xored(&xored(block, &c), &p)).to_vec(),
        };
        out.extend(&sealed);
        (c, p) = (sealed, block.to_vec());
    }
    out
}

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s: Vec<u8> = (0..=255).collect();
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, usize::from(j));
    }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter()
        .map(|b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[usize::from(i)]);
            s.swap(usize::from(i), usize::from(j));
            b ^ s[usize::from(s[usize::from(i)].wrapping_add(s[usize::from(j)]))]
        })
        .collect()
}

/// ECB of whole blocks; a last short block `xor`ed with the encryption of the last stored block, or kept plain.
fn ecb_tail(plain: &[u8], xor: bool) -> Vec<u8> {
    let whole = plain.len() - plain.len() % 16;
    let mut out: Vec<u8> = plain[..whole].chunks(16).flat_map(aes_block).collect();
    let short = &plain[whole..];
    match xor {
        true => out.extend(xored(short, &aes_block(&out[whole - 16..]))),
        false => out.extend(short),
    }
    out
}

/// CBC with ciphertext stealing, CS3: the last two blocks always swapped, the last cut.
fn cbc_cs3(plain: &[u8]) -> Vec<u8> {
    let mut prev = IV[..16].to_vec();
    let mut blocks = Vec::new();
    for b in plain.chunks(16) {
        let mut b = b.to_vec();
        b.resize(16, 0);
        prev = aes_block(&xored(&b, &prev)).to_vec();
        blocks.push(prev.clone());
    }
    let last = blocks.len() - 1;
    blocks.swap(last - 1, last);
    let mut out = [&IV[..16], &blocks.concat()].concat();
    out.truncate(16 + plain.len());
    out
}

fn blocks_in(plain: &[u8], order: impl Fn(usize, usize) -> usize) -> Vec<u8> {
    let whole = plain.as_chunks::<512>().0;
    let mut out: Vec<u8> = (0..whole.len())
        .flat_map(|j| whole[order(j, whole.len())].to_vec())
        .collect();
    out.extend(&plain[whole.len() * 512..]);
    out
}

fn framed(plain: &[u8]) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(plain);
    let mut out = [b"SAF1", &(plain.len() as u32).to_le_bytes()[..], plain].concat();
    out.extend(crc.sum().to_le_bytes());
    out.resize(out.len().next_multiple_of(16), 0);
    out
}

fn zlibbed(plain: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(plain).unwrap();
    z.finish().unwrap()
}

fn hex_lines(plain: &[u8]) -> Vec<u8> {
    let text = hex::encode(plain);
    let lines: Vec<&[u8]> = text.as_bytes().chunks(64).collect();
    lines.join(&b'\n')
}

const FRAME: &str = r#"{"kind":"frame","head":[{"field":"magic","hex":"53414631"},{"field":"length","width":4}],"tail":[{"field":"digest","hash":"crc32","reverse":true}],"align":16}"#;

/// Each layer list with what it stores by hand, and whether it checks its bytes (a digest, a codec's checksum).
fn by_hand() -> Vec<(String, ByHand, bool)> {
    let shuffle =
        |order: &str| format!(r#"{{"kind":"shuffle","block":512,"order":{{"kind":{order}}}}}"#);
    vec![
        (
            cipher(
                r#"{"mode":"stream","stream":{"kind":"rc4"},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#,
            ),
            |p| rc4(&role(), p),
            false,
        ),
        (
            cipher(
                r#"{"mode":"pcbc","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#,
            ),
            |p| chained(p, false),
            false,
        ),
        (
            cipher(
                r#"{"mode":"ige","kdf":{"kind":"raw"},"header":32,"iv":{"kind":"at","pos":{"at":0}}}"#,
            ),
            |p| chained(p, true),
            false,
        ),
        (FRAME.into(), framed, true),
        (
            format!(
                r#"{{"kind":"minSize","min":1000,"layers":[{}]}}"#,
                cipher(
                    r#"{"mode":"stream","stream":{"kind":"rc4"},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#
                )
            ),
            |p| match p.len() < 1000 {
                true => p.to_vec(),
                false => rc4(&role(), p),
            },
            false,
        ),
        (
            cipher(
                r#"{"mode":"ecb","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"tail":"plain"}"#,
            ),
            |p| ecb_tail(p, false),
            false,
        ),
        (
            cipher(
                r#"{"mode":"ecb","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"},"tail":"xor"}"#,
            ),
            |p| ecb_tail(p, true),
            false,
        ),
        (r#"{"kind":"codec","codec":"zlib"}"#.into(), zlibbed, true),
        (
            r#"{"kind":"codec","codec":"zstd"}"#.into(),
            |p| zstd::encode_all(p, 3).unwrap(),
            false,
        ),
        (
            r#"{"kind":"codec","codec":"zlib","size":{"width":4}}"#.into(),
            |p| [&(p.len() as u32).to_le_bytes()[..], &zlibbed(p)].concat(),
            true,
        ),
        (
            r#"{"kind":"armor","text":{"kind":"base64"}}"#.into(),
            |p| {
                base64::engine::general_purpose::STANDARD
                    .encode(p)
                    .into_bytes()
            },
            false,
        ),
        (
            r#"{"kind":"armor","text":{"kind":"hex","line":64}}"#.into(),
            hex_lines,
            false,
        ),
        (
            r#"{"kind":"reverse"}"#.into(),
            |p| p.iter().rev().copied().collect(),
            false,
        ),
        (
            r#"{"kind":"reverse","bits":true}"#.into(),
            |p| p.iter().rev().map(|b| b.reverse_bits()).collect(),
            false,
        ),
        (
            shuffle(r#""reverse""#),
            |p| blocks_in(p, |j, n| n - 1 - j),
            false,
        ),
        (
            shuffle(r#""deal","ways":2"#),
            |p| {
                blocks_in(p, |j, n| match j < n.div_ceil(2) {
                    true => 2 * j,
                    false => 2 * (j - n.div_ceil(2)) + 1,
                })
            },
            false,
        ),
        (
            cipher(
                r#"{"mode":"cbcCs3","kdf":{"kind":"raw"},"header":16,"iv":{"kind":"at","pos":{"at":0}}}"#,
            ),
            cbc_cs3,
            false,
        ),
    ]
}

/// A file made without the engine opens to its exact plain bytes, from any byte; nothing is called verified that no
/// tag checks, and a changed byte is refused where the layer checks its bytes, else reads otherwise.
#[test]
fn each_layer_opens_a_file_made_without_the_engine() {
    for (layers, stored_of, checks) in by_hand() {
        let keys = [key_of(&layers)];
        // Whole blocks for the chained modes; a short last block or piece for the others.
        let whole_blocks = ["pcbc", "ige"].iter().any(|m| layers.contains(m));
        let plain = text(if whole_blocks { 40_000 } else { 40_007 });
        let stored = stored_of(&plain);
        let (raw, crypt) = attached(&keys, &stored);
        let crypt = crypt.unwrap_or_else(|e| panic!("{layers}: {e}"));
        assert_eq!(crypt.len(&raw), plain.len() as u64, "{layers}");
        for (pos, n) in [(0, plain.len()), (39_990, 10), (17, 1), (511, 4099)] {
            let got = crypt.read_stored(&raw, pos as u64, n as u64).unwrap();
            assert!(got == plain[pos..pos + n], "{layers} at {pos}");
        }
        assert!(crypt.read_stored(&raw, 39_999, 9).is_err(), "{layers}");
        assert_eq!(crypt.verification(), None, "{layers}");
        let mut changed = stored.clone();
        changed[stored.len() / 2] ^= 1;
        let (raw, crypt) = attached(&keys, &changed);
        match crypt {
            Err(_) => {}
            Ok(_) if checks => panic!("{layers}: a changed byte opened"),
            Ok(c) => {
                let same = c.read_stored(&raw, 0, c.len(&raw)).unwrap() == plain;
                assert!(!same && c.verification().is_none(), "{layers}");
            }
        }
    }
}

#[test]
fn each_layer_saves_and_opens_again() {
    for (layers, _, _) in by_hand() {
        saves_and_reopens(&layers);
    }
}

/// A layer that changes the length of the first bytes (a tag, padding, chunks) opens to the exact bytes, the rest as
/// they are, and a byte changed under a tag refuses the open; a save could not find the range again, so it is refused.
#[test]
fn a_layer_that_changes_its_ranges_length_opens_read_only() {
    use aes_gcm::aead::{Aead, KeyInit as _};
    let gcm = aes_gcm::Aes256Gcm::new_from_slice(&role()).unwrap();
    let seal = |nonce: [u8; 12], p: &[u8]| gcm.encrypt(&nonce.into(), p).unwrap();
    let plain = text(5000);
    let zero = r#""kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}"#;
    // Stored: 64 bytes of them sealed from 48 plain.
    let tagged = [seal([0; 12], &plain[..48]), plain[48..].to_vec()].concat();
    let mut prev = [0u8; 16];
    let padded: Vec<u8> = [&plain[..50], &[14u8; 14][..]]
        .concat()
        .chunks(16)
        .flat_map(|b| {
            prev = aes_block(&xored(b, &prev));
            prev
        })
        .collect();
    let padded = [padded, plain[50..].to_vec()].concat();
    // 300 stored bytes: two chunks of 134 plain bytes, each with its own tag and the nonce xored with its number.
    let mut second = [0u8; 12];
    second[11] = 1;
    let chunked = [
        seal([0; 12], &plain[..134]),
        seal(second, &plain[134..268]),
        plain[268..].to_vec(),
    ]
    .concat();
    let cases = [
        (
            64,
            format!(r#"{{"mode":"gcm",{zero},"tag":{{"at":16,"fromEnd":true}},"trailer":16}}"#),
            tagged,
            true,
        ),
        (
            64,
            format!(r#"{{"mode":"cbc",{zero},"padded":true}}"#),
            padded,
            false,
        ),
        (
            300,
            format!(r#"{{"mode":"gcm",{zero},"chunk":{{"size":134,"nonce":"xorBe"}}}}"#),
            chunked,
            true,
        ),
    ];
    for (len, recipe, stored, checks) in cases {
        let layers = format!(
            r#"{{"kind":"partial","ranges":{{"kind":"first","len":{len}}},"layers":[{}]}}"#,
            cipher(&recipe)
        );
        let keys = [key_of(&layers)];
        let (raw, crypt) = attached(&keys, &stored);
        let crypt = crypt.unwrap_or_else(|e| panic!("{recipe}: {e}"));
        assert_eq!(crypt.len(&raw), 5000, "{recipe}");
        assert!(
            crypt.read_stored(&raw, 0, 5000).unwrap() == plain,
            "{recipe}"
        );
        let why = crypt.read_only_reason().unwrap();
        assert!(why.contains("length of its ranges"), "{why}");
        if checks {
            let mut changed = stored;
            changed[20] ^= 1;
            assert!(attached(&keys, &changed).1.is_err(), "{recipe}");
        }
    }
}

/// Bytes shorter than `minSize` are stored as they are.
#[test]
fn bytes_shorter_than_min_size_stay_as_they_are() {
    let (layers, stored_of, _) = by_hand().swap_remove(4);
    let (raw, crypt) = attached(&[key_of(&layers)], &stored_of(&text(999)));
    assert_eq!(crypt.unwrap().read_stored(&raw, 0, 999).unwrap(), text(999));
}

/// `stored` (hex) opens to `plain` (hex) under the key `key` (hex) and the recipe `recipe`.
fn vector(recipe: &str, key: &str, stored: &str, plain: &str) {
    let d: RecipeDoc = serde_json::from_str(&format!(
        r#"{{"format":"sah-recipe","version":1,"target":"saf","roles":[{{"name":"key","form":{{"kind":"hex"}}}}],"layers":[{{"kind":"cipher","recipe":{recipe},"key":[{ROLE}]}}]}}"#
    ))
    .unwrap();
    let key = SahKey::with_recipe(d, vec![("key".into(), key.as_bytes().to_vec())]).unwrap();
    let (raw, crypt) = attached(&[key], &hex::decode(stored).unwrap());
    let crypt = crypt.unwrap();
    let want = hex::decode(plain).unwrap();
    let from = crypt.len(&raw) - want.len() as u64;
    assert_eq!(
        hex::encode(crypt.read_stored(&raw, from, want.len() as u64).unwrap()),
        plain,
        "{recipe}"
    );
}

/// Published vectors through a whole data.saf: RC4's keystream at 4096 (RFC 6229, the 40-bit key), PCBC (libdes'
/// destest), IGE (OpenSSL's igetest) and AES-CBC-CS3 (RFC 3962, appendix B).
#[test]
fn published_vectors_open() {
    vector(
        r#"{"mode":"stream","stream":{"kind":"rc4"},"kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#,
        "0102030405",
        &"00".repeat(4096 + 16),
        "ff25b58995996707e51fbdf08b34d875",
    );
    vector(
        r#"{"mode":"pcbc","cipher":{"cipher":"des"},"kdf":{"kind":"raw"},"header":8,"iv":{"kind":"at","pos":{"at":0}}}"#,
        "0123456789abcdef",
        "fedcba9876543210ccd173ffab2039f46decb470a0e56b15aea6bf61ed7d9c9ff717463b8ab3cc88",
        &hex::encode(b"7654321 Now is the time for \0\0\0\0"),
    );
    vector(
        r#"{"mode":"ige","kdf":{"kind":"raw"},"header":32,"iv":{"kind":"at","pos":{"at":0}}}"#,
        "000102030405060708090a0b0c0d0e0f",
        "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f1a8519a6557be652e9da8e43da4ef4453cf456b4ca488aa383c79c98b34797cb",
        &"00".repeat(32),
    );
    vector(
        r#"{"mode":"cbcCs3","kdf":{"kind":"raw"},"header":0,"iv":{"kind":"zero"}}"#,
        "636869636b656e207465726979616b69",
        "c6353568f2bf8cb4d8a580362da7ff7f97",
        &hex::encode(b"I would like the "),
    );
}

/// RC4, PCBC and IGE read across and between the states kept every mebibyte, far first, then near, then on.
#[test]
fn reads_across_kept_states_give_the_exact_bytes() {
    let plain = text(3 * PIECE + 4096);
    for (layers, stored_of, _) in by_hand().into_iter().take(3) {
        let (raw, crypt) = attached(&[key_of(&layers)], &stored_of(&plain));
        let crypt = crypt.unwrap();
        for pos in [
            3 * PIECE - 5,
            PIECE - 33,
            PIECE,
            2 * PIECE + 7,
            2 * PIECE + 107,
            0,
        ] {
            let got = crypt.read_stored(&raw, pos as u64, 100).unwrap();
            assert!(got == plain[pos..pos + 100], "{layers} at {pos}");
        }
        let all = crypt.read_stored(&raw, 0, plain.len() as u64).unwrap();
        assert!(all == plain, "{layers}");
    }
}

/// A store of zeros of any length, holding none.
struct Zeros(u64);

impl Store for Zeros {
    fn len(&self) -> u64 {
        self.0
    }
    fn read_at(&self, _: u64, buf: &mut [u8]) -> std::io::Result<()> {
        buf.fill(0);
        Ok(())
    }
    fn write_at(&self, _: u64, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::Error::other("read only"))
    }
}

/// A layer run in memory says how much it takes: 64 MiB stored when it opens, 32 MiB plain when it opens or saves.
#[test]
fn layers_in_memory_refuse_more_than_their_caps_in_words() {
    let index = crate::sah::build::empty(false);
    let keys = [key_of(r#"{"kind":"reverse"}"#)];
    let over = Zeros((64 << 20) + 1);
    let why = SafCrypt::attach(&index, &keys, &over).unwrap_err();
    assert!(
        why.contains("in memory, at most 64 MiB") && why.contains("reversal"),
        "{why}"
    );
    let raw = MemSaf::default();
    let crypt = SafCrypt::create(&index, &keys, &raw).unwrap().unwrap();
    let mebibyte = vec![7u8; PIECE];
    for i in 0..32 {
        crypt.write(&raw, i * PIECE as u64, &mebibyte).unwrap();
    }
    crypt.write(&raw, 32 * PIECE as u64, b"!").unwrap();
    let why = crypt.flush(&raw).unwrap_err();
    assert!(why.contains("in memory, at most 32 MiB"), "{why}");
    assert_eq!(raw.len(), 0, "nothing was written");
}
