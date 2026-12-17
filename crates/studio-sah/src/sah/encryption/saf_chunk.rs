//! The levels of a whole data.saf that are not one byte for one: chunked AEAD (each chunk sealed by itself, its nonce
//! stored or stepped from the file's, its tag before or after it), and OFB's keystream read from checkpoints.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use zeroize::Zeroizing;

use super::super::engine::Engine;
use super::super::frame::step_iv;
use super::super::layers::{Combine, Gen};
use super::super::recipe::{Chunk, MAX_CHUNK, Recipe, Step, Tags};
use super::PIECE;

/// A chunked AEAD cipher over a whole data.saf: chunk `c` (numbered from 0, its nonce from `first + c`) holds `p` plain
/// bytes, stored in `nl + tl + p` (its nonce when stored, its tag before or after its data). The last chunk may be
/// shorter; one the studio writes never is (its plain bytes are filled with zeros, so no chunk is sealed twice).
pub(super) struct Chunked {
    engine: Engine,
    /// The file's nonce, each chunk's stepped from it (none when each chunk stores its own).
    base: Vec<u8>,
    chunk: Chunk,
    nl: u64,
    tl: u64,
    p: u64,
    /// Plain bytes written but not yet a whole chunk: sealed when the chunk fills, or by [`super::SafCrypt::flush`].
    pub(super) pending: Mutex<Zeroizing<Vec<u8>>>,
    /// For the stored length it was checked at, whether a short last chunk checks by its tag (M1: one that does not
    /// is what a killed save left, and is not read).
    pub(super) tail: Mutex<Option<(u64, bool)>>,
    /// How many chunk numbers were sealed before (bytes of them on the disk when opened, or sealed since).
    sealed: AtomicU64,
    /// A chunk number sealed before was sealed again under its stepped nonce ([`NONCE_REUSE`]).
    reused: AtomicBool,
}

/// What a save says when it seals a chunk number again under the nonce the format steps to it: the bytes cut back
/// from a failed or killed save had that nonce too, and anyone who kept them can learn from the two.
pub const NONCE_REUSE: &str = "a chunk of data.saf was sealed again under the nonce its format gives that chunk's \
                               number (an earlier save was cut back): anyone who kept the earlier bytes can compare \
                               the two; its format's nonce was kept";

/// Why a chunk does not open, never saying more of its bytes.
fn unchecked(c: u64) -> String {
    format!(
        "chunk {c} of data.saf does not check by its tag: it was changed, or this is not its key (the entries stored \
         in it are not read)"
    )
}

impl Chunked {
    /// `recipe`'s chunks keyed by `engine`, the file's nonce `base`.
    pub(super) fn new(
        recipe: &Recipe,
        chunk: Chunk,
        engine: Engine,
        base: Vec<u8>,
    ) -> Result<Self, String> {
        let tl = recipe.tag_len() as u64;
        let nl = match chunk.nonce {
            Step::Stored => recipe.iv_len() as u64,
            _ => 0,
        };
        let p = chunk.plain_size(tl as usize) as u64;
        if p == 0 || p > MAX_CHUNK as u64 {
            return Err(format!("its chunks hold 1 to {MAX_CHUNK} plain bytes"));
        }
        Ok(Self {
            engine,
            base,
            chunk,
            nl,
            tl,
            p,
            pending: Mutex::new(Zeroizing::new(Vec::new())),
            tail: Mutex::new(None),
            sealed: AtomicU64::new(0),
            reused: AtomicBool::new(false),
        })
    }

    /// A full chunk's stored bytes.
    pub(super) fn stored(&self) -> u64 {
        self.nl + self.tl + self.p
    }

    /// Each chunk's plain bytes.
    pub(super) fn plain(&self) -> u64 {
        self.p
    }

    /// The bytes a chunk's nonce and tag add to its plain bytes.
    pub(super) fn over(&self) -> u64 {
        self.nl + self.tl
    }

    /// The stored bytes of `plain` plain bytes.
    pub(super) fn stored_of(&self, plain: u64) -> u64 {
        let r = plain % self.p;
        (plain / self.p) * self.stored() + if r > 0 { self.nl + self.tl + r } else { 0 }
    }

    /// Chunk `c`'s nonce from the file's.
    fn nonce(&self, c: u64) -> Result<Vec<u8>, String> {
        let n = c.checked_add(self.chunk.first).ok_or("too many chunks")?;
        // A rule's field holds so many numbers: past them a nonce would come round again.
        if let Some(rule) = self.chunk.rule
            && rule.width < 8
            && n >> (8 * rule.width) != 0
        {
            return Err(format!(
                "chunk {c} is past the {} chunks its nonce numbers",
                1u64 << (8 * rule.width)
            ));
        }
        step_iv(&self.base, self.chunk, n).ok_or_else(|| "its chunk nonce does not step".into())
    }

