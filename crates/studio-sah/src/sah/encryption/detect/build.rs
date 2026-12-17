//! A hit grown into whole recipes ([`RecipeDoc`]s), the likeliest first: where the data ends (a trailer, a tag, a nonce
//! at the end), its padding, its additional data, its chunks and its size field. Each is only a candidate: the engine
//! opens it and the index must read ([`super::solve`]).

use studio_crypt::block::BlockSpec;
use studio_crypt::codec::Codec;
use studio_crypt::pad::Padding;
use studio_crypt::stream::Rounds;

use super::super::doc::{self, RecipeDoc, Role};
use super::super::layers::{CodecName, CodecSpec, Layer};
use super::super::recipe::{
    Aad, Chunk, Iv, Kdf, Mode, NonceOp, NonceRule, Pos, Range, Recipe, SizeCounts, SizeField, Step,
    StreamSpec,
};
use super::super::steps::KeyStep;
use super::keys::{self, ROLE, Reading};
use super::modes::ModeId;
use super::probe::Start;
use super::scan::{Hit, IvSrc, Stepped};
use super::space::{CounterKind, Counts, NonceSource, Op, Space, StreamId, TagAt};

/// What a hit's recipes are made from.
pub(super) struct Ctx<'a> {
    pub space: &'a Space,
    pub readings: &'a [Reading],
    pub file: &'a [u8],
    pub hints: &'a super::hints::Hints,
}

/// A size field's value in `file`: `width` bytes at `at`.
pub(super) fn read_size(file: &[u8], at: usize, width: usize, big_endian: bool) -> Option<usize> {
    let b = file.get(at..at.checked_add(width)?)?;
    if width > 8 {
        return None;
    }
    let mut wide = [0u8; 8];
    let v = if big_endian {
        wide[8 - width..].copy_from_slice(b);
        u64::from_be_bytes(wide)
    } else {
        wide[..width].copy_from_slice(b);
        u64::from_le_bytes(wide)
    };
    usize::try_from(v).ok()
}

/// A hit's cipher layer before its ends are known: the recipe, its key and IV steps.
#[derive(Clone)]
pub(super) struct Base {
    pub recipe: Recipe,
    pub key: Vec<KeyStep>,
    pub iv: Vec<KeyStep>,
}

