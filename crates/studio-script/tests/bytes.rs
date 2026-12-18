//! `Bytes`: whole SAH levels and streamed SAF pieces in Rhai, within the byte budget; host cipher primitives.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use aes::cipher::{KeyIvInit, StreamCipher, StreamCipherSeek};
use common::*;
use studio_script::rhai_host::bytes_budget;
use studio_script::{
    BUFFER_OVERHEAD, Code, Inputs, Level, Limits, Output, ParamValue, Primitives, ScriptError,
};

type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;

const KEY: &[u8; 16] = b"0123456789abcdef";
const IV: &[u8; 16] = b"fedcba9876543210";

/// AES-128-CTR for tests: params `[iv (16 bytes), byte offset]`.
struct TestPrimitives;

impl Primitives for TestPrimitives {
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String> {
        if name != "aes-128-ctr" {
            return Err(format!(
                "unknown primitive, key {:02x?}",
                key.unwrap_or_default()
            ));
        }
        let (Some(ParamValue::Bytes(iv)), Some(ParamValue::Int(offset))) =
            (params.first(), params.get(1))
        else {
            return Err("want [iv, offset]".into());
        };
        let key = key.ok_or("no key")?;
        let mut c = Aes128Ctr::new_from_slices(key, iv).map_err(|e| e.to_string())?;
        c.seek(u64::try_from(*offset).map_err(|_| "negative offset")?);
        c.apply_keystream(data);
        Ok(())
    }
}

fn aes_ctr(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    Aes128Ctr::new_from_slices(KEY, IV)
        .unwrap()
        .apply_keystream(&mut out);
    out
}

/// A 2 MB buffer shaped like a `data.sah`: a header, then name records.
fn sah_like() -> Vec<u8> {
    let mut v = b"SAH\0".to_vec();
    let mut i = 0u32;
    while v.len() < 2_000_000 {
        v.extend_from_slice(format!("data/item_{i:06}.dds").as_bytes());
        v.extend_from_slice(&i.to_le_bytes());
        i += 1;
    }
    v.truncate(2_000_000);
    v
}

fn keys() -> [(String, &'static [u8]); 1] {
    [("main".to_string(), &KEY[..])]
}

fn params() -> BTreeMap<String, ParamValue> {
    BTreeMap::from([("iv".to_string(), ParamValue::Bytes(IV.to_vec()))])
}

#[test]
fn a_whole_2_mb_sah_level_decrypts_with_an_xor_keystream_under_default_limits() {
    let plain = sah_like();
    // The keystream: the key, each repeat rotated by its index, made by the script itself.
    let stream = |i: usize| KEY[i % 16].rotate_left((i / 16 % 8) as u32);
    let stored: Vec<u8> = plain
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ stream(i))
        .collect();
    let script = r#"fn decode(level) {
        let b = archive_bytes(0, archive_len());
        let k = key(0);
        let s = bytes(128);
        for i in 0..128 { set(s, i, rotl8(get(k, i % 16), i / 16 % 8)); }
        xor(b, s);
        output(b);
    }"#;
    let keys = keys();
    let mut inputs = Inputs::new(&stored, Level::Sah);
    inputs.keys = &keys;
    let out = decode(Code::Rhai(script), &inputs, &Limits::default(), None).unwrap();
    assert!(bytes(out) == plain);
}

#[test]
fn a_whole_2_mb_sah_level_decrypts_with_host_aes_ctr_under_default_limits() {
    let plain = sah_like();
    let stored = aes_ctr(&plain);
    let script = r#"fn decode(level) {
        let b = archive_bytes(0, archive_len());
        apply(b, "aes-128-ctr", 0, param("iv"), 0);
        output(b);
    }"#;
    let (keys, params) = (keys(), params());
    let mut inputs = Inputs::new(&stored, Level::Sah);
    inputs.keys = &keys;
    inputs.params = &params;
    inputs.primitives = Some(&TestPrimitives);
    let out = decode(Code::Rhai(script), &inputs, &Limits::default(), None).unwrap();
    assert!(bytes(out) == plain);
    // And back: `encode` with the same primitive.
    let encode = r#"fn decode(level) {} fn encode(level) {
        let b = input_bytes(0, input_len());
        apply(b, "aes-128-ctr", 0, param("iv"), 0);
        output(b);
    }"#;
    let archive: &[u8] = b"";
    inputs.archive = &archive;
    inputs.input = Some(&plain);
    let out = common::encode(Code::Rhai(encode), &inputs, &Limits::default()).unwrap();
    assert!(bytes(out) == stored);
}

