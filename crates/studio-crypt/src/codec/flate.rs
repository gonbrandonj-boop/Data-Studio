//! zlib (RFC 1950), raw deflate (RFC 1951) and gzip (RFC 1952) through `flate2` on its pure-Rust miniz_oxide backend.

use std::io::{self, Read, Write};

use flate2::Compression;
use flate2::read::{DeflateDecoder, MultiGzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};

use super::{Codec, Encoder, FinishWrite};

const DEFAULT_LEVEL: u32 = 6;

pub(super) fn decoder<'a>(codec: &Codec, input: Box<dyn Read + 'a>) -> Box<dyn Read + 'a> {
    match codec {
        Codec::Zlib { .. } => Box::new(ZlibDecoder::new(input)),
        Codec::Gzip { .. } => Box::new(MultiGzDecoder::new(input)),
        _ => Box::new(DeflateDecoder::new(input)),
    }
}

pub(super) fn encoder<'a>(codec: &Codec, out: Box<dyn Write + 'a>) -> Encoder<'a> {
    match codec {
        Codec::Zlib { level } => Encoder(Box::new(ZlibEncoder::new(out, compression(*level)))),
        Codec::Gzip { level } => Encoder(Box::new(GzEncoder::new(out, compression(*level)))),
        Codec::Deflate { level } => {
            Encoder(Box::new(DeflateEncoder::new(out, compression(*level))))
        }
        _ => Encoder(Box::new(DeflateEncoder::new(out, compression(None)))),
    }
}

fn compression(level: Option<u32>) -> Compression {
    Compression::new(level.unwrap_or(DEFAULT_LEVEL))
}

impl<W: Write> FinishWrite for ZlibEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}

impl<W: Write> FinishWrite for DeflateEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}

impl<W: Write> FinishWrite for GzEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish()?.flush()
    }
}
