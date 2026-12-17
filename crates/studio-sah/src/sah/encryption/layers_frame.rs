//! Layers that wrap the bytes without a key: a frame of fields around them (a magic, their length, a CRC, zeros to a
//! boundary), a codec's plain-size field, and layers that run only over bytes long enough.

use studio_crypt::hash::HashId;

use super::super::recipe::MAX_CHUNK;
use super::*;

/// The most fields a frame holds, and the most bytes a magic or zero field holds.
const MAX_FIELDS: usize = 16;
const MAX_FIELD_BYTES: usize = 1 << 16;

/// A field of a frame layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "field",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Field {
    /// These bytes (hex), as they must read.
    Magic { hex: String },
    /// The framed bytes' length: `width` bytes (1, 2, 4 or 8), little-endian unless `bigEndian`.
    Length {
        width: usize,
        #[serde(default, skip_serializing_if = "is_false")]
        big_endian: bool,
    },
    /// A digest of the framed bytes (`crc32`, or any hash): its first `len` bytes (all unless said), in reverse order
    /// when `reverse` (a CRC-32 is 4 big-endian bytes; `reverse` keeps it little-endian).
    Digest {
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        len: Option<usize>,
        #[serde(default, skip_serializing_if = "is_false")]
        reverse: bool,
    },
    /// `len` bytes written as zeros, read as anything.
    Zeros { len: usize },
}

impl Field {
    /// Its bytes in the file, `None` for a digest's (its length then [`Self::digest_len`]).
    fn len(&self) -> usize {
        match self {
            Self::Magic { hex } => hex.len() / 2,
            Self::Length { width, .. } => *width,
            Self::Digest { hash, len, .. } => len.unwrap_or(studio_crypt::hash::output_len(*hash)),
            Self::Zeros { len } => *len,
        }
    }

    fn int(width: usize, big_endian: bool) -> Int {
        Int { width, big_endian }
    }

    /// The field's bytes for `data` framed.
    fn bytes(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        Ok(match self {
            Self::Magic { hex: h } => hex::decode(h).map_err(|_| "a magic is hex")?,
            Self::Length { width, big_endian } => Self::int(*width, *big_endian)
                .write(data.len() as u64)
                .ok_or("the framed bytes' length does not fit its field")?,
            Self::Digest { hash, reverse, .. } => {
                let mut d = studio_crypt::hash::digest(*hash, &[data]);
                d.truncate(self.len());
                if *reverse {
                    d.reverse();
                }
                d
            }
            Self::Zeros { len } => vec![0; *len],
        })
    }
}

/// A frame's fields checked: their count, sizes and where the framed bytes end.
pub(crate) fn frame_ok(head: &[Field], tail: &[Field], align: usize) -> Result<(), String> {
    if head.len() + tail.len() > MAX_FIELDS {
        return Err(format!("a frame has at most {MAX_FIELDS} fields"));
    }
    for f in head.iter().chain(tail) {
        let ok = match f {
            Field::Magic { hex: h } => {
                !h.is_empty() && h.len() <= 2 * MAX_FIELD_BYTES && hex::decode(h).is_ok()
            }
            Field::Length { width, .. } => matches!(width, 1 | 2 | 4 | 8),
            Field::Digest { hash, len, .. } => {
                len.is_none_or(|n| (1..=studio_crypt::hash::output_len(*hash)).contains(&n))
            }
            Field::Zeros { len } => (1..=MAX_FIELD_BYTES).contains(len),
        };
        if !ok {
            return Err(
                "a frame's magic is hex, its length field 1, 2, 4 or 8 bytes, its digest at most its hash's, its \
                 zeros 1 to 64 KiB"
                    .into(),
            );
        }
    }
    let lengths = head
        .iter()
        .chain(tail)
        .filter(|f| matches!(f, Field::Length { .. }))
        .count();
    let in_head = head.iter().any(|f| matches!(f, Field::Length { .. }));
    if lengths > 1 || align > MAX_CHUNK || (align > 1 && !in_head) {
        return Err(format!(
            "a frame has at most one length field, and one before the bytes to be aligned (to at most {MAX_CHUNK})"
        ));
    }
    Ok(())
}

/// The bytes `data` frames; why not (a field that does not read as it must).
pub(super) fn unframe(
    head: &[Field],
    tail: &[Field],
    align: usize,
    data: &[u8],
) -> Result<Data, String> {
    let short = || "it is shorter than its frame".to_string();
    let mut at = 0usize;
    let mut stated = None;
    let mut checks: Vec<(&Field, std::ops::Range<usize>)> = Vec::new();
    for f in head {
        let end = at
            .checked_add(f.len())
            .filter(|&e| e <= data.len())
            .ok_or_else(short)?;
        if let Field::Length { width, big_endian } = f {
            stated = Some(
                Field::int(*width, *big_endian)
                    .read(&data[at..end])
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("its length field does not read")?,
            );
        }
        checks.push((f, at..end));
        at = end;
    }
    let tail_len: usize = tail.iter().map(Field::len).sum();
    let body_end = match stated {
        Some(n) => at.checked_add(n).ok_or_else(short)?,
        None => data
            .len()
            .checked_sub(tail_len)
            .filter(|&e| e >= at)
            .ok_or_else(short)?,
    };
    let body = data.get(at..body_end).ok_or_else(short)?;
    at = body_end;
    for f in tail {
        let end = at
            .checked_add(f.len())
            .filter(|&e| e <= data.len())
            .ok_or_else(short)?;
        if let Field::Length { width, big_endian } = f {
            let n = Field::int(*width, *big_endian).read(&data[at..end]);
            if n != Some(body.len() as u64) {
                return Err("its length field does not match its bytes".into());
            }
        }
        checks.push((f, at..end));
        at = end;
    }
    // Past the fields only the zeros that align it.
    let rest = &data[at..];
    if rest.len() >= align.max(1) || rest.iter().any(|&b| b != 0) {
        return Err("bytes follow its frame".into());
    }
    for (f, r) in checks {
        let ok = match f {
            Field::Magic { .. } | Field::Digest { .. } => f.bytes(body)? == data[r],
            Field::Length { .. } | Field::Zeros { .. } => true,
        };
        if !ok {
            return Err(match f {
                Field::Magic { .. } => "its magic is not there",
                _ => "its digest does not match its bytes",
            }
            .into());
        }
    }
    Ok(Zeroizing::new(body.to_vec()))
}

