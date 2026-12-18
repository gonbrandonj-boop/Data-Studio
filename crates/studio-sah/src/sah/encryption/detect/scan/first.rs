//! The block modes' first blocks at every data start, under each IV source: [`Scan::mode`] and [`Scan::sweep`].

use studio_crypt::block::Block;

use super::super::modes::{self, ModeId};
use super::super::probe;
use super::super::probe::Start;
use super::super::space::{CounterKind, NonceSource};
use super::{Found, Heads, IvSrc, KeyCache, LOW64, Scan, Stepped, c16};

/// A cached 16-byte block at a start, little-endian (none past the file's end).
type Block16 = Option<u128>;

/// An IV of up to 32 bytes, the rest zero.
type Iv32 = [u8; 32];

impl Scan<'_, '_, '_, '_> {
    /// Mode `mode` with each IV source: the first block from `decs` where the mode decrypts it, else a keystream.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mode(
        &mut self,
        b: &dyn Block,
        mode: ModeId,
        nl: usize,
        decs: &[Option<Vec<u8>>],
        dec_heads: &Heads,
        fast: Option<&modes::Fast>,
        cache: &KeyCache,
    ) {
        let f = self.plan.file;
        let plan = self.plan;
        let bs = b.block_size();
        let starts = &plan.starts;
        let more = |iv: &[u8], d: usize, n: usize| modes::prefix(mode, b, iv, None, f.get(d..)?, n);
        let first_block_plain = matches!(
            mode,
            ModeId::Ecb | ModeId::Cbc | ModeId::CbcCts | ModeId::Pcbc
        );
        // Sources that do not move with the data start: one keystream (or IV) tested at every start.
        let mut fixed: Vec<(IvSrc, Vec<u8>, bool)> = self
            .fixed_ivs(nl, self.kl)
            .into_iter()
            .map(|(s, v)| (s, v, false))
            .collect();
        // Modes whose first block needs a decryption per start take an IV from the end in a deep search only.
        if plan.deep || !matches!(mode, ModeId::Ige | ModeId::Ocb | ModeId::Cfb8) {
            let tl = self.tag_max(mode);
            fixed.extend(self.end_ivs(nl, tl).into_iter().map(|(s, v)| (s, v, true)));
        }
        for (src, base, at_end) in fixed {
            let quick_end = at_end && !plan.deep;
            let acc = match quick_end {
                true => &plan.acc_strong,
                false => &plan.acc,
            };
            let steps: &[Option<Stepped>] = match mode.aead() && (plan.deep || !at_end) {
                true => &plan.steps,
                false => &plan.steps[..1],
            };
            // A step that makes an IV made already (adding and xoring 1 often agree) finds the same starts: the hits
            // of the first are copied, in their order, with this step. (IV, its hits' range in `out`.)
            let mut made: Vec<(Vec<u8>, std::ops::Range<usize>)> = Vec::new();
            let mut open: Option<(Vec<u8>, usize)> = None;
            for &step in steps {
                let iv = match step {
                    Some(s) if nl >= 8 && src != IvSrc::None => match s.apply(&base) {
                        Some(iv) => iv,
                        None => continue,
                    },
                    Some(_) => continue,
                    None => base.clone(),
                };
                if let Some((v, from)) = open.take() {
                    made.push((v, from..self.out.len()));
                }
                if let Some((_, r)) = made.iter().find(|(v, _)| *v == iv) {
                    let at = self.out.len();
                    self.out.extend_from_within(r.clone());
                    self.out[at..].iter_mut().for_each(|h| h.step = step);
                    continue;
                }
                open = Some((iv.clone(), self.out.len()));
                // A keystream mode's first block does not depend on the data: made once.
                let ks: Option<[u8; probe::QUICK]> = match mode.decrypts() || mode == ModeId::Cfb8 {
                    true => None,
                    false => {
                        let shortcut = fast
                            .and_then(|fa| modes::first_block(mode, b, fa, &iv, &[0; 16], None));
                        match shortcut.or_else(|| {
                            modes::prefix(mode, b, &iv, None, &[0u8; probe::QUICK], probe::QUICK)?
                                .try_into()
                                .ok()
                        }) {
                            Some(k) => Some(k),
                            None => continue,
                        }
                    }
                };
                let push = |s: &mut Self, d: usize, st: Start| {
                    s.push(
                        Found {
                            mode,
                            nl,
                            iv: src,
                            step,
                            tag_at: None,
                        },
                        d,
                        st,
                    )
                };
                // Strong patterns only: one lookup finds the starts, for a keystream or a decrypted first block.
                let only: Option<Vec<usize>> = match (&ks, quick_end) {
                    (Some(ks), true) => Some(plan.heads.find(ks, &plan.patterns)),
                    (None, true) if first_block_plain => {
                        let mask: Vec<u8> = iv
                            .iter()
                            .copied()
                            .chain(std::iter::repeat(0))
                            .take(3)
                            .collect();
                        Some(dec_heads.find(&mask, &plan.patterns))
                    }
                    _ => None,
                };
                // The hot paths: every start, the first 16 plain bytes a xor of cached blocks.
                if only.is_none() {
                    let xs: Option<(&[Option<u128>], u128)> = match &ks {
                        // A 64-bit block's CFB: its second block's keystream is the first data block encrypted.
                        Some(ks) if mode == ModeId::Cfb128 && bs == 8 => {
                            Some((cache.cfb16(b, f, starts), u128::from_le_bytes(*ks) & LOW64))
                        }
                        Some(_) if mode == ModeId::Cfb128 && bs < probe::QUICK => None,
                        Some(ks) => Some((&plan.cblk, u128::from_le_bytes(*ks))),
                        None if first_block_plain => cache.plain16(mode, bs, &iv),
                        None => None,
                    };
                    if let Some((blocks, x)) = xs {
                        for (k, c) in blocks.iter().enumerate() {
                            let Some(c) = c else { continue };
                            if let Some(st) = self.test128(c ^ x, acc, |n| more(&iv, starts[k], n))
                            {
                                push(self, starts[k], st);
                            }
                        }
                        continue;
                    }
                }
                let ks_list: Vec<usize> = match only {
                    Some(v) => v,
                    None => (0..starts.len()).collect(),
                };
                // CFB over a short block feeds its first cipher block into the second: its keystream holds for the
                // first block only, so each start's plain bytes are made whole.
                if ks.is_some() && mode == ModeId::Cfb128 && bs < probe::QUICK {
                    for k in ks_list {
                        let d = starts[k];
                        let Some(p) = f
                            .get(d..)
                            .and_then(|c| modes::prefix(mode, b, &iv, None, c, probe::QUICK))
                            .and_then(|p| <[u8; 16]>::try_from(p).ok())
                        else {
                            continue;
                        };
                        if let Some(st) =
                            self.test128(u128::from_le_bytes(p), acc, |n| more(&iv, d, n))
                        {
                            push(self, d, st);
                        }
                    }
                    continue;
                }
                if let Some(ks) = &ks {
                    let ks = u128::from_le_bytes(*ks);
                    for k in ks_list {
                        let Some(c) = plan.cblk.get(k).copied().flatten() else {
                            continue;
                        };
                        if let Some(st) = self.test128(c ^ ks, acc, |n| more(&iv, starts[k], n)) {
                            push(self, starts[k], st);
                        }
                    }
                    continue;
                }
                // What the first block takes that is the same at every start: OCB's offset, CFB-8's first keystream byte.
                let cfb8_e0 = (mode == ModeId::Cfb8 && iv.len() == bs && bs <= 16).then(|| {
                    let mut x = [0u8; 16];
                    x[..bs].copy_from_slice(&iv);
                    b.encrypt_block(&mut x[..bs]);
                    x[0]
                });
                let ocb_off = fast
                    .filter(|_| mode == ModeId::Ocb)
                    .and_then(|fa| modes::ocb_offset1(b, fa, &iv));
                for k in ks_list {
                    let d = starts[k];
                    let Some(c) = f.get(d..d + probe::QUICK) else {
                        continue;
                    };
                    let mut plain = [0u8; probe::QUICK];
                    match (ocb_off, c16(c)) {
                        _ if mode == ModeId::Cfb8 => {
                            match modes::cfb8_head(b, &iv, c, acc, cfb8_e0) {
                                Some(p) => plain = p,
                                None => continue,
                            }
                        }
                        (Some(off), Some(cb)) if mode == ModeId::Ocb => {
                            plain = modes::ocb_first(b, &off, &cb);
                        }
                        _ if first_block_plain => {
                            let Some(Some(dec)) = decs.get(k) else {
                                continue;
                            };
                            let head = dec
                                .iter()
                                .zip(iv.iter().chain(std::iter::repeat(&0)))
                                .map(|(a, b)| a ^ b);
                            plain.iter_mut().zip(head).for_each(|(p, v)| *p = v);
                            if bs < probe::QUICK {
                                // A short block: the first test needs two of them.
                                if !acc.first2_ok(u16::from_le_bytes([plain[0], plain[1]])) {
                                    continue;
                                }
                                match modes::prefix(mode, b, &iv, None, &f[d..], probe::QUICK) {
                                    Some(p) => plain.copy_from_slice(&p),
                                    None => continue,
                                }
                            }
                        }
                        // A 64-bit block's IGE: its first block alone tells most starts apart.
                        _ if mode == ModeId::Ige && bs == 8 => {
                            let Some(p0) = modes::ige_first8(b, &iv, c) else {
                                continue;
                            };
                            if !acc.first2_ok(u16::from_le_bytes([p0[0], p0[1]])) {
                                continue;
                            }
                            match modes::prefix(mode, b, &iv, None, &f[d..], probe::QUICK) {
                                Some(p) => plain.copy_from_slice(&p),
                                None => continue,
                            }
                        }
                        _ if fast.is_some() => {
                            let shortcut = fast
                                .zip(c16(c))
                                .and_then(|(fa, c)| modes::first_block(mode, b, fa, &iv, &c, None));
                            match shortcut {
                                Some(p) => plain.copy_from_slice(&p),
                                None => {
                                    match modes::prefix(mode, b, &iv, None, &f[d..], probe::QUICK) {
                                        Some(p) => plain.copy_from_slice(&p),
                                        None => continue,
                                    }
                                }
                            }
                        }
                        _ => match modes::prefix(mode, b, &iv, None, &f[d..], probe::QUICK) {
                            Some(p) => plain.copy_from_slice(&p),
                            None => continue,
                        },
                    }
                    if let Some(st) =
                        self.test128(u128::from_le_bytes(plain), acc, |n| more(&iv, d, n))
                    {
                        push(self, d, st);
                    }
                }
            }
        }
        // The IV right before the data (or a chunk's own nonce there).
        if nl == 0 || !self.plan.src(NonceSource::AfterHeader) {
            return;
        }
        let acc = &plan.acc;
        let steps: &[Option<Stepped>] = if plan.deep { &plan.steps } else { &[None] };
        let mut memo = Vec::new();
        for &step in steps {
            // The hot paths, unstepped: a block cipher of 16 bytes, the first plain block a xor of cached blocks.
            let short: Vec<Block16>;
            let mut cached: Option<(&[Block16], &[Block16])> =
                match (step, mode, bs == 16 && nl == 16) {
                    (None, ModeId::Cbc | ModeId::CbcCts | ModeId::Pcbc, true) => {
                        Some((&cache.dec16, &plan.prev))
                    }
                    (
                        None,
                        ModeId::Ofb | ModeId::Cfb128 | ModeId::Ctr(CounterKind::Be128),
                        true,
                    ) => Some((&plan.cblk, cache.enc_prev(b, &plan.prev))),
                    _ => None,
                };
            // A 64-bit block's: the 8 bytes before each start as the IV, xored into the cached CBC, PCBC or CFB bytes.
            if step.is_none() && bs == 8 && nl == 8 {
                let xs = match mode {
                    ModeId::Cfb128 => Some(cache.cfb16(b, f, starts)),
                    ModeId::Cbc | ModeId::CbcCts | ModeId::Pcbc => {
                        cache.plain16(mode, bs, &[]).map(|(xs, _)| xs)
                    }
                    _ => None,
                };
                if let Some(xs) = xs {
                    short = starts
                        .iter()
                        .map(|&d| {
                            let mut iv: [u8; 8] = f.get(d.checked_sub(8)?..d)?.try_into().ok()?;
                            if mode == ModeId::Cfb128 {
                                b.encrypt_block(&mut iv);
                            }
                            let lo = u128::from(u64::from_le_bytes(iv));
                            Some(match mode {
                                ModeId::Pcbc => lo | lo << 64,
                                _ => lo,
                            })
                        })
                        .collect();
                    cached = Some((xs, &short));
                }
            }
            if let Some((xs, ys)) = cached {
                for (k, (x, y)) in xs.iter().zip(ys).enumerate() {
                    let (Some(x), Some(y)) = (x, y) else { continue };
                    let d = starts[k];
                    if let Some(st) = self.test128(x ^ y, acc, |n| more(f.get(d - nl..d)?, d, n)) {
                        self.push(
                            Found {
                                mode,
                                nl,
                                iv: IvSrc::At { at: d - nl },
                                step,
                                tag_at: None,
                            },
                            d,
                            st,
                        );
                    }
                }
                continue;
            }
            // The first block alone, without allocating, where the mode has a shortcut; CFB-8's first byte first.
            let first = |s: &Self, k: usize, d: usize, iv: &[u8], data: &[u8]| -> Option<Start> {
                let dec = decs.get(k).and_then(|d| d.as_deref()).and_then(c16);
                let quick: Option<[u8; 16]> = match (fast, c16(data)) {
                    _ if mode == ModeId::Cfb8 => Some(modes::cfb8_head(b, iv, data, acc, None)?),
                    (Some(fa), Some(c)) => modes::first_block(mode, b, fa, iv, &c, dec.as_ref()),
                    _ => None,
                };
                let plain = quick.or_else(|| {
                    modes::prefix(mode, b, iv, None, data, probe::QUICK)?
                        .try_into()
                        .ok()
                })?;
                s.test128(u128::from_le_bytes(plain), acc, |n| more(iv, d, n))
            };
            // A step that makes the IV an earlier step made at this start (adding and xoring 1 often agree) has its
            // answer. (IV, answer) per start, for each step done.
            let mut mine: Vec<Option<(Iv32, Option<Start>)>> = vec![None; starts.len()];
            for (k, &d) in starts.iter().enumerate() {
                let (Some(iv), Some(data)) = (
                    d.checked_sub(nl)
                        .and_then(|a| f.get(a..d))
                        .filter(|v| v.len() <= 32),
                    f.get(d..),
                ) else {
                    continue;
                };
                // The IV on the stack: a step's is made for every start.
                let mut buf: Iv32 = [0; 32];
                buf[..nl].copy_from_slice(iv);
                if let Some(s) = step
                    && s.apply_in(&mut buf[..nl]).is_none()
                {
                    continue;
                }
                let iv = &buf[..nl];
                let known = memo
                    .iter()
                    .find_map(|m: &Vec<Option<(Iv32, Option<Start>)>>| {
                        m.get(k)?
                            .as_ref()
                            .filter(|(v, _)| *v == buf)
                            .map(|(_, r)| *r)
                    });
                let r = match known {
                    Some(r) => r,
                    None => first(self, k, d, iv, data),
                };
                if let Some(st) = r {
                    self.push(
                        Found {
                            mode,
                            nl,
                            iv: IvSrc::At { at: d - nl },
                            step,
                            tag_at: None,
                        },
                        d,
                        st,
                    );
                }
                if step.is_some() {
                    mine[k] = Some((buf, r));
                }
            }
            if step.is_some() {
                memo.push(mine);
            }
        }
    }

    /// Each start's first bytes under keystream `ks` tested (a nonce or tag at the end, in a quick search: the strong
    /// patterns only, found in one lookup), and those that pass kept as hits of `what`.
    pub(super) fn sweep(
        &mut self,
        ks: &[u8],
        at_end: bool,
        what: Found,
        more: &dyn Fn(usize, usize) -> Option<Vec<u8>>,
    ) {
        let plan = self.plan;
        let quick_end = at_end && !plan.deep;
        let Some(ks) = ks
            .get(..probe::QUICK)
            .and_then(|k| <[u8; 16]>::try_from(k).ok())
            .map(u128::from_le_bytes)
        else {
            return;
        };
        let acc = if quick_end {
            &plan.acc_strong
        } else {
            &plan.acc
        };
        let test = |s: &mut Self, k: usize| {
            let (Some(Some(c)), Some(&d)) = (plan.cblk.get(k), plan.starts.get(k)) else {
                return;
            };
            if let Some(st) = s.test128(c ^ ks, acc, |n| more(d, n)) {
                s.push(what, d, st);
            }
        };
        match quick_end {
            true => {
                for k in plan.heads.find(&ks.to_le_bytes(), &plan.patterns) {
                    test(self, k);
                }
            }
            false => (0..plan.starts.len()).for_each(|k| test(self, k)),
        }
    }
}
