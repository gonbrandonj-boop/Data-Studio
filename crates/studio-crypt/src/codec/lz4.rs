//! LZ4 frames and raw LZ4 blocks through `lz4_flex` (safe decode and encode).

use std::cell::Cell;
use std::io::{self, Read, Write};
use std::rc::Rc;

use lz4_flex::block::DecompressError;
use lz4_flex::frame::{FrameDecoder, FrameEncoder};

use super::{Encoder, FinishWrite, SizePrefix, split_prefix, write_prefix};
use crate::{CryptError, Result};

/// An LZ4 block cannot grow more than this per input byte (a 255 length-extension byte adds 255 output bytes).
const MAX_RATIO: usize = 255;
const SLACK: usize = 64;

pub(super) fn frame_decoder<'a>(input: Box<dyn Read + 'a>) -> Box<dyn Read + 'a> {
    let exhausted = Rc::new(Cell::new(false));
    let walker = FrameWalker {
        inner: input,
        step: Step::Collect(Field::Magic),
        buf: [0; 4],
        have: 0,
        exhausted: exhausted.clone(),
    };
    Box::new(Frames {
        inner: FrameDecoder::new(walker),
        exhausted,
    })
}

/// `lz4_flex` 0.14 answers 0 at the end of every frame and goes on with the next frame on the following read; this
/// reads on until the input itself is exhausted, so concatenated frames decode as one stream.
struct Frames<'a> {
    inner: FrameDecoder<FrameWalker<'a>>,
    exhausted: Rc<Cell<bool>>,
}

impl Read for Frames<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = self.inner.read(buf)?;
            // Each empty answer either ended a frame (the next read consumes input) or met the end of the input.
            if n > 0 || buf.is_empty() || self.exhausted.get() {
                return Ok(n);
            }
        }
    }
}

/// LZ4 frame format 1.6.x: the frame magic, the skippable-frame magics 0x184D2A50..=0x184D2A5F.
const MAGIC: u32 = 0x184D_2204;
const SKIPPABLE: std::ops::RangeInclusive<u32> = 0x184D_2A50..=0x184D_2A5F;
const UNCOMPRESSED_BIT: u32 = 0x8000_0000;

/// What the next collected 1 or 4 bytes are.
#[derive(Clone, Copy)]
enum Field {
    Magic,
    Flags,
    BlockSize { block_sum: bool, content_sum: bool },
    SkippableSize,
}

#[derive(Clone, Copy)]
enum Step {
    Collect(Field),
    Skip {
        left: u64,
        then: Field,
    },
    /// Not an LZ4 frame: the decoder reports that itself.
    Unknown,
}

/// Follows the frame structure of the bytes passing through, so that an input ending between two blocks of a frame is
/// reported as truncated: `lz4_flex` 0.14 takes an end of input before a block header for the end of the stream.
struct FrameWalker<'a> {
    inner: Box<dyn Read + 'a>,
    step: Step,
    buf: [u8; 4],
    have: usize,
    /// Set once the input has answered 0.
    exhausted: Rc<Cell<bool>>,
}

impl FrameWalker<'_> {
    fn feed(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            match self.step {
                Step::Unknown => return,
                Step::Skip { left, then } => {
                    let take = usize::try_from(left).unwrap_or(usize::MAX).min(bytes.len());
                    bytes = bytes.get(take..).unwrap_or_default();
                    let left = left - take as u64;
                    self.step = if left == 0 {
                        Step::Collect(then)
                    } else {
                        Step::Skip { left, then }
                    };
                }
                Step::Collect(field) => {
                    let need = if matches!(field, Field::Flags) { 1 } else { 4 };
                    let take = (need - self.have).min(bytes.len());
                    if let (Some(dst), Some(src)) = (
                        self.buf.get_mut(self.have..self.have + take),
                        bytes.get(..take),
                    ) {
                        dst.copy_from_slice(src);
                    }
                    bytes = bytes.get(take..).unwrap_or_default();
                    self.have += take;
                    if self.have == need {
                        self.have = 0;
                        self.step = next(field, self.buf);
                    }
                }
            }
        }
    }

    fn at_frame_boundary(&self) -> bool {
        matches!(self.step, Step::Collect(Field::Magic) | Step::Unknown) && self.have == 0
    }
}

