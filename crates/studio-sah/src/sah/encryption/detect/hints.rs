//! What evidence says about an encrypted file before it is searched: [`Hints`], from any [`EvidenceSource`].
//!
//! The search ([`super::search`]) reads hints only to reorder its candidates (a hinted value is tried first) and, where a
//! hint is marked [`Weighted::only`], to narrow them. A hint never stands in for a key: a recipe is found only when it
//! opens the file with the key files given.
//!
//! This file is the interface between the detector and the evidence sources (reference archives, a client scan,
//! sibling files). It is kept stable: fields are added, never renamed or removed.
//!
//! Names used in hints are those of `space.json`: a cipher's `id` (`aes`, `camellia`, `aria`, `twofish`, `serpent`,
//! `sm4`, `seed`, `blowfish`, `tripleDes`, `chacha20`, `xchacha20`, `salsa20`, `rc4`), a mode's `id` (`ecb`, `cbc`,
//! `cbcCts`, `pcbc`, `cfb8`, `cfb128`, `ofb`, `ctr`, `ige`, `gcm`, `ccm`, `eax`, `ocb`, `siv`, `gcmSiv`, `stream`,
//! `poly1305`), a codec's (`zlib`, `deflate`, `gzip`, `zstd`, `lz4Frame`).

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::super::recipe::{Pos, SizeField};
use super::space::Op;

/// One hinted value, how strongly it is believed (0 to 1), and which evidence source said it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weighted<T> {
    pub value: T,
    pub weight: f32,
    /// The evidence source's name (`reference`, `client`, `siblings`, ...): solve rates are counted per source.
    pub source: String,
    /// Only the values hinted so are searched for this field (else hinted values are only tried first).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
}

impl<T> Weighted<T> {
    pub fn new(value: T, weight: f32, source: &str) -> Self {
        Self {
            value,
            weight,
            source: source.to_owned(),
            only: false,
        }
    }
}

/// Keystream bytes known at a place in the file (its plain bytes known there: a reference archive's). Never shown:
/// `Debug` gives the length only, the bytes are wiped when dropped, and they are written as hex only to a checkpoint
/// or hint file the caller asked for.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keystream {
    pub offset: usize,
    #[serde(with = "hex_secret")]
    pub bytes: Zeroizing<Vec<u8>>,
    pub source: String,
}

impl std::fmt::Debug for Keystream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Keystream(at {}, {} bytes, from {})",
            self.offset,
            self.bytes.len(),
            self.source
        )
    }
}

/// A field of the header that is the same in every file of its format (a magic, a version): not a salt or a nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub offset: usize,
    pub len: usize,
}

/// What evidence says of a file's encryption. Every list is ranked, the likeliest first; empty means no opinion.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hints {
    /// Cipher ids (`space.json`).
    pub cipher_ids: Vec<Weighted<String>>,
    /// Mode ids (`space.json`).
    pub modes: Vec<Weighted<String>>,
    /// Where the IV or nonce lies.
    pub nonce_offsets: Vec<Weighted<Pos>>,
    /// Where a KDF's salt starts.
    pub salt_offsets: Vec<Weighted<usize>>,
    /// The header's length: where the encrypted data starts.
    pub header_len: Vec<Weighted<usize>>,
    /// The chunk size, in plain bytes.
    pub chunk_size: Vec<Weighted<usize>>,
    /// Codec ids (`space.json`) of the plain bytes before they were encrypted; `none` for none.
    pub compression: Vec<Weighted<String>>,
    pub known_keystream: Option<Keystream>,
    pub fixed_fields: Vec<Weighted<Field>>,
    /// Said to the owner with the result, as they are.
    pub notes: Vec<String>,
    /// Size fields in the header, as a recipe states them (`counts` plain unless the source could tell).
    pub size_fields: Vec<Weighted<SizeField>>,
    /// How many bytes after the encrypted data are kept as they are.
    pub trailer_len: Vec<Weighted<usize>>,
    /// A repeating bytewise layer outside the cipher. Its key is secret: `Debug` shows only its scheme and period.
    pub bytewise: Vec<Weighted<BytewiseLayer>>,
    /// Plain bytes the index is known to hold (a known entry's path names, a magic); not secret.
    pub known_plain: Vec<Weighted<KnownPlain>>,
    /// Strings a client carries that may be a KDF's label: each is tried as HKDF info and as a salt kept outside the
    /// file (by HKDF, PBKDF2, `EVP_BytesToKey`, scrypt and Argon2). A found recipe states the one it used.
    pub labels: Vec<Weighted<ClientLabel>>,
    /// Iteration counts a client carries: tried as PBKDF2 rounds besides the space's own.
    pub rounds: Vec<Weighted<u32>>,
}

/// A client string ([`Hints::labels`]). `Debug` gives its length only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientLabel {
    #[serde(with = "hex_secret")]
    pub bytes: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for ClientLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientLabel")
            .field("len", &self.bytes.len())
            .finish()
    }
}

/// What a bytewise layer undoes before its key: each byte xor its place, or xor the byte before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BytePre {
    PositionXor,
    Chain,
}

/// A repeating bytewise layer: `op` with `key` (phased from `start`), `pre` undone after it, over the cipher text
/// (`after_cipher`) or the plain bytes.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BytewiseLayer {
    pub op: Op,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre: Option<BytePre>,
    #[serde(with = "hex_secret")]
    pub key: Zeroizing<Vec<u8>>,
    pub start: Pos,
    #[serde(default)]
    pub after_cipher: bool,
}