    /// Chunk `c`'s plain bytes from its `stored` bytes; refused when its tag does not check.
    pub(super) fn open(&self, c: u64, stored: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        let (nl, tl) = (self.nl as usize, self.tl as usize);
        if stored.len() < nl + tl {
            return Err(unchecked(c));
        }
        let (nonce, rest) = stored.split_at(nl);
        let (tag, data) = match self.chunk.tags {
            Tags::AfterNonce => {
                let (t, d) = rest.split_at(tl);
                (t, d)
            }
            _ => {
                let (d, t) = rest.split_at(rest.len() - tl);
                (t, d)
            }
        };
        let iv = match nl {
            0 => self.nonce(c)?,
            _ => nonce.to_vec(),
        };
        self.engine
            .open(&iv, &[], data, tag)
            .ok_or_else(|| unchecked(c))
    }

    /// Chunk numbers below `n` held bytes on the disk when it was opened.
    pub(super) fn sealed_before(&self, n: u64) {
        self.sealed.fetch_max(n, Ordering::AcqRel);
    }

    /// Whether a chunk number was sealed again under its stepped nonce.
    pub(super) fn reused(&self) -> bool {
        self.reused.load(Ordering::Acquire)
    }

    /// `plain` sealed as chunk `c`: a new nonce when each chunk stores its own.
    pub(super) fn seal(&self, c: u64, plain: &[u8]) -> Result<Vec<u8>, String> {
        if self.nl == 0 && c < self.sealed.fetch_max(c + 1, Ordering::AcqRel) {
            self.reused.store(true, Ordering::Release);
        }
        let iv = match self.nl {
            0 => self.nonce(c)?,
            n => {
                let mut iv = vec![0u8; n as usize];
                super::super::cipher::fill_random(&mut iv).map_err(|e| e.to_string())?;
                iv
            }
        };
        let (ct, tag) = self
            .engine
            .seal(&iv, &[], plain)
            .ok_or("its chunk does not seal")?;
        let mut out = Vec::with_capacity(self.nl as usize + tag.len() + ct.len());
        if self.nl > 0 {
            out.extend_from_slice(&iv);
        }
        match self.chunk.tags {
            Tags::AfterNonce => {
                out.extend_from_slice(&tag);
                out.extend_from_slice(&ct);
            }
            _ => {
                out.extend_from_slice(&ct);
                out.extend_from_slice(&tag);
            }
        }
        Ok(out)
    }
}

/// Keystream bytes or a keystream state.
type Secret = Zeroizing<Vec<u8>>;

/// OFB's keystream from any byte: its state kept every [`MARK`] bytes, made once as far as a read reaches, so a read
/// runs at most a mark's keystream before its own bytes.
pub(super) struct Ofb {
    engine: Engine,
    bs: u64,
    /// The state at each mark: the IV, then the keystream block that ends each mark's bytes.
    marks: Mutex<Vec<Zeroizing<Vec<u8>>>>,
}

/// How many keystream bytes lie between two kept states.
const MARK: u64 = PIECE as u64;

impl Ofb {
    pub(super) fn new(engine: Engine, iv: Vec<u8>) -> Self {
        let bs = engine.block_size() as u64;
        Self {
            engine,
            bs,
            marks: Mutex::new(vec![Zeroizing::new(iv)]),
        }
    }

    /// `n` keystream bytes from state `state`, and the state after them (`n` whole blocks).
    fn run(&self, state: &[u8], n: u64) -> Result<(Secret, Secret), String> {
        let zeros = vec![0u8; n as usize];
        let ks = Zeroizing::new(
            self.engine
                .crypt(state, &zeros, 0, true)
                .ok_or("its OFB keystream does not run")?,
        );
        let next = match ks.len() {
            0 => Zeroizing::new(state.to_vec()),
            l => Zeroizing::new(ks[l - self.bs as usize..].to_vec()),
        };
        Ok((ks, next))
    }

    /// `data`, the bytes from `pos`, xored with the keystream there.
    pub(super) fn apply(&self, pos: u64, data: &mut [u8]) -> Result<(), String> {
        if data.is_empty() {
            return Ok(());
        }
        let bs = self.bs;
        let mark = (pos / MARK) as usize;
        let state = {
            let mut marks = self
                .marks
                .lock()
                .map_err(|_| "its keystream marks were lost")?;
            while marks.len() <= mark {
                super::super::budget::not_cancelled()?;
                let last = marks
                    .last()
                    .cloned()
                    .ok_or("its keystream marks were lost")?;
                let (_, next) = self.run(&last, MARK)?;
                marks.push(next);
            }
            marks[mark].clone()
        };
        // From the mark to the block `pos` lies in, then over `data`.
        let from = mark as u64 * MARK;
        let a = pos - pos % bs;
        let (_, state) = self.run(&state, a - from)?;
        let end = pos + data.len() as u64;
        let (ks, _) = self.run(&state, end.div_ceil(bs) * bs - a)?;
        let skip = (pos - a) as usize;
        for (d, k) in data.iter_mut().zip(&ks[skip..]) {
            *d ^= k;
        }
        Ok(())
    }
}

