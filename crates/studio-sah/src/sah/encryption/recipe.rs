//! How an encrypted file lies in its bytes ([`Recipe`], a recipe file's cipher layer and the Keys dialog's stated
//! layout): any block cipher in any mode, or a stream cipher, its key from a key file by a [`Kdf`], and the frame around
//! the data (header, trailer, IV or nonce, tags, additional data, chunks, a size field). Reading and writing by it is
//! [`super::frame`]; the cipher itself [`super::engine`]. Layouts saved before the cipher was more than AES read
//! unchanged: every field added since has a default that is the old behaviour.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use studio_crypt::block::{BlockSpec, CipherId, block_size};
use studio_crypt::mode::Counter;
use studio_crypt::pad::Padding;
use studio_crypt::stream::Rounds;
use zeroize::Zeroizing;

use super::cipher::{BLOCK, NONCE, TAG};

/// The longest IV or nonce made from the key rather than read from the file: XChaCha's 24 bytes, IGE's 32.
pub(crate) const MAX_KEY_IV: usize = 32;

/// An IV or nonce made from the key (at most [`MAX_KEY_IV`] bytes): secret until written, so wiped.
pub(crate) type KeyIv = zeroize::Zeroizing<Vec<u8>>;
use super::defaults::{aes, is_aes, is_false};
use super::kdf;
use super::schema as mirror;

#[path = "recipe_check.rs"]
mod check;
#[path = "recipe_chunk.rs"]
mod chunk;
#[path = "recipe_key.rs"]
mod key;
#[path = "recipe_words.rs"]
mod words;

use check::chunk_size_ok;
pub use chunk::*;

/// The mode: a block cipher's (AES's legacy seven first, as saved layouts name them), or `stream` for the
/// recipe's stream cipher (`stream`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// GCM (SP 800-38D): a 12-byte nonce unless `nonceLen` says, a 16-byte tag unless `tagLen` says.
    Gcm,
    /// ECB: each block by itself, no IV.
    Ecb,
    /// CBC (SP 800-38A).
    Cbc,
    /// CTR (SP 800-38A): the IV the first counter block, its counter field all of it unless `counter` says.
    Ctr,
    /// CFB, its segment `segment` bytes (a whole block unless said; 1 is CFB-8).
    Cfb,
    /// OFB (SP 800-38A).
    Ofb,
    /// EAX (CTR from an OMAC of the nonce, and an OMAC tag): pycryptodome's usual mode.
    Eax,
    /// CBC with ciphertext stealing, CS1 of SP 800-38A's addendum: the last two blocks in order, the second last
    /// cut short. No padding; at least a block.
    CbcCs1,
    /// CBC with ciphertext stealing, CS2: as CS1, but the last two blocks swapped when the last is short.
    CbcCs2,
    /// CBC with ciphertext stealing, CS3 (Kerberos): the last two blocks always swapped.
    CbcCs3,
    /// PCBC: each block's input xored with the plain and cipher blocks before it.
    Pcbc,
    /// Infinite Garble Extension: an IV of two blocks.
    Ige,
    /// XTS (IEEE 1619): the key's two halves, data units of `xts`'s sector size numbered from its first.
    Xts,
    /// CCM (SP 800-38C): a 12-byte nonce unless `nonceLen` says (7 to 13), an even tag.
    Ccm,
    /// OCB3 (RFC 7253).
    Ocb,
    /// SIV (RFC 5297): the key's two halves, its tag the synthetic IV.
    Siv,
    /// AES-GCM-SIV (RFC 8452).
    GcmSiv,
    /// The recipe's stream cipher (`stream`).
    Stream,
}

impl Mode {
    /// Whether it carries a tag (a stream cipher's AEAD).
    pub fn aead(self) -> bool {
        matches!(
            self,
            Self::Gcm | Self::Eax | Self::Ccm | Self::Ocb | Self::Siv | Self::GcmSiv
        )
    }

    /// Whether it takes whole blocks (and so a padding).
    pub fn whole_blocks(self) -> bool {
        matches!(self, Self::Ecb | Self::Cbc | Self::Pcbc | Self::Ige)
    }

