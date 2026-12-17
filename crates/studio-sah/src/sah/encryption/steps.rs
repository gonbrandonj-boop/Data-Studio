//! A recipe file's key steps: how the bytes of the key files bound to its roles become a layer's key, IV or S-box.
//! The first step gives bytes, each after works on them: digests, MACs and every KDF `studio_crypt` has (bounded by
//! its [`Limits`] and refused before running when a step would take more), byte work, fields of a JSON or INI key
//! file, roles joined, a key unwrapped (AES-KW/KWP, RSA) or decrypted under another key. Key bytes never appear in an
//! error, a log or `Debug`.

use std::cell::{Cell, RefCell};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use studio_crypt::block::BlockSpec;
use studio_crypt::hash::HashId;
use studio_crypt::kdf::Argon2Params;
use studio_crypt::keytext::{KeyForm, TextEncoding};
use studio_crypt::pad::Padding;
use studio_crypt::wrap::RsaPadding;
use zeroize::Zeroizing;

use super::defaults::{aes, is_default, is_false};
use super::doc::{Context, MAX_KEY_BYTES, Param, cut, text_ok};
use super::kdf::LIMITS;
use super::recipe::{Iv, MAX_OFFSET, Mode, Pos, Recipe};
use super::schema as mirror;

/// The most steps a list may hold, and how deep a decrypt step's own steps may nest.
pub(crate) const MAX_STEPS: usize = 32;
const MAX_DEPTH: usize = 3;
/// The most PBKDF2 rounds a recipe's steps take in all (besides the weighted bound of [`LIMITS`]).
pub(crate) const MAX_ROUNDS: u32 = 5_000_000;

