//! `.lzma` (LZMA alone), raw LZMA2 and `.xz` through the pure-Rust `lzma-rust2` (a port of XZ for Java). Its decoders
//! grow the window with the decoded data instead of allocating the dictionary size a header states, so memory follows
//! the (capped) output.

use std::io::{self, Read, Write};

use lzma_rust2::{
    DICT_SIZE_MAX, Lzma2Options, Lzma2Reader, Lzma2Writer, LzmaOptions, LzmaReader, LzmaWriter,
    XzOptions, XzReader, XzWriter,
};

use super::{Codec, Encoder, FinishWrite};
use crate::{CryptError, Result};

/// The `.lzma` header: props byte, u32le dictionary size, u64le decoded size (all ones: unknown, end marker used).
pub(super) const ALONE_HEADER: usize = 13;
/// The largest valid props byte: (pb * 5 + lp) * 9 + lc with pb, lp <= 4 and lc <= 8.
pub(super) const MAX_PROPS: u8 = (4 * 5 + 4) * 9 + 8;
const PRESET: u32 = 6;
const MIN_DICT: u32 = 4096;

/// The fields of a `.lzma` header.
pub(super) struct AloneHeader {
    pub props: u8,
    pub dict_size: u32,
    /// `None` when the size is unknown (all ones).
    pub size: Option<u64>,
}

pub(super) fn parse_alone(head: &[u8; ALONE_HEADER]) -> AloneHeader {
    let [props, d0, d1, d2, d3, s @ ..] = *head;
    let size = u64::from_le_bytes(s);
    AloneHeader {
        props,
        dict_size: u32::from_le_bytes([d0, d1, d2, d3]),
        size: (size != u64::MAX).then_some(size),
    }
}

pub(super) fn decoder<'a>(
    codec: &Codec,
    mut input: Box<dyn Read + 'a>,
    cap: u64,
) -> Result<Box<dyn Read + 'a>> {
    let bad = |e: io::Error| CryptError::Data(format!("corrupt {} stream: {e}", codec.name()));
    match codec {
        Codec::Lzma => {
            let mut head = [0u8; ALONE_HEADER];
            input.read_exact(&mut head).map_err(bad)?;
            let h = parse_alone(&head);
            if h.props > MAX_PROPS {
                return Err(CryptError::Data(
                    "the lzma props byte is out of range".into(),
                ));
            }
            if h.size.is_some_and(|s| s > cap) {
                return Err(CryptError::TooLarge(
                    usize::try_from(cap).unwrap_or(usize::MAX),
                ));
            }
            let size = h.size.unwrap_or(u64::MAX);
            Ok(Box::new(
                LzmaReader::new_with_props(input, size, h.props, h.dict_size, None).map_err(bad)?,
            ))
        }
        Codec::Lzma2Raw => {
            // Raw LZMA2 states no dictionary size; no match can reach further back than the capped output.
            let dict = u32::try_from(cap)
                .unwrap_or(u32::MAX)
                .clamp(MIN_DICT, DICT_SIZE_MAX);
            Ok(Box::new(Lzma2Reader::new(input, dict, None)))
        }
        _ => Ok(Box::new(XzReader::new(input, true))),
    }
}

/// LZMA options at preset 6, with the dictionary shrunk to the input when its size is known.
fn options(size: Option<usize>) -> LzmaOptions {
    let mut opts = LzmaOptions::with_preset(PRESET);
    if let Some(size) = size {
        // A power of two, as liblzma's `.lzma` decoder and `sniff` expect of a dictionary size.
        let fit = u32::try_from(size)
            .unwrap_or(u32::MAX)
            .max(MIN_DICT)
            .checked_next_power_of_two()
            .unwrap_or(u32::MAX);
        opts.dict_size = opts.dict_size.min(fit);
    }
    opts
}

/// A streaming encoder; with `size` known the dictionary fits the input and `.lzma` states the size in its header
/// (exactly `size` bytes must then be written).
pub(super) fn encoder_sized<'a>(
    codec: &Codec,
    out: Box<dyn Write + 'a>,
    size: Option<usize>,
) -> Result<Encoder<'a>> {
    let setup =
        |e: io::Error| CryptError::Param(format!("cannot start a {} encoder: {e}", codec.name()));
    let opts = options(size);
    match codec {
        Codec::Lzma => {
            let w =
                LzmaWriter::new_use_header(out, &opts, size.map(|s| s as u64)).map_err(setup)?;
            Ok(Encoder(Box::new(w)))
        }
        Codec::Lzma2Raw => {
            let mut o = Lzma2Options::with_preset(PRESET);
            o.lzma_options = opts;
            Ok(Encoder(Box::new(Lzma2Writer::new(out, o))))
        }
        _ => {
            let mut o = XzOptions::with_preset(PRESET);
            o.lzma_options = opts;
            Ok(Encoder(Box::new(XzWriter::new(out, o).map_err(setup)?)))
        }
    }
}

impl<W: Write> FinishWrite for LzmaWriter<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}

impl<W: Write> FinishWrite for Lzma2Writer<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}

impl<W: Write> FinishWrite for XzWriter<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}
