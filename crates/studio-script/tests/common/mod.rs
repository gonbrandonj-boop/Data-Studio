#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;

use studio_script::{Code, Inputs, Isolation, Level, Limits, Output, ReadAt, ScriptError};

/// These tests are of the sandbox itself, so they ask for it without the jail, unless the test has set another.
fn in_process() {
    if studio_script::isolation().is_none() {
        studio_script::set_isolation(Isolation::InProcess);
    }
}

pub fn decode(
    code: Code<'_>,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: Option<&mut dyn Write>,
) -> Result<Output, ScriptError> {
    in_process();
    studio_script::decode(code, inputs, limits, sink)
}

pub fn encode(code: Code<'_>, inputs: &Inputs<'_>, limits: &Limits) -> Result<Output, ScriptError> {
    in_process();
    studio_script::encode(code, inputs, limits)
}

pub fn has_encode(code: Code<'_>) -> Result<bool, ScriptError> {
    in_process();
    studio_script::has_encode(code)
}

pub fn check(code: Code<'_>) -> Result<(), ScriptError> {
    in_process();
    studio_script::check(code)
}

/// A large archive that makes its bytes on the fly: byte `i` is [`gen_byte`]`(i)`.
pub struct Synthetic(pub u64);

pub fn gen_byte(i: u64) -> u8 {
    (i ^ (i >> 8) ^ (i >> 29)).wrapping_mul(31) as u8
}

impl ReadAt for Synthetic {
    fn len(&self) -> u64 {
        self.0
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.saturating_sub(offset).min(buf.len() as u64) as usize;
        for (j, b) in buf[..n].iter_mut().enumerate() {
            *b = gen_byte(offset + j as u64);
        }
        Ok(n)
    }
}

pub fn wat(text: &str) -> Vec<u8> {
    wat::parse_str(text).expect("test WAT parses")
}

pub fn bytes(out: Output) -> Vec<u8> {
    match out {
        Output::Bytes(b) => b.to_vec(),
        other => panic!("expected bytes, got {other:?}"),
    }
}

pub fn run_decode(
    code: Code<'_>,
    archive: &[u8],
    keys: &[(String, &[u8])],
) -> Result<Output, ScriptError> {
    let mut inputs = Inputs::new(&archive, Level::Sah);
    inputs.keys = keys;
    decode(code, &inputs, &Limits::default(), None)
}

/// Runs `decode` with `limits` on a small archive, no keys.
pub fn run_limited(code: Code<'_>, limits: &Limits) -> Result<Output, ScriptError> {
    let archive: &[u8] = b"archive bytes";
    let keys = [("main".to_string(), &b"\x11\x22\x33\x44\x55"[..])];
    let mut inputs = Inputs::new(&archive, Level::Sah);
    inputs.keys = &keys;
    decode(code, &inputs, limits, None)
}

pub fn run_default(code: Code<'_>) -> Result<Output, ScriptError> {
    run_limited(code, &Limits::default())
}

/// The import line of a `studio` function in WAT.
pub const IMPORTS: &str = r#"
  (import "studio" "archive_len" (func $alen (result i64)))
  (import "studio" "archive_read" (func $aread (param i64 i32 i32) (result i32)))
  (import "studio" "input_read" (func $iread (param i64 i32 i32) (result i32)))
  (import "studio" "key_read" (func $kread (param i32 i32 i32) (result i32)))
  (import "studio" "output_write" (func $out (param i32 i32) (result i32)))
  (import "studio" "entry_add" (func $entry (param i32 i32 i32 i32) (result i32)))
  (import "studio" "fail" (func $fail (param i32 i32)))
"#;

/// A module whose `decode`/`encode` xor the archive/plaintext with key 0, 64 KiB at a time.
pub fn xor_wasm() -> Vec<u8> {
    wat(&format!(
        r#"(module {IMPORTS}
  (memory (export "memory") 2)
  (global $k (mut i32) (i32.const 0))
  (func $pump (param $enc i32) (result i32)
    (local $off i64) (local $n i32) (local $i i32) (local $klen i32)
    (local.set $klen (call $kread (i32.const 0) (i32.const 0) (i32.const 256)))
    (if (i32.le_s (local.get $klen) (i32.const 0)) (then (return (i32.const 1))))
    (if (i32.gt_s (local.get $klen) (i32.const 256)) (then (return (i32.const 2))))
    (block $done (loop $chunk
      (local.set $n (if (result i32) (local.get $enc)
        (then (call $iread (local.get $off) (i32.const 1024) (i32.const 65536)))
        (else (call $aread (local.get $off) (i32.const 1024) (i32.const 65536)))))
      (br_if $done (i32.le_s (local.get $n) (i32.const 0)))
      (local.set $i (i32.const 0))
      (block $x (loop $byte
        (br_if $x (i32.ge_u (local.get $i) (local.get $n)))
        (i32.store8 offset=1024 (local.get $i)
          (i32.xor (i32.load8_u offset=1024 (local.get $i)) (i32.load8_u (global.get $k))))
        (global.set $k (i32.rem_u (i32.add (global.get $k) (i32.const 1)) (local.get $klen)))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $byte)))
      (drop (call $out (i32.const 1024) (local.get $n)))
      (local.set $off (i64.add (local.get $off) (i64.extend_i32_u (local.get $n))))
      (br $chunk)))
    (i32.const 0))
  (func (export "decode") (param i32) (result i32) (call $pump (i32.const 0)))
  (func (export "encode") (param i32) (result i32) (call $pump (i32.const 1))))"#
    ))
}

/// The same in Rhai, 64 KiB at a time through `Bytes`.
pub const XOR_RHAI: &str = r#"
fn pump(enc) {
    let k = key(0);
    let chunk = 65536 - 65536 % len(k);
    let total = if enc { input_len() } else { archive_len() };
    let off = 0;
    while off < total {
        let b = if enc { input_bytes(off, chunk) } else { archive_bytes(off, chunk) };
        xor(b, k);
        output(b);
        off += len(b);
    }
}
fn decode(level) { pump(false) }
fn encode(level) { pump(true) }
"#;

pub fn xor_ref(data: &[u8], key: &[u8]) -> Vec<u8> {
    data.iter()
        .zip(key.iter().cycle())
        .map(|(d, k)| d ^ k)
        .collect()
}

/// A small deterministic PRNG (xorshift64*).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    pub fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }

    /// Up to `max` random bytes.
    pub fn some_bytes(&mut self, max: u64) -> Vec<u8> {
        let n = self.below(max) as usize;
        self.bytes(n)
    }
}