impl Ctx<'_> {
    fn n(&self) -> usize {
        self.file.len()
    }

    /// The key's length in the derivation: SIV's two halves.
    fn used(&self, hit: &Hit) -> usize {
        match hit.mode {
            ModeId::Siv(_) => 2 * hit.key_len,
            _ => hit.key_len,
        }
    }

    /// The IV or nonce of `src` as the recipe states it, with its IV steps; `None` when the engine cannot state it (a
    /// key-derived nonce longer than a block).
    fn iv(&self, hit: &Hit, src: IvSrc) -> Option<(Iv, Vec<KeyStep>)> {
        Some(match src {
            IvSrc::None | IvSrc::Zero => (Iv::Zero, Vec::new()),
            IvSrc::At { at } if at < hit.d => (
                Iv::At {
                    pos: Pos::start(at),
                },
                Vec::new(),
            ),
            IvSrc::At { at } => (
                Iv::At {
                    pos: Pos::end(self.n().checked_sub(at)?),
                },
                Vec::new(),
            ),
            // A block at least, else the nonce's length (XChaCha's 24, IGE's 32: the engine takes up to MAX_KEY_IV).
            IvSrc::KeyFileTail => (
                Iv::FromKey,
                keys::tail_steps(self.readings, &hit.unit, hit.nonce_len.max(16))?,
            ),
            IvSrc::KdfTail => (
                Iv::FromKey,
                keys::steps(
                    self.space,
                    self.readings,
                    &hit.unit,
                    self.hints,
                    self.used(hit),
                    // Bytes made at their exact length hold the nonce only after the key.
                    match hit.unit.out {
                        0 => hit.nonce_len.max(16),
                        _ => hit.nonce_len,
                    },
                )?,
            ),
        })
    }

    pub fn base(&self, hit: &Hit) -> Option<Base> {
        let c = self.space.ciphers.get(hit.cipher)?;
        let mut r = Recipe {
            kdf: Kdf::Raw,
            header: hit.d,
            ..Recipe::default()
        };
        match (c.block, c.stream) {
            (Some(id), _) => r.cipher = BlockSpec::new(id),
            (_, Some(id)) => {
                r.mode = Mode::Stream;
                r.stream = Some(stream_spec(id, hit.mode == ModeId::Poly1305)?);
            }
            _ => return None,
        }
        let nl = hit.nonce_len;
        match hit.mode {
            ModeId::Ecb => r.mode = Mode::Ecb,
            ModeId::Cbc => r.mode = Mode::Cbc,
            ModeId::CbcCts => r.mode = Mode::CbcCs3,
            ModeId::Pcbc => r.mode = Mode::Pcbc,
            ModeId::Ige => r.mode = Mode::Ige,
            ModeId::Cfb8 => {
                r.mode = Mode::Cfb;
                r.segment = Some(1);
            }
            ModeId::Cfb128 => r.mode = Mode::Cfb,
            ModeId::Ofb => r.mode = Mode::Ofb,
            ModeId::Ctr(k) => {
                r.mode = Mode::Ctr;
                if k != CounterKind::Be128 {
                    r.nonce_len = Some(8);
                    r.counter = super::modes::counter_block(k, &[0; 8], 16).map(|(_, c)| c);
                }
            }
            ModeId::Gcm | ModeId::Ccm | ModeId::Eax | ModeId::Ocb | ModeId::GcmSiv => {
                r.mode = match hit.mode {
                    ModeId::Gcm => Mode::Gcm,
                    ModeId::Ccm => Mode::Ccm,
                    ModeId::Eax => Mode::Eax,
                    ModeId::Ocb => Mode::Ocb,
                    _ => Mode::GcmSiv,
                };
                r.nonce_len = Some(nl);
            }
            ModeId::Siv(_) => {
                r.mode = Mode::Siv;
                r.nonce_len = (nl > 0).then_some(nl);
            }
            ModeId::Stream | ModeId::Poly1305 => {}
        }
        let (iv, iv_steps) = match hit.mode {
            // SIV's nonce is an additional datum: which one is told by its tag ([`Self::siv_nonces`]).
            ModeId::Siv(_) => (Iv::Zero, Vec::new()),
            _ => self.iv(hit, hit.iv)?,
        };
        r.iv = iv;
        let key = keys::steps(
            self.space,
            self.readings,
            &hit.unit,
            self.hints,
            0,
            self.used(hit),
        )?;
        Some(Base {
            recipe: r,
            key,
            iv: iv_steps,
        })
    }

    /// The tag lengths to try for the hit's mode.
    fn tag_lens(&self, hit: &Hit) -> Vec<usize> {
        if !hit.mode.aead() {
            return vec![0];
        }
        let id = match hit.mode {
            ModeId::Gcm => "gcm",
            ModeId::Ccm => "ccm",
            ModeId::Eax => "eax",
            ModeId::Ocb => "ocb",
            ModeId::Siv(_) => "siv",
            ModeId::GcmSiv => "gcmSiv",
            _ => "poly1305",
        };
        let tags: Vec<usize> = self
            .space
            .modes
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.tags.clone())
            .unwrap_or_default();
        if tags.is_empty() { vec![16] } else { tags }
    }

    /// Size fields in the header: (place, width, big-endian, value), values the data could be.
    pub fn size_fields(&self, d: usize) -> Vec<(usize, usize, bool, usize)> {
        let mut out = Vec::new();
        // Hinted fields first.
        for h in &self.hints.size_fields {
            let f = h.value;
            if f.pos.from_end || f.pos.at + f.width > d {
                continue;
            }
            if let Some(v) = read_size(self.file, f.pos.at, f.width, f.big_endian)
                && v + d <= self.n()
            {
                out.push((f.pos.at, f.width, f.big_endian, v));
            }
        }
        for p in 0..d {
            for &w in &self.space.size_fields.widths {
                let Some(b) = self.file.get(p..p + w).filter(|_| p + w <= d) else {
                    continue;
                };
                for be in [false, true] {
                    let mut wide = [0u8; 8];
                    let v = if be {
                        wide[8 - w..].copy_from_slice(b);
                        u64::from_be_bytes(wide)
                    } else {
                        wide[..w].copy_from_slice(b);
                        u64::from_le_bytes(wide)
                    };
                    match usize::try_from(v) {
                        Ok(v) if v >= 16 && v + d <= self.n() => out.push((p, w, be, v)),
                        _ => {}
                    }
                }
            }
        }
        out
    }

    /// Where the data may end for `hit` with a tag of `tl` bytes: (data end, the tag's place), the size fields'
    /// agreeing ends first.
    pub fn ends(&self, hit: &Hit, tl: usize, chunked: bool) -> Vec<(usize, Option<usize>)> {
        let n = self.n();
        let tmax = self.space.trailer_max;
        let nl = hit.nonce_len;
        let mut v: Vec<(usize, Option<usize>)> = Vec::new();
        let tagged = tl > 0 && !chunked && !matches!(hit.mode, ModeId::Siv(TagAt::First));
        let nonce_end = match hit.iv {
            IvSrc::At { at } if at >= hit.d => Some(at),
            _ => None,
        };
        match (nonce_end, hit.tag_at, tagged) {
            (Some(at), _, true) => {
                v.push((at, Some(at + nl)));
                if let Some(e) = at.checked_sub(tl) {
                    v.push((e, Some(e)));
                }
            }
            (Some(at), _, false) => v.push((at, None)),
            (None, Some(t), true) => {
                v.push((t, Some(t)));
                if let Some(e) = t.checked_sub(nl) {
                    v.push((e, Some(t)));
                }
            }
            (None, _, true) => (0..=tmax).for_each(|t| {
                if let Some(e) = n.checked_sub(t + tl) {
                    v.push((e, Some(e)));
                }
            }),
            (None, _, false) => (0..=tmax).for_each(|t| {
                if let Some(e) = n.checked_sub(t) {
                    v.push((e, None));
                }
            }),
        }
        v.retain(|(e, _)| *e > hit.d);
        if hit.mode.padded() {
            let bs = self.block_size(hit);
            v.retain(|(e, _)| (e - hit.d).is_multiple_of(bs));
        }
        // Ends a size field points to first.
        let hinted_trailer = |e: usize| self.hints.trailer_len.iter().any(|t| e + t.value == n);
        v.sort_by_key(|&(e, _)| (!hinted_trailer(e), !self.size_agrees(hit, e, tl)));
        v
    }

    fn block_size(&self, hit: &Hit) -> usize {
        self.space
            .ciphers
            .get(hit.cipher)
            .and_then(|c| c.block)
            .map_or(1, |id| {
                studio_crypt::block::block_size(&BlockSpec::new(id)).unwrap_or(16)
            })
    }

    /// Whether a size field in the header gives the length of `hit`'s data ending at `e` (with a tag of `tl` bytes).
    pub fn size_agrees(&self, hit: &Hit, e: usize, tl: usize) -> bool {
        let Some(len) = e.checked_sub(hit.d) else {
            return false;
        };
        let bs = self.block_size(hit);
        let padded = hit.mode.padded();
        self.size_fields(hit.d).iter().any(|&(_, _, _, val)| {
            len == val
                || len == val + tl
                || len + tl == val
                // A plain length padded to whole blocks (only a padded mode adds bytes).
                || (padded && (len == val.div_ceil(bs) * bs || len == (val / bs + 1) * bs))
        })
    }

    /// The size field a recipe ending at `e` may state: one in the header the engine reads alike.
    pub fn size_field(&self, hit: &Hit, e: usize, plain: Option<usize>) -> Vec<SizeField> {
        let len = e - hit.d;
        self.size_fields(hit.d)
            .into_iter()
            .filter_map(|(p, w, be, val)| {
                let counts =
                    if val == len && self.space.size_fields.counts.contains(&Counts::Cipher) {
                        SizeCounts::Cipher
                    } else if Some(val) == plain
                        && self.space.size_fields.counts.contains(&Counts::Plain)
                    {
                        SizeCounts::Plain
                    } else {
                        return None;
                    };
                Some(SizeField {
                    pos: Pos::start(p),
                    width: w,
                    big_endian: be,
                    counts,
                })
            })
            .collect()
    }

    /// The recipes to try for `hit` in one piece, the likeliest first.
    pub fn whole(&self, hit: &Hit, base: &Base) -> Vec<Base> {
        let mut out = Vec::new();
        let paddings: Vec<Option<Padding>> = match hit.mode.padded() {
            true => self.space.paddings.iter().copied().map(Some).collect(),
            false => vec![None],
        };
        let aads = self.aads(hit, hit.d);
        let n = self.n();
        for tl in self.tag_lens(hit) {
            for (e, tag) in self.ends(hit, tl, false) {
                for &aad in &aads {
                    for nonce in self.siv_nonces(hit, e, tag) {
                        for &pad in &paddings {
                            let mut b = base.clone();
                            let r = &mut b.recipe;
                            r.trailer = n - e;
                            r.tag = tag.map(|t| Pos::end(n - t));
                            if hit.mode.aead() && hit.mode != ModeId::Poly1305 {
                                r.tag_len = Some(tl);
                            }
                            if matches!(hit.mode, ModeId::Siv(TagAt::First)) {
                                r.tag = None;
                            }
                            aad.set(r);
                            r.padding = pad;
                            if let Some((iv, steps)) = &nonce {
                                r.iv = *iv;
                                b.iv.clone_from(steps);
                            }
                            out.push(b);
                        }
                    }
                }
            }
        }
        out
    }

    /// The additional data `hit`'s tag may cover, its data from `d`: none, the header, or (a nonce lying just before
    /// the data) the header before that nonce.
    fn aads(&self, hit: &Hit, d: usize) -> Vec<AadChoice> {
        if !hit.mode.aead() {
            return vec![AadChoice::None];
        }
        let mut out = Vec::new();
        for a in &self.space.aad {
            if *a != super::space::AadKind::Header {
                out.push(AadChoice::None);
                continue;
            }
            out.push(AadChoice::Header);
            if let IvSrc::At { at } = hit.iv
                && at > 0
                && at + hit.nonce_len == d
            {
                out.push(AadChoice::Before(at));
            }
        }
        out
    }

    /// SIV's nonce candidates (its last additional datum), or one `None` for other modes.
    fn siv_nonces(
        &self,
        hit: &Hit,
        e: usize,
        tag: Option<usize>,
    ) -> Vec<Option<(Iv, Vec<KeyStep>)>> {
        if !matches!(hit.mode, ModeId::Siv(_)) || hit.nonce_len == 0 {
            return vec![None];
        }
        let nl = hit.nonce_len;
        let mut srcs = Vec::new();
        for s in &self.space.nonce_sources {
            match s {
                NonceSource::Zero => srcs.push(IvSrc::Zero),
                NonceSource::KeyFileTail => srcs.push(IvSrc::KeyFileTail),
                NonceSource::KdfTail => srcs.push(IvSrc::KdfTail),
                NonceSource::AfterHeader => {
                    let before = match hit.mode {
                        ModeId::Siv(TagAt::First) => hit.d.checked_sub(16 + nl),
                        _ => hit.d.checked_sub(nl),
                    };
                    srcs.extend(before.map(|at| IvSrc::At { at }));
                }
                NonceSource::BeforeEndTag => {
                    if let Some(t) = tag {
                        srcs.extend(t.checked_sub(nl).map(|at| IvSrc::At { at }));
                        srcs.push(IvSrc::At { at: t + 16 });
                    }
                    srcs.push(IvSrc::At { at: e });
                }
            }
        }
        srcs.dedup();
        srcs.into_iter()
            .filter_map(|s| {
                let h = Hit { iv: s, ..*hit };
                self.iv(&h, s).map(Some)
            })
            .collect()
    }

    /// The chunk layouts to try for `hit` (no trailer yet), with their tag length: each chunk's nonce stored before
    /// it, or the base nonce stepped by the chunk's number.
    pub fn chunked(&self, hit: &Hit, base: &Base) -> Vec<(Base, usize)> {
        let mut out = Vec::new();
        let ch = &self.space.chunks;
        let mut rules: Vec<(Step, Option<NonceRule>, u64)> = Vec::new();
        let stored_at = hit.d.checked_sub(hit.nonce_len);
        if matches!(hit.iv, IvSrc::At { at } if Some(at) == stored_at) && hit.step.is_none() {
            rules.push((Step::Stored, None, 0));
        }
        let starts: Vec<u64> = match hit.step {
            Some(s) => vec![s.n],
            None => ch
                .derived_starts
                .iter()
                .copied()
                .filter(|&s| s == 0)
                .collect(),
        };
        for &op in &ch.derived_ops {
            for &w in &ch.derived_widths {
                for be in [false, true] {
                    if let Some(s) = hit.step
                        && (s.op, s.width, s.big_endian) != (op, w, be)
                    {
                        continue;
                    }
                    let Some(at) = hit.nonce_len.checked_sub(w) else {
                        continue;
                    };
                    for &first in &starts {
                        let rule = NonceRule {
                            op: match op {
                                Op::Xor => NonceOp::Xor,
                                Op::Add => NonceOp::Add,
                            },
                            big_endian: be,
                            at,
                            width: w,
                        };
                        rules.push((Step::XorBe, Some(rule), first));
                    }
                }
            }
        }
        for tl in self.tag_lens(hit) {
            for &size in &ch.sizes {
                for &counts in &ch.counts {
                    let counts_tag = counts == Counts::PlainTag;
                    if counts_tag && size <= tl {
                        continue;
                    }
                    let with_aad = rules.iter().flat_map(|&(nonce, rule, first)| {
                        let header = if nonce == Step::Stored {
                            stored_at.unwrap_or(hit.d)
                        } else {
                            hit.d
                        };
                        let aads = self.aads(hit, header);
                        aads.into_iter()
                            .map(move |aad| (nonce, rule, first, header, aad))
                    });
                    for (nonce, rule, first, header, aad) in with_aad {
                        let mut b = base.clone();
                        let r = &mut b.recipe;
                        r.header = header;
                        r.trailer = 0;
                        r.tag = None;
                        r.tag_len = (hit.mode != ModeId::Poly1305).then_some(tl);
                        if nonce == Step::Stored {
                            r.iv = Iv::Zero;
                            b.iv.clear();
                        }
                        aad.set(r);
                        r.chunk = Some(Chunk {
                            first,
                            counts_tag,
                            rule,
                            ..Chunk::new(size, nonce)
                        });
                        out.push((b, tl));
                    }
                }
            }
        }
        out
    }

    /// Where the first two chunks of `b` end (a file cut there holds them whole), when the file is longer.
    pub fn two_chunks(&self, b: &Base, tl: usize, nl: usize) -> Option<usize> {
        let c = b.recipe.chunk?;
        let stored = if c.nonce == Step::Stored { nl } else { 0 };
        let one = if c.counts_tag { c.size } else { c.size + tl } + stored;
        let cut = b.recipe.header + 2 * one;
        (cut < self.n()).then_some(cut)
    }

    /// The recipe file of `b` for `hit`: its role read as the hit's reading, and the codec its plain bytes are in.
    pub fn doc(&self, hit: &Hit, b: &Base, name: String) -> Option<RecipeDoc> {
        let reading = self.readings.get(hit.unit.reading)?;
        let mut layers = vec![Layer::Cipher {
            recipe: b.recipe.clone(),
            key: b.key.clone(),
            iv: b.iv.clone(),
            sbox: Vec::new(),
        }];
        let codec = match hit.start {
            Start::Sah => None,
            Start::Zlib => Some(CodecSpec::Name(CodecName::Zlib)),
            Start::Deflate => Some(CodecSpec::Name(CodecName::Deflate)),
            Start::Zstd => Some(CodecSpec::Name(CodecName::Zstd)),
            Start::Lz4Frame => Some(CodecSpec::Name(CodecName::Lz4Frame)),
            Start::Gzip => Some(CodecSpec::Full(Codec::Gzip { level: None })),
        };
        layers.extend(codec.map(|codec| Layer::Codec { codec, size: None }));
        let mut d = RecipeDoc::single(b.recipe.clone());
        d.name = name;
        d.about = "found by the search over the declared common space".into();
        d.roles = vec![Role {
            name: ROLE.into(),
            about: String::new(),
            form: reading.form.clone(),
        }];
        d.verify = doc::Verify::Parse;
        d.layers = layers;
        Some(d)
    }
}

