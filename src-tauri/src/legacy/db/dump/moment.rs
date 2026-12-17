//! Dates and times as text: one spelling of each, and what a column would lose of one.

use super::kind::Kind;
use crate::legacy::setup::Engine;

/// Whether a column of `kind` in `to` changes the time `text`: it keeps fewer digits of a second, or, SQL Server's
/// `datetime`, only every third thousandth.
pub(super) fn cut(kind: Kind, to: Engine, text: &str) -> bool {
    let Some(all) = (to != Engine::Sqlite && kind != kind.exact())
        .then(|| moment(kind.exact(), text))
        .flatten()
    else {
        return false;
    };
    let grid = to == Engine::SqlServer && kind == Kind::DateTime;
    let off = |part: &str| part.len() == 3 && !part.ends_with(['3', '7']);
    moment(kind, text).as_ref() != Some(&all)
        || (grid && all.split_once('.').is_some_and(|(_, part)| off(part)))
}

/// Whether `text` is a time of another zone than UTC.
pub(super) fn zoned(text: &str) -> bool {
    moment(Kind::Offset(0), text).is_some_and(|t| !t.ends_with("+00:00") && !t.ends_with("-00:00"))
}

/// A date, time or both as ISO 8601 writes it (`2026-12-16T01:02:03.5`), as `kind` has it; `None` when `text` is not
/// one, or holds a part the kind has no place for.
pub(super) fn moment(kind: Kind, text: &str) -> Option<String> {
    let text = text.trim();
    let digits = match kind {
        Kind::DateTime => 3,
        Kind::DateTime2(p) | Kind::Time(p) | Kind::Offset(p) => usize::from(p),
        _ => 0,
    };
    if let Kind::Time(_) = kind {
        return clock(text, digits);
    }
    let (date, rest) = (text.get(..10)?, text.get(10..)?);
    let shape = |at: usize, b: u8| match at {
        4 | 7 => b == b'-',
        _ => b.is_ascii_digit(),
    };
    if !date.bytes().enumerate().all(|(at, b)| shape(at, b)) {
        return None;
    }
    let rest = match rest.strip_prefix(['T', ' ']) {
        Some(rest) => rest,
        None if rest.is_empty() => "00:00:00",
        None => return None,
    };
    let (time, zone) = match rest.find(['Z', '+', '-']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let time = clock(time.trim(), digits)?;
    match kind {
        Kind::Date => (zone.is_empty() && time == "00:00:00").then(|| date.to_owned()),
        Kind::Offset(_) => {
            let zone = match zone {
                "" | "Z" => "+00:00".to_owned(),
                z => {
                    let (sign, z) = z.split_at_checked(1)?;
                    let sign = if sign == "-" { '-' } else { '+' };
                    let (hours, minutes) = z.split_once(':').unwrap_or((z, "0"));
                    let (hours, minutes): (u8, u8) = (hours.parse().ok()?, minutes.parse().ok()?);
                    format!("{sign}{hours:02}:{minutes:02}")
                }
            };
            Some(format!("{date}T{time}{zone}"))
        }
        // `smalldatetime` holds whole minutes, and a database would round the rest.
        Kind::SmallDateTime if !time.ends_with(":00") => None,
        _ => zone.is_empty().then(|| format!("{date}T{time}")),
    }
}

/// `HH:MM:SS` and the digits of the second, at most `digits` and no zeros after the last.
fn clock(text: &str, digits: usize) -> Option<String> {
    let (time, part) = text.split_once('.').unwrap_or((text, ""));
    let mut parts = time.split(':');
    let mut two = |optional: bool| match parts.next() {
        Some(t) if t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit()) => Some(t.to_owned()),
        None if optional => Some("00".to_owned()),
        _ => None,
    };
    let (h, m, s) = (two(false)?, two(false)?, two(true)?);
    if parts.next().is_some() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = part[..part.len().min(digits)].trim_end_matches('0');
    let point = if part.is_empty() { "" } else { "." };
    Some(format!("{h}:{m}:{s}{point}{part}"))
}
