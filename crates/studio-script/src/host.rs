//! The host side of a run, shared by both languages: reading the inputs, collecting the output, holding the caps.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Write};

use zeroize::{Zeroize, Zeroizing};

use crate::{Inputs, Limits, Output, ParamValue, ScriptError, text};

/// Bytes the host may move for a script (reads, output, entries) per unit of fuel.
pub const IO_BYTES_PER_FUEL: u64 = 8;
/// Host memory an output entry costs beyond its name and bytes (the `Vec`s, the `String`s and the set node), counted
/// against [`crate::Limits::max_buffered`].
const ENTRY_OVERHEAD: usize = 128;
/// A reader that reports `Interrupted` more often than this in one read fails it (`Io`).
const MAX_INTERRUPTED: u32 = 8;
/// Longest entry name a script may add.
pub const MAX_ENTRY_NAME: usize = 1024;
/// Longest byte parameter (an IV, a nonce) a script may pass to a host primitive.
pub const MAX_PRIMITIVE_PARAM: usize = 4096;

/// Zeroes the bytes and strings of `params` (copies of possible key material) before they are dropped.
pub(crate) fn wipe(params: &mut [ParamValue]) {
    for p in params {
        match p {
            ParamValue::Bytes(b) => b.zeroize(),
            ParamValue::Str(s) => s.zeroize(),
            ParamValue::Int(i) => *i = 0,
        }
    }
}

/// Random-access bytes, so a multi-GB archive streams instead of being loaded.
pub trait ReadAt {
    fn len(&self) -> u64;
    /// Reads up to `buf.len()` bytes at `offset`; 0 at or past the end.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize>;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl ReadAt for &[u8] {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(rest) = usize::try_from(offset).ok().and_then(|o| self.get(o..)) else {
            return Ok(0);
        };
        let n = rest.len().min(buf.len());
        if let (Some(dst), Some(src)) = (buf.get_mut(..n), rest.get(..n)) {
            dst.copy_from_slice(src);
        }
        Ok(n)
    }
}

impl ReadAt for Vec<u8> {
    fn len(&self) -> u64 {
        self.as_slice().len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        self.as_slice().read_at(offset, buf)
    }
}

/// Which input a read is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Src {
    Archive,
    Companion,
    Input,
}

pub(crate) struct Session<'s> {
    pub(crate) inputs: Inputs<'s>,
    pub(crate) limits: Limits,
    sink: Option<&'s mut dyn Write>,
    out: Zeroizing<Vec<u8>>,
    written: u64,
    entries: Vec<(String, Vec<u8>)>,
    /// Entry names as compared for clashes (see [`folded`]).
    names: BTreeSet<String>,
    buffered: usize,
    io_left: u64,
}

impl<'s> Session<'s> {
    pub(crate) fn new(
        inputs: &Inputs<'s>,
        limits: &Limits,
        sink: Option<&'s mut dyn Write>,
    ) -> Self {
        Session {
            inputs: *inputs,
            limits: *limits,
            sink,
            out: Zeroizing::new(Vec::new()),
            written: 0,
            entries: Vec::new(),
            names: BTreeSet::new(),
            buffered: 0,
            io_left: limits.fuel.saturating_mul(IO_BYTES_PER_FUEL),
        }
    }

