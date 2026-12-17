//! One piece's cipher for a cipher layer ([`Recipe`]): any block cipher (`studio_crypt::block`) in any mode
//! (`studio_crypt::mode`), or a stream cipher (`studio_crypt::stream`), keyed once. The layer's framing
//! ([`super::frame`]) says which bytes are a piece, its IV or nonce, its additional data and its tag; this runs it.

use studio_crypt::block::{Block, BlockSpec, new_block_with_sbox};
use studio_crypt::mode::{self, Counter, CtsVariant};
use studio_crypt::stream::{self, Aead, StreamCipher};
use zeroize::Zeroizing;

use super::recipe::{Mode, Recipe, SboxBytes, StreamSpec};

/// The cipher of a piece, keyed.
pub(super) struct Engine {
    mode: Mode,
    keyed: Keyed,
    bs: usize,
    tag_len: usize,
    segment: usize,
    counter: Option<Counter>,
    counter_start: Option<super::recipe::CounterStart>,
    /// XTS's data unit (none: each piece is one).
    sector: Option<usize>,
}

enum Keyed {
    One(Box<dyn Block>),
    /// XTS (data key, tweak key) and SIV (MAC key, CTR key): the key's two halves.
    Two(Box<dyn Block>, Box<dyn Block>),
    GcmSiv {
        kg: Box<dyn Block>,
        spec: BlockSpec,
        key_len: usize,
        sbox: Option<SboxBytes>,
    },
    Stream {
        key: Zeroizing<Vec<u8>>,
        spec: StreamSpec,
    },
    /// RC4 past its drop: made once, each piece run from a copy.
    Rc4(super::budget::Rc4),
}

/// The key lengths a stream cipher takes.
pub(super) fn stream_key_ok(spec: &StreamSpec, len: usize) -> bool {
    match spec {
        StreamSpec::Rc4 { .. } => (1..=256).contains(&len),
        StreamSpec::Salsa { .. } => matches!(len, 16 | 32),
        _ => len == 32,
    }
}

impl StreamSpec {
    /// Its nonce's length.
    pub fn nonce_len(&self) -> usize {
        match self {
            Self::Rc4 { .. } => 0,
            Self::ChaChaDjb { .. } | Self::Salsa { .. } => 8,
            Self::ChaCha { .. } | Self::ChaCha20Poly1305 => 12,
            Self::XChaCha20 { .. } | Self::XSalsa20 { .. } | Self::XChaCha20Poly1305 => 24,
        }
    }

    pub fn aead(&self) -> Option<Aead> {
        match self {
            Self::ChaCha20Poly1305 => Some(Aead::ChaCha20Poly1305),
            Self::XChaCha20Poly1305 => Some(Aead::XChaCha20Poly1305),
            _ => None,
        }
    }

    fn cipher(&self) -> Option<StreamCipher> {
        Some(match *self {
            Self::Rc4 { drop } => StreamCipher::Rc4 { drop },
            Self::ChaCha { rounds, counter } => StreamCipher::ChaCha { rounds, counter },
            Self::ChaChaDjb { rounds, counter } => StreamCipher::ChaChaDjb { rounds, counter },
            Self::XChaCha20 { counter } => StreamCipher::XChaCha20 { counter },
            Self::Salsa { rounds, counter } => StreamCipher::Salsa { rounds, counter },
            Self::XSalsa20 { counter } => StreamCipher::XSalsa20 { counter },
            Self::ChaCha20Poly1305 | Self::XChaCha20Poly1305 => return None,
        })
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Rc4 { .. } => "RC4",
            Self::ChaCha { .. } => "ChaCha",
            Self::ChaChaDjb { .. } => "ChaCha (DJB)",
            Self::XChaCha20 { .. } => "XChaCha20",
            Self::Salsa { .. } => "Salsa20",
            Self::XSalsa20 { .. } => "XSalsa20",
            Self::ChaCha20Poly1305 => "ChaCha20-Poly1305",
            Self::XChaCha20Poly1305 => "XChaCha20-Poly1305",
        }
    }
}

