//! RFC 7932 brotli through the pure-Rust `brotli` crate.

use std::io::{self, Cursor, Read, Write};

use super::{Encoder, FinishWrite};
use crate::{CryptError, Result};

const DEFAULT_QUALITY: u32 = 11;
/// Encoder window log (RFC 7932 allows 10..=24); 22 is the reference encoder's default.
const ENCODE_LGWIN: u32 = 22;
const BUFFER: usize = 4096;

/// Whether a stream's first bits select the "large window" extension (window bits up to 30, so a 1 GiB ring buffer),
/// which is not RFC 7932: WBITS reads 1, then 000, then 001 (brotli `DecodeWindowBits`, RFC 7932 section 9.1).
pub(super) fn is_large_window(first: u8) -> bool {
    first & 0x7f == 0x11
}

pub(super) fn decoder<'a>(mut input: Box<dyn Read + 'a>) -> Result<Box<dyn Read + 'a>> {
    let mut head = [0u8; 1];
    let got = read_up_to(&mut input, &mut head)
        .map_err(|e| CryptError::Data(format!("cannot read brotli: {e}")))?;
    if got == 1 && is_large_window(head[0]) {
        return Err(CryptError::Data(
            "large-window brotli is not RFC 7932 and is refused".into(),
        ));
    }
    let head = head.get(..got).unwrap_or_default().to_vec();
    let joined: Box<dyn Read + 'a> = Box::new(Cursor::new(head).chain(input));
    Ok(Box::new(brotli::Decompressor::new(joined, BUFFER)))
}

fn read_up_to(input: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while let Some(rest) = buf.get_mut(filled..) {
        if rest.is_empty() {
            break;
        }
        match input.read(rest) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

pub(super) fn encoder<'a>(out: Box<dyn Write + 'a>, quality: Option<u32>) -> Encoder<'a> {
    let quality = quality.unwrap_or(DEFAULT_QUALITY);
    Encoder(Box::new(brotli::CompressorWriter::new(
        out,
        BUFFER,
        quality,
        ENCODE_LGWIN,
    )))
}

impl<W: Write> FinishWrite for brotli::CompressorWriter<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}