    /// Whether its tag is from a 128-bit block cipher only.
    fn needs_128(self) -> bool {
        matches!(
            self,
            Self::Gcm | Self::Eax | Self::Ccm | Self::Ocb | Self::Siv | Self::GcmSiv | Self::Xts
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Gcm => "GCM",
            Self::Ecb => "ECB",
            Self::Cbc => "CBC",
            Self::Ctr => "CTR",
            Self::Cfb => "CFB",
            Self::Ofb => "OFB",
            Self::Eax => "EAX",
            Self::CbcCs1 => "CBC-CS1",
            Self::CbcCs2 => "CBC-CS2",
            Self::CbcCs3 => "CBC-CS3",
            Self::Pcbc => "PCBC",
            Self::Ige => "IGE",
            Self::Xts => "XTS",
            Self::Ccm => "CCM",
            Self::Ocb => "OCB3",
            Self::Siv => "SIV",
            Self::GcmSiv => "GCM-SIV",
            Self::Stream => "stream",
        }
    }
}

/// A place in the bytes this layer is given: `at` bytes from their start, or (`fromEnd`) `at` bytes before their end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pos {
    pub at: usize,
    #[serde(default)]
    pub from_end: bool,
}

impl Pos {
    pub const fn start(at: usize) -> Self {
        Self {
            at,
            from_end: false,
        }
    }

    pub const fn end(at: usize) -> Self {
        Self { at, from_end: true }
    }

    /// The place `n` bytes further on (towards the end): the end of `n` bytes that lie here.
    fn ahead(self, n: usize) -> Self {
        let at = if self.from_end {
            self.at.saturating_sub(n)
        } else {
            self.at.saturating_add(n)
        };
        Self { at, ..self }
    }

    /// Its offset in a file of `len` bytes.
    pub(crate) fn offset(self, len: usize) -> Option<usize> {
        if self.from_end {
            len.checked_sub(self.at)
        } else {
            Some(self.at)
        }
    }

    /// The `n` bytes there.
    pub(crate) fn bytes(self, file: &[u8], n: usize) -> Option<&[u8]> {
        let at = self.offset(file.len())?;
        file.get(at..at.checked_add(n)?)
    }

    pub(crate) fn words(self) -> String {
        match self.from_end {
            false => format!("byte {}", self.at),
            true => format!("{} bytes before the end", self.at),
        }
    }
}

/// Where the IV or nonce is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Iv {
    /// In the file; a new one each time it is written.
    At { pos: Pos },
    /// After the key in its key file (its first 12 bytes for GCM).
    FromKey,
    /// Zero.
    Zero,
    /// The key derivation's output after the key (OpenSSL's `EVP_BytesToKey` and `-pbkdf2`, .NET's `Rfc2898DeriveBytes`,
    /// a SHA-256 or SHA-512 split in two).
    KdfTail,
    /// The key's first bytes (as many as the IV's: a block at least).
    KeyHead,
    /// MD5 of the key file's bytes.
    KeyMd5,
    /// The key file's first bytes, as many as the IV's (a passphrase that is also the IV).
    InputHead,
}

impl Iv {
    /// Whether the IV comes from the key or its derivation, not the file.
    pub fn from_key(self) -> bool {
        !matches!(self, Self::At { .. } | Self::Zero)
    }
}

/// A run of the bytes this layer is given (a salt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Span {
    pub pos: Pos,
    pub len: usize,
}

/// How the key file's bytes become the cipher's key of `len` bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Kdf {
    /// As they are.
    Raw,
    /// SHA-256 of them, its first `len` bytes.
    Sha256 { len: usize },
    /// HKDF-SHA256, the salt (none: 32 zero bytes) from the file and `info` as text (or the text `infoBy` picks).
    Hkdf {
        salt: Option<Span>,
        #[serde(default)]
        info: String,
        len: usize,
        #[serde(default, rename = "infoBy", skip_serializing_if = "Option::is_none")]
        info_by: Option<InfoBy>,
    },
    /// PBKDF2, HMAC-SHA256 unless `prf` says otherwise, the salt from the file.
    Pbkdf2 {
        salt: Option<Span>,
        iterations: u32,
        len: usize,
        #[serde(default = "sha256", skip_serializing_if = "is_sha256")]
        prf: kdf::Hash,
    },
    /// A digest of them (MD5, SHA-1 or SHA-512), its first `len` bytes.
    Digest { hash: kdf::Hash, len: usize },
    /// OpenSSL's `EVP_BytesToKey` (one round): the digest of them and the salt, chained, its first `len` bytes.
    Evp {
        hash: kdf::Hash,
        salt: Option<Span>,
        len: usize,
    },
}