/// The two halves of a key a mode keys two ciphers with.
fn halves(spec: &BlockSpec, key: &[u8], sbox: Sbox<'_>) -> Result<Keyed, String> {
    if !key.len().is_multiple_of(2) {
        return Err("its key splits in two halves".into());
    }
    let (a, b) = key.split_at(key.len() / 2);
    Ok(Keyed::Two(block(spec, a, sbox)?, block(spec, b, sbox)?))
}

type Sbox<'a> = Option<&'a [u8; 256]>;

fn block(spec: &BlockSpec, key: &[u8], sbox: Sbox<'_>) -> Result<Box<dyn Block>, String> {
    new_block_with_sbox(spec, key, sbox).map_err(|e| e.to_string())
}

impl Engine {
    /// The recipe's cipher keyed by `key`; why not (a key of the wrong length, a mode its cipher cannot run).
    pub(super) fn new(r: &Recipe, key: &[u8]) -> Result<Self, String> {
        let sbox = r.sbox.as_ref().map(|s| &**s.0);
        let keyed = match (&r.stream, r.mode) {
            (Some(spec), _) => {
                if !stream_key_ok(spec, key.len()) {
                    return Err(format!(
                        "{} takes no key of {} bytes",
                        spec.name(),
                        key.len()
                    ));
                }
                match spec {
                    StreamSpec::Rc4 { drop } => Keyed::Rc4(super::budget::rc4(key, *drop)?),
                    _ => Keyed::Stream {
                        key: Zeroizing::new(key.to_vec()),
                        spec: spec.clone(),
                    },
                }
            }
            (None, Mode::Xts | Mode::Siv) => halves(&r.cipher, key, sbox)?,
            (None, Mode::GcmSiv) => Keyed::GcmSiv {
                kg: block(&r.cipher, key, sbox)?,
                spec: r.cipher.clone(),
                key_len: key.len(),
                sbox: r.sbox.clone(),
            },
            (None, _) => Keyed::One(block(&r.cipher, key, sbox)?),
        };
        let bs = match &keyed {
            Keyed::One(b) | Keyed::Two(b, _) | Keyed::GcmSiv { kg: b, .. } => b.block_size(),
            Keyed::Stream { .. } | Keyed::Rc4(_) => 1,
        };
        Ok(Self {
            mode: r.mode,
            keyed,
            bs,
            tag_len: r.tag_len(),
            segment: r.segment.unwrap_or(bs),
            counter: r.counter,
            counter_start: r.counter_start,
            sector: r.xts.map(|x| x.sector),
        })
    }

    /// Its block size (a stream cipher's: 1).
    pub(super) fn block_size(&self) -> usize {
        self.bs
    }

    /// CTR or a stream cipher with no tag, from keystream byte `start` (the same both ways): any window of a whole.
    /// `None` for any other mode.
    pub(super) fn crypt_at(&self, iv: &[u8], start: u64, data: &mut [u8]) -> Option<()> {
        match &self.keyed {
            Keyed::Stream { key, spec } if spec.aead().is_none() => {
                stream::apply(key, iv, &spec.cipher()?, start, data).ok()
            }
            Keyed::One(b) if self.mode == Mode::Ctr => {
                let (first, counter) = self.ctr_start(iv)?;
                mode::ctr_apply(b.as_ref(), &first, counter, start, data).ok()
            }
            _ => None,
        }
    }

    /// RC4's state past its drop, for a reader that keeps its own states over a whole data.saf; `None` for any other.
    pub(super) fn rc4(&self) -> Option<super::budget::Rc4> {
        match &self.keyed {
            Keyed::Rc4(state) => Some(state.clone()),
            _ => None,
        }
    }

    /// CTR's first counter block (the IV, zeros after a short one, its counter field started) and its counter field.
    fn ctr_start(&self, iv: &[u8]) -> Option<(Vec<u8>, Counter)> {
        let mut first = iv.get(..iv.len().min(self.bs))?.to_vec();
        first.resize(self.bs, 0);
        let counter = self.counter.unwrap_or(Counter::full_be(self.bs));
        if let Some(s) = self.counter_start {
            // A short nonce's counter field, unless stated, is the rest of the block.
            let field = match self.counter {
                None if iv.len() < self.bs => Counter {
                    offset: iv.len(),
                    width: self.bs - iv.len(),
                    big_endian: true,
                },
                _ => counter,
            };
            s.apply(field, &mut first).then_some(())?;
        }
        Some((first, counter))
    }

