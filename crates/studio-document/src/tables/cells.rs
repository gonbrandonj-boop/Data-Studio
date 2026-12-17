//! Scalars and inline values as cell text, and typed text parsed back, with the range of each type enforced.

use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Scalar};

/// A scalar as text: integers in decimal, `true`/`false` for bools, floats in the shortest form that reads back
/// to the same bits (a NaN with a non-default payload shows its bits).
pub fn show_scalar(s: Scalar) -> String {
    match s.base {
        BaseType::Bool => {
            if s.bits as u8 == 0 {
                "false".to_owned()
            } else if s.bits as u8 == 1 {
                "true".to_owned()
            } else {
                // Any non-zero byte reads as true; keep the stored byte visible.
                format!("true ({})", s.bits as u8)
            }
        }
        BaseType::Float => {
            let v = f32::from_bits(s.bits as u32);
            if v.is_nan() && s.bits as u32 != f32::NAN.to_bits() {
                format!("NaN(0x{:08X})", s.bits as u32)
            } else {
                format!("{v}")
            }
        }
        BaseType::Double => {
            let v = f64::from_bits(s.bits);
            if v.is_nan() && s.bits != f64::NAN.to_bits() {
                format!("NaN(0x{:016X})", s.bits)
            } else {
                format!("{v}")
            }
        }
        BaseType::ULong => s.bits.to_string(),
        _ => s
            .as_i64()
            .map_or_else(|| format!("0x{:X}", s.bits), |v| v.to_string()),
    }
}

pub fn range(base: BaseType) -> Option<(i128, i128)> {
    Some(match base {
        BaseType::Bool => (0, 1),
        BaseType::Byte => (i8::MIN.into(), i8::MAX.into()),
        BaseType::UByte | BaseType::UType => (0, u8::MAX.into()),
        BaseType::Short => (i16::MIN.into(), i16::MAX.into()),
        BaseType::UShort => (0, u16::MAX.into()),
        BaseType::Int => (i32::MIN.into(), i32::MAX.into()),
        BaseType::UInt => (0, u32::MAX.into()),
        BaseType::Long => (i64::MIN.into(), i64::MAX.into()),
        BaseType::ULong => (0, u64::MAX.into()),
        _ => return None,
    })
}

fn parse_int(text: &str) -> Option<i128> {
    let t = text.trim().replace('_', "");
    let (neg, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, t.strip_prefix('+').unwrap_or(&t).to_owned()),
    };
    let magnitude = if let Some(hex) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()?
    } else {
        body.parse::<i128>().ok()?
    };
    Some(if neg { -magnitude } else { magnitude })
}

/// Parses typed text as a scalar of `base`, refusing values outside the type's range.
pub fn parse_scalar(base: BaseType, text: &str) -> Result<Scalar> {
    let t = text.trim();
    match base {
        BaseType::Float => {
            let v: f32 = t
                .parse()
                .map_err(|_| FormatError::invalid(format!("\"{t}\" is not a number")))?;
            Ok(Scalar::new(base, u64::from(v.to_bits())))
        }
        BaseType::Double => {
            let v: f64 = t
                .parse()
                .map_err(|_| FormatError::invalid(format!("\"{t}\" is not a number")))?;
            Ok(Scalar::new(base, v.to_bits()))
        }
        BaseType::Bool => match t.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(Scalar::new(base, 1)),
            "false" | "0" | "no" => Ok(Scalar::new(base, 0)),
            _ => Err(FormatError::invalid(format!(
                "\"{t}\" is not true or false"
            ))),
        },
        _ => {
            let (lo, hi) =
                range(base).ok_or_else(|| FormatError::invalid("not a scalar type".to_owned()))?;
            let v = parse_int(t)
                .ok_or_else(|| FormatError::invalid(format!("\"{t}\" is not a whole number")))?;
            if v < lo || v > hi {
                return Err(FormatError::invalid(format!(
                    "{v} is outside {} ({lo}..{hi})",
                    base.fbs_name()
                )));
            }
            // Two's complement truncated to the type's size.
            let bits = (v as i64 as u64) & mask(base);
            Ok(Scalar::new(
                base,
                if base == BaseType::ULong {
                    v as u64
                } else {
                    bits
                },
            ))
        }
    }
}

fn mask(base: BaseType) -> u64 {
    match base.size() {
        8 => u64::MAX,
        n => (1u64 << (8 * n)) - 1,
    }
}

