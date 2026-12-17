//! A hostile script host child against the studio's side of the wire. This test binary is also the child: started
//! with [`studio_script::HOST_ARG`] under a name `evilhost-<mode>-...`, it says hello and then misbehaves as `<mode>`
//! says, instead of running the request. Skips, saying why, when Windows refuses to create the AppContainer profile.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use studio_script::{
    Code, HostOptions, HostSession, IO_BYTES_PER_FUEL, Inputs, Level, Limits, ParamValue,
    Primitives, ScriptError,
};

// The wire, as `src/ipc.rs` has it.
const HELLO: u8 = 1;
const READ: u8 = 2;
const APPLY: u8 = 3;
const DONE: u8 = 7;
const DATA: u8 = 11;
const FAIL: u8 = 12;

const STOPPED: &str = "the script host stopped unexpectedly";
const WITHHELD: &str = "the script reported a failure";
const KEY: &[u8] = b"0123456789abcdef";
static EMPTY: &[u8] = b"";

fn main() {
    if std::env::args().nth(1).as_deref() == Some(studio_script::HOST_ARG) {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_stem().unwrap().to_string_lossy().into_owned();
        match name
            .strip_prefix("evilhost-")
            .and_then(|m| m.split('-').next())
        {
            Some(mode) => hostile(mode),
            None => std::process::exit(studio_script::host_main()),
        }
        return;
    }
    if let Err(e) = HostSession::start(&HostOptions::new(std::env::current_exe().unwrap())) {
        println!("SKIPPED: the script host child does not start here: {e}");
        return;
    }
    type Test = (&'static str, fn());
    let tests: [Test; 6] = [
        (
            "an oversized length is refused before it is allocated",
            oversized,
        ),
        ("an APPLY over its tag's cap is refused", oversized_apply),
        ("an unknown tag ends the child", bad_tag),
        ("an unknown error kind ends the child", unknown_error),
        (
            "an APPLY flood is charged and stops at the budget",
            apply_flood,
        ),
        (
            "key bytes in the child's error text are withheld",
            key_in_error,
        ),
    ];
    let mut failed = 0;
    for (name, test) in tests {
        let start = Instant::now();
        match std::panic::catch_unwind(test) {
            Ok(()) => println!("test {name} ... ok ({:?})", start.elapsed()),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    println!("{} passed; {failed} failed", tests.len() - failed);
    if failed > 0 {
        std::process::exit(101);
    }
}

// --- The child ---

fn frame(out: &mut impl Write, body: &[u8]) {
    out.write_all(&(body.len() as u32).to_le_bytes()).unwrap();
    out.write_all(body).unwrap();
    out.flush().unwrap();
}

fn read(input: &mut impl Read) -> Vec<u8> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len).unwrap();
    let mut body = vec![0u8; u32::from_le_bytes(len) as usize];
    input.read_exact(&mut body).unwrap();
    body
}

fn text(body: &mut Vec<u8>, s: &[u8]) {
    body.extend((s.len() as u32).to_le_bytes());
    body.extend(s);
}

fn hostile(mode: &str) {
    let mut out = std::io::stdout().lock();
    let mut input = std::io::stdin().lock();
    let mut hello = vec![HELLO];
    text(&mut hello, b"DSH\x01");
    hello.extend(1u32.to_le_bytes());
    frame(&mut out, &hello);
    read(&mut input); // the RUN
    match mode {
        "huge" => {
            // 200 MiB: under the old one-size cap, far over a READ's 32 bytes.
            out.write_all(&(200u32 << 20).to_le_bytes()).unwrap();
            out.write_all(&[READ]).unwrap();
            out.flush().unwrap();
        }
        "hugeapply" => {
            // Just over the default `max_memory` (256 MiB) + 64 KiB.
            out.write_all(&((256u32 << 20) + (64 << 10) + 1).to_le_bytes())
                .unwrap();
            out.write_all(&[APPLY]).unwrap();
            out.flush().unwrap();
        }
        "badtag" => frame(&mut out, &[99, 0, 0]),
        "errkind" => {
            let mut done = vec![DONE, 1, 42];
            text(&mut done, b"x");
            frame(&mut out, &done);
        }
        "flood" => {
            let (mut data, mut failed) = (0u32, 0u32);
            for _ in 0..64 {
                let mut apply = vec![APPLY];
                text(&mut apply, b"count");
                apply.extend(u32::MAX.to_le_bytes()); // no key
                apply.extend(0u32.to_le_bytes()); // no params
                text(&mut apply, &vec![0u8; 1 << 20]);
                frame(&mut out, &apply);
                match read(&mut input)[0] {
                    DATA => data += 1,
                    FAIL => failed += 1,
                    _ => std::process::exit(3),
                }
            }
            // The run still claims success.
            assert_eq!(data + failed, 64);
            frame(&mut out, &[DONE, 0, 2]);
        }
        "leak" => {
            let mut done = vec![DONE, 1, 5]; // Failed
            text(&mut done, b"the key is 0123456789abcdef");
            frame(&mut out, &done);
        }
        _ => std::process::exit(2),
    }
    // Wait to be ended (or for the studio to close the pipe).
    let mut rest = Vec::new();
    let _ = input.read_to_end(&mut rest);
}

// --- The studio ---

/// A copy of this exe named for `mode`, removed on drop.
struct Hostile(PathBuf);

impl Hostile {
    fn new(mode: &str) -> Self {
        let exe = std::env::current_exe().unwrap();
        let copy = exe.with_file_name(format!("evilhost-{mode}-{}.exe", std::process::id()));
        std::fs::copy(&exe, &copy).unwrap();
        Hostile(copy)
    }

    fn run(&self, inputs: &Inputs<'_>, limits: &Limits) -> ScriptError {
        let mut options = HostOptions::new(self.path());
        options.deadline = Some(Duration::from_secs(20));
        let mut host = HostSession::start(&options).unwrap();
        let e = host
            .decode(Code::Rhai("fn decode(level) {}"), inputs, limits, None)
            .unwrap_err();
        assert!(!host.is_alive() || matches!(e, ScriptError::Failed(_) | ScriptError::OutOfFuel));
        e
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Hostile {
    fn drop(&mut self) {
        // The child may take a moment to let go of its image.
        for _ in 0..50 {
            if std::fs::remove_file(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn stopped(mode: &str) {
    let start = Instant::now();
    let e = Hostile::new(mode).run(&Inputs::new(&EMPTY, Level::Sah), &Limits::default());
    assert!(matches!(&e, ScriptError::Host(m) if m == STOPPED), "{e:?}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

fn oversized() {
    stopped("huge");
}

fn oversized_apply() {
    stopped("hugeapply");
}

fn bad_tag() {
    stopped("badtag");
}

fn unknown_error() {
    stopped("errkind");
}

static CALLS: AtomicUsize = AtomicUsize::new(0);

struct Count;

impl Primitives for Count {
    fn apply(
        &self,
        _name: &str,
        _key: Option<&[u8]>,
        _params: &[ParamValue],
        _data: &mut [u8],
    ) -> Result<(), String> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

fn apply_flood() {
    let mut inputs = Inputs::new(&EMPTY, Level::Sah);
    inputs.primitives = Some(&Count);
    let limits = Limits {
        fuel: 1_000_000,
        ..Limits::default()
    };
    CALLS.store(0, Ordering::SeqCst);
    let e = Hostile::new("flood").run(&inputs, &limits);
    assert!(matches!(e, ScriptError::OutOfFuel), "{e:?}");
    let budget = (limits.fuel * IO_BYTES_PER_FUEL) as usize >> 20;
    let calls = CALLS.load(Ordering::SeqCst);
    assert!(calls <= budget, "{calls} calls, budget {budget}");
}

fn key_in_error() {
    let child = Hostile::new("leak");
    let keys = [("k".to_string(), KEY)];
    let mut keyed = Inputs::new(&EMPTY, Level::Sah);
    keyed.keys = &keys;
    let e = child.run(&keyed, &Limits::default());
    assert!(
        matches!(&e, ScriptError::Failed(m) if m == WITHHELD),
        "{e:?}"
    );
    // Without keys the text is the child's, cut and cleaned.
    let e = child.run(&Inputs::new(&EMPTY, Level::Sah), &Limits::default());
    assert!(
        matches!(&e, ScriptError::Failed(m) if m.contains("the key is")),
        "{e:?}"
    );
}
