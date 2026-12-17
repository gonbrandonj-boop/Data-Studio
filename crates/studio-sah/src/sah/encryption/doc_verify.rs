//! How an open was known to be right, and the key check (a key id) a format stores to tell its key.

use super::*;

/// How an open was known to be right. Nothing that did not check is said to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Verification {
    /// A cipher's tag or HMAC checked under the key, over all of the data (not one part of it).
    VerifiedTag,
    /// The plain bytes read whole (an index parsed), with nothing keyed to check them.
    VerifiedStructure,
    /// Each chunk's tag checked under the key, but nothing (a size, a chunk count) tells whether chunks were cut off
    /// its end.
    VerifiedChunks,
    /// Reserved for Studio's own check of the plain bytes and entries kept in a key profile (never set by an open).
    VerifiedFingerprint,
    /// The key check the file stores ([`Fingerprint`]) matched the key bound: the key is the one it was made with. It
    /// says nothing of the data, so it is not verified.
    KeyMatched,
    /// Its owner said it is right (set by the app, never by an open).
    OwnerConfirmed,
    Unverified,
}

impl Verification {
    #[cfg(test)]
    pub fn verified(self) -> bool {
        !matches!(self, Self::Unverified | Self::KeyMatched)
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::VerifiedTag => "verified by its tag",
            Self::VerifiedChunks => {
                "each chunk verified by its tag (not that none was cut from the end)"
            }
            Self::VerifiedStructure => "verified only by its index reading whole",
            Self::VerifiedFingerprint => "verified by its fingerprint",
            Self::KeyMatched => {
                "its key matched the file's key check (the data itself not verified)"
            }
            Self::OwnerConfirmed => "confirmed by its owner",
            Self::Unverified => "not verified",
        }
    }

    /// This, or [`Self::VerifiedStructure`] when nothing keyed checked and the plain bytes read whole (`parsed`) under
    /// a recipe that verifies by them.
    pub fn with_structure(self, parsed: bool, verify: Verify) -> Self {
        match self {
            Self::Unverified | Self::KeyMatched if parsed && verify == Verify::Parse => {
                Self::VerifiedStructure
            }
            other => other,
        }
    }
}

/// A key check (a key id) the format stores in the file: the first `len` bytes of `hash` over `message`, keyed by (an
/// HMAC) or followed by (a plain hash: `hash(key || message)`) the key bytes, are the file's `len` bytes at `at`. The
/// key bytes are the role's own bytes as its key file holds them, or, when `key` has steps, what those steps make (a
/// KDF's output, the cipher's key): all of it as the format defines it. It says only that the key bound is the one the
/// file was made with (verification `keyMatched`), never that the data is right; a wrong one stops the open before any
/// layer runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fingerprint {
    /// How it is computed (HMAC-SHA256 unless said).
    #[serde(default)]
    pub hash: FingerprintHash,
    pub role: String,
    /// The steps that make the key bytes; none, the role's own bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<KeyStep>,
    pub message: Bytes,
    pub len: usize,
    pub at: Pos,
}

/// How a key check is computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FingerprintHash {
    #[default]
    HmacSha256,
    HmacSha1,
    HmacSha512,
    HmacMd5,
    Sha256,
    Sha1,
    Md5,
}

impl FingerprintHash {
    /// Whether it is an HMAC, and its hash.
    pub(super) fn parts(self) -> (bool, studio_crypt::hash::HashId) {
        use studio_crypt::hash::HashId;
        match self {
            Self::HmacSha256 => (true, HashId::Sha256),
            Self::HmacSha1 => (true, HashId::Sha1),
            Self::HmacSha512 => (true, HashId::Sha512),
            Self::HmacMd5 => (true, HashId::Md5),
            Self::Sha256 => (false, HashId::Sha256),
            Self::Sha1 => (false, HashId::Sha1),
            Self::Md5 => (false, HashId::Md5),
        }
    }
}

/// The whole key check `f` makes for `file`.
pub(super) fn fingerprint_of(
    f: &Fingerprint,
    run: &Run,
    file: &[u8],
) -> std::result::Result<Zeroizing<Vec<u8>>, String> {
    let key = match f.key.is_empty() {
        true => run.role(&f.role)?,
        false => {
            let key = steps::run_steps_once(&f.key, run, file, false)?;
            if steps::tainted(&f.key, false) {
                run.taint.add(&key, super::super::leak::Kind::Key);
            }
            key
        }
    };
    let message = steps::bytes_of(&f.message, run, file)?;
    let (hmac, hash) = f.hash.parts();
    Ok(Zeroizing::new(match hmac {
        true => studio_crypt::hash::hmac(hash, &key, &[&message])
            .map_err(|_| "a key check's key could not be used")?,
        false => studio_crypt::hash::digest(hash, &[&key, &message]),
    }))
}

/// A key made of a role hashed again and again: the role, and each hash in turn (as far as it can be told).
type Chain = (String, Vec<studio_crypt::hash::HashId>);

/// `steps` as a chain of plain hashes of one role (none: `role`'s own bytes); `None` for anything else.
fn chain_of(steps: &[KeyStep], role: &str) -> Option<Chain> {
    let Some((first, rest)) = steps.split_first() else {
        return Some((role.to_string(), Vec::new()));
    };
    let KeyStep::Bytes {
        bytes: Bytes::Role { role },
    } = first
    else {
        return None;
    };
    let mut hashes = Vec::new();
    for s in rest {
        match s {
            KeyStep::Hash {
                hash,
                before: None,
                after: None,
            } => hashes.push(*hash),
            // A key cut short still is that key's first bytes.
            KeyStep::Take { from: 0, .. } => {}
            _ => return None,
        }
    }
    Some((role.clone(), hashes))
}

impl RecipeDoc {
    /// Whether the recipe's key check, as it states it, is (a prefix of) a cipher's key or a step on the way to it:
    /// the check a plain hash of an empty message, the key a chain of plain hashes of the same role it continues.
    /// Shapes this cannot tell are told at open ([`Opened::publishes_key`]).
    pub(crate) fn check_publishes_key(&self) -> bool {
        let Some(f) = &self.fingerprint else {
            return false;
        };
        let (hmac, hash) = f.hash.parts();
        let empty = match &f.message {
            Bytes::Hex { hex } => hex.is_empty(),
            Bytes::Text { text } => text.is_empty(),
            _ => false,
        };
        let Some((role, mut check)) = chain_of(&f.key, &f.role).filter(|_| !hmac && empty) else {
            return false;
        };
        check.push(hash);
        let mut shows = false;
        layers::each_cipher(&self.layers, &mut |recipe, key| {
            let Some((r, mut chain)) = chain_of(key, "key") else {
                return;
            };
            match recipe.kdf {
                super::super::recipe::Kdf::Raw => {}
                super::super::recipe::Kdf::Sha256 { .. } => {
                    chain.push(studio_crypt::hash::HashId::Sha256);
                }
                super::super::recipe::Kdf::Digest { hash, .. } => chain.push(hash.id()),
                _ => return,
            }
            shows |= r == role && chain.starts_with(&check);
        });
        shows
    }
}
