//! An AEAD with one tag over a whole data.saf (GCM, CCM, ChaCha20-Poly1305, XChaCha20-Poly1305): its bytes are a
//! keystream's (read from any byte), and its tag, in the cipher's trailer, is made by a pass over all of them in pieces
//! of [`PIECE`] bytes, so its memory stays bounded however long the file. An open makes that pass before it reads a
//! byte (the file is then known to be right); a save writes the file anew and the tag after a pass over what it wrote.

use ghash::GHash;
use ghash::universal_hash::{KeyInit as _, UniversalHash as _};
use poly1305::Poly1305;
use studio_crypt::mode::{Counter, ctr_apply};
use studio_crypt::stream::{self, Rounds, StreamCipher};
use zeroize::Zeroizing;

use super::super::engine::Engine;
use super::super::recipe::{Mode, Pos, Recipe, StreamSpec};
use super::PIECE;

/// Reads (or runs over) bytes at an offset.
type ReadAt<'a> = dyn FnMut(u64, &mut [u8]) -> Result<(), String> + 'a;

/// GCM's counter: the block's last four bytes, big-endian (SP 800-38D inc32).
const GCM_CTR: Counter = Counter {
    offset: 12,
    width: 4,
    big_endian: true,
};
/// GCM's most plain bytes (2^32 - 2 blocks).
const GCM_MAX: u64 = ((1 << 32) - 2) * 16;

enum Mac {
    /// GHASH keyed by `h`; the keystream from `j0` (its first block masks the tag).
    Gcm {
        h: Zeroizing<[u8; 16]>,
        j0: [u8; 16],
    },
    /// CBC-MAC over the plain bytes; the keystream from `a0`, its counter the last `l` bytes.
    Ccm { a0: [u8; 16], l: usize },
    /// Poly1305 keyed by the keystream's first 32 bytes; the data from its second block.
    Poly {
        key: Zeroizing<Vec<u8>>,
        cipher: StreamCipher,
    },
}

/// A whole data.saf's AEAD layer, keyed.
pub(super) struct Tagged {
    engine: Engine,
    mac: Mac,
    nonce: Vec<u8>,
    aad: Vec<u8>,
    tl: usize,
    /// Where its tag lies in its trailer.
    pub(super) at: usize,
}

/// Whether `r` is an AEAD this layer runs over a whole data.saf (one tag, in its trailer).
pub(super) fn tag_in_trailer(r: &Recipe) -> Option<usize> {
    let tl = r.tag_len();
    match r.tag? {
        Pos { at, from_end: true } if at >= tl && at <= r.trailer => Some(r.trailer - at),
        _ => None,
    }
}

/// Whether `r`'s mode is one of those [`Tagged`] runs.
pub(super) fn streams(r: &Recipe) -> bool {
    match (r.mode, &r.stream) {
        (Mode::Gcm | Mode::Ccm, None) => true,
        (Mode::Stream, Some(s)) => s.aead().is_some(),
        _ => false,
    }
}

fn gcm_lengths(a: u64, c: u64) -> [u8; 16] {
    let mut l = [0u8; 16];
    l[..8].copy_from_slice(&a.wrapping_mul(8).to_be_bytes());
    l[8..].copy_from_slice(&c.wrapping_mul(8).to_be_bytes());
    l
}

fn xor_into(a: &mut [u8], b: &[u8]) {
    a.iter_mut().zip(b).for_each(|(x, y)| *x ^= y);
}