    /// One block encrypted in place by its one cipher (none for two-key modes and stream ciphers).
    pub(super) fn encrypt_block(&self, block: &mut [u8]) -> Option<()> {
        let b = self.one()?;
        (block.len() == b.block_size()).then(|| b.encrypt_block(block))
    }

    /// Its block cipher, keyed (a mode of one block cipher).
    pub(super) fn block(&self) -> Option<&dyn Block> {
        self.one()
    }

    /// A stream cipher's key (never shown).
    pub(super) fn stream_key(&self) -> Option<&[u8]> {
        match &self.keyed {
            Keyed::Stream { key, .. } => Some(key),
            _ => None,
        }
    }

    fn one(&self) -> Option<&dyn Block> {
        match &self.keyed {
            Keyed::One(b) => Some(b.as_ref()),
            _ => None,
        }
    }

    /// `data` encrypted or decrypted in a mode with no tag, from `iv` (zero-filled to a block for CTR's short
    /// nonce); `unit` numbers XTS's first data unit. `None` when the mode does not take it (not whole blocks, too
    /// short, a tagged mode).
    pub(super) fn crypt(
        &self,
        iv: &[u8],
        data: &[u8],
        unit: u64,
        encrypt: bool,
    ) -> Option<Vec<u8>> {
        let mut out = data.to_vec();
        if let Keyed::Rc4(state) = &self.keyed {
            if !iv.is_empty() {
                return None;
            }
            state.clone().apply(&mut out);
            return Some(out);
        }
        if let Keyed::Stream { key, spec } = &self.keyed {
            stream::apply(key, iv, &spec.cipher()?, 0, &mut out).ok()?;
            return Some(out);
        }
        if self.mode == Mode::Xts {
            let Keyed::Two(data_key, tweak_key) = &self.keyed else {
                return None;
            };
            let size = self.sector.unwrap_or(out.len().max(1));
            for (i, sector) in out.chunks_mut(size).enumerate() {
                let tweak = mode::sector_tweak(unit.checked_add(i as u64)?);
                let done = if encrypt {
                    mode::xts_encrypt(data_key.as_ref(), tweak_key.as_ref(), &tweak, sector)
                } else {
                    mode::xts_decrypt(data_key.as_ref(), tweak_key.as_ref(), &tweak, sector)
                };
                done.ok()?;
            }
            return Some(out);
        }
        let b = self.one()?;
        let cts = match self.mode {
            Mode::CbcCs1 => Some(CtsVariant::Cs1),
            Mode::CbcCs2 => Some(CtsVariant::Cs2),
            Mode::CbcCs3 => Some(CtsVariant::Cs3),
            _ => None,
        };
        if let Some(v) = cts {
            match encrypt {
                true => mode::cts_encrypt(b, iv, &mut out, v),
                false => mode::cts_decrypt(b, iv, &mut out, v),
            }
            .ok()?;
            return Some(out);
        }
        let done = match (self.mode, encrypt) {
            (Mode::Ecb, true) => mode::ecb_encrypt(b, &mut out),
            (Mode::Ecb, false) => mode::ecb_decrypt(b, &mut out),
            (Mode::Cbc, true) => mode::cbc_encrypt(b, iv, &mut out),
            (Mode::Cbc, false) => mode::cbc_decrypt(b, iv, &mut out),
            (Mode::Pcbc, true) => mode::pcbc_encrypt(b, iv, &mut out),
            (Mode::Pcbc, false) => mode::pcbc_decrypt(b, iv, &mut out),
            (Mode::Ige, true) => mode::ige_encrypt(b, iv, &mut out),
            (Mode::Ige, false) => mode::ige_decrypt(b, iv, &mut out),
            (Mode::Cfb, true) => mode::cfb_encrypt(b, iv, self.segment, &mut out),
            (Mode::Cfb, false) => mode::cfb_decrypt(b, iv, self.segment, &mut out),
            (Mode::Ofb, _) => mode::ofb_apply(b, iv, &mut out),
            (Mode::Ctr, _) => {
                let (first, counter) = self.ctr_start(iv)?;
                mode::ctr_apply(b, &first, counter, 0, &mut out)
            }
            _ => return None,
        };
        done.ok()?;
        Some(out)
    }