fn sha256() -> kdf::Hash {
    kdf::Hash::Sha256
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_sha256(h: &kdf::Hash) -> bool {
    *h == kdf::Hash::Sha256
}

/// An HKDF info chosen by a byte of the header: the text of the one-character key that byte is
/// (`{"at": 10, "values": {"H": "…/sah", "F": "…/saf"}}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InfoBy {
    pub at: usize,
    pub values: std::collections::BTreeMap<String, String>,
}

/// A header field holding the chunk size: `width` (2, 4 or 8) bytes little-endian at `pos` (from the start, within
/// the header), refused outside `min..=max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChunkSizeAt {
    pub pos: Pos,
    pub width: usize,
    #[serde(default = "min_chunk")]
    pub min: usize,
    #[serde(default = "max_chunk")]
    pub max: usize,
}

const fn min_chunk() -> usize {
    MIN_CHUNK
}

const fn max_chunk() -> usize {
    MAX_CHUNK
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Kdf {
    /// The salt it reads from the file.
    pub fn salt(&self) -> Option<Span> {
        match self {
            Self::Hkdf { salt, .. } | Self::Pbkdf2 { salt, .. } | Self::Evp { salt, .. } => *salt,
            _ => None,
        }
    }
}

/// A stream cipher (mode `stream`): `studio_crypt::stream`'s, and its two AEADs (their 16-byte tag where the
/// recipe's tag lies).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum StreamSpec {
    /// RC4, its first `drop` keystream bytes discarded. No nonce.
    Rc4 {
        #[serde(default)]
        drop: u64,
    },
    /// RFC 8439 ChaCha: a 12-byte nonce.
    ChaCha {
        #[schemars(with = "mirror::Rounds")]
        rounds: Rounds,
        #[serde(default)]
        counter: u32,
    },
    /// Bernstein's ChaCha: an 8-byte nonce.
    ChaChaDjb {
        #[schemars(with = "mirror::Rounds")]
        rounds: Rounds,
        #[serde(default)]
        counter: u64,
    },
    XChaCha20 {
        #[serde(default)]
        counter: u32,
    },
    Salsa {
        #[schemars(with = "mirror::Rounds")]
        rounds: Rounds,
        #[serde(default)]
        counter: u64,
    },
    XSalsa20 {
        #[serde(default)]
        counter: u64,
    },
    ChaCha20Poly1305,
    XChaCha20Poly1305,
}

/// A range of the bytes this layer is given, `from` to `to` (not included).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Range {
    pub from: Pos,
    pub to: Pos,
}

impl Range {
    /// Its offsets in a file of `len` bytes.
    pub(crate) fn resolve(self, len: usize) -> Option<std::ops::Range<usize>> {
        let (a, b) = (self.from.offset(len)?, self.to.offset(len)?);
        (a <= b && b <= len).then_some(a..b)
    }
}

/// The additional data a tag covers, beyond the header (`aadHeader`): these ranges of the bytes this layer is given, one after
/// another, with the `zero` ranges (and the tag) as zero bytes. They lie outside the encrypted data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Aad {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<Range>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zero: Vec<Range>,
    /// Ranges of the bytes the partial layer this cipher lies in is given (a plain header before its `from` range),
    /// before the other ranges. They lie outside the ranges that partial layer changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outer: Vec<Range>,
    /// Constant bytes (hex) before all the rest: a format's own name or version authenticated with the data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hex: Option<String>,
}

/// XTS's data units: `sector` bytes each, the first numbered `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Xts {
    pub sector: usize,
    #[serde(default)]
    pub first: u64,
}