/// A step making key, IV or S-box bytes: the first gives the bytes, each after works on them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "step", rename_all = "camelCase", deny_unknown_fields)]
pub enum KeyStep {
    /// These bytes in place of what there was.
    Bytes {
        bytes: Bytes,
    },
    Append {
        bytes: Bytes,
    },
    Prepend {
        bytes: Bytes,
    },
    /// A digest of `before`, the bytes, `after`.
    Hash {
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        #[serde(default)]
        before: Option<Bytes>,
        #[serde(default)]
        after: Option<Bytes>,
    },
    /// An HMAC: keyed by `key` over the bytes, or keyed by the bytes over `message` (exactly one is given).
    Hmac {
        #[serde(default = "sha256")]
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        #[serde(default)]
        key: Option<Bytes>,
        #[serde(default)]
        message: Option<Bytes>,
    },
    Hkdf {
        #[serde(default = "sha256")]
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        #[serde(default)]
        salt: Option<Bytes>,
        #[serde(default)]
        info: Option<Bytes>,
        len: usize,
    },
    /// PBKDF1 (MD5 or SHA-1).
    Pbkdf1 {
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        salt: Bytes,
        rounds: u32,
        len: usize,
    },
    /// PBKDF2 with HMAC of `prf` (`sha256`, `sha1`, any hash).
    Pbkdf2 {
        #[schemars(with = "mirror::HashId")]
        prf: HashId,
        salt: Bytes,
        rounds: u32,
        len: usize,
    },
    Scrypt {
        salt: Bytes,
        n: u64,
        r: u32,
        p: u32,
        len: usize,
    },
    /// bcrypt's 24-byte hash (its salt 16 bytes, its cost 4 to 31).
    Bcrypt {
        salt: Bytes,
        cost: u32,
    },
    /// OpenSSH's bcrypt_pbkdf.
    BcryptPbkdf {
        salt: Bytes,
        rounds: u32,
        len: usize,
    },
    Argon2 {
        #[schemars(with = "mirror::Argon2Params")]
        params: Argon2Params,
        salt: Bytes,
        #[serde(default)]
        secret: Option<Bytes>,
        #[serde(default)]
        ad: Option<Bytes>,
        len: usize,
    },
    /// OpenSSL's `EVP_BytesToKey`: its first `len` bytes (key then IV as OpenSSL splits them).
    Evp {
        #[schemars(with = "mirror::HashId")]
        hash: HashId,
        #[serde(default)]
        salt: Option<Bytes>,
        #[serde(default = "one")]
        count: u32,
        len: usize,
    },
    /// The bytes xor `with`, repeated.
    Xor {
        with: Bytes,
    },
    /// The bytes plus `with`, repeated, byte by byte (mod 256).
    Add {
        with: Bytes,
    },
    /// Each byte rotated left by `bits` (0 to 7).
    Rotate {
        bits: u8,
    },
    /// The bytes in reverse order.
    Reverse,
    /// Each `width`-byte word's bytes reversed (2, 4 or 8; the bytes a whole number of words).
    ByteSwap {
        width: usize,
    },
    /// Bytes `from` to `to` (not included).
    Take {
        from: usize,
        to: usize,
    },
    /// `len` bytes at `at`.
    Slice {
        at: usize,
        len: usize,
    },
    /// A field of a JSON (`pointer`, RFC 6901) or INI (`ini`: `section.key`) key file; exactly one is given.
    Field {
        #[serde(default)]
        pointer: Option<String>,
        #[serde(default)]
        ini: Option<String>,
    },
    /// The roles' bytes one after another.
    Concat {
        roles: Vec<String>,
    },
    /// The roles' bytes interleaved `unit` bytes at a time (1 unless said; all of one length, a whole number of
    /// units).
    Interleave {
        roles: Vec<String>,
        #[serde(default = "one_byte", skip_serializing_if = "is_one_byte")]
        unit: usize,
    },
    /// The bytes read as `form` says (hex, base64, PEM's DER, a password re-encoded).
    Read {
        #[schemars(with = "mirror::KeyForm")]
        form: KeyForm,
    },
    /// The bytes (a wrapped key) unwrapped with the key of the role `with`: an AES key-encryption key, or an RSA
    /// private key (PEM or DER; PKCS#8 encrypted with the password of the role `password`). PKCS#1 v1.5 says `len`: a
    /// wrong private key gives other bytes, not an error, and only their length can tell.
    /// The key-encryption key is the role `with`'s bytes, or made by `key` (exactly one is given).
    Unwrap {
        algo: UnwrapAlgo,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        with: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        key: Vec<KeyStep>,
        #[serde(default)]
        password: Option<String>,
        #[serde(default)]
        label: Option<Bytes>,
        #[serde(default)]
        len: Option<usize>,
    },
    /// The bytes decrypted with another key: `cipher` in `mode`, its key made by `key`, its IV by `iv` (zero when
    /// none), whole-block modes padded by `padding` (PKCS#7 unless said), a tagged mode's tag after the bytes.
    Decrypt {
        #[serde(default = "aes")]
        #[schemars(with = "mirror::BlockSpec")]
        cipher: BlockSpec,
        mode: Mode,
        key: Vec<KeyStep>,
        #[serde(default)]
        iv: Vec<KeyStep>,
        #[serde(default)]
        #[schemars(with = "Option<mirror::Padding>")]
        padding: Option<Padding>,
        #[serde(default, rename = "tagLen", alias = "tag_len")]
        tag_len: Option<usize>,
    },
    /// The bytes (whole blocks) encrypted with another key: `cipher` in ECB, its key made by `key` (a key made by
    /// encrypting a template).
    Encrypt {
        #[serde(default = "aes")]
        #[schemars(with = "mirror::BlockSpec")]
        cipher: BlockSpec,
        key: Vec<KeyStep>,
    },
    /// The FNV-1a hash of the bytes, of `bits` 32 or 64, as `form` says (4 or 8 bytes little-endian unless said).
    Fnv1a {
        bits: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        form: Option<IntForm>,
    },
    /// `steps` run over the bytes `times` times over (a hash iterated).
    Repeat {
        times: u32,
        steps: Vec<KeyStep>,
    },
}

const fn one_byte() -> usize {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_one_byte(n: &usize) -> bool {
    *n == 1
}

const fn one() -> u32 {
    1
}

fn sha256() -> HashId {
    HashId::Sha256
}

/// How a key is unwrapped with another role's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum UnwrapAlgo {
    AesKw,
    AesKwp,
    RsaOaepSha1,
    RsaOaepSha256,
    /// OAEP with SHA-256, its MGF1 SHA-1 (Java's and .NET's usual).
    RsaOaepSha256Mgf1Sha1,
    /// OAEP with SHA-512, its MGF1 SHA-512 too.
    RsaOaepSha512,
    RsaPkcs1,
}

impl UnwrapAlgo {
    fn rsa(self) -> Option<RsaPadding> {
        Some(match self {
            Self::AesKw | Self::AesKwp => return None,
            Self::RsaOaepSha1 => RsaPadding::OaepSha1,
            Self::RsaOaepSha256 => RsaPadding::OaepSha256,
            Self::RsaOaepSha256Mgf1Sha1 => RsaPadding::OaepSha256Mgf1Sha1,
            Self::RsaOaepSha512 => RsaPadding::OaepSha512,
            Self::RsaPkcs1 => RsaPadding::Pkcs1v15,
        })
    }
}

