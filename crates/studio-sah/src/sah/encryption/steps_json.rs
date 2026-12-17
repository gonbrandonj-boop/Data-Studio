//! A JSON key file's field read by its pointer without a parsed copy of the file: every other value is skipped as it
//! is read, and only the field's own bytes are kept, in a wiped buffer of their final size.

use std::fmt;

use serde::de::{self, DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use zeroize::{Zeroize as _, Zeroizing};

use super::super::doc::MAX_KEY_BYTES;

const NO_FIELD: &str = "the key file has no such field";
const NOT_BYTES: &str = "the field is not an array of byte values";
const TOO_LONG: &str = "the field's byte array is longer than a key";
const NOT_KEY: &str = "the field is not text, a number or an array of bytes";
const BAD_POINTER: &str = "a JSON pointer is empty or starts with /";
const BAD_ESCAPE: &str = "the field's text has an escape JSON does not define";
const LONE_SURROGATE: &str = "the field's text has half of a UTF-16 surrogate pair";

/// Errors of ours, by their fixed text: any other is the parser's, whose text may quote the file.
const OURS: [&str; 6] = [
    NOT_BYTES,
    TOO_LONG,
    NOT_KEY,
    NO_FIELD,
    BAD_ESCAPE,
    LONE_SURROGATE,
];

/// The pointer's segments (RFC 6901: `~1` is `/`, `~0` is `~`).
fn segments(pointer: &str) -> Result<Vec<String>, &'static str> {
    if pointer.is_empty() {
        return Ok(Vec::new());
    }
    let rest = pointer.strip_prefix('/').ok_or(BAD_POINTER)?;
    Ok(rest
        .split('/')
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
        .collect())
}

/// The bytes of the field at `pointer` in the JSON `text`.
pub(super) fn field(text: &[u8], pointer: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let path = segments(pointer)?;
    let text = text.strip_prefix(b"\xef\xbb\xbf").unwrap_or(text);
    let mut de = serde_json::Deserializer::from_slice(text);
    let found = At(&path)
        .deserialize(&mut de)
        .and_then(|f| de.end().map(|()| f));
    match found {
        Ok(Some(bytes)) => Ok(bytes),
        Ok(None) => Err(NO_FIELD.into()),
        Err(e) if e.is_data() => {
            let text = e.to_string();
            Err(OURS
                .iter()
                .find(|m| text.starts_with(**m))
                .map_or("the field is not as the step reads it", |m| m)
                .into())
        }
        Err(_) => Err("the key file is not JSON".into()),
    }
}

/// The rest of the pointer, below the value being read: `None` when the value holds no such field.
struct At<'p>(&'p [String]);

impl<'de> DeserializeSeed<'de> for At<'_> {
    type Value = Option<Zeroizing<Vec<u8>>>;

    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        match self.0.split_first() {
            // The value's own text, borrowed from the file's (wiped) bytes: a text is unescaped by us, so the parser
            // makes no copy of it.
            None => {
                let raw = <&serde_json::value::RawValue as de::Deserialize>::deserialize(d)?;
                target(raw.get()).map(Some).map_err(de::Error::custom)
            }
            Some((seg, rest)) => d.deserialize_any(Walk { seg, rest }),
        }
    }
}

/// One step of the pointer: the member or element `seg` read further, everything else skipped.
struct Walk<'p> {
    seg: &'p str,
    rest: &'p [String],
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = Option<Zeroizing<Vec<u8>>>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
            if found.is_none() && key == self.seg {
                found = Some(map.next_value_seed(At(self.rest))?);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(found.flatten())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        // RFC 6901: an index is digits, without a leading zero.
        let at = (self.seg == "0" || !self.seg.starts_with('0'))
            .then(|| self.seg.parse::<usize>().ok())
            .flatten();
        let mut found = None;
        let mut i = 0usize;
        loop {
            if Some(i) == at {
                match seq.next_element_seed(At(self.rest))? {
                    Some(f) => found = f,
                    None => break,
                }
            } else if seq.next_element::<IgnoredAny>()?.is_none() {
                break;
            }
            i += 1;
        }
        Ok(found)
    }

    // A scalar holds no field.
    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
}

/// The field itself, from its JSON text: a text's bytes, a number's text, or an array of byte values.
fn target(raw: &str) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    if let Some(text) = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return unescape(text);
    }
    let mut de = serde_json::Deserializer::from_str(raw);
    de::Deserializer::deserialize_any(&mut de, Target).map_err(|e| {
        let text = e.to_string();
        OURS.into_iter()
            .find(|m| text.starts_with(*m))
            .unwrap_or(NOT_KEY)
    })
}