impl Tagged {
    /// `r`'s AEAD keyed by `engine`, its nonce `nonce` and its additional data `aad` (the header, when it says so).
    pub(super) fn new(
        r: &Recipe,
        engine: Engine,
        nonce: Vec<u8>,
        aad: Vec<u8>,
    ) -> Result<Self, String> {
        let tl = r.tag_len();
        let at = tag_in_trailer(r).ok_or("its tag lies in its trailer")?;
        let mac = match (r.mode, &r.stream) {
            (Mode::Gcm, None) => {
                let b = engine.block().ok_or("GCM takes a block cipher")?;
                if b.block_size() != 16 || nonce.is_empty() || !(4..=16).contains(&tl) {
                    return Err("GCM takes a 128-bit block cipher, a nonce and a tag of 4 to 16 bytes".into());
                }
                let mut h = Zeroizing::new([0u8; 16]);
                b.encrypt_block(h.as_mut_slice());
                let mut j0 = [0u8; 16];
                if nonce.len() == 12 {
                    j0[..12].copy_from_slice(&nonce);
                    j0[15] = 1;
                } else {
                    let mut g = GHash::new(&(*h).into());
                    g.update_padded(&nonce);
                    g.update_padded(&gcm_lengths(0, nonce.len() as u64));
                    j0 = g.finalize().into();
                }
                Mac::Gcm { h, j0 }
            }
            (Mode::Ccm, None) => {
                let b = engine.block().ok_or("CCM takes a block cipher")?;
                if b.block_size() != 16
                    || !(7..=13).contains(&nonce.len())
                    || !(4..=16).contains(&tl)
                    || !tl.is_multiple_of(2)
                {
                    return Err("CCM takes a 128-bit block cipher, a nonce of 7 to 13 bytes and an even tag of 4 to 16".into());
                }
                let l = 15 - nonce.len();
                let mut a0 = [0u8; 16];
                a0[0] = (l - 1) as u8;
                a0[1..=nonce.len()].copy_from_slice(&nonce);
                Mac::Ccm { a0, l }
            }
            (Mode::Stream, Some(s)) if (1..=16).contains(&tl) => {
                let cipher = match s {
                    StreamSpec::ChaCha20Poly1305 => StreamCipher::ChaCha { rounds: Rounds::R20, counter: 0 },
                    StreamSpec::XChaCha20Poly1305 => StreamCipher::XChaCha20 { counter: 0 },
                    _ => return Err("this stream cipher has no tag".into()),
                };
                let key = Zeroizing::new(engine.stream_key().ok_or("its key was not kept")?.to_vec());
                Mac::Poly { key, cipher }
            }
            _ => return Err("this mode has no tag over a whole data.saf (GCM, CCM, ChaCha20-Poly1305 or XChaCha20-Poly1305 does)".into()),
        };
        Ok(Self {
            engine,
            mac,
            nonce,
            aad,
            tl,
            at,
        })
    }

    /// `data`, the bytes from `pos`, xored with the keystream there (both ways).
    pub(super) fn apply(&self, pos: u64, data: &mut [u8]) -> Result<(), String> {
        let ran = |_| "its keystream does not reach these bytes".to_string();
        match &self.mac {
            Mac::Gcm { j0, .. } => {
                let b = self.engine.block().ok_or("GCM takes a block cipher")?;
                if pos.saturating_add(data.len() as u64) > GCM_MAX {
                    return Err("GCM seals at most 64 GiB".into());
                }
                ctr_apply(b, j0, GCM_CTR, 16 + pos, data).map_err(ran)
            }
            Mac::Ccm { a0, l } => {
                let b = self.engine.block().ok_or("CCM takes a block cipher")?;
                let ctr = Counter {
                    offset: 16 - l,
                    width: *l,
                    big_endian: true,
                };
                ctr_apply(b, a0, ctr, 16 + pos, data).map_err(ran)
            }
            Mac::Poly { key, cipher } => {
                stream::apply(key, &self.nonce, cipher, 64 + pos, data).map_err(ran)
            }
        }
    }