/// A random-number generator's state, one output's low byte a keystream byte (as [`studio_crypt::bytewise`] runs it).
#[derive(Clone)]
enum Rng {
    Lcg(studio_crypt::bytewise::Lcg),
    Xorshift(studio_crypt::bytewise::Xorshift32),
    Mt(Box<studio_crypt::bytewise::Mt19937>),
}

impl Rng {
    fn next(&mut self) -> u8 {
        match self {
            Self::Lcg(g) => g.next_byte(),
            Self::Xorshift(g) => g.next_u32() as u8,
            Self::Mt(g) => g.next_u32() as u8,
        }
    }
}

/// A random-number bytewise cipher's keystream from any byte, combined with each byte as
/// [`super::super::layers_bytes`] combines it: its generator kept every [`MARK`] bytes, so a read runs at most a
/// mark's keystream before its own bytes.
pub(super) struct Prng {
    marks: Mutex<Vec<Rng>>,
    combine: Combine,
}

impl Prng {
    pub(super) fn new(generator: Gen, seed: u32, combine: Combine) -> Result<Self, String> {
        use studio_crypt::bytewise::{Lcg, Mt19937, Xorshift32};
        let bad = |e: studio_crypt::CryptError| e.to_string();
        let first = match generator {
            Gen::Lcg { mul, inc, shift } => Rng::Lcg(Lcg::new(mul, inc, seed, shift).map_err(bad)?),
            Gen::Xorshift32 => Rng::Xorshift(Xorshift32::new(seed).map_err(bad)?),
            Gen::Mt19937 => Rng::Mt(Box::new(Mt19937::new(seed))),
        };
        Ok(Self {
            marks: Mutex::new(vec![first]),
            combine,
        })
    }

    /// `data`, the bytes from `pos`, opened or written with the keystream there.
    pub(super) fn apply(&self, pos: u64, data: &mut [u8], encrypt: bool) -> Result<(), String> {
        let mark = (pos / MARK) as usize;
        let mut g = {
            let mut marks = self
                .marks
                .lock()
                .map_err(|_| "its keystream marks were lost")?;
            while marks.len() <= mark {
                super::super::budget::not_cancelled()?;
                let mut g = marks
                    .last()
                    .cloned()
                    .ok_or("its keystream marks were lost")?;
                (0..MARK).for_each(|_| {
                    g.next();
                });
                marks.push(g);
            }
            marks[mark].clone()
        };
        (mark as u64 * MARK..pos).for_each(|_| {
            g.next();
        });
        let add = match (self.combine, encrypt) {
            (Combine::Xor, _) => None,
            (Combine::Add, true) | (Combine::Sub, false) => Some(true),
            (Combine::Add, false) | (Combine::Sub, true) => Some(false),
        };
        for b in data.iter_mut() {
            let k = g.next();
            *b = match add {
                None => *b ^ k,
                Some(true) => b.wrapping_add(k),
                Some(false) => b.wrapping_sub(k),
            };
        }
        Ok(())
    }
}

/// The most states a keystream reader keeps: RC4's (about 260 bytes each) every [`MARK`] bytes up to 16 GiB, about
/// 4 MiB; a read further on runs from the last kept state.
pub(super) const MAX_MARKS: usize = 1 << 14;

type Rc4State = super::super::budget::Rc4;

/// RC4's keystream from any byte: its state (past its drop) kept every [`MARK`] bytes, made once as far as a read
/// reaches, and where the last read ended, so reading on from it runs no keystream before its own bytes.
pub(super) struct Rc4 {
    marks: Mutex<Vec<Rc4State>>,
    last: Mutex<Option<(u64, Rc4State)>>,
}

impl Rc4 {
    pub(super) fn new(first: Rc4State) -> Self {
        Self {
            marks: Mutex::new(vec![first]),
            last: Mutex::new(None),
        }
    }

    /// The state at keystream byte `pos`.
    fn at(&self, pos: u64) -> Result<Rc4State, String> {
        let lost = || "its keystream marks were lost".to_string();
        let mark = ((pos / MARK) as usize).min(MAX_MARKS - 1);
        let (mut from, mut g) = {
            let mut marks = self.marks.lock().map_err(|_| lost())?;
            while marks.len() <= mark {
                super::super::budget::not_cancelled()?;
                let mut g = marks.last().cloned().ok_or_else(lost)?;
                g.skip(MARK);
                marks.push(g);
            }
            (mark as u64 * MARK, marks[mark].clone())
        };
        let last = self.last.lock().map_err(|_| lost())?.clone();
        if let Some((at, s)) = last
            && (from..=pos).contains(&at)
        {
            (from, g) = (at, s);
        }
        let mut left = pos - from;
        while left > 0 {
            super::super::budget::not_cancelled()?;
            let n = left.min(MARK);
            g.skip(n);
            left -= n;
        }
        Ok(g)
    }

    /// `data`, the bytes from `pos`, xored with the keystream there.
    pub(super) fn apply(&self, pos: u64, data: &mut [u8]) -> Result<(), String> {
        let mut g = self.at(pos)?;
        g.run(data);
        if let Ok(mut last) = self.last.lock() {
            *last = Some((pos + data.len() as u64, g));
        }
        Ok(())
    }
}