    pub(crate) fn source(&self, src: Src) -> Option<&'s dyn ReadAt> {
        match src {
            Src::Archive => Some(self.inputs.archive),
            Src::Companion => self.inputs.companion,
            Src::Input => self.inputs.input,
        }
    }

    pub(crate) fn charge(&mut self, bytes: usize) -> Result<(), ScriptError> {
        self.io_left = self
            .io_left
            .checked_sub(bytes as u64)
            .ok_or(ScriptError::OutOfFuel)?;
        Ok(())
    }

    /// Fills `buf` from `src` at `offset` as far as the input goes; the bytes read. A missing input reads nothing.
    pub(crate) fn read(
        &mut self,
        src: Src,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, ScriptError> {
        self.charge(buf.len())?;
        let Some(input) = self.source(src) else {
            return Ok(0);
        };
        let mut filled = 0usize;
        let mut interrupted = 0u32;
        while let (Some(rest), Some(at)) =
            (buf.get_mut(filled..), offset.checked_add(filled as u64))
        {
            if rest.is_empty() {
                break;
            }
            match input.read_at(at, rest) {
                Ok(0) => break,
                Ok(n) => filled += n.min(rest.len()),
                Err(e) if e.kind() == ErrorKind::Interrupted && interrupted < MAX_INTERRUPTED => {
                    interrupted += 1;
                }
                Err(e) => {
                    return Err(ScriptError::Io(format!(
                        "reading the input failed ({})",
                        e.kind()
                    )));
                }
            }
        }
        Ok(filled)
    }

    pub(crate) fn write(&mut self, data: &[u8]) -> Result<(), ScriptError> {
        if !self.entries.is_empty() {
            return Err(both());
        }
        self.charge(data.len())?;
        let written = self
            .written
            .checked_add(data.len() as u64)
            .ok_or(ScriptError::OutputTooLarge)?;
        match self.sink.as_mut() {
            Some(sink) => {
                if written > self.limits.max_output {
                    return Err(ScriptError::OutputTooLarge);
                }
                sink.write_all(data).map_err(|e| {
                    ScriptError::Io(format!("writing the output failed ({})", e.kind()))
                })?;
            }
            None => {
                self.hold(data.len())?;
                self.out.extend_from_slice(data);
            }
        }
        self.written = written;
        Ok(())
    }

    pub(crate) fn add_entry(&mut self, name: &str, data: &[u8]) -> Result<(), ScriptError> {
        if self.written > 0 {
            return Err(both());
        }
        if self.entries.len() >= self.limits.max_entries {
            return Err(ScriptError::OutputTooLarge);
        }
        if !entry_name_ok(name) {
            return Err(ScriptError::Trap(format!(
                "entry name{} is not a plain relative path",
                self.quote(name)
            )));
        }
        // Folding and the clash checks walk the name once per folder in it, each a set lookup (measured: about
        // 4 bytes of the I/O budget per byte compared keeps the time near the fuel's 1 ns per unit).
        let folders = name.matches(['/', '\\']).count().saturating_add(1);
        self.charge(name.len().saturating_mul(folders).saturating_mul(4))?;
        let key = folded(name);
        if self.clashes(&key) {
            return Err(ScriptError::Trap(format!(
                "entry name{} is already used as a file or a folder (names compare without case)",
                self.quote(name)
            )));
        }
        self.charge(data.len())?;
        self.hold(
            data.len()
                .saturating_add(name.len())
                .saturating_add(key.len())
                .saturating_add(ENTRY_OVERHEAD),
        )?;
        self.names.insert(key);
        self.entries.push((name.to_owned(), data.to_vec()));
        Ok(())
    }

    /// Whether `key` (folded) is taken: the same name, a file under it as a folder, or a file where it needs a folder.
    fn clashes(&self, key: &str) -> bool {
        let folder = format!("{key}/");
        self.names.contains(key)
            || self
                .names
                .range(folder.clone()..)
                .next()
                .is_some_and(|n| n.starts_with(&folder))
            || key
                .match_indices('/')
                .any(|(i, _)| key.get(..i).is_some_and(|p| self.names.contains(p)))
    }

    /// ` "name"` for an error message, or nothing when the run holds keys (the name is the script's text).
    fn quote(&self, name: &str) -> String {
        if self.keyed() {
            String::new()
        } else {
            format!(" {:?}", self.sanitize(name))
        }
    }

    /// Whether the run was given anything that may be secret: key bytes, any non-empty parameter (a password is
    /// a string, a PIN an integer) or any entry field.
    pub(crate) fn keyed(&self) -> bool {
        let filled = |v: &ParamValue| match v {
            ParamValue::Str(s) => !s.is_empty(),
            ParamValue::Bytes(b) => !b.is_empty(),
            ParamValue::Int(_) => true,
        };
        self.inputs.keys.iter().any(|(_, k)| !k.is_empty())
            || self.inputs.params.values().any(filled)
            || self.inputs.entry.is_some_and(|e| !e.extra.is_empty())
    }

    /// Runs the host primitive `name` on `data`. A refusal or the primitive's own error is [`ScriptError::Io`]
    /// (the script may handle it), its text cleaned like the script's own.
    pub(crate) fn apply(
        &mut self,
        name: &str,
        key: Option<usize>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), ScriptError> {
        self.charge(data.len())?;
        let refused = |m: &str| ScriptError::Io(m.into());
        let primitives = self
            .inputs
            .primitives
            .ok_or_else(|| refused("no cipher primitives are offered here"))?;
        if params
            .iter()
            .any(|p| matches!(p, ParamValue::Bytes(b) if b.len() > MAX_PRIMITIVE_PARAM))
        {
            return Err(refused("a primitive parameter is too long"));
        }
        let key = match key {
            None => None,
            Some(i) => Some(
                self.inputs
                    .keys
                    .get(i)
                    .map(|(_, k)| *k)
                    .ok_or_else(|| refused("no such key"))?,
            ),
        };
        primitives.apply(name, key, params, data).map_err(|m| {
            ScriptError::Io(self.sanitize(&format!("the primitive {name} failed: {m}")))
        })
    }

    fn hold(&mut self, bytes: usize) -> Result<(), ScriptError> {
        self.buffered = self
            .buffered
            .checked_add(bytes)
            .filter(|&b| b <= self.limits.max_buffered)
            .ok_or(ScriptError::OutputTooLarge)?;
        Ok(())
    }

    /// A message from the script, safe to show.
    pub(crate) fn sanitize(&self, msg: &str) -> String {
        if self.keyed() {
            return text::WITHHELD.into();
        }
        text::sanitize(msg, std::iter::empty())
    }

    /// The output. A sink is flushed first: a buffered writer's late failure is an error, not a success.
    pub(crate) fn finish(mut self) -> Result<Output, ScriptError> {
        if let Some(sink) = self.sink.as_mut() {
            sink.flush().map_err(|e| {
                ScriptError::Io(format!("writing the output failed ({})", e.kind()))
            })?;
        }
        Ok(if !self.entries.is_empty() {
            Output::Entries(self.entries)
        } else if self.sink.is_some() {
            Output::Streamed(self.written)
        } else {
            Output::Bytes(self.out)
        })
    }
}

