//! The declared common space (`space.json`): the axes the search tries without being told, as data. The code knows
//! primitives (what a mode needs, how a KDF runs); which of them are searched, in what order, is only here.

use serde::{Deserialize, Serialize};
use studio_crypt::block::CipherId;
use studio_crypt::hash::HashId;
use studio_crypt::keytext::KeyForm;
use studio_crypt::pad::Padding;

/// The space built in: DCS v1.
pub const BUILT_IN: &str = include_str!("space.json");
/// What a space file's `format` holds.
pub const FORMAT: &str = "sah-space";
/// The largest space file read, and the most values on any axis (a crafted file cannot make the search unbounded).
pub const MAX_FILE: usize = 256 << 10;
const MAX_AXIS: usize = 64;
/// The most passes a space may split its modes into.
pub const MAX_PASSES: u8 = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Space {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub readings: Vec<KeyForm>,
    /// A reading's last this many bytes may be an IV after the key (0: never).
    #[serde(default)]
    pub key_iv_tail: usize,
    /// How many bytes each derivation gives (the key, then an IV or nonce after it).
    pub derive_len: usize,
    pub key_steps: Vec<KeyStepSpec>,
    pub spans: Spans,
    pub ciphers: Vec<CipherSpec>,
    pub modes: Vec<ModeSpec>,
    pub paddings: Vec<Padding>,
    pub nonce_sources: Vec<NonceSource>,
    pub header_max: usize,
    pub trailer_max: usize,
    pub size_fields: SizeFields,
    pub chunks: Chunks,
    pub aad: Vec<AadKind>,
    pub transforms: Vec<Transform>,
    /// About how long (thread microseconds) one derivation's scan takes in each pass, for the order work is done in
    /// (likeliest per cost first); a pass not listed is taken as costing as much as the last one listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pass_cost_us: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    Asis,
    Digest,
    Hkdf,
    Pbkdf2,
    Evp,
    Scrypt,
    Argon2id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SaltKind {
    /// No salt.
    #[default]
    None,
    /// Any span of [`Spans`].
    Span,
    /// The salt after a `Salted__`-style magic ([`Spans::salted`]).
    Salted,
    /// A span at the file's start only.
    Start,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeyStepSpec {
    pub kind: StepKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<HashId>,
    #[serde(default)]
    pub salt: SaltKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rounds: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_kib: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallelism: Option<u32>,
    #[serde(default)]
    pub tier: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Range {
    pub from: usize,
    pub to: usize,
    pub step: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MinMax {
    pub min: usize,
    pub max: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Salted {
    pub magic: String,
    pub len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spans {
    pub offsets: Range,
    /// Right after a magic of this many printable bytes at the file's start.
    pub after_magic: MinMax,
    pub lens: Vec<usize>,
    pub salted: Salted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamId {
    Chacha20,
    Xchacha20,
    Salsa20,
    Rc4,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CipherSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<CipherId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<StreamId>,
    pub keys: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CounterKind {
    Be128,
    N64be,
    N64le,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TagAt {
    First,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModeSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nonces: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_at: Vec<TagAt>,
    /// Which pass over the derivations tries it: the cheap modes in pass 0 under every derivation before any costly one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NonceSource {
    Zero,
    AfterHeader,
    BeforeEndTag,
    KeyFileTail,
    KdfTail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Counts {
    Plain,
    Cipher,
    PlainTag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SizeFields {
    pub widths: Vec<usize>,
    pub counts: Vec<Counts>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Xor,
    Add,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chunks {
    pub sizes: Vec<usize>,
    pub counts: Vec<Counts>,
    pub derived_ops: Vec<Op>,
    pub derived_widths: Vec<usize>,
    pub derived_starts: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AadKind {
    None,
    Header,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transform {
    None,
    Zlib,
    Deflate,
    Gzip,
    Zstd,
    Lz4Frame,
}

impl Space {
    /// How many passes its modes are split into.
    pub fn passes(&self) -> u8 {
        self.modes.iter().map(|m| m.pass + 1).max().unwrap_or(1)
    }

    /// About how long one derivation's scan takes in pass `pass` (thread microseconds).
    pub fn pass_cost(&self, pass: u8) -> u64 {
        let i = usize::from(pass).min(self.pass_cost_us.len().saturating_sub(1));
        self.pass_cost_us.get(i).copied().unwrap_or(50_000).max(1)
    }

    /// The space built in.
    pub fn built_in() -> Self {
        // Checked by a test: the built-in file always reads.
        Self::from_json(BUILT_IN.as_bytes()).unwrap_or_else(|_| Self::empty())
    }

    /// A space that searches nothing.
    fn empty() -> Self {
        Self {
            format: FORMAT.into(),
            version: 1,
            name: String::new(),
            about: String::new(),
            readings: Vec::new(),
            key_iv_tail: 0,
            derive_len: 0,
            key_steps: Vec::new(),
            spans: Spans {
                offsets: Range {
                    from: 0,
                    to: 0,
                    step: 1,
                },
                after_magic: MinMax { min: 0, max: 0 },
                lens: Vec::new(),
                salted: Salted {
                    magic: String::new(),
                    len: 0,
                },
            },
            ciphers: Vec::new(),
            modes: Vec::new(),
            paddings: Vec::new(),
            nonce_sources: Vec::new(),
            header_max: 0,
            trailer_max: 0,
            size_fields: SizeFields {
                widths: Vec::new(),
                counts: Vec::new(),
            },
            chunks: Chunks {
                sizes: Vec::new(),
                counts: Vec::new(),
                derived_ops: Vec::new(),
                derived_widths: Vec::new(),
                derived_starts: Vec::new(),
            },
            aad: Vec::new(),
            transforms: Vec::new(),
            pass_cost_us: Vec::new(),
        }
    }

    /// A space file (a user's, extending the built-in one): refused, in words, when it does not read or is out of
    /// bounds.
    pub fn from_json(text: &[u8]) -> Result<Self, String> {
        if text.len() > MAX_FILE {
            return Err(format!("a space file is at most {MAX_FILE} bytes"));
        }
        let s: Self = serde_json::from_slice(text).map_err(|e| {
            let mut why = e.to_string();
            super::super::doc::cut(&mut why, 200);
            format!("not a space file: {why}")
        })?;
        s.check()?;
        Ok(s)
    }

    fn check(&self) -> Result<(), String> {
        if self.format != FORMAT || self.version != 1 {
            return Err(format!("a space file says format {FORMAT:?}, version 1"));
        }
        let lens = [
            self.readings.len(),
            self.key_steps.len(),
            self.spans.lens.len(),
            self.ciphers.len(),
            self.modes.len(),
            self.paddings.len(),
            self.chunks.sizes.len(),
            self.transforms.len(),
        ];
        if lens.iter().any(|&n| n > MAX_AXIS)
            || self.key_steps.iter().any(|k| k.rounds.len() > MAX_AXIS)
            || self.ciphers.iter().any(|c| c.keys.len() > MAX_AXIS)
        {
            return Err(format!("a space axis holds at most {MAX_AXIS} values"));
        }
        let ok = self.modes.iter().all(|m| m.pass < MAX_PASSES)
            && self.pass_cost_us.len() <= usize::from(MAX_PASSES)
            && self.derive_len <= 128
            && self.key_iv_tail <= 32
            && self.header_max <= 64 << 10
            && self.trailer_max <= 4096
            && self.spans.offsets.step > 0
            && self.spans.offsets.to <= 4096
            && self.spans.lens.iter().all(|&l| (1..=64).contains(&l))
            && self.spans.after_magic.max <= 64
            && self.spans.salted.len <= 64
            && self.spans.salted.magic.len() <= 64
            && self.ciphers.iter().all(|c| {
                c.block.is_some() != c.stream.is_some()
                    && c.keys.iter().all(|&k| (1..=64).contains(&k))
            })
            && self
                .chunks
                .sizes
                .iter()
                .all(|&s| (16..=64 << 20).contains(&s))
            && self.key_steps.iter().all(|k| {
                k.rounds.iter().all(|&r| (1..=5_000_000).contains(&r))
                    && k.n.is_none_or(|n| n <= 1 << 20)
                    && k.memory_kib.is_none_or(|m| m <= 256 << 10)
                    && k.iterations.is_none_or(|i| i <= 16)
            });
        if !ok {
            return Err("a space value is out of bounds".into());
        }
        Ok(())
    }

    /// The salt spans to try for a salt of `kind` in `file`.
    pub fn spans_for(&self, kind: SaltKind, file: &[u8]) -> Vec<(usize, usize)> {
        let s = &self.spans;
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut add = |at: usize, len: usize| {
            if at + len <= file.len() && !out.contains(&(at, len)) {
                out.push((at, len));
            }
        };
        match kind {
            SaltKind::None => {}
            SaltKind::Salted => {
                let m = s.salted.magic.as_bytes();
                if !m.is_empty() && file.starts_with(m) {
                    add(m.len(), s.salted.len);
                }
            }
            SaltKind::Start => s.lens.iter().for_each(|&l| add(0, l)),
            SaltKind::Span => {
                for at in (s.offsets.from..=s.offsets.to).step_by(s.offsets.step) {
                    s.lens.iter().for_each(|&l| add(at, l));
                }
                // After a magic: printable bytes at the start, then the salt.
                let magic = file
                    .iter()
                    .take(s.after_magic.max + 1)
                    .take_while(|b| b.is_ascii_graphic())
                    .count();
                if (s.after_magic.min..=s.after_magic.max).contains(&magic) {
                    s.lens.iter().for_each(|&l| add(magic, l));
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_space_reads_and_names_no_server_or_game() {
        let s = Space::from_json(BUILT_IN.as_bytes()).unwrap();
        assert_eq!(s.ciphers.len(), 13);
        assert_eq!(Space::built_in(), s);
        let lower = BUILT_IN.to_ascii_lowercase();
        for word in ["shaiya", "server", "episode", "ep8", "client"] {
            assert!(!lower.contains(word), "{word}");
        }
    }

    #[test]
    fn a_bad_space_file_is_refused_in_words() {
        assert!(Space::from_json(b"{}").is_err());
        let mut s = Space::built_in();
        s.derive_len = 4096;
        let text = serde_json::to_vec(&s).unwrap();
        assert!(
            Space::from_json(&text)
                .unwrap_err()
                .contains("out of bounds")
        );
        assert!(Space::from_json(&vec![b' '; MAX_FILE + 1]).is_err());
    }

    #[test]
    fn spans_cover_offsets_after_a_magic_and_a_salted_header() {
        let s = Space::built_in();
        let mut file = b"Salted__".to_vec();
        file.resize(200, 0);
        assert_eq!(s.spans_for(SaltKind::Salted, &file), [(8, 8)]);
        let spans = s.spans_for(SaltKind::Span, &file);
        assert!(spans.contains(&(64, 32)) && spans.contains(&(8, 16)));
        assert_eq!(s.spans_for(SaltKind::Start, &file).len(), 4);
        assert!(
            s.spans_for(SaltKind::Span, &[0; 10])
                .iter()
                .all(|(a, l)| a + l <= 10)
        );
    }
}
