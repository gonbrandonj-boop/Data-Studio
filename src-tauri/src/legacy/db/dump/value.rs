//! One value of a column, as text: the same text for the same value of any engine ([`clean`]), and its literal in a
//! script ([`literal`]). A value its column cannot hold is refused in words here, before a database cuts or rounds it.

use super::super::Value;
use super::super::script;
use super::kind::Kind;
use super::moment::moment;
use crate::legacy::setup::Engine;

/// Why a value cannot be written, to follow the name of its table, row and column.
pub(super) type Refused = String;

/// The longest number written out digit by digit.
const DIGITS: usize = 1100;

/// `text`, a value of a column of `kind`, as every engine's same value reads: no zeros that say nothing, one spelling of
/// a date. Refused when it is no value of `kind`; digits of a second past the kind's are left out ([`super::moment::cut`]).
pub(super) fn clean(kind: Kind, text: &str) -> Result<String, Refused> {
    let no = |what: &str| format!("{} is not {what}", shown(text));
    match kind {
        Kind::Int(bytes) => {
            let whole = decimal(text).filter(|d| !d.contains('.'));
            let n: i64 = whole
                .and_then(|d| d.parse().ok())
                .ok_or_else(|| no("a whole number the column can hold"))?;
            let (low, high) = range(bytes);
            match (low..=high).contains(&n) {
                true => Ok(n.to_string()),
                false => Err(format!(
                    "{n} is outside {low} to {high}, all the column holds"
                )),
            }
        }
        Kind::Bool => match text.trim().to_lowercase().as_str() {
            "1" | "t" | "true" => Ok("1".into()),
            "0" | "f" | "false" => Ok("0".into()),
            _ => Err(no("0 or 1")),
        },
        Kind::Decimal(digits) => fits(decimal(text).ok_or_else(|| no("a number"))?, digits),
        Kind::Money => fits(decimal(text).ok_or_else(|| no("a number"))?, Some((19, 4))),
        Kind::Real => real(text).ok_or_else(|| no("a number the column can hold")),
        Kind::Float => float(text).ok_or_else(|| no("a number the column can hold")),
        Kind::Text {
            len: Some(most), ..
        } if text.chars().count() > most as usize => Err(format!(
            "its text has {} letters, the column takes {most}",
            text.chars().count()
        )),
        Kind::Uuid => Ok(text.trim().trim_matches(['{', '}']).to_lowercase()),
        Kind::Bytes { len, .. } => {
            let hex = text.trim().trim_start_matches("0x");
            let bytes = hex::decode(hex).map_err(|_| no("bytes"))?;
            match len.filter(|most| bytes.len() > *most as usize) {
                Some(most) => Err(format!(
                    "it has {} bytes, the column takes {most}",
                    bytes.len()
                )),
                None => Ok(hex::encode_upper(bytes)),
            }
        }
        Kind::Date
        | Kind::DateTime
        | Kind::DateTime2(_)
        | Kind::SmallDateTime
        | Kind::Time(_)
        | Kind::Offset(_) => moment(kind, text).ok_or_else(|| no("a date or time of the column")),
        Kind::Text { .. } | Kind::RowVersion | Kind::Own(..) | Kind::Other => Ok(text.to_owned()),
    }
}

/// `text` of a column of `kind` as it is compared: [`clean`], less what the engines count as equal (the blanks that fill
/// a `char`, the minus of a zero). A value the kind cannot read is compared as it is.
pub(super) fn compared(kind: Kind, text: &str) -> String {
    let same = clean(kind, text).unwrap_or_else(|_| text.to_owned());
    match kind {
        Kind::Text { fixed: true, .. } => same.trim_end_matches(' ').to_owned(),
        Kind::Real | Kind::Float if same == "-0" => "0".to_owned(),
        _ => same,
    }
}

