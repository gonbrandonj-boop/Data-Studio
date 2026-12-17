//! PCBC and IGE over a whole data.saf: each block opens from the plain and the stored block before it, so no piece
//! opens from the disk alone. A read runs from the chain state kept every [`MARK`] bytes (made once, as far as reads
//! reach) or from where the last read ended; a save writes data.saf anew ([`super::Level::anew`]), the state carried
//! from piece to piece.

use std::sync::Mutex;

use zeroize::Zeroizing;

use super::super::engine::Engine;
use super::chunk::MAX_MARKS;
use super::{Levels, PIECE, Store};

type Secret = Zeroizing<Vec<u8>>;

/// How many bytes lie between two kept states.
const MARK: u64 = PIECE as u64;

/// A PCBC or IGE cipher's chain: its IV (PCBC's block; IGE's two, the stored block then the plain block before the
/// first) and the states kept.
pub(super) struct Carry {
    pub(super) engine: Engine,
    iv: Secret,
    ige: bool,
    marks: Mutex<Vec<Secret>>,
    last: Mutex<Option<(u64, Secret)>>,
}

fn lost() -> String {
    "its chain states were lost".into()
}

impl Carry {
    pub(super) fn new(engine: Engine, iv: Vec<u8>, ige: bool) -> Self {
        let iv = Zeroizing::new(iv);
        Self {
            engine,
            marks: Mutex::new(vec![iv.clone()]),
            iv,
            ige,
            last: Mutex::new(None),
        }
    }

    pub(super) fn iv(&self) -> &[u8] {
        &self.iv
    }

    /// The state after the last block of `plain` and `stored` (whole blocks, as long as each other); `state` when
    /// they are empty. PCBC: their xor; IGE: the stored block then the plain one.
    fn after(&self, state: &[u8], plain: &[u8], stored: &[u8]) -> Secret {
        let bs = self.engine.block_size();
        if plain.len() < bs || stored.len() != plain.len() {
            return Zeroizing::new(state.to_vec());
        }
        let (p, c) = (&plain[plain.len() - bs..], &stored[stored.len() - bs..]);
        Zeroizing::new(match self.ige {
            true => [c, p].concat(),
            false => p.iter().zip(c).map(|(a, b)| a ^ b).collect(),
        })
    }

    /// `stored` (whole blocks) opened from `state`: its plain bytes and the state after them.
    pub(super) fn open(&self, state: &[u8], stored: &[u8]) -> Result<(Secret, Secret), String> {
        let plain = Zeroizing::new(
            self.engine
                .crypt(state, stored, 0, false)
                .ok_or("it does not decrypt these bytes")?,
        );
        let next = self.after(state, &plain, stored);
        Ok((plain, next))
    }

    /// `plain` (whole blocks) sealed from `state`: its stored bytes and the state after them.
    pub(super) fn seal(&self, state: &[u8], plain: &[u8]) -> Result<(Vec<u8>, Secret), String> {
        let stored = self
            .engine
            .crypt(state, plain, 0, true)
            .ok_or("it does not encrypt these bytes")?;
        let next = self.after(state, plain, &stored);
        Ok((stored, next))
    }

    /// Where a read ended, and the state there.
    pub(super) fn remember(&self, at: u64, state: Secret) {
        if let Ok(mut last) = self.last.lock() {
            *last = Some((at, state));
        }
    }
}

impl Levels {
    /// The chain state at `a` (a whole block) of carried level `k`.
    pub(super) fn carried_at(
        &self,
        k: usize,
        raw: &dyn Store,
        c: &Carry,
        a: u64,
    ) -> Result<Secret, String> {
        let mark = ((a / MARK) as usize).min(MAX_MARKS - 1);
        let (mut from, mut state) = {
            let mut marks = c.marks.lock().map_err(|_| lost())?;
            while marks.len() <= mark {
                let i = marks.len() - 1;
                let next = self.carry_on(k, raw, c, marks[i].clone(), i as u64 * MARK, MARK)?;
                marks.push(next);
            }
            (mark as u64 * MARK, marks[mark].clone())
        };
        let last = c.last.lock().map_err(|_| lost())?.clone();
        if let Some((at, s)) = last
            && (from..=a).contains(&at)
        {
            (from, state) = (at, s);
        }
        self.carry_on(k, raw, c, state, from, a - from)
    }

    /// `state` carried over `n` stored bytes (whole blocks) from `from` of carried level `k`.
    fn carry_on(
        &self,
        k: usize,
        raw: &dyn Store,
        c: &Carry,
        mut state: Secret,
        from: u64,
        n: u64,
    ) -> Result<Secret, String> {
        let head = self.0[k - 1].head;
        let mut at = from;
        while at < from + n {
            super::super::budget::not_cancelled()?;
            let take = (from + n - at).min(MARK);
            let mut stored = Zeroizing::new(vec![0u8; take as usize]);
            self.read(k - 1, raw, head + at, &mut stored)?;
            state = c.open(&state, &stored)?.1;
            at += take;
        }
        Ok(state)
    }
}
