//! Random modules and sources: no panic, whatever they are.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use studio_script::{Code, Limits};

const SMALL: Limits = Limits {
    fuel: 1_000_000,
    max_memory: 1 << 20,
    max_output: 1 << 20,
    max_buffered: 1 << 20,
    max_entries: 16,
    rhai_backstop: std::time::Duration::from_secs(10),
};

/// Debug builds run a tenth of the cases (the interpreters are ~50x slower there).
fn scaled(n: usize) -> usize {
    if cfg!(debug_assertions) { n / 10 } else { n }
}

fn wasm_cases(rng: &mut Rng, n: usize) {
    let base = xor_wasm();
    for i in 0..n {
        let m = match i % 3 {
            // Pure noise, some of it behind a valid header so the parser gets further.
            0 => rng.some_bytes(256),
            1 => {
                let mut m = b"\0asm\x01\0\0\0".to_vec();
                m.extend(rng.some_bytes(256));
                m
            }
            // A valid module with a few bytes flipped.
            _ => {
                let mut m = base.clone();
                for _ in 0..1 + rng.below(4) {
                    let at = rng.below(m.len() as u64) as usize;
                    m[at] = rng.next() as u8;
                }
                m
            }
        };
        let _ = check(Code::Wasm(&m));
        let _ = run_limited(Code::Wasm(&m), &SMALL);
    }
}

const TOKENS: &[&str] = &[
    "fn",
    "decode",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    "level",
    "let",
    "x",
    "=",
    "+",
    "*",
    "-",
    "/",
    "%",
    "<<",
    ">>",
    "^",
    "loop",
    "while",
    "if",
    "else",
    "return",
    "throw",
    "try",
    "catch",
    ";",
    ",",
    "0",
    "1",
    "-1",
    "9223372036854775807",
    "\"s\"",
    "blob",
    "archive_read",
    "archive_len",
    "output",
    "add_entry",
    "key",
    "fail",
    ".",
    "len",
    "pad",
    "xor",
    "get_u32_le",
    "set_u64_be",
    "rotl32",
    "#{",
    "}",
    "..",
    "in",
    "for",
    "`${",
    "Fn",
    "call",
    "this",
    "switch",
    "=>",
    "?",
    "!",
    "&&",
    "||",
    "eval",
    "import",
    "print",
    "\n",
];

fn rhai_source(rng: &mut Rng) -> String {
    let mut s = String::from("fn decode(level) { ");
    for _ in 0..rng.below(40) {
        s.push_str(TOKENS[rng.below(TOKENS.len() as u64) as usize]);
        s.push(' ');
    }
    if rng.below(2) == 0 {
        s.push('}');
    }
    s
}

#[test]
fn random_modules_never_panic() {
    wasm_cases(&mut Rng(0x5EED_0001), scaled(6000));
}

#[test]
fn random_rhai_never_panics() {
    let mut rng = Rng(0x5EED_0002);
    for _ in 0..scaled(1500) {
        let src = rhai_source(&mut rng);
        let _ = check(Code::Rhai(&src));
        let _ = run_limited(Code::Rhai(&src), &SMALL);
        let noise = String::from_utf8_lossy(&rng.some_bytes(200)).into_owned();
        let _ = run_limited(Code::Rhai(&noise), &SMALL);
    }
}

#[test]
#[ignore = "long fuzz run"]
fn long_random_runs_never_panic() {
    wasm_cases(&mut Rng(0x5EED_1001), 50_000);
    let mut rng = Rng(0x5EED_1002);
    for _ in 0..10_000 {
        let src = rhai_source(&mut rng);
        let _ = run_limited(Code::Rhai(&src), &SMALL);
    }
}