/// How an encrypted index lies in its file: `header` bytes, then the encrypted data, then `trailer` bytes. The
/// header and trailer are kept as they were when the index is written back, but for a new nonce or IV, the tags and
/// the size field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    pub mode: Mode,
    pub kdf: Kdf,
    pub header: usize,
    #[serde(default)]
    pub trailer: usize,
    /// The IV or nonce (ECB, XTS: none, kind `zero`; chunks that store their own: none).
    pub iv: Iv,
    /// The tag, the whole data in one, anywhere in the file for any tagged mode (`{"at": 16, "fromEnd": true}`: at the
    /// end). `None` in chunks (each chunk's lies by it) and in untagged modes; for SIV, `None` is RFC 5297's order: the
    /// tag just before the ciphertext, the header's last bytes.
    #[serde(default)]
    pub tag: Option<Pos>,
    /// Tagged modes: the header is its additional data (each chunk's too).
    #[serde(default)]
    pub aad_header: bool,
    /// The size field's bytes are zero in that additional data.
    #[serde(default)]
    pub aad_zero_size: bool,
    /// Whole-block modes: PKCS#7 padded; otherwise zero-filled to a whole block (and the fill kept). `padding`
    /// names any other padding.
    #[serde(default)]
    pub padded: bool,
    #[serde(default)]
    pub chunk: Option<Chunk>,
    #[serde(default)]
    pub size: Option<SizeField>,
    /// The KDF's salt is written anew with each save (when its recipe says so), so each has its own key.
    #[serde(default)]
    pub fresh_salt: bool,
    /// How many bytes of the IV or nonce the file keeps, when not the mode's own (CTR: the rest a counter from zero;
    /// GCM, EAX, CCM, OCB: the nonce's length; SIV: a nonce as its last additional data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce_len: Option<usize>,
    /// The whole file is text (base64, hex) holding the sealed bytes; the rest of the recipe is of those bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<super::text::TextForm>,
    /// An HMAC-SHA256 kept beside the data: checked when read, written anew when written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<super::mac::MacField>,
    /// The block cipher (AES unless said).
    #[serde(default = "aes", skip_serializing_if = "is_aes")]
    #[schemars(with = "mirror::BlockSpec")]
    pub cipher: BlockSpec,
    /// The stream cipher of mode `stream`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamSpec>,
    /// Whole-block modes' padding, when not `padded`'s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<mirror::Padding>")]
    pub padding: Option<Padding>,
    /// CFB's segment, 1 byte to a block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<usize>,
    /// CTR's counter field within the counter block (all of it, big-endian, unless said).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<mirror::Counter>")]
    pub counter: Option<Counter>,
    /// The tag's length, 4 to 16 bytes (16 unless said); exactly that many are read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_len: Option<usize>,
    /// Additional data from ranges of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aad: Option<Aad>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xts: Option<Xts>,
    /// ECB and CBC with no padding: how a last block shorter than a whole one is kept (none: refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<Tail>,
    /// CTR: the value the counter field starts from, written over what the IV holds there or added to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_start: Option<CounterStart>,
    /// XTS in a recipe for data.saf entries: the first data unit's number is the entry's offset in data.saf divided by
    /// this many bytes (512: sectors as they lie in the file), in place of `xts.first`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_from_offset: Option<u64>,
    /// An AES-family S-box read from a key role (a cipher layer's `sbox`), set when the layer is keyed; never saved.
    #[serde(skip)]
    #[schemars(skip)]
    pub sbox: Option<SboxBytes>,
    /// The additional data [`Aad::outer`] reads, set when the layer runs inside a partial layer; never saved.
    #[serde(skip)]
    #[schemars(skip)]
    pub outer_aad: Option<Vec<u8>>,
}

/// The value CTR's counter field starts from: `value` in place of what the IV holds there, or added to it when
/// `add` (carrying within the field only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CounterStart {
    pub value: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub add: bool,
}

