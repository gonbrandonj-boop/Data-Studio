//! Compression codecs as recipe transforms: decode with a hard output cap, encode, stream, and sniff.
//!
//! Every decoder treats its input as hostile: the output never exceeds the caller's cap ([`CryptError::TooLarge`]),
//! a stated size (a size prefix, an LZMA header size, a snappy length) above the cap is refused before anything is
//! allocated, and a corrupt or truncated stream is a [`CryptError::Data`], never a panic. Memory follows the output:
//! the LZMA family grows its window with the data, zstd's window is limited to the cap (at least 8 MiB), brotli is held
//! to the RFC 7932 window (16 MiB; large-window streams are refused), lz4 frames to their 4 MiB blocks.
//!
//! Streaming: [`decoder`] wraps a reader for every codec that streams; [`encoder`] returns an [`Encoder`] whose
//! [`Encoder::finish`] writes the stream trailer. Block codecs (lz4 block, LZO1X, raw snappy) do not stream: callers
//! buffer them and use [`decode`] / [`encode`].

mod brotli;
mod bzip;
mod flate;
mod lz4;
mod lzma;
mod lzo;
mod snappy;
mod zstd;

#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod tests;

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

use crate::{CryptError, Result};

/// A compression codec and its parameters, as stored in a recipe (`{"codec": "zlib", "level": 9}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "codec",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Codec {
    /// RFC 1950 zlib (2-byte header, deflate, Adler-32). Level 0..=9, default 6.
    Zlib { level: Option<u32> },
    /// RFC 1951 raw deflate, no header. Level 0..=9, default 6.
    Deflate { level: Option<u32> },
    /// RFC 1952 gzip; concatenated members decode as one stream. Level 0..=9, default 6.
    Gzip { level: Option<u32> },
    /// LZ4 frame format (magic 04 22 4d 18).
    Lz4Frame,
    /// One raw LZ4 block, optionally preceded by its decoded size.
    Lz4Block { size_prefix: SizePrefix },
    /// Zstandard frames (RFC 8878). Level 1..=22, default 3.
    Zstd { level: Option<u32> },
    /// Legacy `.lzma` ("LZMA alone"): props byte, u32le dictionary size, u64le size or all ones, LZMA data.
    Lzma,
    /// Raw LZMA2 chunks with no container (what an xz block holds).
    Lzma2Raw,
    /// The `.xz` container (magic fd 37 7a 58 5a 00); concatenated streams decode as one.
    Xz,
    /// One raw LZO1X block (as `lzo1x_decompress_safe` reads it), optionally preceded by its decoded size.
    Lzo1x { size_prefix: SizePrefix },
    /// Raw snappy (varint length, then the block).
    Snappy,
    /// The snappy framing format (stream identifier ff 06 00 00 "sNaPpY").
    SnappyFramed,
    /// RFC 7932 brotli. Quality 0..=11, default 11.
    Brotli { quality: Option<u32> },
    /// bzip2 (magic "BZh"); concatenated streams decode as one. Level (block size in 100 KiB) 1..=9, default 9.
    Bzip2 { level: Option<u32> },
}

/// The decoded size a block codec may carry in front of its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SizePrefix {
    None,
    U32le,
    U32be,
    U64le,
}

const FLATE_MAX_LEVEL: u32 = 9;
const ZSTD_MAX_LEVEL: u32 = 22;
const BROTLI_MAX_QUALITY: u32 = 11;
/// Read granularity of the capped output loop.
const CHUNK: usize = 64 * 1024;

impl Codec {
    /// A short name for messages.
    pub fn name(&self) -> &'static str {
        match self {
            Codec::Zlib { .. } => "zlib",
            Codec::Deflate { .. } => "deflate",
            Codec::Gzip { .. } => "gzip",
            Codec::Lz4Frame => "lz4 frame",
            Codec::Lz4Block { .. } => "lz4 block",
            Codec::Zstd { .. } => "zstd",
            Codec::Lzma => "lzma",
            Codec::Lzma2Raw => "raw lzma2",
            Codec::Xz => "xz",
            Codec::Lzo1x { .. } => "lzo1x",
            Codec::Snappy => "snappy",
            Codec::SnappyFramed => "framed snappy",
            Codec::Brotli { .. } => "brotli",
            Codec::Bzip2 { .. } => "bzip2",
        }
    }

    /// Refuses levels outside the codec's range.
    pub fn validate(&self) -> Result<()> {
        let (value, max, min) = match self {
            Codec::Zlib { level } | Codec::Deflate { level } | Codec::Gzip { level } => {
                (*level, FLATE_MAX_LEVEL, 0)
            }
            Codec::Zstd { level } => (*level, ZSTD_MAX_LEVEL, 1),
            Codec::Brotli { quality } => (*quality, BROTLI_MAX_QUALITY, 0),
            Codec::Bzip2 { level } => (*level, 9, 1),
            _ => (None, 0, 0),
        };
        match value {
            Some(v) if v < min || v > max => Err(CryptError::Param(format!(
                "{} level must be {min}..={max}",
                self.name()
            ))),
            _ => Ok(()),
        }
    }
}