/// `text` of a column of `kind` as a literal of `to`. SQLite keeps whatever its file held, so what is no value of `kind`
/// goes there as the text it is; PostgreSQL reads its own dates (`infinity`, years before Christ) and its `NaN`.
pub(super) fn literal(kind: Kind, to: Engine, text: &str) -> Result<String, Refused> {
    let quoted = |t: &str| words(to, kind, t);
    // SQLite takes bytes past the length a column declares, so its file may hold them.
    let read_as = match (kind, to) {
        (Kind::Bytes { fixed, .. }, Engine::Sqlite) => Kind::Bytes { len: None, fixed },
        _ => kind,
    };
    if let (
        Kind::Text {
            len: Some(most), ..
        },
        Engine::SqlServer,
    ) = (kind, to)
        && text.encode_utf16().count() > most as usize
    {
        return Err(format!(
            "its text has {} letters as SQL Server counts them (an emoji is two), the column takes {most}",
            text.encode_utf16().count()
        ));
    }
    let value = match clean(read_as, text) {
        Ok(value) => value,
        Err(_) if to == Engine::Sqlite && !matches!(kind, Kind::Bytes { .. }) => {
            return quoted(text);
        }
        Err(why) if to == Engine::Postgres => {
            let own = match kind {
                Kind::Decimal(_) => {
                    matches!(text, "NaN" | "Infinity" | "-Infinity")
                }
                Kind::Date | Kind::DateTime2(_) | Kind::Offset(_) => {
                    text.ends_with("infinity") || text.ends_with(" BC") || year_past_9999(text)
                }
                _ => false,
            };
            return if own { quoted(text) } else { Err(why) };
        }
        Err(why) => return Err(why),
    };
    match (kind, to) {
        (Kind::Int(_), _) => Ok(value),
        (Kind::Bool, Engine::Postgres) => Ok(if value == "1" { "true" } else { "false" }.into()),
        (Kind::Bool, Engine::Sqlite) if value != text => quoted(text),
        (Kind::Bool, _) => Ok(value),
        // Text to SQLite, which keeps it whole in a column of text and makes a number of it in any other.
        (Kind::Decimal(_) | Kind::Money, Engine::Sqlite) => quoted(text),
        // The point is written where the column has one: SQL Server works out the digits of a list of rows together.
        (Kind::Decimal(Some((_, 1..))), Engine::SqlServer) if !value.contains('.') => {
            Ok(format!("{value}.0"))
        }
        (Kind::Decimal(_) | Kind::Money, _) => Ok(value),
        (Kind::Real | Kind::Float, _) => number(kind, to, &value),
        (Kind::Bytes { .. }, Engine::SqlServer) => Ok(format!("0x{value}")),
        (Kind::Bytes { .. }, Engine::Postgres) => Ok(format!("'\\x{value}'::bytea")),
        (Kind::Bytes { .. }, Engine::Sqlite) => Ok(format!("X'{value}'")),
        (Kind::DateTime, Engine::SqlServer) if value.contains('.') => {
            quoted(&format!("{value:0<23}"))
        }
        (Kind::Text { .. } | Kind::RowVersion | Kind::Own(..) | Kind::Other, _)
        | (_, Engine::Sqlite) => quoted(text),
        _ => quoted(&value),
    }
}

