//! Label files: `world\<map>.txt` and its language copies `world\<map>_<language>.txt` beside the `.wld`. One line per
//! label: the named box's row, a TAB, the name shown. Most are UTF-16 text with the FF FE mark; real clients also
//! carry them without the mark, in UTF-8 or in the client's ANSI code page, and some lines have stray characters before
//! the row (`w0<TAB>name`). The row counts every named box of the map, so taking a box out moves the rows after it:
//! [`relabel`] points each line at its box's new row and drops the lines of a box taken out (no box would hold them;
//! kept, they would rename the box that slid into the row). A file is written back in the encoding it came in, and a
//! line whose row cannot be read is kept exactly as it was.

/// Whether `path` is a label file of the map `wld` (both client paths, `\` or `/`, any case): the same folder, and
/// `<map>.txt` or `<map>_<anything>.txt`.
pub fn is_label_of(wld: &str, path: &str) -> bool {
    let split = |p: &str| {
        let p = p.replace('\\', "/").to_ascii_lowercase();
        match p.rsplit_once('/') {
            Some((dir, file)) => (dir.to_owned(), file.to_owned()),
            None => (String::new(), p),
        }
    };
    let ((wdir, wfile), (dir, file)) = (split(wld), split(path));
    let (Some(map), Some(stem)) = (wfile.strip_suffix(".wld"), file.strip_suffix(".txt")) else {
        return false;
    };
    !map.is_empty()
        && dir == wdir
        && (stem == map || stem.strip_prefix(map).is_some_and(|r| r.starts_with('_')))
}

/// How a label file's text is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-16, little-endian unless `big`; `mark` when it starts with its byte order mark.
    Utf16 { big: bool, mark: bool },
    /// One byte or more per character, ASCII below 0x80: the ANSI code pages and UTF-8 (`mark`: EF BB BF first).
    /// Rows, TABs and line ends are ASCII and no other byte of these encodings is one, so the text is never decoded.
    Bytes { mark: bool },
}

/// A label file's text: its encoding, its code units after any mark, and a stray last byte of UTF-16 text.
pub struct Text {
    pub encoding: Encoding,
    pub units: Vec<u16>,
    pub tail: Option<u8>,
}

/// The text of `bytes`. With no mark it is UTF-16 only when zero bytes take at least half of one side of the byte pairs
/// (and more of it than of the other): the high bytes of its ASCII rows, TABs and line ends; big-endian when that side
/// is the first of each pair. A stray zero in ANSI or UTF-8 text (every real label file without a mark has none, and
/// every real UTF-16 one has its mark) leaves it one byte per unit, so it is never read as UTF-16.
pub fn decode(bytes: &[u8]) -> Text {
    let utf16 = |b: &[u8], big: bool, mark: bool| {
        let (pairs, odd) = b.as_chunks::<2>();
        Text {
            encoding: Encoding::Utf16 { big, mark },
            units: (pairs.iter())
                .map(|c| {
                    if big {
                        u16::from_be_bytes(*c)
                    } else {
                        u16::from_le_bytes(*c)
                    }
                })
                .collect(),
            tail: odd.first().copied(),
        }
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, false, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, true, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return bytes_text(rest, true);
    }
    let pairs = bytes.as_chunks::<2>().0;
    let zeros = |at: usize| pairs.iter().filter(|c| c[at] == 0).count();
    let (first, second) = (zeros(0), zeros(1));
    if first.max(second) * 2 >= pairs.len() && first != second {
        return utf16(bytes, first > second, false);
    }
    bytes_text(bytes, false)
}

fn bytes_text(b: &[u8], mark: bool) -> Text {
    Text {
        encoding: Encoding::Bytes { mark },
        units: b.iter().map(|&b| u16::from(b)).collect(),
        tail: None,
    }
}

/// `text` as bytes, as [`decode`] read them.
pub fn encode(text: &Text) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.units.len() * 2 + 3);
    match text.encoding {
        Encoding::Utf16 { big, mark } => {
            if mark {
                out.extend(if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] });
            }
            for &u in &text.units {
                out.extend(if big {
                    u.to_be_bytes()
                } else {
                    u.to_le_bytes()
                });
            }
        }
        Encoding::Bytes { mark } => {
            if mark {
                out.extend([0xEF, 0xBB, 0xBF]);
            }
            // Every unit came from a byte, and the rows written are ASCII digits.
            out.extend(text.units.iter().map(|&u| u as u8));
        }
    }
    out.extend(text.tail);
    out
}