impl CounterStart {
    /// `block`'s counter field (`c`) set to, or added to, the start value. `false` when it does not fit the field.
    pub(crate) fn apply(self, c: Counter, block: &mut [u8]) -> bool {
        let Some(field) = block.get_mut(c.offset..c.offset.saturating_add(c.width)) else {
            return false;
        };
        // Least significant byte first.
        let order: Vec<usize> = match c.big_endian {
            true => (0..field.len()).rev().collect(),
            false => (0..field.len()).collect(),
        };
        let mut n = self.value;
        let mut carry = 0u16;
        for i in order {
            let low = (n & 0xff) as u16;
            n >>= 8;
            field[i] = match self.add {
                false => low as u8,
                true => {
                    let v = u16::from(field[i]) + low + carry;
                    carry = v >> 8;
                    v as u8
                }
            };
        }
        // A value wider than the field does not fit (an addition's carry out of it wraps, as the counter does).
        n == 0
    }
}

/// How ECB or CBC with no padding keeps a last block shorter than a whole one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Tail {
    /// As it is, unencrypted.
    Plain,
    /// Xored with the encryption of the last whole ciphertext block (the IV when there is none; zeros for ECB):
    /// residual block termination.
    Xor,
}

/// A 256-byte S-box from a key file: kept from Debug output and wiped when dropped.
#[derive(Clone)]
pub struct SboxBytes(pub std::sync::Arc<Zeroizing<[u8; 256]>>);

impl std::fmt::Debug for SboxBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SboxBytes(..)")
    }
}

impl PartialEq for SboxBytes {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

impl Eq for SboxBytes {}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            mode: Mode::Ecb,
            kdf: Kdf::Raw,
            header: 0,
            trailer: 0,
            iv: Iv::Zero,
            tag: None,
            aad_header: false,
            aad_zero_size: false,
            padded: false,
            chunk: None,
            size: None,
            fresh_salt: false,
            nonce_len: None,
            text: None,
            mac: None,
            cipher: aes(),
            stream: None,
            padding: None,
            segment: None,
            counter: None,
            tag_len: None,
            aad: None,
            xts: None,
            tail: None,
            counter_start: None,
            unit_from_offset: None,
            sbox: None,
            outer_aad: None,
        }
    }
}

/// The longest header, trailer, salt or offset a stated recipe may name, and its most PBKDF2 rounds and largest chunk.
pub(crate) const MAX_OFFSET: usize = 1 << 16;
const MAX_ROUNDS: u32 = 5_000_000;
pub(crate) const MIN_CHUNK: usize = 16;
pub(crate) const MAX_CHUNK: usize = 64 << 20;
/// The most chunks a file may be read in.
pub(crate) const MAX_CHUNKS: usize = 1 << 20;
/// The longest key a recipe derives (XTS-AES-256's two halves).
const MAX_KEY: usize = 64;
/// The most additional-data ranges.
const MAX_RANGES: usize = 16;

/// A whole-block mode's padding, as it reads: a standard one, or the old zero fill that is kept as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pad {
    Std(Padding),
    ZeroFill,
}

impl Recipe {
    /// Whether it carries a tag (a tagged mode, or a stream cipher's AEAD).
    /// Whether a reader would see chunks cut from its end: it is one piece, or a size field or chunk table says how
    /// many there are, and a tag or the HMAC covers that field (else it could be changed with the chunks).
    /// `len`: the file's length when known (a place counted from its other end is then resolved; else such a place
    /// is not counted as covered).
    pub(crate) fn length_bound(&self, len: Option<usize>) -> bool {
        let Some(c) = self.chunk else {
            return true;
        };
        let fields = self
            .size
            .map(|f| (f.pos, f.width))
            .into_iter()
            .chain(c.table.map(|t| (t.pos, t.count.width)));
        fields
            .into_iter()
            .any(|(p, n)| self.authenticated(p, n, len))
    }

    /// Whether a tag (its header or additional data) or the HMAC covers `n` bytes at `p` as they lie: bytes zeroed in
    /// the additional data (the size field by `aad_zero_size`, a zero range) are not covered by the tag.
    fn authenticated(&self, p: Pos, n: usize, len: Option<usize>) -> bool {
        let in_header = !p.from_end && p.at.saturating_add(n) <= self.header;
        let size_zeroed = self.aad_zero_size
            && self
                .size
                .is_some_and(|s| overlaps(s.pos, s.pos.ahead(s.width), p, n, len));
        let zeroed = self
            .aad
            .iter()
            .flat_map(|a| &a.zero)
            .any(|z| overlaps(z.from, z.to, p, n, len));
        let tagged = self.aead()
            && !zeroed
            && ((self.aad_header && in_header && !size_zeroed)
                || self
                    .aad
                    .iter()
                    .flat_map(|a| &a.ranges)
                    .any(|r| covers(r.from, r.to, p, n, len)));
        tagged || self.mac.is_some_and(|m| covers(m.from, m.to, p, n, len))
    }