/// Decodes `input`, refusing output larger than `cap` bytes ([`CryptError::TooLarge`]).
pub fn decode(codec: &Codec, input: &[u8], cap: usize) -> Result<Vec<u8>> {
    codec.validate()?;
    match codec {
        Codec::Lz4Block { size_prefix } => lz4::decode_block(input, *size_prefix, cap),
        Codec::Lzo1x { size_prefix } => lzo::decode(input, *size_prefix, cap),
        Codec::Snappy => snappy::decode_raw(input, cap),
        _ => {
            let cap64 = u64::try_from(cap).unwrap_or(u64::MAX);
            let mut reader = decoder(codec, Box::new(input), cap64)?;
            read_capped(&mut reader, cap).map_err(|e| io_error(codec, e))
        }
    }
}

/// Encodes `input` in one go.
pub fn encode(codec: &Codec, input: &[u8]) -> Result<Vec<u8>> {
    codec.validate()?;
    match codec {
        Codec::Lz4Block { size_prefix } => lz4::encode_block(input, *size_prefix),
        Codec::Lzo1x { size_prefix } => lzo::encode(input, *size_prefix),
        Codec::Snappy => snappy::encode_raw(input),
        Codec::Lzma | Codec::Lzma2Raw | Codec::Xz => {
            let mut out = Vec::new();
            let mut enc = lzma::encoder_sized(codec, Box::new(&mut out), Some(input.len()))?;
            enc.write_all(input).map_err(|e| io_error(codec, e))?;
            enc.finish()?;
            Ok(out)
        }
        _ => {
            let mut out = Vec::new();
            let mut enc = encoder(codec, Box::new(&mut out))?;
            enc.write_all(input).map_err(|e| io_error(codec, e))?;
            enc.finish()?;
            Ok(out)
        }
    }
}

/// Wraps `input` in a streaming decoder whose reads fail with an io error once more than `cap` bytes come out
/// (that error maps back to [`CryptError::TooLarge`] through [`decode`]). Block codecs are a [`CryptError::Param`].
pub fn decoder<'a>(
    codec: &Codec,
    input: Box<dyn Read + 'a>,
    cap: u64,
) -> Result<Box<dyn Read + 'a>> {
    codec.validate()?;
    // Framed snappy of nothing is nothing (snap and the reference both write no bytes); every other stream has a header.
    let input: Box<dyn Read + 'a> = if *codec == Codec::SnappyFramed {
        input
    } else {
        Box::new(RequireInput {
            inner: input,
            seen: false,
        })
    };
    let inner: Box<dyn Read + 'a> = match codec {
        Codec::Zlib { .. } | Codec::Deflate { .. } | Codec::Gzip { .. } => {
            flate::decoder(codec, input)
        }
        Codec::Lz4Frame => lz4::frame_decoder(input),
        Codec::Zstd { .. } => zstd::decoder(input, cap)?,
        Codec::Lzma | Codec::Lzma2Raw | Codec::Xz => lzma::decoder(codec, input, cap)?,
        Codec::SnappyFramed => snappy::frame_decoder(input),
        Codec::Brotli { .. } => brotli::decoder(input)?,
        Codec::Bzip2 { .. } => bzip::decoder(input),
        Codec::Lz4Block { .. } | Codec::Lzo1x { .. } | Codec::Snappy => {
            return Err(block_only(codec));
        }
    };
    Ok(Box::new(CapReader {
        inner,
        cap,
        count: 0,
    }))
}

/// A streaming encoder. Bytes written go through the codec into the wrapped writer; [`Encoder::finish`] must be called
/// to write the stream trailer (dropping an unfinished encoder leaves a truncated stream).
pub struct Encoder<'a>(Box<dyn FinishWrite + 'a>);

impl Encoder<'_> {
    /// Writes the end of the stream and flushes the wrapped writer.
    pub fn finish(self) -> Result<()> {
        self.0
            .complete()
            .map_err(|e| CryptError::Data(format!("cannot finish the stream: {e}")))
    }
}

impl Write for Encoder<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl std::fmt::Debug for Encoder<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Encoder")
    }
}

/// Starts a streaming encoder writing into `out`. Block codecs are a [`CryptError::Param`].
pub fn encoder<'a>(codec: &Codec, out: Box<dyn Write + 'a>) -> Result<Encoder<'a>> {
    codec.validate()?;
    match codec {
        Codec::Zlib { .. } | Codec::Deflate { .. } | Codec::Gzip { .. } => {
            Ok(flate::encoder(codec, out))
        }
        Codec::Lz4Frame => Ok(lz4::frame_encoder(out)),
        Codec::Zstd { level } => zstd::encoder(out, *level),
        Codec::Lzma | Codec::Lzma2Raw | Codec::Xz => lzma::encoder_sized(codec, out, None),
        Codec::SnappyFramed => Ok(snappy::frame_encoder(out)),
        Codec::Brotli { quality } => Ok(brotli::encoder(out, *quality)),
        Codec::Bzip2 { level } => Ok(bzip::encoder(out, *level)),
        Codec::Lz4Block { .. } | Codec::Lzo1x { .. } | Codec::Snappy => Err(block_only(codec)),
    }
}

