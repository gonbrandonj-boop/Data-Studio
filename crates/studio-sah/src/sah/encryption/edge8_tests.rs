//! Regressions from a search that failed one time in 256: the tag after an index's own zeros may decrypt to a zero too,
//! which the search took for one more byte of the index.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cipher::{self, Cipher, NONCE, TAG};
use super::recipe::{Chunk, Step};
use super::testing::{filler, recipe};
use super::{Iv, Mode, Pos, Recipe, SahKey};
use crate::sah::{Folder, Protection, Sah, SahFile};

const KEY: [u8; 32] = [7; 32];
const CHUNK: usize = 512 - NONCE - TAG;

/// An index of `files` files, with `zeros` zero bytes of its own after its free list.
fn index(files: u32, zeros: usize) -> Sah {
    Sah {
        version: 0,
        reserved: [0; 40],
        root: Folder {
            name: b"data".to_vec(),
            files: (0..files)
                .map(|i| SahFile {
                    name: format!("{i:03}.txt").into_bytes(),
                    offset: u64::from(i) * 3,
                    size: 3,
                    kept: 0,
                })
                .collect(),
            folders: Vec::new(),
        },
        tail: vec![0; 8 + zeros],
        keyed: None,
        protection: None,
    }
}

/// `plain` sealed, and its nonce: the first, counted up from zero, whose tag's first `fakes` bytes decrypt to zeros as
/// though they were data.
fn sealed(plain: &[u8], fakes: usize) -> ([u8; NONCE], Vec<u8>) {
    let cipher = Cipher::new(&KEY).unwrap();
    let mut longer = plain.to_vec();
    longer.resize(plain.len() + fakes, 0);
    (0u32..)
        .find_map(|n| {
            let mut nonce = [0x5A; NONCE];
            nonce[..4].copy_from_slice(&n.to_le_bytes());
            let mut ct = cipher::aead_crypt(&cipher, Mode::Gcm, &nonce, &longer);
            let fake = ct.split_off(plain.len());
            let tag = cipher::gcm_tag(&cipher, &nonce, &[], &ct);
            (tag[..fakes] == fake[..]).then(|| (nonce, [&ct[..], &tag].concat()))
        })
        .unwrap()
}

/// Each chunk's nonce stored before it, its tag after it; only the last chunk's tag looks like more zeros.
fn chunked(plain: &[u8], fakes: usize, trailer: usize) -> (Recipe, Vec<u8>) {
    let mut file = filler(4, 11);
    let last = plain.len().div_ceil(CHUNK) - 1;
    for (k, piece) in plain.chunks(CHUNK).enumerate() {
        let (nonce, body) = sealed(piece, if k == last { fakes } else { 0 });
        file.extend(nonce);
        file.extend(body);
    }
    file.extend(filler(trailer, 201));
    let stated = recipe(Mode::Gcm, |r| {
        r.header = 4;
        r.iv = Iv::Zero;
        r.trailer = trailer;
        r.chunk = Some(Chunk::new(CHUNK, Step::Stored));
    });
    (stated, file)
}

/// The nonce, the data in one piece, its tag.
fn whole(plain: &[u8], fakes: usize, trailer: usize) -> (Recipe, Vec<u8>) {
    let (nonce, body) = sealed(plain, fakes);
    let file = [&nonce[..], &body, &filler(trailer, 201)].concat();
    let stated = recipe(Mode::Gcm, |r| {
        r.header = NONCE;
        r.iv = Iv::At { pos: Pos::start(0) };
        r.trailer = TAG + trailer;
        r.tag = Some(Pos::end(TAG + trailer));
    });
    (stated, file)
}

#[test]
fn a_tag_that_decrypts_to_zeros_is_not_taken_for_the_index() {
    // The tree in the first chunk, alone or with chunks of zeros after it; then in several chunks.
    for (files, zeros) in [(1, 2), (1, 40), (1, 1000), (100, 1000)] {
        let plain = index(files, zeros).to_bytes().unwrap();
        for fakes in 0..=2 {
            for trailer in [0, 20] {
                for (stated, file) in [
                    chunked(&plain, fakes, trailer),
                    whole(&plain, fakes, trailer),
                ] {
                    let what = format!("{files} {zeros} {fakes} {trailer} {:?}", stated.chunk);
                    let key = SahKey::from_bytes(KEY.to_vec()).unwrap();
                    let sah = Sah::parse_with_keys(&file, &[key])
                        .unwrap_or_else(|e| panic!("{what}: {e}"));
                    let Some(Protection::Encrypted(e)) = &sah.protection else {
                        panic!("{what}")
                    };
                    assert_eq!(&e.plain(&file).unwrap()[..], &plain[..], "{what}");
                    assert_eq!(e.unsure(), 0, "{what}");
                    if zeros == 1000 {
                        assert_eq!(e.recipe, stated, "{what}");
                    }
                    let written = sah.to_bytes().unwrap();
                    assert_eq!(written.len(), file.len(), "{what}");
                    assert_eq!(sah.reparse(&written).unwrap(), sah, "{what}");
                }
            }
        }
    }
}
