#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;

use common::*;
use studio_script::{
    Code, EntryMeta, Inputs, Lang, Level, Limits, Output, ParamValue, ScriptError,
};

const KEY: &[u8] = b"\x5a\xa5\x01\x80\xff\x10\x20";

fn sample() -> Vec<u8> {
    (0..200_000u32).map(|i| (i * 7 + i / 255) as u8).collect()
}

fn both_xor(f: impl Fn(Code<'_>)) {
    let wasm = xor_wasm();
    f(Code::Wasm(&wasm));
    f(Code::Rhai(XOR_RHAI));
}

#[test]
fn xor_with_key_0_decodes_in_both_languages() {
    let data = sample();
    let keys = [("main".to_string(), KEY)];
    both_xor(|code| {
        let out = bytes(run_decode(code, &data, &keys).unwrap());
        assert_eq!(out, xor_ref(&data, KEY), "{code:?}");
    });
}

#[test]
fn encode_then_decode_round_trips_in_both_languages() {
    let plain = sample();
    let keys = [("main".to_string(), KEY)];
    both_xor(|code| {
        assert!(has_encode(code).unwrap());
        let empty: &[u8] = b"";
        let plain_ref: &[u8] = &plain;
        let mut inputs = Inputs::new(&empty, Level::Saf);
        inputs.keys = &keys;
        inputs.input = Some(&plain_ref);
        let stored = bytes(encode(code, &inputs, &Limits::default()).unwrap());
        assert_ne!(stored, plain);
        let back = bytes(run_decode(code, &stored, &keys).unwrap());
        assert_eq!(back, plain, "{code:?}");
    });
}

#[test]
fn output_streams_to_a_sink_with_its_own_cap() {
    let data = sample();
    let keys = [("main".to_string(), KEY)];
    both_xor(|code| {
        let archive: &[u8] = &data;
        let mut inputs = Inputs::new(&archive, Level::Saf);
        inputs.keys = &keys;
        let mut sink = Vec::new();
        let out = decode(code, &inputs, &Limits::default(), Some(&mut sink)).unwrap();
        assert!(matches!(out, Output::Streamed(n) if n == data.len() as u64));
        assert_eq!(sink, xor_ref(&data, KEY));
        let small = Limits {
            max_output: 1000,
            ..Limits::default()
        };
        let mut sink = Vec::new();
        let err = decode(code, &inputs, &small, Some(&mut sink)).unwrap_err();
        assert_eq!(err, ScriptError::OutputTooLarge, "{code:?}");
    });
}

const SIX_GIB: u64 = 6 << 30;

#[test]
fn random_access_reads_the_end_of_a_6_gib_archive_without_loading_it() {
    let tail = wat(&format!(
        r#"(module {IMPORTS}
  (memory (export "memory") 1)
  (func (export "decode") (param i32) (result i32)
    (if (i32.ne (call $aread (i64.sub (call $alen) (i64.const 16)) (i32.const 0) (i32.const 64)) (i32.const 16))
      (then (return (i32.const 1))))
    (drop (call $out (i32.const 0) (i32.const 16)))
    (i32.const 0)))"#
    ));
    let rhai = "fn decode(level) { let b = archive_bytes(archive_len() - 16, 64); output(b); }";
    let archive = Synthetic(SIX_GIB);
    let want: Vec<u8> = (SIX_GIB - 16..SIX_GIB).map(gen_byte).collect();
    for code in [Code::Wasm(&tail), Code::Rhai(rhai)] {
        let inputs = Inputs::new(&archive, Level::Saf);
        let out = bytes(decode(code, &inputs, &Limits::default(), None).unwrap());
        assert_eq!(out, want, "{code:?}");
    }
}

