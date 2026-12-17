//! bzip2 through the `bzip2` crate (its default backend, `libbz2-rs-sys`, is a pure-Rust port of libbzip2 1.0.8).

use std::io::{self, Read, Write};

use super::{Encoder, FinishWrite};

/// libbzip2's default block size (900 KiB).
const DEFAULT_LEVEL: u32 = 9;

/// Concatenated streams decode as one, as `bzip2 -d` reads them.
pub(super) fn decoder<'a>(input: Box<dyn Read + 'a>) -> Box<dyn Read + 'a> {
    Box::new(bzip2::read::MultiBzDecoder::new(input))
}

pub(super) fn encoder<'a>(out: Box<dyn Write + 'a>, level: Option<u32>) -> Encoder<'a> {
    let level = bzip2::Compression::new(level.unwrap_or(DEFAULT_LEVEL));
    Encoder(Box::new(bzip2::write::BzEncoder::new(out, level)))
}

impl<W: Write> FinishWrite for bzip2::write::BzEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}
