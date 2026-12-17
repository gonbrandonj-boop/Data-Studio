//! A whole data.saf whose cipher is padded or keeps a trailer (its IV, a salt): read from any byte as the others are,
//! its plain length from its last block's padding; never appended to in place (the padding and trailer would be
//! written over), but written anew from its start: each level holds the bytes past its last whole unit until the end,
//! then pads them and writes its trailer ([`Levels::seal_flush`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use studio_crypt::pad;
use zeroize::Zeroizing;

use super::{Kind, Level, Levels, PIECE, Store};

/// Why a padded or trailer cipher is not written in place.
pub(super) const ANEW: &str = "a padded or trailer cipher over the whole data.saf is written anew by each save, not \
                               appended to";

/// What a level holds while a new data.saf is written from its start.
pub(super) struct Sealing {
    /// The bytes past its last whole unit.
    held: Mutex<Zeroizing<Vec<u8>>>,
    /// Its bytes passed on, in whole units.
    written: AtomicU64,
    /// A chained mode's last ciphertext block (its IV at first).
    chain: Mutex<Option<Vec<u8>>>,
    /// Its trailer, written after its bytes.
    trailer: Vec<u8>,
    /// For the stored length it was read at, how many of its bytes are plain (`None`: its padding does not check).
    padded: Mutex<Option<(u64, Option<u64>)>>,
}

impl Sealing {
    pub(super) fn new(trailer: &[u8]) -> Self {
        Self {
            held: Mutex::new(Zeroizing::new(Vec::new())),
            written: AtomicU64::new(0),
            chain: Mutex::new(None),
            trailer: trailer.to_vec(),
            padded: Mutex::new(None),
        }
    }
}

fn lost() -> String {
    "its held bytes were lost".into()
}

impl Levels {
    /// The plain bytes of a padded level (number `i`) of `d` stored bytes (whole units): its last block unpadded.
    pub(super) fn padded_len(&self, i: usize, raw: &dyn Store, d: u64) -> u64 {
        self.pad_of(i, raw, d).unwrap_or(d)
    }

    /// How many of the `d` bytes of padded level `i` are plain; `None` when its last block's padding does not check.
    fn pad_of(&self, i: usize, raw: &dyn Store, d: u64) -> Option<u64> {
        let l = &self.0[i];
        let known = l
            .seal
            .padded
            .lock()
            .ok()
            .and_then(|p| p.filter(|p| p.0 == d));
        if let Some((_, n)) = known {
            return n;
        }
        let unit = l.unit();
        // Nothing after its header: an empty data.saf no save has written to yet.
        if d == 0 {
            return Some(0);
        }
        let n = (d >= unit)
            .then(|| self.unit_plain(i + 1, raw, d - unit).ok())
            .flatten()
            .and_then(|last| {
                let p = l.pad?;
                pad::unpad_len(&last, unit as usize, p).ok()
            })
            .map(|kept| d - unit + kept as u64);
        // An unread block (cancelled, an I/O error) is not kept: only padding that was read and does not check is.
        if let Ok(mut p) = l.seal.padded.lock() {
            *p = Some((d, n));
        }
        n
    }

    /// Refused when a padded level's last block does not unpad: not its key, or the file was changed.
    pub(super) fn check_padding(&self, raw: &dyn Store) -> Result<(), String> {
        let mut n = raw.len();
        for (i, l) in self.0.iter().enumerate() {
            let d = n.saturating_sub(l.head + l.tail);
            let d = d - d % l.unit();
            n = match l.pad {
                Some(_) => self.pad_of(i, raw, d).ok_or(
                    "its padding does not check: data.saf is not sealed with this key, or it was changed",
                )?,
                None => self.len(i + 1, raw),
            };
        }
        Ok(())
    }

    /// The unit at `a` of what the first `k` layers open to, read without their length (it may be the last).
    fn unit_plain(&self, k: usize, raw: &dyn Store, a: u64) -> Result<Zeroizing<Vec<u8>>, String> {
        let level = &self.0[k - 1];
        let mut block = Zeroizing::new(vec![0u8; level.unit() as usize]);
        self.read(k - 1, raw, level.head + a, &mut block)?;
        match &level.kind {
            Kind::Pure(op) => op.apply(a, &mut block, false)?,
            Kind::Chained { engine, .. } => {
                let prev = self.before(k, raw, a)?;
                let out = engine
                    .crypt(&prev, &block, 0, false)
                    .ok_or("it does not decrypt these bytes")?;
                block.copy_from_slice(&out);
            }
            Kind::Chunked(_) => return Err("chunks are read by themselves".into()),
            Kind::Whole(w) => w.read(a, &mut block)?,
            Kind::Carried(c) => {
                let state = self.carried_at(k, raw, c, a)?;
                let plain = c.open(&state, &block)?.0;
                block.copy_from_slice(&plain);
            }
            Kind::ByteChain { key, add, .. } => {
                let prev = self.byte_before(k, raw, a)?;
                super::byte_chain(key, *add, a, prev, &mut block, false)?;
            }
        }
        Ok(block)
    }