/// Bytes a step takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "from", rename_all = "camelCase", deny_unknown_fields)]
pub enum Bytes {
    Text {
        text: String,
    },
    Hex {
        hex: String,
    },
    /// The bytes of the key file bound to the role.
    Role {
        role: String,
    },
    /// `len` bytes at `at` of the key file bound to the role (a key inside a larger file: `at` within its first
    /// MiB).
    RolePart {
        role: String,
        at: usize,
        len: usize,
    },
    /// The entry's row of a key table: `len` bytes at `at + len × entryIndex` of the key file bound to the role
    /// (the index taken modulo `rows` when given; within the file's first MiB).
    RoleRow {
        role: String,
        len: usize,
        #[serde(default, skip_serializing_if = "is_default")]
        at: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rows: Option<u64>,
    },
    /// `len` bytes of the file this layer opens. Read from the layer's header or trailer (a salt), they are made anew
    /// when the file is written, unless `pin`.
    File {
        pos: Pos,
        len: usize,
        #[serde(default, skip_serializing_if = "is_false")]
        pin: bool,
    },
    /// The opened file's name (`data.sah`) or its path within the client (`of: "path"`), after `prefix`, its case as
    /// `case` says, in `encoding` (UTF-8 unless said).
    Name {
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        case: NameCase,
        #[serde(default, skip_serializing_if = "is_default")]
        of: NameOf,
        #[serde(default = "utf8", skip_serializing_if = "is_utf8")]
        #[schemars(with = "mirror::TextEncoding")]
        encoding: TextEncoding,
    },
    /// The text of one of the recipe's `params`.
    Param {
        name: String,
    },
    /// Of the data.saf entry a per-entry recipe opens (target `entry`): its name. As stored (bytes in
    /// the client's code page, `stored`: CP949 unless said) unless `case` or `encoding` says otherwise: then decoded
    /// from `stored`, its case mapped (`asIs`, `upper`, `lower`), and written in `encoding` (`stored`'s unless said).
    EntryName {
        #[serde(default, skip_serializing_if = "is_default")]
        case: NameCase,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<mirror::TextEncoding>")]
        encoding: Option<TextEncoding>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<mirror::TextEncoding>")]
        stored: Option<TextEncoding>,
    },
    /// Its full path: folders split by `sep` (`\` unless said), the root folder's name first when the index has one
    /// (`root: "drop"` leaves it out), a separator first when `lead`; its case and encoding as for `entryName`.
    EntryPath {
        #[serde(default, skip_serializing_if = "is_default")]
        case: NameCase,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<mirror::TextEncoding>")]
        encoding: Option<TextEncoding>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(with = "Option<mirror::TextEncoding>")]
        stored: Option<TextEncoding>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sep: Option<String>,
        #[serde(default, skip_serializing_if = "is_false")]
        lead: bool,
        #[serde(default, skip_serializing_if = "is_default")]
        root: Root,
    },
    /// Its offset in data.saf, written as `form` says (8 bytes, little-endian, unless said), after `div` (divided by
    /// it, rounding down) and `add` (added to it).
    EntryOffset {
        #[serde(default, skip_serializing_if = "is_default")]
        form: IntForm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        div: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        add: Option<i64>,
    },
    /// Its size as the index gives it (the bytes data.saf stores), as `entryOffset` writes a number.
    EntrySize {
        #[serde(default, skip_serializing_if = "is_default")]
        form: IntForm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        div: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        add: Option<i64>,
    },
    /// Its number in the index (files in the order the index lists them, from 0), as `entryOffset` writes a number.
    EntryIndex {
        #[serde(default, skip_serializing_if = "is_default")]
        form: IntForm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        div: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        add: Option<i64>,
    },
    /// The 32-bit field the index keeps after its size (its time), as `entryOffset` writes a number.
    EntryTime {
        #[serde(default, skip_serializing_if = "is_default")]
        form: IntForm,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        div: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        add: Option<i64>,
    },
    /// These byte sources one after another (2 to 16 of them).
    Concat {
        parts: Vec<Bytes>,
    },
    /// The bytes these key steps make (a part of a key file: a field, a slice, a key read as hex).
    Steps {
        steps: Vec<KeyStep>,
    },
    /// `len` bytes of the client's data.sah as stored (a salt at its end), for a recipe that opens its data.saf or its
    /// entries. Never made anew.
    Index {
        pos: Pos,
        len: usize,
    },
}

/// Whether an entry's path keeps the root folder's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Root {
    #[default]
    Keep,
    Drop,
}

