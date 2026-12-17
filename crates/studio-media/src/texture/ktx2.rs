//! The KTX 2.0 container of a studio texture, read and written exactly.
//!
//! The reader enforces the container's rules: one 2D face and layer, no supercompression, a complete mip chain, the exact
//! Khronos data format descriptor of the format (or the BC7 model 136), and a file-levels key. The writer
//! lays bytes out in a fixed order (header, level index, descriptor, `KTXwriter` and the file-levels key, levels
//! smallest first, each aligned to its block size), so a texture read and written back is the same file.

use crate::error::{FormatError, Result};

/// A texel format the reader accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TexFormat {
    Rgba8,
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
}

impl TexFormat {
    /// Bytes of one 4x4 block, or 0 for RGBA8.
    pub fn block_bytes(self) -> usize {
        match self {
            Self::Rgba8 => 0,
            Self::Bc1 | Self::Bc4 => 8,
            Self::Bc2 | Self::Bc3 | Self::Bc5 | Self::Bc7 => 16,
        }
    }

    /// The name the client's tools print (`R8G8B8A8`, `BC1` ... `BC7`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Rgba8 => "R8G8B8A8",
            Self::Bc1 => "BC1",
            Self::Bc2 => "BC2",
            Self::Bc3 => "BC3",
            Self::Bc4 => "BC4",
            Self::Bc5 => "BC5",
            Self::Bc7 => "BC7",
        }
    }

    /// Row bytes and rows of a level of `width` x `height` (`LevelShape`).
    pub fn level_shape(self, width: u32, height: u32) -> (usize, usize) {
        match self.block_bytes() {
            0 => (width as usize * 4, height as usize),
            b => (
                (width as usize).div_ceil(4) * b,
                (height as usize).div_ceil(4),
            ),
        }
    }

    pub fn level_bytes(self, width: u32, height: u32) -> usize {
        let (row, rows) = self.level_shape(width, height);
        row * rows
    }

    /// The bytes of every level of the full chain, which the game makes where a file has fewer (`WithOriginalMipChain`).
    pub fn chain_bytes(self, width: u32, height: u32) -> usize {
        (0..full_mip_count(width, height))
            .map(|n| level_size(width, height, n))
            .map(|(w, h)| self.level_bytes(w, h))
            .sum()
    }
}

fn fail(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("KTX2: {}", message.into()))
}

/// Serialised as the name the client's tools print.
impl serde::Serialize for TexFormat {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

/// `FullMipCount`: 1 + the number of times the larger side halves while above 1.
pub fn full_mip_count(width: u32, height: u32) -> u32 {
    let mut count = 1;
    let mut extent = width.max(height);
    while extent > 1 {
        count += 1;
        extent /= 2;
    }
    count
}

/// The size of mip level `n`.
pub fn level_size(width: u32, height: u32, n: u32) -> (u32, u32) {
    ((width >> n).max(1), (height >> n).max(1))
}

/// A decoded texture: every level of the chain (0 = largest) as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub format: TexFormat,
    pub width: u32,
    pub height: u32,
    /// Every level of the full chain, level 0 first.
    pub levels: Vec<Vec<u8>>,
    /// How many leading levels came from the legacy file (the rest were generated).
    pub file_levels: u32,
}

/// `CheckSize`: the legacy decoder's budget, and whole blocks for BC7.
pub fn check_size(format: TexFormat, width: u32, height: u32) -> Result<()> {
    if width == 0
        || height == 0
        || width > 16384
        || height > 16384
        || u64::from(width) * u64::from(height) > 8192 * 8192
    {
        return Err(fail("dimension budget exceeded"));
    }
    if format == TexFormat::Bc7 && (!width.is_multiple_of(4) || !height.is_multiple_of(4)) {
        return Err(fail("BC7 texture is not whole blocks"));
    }
    Ok(())
}