    /// The tag of the `len` stored bytes `read` gives (from their first, in order), made in pieces.
    pub(super) fn tag(
        &self,
        len: u64,
        read: &mut ReadAt<'_>,
    ) -> Result<Zeroizing<Vec<u8>>, String> {
        let mut piece = Zeroizing::new(vec![0u8; PIECE]);
        let mut each = |f: &mut ReadAt<'_>| -> Result<(), String> {
            let mut pos = 0u64;
            while pos < len {
                super::super::budget::not_cancelled()?;
                let n = (len - pos).min(PIECE as u64) as usize;
                read(pos, &mut piece[..n])?;
                f(pos, &mut piece[..n])?;
                pos += n as u64;
            }
            Ok(())
        };
        let full = match &self.mac {
            Mac::Gcm { h, j0 } => {
                let b = self.engine.block().ok_or("GCM takes a block cipher")?;
                if len > GCM_MAX {
                    return Err("GCM seals at most 64 GiB".into());
                }
                let mut g = GHash::new(&(**h).into());
                g.update_padded(&self.aad);
                // Each piece but the last is whole blocks, so padding each pads only the last.
                each(&mut |_, c| {
                    g.update_padded(c);
                    Ok(())
                })?;
                g.update_padded(&gcm_lengths(self.aad.len() as u64, len));
                let s: [u8; 16] = g.finalize().into();
                let mut t = *j0;
                b.encrypt_block(&mut t);
                xor_into(&mut t, &s);
                t.to_vec()
            }
            Mac::Ccm { a0, l } => {
                let b = self.engine.block().ok_or("CCM takes a block cipher")?;
                if *l < 8 && len >> (8 * l) != 0 {
                    return Err("data.saf is longer than its CCM nonce lets it be".into());
                }
                let mut x = [0u8; 16];
                x[0] = (u8::from(!self.aad.is_empty()) << 6)
                    | ((((self.tl - 2) / 2) as u8) << 3)
                    | (*l as u8 - 1);
                x[1..=self.nonce.len()].copy_from_slice(&self.nonce);
                x[16 - l..].copy_from_slice(&len.to_be_bytes()[8 - l..]);
                b.encrypt_block(&mut x);
                let absorb = |data: &[u8], x: &mut [u8; 16]| {
                    for c in data.chunks(16) {
                        xor_into(x, c);
                        b.encrypt_block(x);
                    }
                };
                if !self.aad.is_empty() {
                    let a = self.aad.len() as u64;
                    let mut enc = Zeroizing::new(Vec::with_capacity(self.aad.len() + 10));
                    if a < 0xff00 {
                        enc.extend_from_slice(&(a as u16).to_be_bytes());
                    } else if a <= u64::from(u32::MAX) {
                        enc.extend_from_slice(&[0xff, 0xfe]);
                        enc.extend_from_slice(&(a as u32).to_be_bytes());
                    } else {
                        enc.extend_from_slice(&[0xff, 0xff]);
                        enc.extend_from_slice(&a.to_be_bytes());
                    }
                    enc.extend_from_slice(&self.aad);
                    absorb(&enc, &mut x);
                }
                // CBC-MAC over the plain bytes: each piece opened first (pieces are whole blocks but the last).
                each(&mut |pos, c| {
                    self.apply(pos, c)?;
                    absorb(c, &mut x);
                    Ok(())
                })?;
                let ctr = Counter {
                    offset: 16 - l,
                    width: *l,
                    big_endian: true,
                };
                ctr_apply(b, a0, ctr, 0, &mut x)
                    .map_err(|_| "its tag does not encrypt".to_string())?;
                x.to_vec()
            }
            Mac::Poly { key, cipher } => {
                let mut otk = Zeroizing::new([0u8; 32]);
                stream::apply(key, &self.nonce, cipher, 0, otk.as_mut_slice())
                    .map_err(|_| "its one-time key was not made".to_string())?;
                let mut p = Poly1305::new(&(*otk).into());
                p.update_padded(&self.aad);
                each(&mut |_, c| {
                    p.update_padded(c);
                    Ok(())
                })?;
                let mut lens = [0u8; 16];
                lens[..8].copy_from_slice(&(self.aad.len() as u64).to_le_bytes());
                lens[8..].copy_from_slice(&len.to_le_bytes());
                p.update_padded(&lens);
                let t: [u8; 16] = p.finalize().into();
                t.to_vec()
            }
        };
        Ok(Zeroizing::new(full[..self.tl].to_vec()))
    }

    /// Its tag's length.
    pub(super) fn tag_len(&self) -> usize {
        self.tl
    }
}

/// Whether two tags are equal, in time that does not depend on where they differ.
pub(super) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}
