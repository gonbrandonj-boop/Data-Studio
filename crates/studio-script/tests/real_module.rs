//! A real decryptor built by rustc for `wasm32-unknown-unknown` (`tests/fixtures/real-module`: AES-128-CTR, then
//! zlib inflate) must pass the module caps and decode byte-exact under the default limits, in both its optimised
//! build and its large unoptimised one (with debug info).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;
use std::time::Instant;

use aes::cipher::{KeyIvInit, StreamCipher};
use common::Rng;
use studio_script::wasm::{MAX_CODE_BYTES, MAX_MODULE_BYTES};
use studio_script::{Code, Inputs, Level, Limits, Output, ParamValue};

const RELEASE: &[u8] = include_bytes!("fixtures/real-module-release.wasm");
const BIG: &[u8] = include_bytes!("fixtures/real-module-big.wasm");
const KEY: [u8; 16] = *b"0123456789abcdef";
const IV: [u8; 16] = *b"fedcba9876543210";

/// `size` bytes of text-like data that compress about 4:1, zlib-compressed and then AES-128-CTR encrypted.
fn archive(size: usize) -> (Vec<u8>, Vec<u8>) {
    let mut rng = Rng(7);
    let words: Vec<Vec<u8>> = (0..512)
        .map(|_| {
            let n = 3 + rng.below(9) as usize;
            rng.bytes(n)
        })
        .collect();
    let mut plain = Vec::with_capacity(size);
    while plain.len() < size {
        plain.extend_from_slice(&words[rng.below(words.len() as u64) as usize]);
        plain.push(b' ');
    }
    let mut stored = miniz_oxide::deflate::compress_to_vec_zlib(&plain, 6);
    ctr::Ctr128BE::<aes::Aes128>::new_from_slices(&KEY, &IV)
        .unwrap()
        .apply_keystream(&mut stored);
    (plain, stored)
}

#[test]
fn a_real_rust_decryptor_passes_the_caps_and_decodes_exactly() {
    let keys = [("main".to_string(), &KEY[..])];
    let params = BTreeMap::from([("iv".to_string(), ParamValue::Bytes(IV.to_vec()))]);
    // Unoptimised wasm, interpreted by a debug build of wasmi, is slow: smaller archives there.
    let scale = if cfg!(debug_assertions) { 64 } else { 1 };
    for (name, module, size) in [("release", RELEASE, 4 << 20), ("big", BIG, 1 << 20)] {
        let (plain, stored) = archive(size / scale);
        assert!(
            module.len() < MAX_MODULE_BYTES / 2,
            "{name}: {}",
            module.len()
        );
        common::check(Code::Wasm(module)).unwrap();
        let mut inputs = Inputs::new(&stored, Level::Sah);
        inputs.keys = &keys;
        inputs.params = &params;
        let start = Instant::now();
        let out = common::decode(Code::Wasm(module), &inputs, &Limits::default(), None)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let Output::Bytes(out) = out else {
            panic!("{name}: no bytes")
        };
        assert!(out[..] == plain[..], "{name}: the output differs");
        eprintln!(
            "{name}: {} bytes, {} of archive, decoded in {:?}",
            module.len(),
            stored.len(),
            start.elapsed()
        );
    }
    // The big build is larger than the code cap, but nearly all of it is debug info, which costs nothing to compile
    // (its code section is 163 KiB; the release build's is 52 KiB).
    assert!(
        BIG.len() > MAX_CODE_BYTES,
        "the big build should carry its debug info"
    );
}
