//! The one error type of the crate. Its messages never quote key or plain bytes.

/// Why a primitive refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptError {
    /// A parameter is out of range or does not fit the primitive (a key length, a nonce length, a tag length…).
    #[error("{0}")]
    Param(String),
    /// An authentication tag or MAC did not check.
    #[error("the authentication tag does not check")]
    Auth,
    /// The data does not decode (bad padding, a corrupt stream, a length that is not whole blocks…).
    #[error("{0}")]
    Data(String),
    /// An output would exceed the stated cap.
    #[error("the output would exceed {0} bytes")]
    TooLarge(usize),
}

pub type Result<T> = std::result::Result<T, CryptError>;
