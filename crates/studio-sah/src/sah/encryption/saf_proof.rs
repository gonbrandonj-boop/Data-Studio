//! Whether the key files bound to a data.saf's recipes are shown to be its own by what they open. A cipher without a
//! tag opens under any key, to garbage: a save through it would store new files the game cannot read, so a save asks
//! for the proof first ([`SafCrypt::proof`]); an open does not.
//!
//! Proof is any of: the recipes take no key file; no file lies in the client yet; a tag, an HMAC or a stored key check
//! of 4 bytes or more checked under the key; the opened bytes are far from evenly spread where the bytes the keyed
//! layers read are not (a wrong key's are as even as those); or, for a keyed layer that moves bytes or changes each
//! the same way (a shuffle, a one-byte xor), media files of many sizes open to their format's first bytes; one file
//! does where every keyed layer is a cipher, all 8 bytes of its signature came through them, and no media file opens to
//! anything else. A codec that checks what it decodes (an Adler-32 or a CRC), after ciphers over all the bytes, counts
//! as a tag.
//!
//! What the opened bytes look like is no proof where a script that takes no key ran after the keyed layers (it can
//! write anything) or over an entry before them (telling would run it again): only a tag or a key check is. The proof
//! guards against an honest mistake, the wrong key file, not against a recipe made to pass it: a script given the key
//! can write readable bytes under any key.
//!
//! shortcut: a repeated key combined with the bytes, wrong in only a few of its own, still opens mostly readable bytes
//! and is taken as proven; tell it apart by position when such a recipe is met.

use std::collections::HashSet;

use studio_crypt::codec::Codec;

use super::super::layers::{Order, each_key_steps, each_layer};
use super::super::steps::tainted;
use super::*;
use crate::sah::encryption::doc::{RecipeDoc, Verification};

/// The fewest bytes a tag or a key check proves a key by.
const CHECK_LEN: usize = 4;
/// The fewest opened bytes whose spread is looked at, and how many standard deviations from even it must lie.
const MIN_BYTES: u64 = 16;
const FAR_FROM_EVEN: f64 = 10.0;
/// The opened bytes' spread must also be this many times that of the bytes the keyed layers read.
const OVER_STORED: f64 = 1.5;
/// The most bytes the proof reads again, or runs an entry's first layers again over, to see what the keyed layers read:
/// a cipher that hides its bytes is told by the first few KiB of text or texture, and bytes that open evenly spread are
/// not read again at all ([`Proof::worth_reading`]), so only a layer that hides little, a wrong key under it, or a
/// recipe that only media files prove ever comes near. 1 GiB is then a fraction of what the save itself reads of such a
/// client, and holds far more than 8 sizes of media.
const READ_AGAIN: u64 = 1 << 30;
/// A piece shorter than this shows too little by itself: always looked at.
const TELLING: usize = 4096;
/// Media files of this many sizes must open to their format's first bytes.
const MEDIA_SIZES: usize = 8;
/// A media file's name, its first 4 bytes, 4 more it always holds and where, and the fewest bytes one is.
struct Media(
    &'static [u8],
    &'static [u8; 4],
    usize,
    &'static [u8; 4],
    usize,
);
const MEDIA: [Media; 4] = [
    Media(b".dds", b"DDS ", 4, &[124, 0, 0, 0], 128),
    Media(b".png", b"\x89PNG", 4, b"\r\n\x1a\n", 57),
    // An Ogg stream's first page: version 0, the first of its stream, at its start.
    Media(b".ogg", b"OggS", 4, &[0, 2, 0, 0], 28),
    Media(b".wav", b"RIFF", 8, b"WAVE", 44),
];

