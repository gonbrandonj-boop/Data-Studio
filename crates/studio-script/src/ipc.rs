//! The wire between the studio and its script host child (`docs/script-abi.md`, Isolation): length-prefixed frames
//! over the child's stdin and stdout, each a tag byte and its fields. Every length is checked against a cap before
//! anything is allocated; frames live in [`Zeroizing`] buffers, as requests carry keys.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};

use zeroize::Zeroizing;

use crate::{EntryMeta, Lang, Level, Limits, ParamValue, ScriptError};

/// The protocol's version: the child says it first ([`HELLO`]) and every request repeats it, so a studio and a child
/// from different builds (an updater swapped the exe) refuse each other cleanly.
pub(crate) const VERSION: u32 = 1;
pub(crate) const MAGIC: &[u8; 4] = b"DSH\x01";

/// The most bytes one read, write or output frame moves.
pub(crate) const CHUNK: usize = 4 << 20;
/// The largest request: the code (a module is at most 16 MiB), keys, params and names. A larger one is refused by
/// the studio before it is sent.
pub(crate) const MAX_REQUEST: usize = 64 << 20;
/// Longest error message passed on.
pub(crate) const MAX_MESSAGE: usize = 1024;

// Child to parent.
pub(crate) const HELLO: u8 = 1;
pub(crate) const READ: u8 = 2;
pub(crate) const APPLY: u8 = 3;
pub(crate) const WRITE: u8 = 4;
pub(crate) const OUT: u8 = 5;
pub(crate) const ENTRY: u8 = 6;
pub(crate) const DONE: u8 = 7;
// Parent to child.
pub(crate) const RUN: u8 = 10;
pub(crate) const DATA: u8 = 11;
pub(crate) const FAIL: u8 = 12;
pub(crate) const ACK: u8 = 13;

/// What a request asks of the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Func {
    Decode = 0,
    Encode = 1,
    /// Compile and validate only; the reply says whether it has `encode`.
    Check = 2,
}

pub(crate) fn bad(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("script host protocol: {what}"),
    )
}

/// Reads one frame of at most `cap` bytes; `None` at a clean end of the stream.
pub(crate) fn read_frame(r: &mut impl Read, cap: usize) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    read_frame_by(r, |_| cap)
}

/// Reads one frame of at most `cap_of(tag)` bytes, its first byte the tag: the tag is read and the length checked
/// against it before the rest is allocated. `None` at a clean end of the stream.
pub(crate) fn read_frame_by(
    r: &mut impl Read,
    cap_of: impl Fn(u8) -> usize,
) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
    let mut len = [0u8; 4];
    let mut got = 0;
    while got < 4 {
        match r.read(&mut len[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 {
        return Err(bad("a frame's length is out of bounds"));
    }
    let mut tag = [0u8; 1];
    r.read_exact(&mut tag)?;
    if len > cap_of(tag[0]) {
        return Err(bad("a frame's length is out of bounds"));
    }
    let mut frame = Zeroizing::new(vec![0u8; len]);
    frame[0] = tag[0];
    r.read_exact(&mut frame[1..])?;
    Ok(Some(frame))
}

/// Writes one frame made of `parts` (a header and, unbuffered, the bulk bytes).
pub(crate) fn write_frame(w: &mut impl Write, parts: &[&[u8]]) -> io::Result<()> {
    let len: usize = parts.iter().map(|p| p.len()).sum();
    let len = u32::try_from(len).map_err(|_| bad("a frame is too long"))?;
    w.write_all(&len.to_le_bytes())?;
    for part in parts {
        w.write_all(part)?;
    }
    w.flush()
}

/// A frame being built.
#[derive(Default)]
pub(crate) struct Enc(pub(crate) Zeroizing<Vec<u8>>);

impl Enc {
    pub(crate) fn tag(tag: u8) -> Self {
        let mut e = Enc::default();
        e.0.push(tag);
        e
    }

    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }

    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub(crate) fn bytes(&mut self, v: &[u8]) -> &mut Self {
        // Callers keep every field far below 4 GiB (caps of the limits and of the request).
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
        self
    }

    pub(crate) fn str(&mut self, v: &str) -> &mut Self {
        self.bytes(v.as_bytes())
    }

    pub(crate) fn opt_u64(&mut self, v: Option<u64>) -> &mut Self {
        match v {
            Some(v) => self.u8(1).u64(v),
            None => self.u8(0),
        }
    }

    pub(crate) fn param(&mut self, v: &ParamValue) -> &mut Self {
        match v {
            ParamValue::Str(s) => self.u8(0).str(s),
            ParamValue::Int(i) => self.u8(1).u64(*i as u64),
            ParamValue::Bytes(b) => self.u8(2).bytes(b),
        }
    }

    pub(crate) fn params<'a>(
        &mut self,
        items: impl ExactSizeIterator<Item = (&'a String, &'a ParamValue)>,
    ) -> &mut Self {
        self.u32(items.len() as u32);
        for (name, value) in items {
            self.str(name).param(value);
        }
        self
    }

    pub(crate) fn error(&mut self, e: &ScriptError) -> &mut Self {
        let (tag, msg) = match e {
            ScriptError::OutOfFuel => (0, ""),
            ScriptError::OutOfMemory => (1, ""),
            ScriptError::OutputTooLarge => (2, ""),
            ScriptError::Trap(m) => (3, m.as_str()),
            ScriptError::Invalid(m) => (4, m.as_str()),
            ScriptError::Failed(m) => (5, m.as_str()),
            ScriptError::Io(m) => (6, m.as_str()),
            ScriptError::Host(m) => (7, m.as_str()),
        };
        self.u8(tag).str(msg)
    }

    pub(crate) fn limits(&mut self, l: &Limits) -> &mut Self {
        self.u64(l.fuel)
            .u64(l.max_memory as u64)
            .u64(l.max_output)
            .u64(l.max_buffered as u64)
            .u64(l.max_entries as u64)
            .u64(u64::try_from(l.rhai_backstop.as_millis()).unwrap_or(u64::MAX))
    }
}