    /// How an open under it was known to be right by a tag or an HMAC over all its data, if one checked: chunk tags
    /// with nothing authenticated to count the chunks say less ([`Verification::VerifiedChunks`]). `len`: the file's
    /// length, when known ([`Self::length_bound`]).
    pub(crate) fn tag_label(&self, len: Option<usize>) -> Option<super::doc::Verification> {
        use super::doc::Verification;
        if self.mac_covers_all() || (self.aead() && self.length_bound(len)) {
            return Some(Verification::VerifiedTag);
        }
        self.aead().then_some(Verification::VerifiedChunks)
    }

    pub fn aead(&self) -> bool {
        self.mode.aead() || self.stream.as_ref().is_some_and(|s| s.aead().is_some())
    }

    /// The cipher's block size (a stream cipher's: 1).
    pub(crate) fn bs(&self) -> usize {
        match self.mode {
            Mode::Stream => 1,
            _ => block_size(&self.cipher).unwrap_or(BLOCK),
        }
    }

    /// The tag's length.
    pub(crate) fn tag_len(&self) -> usize {
        self.tag_len.unwrap_or(TAG)
    }

    /// A whole-block mode's padding.
    pub(crate) fn pad(&self) -> Option<Pad> {
        if !self.mode.whole_blocks() {
            return None;
        }
        if self.tail.is_some() {
            return Some(Pad::Std(Padding::None));
        }
        Some(match (self.padding, self.padded) {
            (Some(p), _) => Pad::Std(p),
            (None, true) => Pad::Std(Padding::Pkcs7),
            (None, false) => Pad::ZeroFill,
        })
    }

    /// Whether it writes the same nonce or IV with every save: a tagged or IV-taking mode whose nonce is fixed by its
    /// format or made from the key, not stored in the file. Kept so (the client reads only that one); the app says it
    /// weakens the encryption.
    pub fn reuses_nonce(&self) -> bool {
        let stored = self.chunk.is_some_and(|c| c.nonce == Step::Stored);
        // GCM-SIV and SIV are made for a repeated nonce: it shows only that two saves are equal.
        let resists = matches!(self.mode, Mode::GcmSiv | Mode::Siv);
        self.iv_len() > 0 && !stored && !resists && !matches!(self.iv, Iv::At { .. })
    }

    /// Where the tag lies: [`Recipe::tag`] as stated, else for SIV in one run (RFC 5297, V || C) just before the
    /// ciphertext, the header's last `tag_len` bytes.
    pub(crate) fn tag_at(&self) -> Option<Pos> {
        match (self.tag, self.mode, self.chunk) {
            (Some(at), ..) => Some(at),
            (None, Mode::Siv, None) => self.header.checked_sub(self.tag_len()).map(Pos::start),
            _ => None,
        }
    }

