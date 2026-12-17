//! JSON Schema stand-ins for the `studio_crypt` types a recipe holds (they derive no `JsonSchema`): each mirrors its
//! type's serde shape exactly and is named by `#[schemars(with = ...)]` where the type is used. The test
//! `the_schema_file_is_current` keeps `docs/sah-recipe.schema.json` in step.

#![allow(dead_code)]

use schemars::JsonSchema;

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum CipherId {
    Aes,
    Rijndael,
    Camellia,
    Aria,
    Twofish,
    Serpent,
    Sm4,
    Seed,
    Blowfish,
    Des,
    TripleDes,
    Rc5,
    Rc6,
    Tea,
    Xtea,
    Cast5,
    Idea,
    Rc2,
}

#[derive(JsonSchema, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Variant {
    pub swap_key_words: bool,
    pub swap_block_words: bool,
    /// 512 hex digits.
    pub sbox: Option<String>,
    pub rcon: Option<String>,
    /// TEA and XTEA: the round constant in place of 0x9e3779b9.
    pub delta: Option<u32>,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BlockSpec {
    pub cipher: CipherId,
    #[serde(default)]
    pub block_bits: Option<u16>,
    #[serde(default)]
    pub rounds: Option<u8>,
    #[serde(default)]
    pub effective_bits: Option<u16>,
    #[serde(default)]
    pub variant: Variant,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Padding {
    Pkcs7,
    Zero,
    AnsiX923,
    Iso10126,
    Iso7816,
    None,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Counter {
    pub offset: usize,
    pub width: usize,
    pub big_endian: bool,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Rounds {
    R8,
    R12,
    R20,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum HashId {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
    Sha512_224,
    Sha512_256,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Keccak256,
    Blake2b512,
    Blake2s256,
    Crc32,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    /// A WHATWG Encoding Standard label.
    CodePage(String),
}

/// How a key file holds its key. The old strings (`"text"`, `"bytes"`/`"raw"`, `"hex"`, `"base64"`, `"pem"`, `"0x"`)
/// still read.
#[derive(JsonSchema)]
#[serde(untagged)]
pub enum KeyFormIn {
    Old(OldForm),
    Form(KeyForm),
}

#[derive(JsonSchema)]
pub enum OldForm {
    #[serde(rename = "text")]
    Text,
    #[serde(rename = "bytes")]
    Bytes,
    #[serde(rename = "raw")]
    Raw,
    #[serde(rename = "hex")]
    Hex,
    #[serde(rename = "base64")]
    Base64,
    #[serde(rename = "pem")]
    Pem,
    #[serde(rename = "0x")]
    ZeroX,
    /// A UTF-8 password file, its bytes as typed.
    #[serde(rename = "password")]
    Password,
}

#[derive(JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum KeyForm {
    /// The file's bytes as they are.
    Raw,
    /// The file's text, its line breaks and surrounding spaces trimmed.
    Text,
    /// Hex digits (spaces and line breaks ignored).
    Hex,
    /// Base64 (standard or URL-safe, padded or not).
    Base64,
    /// A list of `0x`-prefixed byte values, as C source writes an array.
    ZeroXList,
    /// The DER bytes of a PEM block.
    Pem,
    /// A password, re-encoded from UTF-8 to `encoding`.
    Password { encoding: TextEncoding },
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RsaPadding {
    OaepSha1,
    OaepSha256,
    OaepSha256Mgf1Sha1,
    OaepSha512,
    Pkcs1v15,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SizePrefix {
    None,
    U32le,
    U32be,
    U64le,
}

#[derive(JsonSchema)]
#[serde(
    tag = "codec",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Codec {
    Zlib { level: Option<u32> },
    Deflate { level: Option<u32> },
    Gzip { level: Option<u32> },
    Lz4Frame,
    Lz4Block { size_prefix: SizePrefix },
    Zstd { level: Option<u32> },
    Lzma,
    Lzma2Raw,
    Xz,
    Lzo1x { size_prefix: SizePrefix },
    Snappy,
    SnappyFramed,
    Brotli { quality: Option<u32> },
    Bzip2 { level: Option<u32> },
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Argon2Type {
    Argon2d,
    Argon2i,
    Argon2id,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Argon2Version {
    V0x10,
    V0x13,
}

#[derive(JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Argon2Params {
    pub variant: Argon2Type,
    pub version: Argon2Version,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}