/// Whether a key file's bytes reach `layer` itself (not a layer inside it).
fn takes_key(layer: &Layer) -> bool {
    match layer {
        Layer::Cipher { key, iv, sbox, .. } => {
            tainted(key, true) || tainted(iv, false) || tainted(sbox, false)
        }
        Layer::Bytewise { scheme, key } => scheme.keyed() && tainted(key, true),
        Layer::Shuffle { order, key, .. } => {
            matches!(order, Order::Keyed { .. }) && tainted(key, true)
        }
        Layer::Script { roles, .. } => !roles.is_empty(),
        _ => false,
    }
}

/// [`takes_key`] of `layers` or any layer inside them.
fn any_takes_key(layers: &[Layer]) -> bool {
    let mut any = false;
    each_layer(layers, &mut |_, l| any |= takes_key(l));
    // A step list no layer above reads as its key still names a role.
    each_key_steps(layers, &mut |_, steps| any |= tainted(steps, false));
    any
}

/// Whether a script among `layers`, or inside them, takes no key.
fn keyless_script(layers: &[Layer]) -> bool {
    let mut any = false;
    each_layer(layers, &mut |_, l| {
        any |= matches!(l, Layer::Script { roles, .. } if roles.is_empty());
    });
    any
}

/// The media file `path` names, when it names one.
fn media_of(path: &[u8]) -> Option<&'static Media> {
    let name = path.to_ascii_lowercase();
    MEDIA.iter().find(|m| name.ends_with(m.0))
}

/// Whether a file `path` of `len` bytes that starts with `head` holds the whole signature its name promises; `None`
/// for one that is no media file, or too short to be one.
pub(crate) fn signature(path: &[u8], head: &[u8], len: u64) -> Option<bool> {
    let Media(_, magic, more_at, more, fewest) = media_of(path)?;
    let whole = || {
        head.starts_with(*magic)
            && head
                .get(*more_at..)
                .is_some_and(|rest| rest.starts_with(*more))
    };
    (len >= *fewest as u64).then(whole)
}

/// Whether every layer of `doc` from the first that takes its one key file on is a cipher (block, stream or bytewise)
/// that takes it, over all the bytes or some: none moves bytes, none without a key comes after.
fn ciphers_only(doc: &RecipeDoc) -> bool {
    let layers = flat(&doc.layers);
    let Some(first) = layers
        .iter()
        .position(|l| any_takes_key(std::slice::from_ref(*l)))
    else {
        return false;
    };
    let mut only = doc.roles.len() <= 1;
    for l in &layers[first..] {
        each_layer(std::slice::from_ref(*l), &mut |_, l| {
            only &= match l {
                Layer::Cipher { .. } | Layer::Bytewise { .. } => takes_key(l),
                Layer::Partial { .. } | Layer::Group { .. } => true,
                _ => false,
            };
        });
    }
    only
}

/// Whether a codec of `doc` that checks what it decodes proves its keys: each layer that takes one is a cipher before
/// it, over all the bytes. Not where a script that takes no key runs before it: that can hand it a good stream whatever
/// the key opened to. Nor where one runs after a codec with a size field: a stated 0 stands with no stream, so nothing
/// is checked, and the script may write bytes in its place.
fn codec_proves(doc: &RecipeDoc) -> bool {
    let layers = flat(&doc.layers);
    let checked = layers.iter().position(|l| {
        matches!(l, Layer::Codec { codec, size } if size.is_none_or(|s| s.width >= CHECK_LEN)
        && matches!(
            codec.codec(),
            Codec::Zlib { .. } | Codec::Gzip { .. } | Codec::Xz | Codec::Bzip2 { .. }
        ))
    });
    checked.is_some_and(|at| {
        let keyed = |l: &&&Layer| any_takes_key(std::slice::from_ref(**l));
        let scripted = |part: &[&Layer]| {
            part.iter()
                .any(|l| keyless_script(std::slice::from_ref(*l)))
        };
        let sized = matches!(layers[at], Layer::Codec { size: Some(_), .. });
        !scripted(&layers[..at])
            && !(sized && scripted(&layers[at..]))
            && layers[..at]
                .iter()
                .filter(keyed)
                .all(|l| matches!(l, Layer::Cipher { .. } | Layer::Bytewise { .. }))
            && layers[..at].iter().any(|l| keyed(&l))
            && !layers[at..].iter().any(|l| keyed(&l))
    })
}