/// A text literal no tool that runs a script changes: no line of it starts in the text (a line `GO` ends a batch, and
/// Windows' line ends are two letters), no `$(…)`, which sqlcmd replaces, and no letter that ends a file.
fn words(to: Engine, kind: Kind, text: &str) -> Result<String, Refused> {
    let control = text.contains(|c: char| c.is_ascii_control());
    if to == Engine::Postgres && text.contains('\0') {
        return Err("it holds a NUL character, which PostgreSQL cannot hold".into());
    }
    if !control && !(to == Engine::SqlServer && text.contains("$(")) {
        let plain = script::literal(to, &Value::Text(text.to_owned()));
        // Compared with a column of a code page, an `N` text is slow: every row is converted first.
        let narrow = matches!(kind, Kind::Text { wide: false, .. }) && text.is_ascii();
        return Ok(match to == Engine::SqlServer && narrow {
            true => plain[1..].to_owned(),
            false => plain,
        });
    }
    Ok(match to {
        Engine::Postgres => {
            let mut out = String::from("E'");
            for c in text.chars() {
                match c {
                    '\'' => out.push_str("''"),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c.is_ascii_control() => out.push_str(&format!("\\x{:02X}", u32::from(c))),
                    c => out.push(c),
                }
            }
            out + "'"
        }
        Engine::SqlServer => {
            let hex: String = (text.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .map(|b| format!("{b:02X}"))
                .collect();
            format!("CAST(0x{hex} AS nvarchar(max))")
        }
        Engine::Sqlite => {
            let hex: String = text.bytes().map(|b| format!("{b:02X}")).collect();
            format!("CAST(X'{hex}' AS TEXT)")
        }
    })
}

/// A float, [`clean`]: each engine reads back the very same one.
fn number(kind: Kind, to: Engine, value: &str) -> Result<String, Refused> {
    let finite = !matches!(value, "NaN" | "inf" | "-inf");
    match to {
        // As text, so that it is read as the column's own type, `real` or `double precision`.
        Engine::Postgres => Ok(format!("'{}'", value.replace("inf", "Infinity"))),
        Engine::SqlServer if finite => {
            let small = "is a number too near 0 for SQL Server to hold";
            let no = |_| format!("{value} is not a number");
            // All 17 digits, so that the nearest float is the one meant however the server rounds.
            if kind == Kind::Real {
                let n: f32 = value.parse().map_err(no)?;
                return match n.is_subnormal() {
                    true => Err(format!("{value} {small}")),
                    false => Ok(format!("CAST({:.16e} AS real)", f64::from(n))),
                };
            }
            let n: f64 = value.parse().map_err(no)?;
            match n.is_subnormal() {
                true => Err(format!("{value} {small}")),
                false => Ok(format!("{n:.16e}")),
            }
        }
        Engine::SqlServer => Err(format!("{value} is a number SQL Server cannot hold")),
        Engine::Sqlite => match value {
            "NaN" => Err("NaN is a number SQLite cannot hold: it would become NULL".into()),
            "inf" => Ok("9e999".into()),
            "-inf" => Ok("-9e999".into()),
            _ if value.contains(['.', 'e']) => Ok(value.to_owned()),
            _ => Ok(format!("{value}.0")),
        },
    }
}

fn range(bytes: u8) -> (i64, i64) {
    match bytes {
        1 => (0, 255),
        2 => (i16::MIN.into(), i16::MAX.into()),
        4 => (i32::MIN.into(), i32::MAX.into()),
        _ => (i64::MIN, i64::MAX),
    }
}

/// `text`, a number, with every digit and no zero or exponent it does not need.
fn decimal(text: &str) -> Option<String> {
    let text = text.trim();
    let (minus, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (digits, power) = match rest.split_once(['e', 'E']) {
        Some((d, p)) => (d, p.parse::<i32>().ok()?),
        None => (rest, 0),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let all = format!("{whole}{part}");
    if all.is_empty() || !all.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Where the point stands in `all`, which zeros then fill on either side.
    let point = i64::try_from(whole.len()).ok()? + i64::from(power);
    let before = usize::try_from(-point).unwrap_or(0);
    let at = usize::try_from(point).unwrap_or(0);
    if before > DIGITS || at > DIGITS.max(all.len()) {
        return None;
    }
    let mut all = format!("{}{all}", "0".repeat(before));
    while all.len() < at {
        all.push('0');
    }
    let (whole, part) = all.split_at(at);
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let part = part.trim_end_matches('0');
    let number = match part.is_empty() {
        true => whole.to_owned(),
        false => format!("{whole}.{part}"),
    };
    Some(match minus && number != "0" {
        true => format!("-{number}"),
        false => number,
    })
}

/// `number` when a column of `digits` holds all of it: a database rounds what follows the point without a word.
fn fits(number: String, digits: Option<(u16, u16)>) -> Result<String, Refused> {
    let Some((p, s)) = digits else {
        return Ok(number);
    };
    let bare = number.trim_start_matches('-');
    let (whole, part) = bare.split_once('.').unwrap_or((bare, ""));
    let whole = whole.trim_start_matches('0');
    if part.len() > usize::from(s) || whole.len() > usize::from(p.saturating_sub(s)) {
        return Err(format!(
            "{number} has more digits than the column holds ({p}, {s} of them after the point)"
        ));
    }
    Ok(number)
}

fn real(text: &str) -> Option<String> {
    let n: f32 = text.trim().parse().ok()?;
    let endless = text.to_lowercase().contains("inf");
    (n.is_finite() || n.is_nan() || endless).then(|| match n.abs() {
        a if a != 0.0 && !(1e-5..1e17).contains(&a) && a.is_finite() => format!("{n:e}"),
        _ => n.to_string(),
    })
}

fn float(text: &str) -> Option<String> {
    let n: f64 = text.trim().parse().ok()?;
    let endless = text.to_lowercase().contains("inf");
    (n.is_finite() || n.is_nan() || endless).then(|| match n.abs() {
        a if a != 0.0 && !(1e-5..1e17).contains(&a) && a.is_finite() => format!("{n:e}"),
        _ => n.to_string(),
    })
}

fn year_past_9999(text: &str) -> bool {
    let year = text.split('-').next().unwrap_or_default();
    year.len() > 4 && year.bytes().all(|b| b.is_ascii_digit())
}

/// `text` short enough for a message, on one line.
fn shown(text: &str) -> String {
    let line = text.replace(|c: char| c.is_control(), "?");
    match line.char_indices().nth(40) {
        Some((at, _)) => format!("\"{}…\"", &line[..at]),
        None => format!("\"{line}\""),
    }
}