/// The step after a complete field.
fn next(field: Field, buf: [u8; 4]) -> Step {
    let word = u32::from_le_bytes(buf);
    let skip = |left: u64, then: Field| {
        if left == 0 {
            Step::Collect(then)
        } else {
            Step::Skip { left, then }
        }
    };
    match field {
        Field::Magic if word == MAGIC => Step::Collect(Field::Flags),
        Field::Magic if SKIPPABLE.contains(&word) => Step::Collect(Field::SkippableSize),
        Field::Magic => Step::Unknown,
        Field::Flags => {
            let flg = buf[0];
            // BD, then the content size (FLG bit 3), the dictionary id (bit 0), and the header checksum byte.
            let rest = 1 + 8 * u64::from(flg >> 3 & 1) + 4 * u64::from(flg & 1) + 1;
            skip(
                rest,
                Field::BlockSize {
                    block_sum: flg >> 4 & 1 == 1,
                    content_sum: flg >> 2 & 1 == 1,
                },
            )
        }
        Field::BlockSize { content_sum, .. } if word == 0 => {
            skip(if content_sum { 4 } else { 0 }, Field::Magic)
        }
        Field::BlockSize {
            block_sum,
            content_sum,
        } => {
            let data = u64::from(word & !UNCOMPRESSED_BIT) + if block_sum { 4 } else { 0 };
            skip(
                data,
                Field::BlockSize {
                    block_sum,
                    content_sum,
                },
            )
        }
        Field::SkippableSize => skip(u64::from(word), Field::Magic),
    }
}

impl Read for FrameWalker<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n == 0 && !buf.is_empty() {
            self.exhausted.set(true);
        }
        if n == 0 && !buf.is_empty() && !self.at_frame_boundary() {
            // Not UnexpectedEof: lz4_flex maps that kind to a quiet end of stream.
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the lz4 frame ends early",
            ));
        }
        self.feed(buf.get(..n).unwrap_or_default());
        Ok(n)
    }
}

pub(super) fn frame_encoder<'a>(out: Box<dyn Write + 'a>) -> Encoder<'a> {
    Encoder(Box::new(FrameEncoder::new(out)))
}

impl<W: Write> FinishWrite for FrameEncoder<W> {
    fn complete(self: Box<Self>) -> io::Result<()> {
        (*self).finish().map_err(io::Error::other)?.flush()
    }
}

/// The most output `len` block bytes can produce.
pub(super) fn max_output(len: usize) -> usize {
    len.saturating_mul(MAX_RATIO).saturating_add(SLACK)
}

pub(super) fn decode_block(input: &[u8], prefix: SizePrefix, cap: usize) -> Result<Vec<u8>> {
    let (stated, body) = split_prefix(input, prefix, cap)?;
    // A stated size of 0 is empty plain, stored as the prefix alone or with an empty block (one 0 token).
    if stated == Some(0) && matches!(body, [] | [0]) {
        return Ok(Vec::new());
    }
    let bound = max_output(body.len());
    let limit = match stated {
        Some(n) if n > bound => {
            return Err(CryptError::Data(
                "the size prefix exceeds what the block can hold".into(),
            ));
        }
        Some(n) => n,
        None => bound.min(cap),
    };
    // With no stated size, start at a typical ratio and double on demand, so memory tracks the real output instead
    // of the 255x worst case; the re-decodes at most double the total work.
    let mut room = match stated {
        Some(n) => n,
        None => limit.min(first_guess(body.len())),
    };
    loop {
        let mut out = Vec::new();
        out.try_reserve_exact(room)
            .map_err(|_| CryptError::TooLarge(cap))?;
        out.resize(room, 0);
        match lz4_flex::block::decompress_into(body, &mut out) {
            Ok(n) => {
                if stated.is_some_and(|s| s != n) {
                    return Err(CryptError::Data(
                        "the lz4 block does not decode to its stated size".into(),
                    ));
                }
                out.truncate(n);
                return Ok(out);
            }
            Err(DecompressError::OutputTooSmall { .. }) if stated.is_none() && room < limit => {
                room = room.saturating_mul(2).min(limit);
            }
            Err(DecompressError::OutputTooSmall { .. })
                if stated.is_none() && limit == cap && bound > cap =>
            {
                return Err(CryptError::TooLarge(cap));
            }
            Err(e) => return Err(CryptError::Data(format!("corrupt lz4 block: {e}"))),
        }
    }
}

/// The first buffer for a block of unknown output size: 4x the input (typical LZ4 ratios are 2-3x) plus slack.
pub(super) fn first_guess(len: usize) -> usize {
    len.saturating_mul(4).saturating_add(SLACK)
}

pub(super) fn encode_block(input: &[u8], prefix: SizePrefix) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    write_prefix(&mut out, prefix, input.len())?;
    out.extend_from_slice(&lz4_flex::block::compress(input));
    Ok(out)
}