#[test]
fn scripts_emit_entries_in_both_languages() {
    let wasm = wat(&format!(
        r#"(module {IMPORTS}
  (memory (export "memory") 1)
  (data (i32.const 0) "a.txt")
  (data (i32.const 16) "dir/b.bin")
  (func (export "decode") (param i32) (result i32)
    (drop (call $aread (i64.const 0) (i32.const 100) (i32.const 4)))
    (drop (call $entry (i32.const 0) (i32.const 5) (i32.const 100) (i32.const 4)))
    (drop (call $entry (i32.const 16) (i32.const 9) (i32.const 100) (i32.const 2)))
    (i32.const 0)))"#
    ));
    let rhai = r#"fn decode(level) {
        let b = archive_bytes(0, 4);
        add_entry("a.txt", b);
        add_entry("dir/b.bin", slice(b, 0, 2));
    }"#;
    for code in [Code::Wasm(&wasm), Code::Rhai(rhai)] {
        match run_decode(code, b"WXYZ rest", &[]).unwrap() {
            Output::Entries(e) => assert_eq!(
                e,
                vec![
                    ("a.txt".to_string(), b"WXYZ".to_vec()),
                    ("dir/b.bin".to_string(), b"WX".to_vec())
                ],
                "{code:?}"
            ),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn rhai_sees_every_input() {
    let script = r#"fn decode(level) {
        let s = `${level}|${name()}|${path()}|${key_count()}|${key_role(1)}|${len(key(1))}|${param("n")}|${param("s")}|${len(param("b"))}|${param("none")}|${entry_name()}|${entry_offset()}|${entry_field("x")}|${companion_len()}|${input_len()}`;
        output(bytes(s));
    }"#;
    let archive: &[u8] = b"abc";
    let companion: &[u8] = b"companion";
    let keys = [
        ("k0".to_string(), &b"1234"[..]),
        ("iv".to_string(), &b"12345678"[..]),
    ];
    let params = BTreeMap::from([
        ("n".to_string(), ParamValue::Int(-7)),
        ("s".to_string(), ParamValue::Str("hi".into())),
        ("b".to_string(), ParamValue::Bytes(vec![1, 2, 3])),
    ]);
    let entry = EntryMeta {
        name: "x.dat".into(),
        path: "d/x.dat".into(),
        offset: 77,
        size: 3,
        index: 2,
        extra: BTreeMap::from([("x".to_string(), ParamValue::Int(9))]),
    };
    let inputs = Inputs {
        archive: &archive,
        file_name: "data.sah",
        rel_path: "client/data.sah",
        keys: &keys,
        companion: Some(&companion),
        entry: Some(&entry),
        params: &params,
        level: Level::Entry,
        input: None,
        primitives: None,
    };
    let out = bytes(decode(Code::Rhai(script), &inputs, &Limits::default(), None).unwrap());
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "entry|data.sah|client/data.sah|2|iv|8|-7|hi|3||x.dat|77|9|9|-1"
    );
}

