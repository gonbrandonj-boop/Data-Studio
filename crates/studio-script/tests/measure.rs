//! Measures the fuel and time of simple work, to size the defaults. Run with
//! `cargo test --release --test measure -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Instant;

use common::*;
use studio_script::{Code, Inputs, Level, Limits, ScriptError};

/// Per-byte xor in Rhai (no helper), the worst case for script-written crypto.
const RHAI_BYTE_LOOP: &str = r#"fn decode(level) {
    let k = key(0); let kl = len(k);
    let off = 0;
    while off < archive_len() {
        let b = archive_bytes(off, 16384);
        for i in 0..len(b) { set(b, i, get(b, i) ^ get(k, (off + i) % kl)); }
        output(b);
        off += len(b);
    }
}"#;

fn run(code: Code<'_>, data: &[u8], fuel: u64) -> Result<(), ScriptError> {
    let keys = [("main".to_string(), &b"\x01\x02\x03\x04\x05\x06\x07"[..])];
    let mut inputs = Inputs::new(&data, Level::Sah);
    inputs.keys = &keys;
    decode(
        code,
        &inputs,
        &Limits {
            fuel,
            ..Limits::default()
        },
        None,
    )
    .map(|_| ())
}

/// The least fuel that does the job, to 1%.
fn least_fuel(code: Code<'_>, data: &[u8]) -> u64 {
    let (mut lo, mut hi) = (1u64, 1u64 << 40);
    while hi - lo > lo / 100 {
        let mid = lo + (hi - lo) / 2;
        if run(code, data, mid).is_ok() {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

#[test]
#[ignore = "measurement"]
fn fuel_and_time_per_mb() {
    let mb = vec![0xA5u8; 1 << 20];
    let wasm = xor_wasm();
    for (name, code) in [
        ("wasm xor", Code::Wasm(&wasm)),
        ("rhai xor helper", Code::Rhai(XOR_RHAI)),
        ("rhai byte loop", Code::Rhai(RHAI_BYTE_LOOP)),
    ] {
        let fuel = least_fuel(code, &mb);
        let start = Instant::now();
        run(code, &mb, Limits::default().fuel).unwrap();
        println!("{name}: {fuel} fuel per MiB, {:?} per MiB", start.elapsed());
    }
    let endless = wat(r#"(module (memory (export "memory") 1)
        (func (export "decode") (param i32) (result i32) (loop $l (br $l)) (i32.const 0)))"#);
    for (name, code) in [
        ("wasm", Code::Wasm(&endless)),
        ("rhai", Code::Rhai("fn decode(level) { loop { } }")),
    ] {
        let start = Instant::now();
        let e = run(code, b"", Limits::default().fuel).unwrap_err();
        println!(
            "{name} endless loop at default fuel: {e:?} after {:?}",
            start.elapsed()
        );
    }
}