/// Four hex digits at `at` of `b`.
fn hex4(b: &[u8], at: usize) -> Result<u32, &'static str> {
    let digits = b.get(at..at + 4).ok_or(BAD_ESCAPE)?;
    digits.iter().try_fold(0u32, |n, &c| {
        let d = char::from(c).to_digit(16).ok_or(BAD_ESCAPE)?;
        Ok(n << 4 | d)
    })
}

/// A JSON string's body unescaped into a wiped buffer of its raw length: an escape is never shorter than what it
/// stands for, so the buffer never grows.
fn unescape(text: &str) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let b = text.as_bytes();
    let mut out = Zeroizing::new(Vec::with_capacity(b.len()));
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        i += 1;
        if c != b'\\' {
            out.push(c);
            continue;
        }
        let e = *b.get(i).ok_or(BAD_ESCAPE)?;
        i += 1;
        let byte = match e {
            b'"' | b'\\' | b'/' => e,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                let high = hex4(b, i)?;
                i += 4;
                let point = match high {
                    0xd800..=0xdbff if b.get(i..i + 2) == Some(&b"\\u"[..]) => {
                        let low = hex4(b, i + 2)?;
                        if !(0xdc00..=0xdfff).contains(&low) {
                            return Err(LONE_SURROGATE);
                        }
                        i += 6;
                        0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
                    }
                    0xd800..=0xdfff => return Err(LONE_SURROGATE),
                    _ => high,
                };
                let mut buf = [0u8; 4];
                let ch = char::from_u32(point).ok_or(BAD_ESCAPE)?;
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                buf.zeroize();
                continue;
            }
            _ => return Err(BAD_ESCAPE),
        };
        out.push(byte);
    }
    #[cfg(test)]
    GROWN.set(out.capacity() != b.len());
    Ok(out)
}

/// A number or an array of byte values (a text is read by [`unescape`]).
struct Target;

/// `n` as text in a wiped buffer that does not grow (a float's longest text fits).
fn number(n: impl fmt::Display) -> Zeroizing<Vec<u8>> {
    use std::fmt::Write as _;
    let mut text = Zeroizing::new(String::with_capacity(512));
    // Writing to a String does not fail.
    let _ = write!(text, "{n}");
    Zeroizing::new(text.as_bytes().to_vec())
}

impl<'de> Visitor<'de> for Target {
    type Value = Zeroizing<Vec<u8>>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(NOT_KEY)
    }

    fn visit_u64<E: de::Error>(self, n: u64) -> Result<Self::Value, E> {
        Ok(number(n))
    }
    fn visit_i64<E: de::Error>(self, n: i64) -> Result<Self::Value, E> {
        Ok(number(n))
    }
    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Self::Value, E> {
        Ok(number(n))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let cap = seq
            .size_hint()
            .map_or(MAX_KEY_BYTES, |n| n.min(MAX_KEY_BYTES));
        let mut out = Zeroizing::new(Vec::with_capacity(cap));
        while let Some(n) = seq.next_element::<Byte>()? {
            // Full: one more would move the bytes to a larger buffer and leave a copy behind.
            if out.len() == out.capacity() {
                return Err(de::Error::custom(TOO_LONG));
            }
            out.push(n.0);
        }
        #[cfg(test)]
        GROWN.set(out.capacity() != cap);
        Ok(out)
    }

    fn visit_map<A: MapAccess<'de>>(self, _: A) -> Result<Self::Value, A::Error> {
        Err(de::Error::custom(NOT_KEY))
    }
    fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
        Err(E::custom(NOT_KEY))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
        Err(E::custom(NOT_KEY))
    }
}

/// One byte value of an array, 0 to 255; any other value is refused without quoting it.
struct Byte(u8);

impl<'de> de::Deserialize<'de> for Byte {
    fn deserialize<D: de::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Byte;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str(NOT_BYTES)
            }
            fn visit_u64<E: de::Error>(self, n: u64) -> Result<Byte, E> {
                u8::try_from(n).map(Byte).map_err(|_| E::custom(NOT_BYTES))
            }
            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Byte, E> {
                Err(E::custom(NOT_BYTES))
            }
            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Byte, E> {
                Err(E::custom(NOT_BYTES))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Byte, E> {
                Err(E::custom(NOT_BYTES))
            }
            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Byte, E> {
                Err(E::custom(NOT_BYTES))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Byte, E> {
                Err(E::custom(NOT_BYTES))
            }
            // An array or object element is refused by the default: its message quotes no value.
        }
        d.deserialize_any(V)
    }
}