/// How a number is written as bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum IntForm {
    U32le,
    U32be,
    #[default]
    U64le,
    U64be,
    /// In decimal digits, as text.
    Text,
    /// 8 hex digits, lower case (`%08x`); refused past 32 bits.
    Hex8,
    /// 8 hex digits, upper case (`%08X`).
    Hex8Upper,
    /// 16 hex digits, lower case.
    Hex16,
    /// 16 hex digits, upper case.
    Hex16Upper,
}

impl IntForm {
    /// `v` in this form; refused when it does not fit 32 bits for a 32-bit form.
    pub(crate) fn bytes(self, v: u64) -> Result<Vec<u8>, String> {
        let small = || u32::try_from(v).map_err(|_| format!("{v} does not fit 32 bits"));
        Ok(match self {
            Self::U32le => small()?.to_le_bytes().to_vec(),
            Self::U32be => small()?.to_be_bytes().to_vec(),
            Self::U64le => v.to_le_bytes().to_vec(),
            Self::U64be => v.to_be_bytes().to_vec(),
            Self::Text => v.to_string().into_bytes(),
            Self::Hex8 => format!("{:08x}", small()?).into_bytes(),
            Self::Hex8Upper => format!("{:08X}", small()?).into_bytes(),
            Self::Hex16 => format!("{v:016x}").into_bytes(),
            Self::Hex16Upper => format!("{v:016X}").into_bytes(),
        })
    }

    /// `v` divided by `div` (rounding down), plus `add`, in this form; refused when `div` is 0 or the sum leaves 64
    /// bits.
    pub(crate) fn number(
        self,
        v: u64,
        div: Option<u64>,
        add: Option<i64>,
    ) -> Result<Vec<u8>, String> {
        let v = match div {
            Some(0) => return Err("a number is divided by 1 or more".into()),
            Some(d) => v / d,
            None => v,
        };
        let v = v
            .checked_add_signed(add.unwrap_or(0))
            .ok_or("a number with its `add` leaves 0 to 2^64")?;
        self.bytes(v)
    }
}

fn utf8() -> TextEncoding {
    TextEncoding::Utf8
}