impl std::fmt::Debug for BytewiseLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BytewiseLayer")
            .field("op", &self.op)
            .field("pre", &self.pre)
            .field("period", &self.key.len())
            .field("start", &self.start)
            .field("after_cipher", &self.after_cipher)
            .finish()
    }
}

/// Plain bytes the index holds, at `at` when known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPlain {
    pub bytes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

impl Hints {
    /// These hints and `other`'s, each list merged by weight (the heavier first; a value hinted twice keeps both).
    pub fn merged(mut self, other: Hints) -> Hints {
        fn join<T>(a: &mut Vec<Weighted<T>>, b: Vec<Weighted<T>>) {
            a.extend(b);
            a.sort_by(|x, y| y.weight.total_cmp(&x.weight));
        }
        join(&mut self.cipher_ids, other.cipher_ids);
        join(&mut self.modes, other.modes);
        join(&mut self.nonce_offsets, other.nonce_offsets);
        join(&mut self.salt_offsets, other.salt_offsets);
        join(&mut self.header_len, other.header_len);
        join(&mut self.chunk_size, other.chunk_size);
        join(&mut self.compression, other.compression);
        join(&mut self.fixed_fields, other.fixed_fields);
        join(&mut self.size_fields, other.size_fields);
        join(&mut self.trailer_len, other.trailer_len);
        join(&mut self.bytewise, other.bytewise);
        join(&mut self.known_plain, other.known_plain);
        join(&mut self.labels, other.labels);
        join(&mut self.rounds, other.rounds);
        if self.known_keystream.is_none() {
            self.known_keystream = other.known_keystream;
        }
        self.notes.extend(other.notes);
        self
    }

    /// Whether nothing is hinted.
    pub fn is_empty(&self) -> bool {
        *self == Hints::default()
    }

    /// The sources that hinted anything, each once.
    pub fn sources(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |s: &str| {
            if !out.iter().any(|o| o == s) {
                out.push(s.to_owned());
            }
        };
        self.cipher_ids.iter().for_each(|w| add(&w.source));
        self.modes.iter().for_each(|w| add(&w.source));
        self.nonce_offsets.iter().for_each(|w| add(&w.source));
        self.salt_offsets.iter().for_each(|w| add(&w.source));
        self.header_len.iter().for_each(|w| add(&w.source));
        self.chunk_size.iter().for_each(|w| add(&w.source));
        self.compression.iter().for_each(|w| add(&w.source));
        self.fixed_fields.iter().for_each(|w| add(&w.source));
        self.size_fields.iter().for_each(|w| add(&w.source));
        self.trailer_len.iter().for_each(|w| add(&w.source));
        self.bytewise.iter().for_each(|w| add(&w.source));
        self.known_plain.iter().for_each(|w| add(&w.source));
        self.labels.iter().for_each(|w| add(&w.source));
        self.rounds.iter().for_each(|w| add(&w.source));
        if let Some(k) = &self.known_keystream {
            add(&k.source);
        }
        out
    }
}

/// A source of evidence about `target` (the encrypted data.sah's bytes). Implemented by the evidence module; the
/// detector calls each source it is given once per search, before the search.
pub trait EvidenceSource: Send + Sync {
    fn hints(&self, target: &[u8]) -> Hints;
}

/// Hints already known (a source run before, or read from a file).
pub struct Given(pub Hints);

impl EvidenceSource for Given {
    fn hints(&self, _target: &[u8]) -> Hints {
        self.0.clone()
    }
}

/// No evidence.
pub struct NoEvidence;

impl EvidenceSource for NoEvidence {
    fn hints(&self, _target: &[u8]) -> Hints {
        Hints::default()
    }
}

/// Secret bytes as hex in JSON, wiped when dropped.
mod hex_secret {
    use serde::{Deserialize, Deserializer, Serializer};
    use zeroize::Zeroizing;

    pub fn serialize<S: Serializer>(b: &Zeroizing<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&Zeroizing::new(hex::encode(&b[..])))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Zeroizing<Vec<u8>>, D::Error> {
        let text = Zeroizing::new(String::deserialize(d)?);
        hex::decode(text.as_bytes())
            .map(Zeroizing::new)
            .map_err(|_| serde::de::Error::custom("keystream bytes are hex"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hints_round_trip_in_json_and_keystream_debug_shows_no_bytes() {
        let h = Hints {
            cipher_ids: vec![Weighted::new("aes".into(), 0.9, "client")],
            known_keystream: Some(Keystream {
                offset: 64,
                bytes: Zeroizing::new(vec![0xAB; 16]),
                source: "reference".into(),
            }),
            ..Hints::default()
        };
        let text = serde_json::to_string(&h).unwrap();
        assert_eq!(serde_json::from_str::<Hints>(&text).unwrap(), h);
        assert!(
            !format!("{h:?}").contains("171"),
            "no keystream byte in Debug"
        );
        assert_eq!(h.sources(), ["client", "reference"]);
        let m = h.clone().merged(Hints {
            cipher_ids: vec![Weighted::new("sm4".into(), 0.95, "siblings")],
            ..Hints::default()
        });
        assert_eq!(m.cipher_ids[0].value, "sm4");
    }
}