/// A frame being read; every read checks the bytes are there.
pub(crate) struct Dec<'a>(pub(crate) &'a [u8]);

impl<'a> Dec<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if n > self.0.len() {
            return Err(bad("a frame ends early"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    pub(crate) fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u32(&mut self) -> io::Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn u64(&mut self) -> io::Result<u64> {
        let mut a = [0u8; 8];
        a.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(a))
    }

    pub(crate) fn usize(&mut self) -> io::Result<usize> {
        usize::try_from(self.u64()?).map_err(|_| bad("a size is out of range"))
    }

    pub(crate) fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }

    pub(crate) fn str(&mut self) -> io::Result<&'a str> {
        std::str::from_utf8(self.bytes()?).map_err(|_| bad("a text is not UTF-8"))
    }

    pub(crate) fn opt_u64(&mut self) -> io::Result<Option<u64>> {
        match self.u8()? {
            0 => Ok(None),
            1 => self.u64().map(Some),
            _ => Err(bad("a flag is neither 0 nor 1")),
        }
    }

    pub(crate) fn flag(&mut self) -> io::Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("a flag is neither 0 nor 1")),
        }
    }

    pub(crate) fn param(&mut self) -> io::Result<ParamValue> {
        self.param_within(usize::MAX)
    }

    /// A parameter whose bytes are at most `max` long, checked before they are copied (a text is bound only by its
    /// frame, as in-process).
    pub(crate) fn param_within(&mut self, max: usize) -> io::Result<ParamValue> {
        let kind = self.u8()?;
        if kind == 1 {
            return Ok(ParamValue::Int(self.u64()? as i64));
        }
        let b = self.bytes()?;
        if kind == 2 && b.len() > max {
            return Err(bad("a parameter is too long"));
        }
        Ok(match kind {
            0 => ParamValue::Str(
                std::str::from_utf8(b)
                    .map_err(|_| bad("a text is not UTF-8"))?
                    .to_owned(),
            ),
            2 => ParamValue::Bytes(b.to_vec()),
            _ => return Err(bad("an unknown parameter kind")),
        })
    }

    pub(crate) fn params(&mut self) -> io::Result<BTreeMap<String, ParamValue>> {
        let n = self.u32()?;
        let mut map = BTreeMap::new();
        for _ in 0..n {
            let name = self.str()?.to_owned();
            map.insert(name, self.param()?);
        }
        Ok(map)
    }

    pub(crate) fn error(&mut self) -> io::Result<ScriptError> {
        let tag = self.u8()?;
        let msg: String = self
            .str()?
            .chars()
            .take(MAX_MESSAGE)
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        Ok(match tag {
            0 => ScriptError::OutOfFuel,
            1 => ScriptError::OutOfMemory,
            2 => ScriptError::OutputTooLarge,
            3 => ScriptError::Trap(msg),
            4 => ScriptError::Invalid(msg),
            5 => ScriptError::Failed(msg),
            6 => ScriptError::Io(msg),
            7 => ScriptError::Host(msg),
            _ => return Err(bad("an unknown error kind")),
        })
    }

    pub(crate) fn limits(&mut self) -> io::Result<Limits> {
        Ok(Limits {
            fuel: self.u64()?,
            max_memory: self.usize()?,
            max_output: self.u64()?,
            max_buffered: self.usize()?,
            max_entries: self.usize()?,
            rhai_backstop: std::time::Duration::from_millis(self.u64()?),
        })
    }

    pub(crate) fn end(&self) -> io::Result<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(bad("a frame has bytes left over"))
        }
    }
}