fn both() -> ScriptError {
    ScriptError::Trap("a script either writes output or adds entries, not both".into())
}

/// An entry name as Windows compares it: separators unified, case folded.
fn folded(name: &str) -> String {
    // Upper then lower, as NTFS compares (one character to one): `ſ`, `ı`, `ς` and `µ` meet `s`, `i`, `σ`, `μ`.
    name.replace('\\', "/").to_uppercase().to_lowercase()
}

/// Non-empty, not too long, relative, and every component a name Windows can create as written: no control or
/// format characters, none of `<>:"|?*`, no empty, `.` or `..` component, none ending in `.` or a space, and no
/// device name (`CON`, `NUL`, `COM1`, ... with or without an extension).
fn entry_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_ENTRY_NAME
        && !name
            .chars()
            .any(|c| c.is_control() || is_format(c) || "<>:\"|?*".contains(c))
        && name.split(['/', '\\']).all(component_ok)
}

fn component_ok(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !DEVICES.iter().any(|d| stem.eq_ignore_ascii_case(d))
}

/// Windows device names; a component whose part before the first `.` is one of these opens the device.
const DEVICES: [&str; 30] = [
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "CONIN$",
    "CONOUT$",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// Unicode format characters (category Cf, Unicode 15): invisible marks and direction overrides that make a
/// name display as another.
fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{600}'..='\u{605}'
            | '\u{61c}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0001}'
            | '\u{e0020}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names_are_plain_relative_paths() {
        for ok in [
            "a.bin",
            "dir/sub/a.bin",
            "x\\y",
            "console.txt",
            "com10",
            "nul_x",
            "a.b.c",
            "é/日本",
        ] {
            assert!(entry_name_ok(ok), "{ok}");
        }
        for bad in [
            "", "/abs", "\\abs", "a/../b", "..", "c:x", "a//b", "a\0b", "./a",
        ] {
            assert!(!entry_name_ok(bad), "{bad:?}");
        }
        assert!(!entry_name_ok(&"a".repeat(MAX_ENTRY_NAME + 1)));
    }

    #[test]
    fn windows_device_names_and_awkward_components_are_refused() {
        for bad in [
            "CON",
            "con",
            "Con.txt",
            "dir/nul",
            "aux.tar.gz",
            "PRN",
            "com1",
            "COM9.log",
            "lpt1",
            "LpT9.x",
            "com\u{b9}",
            "CON .txt",
            "conin$",
            "a/b./c",
            "a/b /c",
            "name.",
            "name ",
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "a?b",
            "a*b",
        ] {
            assert!(!entry_name_ok(bad), "{bad:?}");
        }
        for c in [
            '\u{200b}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{feff}',
            '\u{ad}',
        ] {
            assert!(!entry_name_ok(&format!("evil{c}txt.exe")), "{:?}", c);
        }
    }

    #[test]
    fn entry_names_clash_without_case_as_files_or_folders() {
        let archive: &[u8] = b"";
        let inputs = Inputs::new(&archive, crate::Level::Sah);
        let mut s = Session::new(&inputs, &Limits::default(), None);
        for ok in ["a/b.txt", "a/c.txt", "ab", "a-b/x", "d"] {
            assert!(s.add_entry(ok, b"x").is_ok(), "{ok}");
        }
        for clash in ["A/B.TXT", "a\\b.txt", "a", "A", "d/e", "D/e/f", "a/b.txt/x"] {
            assert!(
                matches!(s.add_entry(clash, b"x"), Err(ScriptError::Trap(m)) if m.contains("already used")),
                "{clash}"
            );
        }
        assert_eq!(s.entries.len(), 5);
        // Letters NTFS folds together that `to_lowercase` alone keeps apart.
        for (first, second) in [
            ("s.txt", "ſ.txt"),
            ("i.txt", "ı.txt"),
            ("σ.txt", "ς.txt"),
            ("µ.txt", "μ.txt"),
        ] {
            assert!(s.add_entry(first, b"x").is_ok(), "{first}");
            assert!(
                matches!(s.add_entry(second, b"x"), Err(ScriptError::Trap(m)) if m.contains("already used")),
                "{second}"
            );
        }
    }

    #[test]
    fn entry_name_work_is_charged() {
        let archive: &[u8] = b"";
        let inputs = Inputs::new(&archive, crate::Level::Sah);
        let limits = Limits {
            fuel: 1000,
            ..Limits::default()
        };
        let mut s = Session::new(&inputs, &limits, None);
        // 8000 bytes of I/O budget: a 199-byte name with 100 folders costs 79,600.
        let deep = "a/".repeat(99) + "b";
        assert_eq!(s.add_entry(&deep, b""), Err(ScriptError::OutOfFuel));
    }

    #[test]
    fn byte_parameters_and_entry_fields_count_as_key_material() {
        let archive: &[u8] = b"";
        let params =
            std::collections::BTreeMap::from([("iv".to_string(), ParamValue::Bytes(vec![1]))]);
        let mut inputs = Inputs::new(&archive, crate::Level::Sah);
        inputs.params = &params;
        assert!(Session::new(&inputs, &Limits::default(), None).keyed());
        let empty =
            std::collections::BTreeMap::from([("iv".to_string(), ParamValue::Bytes(vec![]))]);
        inputs.params = &empty;
        assert!(!Session::new(&inputs, &Limits::default(), None).keyed());
        // A password is a string, a PIN an integer.
        for v in [ParamValue::Str("hunter2pass".into()), ParamValue::Int(0)] {
            let p = std::collections::BTreeMap::from([("pw".to_string(), v)]);
            let mut with = inputs;
            with.params = &p;
            let s = Session::new(&with, &Limits::default(), None);
            assert!(s.keyed());
            assert_eq!(s.sanitize("hunter2pass"), crate::text::WITHHELD);
        }
        let entry = crate::EntryMeta {
            extra: std::collections::BTreeMap::from([(
                "salt".to_string(),
                ParamValue::Bytes(vec![9]),
            )]),
            ..crate::EntryMeta::default()
        };
        inputs.entry = Some(&entry);
        let s = Session::new(&inputs, &Limits::default(), None);
        assert!(s.keyed());
        assert_eq!(s.sanitize("secret 9"), crate::text::WITHHELD);
    }

    #[test]
    fn a_keyed_run_does_not_quote_a_bad_entry_name() {
        let archive: &[u8] = b"";
        let keys = [("k".to_string(), &b"\x01\x02\x03"[..])];
        let mut inputs = Inputs::new(&archive, crate::Level::Sah);
        inputs.keys = &keys;
        let mut s = Session::new(&inputs, &Limits::default(), None);
        match s.add_entry("1,2,3:", b"") {
            Err(ScriptError::Trap(m)) => assert!(!m.contains("1,2,3"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn slices_read_at_any_offset_without_panicking() {
        let data: &[u8] = b"hello";
        let mut buf = [0u8; 8];
        assert_eq!(data.read_at(3, &mut buf).ok(), Some(2));
        assert_eq!(&buf[..2], b"lo");
        assert_eq!(data.read_at(5, &mut buf).ok(), Some(0));
        assert_eq!(data.read_at(u64::MAX, &mut buf).ok(), Some(0));
    }
}
