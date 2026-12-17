//! Scripts through the jailed script host child. This test binary is also the child: started with
//! [`studio_script::HOST_ARG`] it runs [`studio_script::host_main`], as the studio's exe does. Skips, saying why,
//! when Windows refuses to create the AppContainer profile. Run in release for the timings
//! (`cargo test --release --test isolated`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::*;
use studio_script::{
    Code, HostOptions, HostSession, Inputs, Isolation, Level, Limits, Output, ParamValue,
    Primitives, ScriptError,
};

const RELEASE: &[u8] = include_bytes!("fixtures/real-module-release.wasm");
static EMPTY: &[u8] = b"";

fn main() {
    if std::env::args().nth(1).as_deref() == Some(studio_script::HOST_ARG) {
        std::process::exit(studio_script::host_main());
    }
    nothing_runs_until_it_is_set();
    let options = HostOptions::new(std::env::current_exe().unwrap());
    if let Err(e) = HostSession::start(&options) {
        println!("SKIPPED: the script host child does not start here: {e}");
        return;
    }
    type Test = (&'static str, fn(&HostOptions));
    let tests: [Test; 8] = [
        (
            "real module and rhai xor match in-process",
            same_as_in_process,
        ),
        (
            "inputs, primitives, sink and entries cross",
            the_parent_serves,
        ),
        ("a memory-hungry script hits the job's cap", memory_breach),
        ("the wall-clock deadline ends the child", deadline_breach),
        (
            "script errors pass through and the child lives on",
            script_errors,
        ),
        (
            "the global setting and a scope share one child",
            global_and_scope,
        ),
        ("a missing exe fails closed", fails_closed),
        ("measure", measure),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let start = Instant::now();
        match std::panic::catch_unwind(|| test(&options)) {
            Ok(()) => println!("test {name} ... ok ({:?})", start.elapsed()),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    studio_script::set_isolation(Isolation::InProcess);
    println!("{} passed; {failed} failed", tests.len() - failed);
    if failed > 0 {
        std::process::exit(101);
    }
}

const KEY: [u8; 16] = *b"0123456789abcdef";
const IV: [u8; 16] = *b"fedcba9876543210";

/// AES-128-CTR then zlib, as the real module decodes it.
fn real_archive(size: usize) -> (Vec<u8>, Vec<u8>) {
    use aes::cipher::{KeyIvInit, StreamCipher};
    let mut rng = Rng(7);
    let plain = rng.bytes(size / 4).repeat(4);
    let mut stored = miniz_oxide::deflate::compress_to_vec_zlib(&plain, 6);
    ctr::Ctr128BE::<aes::Aes128>::new_from_slices(&KEY, &IV)
        .unwrap()
        .apply_keystream(&mut stored);
    (plain, stored)
}

fn same_as_in_process(options: &HostOptions) {
    let mut host = HostSession::start(options).unwrap();
    let keys = [("main".to_string(), &KEY[..])];
    let params = BTreeMap::from([("iv".to_string(), ParamValue::Bytes(IV.to_vec()))]);
    let (plain, stored) = real_archive(if cfg!(debug_assertions) {
        64 << 10
    } else {
        4 << 20
    });
    let mut inputs = Inputs::new(&stored, Level::Sah);
    inputs.keys = &keys;
    inputs.params = &params;
    let out = host
        .decode(Code::Wasm(RELEASE), &inputs, &Limits::default(), None)
        .unwrap();
    assert!(bytes(out) == plain, "the real module's output differs");

    let data: Vec<u8> = (0..2_000_000u32).map(|i| (i * 7) as u8).collect();
    let xkey = [("main".to_string(), &b"\x01\x02\x03"[..])];
    let mut inputs = Inputs::new(&data, Level::Sah);
    inputs.keys = &xkey;
    let out = host
        .decode(Code::Rhai(XOR_RHAI), &inputs, &Limits::default(), None)
        .unwrap();
    assert!(bytes(out) == xor_ref(&data, b"\x01\x02\x03"));
    // Encoding reads `input`.
    let mut inputs = Inputs::new(&EMPTY, Level::Sah);
    let plain: &[u8] = b"plain text";
    inputs.keys = &xkey;
    inputs.input = Some(&plain);
    let out = host
        .encode(Code::Rhai(XOR_RHAI), &inputs, &Limits::default())
        .unwrap();
    assert_eq!(bytes(out), xor_ref(plain, b"\x01\x02\x03"));
}

/// Reverses the bytes; with key `k`, xors them with it first.
struct Rev;

impl Primitives for Rev {
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        _params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String> {
        if name != "rev" {
            return Err(format!("no primitive {name}"));
        }
        for (d, k) in data.iter_mut().zip(key.unwrap_or(&[0]).iter().cycle()) {
            *d ^= k;
        }
        data.reverse();
        Ok(())
    }
}

fn the_parent_serves(options: &HostOptions) {
    let mut host = HostSession::start(options).unwrap();
    // A large synthetic archive, a companion and a primitive, streamed to a sink.
    let archive = Synthetic(3 << 20);
    let companion: &[u8] = b"companion!";
    let keys = [("k".to_string(), &b"\x10"[..])];
    let mut inputs = Inputs::new(&archive, Level::Saf);
    inputs.companion = Some(&companion);
    inputs.keys = &keys;
    inputs.primitives = Some(&Rev);
    let script = r#"fn decode(level) {
        let c = companion_bytes(0, 10);
        apply(c, "rev", 0);
        output(c);
        let off = 0;
        while off < archive_len() { let b = archive_bytes(off, 16384); output(b); off += len(b); }
    }"#;
    let mut sink = Vec::new();
    let out = host
        .decode(
            Code::Rhai(script),
            &inputs,
            &Limits::default(),
            Some(&mut sink),
        )
        .unwrap();
    let mut want: Vec<u8> = companion.iter().map(|b| b ^ 0x10).rev().collect();
    want.extend((0..3u64 << 20).map(gen_byte));
    assert!(matches!(out, Output::Streamed(n) if n == want.len() as u64));
    assert!(sink == want, "the streamed output differs");

    // Entries, checked again by the parent.
    let inputs = Inputs::new(&EMPTY, Level::Sah);
    let entries = r#"fn decode(level) { add_entry("a/b.txt", bytes("hi")); add_entry("c.txt", bytes("yo")); }"#;
    let out = host
        .decode(Code::Rhai(entries), &inputs, &Limits::default(), None)
        .unwrap();
    let Output::Entries(e) = out else {
        panic!("{out:?}")
    };
    assert_eq!(
        e,
        vec![
            ("a/b.txt".into(), b"hi".to_vec()),
            ("c.txt".into(), b"yo".to_vec())
        ]
    );
    // A refused primitive comes back as it does in-process.
    let refused = r#"fn decode(level) { let b = bytes(4); apply(b, "nope", 0); }"#;
    let mut inputs = Inputs::new(&EMPTY, Level::Sah);
    inputs.keys = &keys;
    inputs.primitives = Some(&Rev);
    let e = host
        .decode(Code::Rhai(refused), &inputs, &Limits::default(), None)
        .unwrap_err();
    let want =
        studio_script::decode(Code::Rhai(refused), &inputs, &Limits::default(), None).unwrap_err();
    assert_eq!(e, want);
    assert!(host.is_alive());
}

fn memory_breach(options: &HostOptions) {
    // The job is capped far below what the script's own limit lets it take: the job must stop it.
    let tight = HostOptions {
        job_memory: Some(160 << 20),
        ..options.clone()
    };
    let mut host = HostSession::start(&tight).unwrap();
    let hungry = r#"fn decode(level) { let b = bytes(1048576); loop { b += b; } }"#;
    let limits = Limits {
        max_memory: 4 << 30,
        fuel: u64::MAX / 4,
        ..Limits::default()
    };
    let inputs = Inputs::new(&EMPTY, Level::Sah);
    let e = host
        .decode(Code::Rhai(hungry), &inputs, &limits, None)
        .unwrap_err();
    assert_eq!(
        e,
        ScriptError::Host("the script used more than its memory limit".into())
    );
    assert!(!host.is_alive());
    println!("  {e}");
}

fn deadline_breach(options: &HostOptions) {
    let short = HostOptions {
        deadline: Some(Duration::from_millis(300)),
        ..options.clone()
    };
    let mut host = HostSession::start(&short).unwrap();
    let limits = Limits {
        fuel: u64::MAX / 4,
        rhai_backstop: Duration::from_secs(600),
        ..Limits::default()
    };
    let start = Instant::now();
    let e = host
        .decode(
            Code::Rhai("fn decode(level) { loop { } }"),
            &Inputs::new(&EMPTY, Level::Sah),
            &limits,
            None,
        )
        .unwrap_err();
    assert_eq!(
        e,
        ScriptError::Host("the script ran past its time limit".into())
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(!host.is_alive());
    println!("  {e} after {:?}", start.elapsed());
}

fn script_errors(options: &HostOptions) {
    let mut host = HostSession::start(options).unwrap();
    let none = Inputs::new(&EMPTY, Level::Sah);
    for (code, want) in [
        (
            Code::Rhai("fn decode(level) { fail(\"no\") }"),
            ScriptError::Failed("no".into()),
        ),
        (
            Code::Rhai("fn decode(level) { loop {} }"),
            ScriptError::OutOfFuel,
        ),
    ] {
        let limits = Limits {
            fuel: 10_000_000,
            ..Limits::default()
        };
        assert_eq!(host.decode(code, &none, &limits, None).unwrap_err(), want);
        assert!(host.is_alive());
    }
    let e = host
        .decode(Code::Wasm(b"\0asm junk"), &none, &Limits::default(), None)
        .unwrap_err();
    assert!(matches!(e, ScriptError::Invalid(_)), "{e:?}");
    let e = host
        .encode(Code::Rhai(XOR_RHAI), &none, &Limits::default())
        .unwrap_err();
    assert!(matches!(e, ScriptError::Invalid(_)), "{e:?}");
    // Still answering.
    let out = host
        .decode(
            Code::Rhai("fn decode(level) { output(bytes(\"ok\")) }"),
            &none,
            &Limits::default(),
            None,
        )
        .unwrap();
    assert_eq!(bytes(out), b"ok");
}

fn global_and_scope(options: &HostOptions) {
    studio_script::set_isolation(Isolation::Child(options.clone()));
    let none = Inputs::new(&EMPTY, Level::Sah);
    let ok = Code::Rhai("fn decode(level) { output(bytes(\"ok\")) } fn encode(level) {}");
    assert!(studio_script::has_encode(ok).unwrap());
    assert!(studio_script::check(Code::Wasm(b"bad")).is_err());
    let time = |n: usize| {
        let start = Instant::now();
        for _ in 0..n {
            let out = studio_script::decode(ok, &none, &Limits::default(), None).unwrap();
            assert_eq!(bytes(out), b"ok");
        }
        start.elapsed() / n as u32
    };
    let unscoped = time(10);
    let scoped = {
        let _scope = studio_script::host_scope();
        let _inner = studio_script::host_scope();
        time(1);
        time(50)
    };
    studio_script::set_isolation(Isolation::InProcess);
    println!("  per run: {unscoped:?} with a child each, {scoped:?} sharing one in a scope");
    assert!(scoped < unscoped, "a scope should reuse its child");
}

/// Before this program says where scripts run, none does, in a child or without one. Run first, whether or not the
/// child starts here.
fn nothing_runs_until_it_is_set() {
    assert_eq!(studio_script::isolation(), None);
    let none = Inputs::new(&EMPTY, Level::Sah);
    let ok = Code::Rhai("fn decode(level) { output(bytes(\"ok\")) } fn encode(level) {}");
    let refused = [
        studio_script::decode(ok, &none, &Limits::default(), None).map(|_| ()),
        studio_script::has_encode(ok).map(|_| ()),
        studio_script::check(ok),
    ];
    for r in refused {
        assert!(
            matches!(&r, Err(ScriptError::Host(m)) if m.contains("has not set where scripts run")),
            "{r:?}"
        );
    }
    studio_script::set_isolation(Isolation::InProcess);
}

fn fails_closed(options: &HostOptions) {
    let missing = HostOptions::new(options.exe.with_file_name("no-such-host.exe"));
    studio_script::set_isolation(Isolation::Child(missing));
    let none = Inputs::new(&EMPTY, Level::Sah);
    let e = studio_script::decode(
        Code::Rhai("fn decode(level) {}"),
        &none,
        &Limits::default(),
        None,
    )
    .unwrap_err();
    studio_script::set_isolation(Isolation::InProcess);
    assert!(
        matches!(&e, ScriptError::Host(m) if m.starts_with("the script host could not start")),
        "{e:?}"
    );
    println!("  {e}");
}

fn measure(options: &HostOptions) {
    let none = Inputs::new(&EMPTY, Level::Sah);
    let tiny = Code::Rhai("fn decode(level) { output(bytes(\"ok\")) }");
    let limits = Limits::default();
    let mut first = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        let mut host = HostSession::start(options).unwrap();
        host.decode(tiny, &none, &limits, None).unwrap();
        first.push(start.elapsed());
    }
    let mut host = HostSession::start(options).unwrap();
    host.decode(tiny, &none, &limits, None).unwrap();
    let mut inproc = Vec::new();
    for _ in 0..50 {
        let start = Instant::now();
        studio_script::decode(tiny, &none, &limits, None).unwrap();
        inproc.push(start.elapsed());
    }
    println!("  tiny request in-process: {:?} (median)", median(inproc));
    println!(
        "  host baseline: {} KiB committed at peak after one tiny request",
        host.peak_memory().unwrap() >> 10
    );
    let mut warm = Vec::new();
    for _ in 0..200 {
        let start = Instant::now();
        host.decode(tiny, &none, &limits, None).unwrap();
        warm.push(start.elapsed());
    }
    println!(
        "  tiny request: spawn + first {:?}, warm {:?} (medians)",
        median(first),
        median(warm)
    );

    let data: Vec<u8> = (0..2_000_000u32).map(|i| (i * 7) as u8).collect();
    let xkey = [("main".to_string(), &b"\x01\x02\x03"[..])];
    let mut inputs = Inputs::new(&data, Level::Sah);
    inputs.keys = &xkey;
    let (child, inproc) = compare(&mut host, Code::Rhai(XOR_RHAI), &inputs);
    println!("  rhai xor 2 MB: child {child:?}, in-process {inproc:?}");

    let keys = [("main".to_string(), &KEY[..])];
    let params = BTreeMap::from([("iv".to_string(), ParamValue::Bytes(IV.to_vec()))]);
    let (_, stored) = real_archive(if cfg!(debug_assertions) {
        64 << 10
    } else {
        4 << 20
    });
    let mut inputs = Inputs::new(&stored, Level::Sah);
    inputs.keys = &keys;
    inputs.params = &params;
    let (child, inproc) = compare(&mut host, Code::Wasm(RELEASE), &inputs);
    println!(
        "  real module ({} KiB stored): child {child:?}, in-process {inproc:?}",
        stored.len() >> 10
    );
    println!(
        "  host peak after all: {} MiB",
        host.peak_memory().unwrap() >> 20
    );
}

fn compare(host: &mut HostSession, code: Code<'_>, inputs: &Inputs<'_>) -> (Duration, Duration) {
    let limits = Limits::default();
    let mut child = Vec::new();
    let mut inproc = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        let a = bytes(host.decode(code, inputs, &limits, None).unwrap());
        child.push(start.elapsed());
        let start = Instant::now();
        let b = bytes(studio_script::decode(code, inputs, &limits, None).unwrap());
        inproc.push(start.elapsed());
        assert!(a == b);
    }
    (median(child), median(inproc))
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}