/// Whether a tag `doc` checks proves its key: it takes one key file, and a cipher under it that runs over all the
/// bytes (none inside layers over some of them, or over long enough ones, which may not have run) carries the tag.
fn tag_proves(doc: &RecipeDoc) -> bool {
    codec_proves(doc)
        || doc.roles.len() <= 1
            && flat(&doc.layers).iter().any(|l| {
                matches!(l, Layer::Cipher { recipe, key, .. }
                if (recipe.aead() || recipe.mac.is_some()) && tainted(key, true))
            })
}

/// Whether an entry of `doc` that opened, labelled `v`, proves its key. A tag that does not check is no open, so the
/// label is not asked: after a layer that changes the length (a script, a codec) it says nothing of a tag that did.
pub(super) fn proves(doc: &RecipeDoc, v: Verification) -> bool {
    let matched = v == Verification::KeyMatched
        && doc.roles.len() <= 1
        && doc.fingerprint.as_ref().is_some_and(|f| f.len >= CHECK_LEN);
    matched || tag_proves(doc)
}

/// How often each byte value was seen.
struct Spread([u64; 256]);

impl Spread {
    fn add(&mut self, b: u8) {
        self.0[usize::from(b)] += 1;
    }

    /// How many standard deviations the counts' chi-squared lies from that of evenly spread bytes.
    fn unevenness(&self) -> f64 {
        let n: u64 = self.0.iter().sum();
        if n < MIN_BYTES {
            return 0.0;
        }
        let squares: f64 = self.0.iter().map(|&c| (c as f64).powi(2)).sum();
        (squares * 256.0 / n as f64 - n as f64 - 255.0) / 510f64.sqrt()
    }
}

/// What a client's files, opened one after another, show of its key.
pub struct Proof<'a> {
    crypt: &'a SafCrypt,
    /// How many of the whole data.saf's layers open before the first that takes a key (all, when none does).
    whole_before: usize,
    whole_keyed: bool,
    entry_keyed: bool,
    /// The entry layers before the first that takes a key, when there are any: a recipe of their own.
    entry_before: Option<Entries>,
    /// Whether what the files open to counts: no script that takes no key has had a hand in it.
    by_content: bool,
    /// What is left of [`READ_AGAIN`].
    left: u64,
    proven: bool,
    /// Whether any file with bytes was seen.
    seen: bool,
    opened: Spread,
    stored: Spread,
    media_seen: usize,
    media_right: usize,
    media_sizes: HashSet<u64>,
    /// Whether one file's signature is enough ([`ciphers_only`]), and whether one was seen.
    by_signature: bool,
    signed: bool,
}

impl SafCrypt {
    /// The proof of its key, nothing seen yet.
    pub fn proof(&self) -> Proof<'_> {
        let whole = self.whole.as_ref().map(|w| flat(&w.bound.doc.layers));
        let whole_before = whole.as_ref().map_or(0, |all| {
            all.iter()
                .take_while(|l| !any_takes_key(std::slice::from_ref(**l)))
                .count()
        });
        let whole_keyed = whole.as_ref().is_some_and(|all| whole_before < all.len());
        let entry = self.entries.as_ref();
        let entry_keyed = entry.is_some_and(|e| any_takes_key(&e.bound.doc.layers));
        let by_content = !entry.is_some_and(|e| keyless_script(&e.bound.doc.layers))
            && !whole.iter().any(|all| {
                all[whole_before..]
                    .iter()
                    .any(|l| keyless_script(std::slice::from_ref(*l)))
            });
        let entry_before = entry
            .filter(|_| entry_keyed && by_content)
            .and_then(Entries::before_key);
        let by_signature = by_content
            && match (&self.whole, entry) {
                (Some(w), None) => ciphers_only(&w.bound.doc),
                (_, Some(e)) => !whole_keyed && ciphers_only(&e.bound.doc),
                (None, None) => false,
            };
        Proof {
            crypt: self,
            whole_before,
            whole_keyed,
            entry_keyed,
            entry_before,
            by_content,
            left: READ_AGAIN,
            proven: !whole_keyed && !entry_keyed,
            seen: false,
            opened: Spread([0; 256]),
            stored: Spread([0; 256]),
            media_seen: 0,
            media_right: 0,
            media_sizes: HashSet::new(),
            by_signature,
            signed: false,
        }
    }
}