/// A writer that knows how to end its stream.
trait FinishWrite: Write {
    fn complete(self: Box<Self>) -> io::Result<()>;
}

fn block_only(codec: &Codec) -> CryptError {
    CryptError::Param(format!(
        "{} is a block codec and does not stream: buffer it and use decode/encode",
        codec.name()
    ))
}

/// The marker error a [`CapReader`] raises when the output passes the cap.
#[derive(Debug)]
struct CapExceeded(u64);

impl std::fmt::Display for CapExceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the output would exceed {} bytes", self.0)
    }
}

impl std::error::Error for CapExceeded {}

/// Passes reads through until more than `cap` bytes came out, then fails.
struct CapReader<'a> {
    inner: Box<dyn Read + 'a>,
    cap: u64,
    count: u64,
}

impl Read for CapReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // One byte past the cap is enough to tell "exactly cap" from "more".
        let room = self.cap.saturating_sub(self.count).saturating_add(1);
        let want = buf.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        let n = match buf.get_mut(..want) {
            Some(slice) => self.inner.read(slice)?,
            None => 0,
        };
        self.count = self.count.saturating_add(n as u64);
        if self.count > self.cap {
            return Err(io::Error::other(CapExceeded(self.cap)));
        }
        Ok(n)
    }
}

/// Fails a read that finds the input empty: an empty input is no stream (some decoders would call it zero frames).
struct RequireInput<'a> {
    inner: Box<dyn Read + 'a>,
    seen: bool,
}

impl Read for RequireInput<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 && !buf.is_empty() && !self.seen {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the input is empty",
            ));
        }
        self.seen |= n > 0;
        Ok(n)
    }
}

/// Reads everything from `reader` into a vector that never holds more than `cap + 1` bytes of room.
fn read_capped(reader: &mut dyn Read, cap: usize) -> io::Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut filled = 0usize;
    loop {
        if filled == out.len() {
            let room = cap.saturating_add(1).saturating_sub(out.len());
            let grow = out.len().max(CHUNK).min(room);
            if grow == 0 {
                return Err(io::Error::other(CapExceeded(cap as u64)));
            }
            out.try_reserve_exact(grow).map_err(io::Error::other)?;
            out.resize(out.len().saturating_add(grow), 0);
        }
        let Some(spare) = out.get_mut(filled..) else {
            break;
        };
        match reader.read(spare) {
            Ok(0) => break,
            Ok(n) => filled = filled.saturating_add(n),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    out.truncate(filled);
    if filled > cap {
        return Err(io::Error::other(CapExceeded(cap as u64)));
    }
    Ok(out)
}

/// Maps an io error from a codec to the crate error: the cap marker becomes `TooLarge`, anything else `Data`.
fn io_error(codec: &Codec, e: io::Error) -> CryptError {
    if let Some(CapExceeded(cap)) = e
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<CapExceeded>())
    {
        return CryptError::TooLarge(usize::try_from(*cap).unwrap_or(usize::MAX));
    }
    CryptError::Data(format!("corrupt or truncated {} stream: {e}", codec.name()))
}

/// Splits a size prefix off `input`; a stated size above `cap` is `TooLarge` before anything is allocated.
fn split_prefix(input: &[u8], prefix: SizePrefix, cap: usize) -> Result<(Option<usize>, &[u8])> {
    let short = || CryptError::Data("the input is shorter than its size prefix".into());
    let (size, rest) = match prefix {
        SizePrefix::None => return Ok((None, input)),
        SizePrefix::U32le | SizePrefix::U32be => {
            let (head, rest) = input.split_first_chunk::<4>().ok_or_else(short)?;
            let v = if prefix == SizePrefix::U32le {
                u32::from_le_bytes(*head)
            } else {
                u32::from_be_bytes(*head)
            };
            (u64::from(v), rest)
        }
        SizePrefix::U64le => {
            let (head, rest) = input.split_first_chunk::<8>().ok_or_else(short)?;
            (u64::from_le_bytes(*head), rest)
        }
    };
    match usize::try_from(size) {
        Ok(n) if n <= cap => Ok((Some(n), rest)),
        _ => Err(CryptError::TooLarge(cap)),
    }
}

/// Writes `size` as the stated prefix.
fn write_prefix(out: &mut Vec<u8>, prefix: SizePrefix, size: usize) -> Result<()> {
    let too_big = || CryptError::Param("the input is too large for a 32-bit size prefix".into());
    match prefix {
        SizePrefix::None => {}
        SizePrefix::U32le => {
            out.extend_from_slice(&u32::try_from(size).map_err(|_| too_big())?.to_le_bytes())
        }
        SizePrefix::U32be => {
            out.extend_from_slice(&u32::try_from(size).map_err(|_| too_big())?.to_be_bytes())
        }
        SizePrefix::U64le => out.extend_from_slice(&(size as u64).to_le_bytes()),
    }
    Ok(())
}