#[test]
fn a_6_mib_input_streams_through_bytes_in_256_kib_pieces() {
    const SIZE: u64 = 6 << 20;
    let archive = Synthetic(SIZE);
    let plain: Vec<u8> = (0..SIZE).map(gen_byte).collect();
    let stored = aes_ctr(&plain);
    // Each piece is decrypted at its own counter offset, as a SAF entry would be.
    let script = r#"fn decode(level) {
        let off = 0;
        while off < archive_len() {
            let b = archive_bytes(off, 262144);
            apply(b, "aes-128-ctr", 0, param("iv"), off);
            output(b);
            off += len(b);
        }
    }"#;
    let (keys, params) = (keys(), params());
    let mut inputs = Inputs::new(&stored, Level::Saf);
    inputs.keys = &keys;
    inputs.params = &params;
    inputs.primitives = Some(&TestPrimitives);
    let mut sink = Vec::new();
    let out = decode(
        Code::Rhai(script),
        &inputs,
        &Limits::default(),
        Some(&mut sink),
    )
    .unwrap();
    assert!(matches!(out, Output::Streamed(n) if n == SIZE));
    assert!(sink == plain);
    // The xor fixture streams the synthetic archive the same way.
    let keys = [("k".to_string(), &b"\x01\x02\x03"[..])];
    let mut inputs = Inputs::new(&archive, Level::Saf);
    inputs.keys = &keys;
    let mut sink = Vec::new();
    decode(
        Code::Rhai(XOR_RHAI),
        &inputs,
        &Limits::default(),
        Some(&mut sink),
    )
    .unwrap();
    assert!(sink == xor_ref(&plain, b"\x01\x02\x03"));
}

fn small() -> Limits {
    Limits {
        max_memory: 64 << 20,
        ..Limits::default()
    }
}

fn run(src: &str, limits: &Limits) -> Result<Output, ScriptError> {
    let archive: &[u8] = &[7u8; 4096];
    let start = Instant::now();
    let r = decode(
        Code::Rhai(src),
        &Inputs::new(&archive, Level::Sah),
        limits,
        None,
    );
    assert!(start.elapsed() < Duration::from_secs(60), "{src}");
    r
}

#[test]
fn fresh_buffers_kept_alive_run_out_of_memory_within_the_budget() {
    let limits = small();
    let budget = bytes_budget(&limits);
    for src in [
        // in variables
        "fn decode(level) { let a = bytes(16000000); let b = bytes(16000000); let c = bytes(16000000); let d = bytes(16000000); }",
        // held down a call chain
        "fn hold(n) { let c = bytes(8000000); hold(n + 1); } fn decode(level) { hold(0) }",
        // copies made by changing shared handles
        "fn decode(level) { let b = bytes(10000000); let c1 = b; set(c1, 0, 1); let c2 = b; set(c2, 0, 1); let c3 = b; set(c3, 0, 1); let c4 = b; set(c4, 0, 1); let c5 = b; set(c5, 0, 1); }",
        // growing one buffer
        "fn decode(level) { let b = bytes(1000000); loop { b += b; } }",
        "fn decode(level) { let p = bytes(999999); let b = bytes(0); loop { b += p; } }",
        // reading (charged before the host reads)
        "fn decode(level) { let a = archive_bytes(0, 20000000); let b = archive_bytes(0, 20000000); let c = archive_bytes(0, 20000000); }",
        // joining
        "fn decode(level) { let a = bytes(10000000); let b = a + a; let c = b + b; }",
    ] {
        assert_eq!(
            run(src, &limits).unwrap_err(),
            ScriptError::OutOfMemory,
            "{src}"
        );
    }
    // Exactly the budget: one buffer of `budget - overhead` bytes fits, one more byte does not.
    let fits = budget - BUFFER_OVERHEAD;
    assert!(
        run(
            &format!("fn decode(level) {{ let b = bytes({fits}); }}"),
            &limits
        )
        .is_ok()
    );
    assert_eq!(
        run(
            &format!("fn decode(level) {{ let b = bytes({}); }}", fits + 1),
            &limits
        )
        .unwrap_err(),
        ScriptError::OutOfMemory
    );
    // A dropped buffer gives its bytes back.
    let half = budget / 2 + 1;
    let again = format!("fn decode(level) {{ for i in 0..4 {{ let b = bytes({half}); }} }}");
    assert!(run(&again, &limits).is_ok());
}

