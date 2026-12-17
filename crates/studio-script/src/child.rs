//! The script host child ([`host_main`]): reads one request at a time from stdin, runs it with the in-process
//! sandbox, and answers on stdout. The inputs, the cipher primitives and the output sink stay in the parent: the child
//! asks for them over the same pipes ([`Remote`], [`RemotePrimitives`], [`RemoteSink`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};

use zeroize::Zeroizing;

use crate::ipc::{
    self, ACK, APPLY, CHUNK, DATA, DONE, Dec, ENTRY, Enc, FAIL, Func, HELLO, MAGIC, MAX_MESSAGE,
    MAX_REQUEST, OUT, READ, RUN, VERSION, WRITE,
};
use crate::{Code, EntryMeta, Inputs, Lang, Output, ParamValue, Primitives, ReadAt, ScriptError};

/// How far past what a script asked a read fetches, so small reads cost one round trip per window.
const READ_AHEAD: usize = 256 << 10;

/// The pipes to the parent. Once a reply is malformed the channel is `broken` and the child exits after the run.
struct Chan {
    r: Box<dyn Read>,
    w: Box<dyn Write>,
    broken: bool,
}

impl Chan {
    fn send(&mut self, parts: &[&[u8]]) -> io::Result<()> {
        ipc::write_frame(&mut self.w, parts).inspect_err(|_| self.broken = true)
    }

    fn recv(&mut self, cap: usize) -> io::Result<Zeroizing<Vec<u8>>> {
        match ipc::read_frame(&mut self.r, cap) {
            Ok(Some(f)) => Ok(f),
            Ok(None) => {
                self.broken = true;
                Err(io::ErrorKind::UnexpectedEof.into())
            }
            Err(e) => {
                self.broken = true;
                Err(e)
            }
        }
    }

    fn broke(&mut self, what: &str) -> io::Error {
        self.broken = true;
        ipc::bad(what)
    }
}

/// stdin and stdout, unbuffered (Rust's stdout buffers lines, which would keep plaintext in its buffer).
#[cfg(windows)]
fn pipes() -> io::Result<(Box<dyn Read>, Box<dyn Write>)> {
    use std::os::windows::io::AsHandle;
    let r = io::stdin().as_handle().try_clone_to_owned()?;
    let w = io::stdout().as_handle().try_clone_to_owned()?;
    Ok((
        Box::new(std::fs::File::from(r)),
        Box::new(std::fs::File::from(w)),
    ))
}

#[cfg(not(windows))]
fn pipes() -> io::Result<(Box<dyn Read>, Box<dyn Write>)> {
    Ok((Box::new(io::stdin()), Box::new(io::stdout())))
}

/// The child's `main`: answers requests until stdin ends (exit code 0); 3 when the parent breaks the protocol.
pub fn host_main() -> i32 {
    let Ok((r, w)) = pipes() else { return 3 };
    let chan = RefCell::new(Chan {
        r,
        w,
        broken: false,
    });
    let mut hello = Enc::tag(HELLO);
    hello.bytes(MAGIC).u32(VERSION);
    if chan.borrow_mut().send(&[&hello.0]).is_err() {
        return 3;
    }
    loop {
        let frame = match ipc::read_frame(&mut chan.borrow_mut().r, MAX_REQUEST) {
            Ok(Some(f)) => f,
            Ok(None) => return 0,
            Err(_) => return 3,
        };
        if serve(&chan, &frame).is_err() || chan.borrow().broken {
            return 3;
        }
    }
}

/// Parameters, zeroed when dropped (a password is a string parameter).
struct Wiped(BTreeMap<String, ParamValue>);

impl Drop for Wiped {
    fn drop(&mut self) {
        for v in self.0.values_mut() {
            crate::host::wipe(std::slice::from_mut(v));
        }
    }
}

/// An entry whose extra fields are zeroed when dropped.
struct WipedEntry(Option<EntryMeta>);

impl Drop for WipedEntry {
    fn drop(&mut self) {
        if let Some(e) = self.0.as_mut() {
            for v in e.extra.values_mut() {
                crate::host::wipe(std::slice::from_mut(v));
            }
        }
    }
}

