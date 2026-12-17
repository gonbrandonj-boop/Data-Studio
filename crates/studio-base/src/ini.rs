//! The lines of an `.ini` file as byte ranges: what a value's place is found with, so a change replaces only its bytes.

use std::ops::Range;

/// A line: where it starts and where its text ends (before `\r\n` or `\n`).
#[derive(Clone, Copy)]
pub struct Line {
    pub start: usize,
    pub text: usize,
}

pub fn lines(bytes: &[u8]) -> impl Iterator<Item = Line> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        let rest = bytes.get(start..).filter(|rest| !rest.is_empty())?;
        let (text, end) = match rest.iter().position(|&b| b == b'\n') {
            Some(k) if k > 0 && rest[k - 1] == b'\r' => (start + k - 1, start + k + 1),
            Some(k) => (start + k, start + k + 1),
            None => (bytes.len(), bytes.len()),
        };
        let line = Line { start, text };
        start = end;
        Some(line)
    })
}

/// `range` of `bytes` without the spaces and tabs at either end.
pub fn trim(bytes: &[u8], mut range: Range<usize>) -> Range<usize> {
    let blank = |b: u8| b == b' ' || b == b'\t';
    while range.start < range.end && blank(bytes[range.start]) {
        range.start += 1;
    }
    while range.end > range.start && blank(bytes[range.end - 1]) {
        range.end -= 1;
    }
    range
}

/// A header line's name, trimmed: `[ SET_ZONE_3 ]` is `SET_ZONE_3`.
pub fn header(bytes: &[u8], line: Line) -> Option<&[u8]> {
    let text = trim(bytes, line.start..line.text);
    if bytes[text.clone()].first() != Some(&b'[') {
        return None;
    }
    let inside = text.start + 1..text.end;
    let close = bytes[inside.clone()]
        .iter()
        .position(|&b| b == b']')
        .map_or(inside.end, |k| inside.start + k);
    Some(&bytes[trim(bytes, inside.start..close)])
}

/// A key line's key and value, trimmed; `None` for a header, a comment (`;`) and a line without `=`.
pub fn pair(bytes: &[u8], line: Line) -> Option<(Range<usize>, Range<usize>)> {
    let text = trim(bytes, line.start..line.text);
    if matches!(bytes[text.clone()].first(), None | Some(b';' | b'[')) {
        return None;
    }
    let equals = text.start + bytes[text.clone()].iter().position(|&b| b == b'=')?;
    Some((
        trim(bytes, text.start..equals),
        trim(bytes, equals + 1..line.text),
    ))
}