#[test]
fn handles_to_one_buffer_share_its_charge_and_changes_copy_it() {
    let limits = small();
    // 30 handles to one 40 MB buffer (of a 48 MiB budget) fit: sharing is free.
    let handles: String = (0..30).map(|i| format!("let h{i} = b; ")).collect();
    let src = format!("fn decode(level) {{ let b = bytes(40000000); {handles} }}");
    assert!(run(&src, &limits).is_ok());
    // Changing one of them copies the buffer, charged: that does not fit.
    let src = format!("fn decode(level) {{ let b = bytes(40000000); {handles} set(h3, 0, 1); }}");
    assert_eq!(run(&src, &limits).unwrap_err(), ScriptError::OutOfMemory);
}

#[test]
fn bytes_functions_work_and_keep_handles_apart() {
    let src = r#"fn decode(level) {
        let a = from_hex("41414141");
        let b = a;
        set(b, 0, 0x42);
        set_u16_be(b, 2, 0x4344);
        let c = a + slice(b, 1, 3);
        append(c, 0x45);
        append(c, 0x46);
        reverse(c);
        let x = bytes(2); xor(x, 0x20);
        c += x;
        if get_u32_le(c, 0) != 0x43444546 { throw "get_u32_le"; }
        if get(a, 0) != 0x41 || get(b, 0) != 0x42 { throw "shared"; }
        if len(c) != 11 || is_empty(c) || !is_empty(bytes(0)) { throw "len"; }
        output(concat(c, bytes("")));
        output(c);
    }"#;
    let out = bytes(run_decode(Code::Rhai(src), b"", &[]).unwrap());
    assert_eq!(out, b"FEDCAAAAA  FEDCAAAAA  ");
    // Out of range is a script error, not a panic.
    for bad in [
        "fn decode(level) { let b = bytes(2); get(b, 2) }",
        "fn decode(level) { let b = bytes(2); set(b, -1, 1) }",
        "fn decode(level) { let b = bytes(2); set(b, 0, 256) }",
        "fn decode(level) { let b = bytes(2); slice(b, 1, 2) }",
        "fn decode(level) { let b = bytes(2); get_u32_le(b, 0) }",
        "fn decode(level) { bytes(-1) }",
        "fn decode(level) { from_hex(\"abc\") }",
        "fn decode(level) { archive_bytes(-1, 2) }",
        "fn decode(level) { let b = bytes(2); apply(b, \"aes-128-ctr\", 0) }",
        "fn decode(level) { let b = bytes(2); apply(b, \"aes-128-ctr\", 0, 1.5) }",
    ] {
        assert!(
            matches!(
                run_decode(Code::Rhai(bad), b"", &[]),
                Err(ScriptError::Failed(_) | ScriptError::Trap(_))
            ),
            "{bad}"
        );
    }
}