/// `data` framed.
pub(super) fn frame(
    head: &[Field],
    tail: &[Field],
    align: usize,
    data: &[u8],
) -> Result<Data, String> {
    let mut out = Zeroizing::new(Vec::with_capacity(data.len() + 64));
    for f in head {
        out.extend(f.bytes(data)?);
    }
    out.extend_from_slice(data);
    for f in tail {
        out.extend(f.bytes(data)?);
    }
    if align > 1 {
        let n = out.len().next_multiple_of(align);
        out.resize(n, 0);
    }
    Ok(out)
}

/// A codec's bytes after their plain size as `size` writes it: decoded, and the size checked.
pub(super) fn decode_sized(codec: &Codec, size: Option<Int>, data: &[u8]) -> Result<Data, String> {
    let (stated, body) = match size {
        Some(int) => {
            let (field, body) = data
                .split_at_checked(int.width)
                .ok_or("its size field lies outside the bytes")?;
            (int.read(field), body)
        }
        None => (None, data),
    };
    // A stated size of 0 is empty plain: its field alone (as written), or with the codec's empty stream.
    if stated == Some(0) && body.is_empty() {
        return Ok(Zeroizing::new(Vec::new()));
    }
    // The cap is ours, never a size the bytes state.
    let out = codec::decode(codec, body, MAX_OUTPUT).map_err(|e| {
        let mut why = e.to_string();
        cut(&mut why, 120);
        format!("it does not decode as {}: {why}", codec.name())
    })?;
    if size.is_some() && stated != Some(out.len() as u64) {
        return Err("its size field does not match what it decodes to".into());
    }
    Ok(Zeroizing::new(out))
}

/// Why the plain size of `data`, which [`decode_sized`] decoded to `out`, is not confirmed: bytes after its stream's
/// end. Shown by decoding all but its last byte to the same: every codec refuses a stream cut short (its end marker,
/// check or stated length missing), so a last byte it does without lies past the end. Only the codecs that stop at
/// their end and leave what follows unread are tried; the others refuse bytes after their end.
pub(super) fn left_over(
    codec: &Codec,
    size: Option<Int>,
    data: &[u8],
    out: &[u8],
) -> Option<String> {
    let ignores_after = matches!(
        codec,
        Codec::Zlib { .. }
            | Codec::Deflate { .. }
            | Codec::Lzma
            | Codec::Lzma2Raw
            | Codec::Lzo1x { .. }
            | Codec::Brotli { .. }
    );
    let (_, short) = data.split_last()?;
    let same = ignores_after && decode_sized(codec, size, short).is_ok_and(|o| o.as_slice() == out);
    same.then(|| {
        format!(
            "{}: bytes lie after its {} stream's end, so where it ends is not stated",
            super::super::doc::PLAIN_SIZE_UNCONFIRMED,
            codec.name()
        )
    })
}

/// What a codec stream cut short decoded before its end (at most [`MAX_OUTPUT`] bytes); `None` for a block codec
/// (LZ4 or LZO blocks, raw snappy), whose decoders give nothing back when they fail, and for a stream that gave no byte
/// (a wrong key's garbage: nothing was read, so it is no empty file).
pub(super) fn cut_short(codec: &Codec, size: Option<Int>, data: &[u8]) -> Option<Data> {
    let body = match size {
        Some(int) => data.get(int.width..)?,
        None => data,
    };
    let mut reader = codec::decoder(codec, Box::new(body), MAX_OUTPUT as u64).ok()?;
    let mut out = Zeroizing::new(Vec::new());
    let mut buf = [0u8; 16 * 1024];
    loop {
        match std::io::Read::read(&mut reader, &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) if out.len() + n > MAX_OUTPUT => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `data` encoded, after its plain size when `size` says.
pub(super) fn encode_sized(codec: &Codec, size: Option<Int>, data: &[u8]) -> Result<Data, String> {
    let body = codec::encode(codec, data).map_err(|_| "it could not be compressed again")?;
    let mut out = Zeroizing::new(Vec::with_capacity(body.len() + 8));
    if let Some(int) = size {
        out.extend(
            int.write(data.len() as u64)
                .ok_or("its plain size does not fit its size field")?,
        );
    }
    out.extend(body);
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod size_zero_tests {
    use super::*;

    /// A codec layer's size field of 0 is empty plain, written as the field alone and read with or without the
    /// codec's own empty stream after it.
    #[test]
    fn a_stated_size_of_zero_is_the_field_alone() {
        let size = Some(crate::sah::encryption::recipe::Int::le(8));
        for codec in [
            Codec::Zlib { level: None },
            Codec::Lzo1x {
                size_prefix: codec::SizePrefix::None,
            },
        ] {
            assert!(decode_sized(&codec, size, &[0u8; 8]).unwrap().is_empty());
            let with = [vec![0u8; 8], codec::encode(&codec, b"").unwrap()].concat();
            // Written as the compressor writes empty input, after the field.
            assert_eq!(encode_sized(&codec, size, b"").unwrap().as_slice(), with);
            assert!(decode_sized(&codec, size, &with).unwrap().is_empty());
        }
    }
}
