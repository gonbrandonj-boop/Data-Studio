//! Raw snappy and the snappy framing format through `snap`.

use std::io::{self, Read, Write};

use super::{Encoder, FinishWrite};
use crate::{CryptError, Result};

/// A snappy element of n input bytes yields at most 32 output bytes per byte (a 2-byte copy of up to 64 bytes).
const MAX_RATIO: usize = 32;
const SLACK: usize = 64;

pub(super) fn decode_raw(input: &[u8], cap: usize) -> Result<Vec<u8>> {
    let len = snap::raw::decompress_len(input)
        .map_err(|e| CryptError::Data(format!("corrupt snappy block: {e}")))?;
    if len > cap {
        return Err(CryptError::TooLarge(cap));
    }
    if len > input.len().saturating_mul(MAX_RATIO).saturating_add(SLACK) {
        return Err(CryptError::Data(
            "the snappy length exceeds what the block can hold".into(),
        ));
    }
    snap::raw::Decoder::new()
        .decompress_vec(input)
        .map_err(|e| CryptError::Data(format!("corrupt snappy block: {e}")))
}

pub(super) fn encode_raw(input: &[u8]) -> Result<Vec<u8>> {
    snap::raw::Encoder::new()
        .compress_vec(input)
        .map_err(|e| CryptError::Param(format!("cannot snappy-encode: {e}")))
}

pub(super) fn frame_decoder<'a>(input: Box<dyn Read + 'a>) -> Box<dyn Read + 'a> {
    Box::new(snap::read::FrameDecoder::new(input))
}

pub(super) fn frame_encoder<'a>(out: Box<dyn Write + 'a>) -> Encoder<'a> {
    Encoder(Box::new(snap::write::FrameEncoder::new(out)))
}

impl<W: Write> FinishWrite for snap::write::FrameEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self)
            .into_inner()
            .map_err(|e| io::Error::other(e.error().to_string()))?
            .flush()
    }
}