fn serve(chan: &RefCell<Chan>, frame: &[u8]) -> io::Result<()> {
    let mut d = Dec(frame);
    if d.u8()? != RUN {
        return Err(chan.borrow_mut().broke("expected a request"));
    }
    let version = d.u32()?;
    if version != VERSION {
        let e = ScriptError::Host(format!(
            "the script host speaks protocol {VERSION}, the studio {version}: restart the studio"
        ));
        return done(chan, Err(&e), None);
    }
    let func = match d.u8()? {
        0 => Func::Decode,
        1 => Func::Encode,
        2 => Func::Check,
        _ => return Err(chan.borrow_mut().broke("an unknown function")),
    };
    let lang = match d.u8()? {
        0 => Lang::Rhai,
        1 => Lang::Wasm,
        _ => return Err(chan.borrow_mut().broke("an unknown language")),
    };
    let code = d.bytes()?;
    let file_name = d.str()?;
    let rel_path = d.str()?;
    let mut keys: Vec<(String, Zeroizing<Vec<u8>>)> = Vec::new();
    for _ in 0..d.u32()? {
        let role = d.str()?.to_owned();
        keys.push((role, Zeroizing::new(d.bytes()?.to_vec())));
    }
    let params = Wiped(d.params()?);
    let entry = WipedEntry(ipc::decode_entry(&mut d)?);
    let level = ipc::level_of(d.u8()?)?;
    let limits = d.limits()?;
    let archive_len = d.u64()?;
    let companion_len = d.opt_u64()?;
    let input_len = d.opt_u64()?;
    let primitives = d.flag()?;
    let sink = d.flag()?;
    d.end()?;

    let code = match Code::new(lang, code) {
        Ok(c) => c,
        Err(e) => return done(chan, Err(&e), None),
    };
    if func == Func::Check {
        return match crate::has_encode_in_process(code) {
            Ok(has) => done(chan, Ok(()), Some(has)),
            Err(e) => done(chan, Err(&e), None),
        };
    }
    let key_refs: Vec<(String, &[u8])> = keys.iter().map(|(r, k)| (r.clone(), &k[..])).collect();
    let archive = Remote::new(chan, 0, archive_len);
    let companion = companion_len.map(|l| Remote::new(chan, 1, l));
    let input = input_len.map(|l| Remote::new(chan, 2, l));
    let prims = RemotePrimitives {
        chan,
        keys: &key_refs,
    };
    let inputs = Inputs {
        archive: &archive,
        file_name,
        rel_path,
        keys: &key_refs,
        companion: companion.as_ref().map(|c| c as &dyn ReadAt),
        entry: entry.0.as_ref(),
        params: &params.0,
        level,
        input: input.as_ref().map(|c| c as &dyn ReadAt),
        primitives: primitives.then_some(&prims as &dyn Primitives),
    };
    let mut remote_sink = RemoteSink { chan };
    let sink = sink.then_some(&mut remote_sink as &mut dyn Write);
    let name = if func == Func::Encode {
        "encode"
    } else {
        "decode"
    };
    let out = crate::run_in_process(code, name, &inputs, &limits, sink);
    if chan.borrow().broken {
        return Err(ipc::bad("the parent broke the protocol during the run"));
    }
    match out {
        Ok(out) => {
            send_output(chan, out)?;
            done(chan, Ok(()), None)
        }
        Err(e) => done(chan, Err(&e), None),
    }
}

fn send_output(chan: &RefCell<Chan>, out: Output) -> io::Result<()> {
    let mut c = chan.borrow_mut();
    match out {
        Output::Bytes(b) => {
            for part in b.chunks(CHUNK) {
                c.send(&[&[OUT], &(part.len() as u32).to_le_bytes(), part])?;
            }
        }
        Output::Streamed(_) => {}
        Output::Entries(entries) => {
            for (name, data) in entries {
                let mut head = Enc::tag(ENTRY);
                head.str(&name).u32(data.len() as u32);
                c.send(&[&head.0, &data])?;
            }
        }
    }
    Ok(())
}

/// The end of a request: success (with `has_encode` for a check) or the error.
fn done(
    chan: &RefCell<Chan>,
    result: Result<(), &ScriptError>,
    has_encode: Option<bool>,
) -> io::Result<()> {
    let mut e = Enc::tag(DONE);
    match result {
        Ok(()) => e.u8(0).u8(has_encode.map_or(2, u8::from)),
        Err(err) => e.u8(1).error(err),
    };
    chan.borrow_mut().send(&[&e.0])
}

