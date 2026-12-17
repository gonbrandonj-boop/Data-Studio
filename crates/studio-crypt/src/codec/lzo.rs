//! Raw LZO1X blocks through `lzokay-native` (MIT; a Rust port of lzokay, whose decoder reads what
//! `lzo1x_decompress_safe` reads). Chosen over `lzo1x` (GPL-2.0), `rust-lzo` (GPL, transpiled) and `minilzo-rs` (C).

use super::{SizePrefix, lz4::max_output, split_prefix, write_prefix};
use crate::{CryptError, Result};

/// The end-of-stream marker (an M4 match of distance 0), all `lzo1x_1_compress` writes for empty input.
const EMPTY_STREAM: [u8; 3] = [0x11, 0x00, 0x00];

pub(super) fn decode(input: &[u8], prefix: SizePrefix, cap: usize) -> Result<Vec<u8>> {
    let (stated, body) = split_prefix(input, prefix, cap)?;
    // A stated size of 0 is empty plain, stored as the prefix alone or with the end-of-stream marker.
    if stated == Some(0) && (body.is_empty() || body == EMPTY_STREAM) {
        return Ok(Vec::new());
    }
    // LZO1X runs are bounded like LZ4's: a zero length byte adds 255 to a run.
    let limit = match stated {
        Some(n) if n > max_output(body.len()) => {
            return Err(CryptError::Data(
                "the size prefix exceeds what the block can hold".into(),
            ));
        }
        Some(n) => n,
        None => cap,
    };
    let out = match lzokay_native::decompress_all_bounded(body, limit) {
        Ok(out) => out,
        Err(lzokay_native::Error::OutputOverrun) if stated.is_none() => {
            return Err(CryptError::TooLarge(cap));
        }
        Err(e) => return Err(CryptError::Data(format!("corrupt lzo1x block: {e}"))),
    };
    if stated.is_some_and(|s| s != out.len()) {
        return Err(CryptError::Data(
            "the lzo1x block does not decode to its stated size".into(),
        ));
    }
    Ok(out)
}

pub(super) fn encode(input: &[u8], prefix: SizePrefix) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    write_prefix(&mut out, prefix, input.len())?;
    if input.is_empty() {
        // lzokay writes nothing for empty input; LZO 2.x lzo1x_1 writes the bare end-of-stream marker.
        out.extend_from_slice(&EMPTY_STREAM);
        return Ok(out);
    }
    let block = lzokay_native::compress(input)
        .map_err(|e| CryptError::Param(format!("cannot lzo1x-encode: {e}")))?;
    out.extend_from_slice(&block);
    Ok(out)
}