impl Entries {
    /// Its layers before the first that takes a key, as a recipe of their own; `None` when that is the first.
    fn before_key(&self) -> Option<Self> {
        let all: Vec<Layer> = flat(&self.bound.doc.layers)
            .into_iter()
            .take_while(|l| !any_takes_key(std::slice::from_ref(*l)))
            .cloned()
            .collect();
        (!all.is_empty()).then(|| Self {
            bound: Arc::new(Bound {
                doc: RecipeDoc {
                    layers: all,
                    fingerprint: None,
                    verify: Default::default(),
                    ..self.bound.doc.clone()
                },
                ..Bound::clone(&self.bound)
            }),
            files: Vec::new(),
            root: self.root,
            keys: Default::default(),
            unconfirmed: Default::default(),
        })
    }
}

impl Proof<'_> {
    /// The bytes the whole data.saf's first keyed layer reads where `n` of its plain bytes from `pos` are kept, past
    /// the headers (fewer at its end).
    fn under_whole(&self, raw: &dyn Store, pos: u64, n: usize) -> Result<Vec<u8>, String> {
        let Some(w) = &self.crypt.whole else {
            return self.crypt.read_stored(raw, pos, n as u64);
        };
        let k = self.whole_before;
        let at = pos + w.levels.0[k..].iter().map(|l| l.head).sum::<u64>();
        let n = w.levels.len(k, raw).saturating_sub(at).min(n as u64);
        let mut out = zeros(n)?;
        w.levels.read(k, raw, at, &mut out)?;
        Ok(out)
    }

    /// Whether the bytes the keyed layers read are to be read again for `plain`, the piece of `at` from `pos` that `n`
    /// stored bytes opened to: not where it is as evenly spread as a wrong key's (it can show nothing), and not past
    /// [`READ_AGAIN`].
    fn worth_reading(&mut self, at: &EntryAt, pos: u64, n: usize, plain: &[u8]) -> bool {
        let n = n as u64;
        let even = || {
            let mut spread = Spread([0; 256]);
            plain.iter().for_each(|&b| spread.add(b));
            spread.unevenness() <= FAR_FROM_EVEN
        };
        let media = pos == 0 && media_of(at.path).is_some();
        if n > self.left || (plain.len() >= TELLING && !media && even()) {
            return false;
        }
        self.left -= n;
        true
    }

    /// `plain`, a piece of the file `at` from its byte `pos`, as `crypt` opened it (strictly: not one whose size is
    /// not confirmed); `stored`, an entry's bytes before its own recipe, and `checked`, whether its opening proved the
    /// key ([`SafCrypt::open_entry`]).
    pub fn saw(
        &mut self,
        raw: &dyn Store,
        at: &EntryAt,
        pos: u64,
        stored: Option<&[u8]>,
        plain: &[u8],
        checked: bool,
    ) -> Result<(), String> {
        self.seen |= at.size > 0;
        if self.proven || plain.is_empty() {
            return Ok(());
        }
        let whole_tag = self.whole_keyed
            && !self.entry_keyed
            && self
                .crypt
                .whole
                .as_ref()
                .is_some_and(|w| tag_proves(&w.bound.doc));
        if checked || whole_tag {
            self.proven = true;
            return Ok(());
        }
        let n = stored.map_or(plain.len(), <[u8]>::len);
        if !self.by_content
            || ((self.whole_keyed || self.entry_before.is_some())
                && !self.worth_reading(at, pos, n, plain))
        {
            return Ok(());
        }
        let under = match self.whole_keyed {
            true => {
                let under = self.under_whole(raw, at.offset + pos, n)?;
                // Bytes the whole file's keyed layers leave as they are show nothing of their key.
                if stored.is_some_and(|s| s == under) {
                    return Ok(());
                }
                under
            }
            false => {
                let stored = match stored {
                    Some(s) => s.to_vec(),
                    None => self
                        .crypt
                        .read_stored(raw, at.offset + pos, plain.len() as u64)?,
                };
                match &self.entry_before {
                    Some(e) => {
                        let info = Named {
                            offset: at.offset,
                            size: at.size,
                            index: at.index,
                            path: at.path.to_vec(),
                            time: at.time,
                        };
                        match e.run(&info, &stored, true, false)? {
                            Ran::Opened(b, ..) => b.to_vec(),
                            Ran::Sealed(_) => stored,
                        }
                    }
                    None => stored,
                }
            }
        };
        self.count(&under, plain);
        if pos == 0 {
            self.media(at, &under, plain);
        }
        self.proven = self.opened.unevenness()
            > FAR_FROM_EVEN + OVER_STORED * self.stored.unevenness().max(0.0);
        Ok(())
    }

    /// The bytes the keyed layers changed counted: a layer over some of the bytes leaves the others as they are, and
    /// those show nothing of the key.
    fn count(&mut self, under: &[u8], plain: &[u8]) {
        if under.len() == plain.len() {
            for (&u, &p) in under.iter().zip(plain).filter(|(u, p)| u != p) {
                self.stored.add(u);
                self.opened.add(p);
            }
            return;
        }
        let same = |a: &mut dyn Iterator<Item = (&u8, &u8)>| a.take_while(|(u, p)| u == p).count();
        let end = same(&mut under.iter().rev().zip(plain.iter().rev()));
        let (under, plain) = (&under[..under.len() - end], &plain[..plain.len() - end]);
        let start = same(&mut under.iter().zip(plain));
        under[start..].iter().for_each(|&b| self.stored.add(b));
        plain[start..].iter().for_each(|&b| self.opened.add(b));
    }

    /// A media file's first bytes, when a keyed layer changed them.
    fn media(&mut self, at: &EntryAt, under: &[u8], plain: &[u8]) {
        let Some(Media(_, magic, more_at, more, fewest)) = media_of(at.path) else {
            return;
        };
        // Too short to be one, it shows nothing.
        if plain.len() < *fewest || under.get(..4) == plain.get(..4) {
            return;
        }
        self.media_seen += 1;
        if !plain.starts_with(*magic) {
            return;
        }
        self.media_right += 1;
        self.media_sizes.insert(at.size);
        // Found nowhere in what the keyed layers read, both parts came through them.
        self.signed |= self.by_signature
            && plain[*more_at..].starts_with(*more)
            && !under.windows(4).any(|w| w == *magic || w == *more);
    }

    /// Why a save may not write under the key, when what was seen does not prove it.
    pub fn check(self) -> Result<(), String> {
        // A recipe right for some files only (an IV rule that holds for the first) opens the others' to garbage.
        let media = (self.media_sizes.len() >= MEDIA_SIZES
            && self.media_right * 10 >= self.media_seen * 9)
            || (self.signed && self.media_right == self.media_seen);
        if self.proven || !self.seen || media {
            return Ok(());
        }
        Err(
            "the key is not confirmed: nothing the client's files open to shows that its key file is the right one \
             (no tag or key check, and bytes that look like a wrong key's, or too few to tell), so files saved now \
             might be sealed under a wrong key. The client can still be opened to read"
                .into(),
        )
    }
}

#[cfg(test)]
#[path = "saf_proof_tests.rs"]
mod tests;