/// An input the parent holds, read a window at a time.
struct Remote<'c> {
    chan: &'c RefCell<Chan>,
    src: u8,
    len: u64,
    /// The last window read: its offset and bytes.
    window: RefCell<(u64, Zeroizing<Vec<u8>>)>,
}

impl<'c> Remote<'c> {
    fn new(chan: &'c RefCell<Chan>, src: u8, len: u64) -> Self {
        Remote {
            chan,
            src,
            len,
            window: RefCell::new((0, Zeroizing::new(Vec::new()))),
        }
    }

    /// Copies what the window holds at `offset` into `buf`; how much.
    fn in_window(&self, offset: u64, buf: &mut [u8]) -> usize {
        let w = self.window.borrow();
        let Some(skip) = offset
            .checked_sub(w.0)
            .and_then(|s| usize::try_from(s).ok())
        else {
            return 0;
        };
        let Some(have) = w.1.get(skip..) else {
            return 0;
        };
        let n = have.len().min(buf.len());
        buf[..n].copy_from_slice(&have[..n]);
        n
    }
}

impl ReadAt for Remote<'_> {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if offset >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let n = self.in_window(offset, buf);
        if n > 0 {
            return Ok(n);
        }
        let left = usize::try_from(self.len - offset).unwrap_or(usize::MAX);
        let want = buf.len().clamp(READ_AHEAD, CHUNK).min(left);
        let mut c = self.chan.borrow_mut();
        let mut req = Enc::tag(READ);
        req.u8(self.src).u64(offset).u32(want as u32);
        c.send(&[&req.0])?;
        let frame = c.recv(want + 16)?;
        let mut d = Dec(&frame);
        match d.u8()? {
            DATA => {
                let data = d.bytes()?;
                d.end()?;
                if data.len() > want {
                    return Err(c.broke("a read answered with too much"));
                }
                drop(c);
                *self.window.borrow_mut() = (offset, Zeroizing::new(data.to_vec()));
                Ok(self.in_window(offset, buf))
            }
            FAIL => Err(ipc::kind_of(d.u8()?).into()),
            _ => Err(c.broke("an unexpected answer to a read")),
        }
    }
}

/// The parent's cipher primitives.
struct RemotePrimitives<'c, 'k> {
    chan: &'c RefCell<Chan>,
    keys: &'k [(String, &'k [u8])],
}

impl Primitives for RemotePrimitives<'_, '_> {
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String> {
        // The session hands over one of the run's own keys: found by identity, the parent sends its own copy.
        let index = match key {
            None => u32::MAX,
            Some(k) => self
                .keys
                .iter()
                .position(|(_, x)| std::ptr::eq(*x, k))
                .ok_or("no such key")? as u32,
        };
        let mut head = Enc::tag(APPLY);
        head.str(name).u32(index).u32(params.len() as u32);
        for p in params {
            head.param(p);
        }
        head.u32(data.len() as u32);
        let mut c = self.chan.borrow_mut();
        let frame = c
            .send(&[&head.0, data])
            .and_then(|()| c.recv(data.len() + 16 + 4 * MAX_MESSAGE))
            .map_err(|e| format!("the studio did not answer ({e})"))?;
        let mut d = Dec(&frame);
        let r = match d.u8() {
            Ok(DATA) => match d.bytes() {
                Ok(out) if out.len() == data.len() => {
                    data.copy_from_slice(out);
                    Ok(())
                }
                _ => Err(c.broke("a primitive answered with another length")),
            },
            Ok(FAIL) => return Err(d.str().unwrap_or("").to_owned()),
            _ => Err(c.broke("an unexpected answer to a primitive")),
        };
        r.map_err(|e| e.to_string())
    }
}

/// The parent's output sink.
struct RemoteSink<'c> {
    chan: &'c RefCell<Chan>,
}

impl Write for RemoteSink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let part = &buf[..buf.len().min(CHUNK)];
        let mut c = self.chan.borrow_mut();
        c.send(&[&[WRITE], &(part.len() as u32).to_le_bytes(), part])?;
        let frame = c.recv(16)?;
        let mut d = Dec(&frame);
        match d.u8()? {
            ACK => Ok(part.len()),
            FAIL => Err(ipc::kind_of(d.u8()?).into()),
            _ => Err(c.broke("an unexpected answer to a write")),
        }
    }

    /// The parent flushes its sink when the run ends.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
