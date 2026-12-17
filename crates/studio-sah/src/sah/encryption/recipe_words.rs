//! A recipe in words, for the app and messages: never a key's bytes.

use super::*;

impl Recipe {
    /// In words, for a key of `bits`.
    pub fn words(&self, bits: usize) -> String {
        let mut parts = vec![self.cipher_words(Some(bits))];
        if self.header > 0 {
            parts.push(format!("a {}-byte header", self.header));
        }
        let iv = if self.aead() || self.nonce_len.is_some() || self.mode == Mode::Stream {
            "nonce"
        } else {
            "IV"
        };
        let stored = self.chunk.is_some_and(|c| c.nonce == Step::Stored);
        if !stored && self.iv_len() > 0 {
            parts.push(match self.iv {
                Iv::At { pos } => format!("its {iv} at {}", pos.words()),
                Iv::FromKey => format!("its {iv} from the key file"),
                Iv::Zero => format!("a zero {iv}"),
                Iv::KdfTail => format!("its {iv} derived with the key"),
                Iv::KeyHead => format!("its {iv} the key's first 16 bytes"),
                Iv::KeyMd5 => format!("its {iv} MD5 of the key file"),
                Iv::InputHead => format!("its {iv} the key file's first 16 bytes"),
            });
        }
        if let Some(n) = self.nonce_len {
            parts.push(format!("a {n}-byte {iv}"));
        }
        if self.aead() && !self.fresh_salt && !stored && !matches!(self.iv, Iv::At { .. }) {
            parts.push("the same nonce each save (its format's, and weak)".into());
        }
        if let Some(c) = self.chunk {
            parts.push(self.chunk_words(c, iv));
        }
        if let Some(tag) = self.tag_at() {
            parts.push(format!("its tag at {}", tag.words()));
        }
        if self.tag_len.is_some_and(|t| t != TAG) {
            parts.push(format!("a {}-byte tag", self.tag_len()));
        }
        if self.aad_header {
            parts.push(
                if self.aad_zero_size {
                    "the header authenticated, its size field as zeros"
                } else {
                    "the header authenticated"
                }
                .into(),
            );
        }
        if let Some(a) = &self.aad {
            parts.push(format!("{} ranges authenticated", a.ranges.len()));
        }
        match self.pad() {
            Some(Pad::Std(Padding::Pkcs7)) => parts.push("PKCS#7 padded".into()),
            Some(Pad::Std(Padding::None)) => {}
            Some(Pad::Std(p)) => parts.push(format!("{p:?} padded")),
            Some(Pad::ZeroFill) => parts.push("zero-filled to a whole block".into()),
            None => {}
        }
        match self.tail {
            Some(super::Tail::Plain) => parts.push("a short last block left plain".into()),
            Some(super::Tail::Xor) => parts.push("a short last block xored".into()),
            None => {}
        }
        if let Some(k) = self.kdf_words() {
            parts.push(k);
        }
        if let Some(size) = self.size {
            parts.push(format!("its size at {}", size.pos.words()));
        }
        if let Some(m) = self.mac {
            parts.push(format!("an HMAC-SHA256 at {}", m.at.words()));
        }
        if let Some(t) = self.text {
            parts.push(format!("the file kept as {} text", t.kind.name()));
        }
        parts.join(", ")
    }

    /// The cipher's name for a key of `bits` (none when not known): `AES-256-GCM`, `Camellia-128-CBC`, `DES-CBC` (DES
    /// has one size), `Blowfish-CBC`, `ChaCha20-Poly1305`.
    pub fn cipher_words(&self, bits: Option<usize>) -> String {
        if let Some(s) = &self.stream {
            return s.name().into();
        }
        let name = match self.cipher.cipher {
            CipherId::Aes => "AES",
            CipherId::Rijndael => "Rijndael",
            CipherId::Camellia => "Camellia",
            CipherId::Aria => "ARIA",
            CipherId::Twofish => "Twofish",
            CipherId::Serpent => "Serpent",
            CipherId::Sm4 => "SM4",
            CipherId::Seed => "SEED",
            CipherId::Blowfish => "Blowfish",
            CipherId::Des => "DES",
            CipherId::TripleDes => "3DES",
            CipherId::Rc5 => "RC5",
            CipherId::Rc6 => "RC6",
            CipherId::Tea => "TEA",
            CipherId::Xtea => "XTEA",
            CipherId::Cast5 => "CAST5",
            CipherId::Idea => "IDEA",
            CipherId::Rc2 => "RC2",
        };
        match bits {
            Some(b) if self.cipher.cipher != CipherId::Des => {
                format!("{name}-{b}-{}", self.mode.name())
            }
            _ => format!("{name}-{}", self.mode.name()),
        }
    }

    pub(super) fn chunk_words(&self, c: Chunk, iv: &str) -> String {
        let mut words = match (c.size_at, c.table, c.prefix) {
            (Some(at), _, _) => format!("chunks of the size at {}", at.pos.words()),
            (_, Some(t), _) => format!("chunks sized by a table at {}", t.pos.words()),
            (_, _, Some(_)) => "chunks each after its length".into(),
            _ => format!("{}-byte chunks", c.size),
        };
        let tag = self.aead();
        words.push_str(match (c.nonce, c.tags, tag) {
            (Step::Stored, Tags::AfterNonce, _) => ", each with its own nonce, its tag after it",
            (Step::Stored, Tags::End, _) => {
                ", each with its own nonce, their tags together at the end"
            }
            (Step::Stored, _, true) => ", each with its own nonce and tag",
            (Step::Stored, _, false) => ", each with its own IV",
            (_, Tags::End, _) => ", their tags together at the end",
            (_, Tags::AfterNonce, true) => ", each with its tag before it",
            (_, _, true) => ", each with its tag",
            (_, _, false) => "",
        });
        words.push_str(match (c.nonce, c.rule) {
            (Step::Stored, _) => "",
            (_, Some(_)) => ", the chunk's number stepped into",
            (Step::XorBe, _) => ", the chunk's number xored into the last 8 bytes of its",
            (Step::XorLe, _) => ", the chunk's number xored into the first 8 bytes of its",
            (Step::AddBe, _) => ", the chunk's number added to its",
        });
        if c.nonce != Step::Stored {
            words.push_str(&format!(" {iv}"));
            if c.first != 0 {
                words.push_str(&format!(", numbered from {}", c.first));
            }
        }
        words
    }

    pub(super) fn kdf_words(&self) -> Option<String> {
        Some(match &self.kdf {
            Kdf::Raw => return None,
            Kdf::Sha256 { .. } => "the key hashed with SHA-256".into(),
            Kdf::Hkdf { .. } => "the key derived with HKDF-SHA256".into(),
            Kdf::Pbkdf2 {
                iterations, prf, ..
            } => format!(
                "the key derived with PBKDF2-HMAC-{} ({iterations} rounds)",
                prf.name()
            ),
            Kdf::Digest { hash, .. } => format!("the key hashed with {}", hash.name()),
            Kdf::Evp { hash, .. } => format!(
                "the key derived as OpenSSL's EVP_BytesToKey does ({})",
                hash.name()
            ),
        })
    }
}