pub(crate) fn lang_code(l: Lang) -> u8 {
    match l {
        Lang::Rhai => 0,
        Lang::Wasm => 1,
    }
}

pub(crate) fn level_of(code: u8) -> io::Result<Level> {
    match code {
        0 => Ok(Level::Sah),
        1 => Ok(Level::Saf),
        2 => Ok(Level::Entry),
        _ => Err(bad("an unknown level")),
    }
}

pub(crate) fn level_code(l: Level) -> u8 {
    match l {
        Level::Sah => 0,
        Level::Saf => 1,
        Level::Entry => 2,
    }
}

pub(crate) fn encode_entry(e: &mut Enc, entry: Option<&EntryMeta>) {
    match entry {
        None => {
            e.u8(0);
        }
        Some(m) => {
            e.u8(1)
                .str(&m.name)
                .str(&m.path)
                .u64(m.offset)
                .u64(m.size)
                .u64(m.index)
                .params(m.extra.iter());
        }
    }
}

pub(crate) fn decode_entry(d: &mut Dec<'_>) -> io::Result<Option<EntryMeta>> {
    if !d.flag()? {
        return Ok(None);
    }
    Ok(Some(EntryMeta {
        name: d.str()?.to_owned(),
        path: d.str()?.to_owned(),
        offset: d.u64()?,
        size: d.u64()?,
        index: d.u64()?,
        extra: d.params()?,
    }))
}

/// I/O error kinds kept across the wire (the rest become `Other`).
const KINDS: [io::ErrorKind; 6] = [
    io::ErrorKind::Other,
    io::ErrorKind::Interrupted,
    io::ErrorKind::NotFound,
    io::ErrorKind::PermissionDenied,
    io::ErrorKind::UnexpectedEof,
    io::ErrorKind::InvalidData,
];

pub(crate) fn kind_code(k: io::ErrorKind) -> u8 {
    KINDS.iter().position(|&x| x == k).unwrap_or(0) as u8
}

pub(crate) fn kind_of(code: u8) -> io::ErrorKind {
    KINDS
        .get(code as usize)
        .copied()
        .unwrap_or(io::ErrorKind::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_and_lengths_are_capped() {
        let mut buf = Vec::new();
        write_frame(&mut buf, &[b"ab", b"cde"]).unwrap_or_else(|e| panic!("{e}"));
        let frame = read_frame(&mut &buf[..], 8).ok().flatten();
        assert_eq!(frame.as_deref().map(|f| &f[..]), Some(&b"abcde"[..]));
        assert!(read_frame(&mut &buf[..], 4).is_err(), "over the cap");
        assert!(matches!(read_frame(&mut &b""[..], 8), Ok(None)));
        assert!(read_frame(&mut &b"\x05\0"[..], 8).is_err(), "a cut length");
        assert!(
            read_frame(&mut &b"\x05\0\0\0ab"[..], 8).is_err(),
            "a cut body"
        );
        assert!(
            read_frame(&mut &b"\0\0\0\0"[..], 8).is_err(),
            "an empty frame"
        );
    }

    #[test]
    fn fields_round_trip_and_short_frames_fail() {
        let params = BTreeMap::from([
            ("a".to_string(), ParamValue::Str("x".into())),
            ("b".to_string(), ParamValue::Int(-3)),
            ("c".to_string(), ParamValue::Bytes(vec![1, 2])),
        ]);
        let limits = Limits::default();
        let mut e = Enc::default();
        e.params(params.iter())
            .limits(&limits)
            .error(&ScriptError::Trap("t\nx".into()))
            .opt_u64(Some(9));
        let mut d = Dec(&e.0);
        assert_eq!(d.params().ok(), Some(params));
        assert_eq!(d.limits().ok(), Some(limits));
        assert_eq!(d.error().ok(), Some(ScriptError::Trap("t x".into())));
        assert_eq!(d.opt_u64().ok(), Some(Some(9)));
        assert!(d.end().is_ok());
        // A length that promises more than the frame holds.
        assert!(Dec(&[9, 0, 0, 0, 1]).bytes().is_err());
        assert!(Dec(&[3]).u32().is_err());
    }
}