#[cfg(test)]
thread_local! {
    /// Whether the last byte array read ended in another buffer than the one reserved for it.
    static GROWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FILE: &[u8] =
        br#"{"a":{"b":[10,{"c":"deep"},[1,2,255]]},"x/y":"slash","m~n":"tilde","n":-12,"f":2.5,
        "e":"escA\"","k":[1,2,3]}"#;

    #[test]
    fn pointers_walk_objects_arrays_and_escapes() {
        let at = |p: &str| field(FILE, p).map(|b| b.to_vec());
        assert_eq!(at("/a/b/1/c").unwrap(), b"deep");
        assert_eq!(at("/a/b/2").unwrap(), [1, 2, 255]);
        assert_eq!(at("/a/b/0").unwrap(), b"10");
        assert_eq!(at("/x~1y").unwrap(), b"slash");
        assert_eq!(at("/m~0n").unwrap(), b"tilde");
        assert_eq!(at("/n").unwrap(), b"-12");
        assert_eq!(at("/f").unwrap(), b"2.5");
        assert_eq!(at("/e").unwrap(), b"escA\"");
        assert_eq!(at("/k").unwrap(), [1, 2, 3]);
        assert!(!GROWN.get());
        // Missing, past a scalar, a bad index, a bad pointer, an object: each said, nothing quoted.
        for p in ["/z", "/a/b/9", "/n/0", "/a/b/01", "/k/x"] {
            assert_eq!(at(p).unwrap_err(), NO_FIELD, "{p}");
        }
        assert_eq!(at("a").unwrap_err(), BAD_POINTER);
        assert_eq!(at("/a").unwrap_err(), NOT_KEY);
        assert_eq!(field(br#"{"k":[1,300]}"#, "/k").unwrap_err(), NOT_BYTES);
        assert_eq!(
            field(br#"{"k":[1,"secret"]}"#, "/k").unwrap_err(),
            NOT_BYTES
        );
        assert_eq!(
            field(br#"{"k":[1,2]"#, "/k").unwrap_err(),
            "the key file is not JSON"
        );
        assert_eq!(
            field(b"\xef\xbb\xbf{\"k\":\"bom\"}", "/k")
                .unwrap()
                .as_slice(),
            b"bom"
        );
    }

    /// Every escape JSON defines, a surrogate pair, and the escapes it does not, each refused by a fixed message.
    #[test]
    fn texts_are_unescaped_in_place() {
        let cases: [(&str, Result<&[u8], &str>); 9] = [
            (r#"a\"b\\c\/d"#, Ok(b"a\"b\\c/d")),
            (r#"\b\f\n\r\t"#, Ok(b"\x08\x0c\n\r\t")),
            (r#"\u0041\u00e9\u20AC"#, Ok("A\u{e9}\u{20ac}".as_bytes())),
            (r#"\ud83d\ude00!"#, Ok("\u{1f600}!".as_bytes())),
            ("plain \u{e9}", Ok("plain \u{e9}".as_bytes())),
            (r#"\ud83d"#, Err(LONE_SURROGATE)),
            (r#"\ude00\ud83d"#, Err(LONE_SURROGATE)),
            (r#"\x41"#, Err(BAD_ESCAPE)),
            (r#"\u00g1"#, Err(BAD_ESCAPE)),
        ];
        for (text, want) in cases {
            let got = unescape(text);
            assert_eq!(got.as_deref().map(Vec::as_slice), want.as_deref(), "{text}");
            if got.is_ok() {
                assert!(!GROWN.get(), "{text}");
            }
        }
        // Through a key file: an escaped text reads as its plain form; a lone surrogate is refused, not quoted.
        let escaped = field(br#"{"k":"p\u0061s\u0073\n"}"#, "/k").unwrap();
        assert_eq!(escaped, field(b"{\"k\":\"pass\\n\"}", "/k").unwrap());
        assert_eq!(escaped.as_slice(), b"pass\n");
        assert_eq!(
            field(br#"{"k":"\ud800x"}"#, "/k").unwrap_err(),
            LONE_SURROGATE
        );
    }

    /// An array longer than a key is refused once its reserved buffer is full: it never moves to a larger one.
    #[test]
    fn an_array_longer_than_a_key_is_refused_without_growing() {
        let full = format!(r#"{{"k":[{}]}}"#, vec!["7"; MAX_KEY_BYTES].join(","));
        assert_eq!(field(full.as_bytes(), "/k").unwrap().len(), MAX_KEY_BYTES);
        assert!(!GROWN.get());
        let over = format!(r#"{{"k":[{}]}}"#, vec!["7"; MAX_KEY_BYTES + 1].join(","));
        assert_eq!(field(over.as_bytes(), "/k").unwrap_err(), TOO_LONG);
    }
}