fn is_utf8(e: &TextEncoding) -> bool {
    *e == TextEncoding::Utf8
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum NameCase {
    #[default]
    AsIs,
    Upper,
    Lower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum NameOf {
    #[default]
    Name,
    Path,
}

/// An unwrapped key, by the digest of what unwrapped it.
type Unwrapped = (Zeroizing<[u8; 32]>, Zeroizing<Vec<u8>>);

/// The most unwrapped keys, key-step results and derived keys one run keeps (past them, made again).
pub(crate) const MAX_KEPT: usize = 64;

/// A key-step list's bytes, by the list (its address and its number of steps) and whether it began from the default
/// key.
type Memo = ((usize, usize, bool), Zeroizing<Vec<u8>>);

/// A partial layer's input and the ranges it changes.
pub(crate) type Outer = (Zeroizing<Vec<u8>>, Vec<std::ops::Range<usize>>);

/// One open or save: the context, the recipe's params, and what is kept for its length (an RSA unwrap's key).
pub(crate) struct Run<'a> {
    pub ctx: &'a Context<'a>,
    pub params: &'a [Param],
    /// Whether a layer's tag or HMAC checked.
    pub tagged: Cell<bool>,
    /// Whether that tag was a chunk's own, with nothing to tell chunks cut from the end.
    pub(crate) unbound: Cell<bool>,
    /// Unwrapped keys by a digest of what made them: an RSA private-key operation is run once an open.
    cache: RefCell<Vec<Unwrapped>>,
    /// How many partial layers the current one lies in: a tag there checks one part, not the file.
    pub partial: Cell<usize>,
    /// Key bytes of step lists that read nothing of the bytes they run over, by the list: made once an open, however
    /// many ranges of a partial layer use them.
    memo: RefCell<Vec<Memo>>,
    /// A cipher layer's key and IV, by its recipe, when they read nothing of its bytes: derived once an open.
    pub(crate) keys: RefCell<Vec<(usize, Derived)>>,
    /// The bytes each partial layer the current one lies in opens or writes, and the ranges it runs over: a xor or
    /// bytewise key read from the file is read from these (a key in a header, the rest transformed).
    pub(crate) outer: RefCell<Vec<Outer>>,
    /// Whether every layer opened so far keeps the bytes' length and order: only then does a tag say all is right.
    pub(crate) clean: Cell<bool>,
    /// The runs of partial layers made so far, all of them however nested.
    pub(crate) runs: Cell<usize>,
    /// The roles the recipe names (a step may name one with no key file bound: then it says so when it runs).
    pub(crate) names: Vec<String>,
    /// A save's key values, as hashed windows ([`super::leak`]): a save checks none is written out. An open's keeps
    /// nothing.
    pub(crate) taint: super::leak::Taint,
    /// The first keys the run made (ciphers', one-way steps'), for an open to tell whether its key check shows one.
    seen_keys: RefCell<Vec<Zeroizing<Vec<u8>>>>,
}

/// A cipher layer's key and the IV made from it.
#[derive(Clone)]
pub(crate) struct Derived {
    pub key: Zeroizing<Vec<u8>>,
    pub iv: Option<super::recipe::KeyIv>,
}

impl<'a> Run<'a> {
    pub(crate) fn new(ctx: &'a Context<'a>, params: &'a [Param]) -> Self {
        super::budget::enter();
        Self {
            ctx,
            params,
            tagged: Cell::new(false),
            unbound: Cell::new(false),
            cache: RefCell::new(Vec::new()),
            partial: Cell::new(0),
            memo: RefCell::new(Vec::new()),
            keys: RefCell::new(Vec::new()),
            outer: RefCell::new(Vec::new()),
            clean: Cell::new(true),
            runs: Cell::new(0),
            names: Vec::new(),
            taint: super::leak::Taint::off(),
            seen_keys: RefCell::new(Vec::new()),
        }
    }

    /// This run, a save's: it keeps the key values it makes, to check none is written out in clear.
    pub(crate) fn sealing(mut self) -> Self {
        self.taint = super::leak::Taint::on();
        self
    }

    /// This run, its recipe naming `roles`.
    pub(crate) fn naming(mut self, roles: Vec<String>) -> Self {
        self.names = roles;
        self
    }

    /// A key the run made (a cipher's, a one-way step's), kept to compare a key check with: the first [`MAX_KEPT`].
    /// shortcut: later ones (a partial layer's many ranges) go uncompared at open; a save's own check sees them all.
    pub(crate) fn saw_key(&self, key: &[u8]) {
        let mut seen = self.seen_keys.borrow_mut();
        if seen.len() < MAX_KEPT {
            seen.push(Zeroizing::new(key.to_vec()));
        }
    }

    /// Whether 8 bytes of `whole` (a key check as computed) are 8 bytes of a key the run made.
    pub(crate) fn shows_key(&self, whole: &[u8]) -> bool {
        const W: usize = 8;
        self.seen_keys
            .borrow()
            .iter()
            .any(|k| whole.windows(W).any(|w| k.windows(W).any(|kw| kw == w)))
    }

    /// A role's bytes: from here on, made from a key, so tainted ([`Self::taint`]).
    pub(crate) fn role(&self, role: &str) -> Result<Zeroizing<Vec<u8>>, String> {
        Ok(Zeroizing::new(self.whole_role(role)?.to_vec()))
    }

    /// [`Self::role`]'s bytes where the context holds them.
    pub(crate) fn whole_role(&self, role: &str) -> Result<&[u8], String> {
        let bytes = self.role_file(role)?;
        if bytes.len() > MAX_KEY_BYTES {
            return Err(format!(
                "a key file of more than {MAX_KEY_BYTES} bytes is no key by itself: state the part of it that is \
                 (rolePart, or roleRow for a key table)"
            ));
        }
        self.taint.add_role(bytes);
        Ok(bytes)
    }

    /// `len` bytes at `at` of a role's file, when it holds them. Tainted as [`Self::role`]'s are: of a file larger
    /// than a key, only those bytes.
    pub(crate) fn role_part(
        &self,
        role: &str,
        at: usize,
        len: usize,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        let bytes = self.role_file(role)?;
        let Some(part) = bytes.get(at..at.saturating_add(len)) else {
            return Ok(None);
        };
        if bytes.len() > MAX_KEY_BYTES {
            self.taint.add(part, super::leak::Kind::Direct);
        } else {
            self.taint.add_role(bytes);
        }
        Ok(Some(Zeroizing::new(part.to_vec())))
    }

    fn role_file(&self, role: &str) -> Result<&[u8], String> {
        let found = self.ctx.roles.iter().find(|(name, _)| name == role);
        found.map(|(_, bytes)| &bytes[..]).ok_or_else(|| {
            let shown: String = role.chars().take(64).collect();
            format!("no key file is bound to its role {shown:?}")
        })
    }
}

impl Drop for Run<'_> {
    fn drop(&mut self) {
        super::budget::leave();
    }
}

#[path = "steps_check.rs"]
mod check;
#[path = "steps_json.rs"]
mod json;
#[path = "steps_run.rs"]
mod run;

pub(crate) use check::*;
pub(crate) use run::*;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[path = "steps_tests.rs"]
mod tests;
