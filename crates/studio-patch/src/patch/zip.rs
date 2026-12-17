//! The ZIP container of a patch: the two entries' local headers, data, central directory and its end, in the plain
//! (not ZIP64) form, as Ionic.Zip writes it for the old tools. Written Stored; read Stored or Deflate.

use std::fs::File;

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

use crate::error::{FormatError, Result};
use crate::fileio::read_exact_at;
use crate::sah::build::{PIECE, Sink};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
pub(super) const LOCAL_LEN: u64 = 30;
pub(super) const CENTRAL_LEN: u64 = 46;
pub(super) const END_LEN: u64 = 22;
/// The entries of a patch: update.sah and update.saf.
const ENTRIES: u16 = 2;
/// The most a central directory of [`ENTRIES`] entries holds: each a fixed part and a name, extra and comment of at most
/// 65,535 bytes.
const MAX_CENTRAL: u64 = ENTRIES as u64 * (CENTRAL_LEN + 3 * 0xFFFF);
pub(super) const STORED: u16 = 0;
pub(super) const DEFLATE: u16 = 8;
/// "Version 1.0": what a Stored entry needs to be read; made by 2.0 on MS-DOS's file system, as Windows tools write.
const NEEDED: u16 = 10;
const MADE_BY: u16 = 20;
/// The archive bit, as Windows gives a new file.
const ARCHIVE: u32 = 0x20;
/// The general purpose flags of an encrypted entry (bit 0, and bit 6 for strong encryption).
pub(super) const ENCRYPTED: u16 = 1 | 1 << 6;

/// The CRC-32 a ZIP keeps (zlib's: reflected 0xEDB88320, all ones in and out), fed a piece at a time.
#[derive(Clone, Copy)]
pub struct Crc(u32);

const TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut bit = 0;
        while bit < 8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
            bit += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

impl Default for Crc {
    fn default() -> Self {
        Self(u32::MAX)
    }
}

impl Crc {
    pub fn update(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 >> 8) ^ TABLE[((self.0 ^ u32::from(byte)) & 0xFF) as usize];
        }
    }

    pub fn value(self) -> u32 {
        !self.0
    }
}

/// An entry as the central directory names it, with where its data starts (after its local header).
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub name: Vec<u8>,
    pub flags: u16,
    pub method: u16,
    pub crc: u32,
    pub packed: u32,
    pub size: u32,
    pub data: u64,
}

/// An entry being written: its name, CRC-32, size and where its local header lies.
pub(super) struct Written<'a> {
    pub name: &'a [u8],
    pub crc: u32,
    pub size: u32,
    pub local: u32,
}

/// The MS-DOS date and time a ZIP keeps, of `at` as the studio names a moment (`2026-12-11 14.05.33`, local time);
/// 1980-01-01 00:00, the first a ZIP can say, when `at` is not of that form.
pub(super) fn dos_time(at: &str) -> (u16, u16) {
    let n: Vec<u16> = (at.split(|c: char| !c.is_ascii_digit()))
        .filter_map(|s| s.parse().ok())
        .collect();
    match n[..] {
        [y, mo, d, h, mi, s]
            if (1980..=2107).contains(&y)
                && (1..=12).contains(&mo)
                && (1..=31).contains(&d)
                && h < 24
                && mi < 60
                && s < 60 =>
        {
            (
                ((y - 1980) << 9) | (mo << 5) | d,
                (h << 11) | (mi << 5) | (s / 2),
            )
        }
        _ => ((1 << 5) | 1, 0),
    }
}