    /// `plain` sealed in a tagged mode: its ciphertext and a tag of [`Recipe::tag_len`] bytes.
    pub(super) fn seal(&self, iv: &[u8], aad: &[u8], plain: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        let tl = self.tag_len;
        let sealed = match &self.keyed {
            Keyed::Rc4(_) => return None,
            Keyed::Stream { key, spec } => {
                let mut ct = stream::seal(spec.aead()?, key, iv, aad, plain).ok()?;
                let mut tag = ct.split_off(ct.len().checked_sub(16)?);
                // A cut tag keeps its first bytes.
                tag.truncate(self.tag_len);
                return Some((ct, tag));
            }
            Keyed::Two(mac, ctr) => {
                mode::siv_seal(mac.as_ref(), ctr.as_ref(), &components(aad, iv), plain)
            }
            Keyed::GcmSiv {
                kg,
                spec,
                key_len,
                sbox,
            } => {
                let factory =
                    |k: &[u8]| new_block_with_sbox(spec, k, sbox.as_ref().map(|s| &**s.0));
                mode::gcm_siv_seal(kg.as_ref(), &factory, *key_len, iv, aad, plain)
            }
            Keyed::One(b) => {
                let b = b.as_ref();
                match self.mode {
                    Mode::Gcm => mode::gcm_seal(b, iv, aad, plain, tl),
                    Mode::Eax => mode::eax_seal(b, iv, aad, plain, tl),
                    Mode::Ccm => mode::ccm_seal(b, iv, aad, plain, tl),
                    Mode::Ocb => mode::ocb3_seal(b, iv, aad, plain, tl),
                    _ => return None,
                }
            }
        };
        sealed.ok()
    }

    /// `ct` opened in a tagged mode when `tag` (exactly [`Recipe::tag_len`] bytes) checks.
    pub(super) fn open(
        &self,
        iv: &[u8],
        aad: &[u8],
        ct: &[u8],
        tag: &[u8],
    ) -> Option<Zeroizing<Vec<u8>>> {
        if tag.len() != self.tag_len {
            return None;
        }
        let opened = match &self.keyed {
            Keyed::Rc4(_) => return None,
            Keyed::Stream { key, spec } if tag.len() < 16 => {
                return stream::open_truncated(spec.aead()?, key, iv, aad, ct, tag).ok();
            }
            Keyed::Stream { key, spec } => {
                let mut sealed = ct.to_vec();
                sealed.extend_from_slice(tag);
                return stream::open(spec.aead()?, key, iv, aad, &sealed).ok();
            }
            Keyed::Two(mac, ctr) => {
                mode::siv_open(mac.as_ref(), ctr.as_ref(), &components(aad, iv), ct, tag)
            }
            Keyed::GcmSiv {
                kg,
                spec,
                key_len,
                sbox,
            } => {
                let factory =
                    |k: &[u8]| new_block_with_sbox(spec, k, sbox.as_ref().map(|s| &**s.0));
                mode::gcm_siv_open(kg.as_ref(), &factory, *key_len, iv, aad, ct, tag)
            }
            Keyed::One(b) => {
                let b = b.as_ref();
                match self.mode {
                    Mode::Gcm => mode::gcm_open(b, iv, aad, ct, tag, self.tag_len),
                    Mode::Eax => mode::eax_open(b, iv, aad, ct, tag, self.tag_len),
                    Mode::Ccm => mode::ccm_open(b, iv, aad, ct, tag, self.tag_len),
                    Mode::Ocb => mode::ocb3_open(b, iv, aad, ct, tag, self.tag_len),
                    _ => return None,
                }
            }
        };
        opened.ok().map(Zeroizing::new)
    }
}

/// SIV's additional data components: the data covered, then the nonce (RFC 5297 §3), each only when there is one.
fn components<'a>(aad: &'a [u8], nonce: &'a [u8]) -> Vec<&'a [u8]> {
    [aad, nonce].into_iter().filter(|c| !c.is_empty()).collect()
}