const TAB: u16 = 0x09;

fn digit(u: &u16) -> bool {
    (0x30..=0x39).contains(u)
}

/// Where a line's row lies (`start`, `len`) and the row; `None` when it names none the studio can read: a blank line,
/// or text that is no row. The row is the digits first on the line after white space, or, for a line with stray
/// characters before it, the digits just before its first TAB with no other digit before them.
pub fn row_of(line: &[u16]) -> Option<(usize, usize, usize)> {
    let space = |u: &u16| matches!(*u, 0x20 | 0x09 | 0x0D | 0x0A);
    let lead = line.iter().take_while(|u| space(u)).count();
    let first = line[lead..].iter().take_while(|u| digit(u)).count();
    let (start, len) = if first > 0 {
        (lead, first)
    } else {
        let tab = lead + line[lead..].iter().position(|&u| u == TAB)?;
        let len = line[..tab].iter().rev().take_while(|u| digit(u)).count();
        let stray = &line[lead..tab - len];
        // A sign before the digits makes them no row (`-1`).
        if len == 0 || stray.iter().any(digit) || stray.last() == Some(&0x2D) {
            return None;
        }
        (tab - len, len)
    };
    let text: String = line[start..start + len]
        .iter()
        .map(|&u| char::from(u as u8))
        .collect();
    Some((start, len, text.parse().ok()?))
}

/// The label file `bytes` with every line re-pointed by `moved` (a named box's row before, its row now or `None` when
/// taken out), written back in its own encoding; `None` when nothing changes. A line naming a row past `moved`, or no
/// row the studio can read, is kept exactly as it was.
pub fn relabel(bytes: &[u8], moved: &[Option<usize>]) -> Option<Vec<u8>> {
    let text = decode(bytes);
    let mut out: Vec<u16> = Vec::with_capacity(text.units.len());
    let mut changed = false;
    for line in text.units.split_inclusive(|&u| u == 0x0A) {
        let read = row_of(line)
            .and_then(|(start, len, row)| moved.get(row).map(|m| (start, len, row, *m)));
        match read {
            Some((_, _, _, None)) => changed = true,
            Some((start, len, row, Some(now))) if now != row => {
                out.extend(&line[..start]);
                out.extend(now.to_string().bytes().map(u16::from));
                out.extend(&line[start + len..]);
                changed = true;
            }
            _ => out.extend(line),
        }
    }
    changed.then(|| encode(&Text { units: out, ..text }))
}

/// Whether `bytes` reads as a label file: blank, or a line names a row.
pub fn is_label_text(bytes: &[u8]) -> bool {
    let units = decode(bytes).units;
    let blank = |l: &[u16]| l.iter().all(|u| matches!(*u, 0x20 | 0x09 | 0x0D));
    let mut lines = units.split(|&u| u == 0x0A);
    lines.clone().all(blank) || lines.any(|l| row_of(l).is_some())
}

/// The lines of the label file `bytes` naming a row past the last of `count` named boxes: (line, from 1; the row).
/// They name no box; the studio keeps them, for the user to see and clean.
pub fn rows_past(bytes: &[u8], count: usize) -> Vec<(usize, usize)> {
    let units = decode(bytes).units;
    (units.split(|&u| u == 0x0A).enumerate())
        .filter_map(|(n, l)| row_of(l).map(|(_, _, row)| (n + 1, row)))
        .filter(|&(_, row)| row >= count)
        .collect()
}

/// Where each named box of a map with `count` of them lies after `ops` in order (`Some(true)`: one added after the last,
/// `Some(false)`: row `k` taken out); `None` for a box taken out.
pub fn moved_rows(
    count: usize,
    ops: impl IntoIterator<Item = (bool, usize)>,
) -> Vec<Option<usize>> {
    // Each row now, by the row it had before (`None`: a box added since).
    let mut now: Vec<Option<usize>> = (0..count).map(Some).collect();
    for (added, row) in ops {
        if added {
            now.push(None);
        } else if row < now.len() {
            now.remove(row);
        }
    }
    let mut moved = vec![None; count];
    for (at, was) in now.iter().enumerate() {
        if let Some(was) = was {
            moved[*was] = Some(at);
        }
    }
    moved
}
