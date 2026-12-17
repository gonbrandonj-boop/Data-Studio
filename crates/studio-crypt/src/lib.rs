//! Primitives for encrypted archives, each a pure function over bytes proven by published known-answer vectors.
//!
//! Contract shared by every module: inputs are hostile (no panic on any input, no allocation from an unchecked size,
//! bounded work), key bytes live in `Zeroizing` buffers and are never formatted by `Debug` or an error message.

pub mod block;
pub mod bytewise;
pub mod codec;
pub mod error;
pub mod hash;
pub mod kdf;
pub mod keytext;
pub mod mode;
pub mod pad;
pub mod stream;
pub mod wrap;

pub use error::{CryptError, Result};