#[test]
fn primitive_errors_are_shown_only_without_keys() {
    let src = r#"fn decode(level) { let b = bytes(16); apply(b, "rot13", 0); }"#;
    let archive: &[u8] = b"";
    let keys = keys();
    let mut inputs = Inputs::new(&archive, Level::Sah);
    inputs.primitives = Some(&TestPrimitives);
    let (with, without) = {
        let none = decode(Code::Rhai(src), &inputs, &Limits::default(), None);
        inputs.keys = &keys;
        let some = decode(Code::Rhai(src), &inputs, &Limits::default(), None);
        (some.unwrap_err(), none.unwrap_err())
    };
    // No keys: no key to name, so the primitive's text is shown. With keys: nothing of it.
    assert!(
        matches!(&without, ScriptError::Failed(m) if m.contains("no such key")),
        "{without:?}"
    );
    assert_eq!(
        with,
        ScriptError::Failed("the script reported a failure".into())
    );
    let shown = format!("{with} {with:?}");
    assert!(!shown.contains("30") && !shown.contains("rot13"), "{shown}");
}

#[test]
fn wasm_runs_host_primitives_in_place() {
    let m = wat(&format!(
        r#"(module {IMPORTS}
  (import "studio" "primitive" (func $prim (param i32 i32 i32 i32 i32 i64 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "aes-128-ctr")
  (data (i32.const 16) "fedcba9876543210")
  (func (export "decode") (param i32) (result i32)
    (drop (call $aread (i64.const 0) (i32.const 64) (i32.const 32)))
    (if (call $prim (i32.const 0) (i32.const 11) (i32.const 0) (i32.const 16) (i32.const 16) (i64.const 0) (i32.const 64) (i32.const 32))
      (then (return (i32.const 1))))
    (drop (call $out (i32.const 64) (i32.const 32)))
    (if (i32.ne (call $prim (i32.const 0) (i32.const 3) (i32.const 0) (i32.const 16) (i32.const 16) (i64.const 0) (i32.const 64) (i32.const 32)) (i32.const -1))
      (then (return (i32.const 2))))
    (i32.const 0)))"#
    ));
    let plain = b"thirty-two bytes of plain text!!";
    let stored = aes_ctr(plain);
    let keys = keys();
    let mut inputs = Inputs::new(&stored, Level::Sah);
    inputs.keys = &keys;
    inputs.primitives = Some(&TestPrimitives);
    let out = decode(Code::Wasm(&m), &inputs, &Limits::default(), None).unwrap();
    assert_eq!(bytes(out), plain);
}

/// The Rhai example in `docs/script-abi.md`, as written there.
fn doc_example(name: &str) -> &'static str {
    let doc = include_str!("../docs/script-abi.md");
    let at = doc
        .find(&format!("<!-- example: {name} -->"))
        .expect("the example marker");
    let body = &doc[at..];
    // From the line after the opening fence (the file may end its lines in CRLF).
    let fence = body.find("```rhai").expect("a rhai block");
    let start = fence + body[fence..].find('\n').expect("a line after the fence") + 1;
    let end = body[start..].find("```").expect("the end of the block");
    &body[start..start + end]
}

#[test]
fn the_documented_entry_decrypt_example_works() {
    let script = doc_example("entry-decrypt");
    // A 600 KiB entry stored at offset 1,000,000 of its data.saf: the counter runs from the entry's offset.
    let offset = 1_000_000u64;
    let plain: Vec<u8> = (0..600 * 1024u64).map(gen_byte).collect();
    let mut stored = plain.clone();
    let mut c = Aes128Ctr::new_from_slices(KEY, IV).unwrap();
    c.seek(offset);
    c.apply_keystream(&mut stored);
    let entry = studio_script::EntryMeta {
        name: "a.dds".into(),
        path: "data/a.dds".into(),
        offset,
        size: plain.len() as u64,
        index: 0,
        extra: BTreeMap::new(),
    };
    let (keys, params) = (keys(), params());
    let mut inputs = Inputs::new(&stored, Level::Entry);
    inputs.keys = &keys;
    inputs.params = &params;
    inputs.entry = Some(&entry);
    inputs.primitives = Some(&TestPrimitives);
    let out = decode(Code::Rhai(script), &inputs, &Limits::default(), None).unwrap();
    assert!(bytes(out) == plain);
}
