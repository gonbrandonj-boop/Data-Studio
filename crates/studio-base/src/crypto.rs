//! SHA-256 of bytes, files and streams.

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{FormatError, Result};

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// SHA-256 of a whole file, read 1 MiB at a time.
pub fn sha256_file(path: &Path) -> Result<[u8; 32]> {
    std::fs::File::open(path)
        .and_then(|mut file| sha256_reader(&mut file))
        .map_err(|e| FormatError::io(path, e))
}

/// SHA-256 of what is left to read, 1 MiB at a time.
pub fn sha256_reader(from: &mut impl std::io::Read) -> std::io::Result<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match from.read(&mut buf) {
            Ok(0) => return Ok(hasher.finalize().into()),
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}