    /// In a new data.saf: `data` at `pos` (its end) of what the first `k` layers open to, whole units passed on.
    pub(super) fn seal_write(
        &self,
        k: usize,
        raw: &dyn Store,
        pos: u64,
        data: &[u8],
    ) -> Result<(), String> {
        let level = &self.0[k - 1];
        if let Kind::Whole(w) = &level.kind {
            return w.append(pos, data);
        }
        let unit = level.unit() as usize;
        let mut held = level.seal.held.lock().map_err(|_| lost())?;
        let mut at = level.seal.written.load(Ordering::Acquire);
        if pos != at + held.len() as u64 {
            return Err("a new data.saf is written in order, from its start".into());
        }
        let mut rest = data;
        while !rest.is_empty() {
            super::super::budget::not_cancelled()?;
            if held.is_empty() && rest.len() >= unit {
                let n = rest.len().min(PIECE.max(unit));
                let n = n - n % unit;
                self.forward(k, raw, level, at, &rest[..n])?;
                at += n as u64;
                rest = &rest[n..];
                continue;
            }
            let take = (unit - held.len()).min(rest.len());
            held.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if held.len() == unit {
                self.forward(k, raw, level, at, &held)?;
                at += unit as u64;
                held.clear();
            }
        }
        level.seal.written.store(at, Ordering::Release);
        Ok(())
    }

    /// Whole units `plain` at `at` of level `k`'s plain bytes encrypted and written after its bytes so far.
    fn forward(
        &self,
        k: usize,
        raw: &dyn Store,
        level: &Level,
        at: u64,
        plain: &[u8],
    ) -> Result<(), String> {
        let mut piece = Zeroizing::new(plain.to_vec());
        match &level.kind {
            Kind::Pure(op) => op.apply(at, &mut piece, true)?,
            Kind::Chained { engine, iv, .. } => {
                let mut chain = level.seal.chain.lock().map_err(|_| lost())?;
                let prev = chain.get_or_insert_with(|| iv.clone());
                let out = engine
                    .crypt(prev, &piece, 0, true)
                    .ok_or("it does not encrypt these bytes")?;
                let bs = engine.block_size();
                let joined = [&prev[..], &out[..]].concat();
                *prev = joined[joined.len() - bs..].to_vec();
                piece.copy_from_slice(&out);
            }
            Kind::Chunked(_) | Kind::Whole(_) => {
                return Err("chunks and scripts are written by themselves".into());
            }
            Kind::Carried(c) => {
                let mut chain = level.seal.chain.lock().map_err(|_| lost())?;
                let prev = chain.get_or_insert_with(|| c.iv().to_vec());
                let (out, next) = c.seal(prev, &piece)?;
                *prev = next.to_vec();
                piece.copy_from_slice(&out);
            }
            Kind::ByteChain { key, add, seed } => {
                if !piece.is_empty() {
                    let mut chain = level.seal.chain.lock().map_err(|_| lost())?;
                    let prev = chain.get_or_insert_with(|| vec![*seed]);
                    super::byte_chain(key, *add, at, prev[0], &mut piece, true)?;
                    *prev = vec![piece[piece.len() - 1]];
                }
            }
        }
        self.write(k - 1, raw, level.head + at, &piece)
    }

    /// The end of a new data.saf: from the innermost level out, its held bytes padded (or filled with zeros to a whole
    /// unit) and passed on, then its trailer.
    pub(super) fn seal_flush(&self, raw: &dyn Store) -> Result<(), String> {
        for k in (1..=self.0.len()).rev() {
            let level = &self.0[k - 1];
            if let Kind::Whole(w) = &level.kind {
                // All its new bytes through the layer at once, given on in order.
                w.seal(&mut |pos, piece| self.write(k - 1, raw, level.head + pos, piece))?;
                continue;
            }
            let held = std::mem::take(&mut *level.seal.held.lock().map_err(|_| lost())?);
            let at = level.seal.written.load(Ordering::Acquire);
            let unit = level.unit() as usize;
            let last = match level.pad {
                Some(p) => Zeroizing::new(
                    pad::pad(&held, unit, p, &mut |b: &mut [u8]| {
                        // ISO 10126's random bytes: zeros if the system gives none (they are never read).
                        let _ = super::super::cipher::fill_random(b);
                    })
                    .map_err(|e| e.to_string())?,
                ),
                None if held.is_empty() => held,
                None => {
                    let mut z = held;
                    let n = z.len().div_ceil(unit) * unit;
                    z.resize(n, 0);
                    z
                }
            };
            if !last.is_empty() {
                self.forward(k, raw, level, at, &last)?;
            }
            let end = at + last.len() as u64;
            level.seal.written.store(end, Ordering::Release);
            let mut trailer = Zeroizing::new(level.seal.trailer.clone());
            // An AEAD with one tag: made by a pass over the bytes just written (it is the outermost layer, so they are
            // on the disk), put in its trailer.
            if let Kind::Pure(super::Pure::Tagged(t)) = &level.kind {
                let made = t.tag(end, &mut |pos, buf| {
                    self.read(k - 1, raw, level.head + pos, buf)
                })?;
                trailer
                    .get_mut(t.at..t.at + made.len())
                    .ok_or("its tag does not fit its trailer")?
                    .copy_from_slice(&made);
            }
            if !trailer.is_empty() {
                self.write(k - 1, raw, level.head + end, &trailer)?;
            }
        }
        Ok(())
    }
}