/// Elements of a scalar vector as space-separated text.
pub fn show_scalars(base: BaseType, bytes: &[u8]) -> String {
    bytes
        .chunks_exact(base.size())
        .map(|c| show_scalar(Scalar::from_le(base, c)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses space- or comma-separated values into the raw bytes of a scalar vector.
pub fn parse_scalars(base: BaseType, text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for (i, part) in text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .enumerate()
    {
        let s = parse_scalar(base, part)
            .map_err(|e| FormatError::invalid(format!("value {}: {e}", i + 1)))?;
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

/// Applies a batch operation to a scalar: `=v`, `+n`, `-n`, `*f`. Whole-number types round the result and must stay
/// in range.
pub fn apply_batch(s: Scalar, op: &str) -> Result<Scalar> {
    let op = op.trim();
    let (kind, arg) = op.split_at(op.chars().next().map_or(0, char::len_utf8));
    match kind {
        "=" => parse_scalar(s.base, arg),
        // Whole numbers added to whole-number columns stay exact (no f64 rounding for 64-bit values).
        "+" | "-" if s.base.is_integer() && arg.trim().parse::<i128>().is_ok() => {
            let x: i128 = arg.trim().parse().unwrap_or(0);
            let current: i128 = match s.base {
                BaseType::ULong => i128::from(s.bits),
                _ => i128::from(s.as_i64().unwrap_or(0)),
            };
            let next = if kind == "+" {
                current.checked_add(x)
            } else {
                current.checked_sub(x)
            }
            .ok_or_else(|| FormatError::invalid("the result is out of range".to_owned()))?;
            parse_scalar(s.base, &next.to_string())
        }
        "+" | "-" | "*" => {
            let x: f64 = arg
                .trim()
                .parse()
                .map_err(|_| FormatError::invalid(format!("\"{arg}\" is not a number")))?;
            let current = match s.base {
                BaseType::Float | BaseType::Double => s.as_f64(),
                BaseType::ULong => s.as_u64().map(|v| v as f64),
                _ => s.as_i64().map(|v| v as f64),
            }
            .ok_or_else(|| FormatError::invalid("not a number".to_owned()))?;
            let next = match kind {
                "+" => current + x,
                "-" => current - x,
                _ => current * x,
            };
            let text = if s.base.is_integer() {
                format!("{}", next.round() as i128)
            } else {
                format!("{next}")
            };
            parse_scalar(s.base, &text)
        }
        _ => Err(FormatError::invalid(
            "start the operation with =, +, - or *".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_respect_their_type() {
        assert_eq!(
            parse_scalar(BaseType::UByte, "255").ok().map(|s| s.bits),
            Some(255)
        );
        assert!(parse_scalar(BaseType::UByte, "256").is_err());
        assert!(parse_scalar(BaseType::UShort, "-1").is_err());
        assert_eq!(
            parse_scalar(BaseType::Short, "-1").ok().map(|s| s.bits),
            Some(0xFFFF)
        );
        assert_eq!(
            parse_scalar(BaseType::UInt, "0x10").ok().map(|s| s.bits),
            Some(16)
        );
        let s = parse_scalar(BaseType::Int, "-5").ok();
        assert_eq!(s.map(show_scalar).as_deref(), Some("-5"));
    }

    #[test]
    fn floats_round_trip_bits() {
        for bits in [0x3F80_0000u32, 0x8000_0000, 0x7FC0_0001, 0x0000_0001] {
            let s = Scalar::new(BaseType::Float, u64::from(bits));
            let shown = show_scalar(s);
            if !shown.starts_with("NaN(") {
                assert_eq!(
                    parse_scalar(BaseType::Float, &shown).ok().map(|p| p.bits),
                    Some(u64::from(bits)),
                    "{shown}"
                );
            }
        }
    }

    /// The integer syntax `src/features/table/numbers.ts` (`checkNumber`) mirrors: keep the two in step.
    #[test]
    fn integer_syntax_the_grid_checks_before_sending() {
        let value = |t: &str| parse_scalar(BaseType::Int, t).ok().map(|s| s.as_i64());
        for (text, v) in [
            ("1_000", 1000),
            ("-0x10", -16),
            ("+7", 7),
            ("0X1f", 31),
            ("1__0", 10),
            ("0x_10", 16),
            ("--5", 5),
            ("++5", 5),
            ("-+5", -5),
            ("+-5", -5),
            ("0x-5", -5),
            ("0x+5", 5),
            (" 12 ", 12),
        ] {
            assert_eq!(value(text), Some(Some(v)), "{text}");
        }
        for text in [
            "1e3", "1.0", "5.", ".5", "", "_", "0x", "0x_", "-", "+", "- 5", "1 000", "0xg", "1,5",
            "abc", "0b11", "0x--5",
        ] {
            assert!(parse_scalar(BaseType::Int, text).is_err(), "{text}");
        }
    }

    #[test]
    fn batch_operations() {
        let s = Scalar::new(BaseType::UShort, 10);
        assert_eq!(apply_batch(s, "+5").ok().map(|s| s.bits), Some(15));
        assert_eq!(apply_batch(s, "*1.26").ok().map(|s| s.bits), Some(13));
        assert!(apply_batch(s, "-11").is_err());
        assert_eq!(apply_batch(s, "=7").ok().map(|s| s.bits), Some(7));
    }

    #[test]
    fn vectors_parse_and_show() {
        let bytes = parse_scalars(BaseType::UShort, "1 2, 3").ok();
        assert_eq!(bytes.as_deref(), Some(&[1u8, 0, 2, 0, 3, 0][..]));
        assert_eq!(show_scalars(BaseType::UShort, &[1, 0, 2, 0]), "1 2");
    }
}
