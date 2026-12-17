//! A recipe's own key derivation (beyond a recipe file's key steps): its key and IV from a key file, and its work.

use zeroize::Zeroizing;

use super::*;

impl Recipe {
    /// The work of its own key derivation, as studio-crypt weighs it (PBKDF2's; the others' is too small to count).
    pub(crate) fn kdf_work(&self) -> u64 {
        let Kdf::Pbkdf2 {
            iterations,
            len,
            prf,
            ..
        } = self.kdf
        else {
            return 0;
        };
        // KdfTail derives the key and its IV together, twice.
        let tail = if self.iv == Iv::KdfTail {
            self.key_iv_len()
        } else {
            0
        };
        let blocks = len.saturating_add(tail).div_ceil(prf.size()) as u64;
        let times = if self.iv == Iv::KdfTail { 2 } else { 1 };
        blocks
            .saturating_mul(u64::from(iterations))
            .saturating_mul(studio_crypt::kdf::weights::hmac_round(prf.id()))
            .saturating_mul(times)
    }

    /// The work of setting it up once: its key derivation's and its RC4 drop's.
    pub(crate) fn setup_work(&self) -> u64 {
        let drop = match self.stream {
            Some(StreamSpec::Rc4 { drop }) => super::super::budget::rc4_work(drop),
            _ => 0,
        };
        self.kdf_work().saturating_add(drop)
    }

    /// Whether its key or IV read the file (a salt, an info chosen by a header byte): another file, another key.
    pub(crate) fn kdf_reads_file(&self) -> bool {
        self.kdf.salt().is_some()
            || matches!(
                self.kdf,
                Kdf::Hkdf {
                    info_by: Some(_),
                    ..
                }
            )
    }

    /// The key `input` (a key file's bytes) gives for the file `file`.
    pub(crate) fn key(&self, input: &[u8], file: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        self.key_why(input, file).ok()
    }

    /// [`Self::key`], or why it could not be made.
    pub(crate) fn key_why(&self, input: &[u8], file: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let inner = super::super::text::inner(self.text, file).ok_or("its text does not decode")?;
        let len = self.key_len().unwrap_or(input.len());
        let mut out = self.derived_why(input, &inner, len)?;
        out.truncate(len);
        Ok(out)
    }

    /// [`Self::key`] of the sealed bytes themselves (past any text form).
    pub(crate) fn key_inner(&self, input: &[u8], file: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let len = self.key_len().unwrap_or(input.len());
        let mut out = self.derived(input, file, len)?;
        out.truncate(len);
        Some(out)
    }

    /// The derived key's length (none: the key file's bytes as they are).
    pub(super) fn key_len(&self) -> Option<usize> {
        match &self.kdf {
            Kdf::Raw => None,
            Kdf::Sha256 { len }
            | Kdf::Hkdf { len, .. }
            | Kdf::Pbkdf2 { len, .. }
            | Kdf::Digest { len, .. }
            | Kdf::Evp { len, .. } => Some(*len),
        }
    }

    /// The key derivation's first `n` bytes (or all a digest gives, when fewer).
    pub(super) fn derived(
        &self,
        input: &[u8],
        file: &[u8],
        n: usize,
    ) -> Option<Zeroizing<Vec<u8>>> {
        self.derived_why(input, file, n).ok()
    }

    /// [`Self::derived`], or why not (a salt outside the file, a derivation past its bound).
    pub(super) fn derived_why(
        &self,
        input: &[u8],
        file: &[u8],
        n: usize,
    ) -> Result<Zeroizing<Vec<u8>>, String> {
        if let std::borrow::Cow::Owned(r) = self.for_file(file)? {
            return r.derived_why(input, file, n);
        }
        let salt = |s: &Option<Span>| match s {
            Some(s) => s
                .pos
                .bytes(file, s.len)
                .ok_or("its salt lies outside the file"),
            None => Ok(&[][..]),
        };
        Ok(match &self.kdf {
            Kdf::Raw => Zeroizing::new(input.to_vec()),
            Kdf::Sha256 { .. } => kdf::digest(kdf::Hash::Sha256, input),
            Kdf::Digest { hash, .. } => kdf::digest(*hash, input),
            Kdf::Hkdf { salt: s, info, .. } => kdf::hkdf_why(input, salt(s)?, info.as_bytes(), n)?,
            Kdf::Pbkdf2 {
                salt: s,
                iterations,
                prf,
                ..
            } => kdf::pbkdf2_why(*prf, input, salt(s)?, *iterations, n)?,
            Kdf::Evp { hash, salt: s, .. } => kdf::evp_bytes_to_key(*hash, input, salt(s)?, n),
        })
    }

    /// The bytes an IV read from the key file or made by IV steps holds: the cipher's and mode's own (a block when it
    /// takes none).
    pub(crate) fn stated_iv_len(&self) -> usize {
        match self.iv_len() {
            0 => self.key_iv_len(),
            n => n,
        }
    }

    /// The IV that comes from the key rather than the file ([`Iv::from_key`]): of `input` (the key file's bytes as
    /// read, `reading_iv` the bytes after them when there are), for the file `file`, with the cipher's key `aes`: as
    /// many bytes as [`Self::key_iv_len`].
    pub(crate) fn key_iv(
        &self,
        input: &[u8],
        file: &[u8],
        aes: &[u8],
        reading_iv: Option<&[u8]>,
    ) -> Option<super::KeyIv> {
        let file = &*super::super::text::inner(self.text, file)?;
        // As many bytes as the cipher and mode take (a block at least), never more than a key-derived IV may be.
        let n = self.key_iv_len();
        if n > super::MAX_KEY_IV {
            return None;
        }
        let first = |b: &[u8]| b.get(..n).map(|b| Zeroizing::new(b.to_vec()));
        match self.iv {
            // Read from the key file or made by IV steps: as many bytes as the nonce takes (GCM-SIV's 12, Salsa20's
            // 8), not a block.
            Iv::FromKey => reading_iv
                .and_then(|b| b.get(..self.stated_iv_len()))
                .map(|b| Zeroizing::new(b.to_vec())),
            Iv::KdfTail => {
                let len = self.key_len()?;
                first(self.derived(input, file, len.checked_add(n)?)?.get(len..)?)
            }
            Iv::KeyHead => first(aes),
            Iv::KeyMd5 => first(&kdf::digest(kdf::Hash::Md5, input)),
            Iv::InputHead => first(input),
            Iv::At { .. } | Iv::Zero => None,
        }
    }
}