    /// This recipe with what it reads from the file's header filled in (its chunk size, its HKDF info); why not, in
    /// words that quote nothing of the file. Borrowed when it reads nothing.
    pub(crate) fn for_file(
        &self,
        file: &[u8],
    ) -> std::result::Result<std::borrow::Cow<'_, Self>, String> {
        let size_at = self.chunk.and_then(|c| c.size_at);
        let info_by = match &self.kdf {
            Kdf::Hkdf { info_by, .. } => info_by.as_ref(),
            _ => None,
        };
        if size_at.is_none() && info_by.is_none() {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let mut r = self.clone();
        if let (Some(c), Some(at)) = (r.chunk.as_mut(), size_at) {
            let field = at
                .pos
                .bytes(file, at.width)
                .ok_or("its chunk size field lies outside the file")?;
            let size = Int::le(at.width)
                .read(field)
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (at.min..=at.max).contains(n))
                .ok_or_else(|| {
                    format!(
                        "its chunk size field reads outside {} to {} bytes",
                        at.min, at.max
                    )
                })?;
            chunk_size_ok(size, self.mode, self.bs())?;
            c.size = size;
            c.size_at = None;
        }
        if let Kdf::Hkdf { info, info_by, .. } = &mut r.kdf
            && let Some(by) = info_by.take()
        {
            let byte = *file
                .get(by.at)
                .ok_or("its HKDF info byte lies outside the file")?;
            *info = by
                .values
                .iter()
                .find(|(k, _)| k.as_bytes() == [byte])
                .map(|(_, v)| v.clone())
                .ok_or("its HKDF info byte is none of those the recipe names")?;
        }
        Ok(std::borrow::Cow::Owned(r))
    }

    /// The header and trailer of `file` (of the bytes its text holds, [`Self::text`]), to write it back alike.
    pub(crate) fn ends(&self, file: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let file = super::text::inner(self.text, file)?;
        let tail = file.len().checked_sub(self.trailer)?;
        Some((
            file.get(..self.header)?.to_vec(),
            file.get(tail..)?.to_vec(),
        ))
    }

    /// The IV's or nonce's length: none for ECB and XTS; GCM's 12, OCB's and CCM's 12, EAX's 16, IGE's two blocks, a
    /// stream cipher's own; else a block (or [`Self::nonce_len`]).
    /// The bytes a key-derived IV is made of: the IV's own, at least a block (a KDF's tail is derived that long, as
    /// it always was, so a shorter nonce is its first bytes).
    pub(crate) fn key_iv_len(&self) -> usize {
        self.iv_len().max(BLOCK)
    }

    pub(crate) fn iv_len(&self) -> usize {
        if let Some(s) = &self.stream {
            return s.nonce_len();
        }
        let bs = self.bs();
        match (self.mode, self.nonce_len) {
            (Mode::Ecb | Mode::Xts, _) | (Mode::Siv, None) => 0,
            (Mode::GcmSiv, _) => NONCE,
            (Mode::Ige, _) => 2 * bs,
            (_, Some(n)) => n,
            (Mode::Gcm | Mode::Ccm | Mode::Ocb, None) => NONCE,
            (Mode::Eax, None) => BLOCK,
            _ => bs,
        }
    }

    /// The sealed bytes `inner` as the file keeps them (its text form).
    pub(crate) fn outer(&self, inner: Vec<u8>) -> Vec<u8> {
        match self.text {
            Some(t) => t.encode(&inner),
            None => inner,
        }
    }
}

/// Whether the bytes from `from` to `to` hold `n` bytes at `p` (positions from either end; one counted from the end
/// lies before it). With no `len`, places counted from different ends are never said to hold one another.
fn covers(from: Pos, to: Pos, p: Pos, n: usize, len: Option<usize>) -> bool {
    if let Some(len) = len {
        let (Some(a), Some(b), Some(s)) = (from.offset(len), to.offset(len), p.offset(len)) else {
            return false;
        };
        return a <= s && s.saturating_add(n) <= b;
    }
    if from.from_end != p.from_end || to.from_end != p.from_end {
        return false;
    }
    // As distances: from the start for a start-anchored place, from the end for an end-anchored one.
    if p.from_end {
        p.at <= from.at && p.at.saturating_sub(n) >= to.at && p.at >= n
    } else {
        from.at <= p.at && p.at.saturating_add(n) <= to.at
    }
}

/// Whether the bytes from `from` to `to` share any byte with the `n` bytes at `p`. With no `len`, places counted from
/// different ends are said to (it cannot be told they do not).
fn overlaps(from: Pos, to: Pos, p: Pos, n: usize, len: Option<usize>) -> bool {
    if let Some(len) = len {
        let (Some(a), Some(b), Some(s)) = (from.offset(len), to.offset(len), p.offset(len)) else {
            return true;
        };
        return a < s.saturating_add(n) && s < b;
    }
    if from.from_end != p.from_end || to.from_end != p.from_end {
        return true;
    }
    if p.from_end {
        // The field lies at `len - p.at`, the range from `len - from.at` to `len - to.at`.
        p.at < from.at.saturating_add(n) && to.at < p.at
    } else {
        from.at < p.at.saturating_add(n) && p.at < to.at
    }
}