fn stream_spec(id: StreamId, aead: bool) -> Option<StreamSpec> {
    Some(match (id, aead) {
        (StreamId::Chacha20, false) => StreamSpec::ChaCha {
            rounds: Rounds::R20,
            counter: 0,
        },
        (StreamId::Chacha20, true) => StreamSpec::ChaCha20Poly1305,
        (StreamId::Xchacha20, false) => StreamSpec::XChaCha20 { counter: 0 },
        (StreamId::Xchacha20, true) => StreamSpec::XChaCha20Poly1305,
        (StreamId::Salsa20, false) => StreamSpec::Salsa {
            rounds: Rounds::R20,
            counter: 0,
        },
        (StreamId::Rc4, false) => StreamSpec::Rc4 { drop: 0 },
        _ => return None,
    })
}

/// A stepped nonce in words.
pub(super) fn stepped_words(s: &Stepped) -> String {
    format!(
        "{} {} into its last {} bytes ({})",
        match s.op {
            Op::Xor => "xor",
            Op::Add => "add",
        },
        s.n,
        s.width,
        if s.big_endian {
            "big-endian"
        } else {
            "little-endian"
        }
    )
}

/// Which additional data a tag covers ([`Ctx::aads`]).
#[derive(Clone, Copy)]
enum AadChoice {
    None,
    Header,
    /// The file's bytes before this offset (a nonce's): the header without the nonce after it.
    Before(usize),
}

impl AadChoice {
    fn set(self, r: &mut Recipe) {
        match self {
            AadChoice::None => {}
            AadChoice::Header => r.aad_header = true,
            AadChoice::Before(at) => {
                r.aad = Some(Aad {
                    ranges: vec![Range {
                        from: Pos::start(0),
                        to: Pos::start(at),
                    }],
                    zero: Vec::new(),
                    outer: Vec::new(),
                    hex: None,
                });
            }
        }
    }
}