/// A Stored entry's local header.
pub(super) fn local_header(entry: &Written<'_>, (date, time): (u16, u16)) -> Vec<u8> {
    let mut out = Vec::with_capacity(LOCAL_LEN as usize + entry.name.len());
    out.extend(LOCAL.to_le_bytes());
    for half in [NEEDED, 0, STORED, time, date] {
        out.extend(half.to_le_bytes());
    }
    for word in [entry.crc, entry.size, entry.size] {
        out.extend(word.to_le_bytes());
    }
    out.extend((entry.name.len() as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(entry.name);
    out
}

/// Where a local header keeps its CRC-32, from its start.
pub(super) const LOCAL_CRC: u64 = 14;

/// The central directory of the Stored `entries`, at `at`, and its end.
pub(super) fn central(entries: &[Written<'_>], at: u32, (date, time): (u16, u16)) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        out.extend(CENTRAL.to_le_bytes());
        for half in [MADE_BY, NEEDED, 0, STORED, time, date] {
            out.extend(half.to_le_bytes());
        }
        for word in [entry.crc, entry.size, entry.size] {
            out.extend(word.to_le_bytes());
        }
        // Name length, extra and comment lengths, the disk it starts on, internal attributes.
        for half in [entry.name.len() as u16, 0, 0, 0, 0] {
            out.extend(half.to_le_bytes());
        }
        out.extend(ARCHIVE.to_le_bytes());
        out.extend(entry.local.to_le_bytes());
        out.extend(entry.name);
    }
    let size = out.len() as u32;
    out.extend(END.to_le_bytes());
    let count = entries.len() as u16;
    for half in [0, 0, count, count] {
        out.extend(half.to_le_bytes());
    }
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn bad(why: impl Into<String>) -> FormatError {
    FormatError::invalid(why.into())
}

fn half(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn read_at(file: &File, at: u64, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    read_exact_at(file, at, &mut buf).map_err(|e| bad(format!("it could not be read: {e}")))?;
    Ok(buf)
}

const ZIP64: &str = "it is in the ZIP64 form (for a ZIP over 4 GiB or 65,535 entries), which EP4's updater is not known \
                     to read, so the studio does not read it";

/// Every entry of the ZIP `file` of `len` bytes, as its central directory names them, each checked against its local
/// header (the same name, its data inside the file before the directory). Refused: no end of a central directory, more
/// than one disk, the ZIP64 form, a directory that does not hold what its end says.
pub(super) fn entries(file: &File, len: u64) -> Result<Vec<Entry>> {
    if len < END_LEN {
        return Err(bad("it is not a ZIP file: it is too short"));
    }
    let tail_len = len.min(END_LEN + 0xFFFF);
    let tail = read_at(file, len - tail_len, tail_len as usize)?;
    let end = (0..=tail.len() - END_LEN as usize)
        .rev()
        .find(|&i| {
            word(&tail, i) == END
                && i + END_LEN as usize + usize::from(half(&tail, i + 20)) == tail.len()
        })
        .ok_or_else(|| {
            bad("it is not a ZIP file: the end of its central directory is not there")
        })?;
    let at_end = len - tail_len + end as u64;
    let e = &tail[end..];
    let (disk, start_disk, here, count) = (half(e, 4), half(e, 6), half(e, 8), half(e, 10));
    let (size, at) = (word(e, 12), word(e, 16));
    if count == u16::MAX || size == u32::MAX || at == u32::MAX {
        return Err(bad(ZIP64));
    }
    if disk != 0 || start_disk != 0 || here != count {
        return Err(bad("it spans more than one disk, which a patch never does"));
    }
    // Checked from the end record, so a lying size is never read into memory.
    if count != ENTRIES {
        return Err(bad(format!(
            "it holds {count} ZIP entries: a patch holds 2, update.sah and update.saf"
        )));
    }
    if u64::from(size) > MAX_CENTRAL {
        return Err(bad(format!(
            "its central directory says it is {size} bytes, more than 2 entries can be: the file is damaged"
        )));
    }
    if u64::from(at) + u64::from(size) > at_end {
        return Err(bad(
            "its central directory lies past its end: the file is damaged",
        ));
    }
    let dir = read_at(file, u64::from(at), size as usize)?;
    let mut out = Vec::new();
    let mut i = 0usize;
    for _ in 0..count {
        if i + CENTRAL_LEN as usize > dir.len() || word(&dir, i) != CENTRAL {
            return Err(bad(
                "its central directory holds less than its end says: the file is damaged",
            ));
        }
        let d = &dir[i..];
        let (names, extra, comment) = (
            usize::from(half(d, 28)),
            usize::from(half(d, 30)),
            usize::from(half(d, 32)),
        );
        let next = i + CENTRAL_LEN as usize + names + extra + comment;
        if next > dir.len() {
            return Err(bad(
                "its central directory holds less than its end says: the file is damaged",
            ));
        }
        let (packed, unpacked, local) = (word(d, 20), word(d, 24), word(d, 42));
        if [packed, unpacked, local].contains(&u32::MAX) {
            return Err(bad(ZIP64));
        }
        let name = d[CENTRAL_LEN as usize..CENTRAL_LEN as usize + names].to_vec();
        let data = data_of(file, u64::from(local), &name, packed, u64::from(at))?;
        out.push(Entry {
            name,
            flags: half(d, 8),
            method: half(d, 10),
            crc: word(d, 16),
            packed,
            size: unpacked,
            data,
        });
        i = next;
    }
    if i != dir.len() {
        return Err(bad(
            "its central directory holds more than its end says: the file is damaged",
        ));
    }
    Ok(out)
}

/// Where the data of the entry `name` starts, from its local header at `local`: refused when the header is not there,
/// names another entry, or its data passes `before` (the central directory).
fn data_of(file: &File, local: u64, name: &[u8], packed: u32, before: u64) -> Result<u64> {
    let damaged =
        || bad("an entry's local header does not match the central directory: the file is damaged");
    if local + LOCAL_LEN > before {
        return Err(damaged());
    }
    let head = read_at(file, local, LOCAL_LEN as usize)?;
    let (names, extra) = (u64::from(half(&head, 26)), u64::from(half(&head, 28)));
    if word(&head, 0) != LOCAL || names != name.len() as u64 {
        return Err(damaged());
    }
    let data = local + LOCAL_LEN + names + extra;
    if data + u64::from(packed) > before || read_at(file, local + LOCAL_LEN, name.len())? != name {
        return Err(damaged());
    }
    Ok(data)
}

/// Gives `sink` the bytes of `entry` of the ZIP `file`, inflated when it is Deflate, a piece at a time; refused when it
/// does not give its size or its CRC-32 (`what` names it).
pub(super) fn data(file: &File, entry: &Entry, what: &str, sink: &mut Sink<'_>) -> Result<()> {
    let mut crc = Crc::default();
    let mut got = 0u64;
    let size = u64::from(entry.size);
    let mut give = |piece: &[u8]| -> Result<()> {
        got += piece.len() as u64;
        if got > size {
            return Err(bad(format!(
                "{what} gives more than the {size} bytes it says it holds: the file is damaged"
            )));
        }
        crc.update(piece);
        sink(piece)
    };
    match entry.method {
        STORED => {
            let mut done = 0u64;
            while done < u64::from(entry.packed) {
                let piece = (u64::from(entry.packed) - done).min(PIECE as u64) as usize;
                give(&read_at(file, entry.data + done, piece)?)?;
                done += piece as u64;
            }
        }
        _ => inflated(file, entry, what, &mut give)?,
    }
    if got != size || crc.value() != entry.crc {
        return Err(bad(format!(
            "{what} does not give the bytes its CRC-32 and size say: the file is damaged"
        )));
    }
    Ok(())
}

/// The Deflate data of `entry`, inflated a piece at a time into `give` (miniz_oxide).
fn inflated(file: &File, entry: &Entry, what: &str, give: &mut Sink<'_>) -> Result<()> {
    const IN: usize = 1 << 16;
    let broken = || bad(format!("{what} does not inflate: the file is damaged"));
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let mut out = vec![0u8; IN];
    let (mut input, mut pos) = (Vec::new(), 0usize);
    let mut left = u64::from(entry.packed);
    loop {
        if pos == input.len() && left > 0 {
            let n = left.min(IN as u64) as usize;
            input = read_at(file, entry.data + u64::from(entry.packed) - left, n)?;
            pos = 0;
            left -= n as u64;
        }
        let step = inflate(&mut state, &input[pos..], &mut out, MZFlush::None);
        pos += step.bytes_consumed;
        give(&out[..step.bytes_written])?;
        match step.status {
            Ok(MZStatus::StreamEnd) => return Ok(()),
            Ok(_) | Err(MZError::Buf) => {
                // No progress is only waiting for more input: when none is left, or some is and it was not taken, the
                // stream is cut short or broken.
                let stuck = step.bytes_consumed == 0 && step.bytes_written == 0;
                if stuck && (pos < input.len() || left == 0) {
                    return Err(broken());
                }
            }
            Err(_) => return Err(broken()),
        }
    }
}