#[test]
fn wasm_sees_every_input() {
    // Writes: key_count, key_len(1), entry_offset low byte, param_kind("n"), param_read("n") 8 bytes,
    // name, companion_len low byte, input_len == -1, key_role(1).
    let wasm = wat(r#"(module
  (import "studio" "key_count" (func $kc (result i32)))
  (import "studio" "key_len" (func $kl (param i32) (result i32)))
  (import "studio" "key_role" (func $kr (param i32 i32 i32) (result i32)))
  (import "studio" "entry_offset" (func $eo (result i64)))
  (import "studio" "param_kind" (func $pk (param i32 i32) (result i32)))
  (import "studio" "param_read" (func $pr (param i32 i32 i32 i32) (result i32)))
  (import "studio" "name" (func $name (param i32 i32) (result i32)))
  (import "studio" "companion_len" (func $cl (result i64)))
  (import "studio" "input_len" (func $il (result i64)))
  (import "studio" "output_write" (func $out (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "n")
  (func (export "decode") (param $level i32) (result i32)
    (i32.store8 (i32.const 100) (call $kc))
    (i32.store8 (i32.const 101) (call $kl (i32.const 1)))
    (i64.store8 (i32.const 102) (call $eo))
    (i32.store8 (i32.const 103) (call $pk (i32.const 0) (i32.const 1)))
    (drop (call $pr (i32.const 0) (i32.const 1) (i32.const 104) (i32.const 8)))
    (drop (call $name (i32.const 112) (i32.const 8)))
    (i64.store8 (i32.const 120) (call $cl))
    (i32.store8 (i32.const 121) (i64.eq (call $il) (i64.const -1)))
    (i32.store8 (i32.const 122) (call $kr (i32.const 1) (i32.const 123) (i32.const 2)))
    (i32.store8 (i32.const 125) (local.get $level))
    (drop (call $out (i32.const 100) (i32.const 26)))
    (i32.const 0)))"#);
    let archive: &[u8] = b"abc";
    let companion: &[u8] = b"companion";
    let keys = [
        ("k0".to_string(), &b"1234"[..]),
        ("iv".to_string(), &b"12345678"[..]),
    ];
    let params = BTreeMap::from([("n".to_string(), ParamValue::Int(-7))]);
    let entry = EntryMeta {
        offset: 77,
        ..EntryMeta::default()
    };
    let inputs = Inputs {
        archive: &archive,
        file_name: "data.sah",
        rel_path: "",
        keys: &keys,
        companion: Some(&companion),
        entry: Some(&entry),
        params: &params,
        level: Level::Entry,
        input: None,
        primitives: None,
    };
    let out = bytes(decode(Code::Wasm(&wasm), &inputs, &Limits::default(), None).unwrap());
    let mut want = vec![2u8, 8, 77, 2];
    want.extend_from_slice(&(-7i64).to_le_bytes());
    want.extend_from_slice(b"data.sah");
    want.extend_from_slice(&[9, 1, 2, b'i', b'v', 2]);
    assert_eq!(out, want);
}

#[test]
fn rhai_helpers_work() {
    let script = r#"fn decode(level) {
        let b = bytes(8);
        set_u32_le(b, 0, 0x11223344);
        set_u16_be(b, 4, 0xABCD);
        if get_u32_be(b, 0) != 0x44332211 { fail("u32"); }
        if get_u16_le(b, 4) != 0xCDAB { fail("u16"); }
        if rotl32(0x80000001, 1) != 3 { fail("rotl32"); }
        if rotr8(1, 1) != 0x80 { fail("rotr8"); }
        if rotl64(-1, 5) != -1 { fail("rotl64"); }
        xor(b, 0xFF);
        output(b);
    }"#;
    let out = bytes(run_decode(Code::Rhai(script), b"", &[]).unwrap());
    assert_eq!(out, vec![0xBB, 0xCC, 0xDD, 0xEE, 0x54, 0x32, 0xFF, 0xFF]);
}

#[test]
fn check_and_has_encode_report_validity() {
    assert!(!has_encode(Code::Rhai("fn decode(level) {}")).unwrap());
    assert!(matches!(
        check(Code::Rhai("fn encode(level) {}")),
        Err(ScriptError::Invalid(_))
    ));
    let decode_only = wat(
        r#"(module (memory (export "memory") 1) (func (export "decode") (param i32) (result i32) (i32.const 0)))"#,
    );
    assert!(!has_encode(Code::Wasm(&decode_only)).unwrap());
    check(Code::Wasm(&decode_only)).unwrap();
    let a: &[u8] = b"";
    let mut i = Inputs::new(&a, Level::Sah);
    i.input = Some(&a);
    let r = encode(Code::Wasm(&decode_only), &i, &Limits::default());
    assert!(matches!(r, Err(ScriptError::Invalid(_))));
    assert!(matches!(
        Code::new(Lang::Rhai, b"\xff"),
        Err(ScriptError::Invalid(_))
    ));
    assert_eq!(Code::new(Lang::Wasm, b"x").unwrap().lang(), Lang::Wasm);
}

#[test]
fn every_documented_import_links() {
    // One module that imports the whole `studio` namespace instantiates and runs.
    let imports = [
        ("archive_len", "(result i64)"),
        ("archive_read", "(param i64 i32 i32) (result i32)"),
        ("companion_len", "(result i64)"),
        ("companion_read", "(param i64 i32 i32) (result i32)"),
        ("input_len", "(result i64)"),
        ("input_read", "(param i64 i32 i32) (result i32)"),
        ("key_count", "(result i32)"),
        ("key_len", "(param i32) (result i32)"),
        ("key_read", "(param i32 i32 i32) (result i32)"),
        ("key_role", "(param i32 i32 i32) (result i32)"),
        ("name", "(param i32 i32) (result i32)"),
        ("path", "(param i32 i32) (result i32)"),
        ("entry_present", "(result i32)"),
        ("entry_offset", "(result i64)"),
        ("entry_size", "(result i64)"),
        ("entry_index", "(result i64)"),
        ("entry_name", "(param i32 i32) (result i32)"),
        ("entry_path", "(param i32 i32) (result i32)"),
        ("entry_field_kind", "(param i32 i32) (result i32)"),
        ("entry_field_read", "(param i32 i32 i32 i32) (result i32)"),
        ("param_kind", "(param i32 i32) (result i32)"),
        ("param_len", "(param i32 i32) (result i32)"),
        ("param_read", "(param i32 i32 i32 i32) (result i32)"),
        ("output_write", "(param i32 i32) (result i32)"),
        ("entry_add", "(param i32 i32 i32 i32) (result i32)"),
        ("fail", "(param i32 i32)"),
    ];
    let lines: String = imports
        .iter()
        .map(|(n, sig)| format!("(import \"studio\" \"{n}\" (func {sig}))\n"))
        .collect();
    let wasm = wat(&format!(
        r#"(module {lines} (memory (export "memory") 1) (func (export "decode") (param i32) (result i32) (i32.const 0)))"#
    ));
    bytes(run_default(Code::Wasm(&wasm)).unwrap());
}

#[test]
fn level_is_passed_in_both_languages() {
    let wasm = wat(&format!(
        r#"(module {IMPORTS} (memory (export "memory") 1)
  (func (export "decode") (param $l i32) (result i32)
    (i32.store8 (i32.const 0) (i32.add (local.get $l) (i32.const 48)))
    (drop (call $out (i32.const 0) (i32.const 1))) (i32.const 0)))"#
    ));
    let rhai = "fn decode(level) { output(bytes(level)); }";
    let archive: &[u8] = b"";
    for (level, w, r) in [
        (Level::Sah, "0", "sah"),
        (Level::Saf, "1", "saf"),
        (Level::Entry, "2", "entry"),
    ] {
        let inputs = Inputs::new(&archive, level);
        let lim = Limits::default();
        assert_eq!(
            bytes(decode(Code::Wasm(&wasm), &inputs, &lim, None).unwrap()),
            w.as_bytes()
        );
        assert_eq!(
            bytes(decode(Code::Rhai(rhai), &inputs, &lim, None).unwrap()),
            r.as_bytes()
        );
    }
}
