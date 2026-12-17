//! Zstandard (RFC 8878) through the `zstd` crate (bindings to the reference C library; legacy formats disabled).

use std::io::{self, Read, Write};

use super::{Encoder, FinishWrite};
use crate::{CryptError, Result};

const DEFAULT_LEVEL: u32 = 3;
/// The smallest window limit applied: streams written without a content size use up to 8 MiB windows (level 19).
const MIN_WINDOW_LOG: u32 = 23;
/// The format's largest window on 64-bit targets.
const MAX_WINDOW_LOG: u32 = 31;
/// Level 19 is the last whose unknown-size window fits [`MIN_WINDOW_LOG`].
const ULTRA_FROM: i32 = 19;

/// The window log a decoder needs to produce `cap` bytes, at least [`MIN_WINDOW_LOG`].
fn window_log(cap: u64) -> u32 {
    let needed = u64::BITS - cap.saturating_sub(1).leading_zeros();
    needed.clamp(MIN_WINDOW_LOG, MAX_WINDOW_LOG)
}

pub(super) fn decoder<'a>(input: Box<dyn Read + 'a>, cap: u64) -> Result<Box<dyn Read + 'a>> {
    let setup = |e: io::Error| CryptError::Data(format!("cannot start a zstd decoder: {e}"));
    let mut dec = zstd::stream::read::Decoder::new(input).map_err(setup)?;
    dec.window_log_max(window_log(cap)).map_err(setup)?;
    Ok(Box::new(dec))
}

pub(super) fn encoder<'a>(out: Box<dyn Write + 'a>, level: Option<u32>) -> Result<Encoder<'a>> {
    let level = i32::try_from(level.unwrap_or(DEFAULT_LEVEL)).unwrap_or(1);
    let setup = |e: io::Error| CryptError::Param(format!("cannot start a zstd encoder: {e}"));
    let mut enc = zstd::stream::write::Encoder::new(out, level).map_err(setup)?;
    // Levels 20..=22 pick windows up to 128 MiB for streams of unknown size; hold them to what `decoder` accepts.
    if level > ULTRA_FROM {
        enc.window_log(MIN_WINDOW_LOG).map_err(setup)?;
    }
    Ok(Encoder(Box::new(enc)))
}

impl<W: Write> FinishWrite for zstd::stream::write::Encoder<'_, W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}
